use std::process::Command;

#[test]
fn lt_bench_json_and_metrics_cli_work() {
    let dir = tempfile::tempdir().unwrap();
    let src_dir = dir.path().join("crates").join("demo").join("src");
    std::fs::create_dir_all(&src_dir).unwrap();
    std::fs::write(
        src_dir.join("lib.rs"),
        r#"
pub fn compute(x: i32, y: i32) -> i32 {
    let a = x * 2;
    let b = y * 3;
    let c = a + b + 42;
    c * 2
}

pub struct Widget {
    pub id: u64,
    pub label: String,
}
"#,
    )
    .unwrap();

    let bin = env!("CARGO_BIN_EXE_lt");

    // 1. `lt bench --json`
    let out = Command::new(bin)
        .current_dir(dir.path())
        .args(["bench", "--json"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "lt bench --json failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["tokenizer"].as_str(), Some("tiktoken o200k_base"));
    assert_eq!(v["total_files"].as_u64(), Some(1));
    assert!(v["total_raw_tokens"].as_u64().unwrap() > v["total_skeleton_tokens"].as_u64().unwrap());

    // 2. `lt metrics` with no telemetry yet
    let out_empty = Command::new(bin)
        .current_dir(dir.path())
        .arg("metrics")
        .output()
        .unwrap();
    assert!(out_empty.status.success());
    assert!(String::from_utf8_lossy(&out_empty.stdout).contains("No MCP telemetry"));

    // 3. `lt metrics` with a recorded metric line
    let lt_dir = dir.path().join(".lt");
    std::fs::create_dir_all(&lt_dir).unwrap();
    std::fs::write(
        lt_dir.join("metrics.jsonl"),
        r#"{"tool":"lt_get_symbol_skeleton","target":"src/lib.rs","raw_tokens":1000,"served_tokens":100,"saved_tokens":900,"latency_ms":3}
"#,
    )
    .unwrap();
    let out_metrics = Command::new(bin)
        .current_dir(dir.path())
        .arg("metrics")
        .output()
        .unwrap();
    assert!(out_metrics.status.success());
    let metrics_stdout = String::from_utf8_lossy(&out_metrics.stdout);
    assert!(metrics_stdout.contains("1000 raw -> 100 served tokens | 900 saved, -90.0%"));

    // 4. `lt metrics` reports KV prefix-cache stability & cache-eligibility signals
    std::fs::write(
        lt_dir.join("metrics.jsonl"),
        concat!(
            r#"{"tool":"lt_get_symbol_skeleton","target":"src/lib.rs","raw_tokens":1000,"served_tokens":100,"saved_tokens":900,"latency_ms":4,"schema_hash":"abc123def456","prefix_stable":true,"cache_hit_eligible":true}"#,
            "\n",
            r#"{"tool":"lt_workspace_snapshot","target":"dev","raw_tokens":0,"served_tokens":0,"saved_tokens":0,"latency_ms":6,"schema_hash":"abc123def456","prefix_stable":true,"cache_hit_eligible":false}"#,
            "\n"
        ),
    )
    .unwrap();
    let out_kv = Command::new(bin)
        .current_dir(dir.path())
        .arg("metrics")
        .output()
        .unwrap();
    assert!(out_kv.status.success());
    let kv_stdout = String::from_utf8_lossy(&out_kv.stdout);
    assert!(
        kv_stdout.contains("KV Prefix Cache: 1/2 cache-eligible (50.0%) | 2/2 prefix-stable"),
        "kv_stdout: {kv_stdout}"
    );
    assert!(
        kv_stdout.contains("avg latency: 5.0 ms"),
        "kv_stdout: {kv_stdout}"
    );
}

#[test]
fn lt_bench_scale_json_and_text_verify_speed_gates() {
    let dir = tempfile::tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_lt");

    // 1. `lt bench --scale --scale-files 120 --json`
    let out_json = Command::new(bin)
        .current_dir(dir.path())
        .args(["bench", "--scale", "--scale-files", "120", "--json"])
        .output()
        .unwrap();
    assert!(
        out_json.status.success(),
        "lt bench --scale --json failed: {}",
        String::from_utf8_lossy(&out_json.stderr)
    );
    let stdout = String::from_utf8(out_json.stdout).unwrap();
    let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(v["scale_files"].as_u64(), Some(120));
    assert_eq!(v["incremental_reindexed_files"].as_u64(), Some(1));
    assert_eq!(v["incremental_gate_ms"].as_f64(), Some(50.0));
    assert_eq!(v["cow_clone_gate_ms"].as_f64(), Some(1000.0));
    assert!(v["cold_index_ms"].as_f64().unwrap() > 0.0);
    assert!(v["incremental_reindex_ms"].as_f64().unwrap() >= 0.0);
    assert!(v["cow_clone_ms"].as_f64().unwrap() >= 0.0);
    assert!(v["incremental_gate_passed"].is_boolean());
    assert!(v["cow_clone_gate_passed"].is_boolean());
    assert!(v["all_gates_passed"].is_boolean());
    assert!(v["warm_cache_files"].as_u64().unwrap() > 0);
    #[cfg(target_os = "macos")]
    {
        assert_eq!(v["cow_used"].as_bool(), Some(true));
        assert!(v["cow_fallback_warning"].is_null());
    }

    // 2. `lt bench --scale --scale-files 120` (Markdown/text output)
    let out_text = Command::new(bin)
        .current_dir(dir.path())
        .args(["bench", "--scale", "--scale-files", "120"])
        .output()
        .unwrap();
    assert!(
        out_text.status.success(),
        "lt bench --scale failed: {}",
        String::from_utf8_lossy(&out_text.stderr)
    );
    let text = String::from_utf8_lossy(&out_text.stdout);
    assert!(text.contains("Scale Speed Gate"));
    assert!(text.contains("Incremental Re-index"));
    assert!(text.contains("Warm-Cache CoW Clone"));
    assert!(text.contains("PASS") || text.contains("FAIL"));
}

#[test]
fn lt_bench_ab_json_and_markdown_compare_lt_vs_git_worktree() {
    let dir = tempfile::tempdir().unwrap();
    let bin = env!("CARGO_BIN_EXE_lt");

    // 1. `lt bench --ab --ab-files 40 --json`
    let out_json = Command::new(bin)
        .current_dir(dir.path())
        .args(["bench", "--ab", "--ab-files", "40", "--json"])
        .output()
        .unwrap();
    assert!(
        out_json.status.success(),
        "lt bench --ab --json failed: {}",
        String::from_utf8_lossy(&out_json.stderr)
    );
    let stdout = String::from_utf8(out_json.stdout).unwrap();
    let v: serde_json::Value = serde_json::from_str(&stdout).unwrap();

    assert_eq!(v["ab_files"].as_u64(), Some(40));
    assert_eq!(v["tokenizer"].as_str(), Some("tiktoken o200k_base"));
    assert!(v["parallel_agents"].as_u64().unwrap() >= 2);
    assert!(v["speed"]["lt_first_workspace_create_ms"].as_f64().unwrap() > 0.0);
    assert!(v["speed"]["lt_workspace_create_ms"].as_f64().unwrap() > 0.0);
    assert!(v["speed"]["semantic_merge_ms"].as_f64().unwrap() > 0.0);
    assert!(v["speed"]["promotion_gate_ms"].as_f64().unwrap() > 0.0);
    assert!(v["speed"]["lt_merge_verify_ms"].as_f64().unwrap() > 0.0);
    assert!(v["speed"]["lt_total_ms"].as_f64().unwrap() > 0.0);
    assert!(v["speed"]["git_total_ms"].as_f64().unwrap() > 0.0);
    assert!(v["tokens"]["mcp_schema_tokens"].as_u64().unwrap() > 0);
    assert!(v["tokens"]["lt_net_session_tokens"].as_u64().unwrap() > 0);
    assert!(v["tokens"]["git_raw_session_tokens"].as_u64().unwrap() > 0);
    assert!(
        v["tokens"]["lt_net_session_tokens"].as_u64().unwrap()
            < v["tokens"]["git_raw_session_tokens"].as_u64().unwrap()
    );
    assert!(v["tokens"]["prefix_stable_pct"].as_f64().unwrap() > 0.0);
    assert!(!v["tokens"]["schema_hash"].as_str().unwrap().is_empty());
    assert_eq!(v["outcomes"]["lt_conflict_rate_pct"].as_f64(), Some(0.0));
    assert!(v["outcomes"]["git_conflict_rate_pct"].as_f64().unwrap() > 0.0);
    assert_eq!(v["outcomes"]["lt_gate_pass_rate_pct"].as_f64(), Some(100.0));

    // 2. `lt bench --ab --ab-files 40` (Markdown output)
    let out_text = Command::new(bin)
        .current_dir(dir.path())
        .args(["bench", "--ab", "--ab-files", "40"])
        .output()
        .unwrap();
    assert!(
        out_text.status.success(),
        "lt bench --ab failed: {}",
        String::from_utf8_lossy(&out_text.stderr)
    );
    let text = String::from_utf8_lossy(&out_text.stdout);
    assert!(text.contains("Parallel-Agent A/B Benchmark"));
    assert!(text.contains("git worktree"));
    assert!(text.contains("o200k_base"));
    assert!(text.contains("Semantic Merge"));
    assert!(text.contains("PromotionGate"));
}
