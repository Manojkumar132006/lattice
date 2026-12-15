use lt_ast::{count_o200k_tokens as count_bpe_tokens, detect_language, AstEngine};
use lt_mcp::telemetry::MetricEvent;
use lt_mcp::{JsonRpcRequest, McpServer};
use lt_sandbox::{verify_workspace, LocalCowBackend, SandboxBackend};
use lt_store::WorkspaceStore;
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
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
            let _ = std::fs::remove_file(lt_dir.join("stat_cache.bin"));
            let _ = std::fs::remove_file(lt_dir.join("stat_cache.json"));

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

fn print_report<T: serde::Serialize>(
    json: bool,
    report: &T,
    markdown: &str,
) -> anyhow::Result<()> {
    if json {
        println!("{}", serde_json::to_string_pretty(report)?);
    } else {
        print!("{markdown}");
    }
    Ok(())
}

pub fn run_bench(root: &Path, json: bool) -> anyhow::Result<()> {
    let report = compute_bench_report(root)?;
    let md = if json { String::new() } else { format_markdown(&report) };
    print_report(json, &report, &md)
}

pub const INCREMENTAL_GATE_MS: f64 = 50.0;
pub const COW_CLONE_GATE_MS: f64 = 1000.0;

#[derive(Debug, Serialize)]
pub struct ScaleBenchReport {
    pub scale_files: usize,
    pub total_symbols: usize,
    pub warm_cache_files: usize,
    pub cold_index_ms: f64,
    pub incremental_reindex_ms: f64,
    pub incremental_reindexed_files: usize,
    pub incremental_gate_ms: f64,
    pub incremental_gate_passed: bool,
    pub cow_clone_ms: f64,
    pub cow_clone_gate_ms: f64,
    pub cow_clone_gate_passed: bool,
    pub cow_backend: &'static str,
    pub cow_used: bool,
    pub cow_fallback_warning: Option<String>,
    pub all_gates_passed: bool,
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn generate_scale_repo(root: &Path, scale_files: usize) -> anyhow::Result<(PathBuf, usize)> {
    let mut first_rust_file = None;
    let langs = ["rs", "ts", "py", "go"];

    for i in 0..scale_files {
        let lang = langs[i % langs.len()];
        let bucket = i / 25;
        let (dir, filename, body) = match lang {
            "rs" => (
                root.join("crates").join(format!("mod_{bucket:03}")).join("src"),
                format!("file_{i:04}.rs"),
                format!(
                    "pub fn compute_{i}(x: i32) -> i32 {{\n    let v = helper_{i}(x);\n    v + 1\n}}\n\npub fn helper_{i}(x: i32) -> i32 {{\n    x * 2\n}}\n"
                ),
            ),
            "ts" => (
                root.join("packages").join(format!("pkg_{bucket:03}")).join("src"),
                format!("file_{i:04}.ts"),
                format!(
                    "export function handle_{i}(n: number): number {{\n  return transform_{i}(n) + 1;\n}}\n\nexport function transform_{i}(n: number): number {{\n  return n * 3;\n}}\n"
                ),
            ),
            "py" => (
                root.join("services").join(format!("svc_{bucket:03}")),
                format!("file_{i:04}.py"),
                format!(
                    "def process_{i}(val: int) -> int:\n    return normalize_{i}(val) + 1\n\ndef normalize_{i}(val: int) -> int:\n    return val * 2\n"
                ),
            ),
            _ => (
                root.join("cmd").join(format!("svc_{bucket:03}")),
                format!("file_{i:04}.go"),
                format!(
                    "package svc\n\nfunc Run{i}(x int) int {{\n\treturn step{i}(x) + 1\n}}\n\nfunc step{i}(x int) int {{\n\treturn x * 2\n}}\n"
                ),
            ),
        };
        std::fs::create_dir_all(&dir)?;
        let full = dir.join(filename);
        std::fs::write(&full, body)?;
        if first_rust_file.is_none() && lang == "rs" {
            first_rust_file = Some(full);
        }
    }

    // Create warm build caches (`target/` and `node_modules/`)
    let target_deps = root.join("target").join("debug").join("deps");
    std::fs::create_dir_all(&target_deps)?;
    let rlib_payload = vec![b'A'; 4096];
    let mut warm_cache_files = 0usize;
    for i in 0..100 {
        std::fs::write(target_deps.join(format!("libcrate_{i:03}.rlib")), &rlib_payload)?;
        warm_cache_files += 1;
    }

    let js_payload = b"module.exports = function(x) { return x + 1; };\n";
    for i in 0..100 {
        let pkg_dir = root.join("node_modules").join(format!("pkg_{i:03}"));
        std::fs::create_dir_all(&pkg_dir)?;
        std::fs::write(pkg_dir.join("index.js"), js_payload)?;
        warm_cache_files += 1;
    }

    let target_edit_file = first_rust_file.unwrap_or_else(|| root.join("crates/mod_000/src/file_0000.rs"));
    Ok((target_edit_file, warm_cache_files))
}

pub fn compute_scale_bench_report(scale_files: usize) -> anyhow::Result<ScaleBenchReport> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let lt_dir = root.join(".lt");
    std::fs::create_dir_all(&lt_dir)?;

    let (edit_file, warm_cache_files) = generate_scale_repo(root, scale_files)?;

    // 1. Cold index (CAS + Stat Cache + persistent SymbolIndex)
    let t_cold = Instant::now();
    let store = WorkspaceStore::open(&lt_dir)?;
    let ws = store.create_workspace(root, "scale-agent", Some("scale-ws"))?;
    let cold_index_ms = t_cold.elapsed().as_secs_f64() * 1000.0;
    let total_symbols = store.index_stats()?.symbols_count;

    // 2. Incremental single-file re-index (<50 ms gate)
    let mut updated = std::fs::read_to_string(&edit_file)?;
    updated.push_str("\npub fn incremental_hot_patch(v: i32) -> i32 { v + 42 }\n");
    std::fs::write(&edit_file, updated)?;

    let t_inc = Instant::now();
    let _ = store.snapshot_directory(root)?;
    let incremental_reindex_ms = t_inc.elapsed().as_secs_f64() * 1000.0;
    let incremental_reindexed_files = store.index_stats()?.last_update.reindexed_files;
    let ws_after = store.record_snapshot(root, &ws.workspace_id, "incremental edit")?;

    // 3. Warm-cache CoW clone (<1 s gate)
    let backend = LocalCowBackend::new();
    let sandbox_root = lt_dir.join("sandboxes");
    let t_cow = Instant::now();
    let handle = backend.materialize(&store, &ws_after, root, &sandbox_root)?;
    let cow_clone_ms = t_cow.elapsed().as_secs_f64() * 1000.0;
    let cow_used = handle.cow_used;
    let cow_fallback_warning = handle.fallback_warning.clone();
    let cow_backend = handle.backend_name;
    backend.teardown(handle)?;

    let incremental_gate_passed = incremental_reindex_ms < INCREMENTAL_GATE_MS;
    let cow_clone_gate_passed = cow_clone_ms < COW_CLONE_GATE_MS && cow_used;
    let all_gates_passed = incremental_gate_passed && cow_clone_gate_passed;

    Ok(ScaleBenchReport {
        scale_files,
        total_symbols,
        warm_cache_files,
        cold_index_ms: round2(cold_index_ms),
        incremental_reindex_ms: round2(incremental_reindex_ms),
        incremental_reindexed_files,
        incremental_gate_ms: INCREMENTAL_GATE_MS,
        incremental_gate_passed,
        cow_clone_ms: round2(cow_clone_ms),
        cow_clone_gate_ms: COW_CLONE_GATE_MS,
        cow_clone_gate_passed,
        cow_backend,
        cow_used,
        cow_fallback_warning,
        all_gates_passed,
    })
}

pub fn format_scale_markdown(r: &ScaleBenchReport) -> String {
    let inc_status = if r.incremental_gate_passed { "PASS" } else { "FAIL" };
    let cow_status = if r.cow_clone_gate_passed { "PASS" } else { "FAIL" };
    let overall = if r.all_gates_passed { "PASS" } else { "FAIL" };

    let mut out = String::new();
    out.push_str(&format!(
        "Lattice Scale Speed Gate (**{} files**, **{} symbols**, **{} warm cache files**):\n\n",
        r.scale_files, r.total_symbols, r.warm_cache_files
    ));
    out.push_str("| Metric | Measured | Gate | Status |\n");
    out.push_str("|---|---:|---:|---|\n");
    out.push_str(&format!(
        "| Cold Index (CAS + AST + BM25) | {:.2} ms | - | INFO |\n",
        r.cold_index_ms
    ));
    out.push_str(&format!(
        "| Incremental Re-index ({} file) | {:.2} ms | < {:.0} ms | **{}** |\n",
        r.incremental_reindexed_files, r.incremental_reindex_ms, r.incremental_gate_ms, inc_status
    ));
    out.push_str(&format!(
        "| Warm-Cache CoW Clone (`{}`) | {:.2} ms | < {:.0} ms | **{}** |\n",
        r.cow_backend, r.cow_clone_ms, r.cow_clone_gate_ms, cow_status
    ));
    if let Some(ref warn) = r.cow_fallback_warning {
        out.push_str(&format!("\n> WARNING: {warn}\n"));
    }
    out.push_str(&format!("\n**Overall Speed Gate:** **{overall}**\n"));
    out
}

pub fn run_scale_bench(json: bool, scale_files: usize) -> anyhow::Result<()> {
    let report = compute_scale_bench_report(scale_files)?;
    let md = if json { String::new() } else { format_scale_markdown(&report) };
    print_report(json, &report, &md)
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

#[derive(Debug, Serialize)]
pub struct AbSpeedMetrics {
    pub lt_cold_index_ms: f64,
    pub lt_incremental_reindex_ms: f64,
    pub lt_first_workspace_create_ms: f64,
    pub lt_workspace_create_ms: f64,
    pub semantic_merge_ms: f64,
    pub promotion_gate_ms: f64,
    pub lt_merge_verify_ms: f64,
    pub lt_total_ms: f64,
    pub git_workspace_create_ms: f64,
    pub git_merge_verify_ms: f64,
    pub git_total_ms: f64,
    pub workspace_speedup: f64,
    pub cow_backend: &'static str,
    pub cow_used: bool,
    pub cow_fallback_warning: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct AbTokenMetrics {
    pub mcp_schema_tokens: usize,
    pub lt_tool_call_tokens: usize,
    pub lt_net_session_tokens: usize,
    pub git_raw_session_tokens: usize,
    pub net_tokens_saved: usize,
    pub net_token_reduction_pct: f64,
    pub lt_tool_selection_rate_pct: f64,
    pub schema_hash: String,
    pub prefix_stable_pct: f64,
    pub cache_eligible_pct: f64,
}

#[derive(Debug, Serialize)]
pub struct AbOutcomeMetrics {
    pub merge_attempts: usize,
    pub lt_conflicts: usize,
    pub git_conflicts: usize,
    pub lt_conflict_rate_pct: f64,
    pub git_conflict_rate_pct: f64,
    pub lt_gates_passed: usize,
    pub lt_gate_pass_rate_pct: f64,
    pub git_clean_pass_rate_pct: f64,
}

#[derive(Debug, Serialize)]
pub struct AbBenchReport {
    pub tokenizer: &'static str,
    pub ab_files: usize,
    pub total_symbols: usize,
    pub warm_cache_files: usize,
    pub parallel_agents: usize,
    pub speed: AbSpeedMetrics,
    pub tokens: AbTokenMetrics,
    pub outcomes: AbOutcomeMetrics,
}

fn run_git(cwd: &Path, args: &[&str]) -> anyhow::Result<std::process::Output> {
    let out = Command::new("git")
        .current_dir(cwd)
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(args)
        .output()?;
    Ok(out)
}

fn run_git_checked(cwd: &Path, args: &[&str]) -> anyhow::Result<()> {
    let out = run_git(cwd, args)?;
    if !out.status.success() {
        anyhow::bail!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
    }
    Ok(())
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> anyhow::Result<()> {
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let dst_path = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&entry.path(), &dst_path)?;
        } else if ty.is_file() {
            std::fs::copy(entry.path(), dst_path)?;
        }
    }
    Ok(())
}

fn rich_rust_module(idx: usize) -> String {
    let mut s = format!(
        "pub fn compute_{idx}(x: i32) -> i32 {{\n    let v = helper_{idx}(x);\n    v + aux_{idx}_0(x)\n}}\n\npub fn helper_{idx}(x: i32) -> i32 {{\n    x * 2\n}}\n"
    );
    for k in 0..16 {
        s.push_str(&format!(
            "\npub fn aux_{idx}_{k}(input: i32) -> i32 {{\n    let stage_a = input.wrapping_add({k} + 1);\n    let stage_b = stage_a.wrapping_mul(3);\n    let stage_c = stage_b ^ 0x5A;\n    stage_c.saturating_sub({k})\n}}\n"
        ));
    }
    s
}

fn rich_ts_module(idx: usize) -> String {
    let mut s = format!(
        "export function handle_{idx}(n: number): number {{\n  return transform_{idx}(n) + auxTs{idx}_0(n);\n}}\n\nexport function transform_{idx}(n: number): number {{\n  return n * 3;\n}}\n"
    );
    for k in 0..16 {
        s.push_str(&format!(
            "\nexport function auxTs{idx}_{k}(value: number): number {{\n  const stepA = value + {k} + 1;\n  const stepB = stepA * 2;\n  const stepC = stepB - {k};\n  return stepC;\n}}\n"
        ));
    }
    s
}

fn rich_py_module(idx: usize) -> String {
    let mut s = format!(
        "def process_{idx}(val: int) -> int:\n    return normalize_{idx}(val) + aux_py_{idx}_0(val)\n\ndef normalize_{idx}(val: int) -> int:\n    return val * 2\n"
    );
    for k in 0..16 {
        s.push_str(&format!(
            "\ndef aux_py_{idx}_{k}(val: int) -> int:\n    step_a = val + {k} + 1\n    step_b = step_a * 3\n    step_c = step_b - {k}\n    return step_c\n"
        ));
    }
    s
}

fn generate_ab_repo(root: &Path, ab_files: usize) -> anyhow::Result<usize> {
    let (_, warm_cache_files) = generate_scale_repo(root, ab_files)?;

    // Enrich the primary multi-language modules so raw file reads reflect realistic
    // ~500-900 token source files rather than tiny 3-line stubs.
    let rs_path = root.join("crates/mod_000/src/file_0000.rs");
    if rs_path.exists() {
        std::fs::write(&rs_path, rich_rust_module(0))?;
    }
    let ts_path = root.join("packages/pkg_000/src/file_0001.ts");
    if ts_path.exists() {
        std::fs::write(&ts_path, rich_ts_module(1))?;
    }
    let py_path = root.join("services/svc_000/file_0002.py");
    if py_path.exists() {
        std::fs::write(&py_path, rich_py_module(2))?;
    }
    for i in 4..12.min(ab_files) {
        if i % 4 == 0 {
            let bucket = i / 25;
            let p = root
                .join("crates")
                .join(format!("mod_{bucket:03}"))
                .join("src")
                .join(format!("file_{i:04}.rs"));
            if p.exists() {
                std::fs::write(&p, rich_rust_module(i))?;
            }
        }
    }

    std::fs::write(
        root.join(".gitignore"),
        ".lt/\ntarget/\nnode_modules/\nworktrees/\n",
    )?;
    Ok(warm_cache_files)
}

fn call_mcp_tool(
    server: &McpServer,
    id: u64,
    name: &str,
    arguments: serde_json::Value,
) -> anyhow::Result<String> {
    let resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(id)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": name,
                "arguments": arguments
            })),
        })
        .ok_or_else(|| anyhow::anyhow!("MCP returned no response for {name}"))?;

    if let Some(err) = resp.error {
        anyhow::bail!("MCP error for {name}: {err}");
    }
    let text = resp
        .result
        .as_ref()
        .and_then(|r| r.get("content"))
        .and_then(|c| c.as_array())
        .and_then(|a| a.first())
        .and_then(|item| item.get("text"))
        .and_then(|t| t.as_str())
        .unwrap_or("")
        .to_string();
    Ok(text)
}

pub fn compute_ab_bench_report(ab_files: usize) -> anyhow::Result<AbBenchReport> {
    let parallel_agents = 3usize;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let lt_dir = root.join(".lt");
    std::fs::create_dir_all(&lt_dir)?;

    let warm_cache_files = generate_ab_repo(root, ab_files)?;

    // Initialize clean Git repository on `main`
    run_git_checked(root, &["init", "-b", "main"])?;
    run_git_checked(root, &["config", "user.email", "bench@lattice.local"])?;
    run_git_checked(root, &["config", "user.name", "Lattice Bench"])?;
    run_git_checked(root, &["add", "."])?;
    run_git_checked(root, &["commit", "-m", "initial repository"])?;

    // 1. Arm A (`lt`) Indexing: cold index + incremental single-file re-index
    let t_cold = Instant::now();
    let store = WorkspaceStore::open(&lt_dir)?;
    let _main_ws = store.create_workspace(root, "coordinator", Some("main-ws"))?;
    let lt_cold_index_ms = t_cold.elapsed().as_secs_f64() * 1000.0;
    let total_symbols = store.index_stats()?.symbols_count;

    // Incremental single-file re-index check on a non-target file, then restore
    let inc_file = root.join("crates/mod_000/src/file_0004.rs");
    let inc_orig = if inc_file.exists() {
        Some(std::fs::read_to_string(&inc_file)?)
    } else {
        None
    };
    let lt_incremental_reindex_ms = if let Some(ref orig) = inc_orig {
        let mut patched = orig.clone();
        patched.push_str("\npub fn incremental_probe() -> i32 { 42 }\n");
        std::fs::write(&inc_file, patched)?;
        let t_inc = Instant::now();
        let _ = store.snapshot_directory(root)?;
        let elapsed = t_inc.elapsed().as_secs_f64() * 1000.0;
        std::fs::write(&inc_file, orig)?;
        let _ = store.snapshot_directory(root)?;
        elapsed
    } else {
        0.0
    };

    // 2. Parallel Workspace Creation (3 concurrent agents)
    // First materialize `main-ws` once to warm the base CoW snapshot (`_base_<tree>`),
    // then measure 3x parallel workspace creation via 1-syscall directory CoW.
    let agent_ids = ["agent-alpha", "agent-beta", "agent-gamma"];
    let backend = LocalCowBackend::new();
    let sandbox_root = lt_dir.join("sandboxes");

    let t_first_ws = Instant::now();
    let main_handle = backend.materialize(&store, &_main_ws, root, &sandbox_root)?;
    backend.teardown(main_handle)?;
    let lt_first_workspace_create_ms = t_first_ws.elapsed().as_secs_f64() * 1000.0;

    let t_lt_ws = Instant::now();
    let mut lt_handles = Vec::with_capacity(parallel_agents);
    for agent in &agent_ids {
        let ws = store.create_workspace(root, agent, Some(agent))?;
        let handle = backend.materialize(&store, &ws, root, &sandbox_root)?;
        lt_handles.push(((*agent).to_string(), handle));
    }
    let lt_workspace_create_ms = t_lt_ws.elapsed().as_secs_f64() * 1000.0;
    let cow_used = lt_handles.iter().all(|(_, h)| h.cow_used);
    let cow_backend = lt_handles
        .first()
        .map(|(_, h)| h.backend_name)
        .unwrap_or("unknown");
    let cow_fallback_warning = lt_handles
        .iter()
        .find_map(|(_, h)| h.fallback_warning.clone());

    // Arm B (`git worktree`) + warm cache copy
    let worktrees_root = root.join("worktrees");
    std::fs::create_dir_all(&worktrees_root)?;
    let target_src = root.join("target");
    let node_modules_src = root.join("node_modules");

    let t_git_ws = Instant::now();
    let mut wt_paths = Vec::with_capacity(parallel_agents);
    for (idx, agent) in agent_ids.iter().enumerate() {
        let wt_path = worktrees_root.join(agent);
        let branch = format!("wt-{idx}");
        let wt_str = wt_path.to_string_lossy().to_string();
        run_git_checked(root, &["worktree", "add", "-b", &branch, &wt_str, "main"])?;
        if target_src.exists() {
            copy_dir_recursive(&target_src, &wt_path.join("target"))?;
        }
        if node_modules_src.exists() {
            copy_dir_recursive(&node_modules_src, &wt_path.join("node_modules"))?;
        }
        wt_paths.push((branch, wt_path));
    }
    let git_workspace_create_ms = t_git_ws.elapsed().as_secs_f64() * 1000.0;

    // 3. Token Saving & KV Prefix-Cache Telemetry (real MCP server + tiktoken o200k_base)
    let server = McpServer::with_root(root);
    let tools_list_resp = server
        .handle_request(JsonRpcRequest {
            jsonrpc: "2.0".to_string(),
            id: Some(json!(1)),
            method: "tools/list".to_string(),
            params: None,
        })
        .ok_or_else(|| anyhow::anyhow!("tools/list returned no response"))?;
    let schema_json = serde_json::to_string(&tools_list_resp.result)?;
    let mcp_schema_tokens = count_bpe_tokens(&schema_json);
    let schema_hash = McpServer::tools_schema_hash();

    let tasks = [
        ("agent-alpha", "compute_0", "crates/mod_000/src/file_0000.rs"),
        ("agent-beta", "handle_1", "packages/pkg_000/src/file_0001.ts"),
        ("agent-gamma", "process_2", "services/svc_000/file_0002.py"),
    ];

    let mut lt_tool_call_tokens = 0usize;
    let mut lt_successful_tasks = 0usize;
    let mut git_raw_session_tokens = 0usize;

    for (idx, (ws_id, sym, rel_file)) in tasks.iter().enumerate() {
        let find_txt = call_mcp_tool(
            &server,
            (idx as u64) * 2 + 10,
            "lt_find_symbols",
            json!({ "query": sym, "limit": 5 }),
        )?;
        let slice_txt = call_mcp_tool(
            &server,
            (idx as u64) * 2 + 11,
            "lt_get_token_slice",
            json!({ "symbol_name": sym, "workspace_id": ws_id, "budget_tokens": 400 }),
        )?;
        lt_tool_call_tokens += count_bpe_tokens(&find_txt) + count_bpe_tokens(&slice_txt);
        if !find_txt.is_empty() && !slice_txt.is_empty() {
            lt_successful_tasks += 1;
        }

        // Plain `git worktree` + `read_file`: agent reads target file + sibling module file
        let target_src_txt = std::fs::read_to_string(root.join(rel_file))?;
        git_raw_session_tokens += count_bpe_tokens(&target_src_txt);
        let sibling_path = root.join(format!("crates/mod_000/src/file_{:04}.rs", (idx + 1) * 4));
        if sibling_path.exists() {
            let sibling_txt = std::fs::read_to_string(&sibling_path)?;
            git_raw_session_tokens += count_bpe_tokens(&sibling_txt);
        }
    }

    let lt_net_session_tokens = mcp_schema_tokens + lt_tool_call_tokens;
    let net_tokens_saved = git_raw_session_tokens.saturating_sub(lt_net_session_tokens);
    let net_token_reduction_pct = if git_raw_session_tokens > 0 {
        round2(100.0 * net_tokens_saved as f64 / git_raw_session_tokens as f64)
    } else {
        0.0
    };
    let lt_tool_selection_rate_pct = round2(100.0 * lt_successful_tasks as f64 / tasks.len() as f64);

    // Read KV prefix-cache telemetry from `.lt/metrics.jsonl`
    let metrics_path = lt_dir.join("metrics.jsonl");
    let mut total_events = 0usize;
    let mut prefix_stable_events = 0usize;
    let mut cache_eligible_events = 0usize;
    if let Ok(metrics_raw) = std::fs::read_to_string(&metrics_path) {
        for line in metrics_raw.lines() {
            if let Ok(ev) = serde_json::from_str::<MetricEvent>(line.trim()) {
                total_events += 1;
                if ev.prefix_stable {
                    prefix_stable_events += 1;
                }
                if ev.cache_hit_eligible {
                    cache_eligible_events += 1;
                }
            }
        }
    }
    let prefix_stable_pct = if total_events > 0 {
        round2(100.0 * prefix_stable_events as f64 / total_events as f64)
    } else {
        100.0
    };
    let cache_eligible_pct = if total_events > 0 {
        round2(100.0 * cache_eligible_events as f64 / total_events as f64)
    } else {
        0.0
    };

    // 4. Parallel-Agent Outcomes: Disjoint Symbol Edits in Same Files + Formatter Churn
    let rs_rel = "crates/mod_000/src/file_0000.rs";
    let ts_rel = "packages/pkg_000/src/file_0001.ts";

    let apply_alpha_edits = |base_dir: &Path| -> anyhow::Result<()> {
        let rs_p = base_dir.join(rs_rel);
        let src = std::fs::read_to_string(&rs_p)?;
        let edited = src
            .replace(
                "pub fn compute_0(x: i32) -> i32 {\n    let v = helper_0(x);\n    v + aux_0_0(x)\n}",
                "pub fn compute_0(x: i32) -> i32 {\n    let v = helper_0(x);\n    v + aux_0_0(x) + 10\n}",
            )
            // Formatter churn on inter-symbol boundary
            .replace("\npub fn helper_0", "\n// section: helper\npub fn helper_0");
        std::fs::write(&rs_p, edited)?;
        Ok(())
    };

    let apply_beta_edits = |base_dir: &Path| -> anyhow::Result<()> {
        let rs_p = base_dir.join(rs_rel);
        let rs_src = std::fs::read_to_string(&rs_p)?;
        let rs_edited = rs_src
            .replace(
                "pub fn helper_0(x: i32) -> i32 {\n    x * 2\n}",
                "pub fn helper_0(x: i32) -> i32 {\n    x * 4\n}",
            )
            // Formatter churn on inter-symbol boundary
            .replace("\npub fn helper_0", "\n// --- helper ---\npub fn helper_0");
        std::fs::write(&rs_p, rs_edited)?;

        let ts_p = base_dir.join(ts_rel);
        let ts_src = std::fs::read_to_string(&ts_p)?;
        let ts_edited = ts_src
            .replace(
                "export function handle_1(n: number): number {\n  return transform_1(n) + auxTs1_0(n);\n}",
                "export function handle_1(n: number): number {\n  return transform_1(n) + auxTs1_0(n) + 5;\n}",
            )
            .replace("\nexport function transform_1", "\n// section: transform\nexport function transform_1");
        std::fs::write(&ts_p, ts_edited)?;
        Ok(())
    };

    let apply_gamma_edits = |base_dir: &Path| -> anyhow::Result<()> {
        let ts_p = base_dir.join(ts_rel);
        let ts_src = std::fs::read_to_string(&ts_p)?;
        let ts_edited = ts_src
            .replace(
                "export function transform_1(n: number): number {\n  return n * 3;\n}",
                "export function transform_1(n: number): number {\n  return n * 5;\n}",
            )
            .replace("\nexport function transform_1", "\n// --- transform ---\nexport function transform_1");
        std::fs::write(&ts_p, ts_edited)?;
        Ok(())
    };

    // Apply edits inside `lt` sandboxes, snapshot, verify (`PromotionGate`), and Semantic Merge
    apply_alpha_edits(&lt_handles[0].1.root_dir)?;
    apply_beta_edits(&lt_handles[1].1.root_dir)?;
    apply_gamma_edits(&lt_handles[2].1.root_dir)?;

    for (ws_id, handle) in &lt_handles {
        let _ = store.record_snapshot(&handle.root_dir, ws_id, "agent edit")?;
    }

    let t_promo = Instant::now();
    let mut lt_gates_passed = 0usize;
    for (ws_id, _) in &lt_handles {
        let (gate, _) = verify_workspace(&store, &backend, root, ws_id, "true")?;
        if gate.passed {
            lt_gates_passed += 1;
        }
    }
    let promotion_gate_ms = t_promo.elapsed().as_secs_f64() * 1000.0;

    let t_merge = Instant::now();
    let mut lt_conflicts = 0usize;
    for (ws_id, _) in &lt_handles {
        if store.merge_workspaces("main-ws", ws_id, None).is_err() {
            lt_conflicts += 1;
        }
    }
    let semantic_merge_ms = t_merge.elapsed().as_secs_f64() * 1000.0;
    let lt_merge_verify_ms = promotion_gate_ms + semantic_merge_ms;

    for (_, handle) in lt_handles {
        let _ = backend.teardown(handle);
    }

    // Apply identical edits inside `git worktree`s, commit, and `git merge`
    apply_alpha_edits(&wt_paths[0].1)?;
    apply_beta_edits(&wt_paths[1].1)?;
    apply_gamma_edits(&wt_paths[2].1)?;

    for (idx, (_, wt_path)) in wt_paths.iter().enumerate() {
        run_git_checked(wt_path, &["add", "."])?;
        run_git_checked(wt_path, &["commit", "-m", &format!("agent {idx} edit")])?;
    }

    let t_git_mv = Instant::now();
    let mut git_conflicts = 0usize;
    let mut git_clean_passes = 0usize;
    for (branch, _) in &wt_paths {
        let merge_out = run_git(root, &["merge", "--no-edit", branch])?;
        if merge_out.status.success() {
            let check = Command::new("true").current_dir(root).status()?;
            if check.success() {
                git_clean_passes += 1;
            }
        } else {
            git_conflicts += 1;
            let _ = run_git(root, &["merge", "--abort"]);
        }
    }
    let git_merge_verify_ms = t_git_mv.elapsed().as_secs_f64() * 1000.0;

    // Clean up git worktrees
    for (branch, wt_path) in &wt_paths {
        let wt_str = wt_path.to_string_lossy().to_string();
        let _ = run_git(root, &["worktree", "remove", "--force", &wt_str]);
        let _ = run_git(root, &["branch", "-D", branch]);
    }

    let lt_total_ms = lt_cold_index_ms
        + lt_first_workspace_create_ms
        + lt_workspace_create_ms
        + lt_merge_verify_ms;
    let git_total_ms = git_workspace_create_ms + git_merge_verify_ms;
    let workspace_speedup = if lt_workspace_create_ms > 0.0 {
        round2(git_workspace_create_ms / lt_workspace_create_ms)
    } else {
        1.0
    };

    let merge_attempts = parallel_agents;
    let lt_conflict_rate_pct = round2(100.0 * lt_conflicts as f64 / merge_attempts as f64);
    let git_conflict_rate_pct = round2(100.0 * git_conflicts as f64 / merge_attempts as f64);
    let lt_gate_pass_rate_pct = round2(100.0 * lt_gates_passed as f64 / parallel_agents as f64);
    let git_clean_pass_rate_pct = round2(100.0 * git_clean_passes as f64 / parallel_agents as f64);

    Ok(AbBenchReport {
        tokenizer: "tiktoken o200k_base",
        ab_files,
        total_symbols,
        warm_cache_files,
        parallel_agents,
        speed: AbSpeedMetrics {
            lt_cold_index_ms: round2(lt_cold_index_ms),
            lt_incremental_reindex_ms: round2(lt_incremental_reindex_ms),
            lt_first_workspace_create_ms: round2(lt_first_workspace_create_ms),
            lt_workspace_create_ms: round2(lt_workspace_create_ms),
            semantic_merge_ms: round2(semantic_merge_ms),
            promotion_gate_ms: round2(promotion_gate_ms),
            lt_merge_verify_ms: round2(lt_merge_verify_ms),
            lt_total_ms: round2(lt_total_ms),
            git_workspace_create_ms: round2(git_workspace_create_ms),
            git_merge_verify_ms: round2(git_merge_verify_ms),
            git_total_ms: round2(git_total_ms),
            workspace_speedup,
            cow_backend,
            cow_used,
            cow_fallback_warning,
        },
        tokens: AbTokenMetrics {
            mcp_schema_tokens,
            lt_tool_call_tokens,
            lt_net_session_tokens,
            git_raw_session_tokens,
            net_tokens_saved,
            net_token_reduction_pct,
            lt_tool_selection_rate_pct,
            schema_hash,
            prefix_stable_pct,
            cache_eligible_pct,
        },
        outcomes: AbOutcomeMetrics {
            merge_attempts,
            lt_conflicts,
            git_conflicts,
            lt_conflict_rate_pct,
            git_conflict_rate_pct,
            lt_gates_passed,
            lt_gate_pass_rate_pct,
            git_clean_pass_rate_pct,
        },
    })
}

pub fn format_ab_markdown(r: &AbBenchReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "## Lattice Parallel-Agent A/B Benchmark (`lt` vs. `git worktree` + raw file reads)\n\n"
    ));
    out.push_str(&format!(
        "Repo: **{} files** (**{} symbols**, **{} warm cache files**) | Parallel Agents: **{}** | Tokenizer: `{}`\n\n",
        r.ab_files, r.total_symbols, r.warm_cache_files, r.parallel_agents, r.tokenizer
    ));

    out.push_str("### 1. Speed (Wall-Clock)\n\n");
    out.push_str("| Stage | Lattice (`lt`) | `git worktree` | Notes |\n");
    out.push_str("|---|---:|---:|---|\n");
    out.push_str(&format!(
        "| Cold Index (CAS + AST + BM25) | {:.2} ms | - | Persistent `.lt/` index |\n",
        r.speed.lt_cold_index_ms
    ));
    out.push_str(&format!(
        "| Incremental Re-index (1 file) | {:.2} ms | - | Stat Cache + AST delta |\n",
        r.speed.lt_incremental_reindex_ms
    ));
    out.push_str(&format!(
        "| 1st Workspace + Base CoW Snapshot | {:.2} ms | - | One-time `_base_` tree materialization |\n",
        r.speed.lt_first_workspace_create_ms
    ));
    out.push_str(&format!(
        "| Parallel Workspace Create ({}x, warm cache) | {:.2} ms | {:.2} ms | **{:.1}x faster** (`{}`) |\n",
        r.parallel_agents,
        r.speed.lt_workspace_create_ms,
        r.speed.git_workspace_create_ms,
        r.speed.workspace_speedup,
        r.speed.cow_backend
    ));
    out.push_str(&format!(
        "| Semantic Merge ({}x AST merge) | {:.2} ms | {:.2} ms | Pure `merge_workspaces` vs. `git merge` |\n",
        r.parallel_agents, r.speed.semantic_merge_ms, r.speed.git_merge_verify_ms
    ));
    out.push_str(&format!(
        "| PromotionGate Verify ({}x sandbox) | {:.2} ms | - | Sandboxed `verify_workspace` attestation |\n",
        r.parallel_agents, r.speed.promotion_gate_ms
    ));
    out.push_str(&format!(
        "| **Total End-to-End** | **{:.2} ms** | **{:.2} ms** | Includes cold index, base snapshot, and {}x `PromotionGate` for `lt` |\n\n",
        r.speed.lt_total_ms, r.speed.git_total_ms, r.parallel_agents
    ));

    out.push_str("### 2. Token Saving & KV Prefix Cache (`o200k_base`)\n\n");
    out.push_str("| Metric | Lattice (`lt`) | `git worktree` + raw reads |\n");
    out.push_str("|---|---:|---:|\n");
    out.push_str(&format!(
        "| Static `tools/list` Schema Overhead | {} tokens | 0 tokens |\n",
        r.tokens.mcp_schema_tokens
    ));
    out.push_str(&format!(
        "| Retrieval Payloads ({} agent tasks) | {} tokens | {} tokens |\n",
        r.parallel_agents, r.tokens.lt_tool_call_tokens, r.tokens.git_raw_session_tokens
    ));
    out.push_str(&format!(
        "| **Net Session Tokens** | **{} tokens** | **{} tokens** (**-{} / -{:.1}%**) |\n",
        r.tokens.lt_net_session_tokens,
        r.tokens.git_raw_session_tokens,
        r.tokens.net_tokens_saved,
        r.tokens.net_token_reduction_pct
    ));
    out.push_str(&format!(
        "| `lt` Tool-Selection Rate | {:.1}% | - |\n",
        r.tokens.lt_tool_selection_rate_pct
    ));
    out.push_str(&format!(
        "| KV Prefix-Cache Stability (`{}`) | {:.1}% stable ({:.1}% cache-eligible) | - |\n\n",
        r.tokens.schema_hash, r.tokens.prefix_stable_pct, r.tokens.cache_eligible_pct
    ));

    out.push_str("### 3. Parallel-Agent Outcomes (Disjoint Symbol Edits + Formatter Churn)\n\n");
    out.push_str("| Outcome | Lattice (`lt`) | `git worktree` |\n");
    out.push_str("|---|---:|---:|\n");
    out.push_str(&format!(
        "| Merge Conflicts ({} merges) | {} ({:.1}%) | {} ({:.1}%) |\n",
        r.outcomes.merge_attempts,
        r.outcomes.lt_conflicts,
        r.outcomes.lt_conflict_rate_pct,
        r.outcomes.git_conflicts,
        r.outcomes.git_conflict_rate_pct
    ));
    out.push_str(&format!(
        "| Clean `PromotionGate` / Merge Pass Rate | {}/{} ({:.1}%) | {:.1}% |\n",
        r.outcomes.lt_gates_passed,
        r.parallel_agents,
        r.outcomes.lt_gate_pass_rate_pct,
        r.outcomes.git_clean_pass_rate_pct
    ));

    if let Some(ref warn) = r.speed.cow_fallback_warning {
        out.push_str(&format!("\n> WARNING: {warn}\n"));
    }
    out
}

pub fn run_ab_bench(json: bool, ab_files: usize) -> anyhow::Result<()> {
    let report = compute_ab_bench_report(ab_files)?;
    let md = if json { String::new() } else { format_ab_markdown(&report) };
    print_report(json, &report, &md)
}
