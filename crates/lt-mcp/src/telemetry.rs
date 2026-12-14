use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;
use std::sync::OnceLock;
use tiktoken_rs::{o200k_base, CoreBPE};

static BPE: OnceLock<CoreBPE> = OnceLock::new();

/// Counts exact LLM tokens using OpenAI's `o200k_base` BPE tokenizer.
pub fn count_bpe_tokens(text: &str) -> usize {
    let bpe = BPE.get_or_init(|| o200k_base().expect("load o200k_base BPE"));
    bpe.encode_ordinary(text).len()
}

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
