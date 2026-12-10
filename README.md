# Lattice (`lt`)

**AI-Native, Git-Compatible Super VCS & Enterprise Agent Infrastructure**

Lattice is a two-tier, Git-compatible Super VCS built in Rust for AI-native engineering teams:

1. **Local Tool (`lt`)**: A fast, co-located CLI and local MCP engine that makes coding harnesses (Claude Code, Codex, Cursor, Antigravity) dramatically cheaper and faster via **Token Trees**, **Symbol Skeletons**, and **AST Logic Hashing**.
2. **Self-Hosted Enterprise Infra (`lt-server`)**: A horizontally scalable, self-hosted platform (like GitLab or Bitbucket) for **company-wide context graphs**, **10–100+ concurrent Agent Workspaces**, **ephemeral CoW verification gates**, and **Semantic Pull Requests**.

---

## 🔑 Core Pillars

- **📦 Content-Addressed Token Trees (`lt-store` / `lt-ast`):** Stores code as content-addressed AST/Token Trees alongside `.git/`. Tracks **Symbol** identity and **AST Logic Hashes** so formatting and whitespace never cause false diffs or merge conflicts.
- **🤝 Multi-Agent Concurrency & Semantic Merging (`lt-core`):** Isolates 10–100+ concurrent agents in lightweight **Agent Workspaces** backed by an operation log. Merges at the AST symbol level—disjoint functions in the same file auto-merge cleanly.
- **🧪 Ephemeral Verification & Promotion Gates (`lt-sandbox`):** Isolates speculative agent edits in Copy-on-Write snapshots, runs build/test checks, and promotes only verified changes.
- **🔍 Semantic Review & Blast-Radius Engine (`lt diff`):** Generates machine- and human-readable **Semantic Pull Requests** showing exact executable logic changes, caller/callee **Blast Radius**, and SemVer impact.
- **🔗 Enterprise Git-Host Co-location (`lt-git`):** Syncs cleanly with GitHub, GitLab, Bitbucket, or self-hosted Git remotes via standard commits and `refs/lattice/*` with zero migration friction.

---

## 📂 Workspace Architecture

```text
lattice/
├── Cargo.toml               # Rust Workspace Manifest
├── GLOSSARY.md              # Ubiquitous Domain Language
├── AGENTS.md                # Agent Guidelines & Skill Pointers
├── docs/
│   ├── adr/                 # Architecture Decision Records (ADRs 0001–0008)
│   ├── specs/               # Technical Specifications
│   ├── tickets/             # Vertical-Slice Engineering Tickets
│   └── research/            # Systems Analysis (GitHub Spokes, Cursor Continuity)
└── crates/
    ├── lt-core/             # Domain models: TokenTree, Symbol, AgentWorkspace, SemanticMerge
    ├── lt-ast/              # Tree-sitter parsing, skeletons, AST logic hashing & 3-way merge
    ├── lt-store/            # Content-addressed object store (CAS) & embedded/server index
    ├── lt-git/              # `gix`-first local Git engine (`refs/lattice/*`) + optional `git` CLI remote fallback
    ├── lt-mcp/              # Model Context Protocol server (slices, workspaces, diff)
    ├── lt-sandbox/          # (Planned) Ephemeral CoW sandboxes & Promotion Gates
    ├── lt-server/           # (Planned) Self-hosted enterprise daemon & company-wide graph
    └── lt-cli/              # The `lt` CLI binary
```

---

## 🛠️ CLI Quickstart

```bash
# Initialize Lattice co-located with an existing Git repository
lt init

# Create and manage isolated multi-agent workspaces
lt ws create agent-1
lt ws snapshot agent-1 -m "implement auth"
lt ws status agent-1
lt ws list

# Extract a high-density symbol skeleton for an agent
lt skeleton src/main.rs

# Inspect semantic logic diffs (ignoring comments and whitespace)
lt diff

# Start the MCP server for Claude Code / Cursor / Antigravity
lt mcp
```

---

## 📜 License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option.
