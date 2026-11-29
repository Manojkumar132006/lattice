# Spec: Lattice (`lt`) — AI Context Layer & Semantic Diff Engine

## Problem Statement

Coding agents (Claude Code, Cursor, Aider, Codex) suffer from acute context bloat. To inspect or edit a single function, agents frequently read entire 1,000–3,000 line files, burning 10,000–25,000 tokens per turn. This leads to high API costs, slower response times, and model reasoning degradation ("lost in the middle").

Furthermore, traditional Git line diffs confuse agents during code reviews: superficial formatting, Prettier/Rustfmt styling changes, and comment edits register as identical to executable logic modifications.

## Solution

Lattice (`lt`) is an AI-native context layer and semantic diff engine co-located with standard Git repositories. Built in Rust, it provides:
1. **High-Density Symbol Skeletons & Slices:** Extracts function, struct, and trait headers while stripping implementation bodies, reducing agent token burn on file inspections by up to 90%+.
2. **Local Model Context Protocol (MCP) Server (`lt mcp`):** Connects natively to Claude Code, Cursor, and any MCP harness over stdio.
3. **AST Logic Hashing & Semantic Diff:** Normalizes code syntax to mathematically separate true logic modifications from cosmetic formatting/whitespace churn.
4. **Git Co-Location:** Operates seamlessly inside existing Git repositories without requiring teams to migrate away from GitHub or GitLab.

---

## User Stories

1. As an AI coding agent, I want to call `lt_get_symbol_skeleton` via MCP for a source file, so that I receive an outline containing only types and signatures without reading thousands of lines of implementation bodies.
2. As an AI coding agent, I want to call `lt_get_token_slice` for a specific function, so that I receive only that function's body plus the signatures of its callers and dependencies.
3. As a developer, I want to run `lt diff`, so that I can see whether an agent's changes modified actual logic or only comments and formatting.
4. As a developer using Claude Code or Cursor, I want `lt mcp` to run as a local stdio server, so that my agent uses Lattice tools automatically with zero configuration.
5. As an open-source engineer, I want reproducible benchmarks on 3-5 real-world repositories measuring token consumption and task success rate, so that the token reduction claims are verifiably proven.
6. As a developer, I want Lattice to work inside my existing Git repo co-located with `.git/`, so that I never have to change my Git remote or team workflow.

---

## Phased Milestones

- **Phase 1: Skeletons & Slices (Rust first)**
  - Tree-sitter grammar integration for Rust.
  - Body-stripping algorithm to generate high-density skeletons.
  - CLI command: `lt skeleton <file.rs>`.
- **Phase 2: The MCP Server (`lt mcp`)**
  - Stdio JSON-RPC 2.0 server.
  - Expose `lt_get_symbol_skeleton` and `lt_get_token_slice`.
  - Connect and demo live inside Claude Code / Cursor.
- **Phase 3: Semantic Diff & AST Logic Hashing**
  - AST normalization (stripping comments, whitespace, normalizing local variables).
  - SHA-256 logic hash generation per symbol.
  - CLI command: `lt diff`.
- **Phase 4: Embedded Storage (`.lt/store.db`)**
  - SQLite persistence via `rusqlite` tailored to exact query patterns discovered in Phases 1-3.
- **Phase 5: Benchmarks & Multi-Language Expansion**
  - Benchmark suite across 3-5 open-source repos.
  - TypeScript/JavaScript support.

---

## Testing Decisions

### Seams
- **Primary Seam:** The `lt mcp` stdio JSON-RPC interface (sending requests and verifying schema responses).
- **Secondary Seam:** The `lt` CLI process boundary (running `lt skeleton` and checking output).
- **Unit Seam:** AST normalization assertions (code with formatting changes producing identical hashes).

---

## Out of Scope (for v1)

- Centralized cloud forge hosting (web UI, remote Git servers).
- Full autonomous version control replacing Git (deferred until context layer earns it).
- Execution/eval harness and devcontainer sandboxing (deferred to future roadmap).
- Polyglot languages beyond Rust for initial prototype.
