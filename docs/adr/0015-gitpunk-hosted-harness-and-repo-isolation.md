# Hosted `gitpunk` Context Harness and Local Repository Isolation

**Status:** Accepted

We decided to rename `lt-server` to **`gitpunk`** and establish a strict boundary between local **`lt`** and hosted **`gitpunk`**: every `gitpunk` user uses `lt`, while `lt` operates 100% standalone without `gitpunk`. Local repositories never interact with each other directly; all cross-repo context linking happens in `gitpunk`.

## Context

Previously, `lt-server` was loosely defined as an enterprise daemon while local multi-repo workflows remained ambiguous. To keep local operations fast and predictable while still enabling an organization-wide **Company-Wide Context Graph**, we needed a clear boundary for where single-repo context ends and cross-repo context begins.

## Considered Options

- **Local Peer-to-Peer Linking (`lt link` across sibling directories)**: Rejected because local cross-repo filesystem coupling breaks when repos are cloned selectively, complicates cache invalidation, and diverges from team-wide hosted state.
- **Strict Local Isolation + Hosted `gitpunk` Harness**: Selected. Each local repository maintains only its own `.lt/` state. When connected to `gitpunk` (self-hosted or cloud-hosted), each repository pushes lightweight summaries—exported/public `Symbol`s, API/schema contracts, and package/import dependencies—so `gitpunk` can resolve cross-repo dependencies and **Blast Radius**, while fetching deep symbol bodies on demand.

## Consequences

1. `lt mcp` remains the single MCP entrypoint for AI clients: it runs locally out of the box and transparently routes cross-repo queries to `gitpunk` when configured.
2. `lt` stays a focused companion CLI alongside `git` (`status`, `sync`, `find`, `skeleton`, `diff`, `ws`, `install`, `mcp`, `tui`), with the interactive TUI moved from bare `lt` to `lt tui`.
3. Cross-repo features require a `gitpunk` remote, keeping local `.lt/` state simple and self-contained.
