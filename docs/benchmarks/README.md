# Lattice Benchmarks & Telemetry

All numbers below are measured directly on this repository using `lt bench` (`tiktoken-rs` `o200k_base` BPE tokenizer — no `bytes/4` estimates) and automatically updated on pushes to `main` by [`.github/workflows/metrics.yml`](../../.github/workflows/metrics.yml).

## Latest Measured Results

<!-- LATTICE_METRICS_START -->
Measured with `tiktoken o200k_base` across **29 files** (**182 symbols**):

| Crate / Group | Files | Symbols | Raw Tokens | Skeleton Tokens | Token Cut | Parse Time |
|---|---:|---:|---:|---:|---:|---:|
| `lt-ast` | 7 | 34 | 11521 | 1930 | **-83.2%** | 99.62 ms |
| `lt-cli` | 8 | 23 | 12078 | 1651 | **-86.3%** | 109.40 ms |
| `lt-core` | 1 | 24 | 1762 | 1699 | **-3.6%** | 13.87 ms |
| `lt-git` | 1 | 3 | 154 | 83 | **-46.1%** | 8.72 ms |
| `lt-mcp` | 3 | 19 | 5121 | 816 | **-84.1%** | 43.65 ms |
| `lt-sandbox` | 2 | 19 | 2673 | 1011 | **-62.2%** | 25.10 ms |
| `lt-store` | 7 | 60 | 12522 | 3276 | **-73.8%** | 102.68 ms |
| **Total** | **29** | **182** | **45831** | **10466** | **-77.2%** | **403.04 ms** |

**Stat Cache Snapshot:** cold `20.04 ms` → warm `2.59 ms` (**7.7x faster**)
<!-- LATTICE_METRICS_END -->

## Methodology

1. **Tokenization (`o200k_base`):** Every source file supported by `lt-ast` is tokenized twice with `tiktoken-rs` (`o200k_base`) — once on the full raw source (`Raw Tokens`) and once on the Tree-sitter skeleton (`Skeleton Tokens`).
2. **Stat Cache Snapshot:** Measures `WorkspaceStore::snapshot_directory` after clearing `.lt/stat_cache.json` (cold) vs. immediately re-running with the populated Stat Cache (warm).
3. **Live Agent Session Telemetry (`lt metrics`):** Every `lt-mcp` tool call (`lt_workspace_snapshot`, `lt_get_symbol_skeleton`, `lt_get_token_slice`, `lt_semantic_diff`) appends a local `MetricEvent` to `.lt/metrics.jsonl` (gitignored) so developers can run `lt metrics` to see exact tokens saved in their own coding sessions.
