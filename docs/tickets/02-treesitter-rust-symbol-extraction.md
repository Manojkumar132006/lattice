# 02: Multi-Agent Workspaces & Operation Log (`lt-core` / `lt-store`)

**What to build:** Lightweight, isolated `AgentWorkspace`s backed by an append-only Operation Log so 10–100+ coding agents can work concurrently on the same repository without overwriting each other's working trees or polluting Git branches.

**Blocked by:** 01: Content-Addressed Object & Token-Tree Store

**Status:** ready-for-agent

## Acceptance Criteria
- [ ] `AgentWorkspace`, `Revision`, and `Operation` domain models defined in `lt-core`.
- [ ] Append-only operation log persisted in `.lt/oplog/` (or embedded store) recording every workspace creation, snapshot, and promotion.
- [ ] `lt ws create <agent-id>` creates an isolated workspace pinned to a base `TokenTree` root hash.
- [ ] `lt ws list` and `lt ws status <agent-id>` report active concurrent workspaces without touching `.git/HEAD`.
