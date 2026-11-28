# Lattice (`lt`)

**AI-Native, Token-Efficient Version Control Engine & Agent Harness**

Lattice is a next-generation version control system and agent infrastructure engine. Built to eliminate the impedance mismatch between traditional line-based Git and modern AI agents, Lattice represents source code as **AST Token Trees** rather than flat text files.

Operating as a standalone tool co-located with Git (inspired by Jujutsu `jj`), `lt` works transparently on top of any standard Git host (GitHub, GitLab, Gitea) while slashing AI agent token consumption by up to **90%+**.

---

## 🔑 Key Pillars

- **⚡ Co-located Git Compatibility:** Lives alongside `.git/` in any existing repository. Pushes clean, standard Git commits to GitHub/GitLab with zero migration friction.
- **🧠 Token Trees & AST Logic Hashing:** Parses code into typed syntax trees via Tree-sitter. Cryptographically hashes logic while ignoring whitespace, comments, and formatting churn.
- **🎯 Embedded MCP Server (`lt mcp`):** Native Model Context Protocol server exposing high-density **Symbol Skeletons** and **Semantic Slices** directly to coding agents (Claude Code, Cursor, Antigravity).
- **🧪 Harness for Harnesses:** Sub-second ephemeral sandboxes (Copy-on-Write) and deterministic AST diffs designed as the underlying execution substrate for AI evaluation frameworks.
- **🚀 Zero-Dependency Embedded Storage:** Single standalone Rust binary (`lt`). No background PostgreSQL containers; stores metadata and token graphs locally in `.lt/`.

---

## 📂 Repository Architecture

```text
lattice/
├── Cargo.toml               # Workspace manifest
├── GLOSSARY.md              # Ubiquitous domain vocabulary
├── AGENTS.md                # Agent instructions and skill mappings
├── docs/
│   ├── adr/                 # Architecture Decision Records (ADRs 0001-0006)
│   ├── agents/              # Issue tracker, triage labels, domain layout specs
│   └── research/            # Deep dives into GitHub Spokes & Cursor Continuity
└── crates/
    ├── lt-core/             # Domain entities (Symbol, AstLogicHash, Skeletons)
    ├── lt-ast/              # Tree-sitter parser & AST logic hashing
    ├── lt-store/            # Embedded SQLite storage inside .lt/
    ├── lt-git/              # Git co-location & gix sync bridge
    ├── lt-mcp/              # Local Model Context Protocol stdio server
    └── lt-cli/              # The `lt` CLI binary (init, status, diff, skeleton, mcp)
```

---

## 🛠️ CLI Quickstart

```bash
# Initialize Lattice in an existing Git repository
lt init

# Check semantic status of AST symbols
lt status

# Inspect token-level logic diffs (no whitespace churn)
lt diff

# Extract a high-density token skeleton for an agent
lt skeleton src/main.rs

# Start the MCP server for AI agents
lt mcp
```

---

## 📜 License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option.
