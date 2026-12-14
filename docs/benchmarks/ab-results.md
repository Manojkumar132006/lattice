# Lattice Parallel-Agent A/B Benchmark Results (`lt` vs. `git worktree`)

This report documents the reproducible end-to-end A/B benchmark comparing **Lattice (`lt`)** against **plain `git worktree` + raw file reads** across speed, net `o200k_base` session tokens (including MCP schema overhead), KV prefix-cache stability, and parallel-agent merge/verification outcomes on a **2,000-file** multi-language codebase.

## Environment & Hardware

| Property | Value |
|---|---|
| Architecture | `arm64` (Apple Silicon) |
| Operating System | macOS `27.0.1` (Build `26A434`, APFS CoW) |
| Rust Toolchain | `rustc 1.89.0` (`29483883e 2025-08-04`) |
| Git | `git version 2.51.0` |
| Tokenizer | `tiktoken-rs` (`o200k_base` BPE) |
| CoW Backend | `local-apfs-cow` (`clonefile`) |

## Reproducible Command

```bash
cargo build --release -p lt-cli
./target/release/lt bench --ab --ab-files 2000
# Machine-readable JSON output:
./target/release/lt bench --ab --ab-files 2000 --json
# Scale speed gate (1,500 files):
./target/release/lt bench --scale
```

## Measured A/B Results (2,000 Files, 4,080 Symbols, 200 Warm Cache Files, 3 Parallel Agents)

### 1. Speed (Wall-Clock)

| Stage | Lattice (`lt`) | `git worktree` | Notes |
|---|---:|---:|---|
| Cold Index (CAS + AST + BM25) | 8,379.38 ms | — | One-time persistent `.lt/` index |
| Incremental Re-index (1 file) | 53.04 ms | — | Binary Stat Cache + AST delta |
| 1st Workspace + Base CoW Snapshot | 375.71 ms | — | One-time `_base_` tree materialization |
| Parallel Workspace Create (3x, warm cache) | **155.44 ms** | 859.13 ms | **5.5x faster** (`local-apfs-cow` 1-syscall directory `clonefile` vs. `git worktree add` + cache copy) |
| Semantic Merge (3x AST merge) | 496.11 ms | 70.19 ms | Pure AST `merge_workspaces` vs. `git merge` |
| PromotionGate Verify (3x sandbox) | 434.96 ms | — | Sandboxed `verify_workspace` attestation |
| **Total End-to-End** | **9,841.60 ms** | **929.32 ms** | Includes one-time cold index, base CoW snapshot, and 3x `PromotionGate` runs for `lt` |

> **Note on Workspace & Cache Scaling:** In the synthetic 2,000-file fixture, warm build caches consist of 200 small files (`target/debug/deps/*.rlib` at 4 KB each and `node_modules/pkg_*/index.js`), so `git worktree` + recursive byte-copy is fast on ~800 KB of cache data. Even on that tiny cache, 1-syscall APFS `clonefile` of the warmed `_base_` tree makes 3x parallel workspace creation **5.5x faster** (`155.44 ms` vs. `859.13 ms`). On larger real-world build caches (hundreds of MBs to multi-GB `target/` and `node_modules/`), APFS `clonefile` CoW cloning remains constant-metadata per directory while byte-copying scales linearly with cache size.

## Measured Scale Speed Gate (1,500 Files, 3,000 Symbols, 200 Warm Cache Files)

| Metric | Measured | Gate | Status |
|---|---:|---:|---|
| Cold Index (CAS + AST + BM25) | 6,239.73 ms | — | INFO |
| Incremental Re-index (1 file) | 44.37 ms | < 50 ms | **PASS** |
| Warm-Cache CoW Clone (`local-apfs-cow`) | 196.84 ms | < 1,000 ms | **PASS** |
| **Overall Speed Gate** | — | — | **PASS** |

### 2. Token Saving & KV Prefix Cache (`o200k_base`)

| Metric | Lattice (`lt`) | `git worktree` + raw reads |
|---|---:|---:|
| Static `tools/list` Schema Overhead | 534 tokens | 0 tokens |
| Retrieval Payloads (3 agent tasks) | 2,870 tokens | 5,395 tokens |
| **Net Session Tokens** | **3,404 tokens** | **5,395 tokens** (**-1,991 / -36.9%**) |
| `lt` Tool-Selection Rate | 100.0% | — |
| KV Prefix-Cache Stability (`2d6f95483067`) | 100.0% stable (100.0% cache-eligible) | — |

### 3. Parallel-Agent Outcomes (Disjoint Symbol Edits + Formatter Churn)

| Outcome | Lattice (`lt`) | `git worktree` |
|---|---:|---:|
| Merge Conflicts (3 merges) | **0 (0.0%)** | 1 (33.3%) |
| Clean `PromotionGate` / Merge Pass Rate | **3/3 (100.0%)** | 66.7% |

## Methodology

1. **Synthetic Multi-Language Repository (`2,000` files):**
   - `lt bench --ab --ab-files 2000` generates 2,000 source files across Rust, TypeScript, Python, and Go (4,080 extracted AST symbols) plus 200 warm build-cache files under `target/debug/deps/` and `node_modules/`, and initializes a clean `git` repository on `main` (`.gitignore` excludes `.lt/`, `target/`, `node_modules/`, `worktrees/`).
2. **Parallel Workspace Isolation (3 Agents: `agent-alpha`, `agent-beta`, `agent-gamma`):**
   - **Arm A (`lt`):** Materializes `main-ws` once to warm the `_base_` CoW snapshot in `.lt/sandbox_bases/`, then creates 3 `AgentWorkspace`s in `.lt/` and materializes each with `LocalCowBackend` (`local-apfs-cow` 1-syscall directory `clonefile`).
   - **Arm B (`git worktree`):** Runs `git worktree add` for 3 branches and copies `target/` and `node_modules/` into each worktree.
3. **Token & Prefix-Cache Measurement (`o200k_base`):**
   - **Arm A (`lt`):** Queries `McpServer` (`tools/list` schema overhead = 534 `o200k_base` tokens, schema hash `2d6f95483067`), then runs `lt_find_symbols` + workspace-biased `lt_get_token_slice` (`budget_tokens: 400`) across 3 agent tasks, reading KV prefix-cache telemetry from `.lt/metrics.jsonl`.
   - **Arm B (`git worktree`):** Measures `o200k_base` tokens for raw file reads of the target source files and sibling module files.
4. **Concurrent Disjoint-Symbol Edits + Formatter Churn:**
   - `agent-alpha` and `agent-beta` concurrently edit disjoint Rust functions (`compute_0` and `helper_0`) in `crates/mod_000/src/file_0000.rs` while introducing differing inter-symbol comment/formatting churn.
   - `agent-beta` and `agent-gamma` concurrently edit disjoint TypeScript functions (`handle_1` and `transform_1`) in `packages/pkg_000/src/file_0001.ts` with differing inter-symbol formatting churn.
   - **Arm A (`lt`):** Snapshots each sandbox, records a signed `PromotionGate` via `verify_workspace` (timed separately as `promotion_gate_ms`), and runs `store.merge_workspaces` (AST-level `semantic_merge_file`, timed separately as `semantic_merge_ms`). All 3 merges succeed with 0 conflicts and 3/3 `PromotionGate` passes.
   - **Arm B (`git worktree`):** Commits each worktree branch and runs `git merge --no-edit`. `git merge` hits a line-level conflict on the shared file and aborts, yielding a 33.3% conflict rate and 66.7% clean pass rate.
