# `pre-push` Context Sync via `refs/lattice/context` to `gitpunk`

**Status:** Accepted (extends ADR-0009)

We decided to keep standard `git commit` and `git push` as the primary developer workflow and synchronize repository context to `gitpunk` via a lightweight Git `pre-push` hook that packs context summaries into `refs/lattice/context`, backed by optional server-side `post-receive` indexing on `gitpunk`.

## Context

Because `lt` is a companion CLI rather than a wrapper around every `git` command, developers will continue running `git commit` and `git push` directly. `gitpunk` must receive updated code and context together without forcing developers to remember a separate upload step.

## Considered Options

- **Wrap `git` Commands (`lt commit`, `lt push`)**: Rejected because it breaks muscle memory and fails whenever users or tools invoke `git` directly.
- **Server-Side-Only Indexing**: Rejected as the sole mechanism because re-parsing large repositories on every push increases server compute cost when clients already have `.lt/context.db`.
- **`pre-push` Hook + `refs/lattice/context` (+ `post-receive` Fallback)**: Selected. `lt init` installs a fast `pre-push` hook that incrementally updates `.lt/context.db` via `gix` + `lt-ast` and writes the lightweight repo summary into `refs/lattice/context`, so a single `git push` delivers both files and context to `gitpunk`. If a push arrives without an up-to-date `refs/lattice/context`, `gitpunk` falls back to server-side `lt-ast` indexing in `post-receive`.

## Consequences

1. Standard `git push` to a `gitpunk` remote atomically ships code and context in one round-trip.
2. `gix` handles all local object/tree/diff/ref operations in-process, while `git` CLI remains the fallback for remote transport, credential helpers, and `gc`.
3. Repositories initialized without `lt init` still stay indexed on `gitpunk` via the `post-receive` fallback.
