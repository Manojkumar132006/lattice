# 03: High-Density Symbol Skeleton Generation & CLI (`lt skeleton`)

**What to build:** The core token-reduction mechanism. Strips function and method implementation bodies from Rust source code while preserving signatures, types, and exported headers, exposed directly through the CLI command: `lt skeleton <file.rs>`.

**Blocked by:** 02: Tree-sitter Rust Symbol Extraction (`lt-ast`)

**Status:** ready-for-agent

## Sub-Tickets / Implementation Tasks
- [ ] **3.1: AST Body-Stripping Algorithm:** Locate the child node of kind `block` (`{ ... }`) within each function/method node. Replace the body range with `{ /* body */ }` while keeping the outer signature, generics, and return type intact.
- [ ] **3.2: Type Outline & Docstring Retention:** Ensure struct fields, enum variants, and doc comments (`///`) are preserved in the skeleton outline, only stripping executable implementation blocks.
- [ ] **3.3: CLI Command (`lt skeleton <path>`):** Add the `lt skeleton <file.rs>` command to `crates/lt-cli`. Print the body-stripped skeleton and print a token savings estimate.
- [ ] **3.4: End-to-End Verification:** Run `lt skeleton` on a real source file in `crates/lt-core` and verify that lines collapse while types stay intact.
