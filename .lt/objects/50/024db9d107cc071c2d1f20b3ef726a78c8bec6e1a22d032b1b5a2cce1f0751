# Semantic Rebase, First-Class Conflicts, and Operation-Log Undo

**Status:** Accepted

We decided to implement `lt rebase` and `lt undo` using Jujutsu-style **first-class `SemanticConflict`s** and **Operation-Log time travel**, rather than Git's abort-on-conflict model.

## Context

When 10–100+ coding agents work concurrently in isolated `AgentWorkspace`s, they frequently need to rebase onto an updated shared branch. Git's line-based `git rebase` halts mid-flight on line overlaps or formatting churn and leaves the repository in a fragile intermediate state.

## Considered Options

- **Abort-on-Conflict Rebase (`git rebase --abort` style)**: Halts execution on any conflict and blocks agent automation.
- **First-Class `SemanticConflict`s + `lt undo`**: Selected. `lt rebase` replays changes at the AST `Symbol` level via 3-way `SemanticMerge`. Disjoint symbols auto-rebase; same-symbol logic collisions are recorded as structured `SemanticConflict`s inside the resulting `TokenNode` so the rebase always finishes cleanly. Any operation can be reverted in $O(1)$ via `lt undo` using `prev_op` in the `Operation Log`.

## Consequences

1. Concurrent `AgentWorkspace`s never get stuck in half-rebased states.
2. `lt undo` provides deterministic rollback of any `snapshot`, `merge`, or `rebase` operation.
3. Unresolved `SemanticConflict`s block `PromotionGate` (`lt-sandbox`) until resolved.
