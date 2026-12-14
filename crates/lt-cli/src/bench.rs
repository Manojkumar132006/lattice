use lt_ast::{detect_language, AstEngine};
use lt_mcp::telemetry::{count_bpe_tokens, MetricEvent};
use lt_store::WorkspaceStore;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

#[derive(Debug, Serialize)]
pub struct CrateBenchRow {
    pub group: String,
    pub files: usize,
    pub symbols: usize,
    pub raw_tokens: usize,
    pub skeleton_tokens: usize,
    pub reduction_pct: f64,
    pub extract_ms: f64,
}

#[derive(Debug, Serialize)]
pub struct BenchReport {
    pub tokenizer: &'static str,
    pub total_files: usize,
    pub total_symbols: usize,
    pub total_raw_tokens: usize,
    pub total_skeleton_tokens: usize,
    pub total_reduction_pct: f64,
    pub total_extract_ms: f64,
    pub snapshot_cold_ms: Option<f64>,
    pub snapshot_warm_ms: Option<f64>,
    pub snapshot_speedup: Option<f64>,
    pub rows: Vec<CrateBenchRow>,
}

pub fn collect_source_files(root: &Path) -> Vec<PathBuf> {
    const MAX_FILES: usize = 1000;
    let mut files = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if files.len() >= MAX_FILES {
            break;
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if files.len() >= MAX_FILES {
                break;
            }
            let path = entry.path();
            let name = entry.file_name();
            let name_str = name.to_string_lossy();
            if path.is_dir() {
                if name_str.starts_with('.')
                    || matches!(
                        name_str.as_ref(),
                        "target" | "node_modules" | "Library" | "Applications" | "dist" | "build" | "venv"
                    )
                {
                    continue;
                }
                stack.push(path);
            } else if path.is_file() && detect_language(&path.to_string_lossy()).is_some() {
                files.push(path);
            }
        }
    }
    files.sort();
    files
}

fn group_name(rel_path: &str) -> String {
    let parts: Vec<&str> = rel_path.split('/').collect();
    if parts.len() >= 2 && parts[0] == "crates" {
        parts[1].to_string()
    } else if parts.len() >= 2 {
        parts[0].to_string()
    } else {
        "root".to_string()
    }
}

pub fn compute_bench_report(root: &Path) -> anyhow::Result<BenchReport> {
    let engine = AstEngine::new();
    let files = collect_source_files(root);

    let mut groups: BTreeMap<String, (usize, usize, usize, usize, f64)> = BTreeMap::new();

    for path in &files {
        let rel = path
            .strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let Some(lang) = detect_language(&rel) else {
            continue;
        };
        let Ok(source) = std::fs::read_to_string(path) else {
            continue;
        };
        let raw_tokens = count_bpe_tokens(&source);

        let t0 = Instant::now();
        let Ok(skel) = engine.extract_skeleton_with_options(&rel, &source, lang, false) else {
            continue;
        };
        let elapsed_ms = t0.elapsed().as_secs_f64() * 1000.0;
        let skel_tokens = count_bpe_tokens(&skel.skeleton_code);

        let grp = group_name(&rel);
        let entry = groups.entry(grp).or_insert((0, 0, 0, 0, 0.0));
        entry.0 += 1;
        entry.1 += skel.symbols.len();
        entry.2 += raw_tokens;
        entry.3 += skel_tokens;
        entry.4 += elapsed_ms;
    }

    let mut rows = Vec::new();
    let mut total_files = 0usize;
    let mut total_symbols = 0usize;
    let mut total_raw = 0usize;
    let mut total_skel = 0usize;
    let mut total_ms = 0.0f64;

    for (group, (f, sym, raw, skel, ms)) in groups {
        let pct = if raw > 0 {
            100.0 * (raw.saturating_sub(skel)) as f64 / raw as f64
        } else {
            0.0
        };
        total_files += f;
        total_symbols += sym;
        total_raw += raw;
        total_skel += skel;
        total_ms += ms;
        rows.push(CrateBenchRow {
            group,
            files: f,
            symbols: sym,
            raw_tokens: raw,
            skeleton_tokens: skel,
            reduction_pct: (pct * 10.0).round() / 10.0,
            extract_ms: (ms * 100.0).round() / 100.0,
        });
    }

    let total_reduction_pct = if total_raw > 0 {
        ((100.0 * (total_raw.saturating_sub(total_skel)) as f64 / total_raw as f64) * 10.0).round()
            / 10.0
    } else {
        0.0
    };

    // Measure Stat Cache snapshot latency if `.lt` is initialized
    let lt_dir = root.join(".lt");
    let (snapshot_cold_ms, snapshot_warm_ms, snapshot_speedup) = if lt_dir.exists() {
        if let Ok(store) = WorkspaceStore::open(&lt_dir) {
            let cache_file = lt_dir.join("stat_cache.json");
            let _ = std::fs::remove_file(&cache_file);

            let t_cold = Instant::now();
            let cold_ok = store.snapshot_directory(root).is_ok();
            let cold_ms = t_cold.elapsed().as_secs_f64() * 1000.0;

            let t_warm = Instant::now();
            let warm_ok = store.snapshot_directory(root).is_ok();
            let warm_ms = t_warm.elapsed().as_secs_f64() * 1000.0;

            if cold_ok && warm_ok && warm_ms > 0.0 {
                (
                    Some((cold_ms * 100.0).round() / 100.0),
                    Some((warm_ms * 100.0).round() / 100.0),
                    Some(((cold_ms / warm_ms) * 10.0).round() / 10.0),
                )
            } else {
                (None, None, None)
            }
        } else {
            (None, None, None)
        }
    } else {
        (None, None, None)
    };

    Ok(BenchReport {
        tokenizer: "tiktoken o200k_base",
        total_files,
        total_symbols,
        total_raw_tokens: total_raw,
        total_skeleton_tokens: total_skel,
        total_reduction_pct,
        total_extract_ms: (total_ms * 100.0).round() / 100.0,
        snapshot_cold_ms,
        snapshot_warm_ms,
        snapshot_speedup,
        rows,
    })
}

pub fn format_markdown(report: &BenchReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Measured with `{}` across **{} files** (**{} symbols**):\n\n",
        report.tokenizer, report.total_files, report.total_symbols
    ));
    out.push_str("| Crate / Group | Files | Symbols | Raw Tokens | Skeleton Tokens | Token Cut | Parse Time |\n");
    out.push_str("|---|---:|---:|---:|---:|---:|---:|\n");
    for r in &report.rows {
        out.push_str(&format!(
            "| `{}` | {} | {} | {} | {} | **-{:.1}%** | {:.2} ms |\n",
            r.group, r.files, r.symbols, r.raw_tokens, r.skeleton_tokens, r.reduction_pct, r.extract_ms
        ));
    }
    out.push_str(&format!(
        "| **Total** | **{}** | **{}** | **{}** | **{}** | **-{:.1}%** | **{:.2} ms** |\n",
        report.total_files,
        report.total_symbols,
        report.total_raw_tokens,
        report.total_skeleton_tokens,
        report.total_reduction_pct,
        report.total_extract_ms
    ));

    if let (Some(cold), Some(warm), Some(speedup)) = (
        report.snapshot_cold_ms,
        report.snapshot_warm_ms,
        report.snapshot_speedup,
    ) {
        out.push_str(&format!(
            "\n**Stat Cache Snapshot:** cold `{:.2} ms` → warm `{:.2} ms` (**{:.1}x faster**)\n",
            cold, warm, speedup
        ));
    }
    out
}

pub fn run_bench(root: &Path, json: bool) -> anyhow::Result<()> {
    let report = compute_bench_report(root)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print!("{}", format_markdown(&report));
    }
    Ok(())
}

pub fn run_metrics(root: &Path) -> anyhow::Result<()> {
    let path = root.join(".lt").join("metrics.jsonl");
    if !path.exists() {
        println!("No MCP telemetry recorded yet (.lt/metrics.jsonl not found).");
        return Ok(());
    }
    let content = std::fs::read_to_string(&path)?;
    let mut total_calls = 0usize;
    let mut total_raw = 0usize;
    let mut total_served = 0usize;
    let mut prefix_stable_calls = 0usize;
    let mut cache_eligible_calls = 0usize;
    let mut total_latency_ms = 0u64;
    let mut schema_hashes = std::collections::BTreeSet::new();
    let mut by_tool: BTreeMap<String, (usize, usize, usize)> = BTreeMap::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Ok(ev) = serde_json::from_str::<MetricEvent>(trimmed) else {
            continue;
        };
        total_calls += 1;
        total_raw += ev.raw_tokens;
        total_served += ev.served_tokens;
        if ev.prefix_stable {
            prefix_stable_calls += 1;
        }
        if ev.cache_hit_eligible {
            cache_eligible_calls += 1;
        }
        total_latency_ms += ev.latency_ms;
        if !ev.schema_hash.is_empty() {
            schema_hashes.insert(ev.schema_hash);
        }
        let e = by_tool.entry(ev.tool).or_insert((0, 0, 0));
        e.0 += 1;
        e.1 += ev.raw_tokens;
        e.2 += ev.served_tokens;
    }

    if total_calls == 0 {
        println!("No MCP telemetry events recorded yet.");
        return Ok(());
    }

    let saved = total_raw.saturating_sub(total_served);
    let pct = if total_raw > 0 {
        100.0 * saved as f64 / total_raw as f64
    } else {
        0.0
    };
    let eligible_pct = 100.0 * cache_eligible_calls as f64 / total_calls as f64;
    let avg_latency_ms = total_latency_ms as f64 / total_calls as f64;

    println!(
        "Lattice MCP Session Metrics ({} calls | {} raw -> {} served tokens | {} saved, -{:.1}%)",
        total_calls, total_raw, total_served, saved, pct
    );
    println!(
        "KV Prefix Cache: {}/{} cache-eligible ({:.1}%) | {}/{} prefix-stable | schemas: {} | avg latency: {:.1} ms",
        cache_eligible_calls,
        total_calls,
        eligible_pct,
        prefix_stable_calls,
        total_calls,
        schema_hashes.len(),
        avg_latency_ms
    );
    for (tool, (calls, raw, served)) in by_tool {
        let t_pct = if raw > 0 {
            100.0 * (raw.saturating_sub(served)) as f64 / raw as f64
        } else {
            0.0
        };
        println!(
            "  {:<24} {:>4} calls | {:>8} -> {:>8} tokens (-{:.1}%)",
            tool, calls, raw, served, t_pct
        );
    }
    Ok(())
}
