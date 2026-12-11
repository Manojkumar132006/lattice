# Lattice Benchmarks & Telemetry

All numbers below are measured directly on this repository using `lt bench` (`tiktoken-rs` `o200k_base` BPE tokenizer — no `bytes/4` estimates) and automatically updated on pushes to `main` by [`.github/workflows/metrics.yml`](../../.github/workflows/metrics.yml).

## Latest Measured Results

<!-- LATTICE_METRICS_START -->
Measured with `tiktoken o200k_base` across **33 files** (**218 symbols**):

| Crate / Group | Files | Symbols | Raw Tokens | Skeleton Tokens | Token Cut | Parse Time |
|---|---:|---:|---:|---:|---:|---:|
| `Formula` | 1 | 2 | 199 | 179 | **-10.1%** | 67.98 ms |
| `lt-ast` | 7 | 34 | 11521 | 1930 | **-83.2%** | 205.42 ms |
| `lt-cli` | 11 | 57 | 20686 | 2963 | **-85.7%** | 355.39 ms |
| `lt-core` | 1 | 24 | 1762 | 1699 | **-3.6%** | 28.54 ms |
| `lt-git` | 1 | 3 | 154 | 83 | **-46.1%** | 18.60 ms |
| `lt-mcp` | 3 | 19 | 5121 | 816 | **-84.1%** | 91.46 ms |
| `lt-sandbox` | 2 | 19 | 2673 | 1011 | **-62.2%** | 53.89 ms |
| `lt-store` | 7 | 60 | 12522 | 3276 | **-73.8%** | 212.34 ms |
| **Total** | **33** | **218** | **54638** | **11957** | **-78.1%** | **1033.61 ms** |

**Stat Cache Snapshot:** cold `12.52 ms` → warm `3.84 ms` (**3.3x faster**)
<!-- LATTICE_METRICS_END -->

## Methodology

1. **Tokenization (`o200k_base`):** Every source file supported by `lt-ast` is tokenized twice with `tiktoken-rs` (`o200k_base`) — once on the full raw source (`Raw Tokens`) and once on the Tree-sitter skeleton (`Skeleton Tokens`).
2. **Stat Cache Snapshot:** Measures `WorkspaceStore::snapshot_directory` after clearing `.lt/stat_cache.json` (cold) vs. immediately re-running with the populated Stat Cache (warm).
3. **Live Agent Session Telemetry (`lt metrics`):** Every `lt-mcp` tool call (`lt_workspace_snapshot`, `lt_get_symbol_skeleton`, `lt_get_token_slice`, `lt_semantic_diff`) appends a local `MetricEvent` to `.lt/metrics.jsonl` (gitignored) so developers can run `lt metrics` to see exact tokens saved in their own coding sessions.
