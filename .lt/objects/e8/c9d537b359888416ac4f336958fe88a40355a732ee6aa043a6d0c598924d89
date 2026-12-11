# Rust In-Process Git Engine and Ingestion Gateway

We decided to implement the Lattice Git gateway in pure Rust using `axum`, `tokio`, and `gix` (formerly `gitoxide`), parsing incoming Git Smart HTTP packfiles in-process and triggering AST symbol indexing synchronously upon push receipt.

## Context

Traditional software forges (such as GitHub Spokes or Gitea) rely on external C-Git subprocesses or RPC proxies and asynchronously queue code search and parsing through message buses. For AI agents requiring immediate, consistent access to updated code graphs and semantic slices upon commit, asynchronous ingestion lags introduce race conditions and stale context.

## Considered Options

- **Go Modular Monolith with `go-git` / C-Git**: Faster initial development, but requires `cgo` overhead for Tree-sitter AST parsing and incurs garbage collection pauses during large repository traversals.
- **Sidecar Proxy in front of Gitea**: Avoids building a Git remote, but introduces multi-hop network latency and split sources of truth between Git objects and AST graphs.
- **In-process Rust Engine (`gix` + Axum)**: Selected. Zero-cost C bindings for Tree-sitter, deterministic memory control, zero subprocess fork/exec overhead, and immediate AST consistency.

## Consequences

Requires maintaining low-level Git Smart HTTP wire protocol streaming in Rust. In return, it delivers sub-millisecond AST extraction upon push and eliminates external Git binary dependencies.
