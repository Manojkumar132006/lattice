# 02: Multi-Agent Workspaces & Operation Log (`lt-core` / `lt-store`)

**What to build:** Lightweight, isolated `AgentWorkspace`s backed by an append-only Operation Log, Hierarchical Directory Merkle Trees, a local Stat Cache, Optimistic CAS concurrency (`expected_head_op`), and `lt watch` so 10–100+ coding agents can work concurrently with fast incremental snapshots and zero lost updates.

**Blocked by:** 01: Content-Addressed Object & Token-Tree Store

**Status:** ready-for-agent

## Acceptance Criteria
- [x] `AgentWorkspace`, `Revision`, and `Operation` domain models defined in `lt-core`.
- [x] Hierarchical Directory Merkle Tree (`TokenNode::Tree` per directory) + local Stat Cache (`.lt/stat_cache.json`) for $O(\text{changed files})$ snapshots and $O(1)$ unchanged-subtree skips.
- [x] Optimistic CAS (`record_snapshot_if_match` verifying `expected_head_op`) + atomic per-workspace head pointers (`.lt/workspaces/<id>.json`).
- [x] `lt ws create`, `lt ws list`, `lt ws snapshot`, `lt ws status`, and `lt watch` work end-to-end without touching `.git/HEAD`.
