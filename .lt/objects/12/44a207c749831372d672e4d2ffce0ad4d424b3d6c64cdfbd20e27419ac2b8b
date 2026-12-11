# 06: Native MCP Server, Enterprise Git Co-Location & `lt-server` Foundation

**What to build:** Complete `lt mcp` (`tools/call` for `lt_workspace_snapshot`, `lt_get_symbol_skeleton`, `lt_get_token_slice`, `lt_semantic_diff`, `lt_workspace_verify`), wire `lt-git` using `gix` for local Git-binary-independent object/ref/diff operations (`refs/lattice/*` + `SemanticPullRequest` briefs) with an optional `git` CLI fallback for remote `push`/auth/LFS/hooks/signing, and scaffold `lt-server` for self-hosted company-wide context graphs and multi-agent sprint coordination.

**Blocked by:** 04: Symbol-Level 3-Way Semantic Merge, 05: Ephemeral CoW Verification Sandbox

**Status:** ready-for-agent

## Acceptance Criteria
- [ ] `lt mcp` handles `tools/call` end-to-end over stdio JSON-RPC 2.0 with deterministic `tools/list` ordering, stable `SymbolSkeleton` serialization, and reversible stubs for superseded tool outputs (KV prefix-cache preservation).
- [ ] `lt-git` uses `gix` in-process for local object/tree/diff reads & atomic `refs/lattice/*` writes (zero `git` binary dependency locally), with an optional `git` CLI subprocess fallback for remote `push`/auth/LFS/hooks/signing.
- [ ] `lt-server` crate scaffolded with HTTP/SSE MCP, shared org/repo prefix + append-only `AgentWorkspace` suffix + scoped `cache_salt` / `prompt_cache_key` isolation, and Git Smart HTTP / S3 WAL storage traits.
- [ ] Reproducible token-reduction & prefix-cache-hit benchmark suite measures raw vs. skeleton token counts and cache hit rates across real Rust repositories.
