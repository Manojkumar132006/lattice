# 03: Tree-sitter AST Extraction, Logic Hashing & Skeletons (`lt-ast`)

**What to build:** Real Tree-sitter CST/AST parsing for Rust (first Tier-1 language) using declarative `.scm` queries to extract `Symbol`s, compute alpha-equivalent `AstLogicHash`es (immune to whitespace, comments, and local variable renames), and generate high-density `SymbolSkeleton`s via `lt skeleton <file>`.

**Blocked by:** 01: Content-Addressed Object & Token-Tree Store

**Status:** ready-for-agent

## Acceptance Criteria
- [x] `tree-sitter` wired for **10 built-in languages** (**Rust, TypeScript, JavaScript, Python, Go, Java, C, C++, C#, Ruby**) via declarative `.scm` queries (`queries/<lang>/symbols.scm`), plus [ADR-0013](file:///Users/manojkumarlakkala/Work/lattice/docs/adr/0013-extensible-wasm-grammar-registry.md) for dynamic `.wasm` + `.scm` plugin grammars.
- [x] `AstLogicHash` (dual `sig_hash` + `body_hash`) ignores comments, indentation, formatting churn, and `rustfmt` trailing commas.
- [x] `lt skeleton <file>` auto-detects language by extension (with optional `--exported-only`) and strips bodies (`{ /* ... */ }` or `...` for Python).
- [x] Separate tests in `crates/lt-ast/tests/ast_tests.rs` verify all 5 languages, identical `AstLogicHash` across reformatted code, dual hash separation, and accurate symbol visibility (`is_exported`).
