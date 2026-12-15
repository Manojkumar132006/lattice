use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

/// A single telemetry record appended to `.lt/metrics.jsonl`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricEvent {
    pub tool: String,
    pub target: String,
    pub raw_tokens: usize,
    pub served_tokens: usize,
    pub saved_tokens: usize,
    pub latency_ms: u64,
    #[serde(default)]
    pub schema_hash: String,
    #[serde(default)]
    pub prefix_stable: bool,
    #[serde(default)]
    pub cache_hit_eligible: bool,
}

/// Appends a `MetricEvent` to `<repo_root>/.lt/metrics.jsonl` if `.lt/` exists.
pub fn record_metric(repo_root: &Path, event: &MetricEvent) {
    let lt_dir = repo_root.join(".lt");
    if !lt_dir.exists() {
        return;
    }
    let metrics_path = lt_dir.join("metrics.jsonl");
    if let Ok(mut file) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(metrics_path)
    {
        if let Ok(line) = serde_json::to_string(event) {
            let _ = writeln!(file, "{line}");
        }
    }
}
