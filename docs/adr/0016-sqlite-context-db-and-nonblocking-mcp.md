# Per-Repo SQLite Context DB (`rusqlite`) and Non-Blocking MCP Startup

**Status:** Accepted (supersedes custom binary index format in ADR-0006)

We decided to replace the custom in-memory binary files (`symbol_index.bin` and `stat_cache.bin`) with a per-repo SQLite database (`.lt/context.db`) powered by `rusqlite` (bundled SQLite in WAL mode with `mmap` and `FTS5`), and to make `lt mcp` start non-blockingly in `<50ms`.

## Context

Loading whole-repo `.bin` snapshots into memory on startup does not scale to large codebases (50k+ files) and risks timing out AI client MCP `initialize` handshakes. Users also should never have to manually run `lt mcp` in a terminal; after a one-time `lt install`, the AI client should auto-start `lt mcp` seamlessly.

## Considered Options

- **Keep Custom `.bin` Files**: Rejected due to $O(N)$ startup memory/parse cost and lack of concurrent read/write access between `lt` CLI and `lt mcp`.
- **`libsql`**: Rejected for local storage because its remote replication layer adds binary and runtime overhead we do not need when pushing lightweight summaries to `gitpunk` over an explicit API.
- **`redb`**: Rejected because a pure key-value store lacks SQL joins and built-in `FTS5` BM25 full-text search.
- **`rusqlite` (WAL + `mmap` + `FTS5`) + Background Sync**: Selected. `.lt/context.db` supports indexed point queries without loading the full graph into RAM, while `.lt/objects/` CAS continues to store content-addressed AST/token blobs.

## Consequences

1. `lt mcp` responds to `initialize` in `<50ms` using existing `.lt/context.db` state, while running incremental `gix`/stat-cache sync and a `notify` file watcher in the background.
2. SQLite WAL mode lets `lt` CLI commands and `lt mcp` share `.lt/context.db` safely without a separate local daemon.
3. Existing `.bin` / `.json` index files will be migrated or regenerated into `.lt/context.db`.
