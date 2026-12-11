# 07: Semantic Rebase, First-Class Conflicts & Time-Travel Undo (`lt rebase` / `lt undo`)

**What to build:** Jujutsu-inspired AST **Semantic Rebase** (`lt rebase <ws> --onto <target>`), first-class `SemanticConflict` records (never leaving a half-rebased state), and $O(1)$ time-travel rollback (`lt undo` / `lt op restore`) backed by the CAS-chained `Operation Log`.

**Blocked by:** 04: Symbol-Level 3-Way Semantic Merge & Blast-Radius Diff

**Status:** ready-for-agent

## Acceptance Criteria
- [x] `SemanticConflict` first-class domain model in `lt-core` (capturing `symbol_id`/`symbol_name`, `base_hash`, `ours_hash`, `theirs_hash`) stored on `AgentWorkspace`.
- [x] `lt rebase <workspace-id> --onto <target>` replays changes via 3-way AST `semantic_merge_file`, auto-rebasing disjoint symbols and formatting churn while recording any same-symbol collisions as `SemanticConflict`s without aborting (and rejecting conflicted targets unless `--force`).
- [x] `lt undo <workspace-id>` reverts the workspace pointer (`base_tree`, `head_tree`) to `prev_op` cleanly via an append-only `OperationRestored` operation.
- [ ] Unresolved `SemanticConflict`s block workspace promotion (`PromotionGate` in Ticket #05).
