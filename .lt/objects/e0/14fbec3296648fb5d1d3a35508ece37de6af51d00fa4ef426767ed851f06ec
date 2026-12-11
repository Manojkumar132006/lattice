# Context Layer and Semantic Diff First Strategy

We decided to sequence Lattice development by leading with the **agent context layer (Skeletons/Slices over MCP) and Semantic Diffs (AST Logic Hashing)** first, while deferring full autonomous version control and evaluation harnesses until the core value is proven.

## Context

Challenging Git as a primary version control system requires overcoming massive organizational inertia and tooling lock-in. Meanwhile, the most acute, immediate pain for AI coding agents is **context bloat** (dumping 2,000-line files to edit a single function) and **superficial line diff churn** (formatting/whitespace confusing agent review loops).

## Considered Options

- **Full VCS Replacement First**: Build Git-wire protocol server, complex multi-branch DAGs, and evaluation harnesses upfront. High complexity, long time-to-first-demo (months), high adoption barrier.
- **Context Layer & Semantic Diff First (Co-located with Git)**: Selected. Build symbol skeletons, AST logic hashing, and the MCP server first for a single language (Rust). Delivers an end-to-end working demo in Claude Code/Cursor within weeks, zero migration friction, and lets real agent queries inform the storage schema.

## Consequences

1. Primary Pitch: "AI-native context layer & semantic diff engine for coding agents, co-located with Git."
2. Language Priority: Focus on Rust first. Add TypeScript/Python after the pipeline is proven.
3. Milestone Reordering:
   - Milestone 1: Symbol Skeletons & Token Slicing (Tree-sitter)
   - Milestone 2: Native MCP Server (`lt mcp` for Claude Code / Cursor)
   - Milestone 3: Semantic Diff & AST Logic Hashing (zero-whitespace churn)
   - Milestone 4: Embedded SQLite Storage & Query Caching
   - Milestone 5: Git co-location background sync
