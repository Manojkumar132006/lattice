# 07: Semantic Rebase, First-Class Conflicts & Time-Travel Undo (`lt rebase` / `lt undo`)

**What to build:** Jujutsu-inspired AST **Semantic Rebase** (`lt rebase <ws> --onto <target>`), first-class `SemanticConflict` records (never leaving a half-rebased state), and $O(1)$ time-travel rollback (`lt undo` / `lt op restore`) backed by the CAS-chained `Operation Log`.

**Blocked by:** 04: Symbol-Level 3-Way Semantic Merge & Blast-Radius Diff

**Status:** ready-for-agent

## Acceptance Criteria
- [ ] `SemanticConflict` first-class domain model in `lt-core` (capturing `symbol_id`, `base_hash`, `ours_hash`, `theirs_hash`).
- [ ] `lt rebase <workspace-id> --onto <target>` replays changes via 3-way AST `SemanticMerge`, auto-rebasing disjoint symbols and formatting churn while recording any same-symbol collisions as `SemanticConflict`s without aborting.
- [ ] `lt undo <workspace-id>` reverts the workspace pointer (`head_op`, `head_tree`) to `prev_op` cleanly via an `OperationRestored` operation.
- [ ] Unresolved `SemanticConflict`s block workspace promotion (`PromotionGate` in Ticket #05).
