# A/B End-to-End MCP Token Benchmark

Measured against this repository using `cargo test -p lt-mcp --test ab_benchmark --offline -- --nocapture` with exact **`tiktoken o200k_base`** BPE tokenization.

Unlike static file-compression benchmarks (`lt bench`, which only compares raw source vs. `lt skeleton`), this benchmark measures **actual `lt mcp` JSON-RPC 2.0 responses** including:
- The **`tools/list` schema overhead** (**348 tokens**, deterministic & prefix-cacheable)
- Combined **`lt_get_symbol_skeleton` + `lt_get_token_slice`** payload on turn 1
- **Repeat unchanged turn** tokens (reversible `[lt:cached hash=...]` KV stubs)
- **Accuracy check** (asserting required symbol signatures and bodies are present)

## Results

| Task | Raw File | `lt` (skel+slice) | `lt` (+`tools/list`) | Repeat Stub | Accuracy |
|---|---:|---:|---:|---:|---|
| Inspect snapshot CAS retry in `lt-store` | 4005 | 2097 | 2445 (**-39.0%**) | 82 (**-98.0%**) | PASS |
| Inspect 3-way merge in `lt-store/rebase.rs` | 2992 | 1402 | 1750 (**-41.5%**) | 84 (**-97.2%**) | PASS |
| Inspect `verify_workspace` in `lt-sandbox` | 2051 | 1679 | 2027 (**-1.2%**) | 82 (**-96.0%**) | PASS |
| Inspect `extract_token_slice` in `lt-ast` | 311 | 434 | 782 (**+151.4%**) | 84 (**-73.0%**) | PASS |
| Inspect TUI `draw_workspaces` in `lt-cli` | 8114 | 2908 | 3256 (**-59.9%**) | 85 (**-99.0%**) | PASS |
| Inspect struct definitions in `lt-core` (worst-case control) | 1762 | 2844 | 3192 (**+81.2%**) | 80 (**-95.5%**) | PASS |
| **Total** | **19235** | — | **13452 (-30.1%)** | **497 (-97.4%)** | **6/6** |

## Honest Takeaways

1. **Static skeleton cut (`-76.7%`) ≠ single-turn task cut (`-30.1%`).** When an agent reads *both* a skeleton and a symbol slice on turn 1 and pays the 348-token `tools/list` cost, real savings on mixed tasks are **~30%**, not ~77%.
2. **Where `lt` wins big:** Large implementation files (`tui.rs` **-59.9%**, `rebase.rs` **-41.5%**, `workspace.rs` **-39.0%**) and **repeat unchanged turns** (**-97.4%** via reversible `[lt:cached hash=...]` stubs).
3. **Where `lt` loses on turn 1:** Tiny files (`slice.rs`, 311 tokens: **+151.4%**) and type-definition-heavy files (`lt-core/src/lib.rs`: **+81.2%**), because `skeleton + slice` duplicates structs/enums that already can't be stripped.
4. **Actionable improvement unlocked by this benchmark:** `lt_get_token_slice` currently emits all exported sibling signatures from the file (which causes duplication when paired with `lt_get_symbol_skeleton`). Making sibling signatures optional (`include_siblings: false`) or auto-bypassing skeletons for tiny files (<1,000 tokens) will raise real turn-1 savings sharply.
