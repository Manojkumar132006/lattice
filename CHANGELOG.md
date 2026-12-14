# Changelog

All notable changes to Lattice (`lt`) are documented in this file.

## [0.3.0] — Unreleased

### Added
- Incremental persistent symbol, call-edge, and BM25 lexical index under `.lt/symbol_index.bin`.
- `lt_find_symbols` MCP tool and optional `file_path` resolution in `lt_get_token_slice`.
- Workspace-biased Personalized PageRank `Semantic Slice` (`extract_ranked_token_slice`) with deterministic ordering and `o200k_base` budget enforcement.
- Contrastive MCP tool descriptions, actionable error hints, KV prefix-cache stability telemetry in `lt metrics`, and opt-in `PreToolUse` hook (`docs/hooks/lt-pretooluse-hook.sh`).
- `lt install --agent <name>` supporting `claude`, `cursor`, `antigravity`, `codex`, `vscode`, `gemini`, `windsurf`, `opencode`, and `all`.
- `lt bench --scale` (`<50 ms` incremental AST / `<1 s` CoW clone gates) and `lt bench --ab` (`docs/benchmarks/ab-results.md`).
- Release notes at `docs/releases/v0.3.0.md` and strategy doc at `docs/strategy/positioning-and-roadmap.md`.

### Changed
- Cached compiled Tree-sitter `Query` objects per `Language` (`OnceLock`) and parallelized cold indexing across CPU cores (`std::thread::scope`).
- Switched `StatCache` and `SymbolIndex` persistence to compact binary format (`.lt/stat_cache.bin`, `.lt/symbol_index.bin`) with dirty-checked saves and in-memory `cached_index` reuse.
- Upgraded `LocalCowBackend::materialize` to 1-syscall directory CoW cloning (`clonefile` / `FICLONE`) + dirty-file overlay with explicit fallback diagnostics.

## [0.2.1] — Previous Release
- Prebuilt Windows installer, `lt bench`, `lt metrics`, and initial Co-located Repository & MCP server release.
