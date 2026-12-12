# Lattice Benchmarks & Telemetry

All numbers below are measured directly on this repository using `lt bench` (`tiktoken-rs` `o200k_base` BPE tokenizer — no `bytes/4` estimates) and automatically updated on pushes to `main` by [`.github/workflows/metrics.yml`](../../.github/workflows/metrics.yml).

## Latest Measured Results

<!-- LATTICE_METRICS_START -->
Measured with `tiktoken o200k_base` across **36 files** (**256 symbols**):

| Crate / Group | Files | Symbols | Raw Tokens | Skeleton Tokens | Token Cut | Parse Time |
|---|---:|---:|---:|---:|---:|---:|
| `Formula` | 1 | 2 | 404 | 400 | **-1.0%** | 66.55 ms |
| `lt-ast` | 7 | 34 | 11521 | 1930 | **-83.2%** | 184.36 ms |
| `lt-cli` | 11 | 57 | 20727 | 2933 | **-85.8%** | 317.76 ms |
| `lt-core` | 1 | 24 | 1762 | 1699 | **-3.6%** | 25.93 ms |
| `lt-git` | 2 | 17 | 2587 | 921 | **-64.4%** | 47.73 ms |
| `lt-mcp` | 3 | 21 | 6703 | 991 | **-85.2%** | 91.60 ms |
| `lt-sandbox` | 2 | 19 | 2673 | 1011 | **-62.2%** | 48.67 ms |
| `lt-server` | 2 | 22 | 2684 | 1153 | **-57.0%** | 49.42 ms |
| `lt-store` | 7 | 60 | 12522 | 3276 | **-73.8%** | 190.07 ms |
| **Total** | **36** | **256** | **61583** | **14314** | **-76.8%** | **1022.09 ms** |

**Stat Cache Snapshot:** cold `10.68 ms` → warm `3.45 ms` (**3.1x faster**)
<!-- LATTICE_METRICS_END -->

## Methodology

1. **Tokenization (`o200k_base`):** Every source file supported by `lt-ast` is tokenized twice with `tiktoken-rs` (`o200k_base`) — once on the full raw source (`Raw Tokens`) and once on the Tree-sitter skeleton (`Skeleton Tokens`).
2. **Stat Cache Snapshot:** Measures `WorkspaceStore::snapshot_directory` after clearing `.lt/stat_cache.json` (cold) vs. immediately re-running with the populated Stat Cache (warm).
3. **Live Agent Session Telemetry (`lt metrics`):** Every `lt-mcp` tool call (`lt_workspace_snapshot`, `lt_get_symbol_skeleton`, `lt_get_token_slice`, `lt_semantic_diff`) appends a local `MetricEvent` to `.lt/metrics.jsonl` (gitignored) so developers can run `lt metrics` to see exact tokens saved in their own coding sessions.
