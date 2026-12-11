# Lattice Benchmarks & Telemetry

All numbers below are measured directly on this repository using `lt bench` (`tiktoken-rs` `o200k_base` BPE tokenizer — no `bytes/4` estimates) and automatically updated on pushes to `main` by [`.github/workflows/metrics.yml`](../../.github/workflows/metrics.yml).

## Latest Measured Results

<!-- LATTICE_METRICS_START -->
Measured with `tiktoken o200k_base` across **26 files** (**158 symbols**):

| Crate / Group | Files | Symbols | Raw Tokens | Skeleton Tokens | Token Cut | Parse Time |
|---|---:|---:|---:|---:|---:|---:|
| `lt-ast` | 7 | 34 | 11521 | 1930 | **-83.2%** | 119.30 ms |
| `lt-cli` | 7 | 22 | 11072 | 1519 | **-86.3%** | 115.17 ms |
| `lt-core` | 1 | 23 | 1618 | 1555 | **-3.9%** | 15.86 ms |
| `lt-git` | 1 | 3 | 154 | 83 | **-46.1%** | 9.66 ms |
| `lt-mcp` | 3 | 19 | 5121 | 816 | **-84.1%** | 53.98 ms |
| `lt-store` | 7 | 57 | 11850 | 3015 | **-74.6%** | 122.39 ms |
| **Total** | **26** | **158** | **41336** | **8918** | **-78.4%** | **436.36 ms** |

**Stat Cache Snapshot:** cold `22.90 ms` → warm `6.98 ms` (**3.3x faster**)
<!-- LATTICE_METRICS_END -->

## Methodology

1. **Tokenization (`o200k_base`):** Every source file supported by `lt-ast` is tokenized twice with `tiktoken-rs` (`o200k_base`) — once on the full raw source (`Raw Tokens`) and once on the Tree-sitter skeleton (`Skeleton Tokens`).
2. **Stat Cache Snapshot:** Measures `WorkspaceStore::snapshot_directory` after clearing `.lt/stat_cache.json` (cold) vs. immediately re-running with the populated Stat Cache (warm).
3. **Live Agent Session Telemetry (`lt metrics`):** Every `lt-mcp` tool call (`lt_workspace_snapshot`, `lt_get_symbol_skeleton`, `lt_get_token_slice`, `lt_semantic_diff`) appends a local `MetricEvent` to `.lt/metrics.jsonl` (gitignored) so developers can run `lt metrics` to see exact tokens saved in their own coding sessions.
