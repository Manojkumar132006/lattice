# Lattice Benchmarks & Telemetry

All numbers below are measured directly on this repository using `lt bench` (`tiktoken-rs` `o200k_base` BPE tokenizer — no `bytes/4` estimates) and automatically updated on pushes to `main` by [`.github/workflows/metrics.yml`](../../.github/workflows/metrics.yml).

## Latest Measured Results

<!-- LATTICE_METRICS_START -->
Measured with `tiktoken o200k_base` across **44 files** (**439 symbols**):

| Crate / Group | Files | Symbols | Raw Tokens | Skeleton Tokens | Token Cut | Parse Time |
|---|---:|---:|---:|---:|---:|---:|
| `Formula` | 1 | 2 | 404 | 400 | **-1.0%** | 19.86 ms |
| `lt-ast` | 8 | 57 | 17823 | 3092 | **-82.7%** | 52.47 ms |
| `lt-cli` | 14 | 101 | 38813 | 5182 | **-86.6%** | 108.51 ms |
| `lt-core` | 1 | 24 | 1762 | 1699 | **-3.6%** | 4.28 ms |
| `lt-git` | 2 | 17 | 2587 | 921 | **-64.4%** | 9.70 ms |
| `lt-mcp` | 3 | 35 | 14899 | 1434 | **-90.4%** | 42.09 ms |
| `lt-sandbox` | 2 | 40 | 9771 | 2189 | **-77.6%** | 27.34 ms |
| `lt-server` | 2 | 22 | 2684 | 1153 | **-57.0%** | 7.90 ms |
| `lt-store` | 11 | 141 | 27383 | 6626 | **-75.8%** | 78.41 ms |
| **Total** | **44** | **439** | **116126** | **22696** | **-80.5%** | **350.55 ms** |

**Stat Cache Snapshot:** cold `157.14 ms` → warm `2.29 ms` (**68.7x faster**)
<!-- LATTICE_METRICS_END -->

## Methodology

1. **Tokenization (`o200k_base`):** Every source file supported by `lt-ast` is tokenized twice with `tiktoken-rs` (`o200k_base`) — once on the full raw source (`Raw Tokens`) and once on the Tree-sitter skeleton (`Skeleton Tokens`).
2. **Stat Cache Snapshot:** Measures `WorkspaceStore::snapshot_directory` after clearing `.lt/stat_cache.json` (cold) vs. immediately re-running with the populated Stat Cache (warm).
3. **Live Agent Session Telemetry (`lt metrics`):** Every `lt-mcp` tool call (`lt_workspace_snapshot`, `lt_get_symbol_skeleton`, `lt_get_token_slice`, `lt_semantic_diff`) appends a local `MetricEvent` to `.lt/metrics.jsonl` (gitignored) so developers can run `lt metrics` to see exact tokens saved in their own coding sessions.
