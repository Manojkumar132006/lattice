# 02: Multi-Agent Workspaces & Operation Log (`lt-core` / `lt-store`)

**What to build:** Lightweight, isolated `AgentWorkspace`s backed by an append-only Operation Log so 10–100+ coding agents can work concurrently on the same repository without overwriting each other's working trees or polluting Git branches.

**Blocked by:** 01: Content-Addressed Object & Token-Tree Store

**Status:** ready-for-agent

## Acceptance Criteria
- [x] `AgentWorkspace`, `Revision`, and `Operation` domain models defined in `lt-core`.
- [x] Append-only operation log persisted in `.lt/objects/` (CAS-chained `Operation`s) with atomic per-workspace head pointers (`.lt/workspaces/<id>.json`).
- [x] `lt ws create <agent-id>` creates an isolated workspace pinned to a base `TokenTree` root hash.
- [x] `lt ws list`, `lt ws snapshot`, and `lt ws status <workspace-id>` report active concurrent workspaces without touching `.git/HEAD`.
