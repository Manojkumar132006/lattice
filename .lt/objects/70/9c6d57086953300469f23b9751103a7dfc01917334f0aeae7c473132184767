# Hierarchical Merkle Trees, Stat Cache, and Optimistic CAS Concurrency

**Status:** Accepted

We decided to upgrade Lattice's snapshot and workspace persistence from a flat `BTreeMap` and blind pointer overwrite to:
1. **Hierarchical Directory Merkle Trees + Stat Cache** for $O(\text{changed files})$ writes and $O(1)$ unchanged-subtree reads.
2. **Dual Snapshot Triggers**: A manual `lt watch` command (debounced file watcher) **plus** an explicit `lt_workspace_snapshot` MCP tool that agents are instructed to call before making edits.
3. **Optimistic Compare-And-Swap (CAS) + Strict Lock Ordering** to prevent lost updates and deadlocks across concurrent writers.

## Context

A flat `BTreeMap<String, ObjectHash>` re-serializes every path in the repository on a 1-file edit, and re-hashing every file on disk scales poorly under realtime multi-agent concurrency. Furthermore, read-modify-write updates to `.lt/workspaces/<id>.json` without checking `expected_head_op` risk silent lost updates when two processes write concurrently.

## Considered Options

- **Flat `BTreeMap` + Global `flock`**: Simple, but $O(N)$ writes on 1-file edits and forces 10–100+ agents to serialize on one global lock.
- **Hierarchical Merkle Tree + Stat Cache + Optimistic CAS**: Selected. Each directory is a `TokenNode::Tree` node; unchanged files are skipped via `(size, mtime_ns, inode)` stat-cache entries; pointer swaps verify `expected_head_op` and acquire any multi-resource locks in strict lexicographical order.

## Consequences

1. **Fast Writes & Diffs**: Changing 1 file rewrites only $O(\text{depth})$ directory `TokenNode::Tree` objects; comparing snapshots skips unchanged subtrees in $O(1)$.
2. **Zero Lost Updates & Deadlocks**: Concurrent writers with a stale `expected_head_op` fail cleanly with `ConcurrentModification` (and retry), while strict alphabetical lock ordering prevents circular waits.
3. **Agent-Driven Safety**: Agents call `lt_workspace_snapshot` before edits (documented in `AGENTS.md` and `lt-mcp`), while `lt watch` provides continuous background snapshots.
