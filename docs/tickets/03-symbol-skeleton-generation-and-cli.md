# 03: Tree-sitter AST Extraction, Logic Hashing & Skeletons (`lt-ast`)

**What to build:** Real Tree-sitter CST/AST parsing for Rust (first Tier-1 language) using declarative `.scm` queries to extract `Symbol`s, compute alpha-equivalent `AstLogicHash`es (immune to whitespace, comments, and local variable renames), and generate high-density `SymbolSkeleton`s via `lt skeleton <file>`.

**Blocked by:** 01: Content-Addressed Object & Token-Tree Store

**Status:** ready-for-agent

## Acceptance Criteria
- [ ] `tree-sitter` and `tree-sitter-rust` wired into `lt-ast` with declarative `.scm` queries.
- [ ] `AstLogicHash` ignores comments, indentation, and formatting churn, and normalizes local bindings.
- [ ] `lt skeleton <file.rs>` strips executable function/method bodies while preserving signatures, structs, traits, and doc comments.
- [ ] Unit tests verify identical `AstLogicHash` across reformatted code and accurate symbol visibility (`is_exported`).
