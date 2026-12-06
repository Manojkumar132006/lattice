# `gix`-First Local Git Independence with Optional `git` CLI Fallback

**Status:** Accepted

We decided to implement `lt-git` using pure-Rust **`gix` (`gitoxide`)** for all local Git object, packfile, tree-diff, worktree-status, and atomic `refs/lattice/*` operations, while retaining an optional `git` CLI subprocess fallback for remote `push`/auth edge cases, `git gc`, hooks, LFS, and commit signing.

## Context

Lattice must operate locally without requiring or shelling out to an external `git` binary during high-frequency agent inner loops and AST indexing, while still remaining 100% compatible with enterprise Git remotes, SSH agents, custom credential helpers, LFS, and commit signing.

## Considered Options

- **Shell out to `git` CLI everywhere**: Slow fork/exec overhead on agent loops and fails in minimal/embedded environments without a `git` binary.
- **100% `gix` including remote `push` & extensions**: Eliminates `git` completely, but `gix` still lacks full parity for complex enterprise SSH/credential helpers, `git gc` delta repacking, `git-lfs`, shell hooks, and GPG/SSH signing.
- **`gix`-First Local + Optional `git` CLI Remote Fallback (Jujutsu `jj` model)**: Selected. Zero-subprocess local VCS and AST indexing via `gix`, with a clean fallback adapter to `git` CLI for remote auth/hooks/LFS/signing when needed.

## Consequences

1. Local `lt` commands and `lt-server` object/ref/diff pipelines have zero dependency on an external `git` binary.
2. Atomic `refs/lattice/*` transactions use `gix-ref` / `gix-lock` directly in-process.
3. Enterprise remote `push`, credential helpers, LFS, and GPG/SSH signing work seamlessly whenever `git` is available.
