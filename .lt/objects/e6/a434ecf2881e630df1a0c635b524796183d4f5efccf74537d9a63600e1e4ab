# CAS-Chained Operation Log with Per-Workspace Head Pointers

**Status:** Accepted

We decided to store Lattice's `Operation Log` as immutable, SHA-256 content-addressed `Operation` objects inside `ObjectStore` (`.lt/objects/`), with each `AgentWorkspace` maintaining its own atomically updated head pointer file (`.lt/workspaces/<workspace_id>`).

## Context

When 10–100+ coding agents work concurrently on the same repository, appending to a single shared log file or locking a single global `HEAD` pointer creates write contention and crash-corruption risks. At the same time, a beginner-friendly, zero-dependency local tool (`lt`) benefits from reusing the existing `ObjectStore` (`put_json` / `get_json`) rather than introducing external lock managers or database daemons.

## Considered Options

- **Append-Only JSONL File (`.lt/oplog.jsonl`)**: Simple to inspect, but requires file locking across concurrent agents and risks partial-line corruption on crash.
- **Single Global `.lt/oplog/HEAD` with `flock`**: Serializes all concurrent agent snapshots through one exclusive OS lock.
- **CAS-Chained `Operation` Objects + Per-Workspace Pointers**: Selected. Each `Operation` stores `prev_op: Option<ObjectHash>` and is written once to `ObjectStore`. Each agent atomically updates only `.lt/workspaces/<workspace_id>` via `NamedTempFile` + `persist`, achieving zero cross-agent lock contention; only `promote` touches the shared target branch pointer.

## Consequences

1. Concurrent `AgentWorkspace` snapshots are lock-free and crash-safe.
2. Every `Operation` inherits bit-rot detection from `ObjectStore::get_json`.
3. `TokenNode::Tree` roots (`base_tree`, `head_tree`) give structural sharing across snapshots and clean inputs for 3-way `SemanticMerge`.
