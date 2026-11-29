# 02: Tree-sitter Rust Symbol Extraction (`lt-ast`)

**What to build:** Integration of the Tree-sitter Rust grammar to parse source code into Concrete Syntax Trees, extracting discrete `Symbol` entities (functions, methods, structs, traits, enums) with their exact byte ranges, identifiers, and exported visibility.

**Blocked by:** None (can start immediately)

**Status:** ready-for-agent

## Sub-Tickets / Implementation Tasks
- [ ] **2.1: Tree-sitter Parser Setup:** Add `tree-sitter` and `tree-sitter-rust` crates to `lt-ast`. Initialize a `Parser` and parse a simple Rust string into a syntax tree (`Tree`).
- [ ] **2.2: Declarative Pattern Matching:** Write a Tree-sitter query (`.scm` pattern) matching `(function_item name: (identifier) @fn.name)` and `(struct_item name: (type_identifier) @struct.name)`.
- [ ] **2.3: Visibility & Metadata Extraction:** Inspect preceding `visibility_modifier` (e.g. `pub`). Extract byte offsets (`start_byte`, `end_byte`) and signature strings into `lt_core::Symbol`.
- [ ] **2.4: Unit Tests:** Add comprehensive tests asserting accurate symbol extraction across sample Rust functions, structs, and impl blocks.
