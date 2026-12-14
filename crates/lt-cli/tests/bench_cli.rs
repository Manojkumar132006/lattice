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
