# 04: Symbol-Level 3-Way Semantic Merge & Blast-Radius Diff (`lt-ast` / `lt diff`)

**What to build:** AST-level 3-way semantic merge and blast-radius diff engine. Two agents editing disjoint `Symbol`s in the same file auto-merge cleanly; formatting-only edits never conflict; simultaneous logic edits to the same `Symbol` produce a structured `SemanticConflict`. `lt diff` reports logic mutations, formatting-only no-ops, and caller/callee `BlastRadius`.

**Blocked by:** 02: Multi-Agent Workspaces & Operation Log, 03: Tree-sitter AST Extraction

**Status:** ready-for-agent

## Acceptance Criteria
- [x] `SemanticMerge` (`semantic_merge_file`) merges two revisions against a common base at the `Symbol` level.
- [x] Disjoint symbol edits in the same file merge automatically with zero conflict (`MergeResult`).
- [x] Formatting/comment-only edits auto-resolve without raising conflicts; same-symbol logic collisions emit first-class `SemanticConflict`s.
- [x] `lt diff` (`--ws <id>` or `<old> <new>`) outputs `[MODIFIED LOGIC]`, `[MODIFIED SIGNATURE]`, `[ADDED]`, `[REMOVED]`, `[REFORMATTED / NO LOGIC CHANGE]`, `SemVerImpact` (`Major`/`Minor`/`Patch`/`None`), and impacted callers (`BlastRadius`), plus `lt merge <base> <ours> <theirs>`.
