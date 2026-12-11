# 05: AST Logic Hashing & Semantic Diff (`lt diff`)

**What to build:** AST normalization that ignores whitespace, indentation, comments, and internal local variable renames to generate deterministic `AstLogicHash`es. Exposes `lt diff` to display only true logic mutations without formatting churn.

**Blocked by:** 03: High-Density Symbol Skeleton Generation & CLI (`lt skeleton`)

**Status:** ready-for-agent

## Sub-Tickets / Implementation Tasks
- [ ] **5.1: AST Normalizer (Noise Elimination):** Given an AST node, extract only syntactic tokens, skipping line comments (`//`), block comments (`/* */`), and whitespace.
- [ ] **5.2: SHA-256 Logic Hasher:** Hash the normalized token sequence to produce an `AstLogicHash`.
- [ ] **5.3: Semantic Diff CLI (`lt diff`):** Compare current file symbols against previous versions. Flag symbols where AST hash changed as `[MODIFIED LOGIC]`, and flag symbols where only text lines changed but AST hash is identical as `[REFORMATTED / NO LOGIC CHANGE]`.
