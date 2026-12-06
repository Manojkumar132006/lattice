# 04: Symbol-Level 3-Way Semantic Merge & Blast-Radius Diff (`lt-ast` / `lt diff`)

**What to build:** AST-level 3-way semantic merge and blast-radius diff engine. Two agents editing disjoint `Symbol`s in the same file auto-merge cleanly; formatting-only edits never conflict; simultaneous logic edits to the same `Symbol` produce a structured `SemanticConflict`. `lt diff` reports logic mutations, formatting-only no-ops, and caller/callee `BlastRadius`.

**Blocked by:** 02: Multi-Agent Workspaces & Operation Log, 03: Tree-sitter AST Extraction

**Status:** ready-for-agent

## Acceptance Criteria
- [ ] `SemanticMerge` merges two `TokenTree` revisions against a common base at the `Symbol` level.
- [ ] Disjoint symbol edits in the same file merge automatically with zero conflict.
- [ ] Formatting/comment-only edits auto-resolve without raising conflicts.
- [ ] `lt diff` outputs `[MODIFIED LOGIC]`, `[REFORMATTED]`, `SemVerImpact` (`MAJOR`/`MINOR`/`PATCH`), and impacted callers.
