# 06: Reproducible Token Reduction Benchmark Suite

**What to build:** A reproducible benchmark suite in `benchmarks/token-efficiency` that runs against 3-5 real-world Rust repositories, measuring exact token counts of raw files versus `lt` skeletons to verifiably back up token-reduction claims.

**Blocked by:** 04: Local Model Context Protocol Server (`lt mcp`)

**Status:** ready-for-agent

## Sub-Tickets / Implementation Tasks
- [ ] **6.1: Fast Tokenizer Setup:** Add `tiktoken-rs` (cl100k_base / o200k_base tokenizers used by modern LLMs) to a `benchmarks/` harness.
- [ ] **6.2: Benchmark Matrix Runner:** Script that takes 3 popular open-source Rust files (e.g. from `tokio`, `ripgrep`, `axum`), counts raw tokens, generates `lt skeleton`, and counts skeleton tokens.
- [ ] **6.3: Automated Benchmark Report:** Automatically generate a Markdown table showing: `File | Raw Tokens | Skeleton Tokens | % Reduction`.
