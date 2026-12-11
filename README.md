<div align="center">

# Lattice (`lt`)

### **The AI-Native, Git-Compatible Super VCS**

*Cut AI context bloat. Eliminate formatting diff noise. Run 10–100+ coding agents concurrently without merge hell.*

[![Rust](https://img.shields.io/badge/built%20with-Rust-orange?style=flat-square)](#)
[![Languages](https://img.shields.io/badge/languages-10%20built--in%20%2B%20WASM-blue?style=flat-square)](#-supported-languages)
[![Git Compatible](https://img.shields.io/badge/Git-Co--located-green?style=flat-square)](#-why-lattice)

</div>

---

## ✨ Why Lattice?

Traditional Git was built in 2005 for humans reading line-by-line text diffs. Today's AI coding harnesses (Claude Code, Cursor, Codex, Antigravity) don't think in line breaks—they think in **symbols, syntax trees, and call graphs**.

| Pain Point Today | How Lattice (`lt`) Solves It |
| :--- | :--- |
| **💸 Burning tokens on whole-file dumps** | **`lt skeleton`** strips function bodies via Tree-sitter, serving signatures, types, and doc comments at a fraction of the token cost. |
| **😵 Formatting noise in code reviews** | **AST Logic Hashing** (`sig_hash` + `body_hash`) separates real logic edits from whitespace, comments, and `rustfmt`/`prettier` churn. |
| **💥 Agents clobbering each other's files** | **`lt ws`** gives every agent an isolated **Agent Workspace** backed by an append-only Operation Log—without touching `.git/HEAD`. |
| **🐢 Slow `git stash` & snapshot overhead** | **Hierarchical Merkle Trees + Stat Cache** skip unchanged files and directories in $O(1)$, with realtime `lt watch` OS-event snapshots. |
| **🔒 Vendor lock-in** | **100% Git Co-located:** `.lt/` lives peacefully alongside `.git/`. Keep GitHub, GitLab, or Bitbucket with zero migration friction. |

---

## 🎯 Built for Both Everyday Developers & Enterprise Teams

### For Everyday Developers & Solo Builders
- **Cheaper, sharper AI sessions:** Stop paying for agents to re-read 2,000-line files on every turn.
- **No more `git stash` gymnastics:** Spin up instant `lt ws create` workspaces for side experiments or parallel agent tasks without polluting your Git branches.
- **Zero-dependency single binary (`lt`):** No Docker or external database required locally—just `lt init` inside any existing repo.

### For Engineering Teams & AI-Native Companies
- **Two-tier architecture (`lt` + `lt-server`):** Start with `lt` locally today; scale to self-hosted **`lt-server`** (like GitLab/Bitbucket) for **company-wide context graphs** and **10–100+ concurrent agent sprints**.
- **KV Prefix-Cache Aware MCP:** Deterministic `TokenNode` and `tools/list` serialization preserves LLM prompt/KV caches across concurrent agent turns.
- **Promotion Gates *(roadmap)*:** Verify agent edits in ephemeral Copy-on-Write sandboxes (`APFS` / `OverlayFS` / `OCI`) before anything lands on shared branches.

---

## 🚀 Quickstart

```bash
# 1. Initialize Lattice co-located inside any existing Git repository
lt init

# 2. Extract a high-density symbol skeleton (auto-detects language)
lt skeleton crates/lt-core/src/lib.rs
lt skeleton crates/lt-core/src/lib.rs --exported-only

# 3. Create isolated workspaces for concurrent agents (zero .git/HEAD mutation)
lt ws create claude
lt ws create codex --name auth-refactor
lt ws list

# 4. Snapshot manually or watch realtime OS file events (50ms debounce)
lt ws snapshot claude -m "update token parser"
lt ws status claude
lt watch claude

# 5. Start the local Model Context Protocol (MCP) server
lt mcp

# 6. Measure exact o200k_base BPE token savings & Stat Cache latency
lt bench
lt metrics
```

---

## 🌐 Supported Languages

Lattice parses source code via declarative Tree-sitter queries (`queries/<lang>/symbols.scm`)—shipping **10 languages out of the box** and designed for dynamic **WASM + `.scm` grammar plugins** ([ADR-0013](docs/adr/0013-extensible-wasm-grammar-registry.md)) for global long-tail ecosystems:

| Language | Extensions | Extracted Symbols |
| :--- | :--- | :--- |
| **Rust** | `.rs` | `Function`, `Method`, `Struct`, `Enum`, `Trait` |
| **TypeScript** | `.ts`, `.tsx` | `Function`, `Method`, `Class`, `Interface`, `Enum` |
| **JavaScript** | `.js`, `.jsx`, `.mjs`, `.cjs` | `Function`, `Method`, `Class` |
| **Python** | `.py` | `Function`, `Method`, `Class` |
| **Go** | `.go` | `Function`, `Method`, `Struct` |
| **Java** | `.java` | `Method`, `Class`, `Interface`, `Enum` |
| **C** | `.c`, `.h` | `Function`, `Struct`, `Enum` |
| **C++** | `.cpp`, `.cc`, `.cxx`, `.hpp`, `.hh` | `Function`, `Method`, `Class`, `Struct`, `Enum` |
| **C#** | `.cs` | `Method`, `Class`, `Interface`, `Struct`, `Enum` |
| **Ruby** | `.rb` | `Method`, `Class` |

---

## 📊 Live Verified Benchmarks (Dogfooding Lattice)

Lattice tracks its own repository with `.lt/` and measures real LLM BPE token savings (`tiktoken o200k_base`) on every push to `main` via [`.github/workflows/metrics.yml`](.github/workflows/metrics.yml) (see [docs/benchmarks/README.md](docs/benchmarks/README.md) for methodology):

<!-- LATTICE_METRICS_START -->
Measured with `tiktoken o200k_base` across **29 files** (**182 symbols**):

| Crate / Group | Files | Symbols | Raw Tokens | Skeleton Tokens | Token Cut | Parse Time |
|---|---:|---:|---:|---:|---:|---:|
| `lt-ast` | 7 | 34 | 11521 | 1930 | **-83.2%** | 99.62 ms |
| `lt-cli` | 8 | 23 | 12078 | 1651 | **-86.3%** | 109.40 ms |
| `lt-core` | 1 | 24 | 1762 | 1699 | **-3.6%** | 13.87 ms |
| `lt-git` | 1 | 3 | 154 | 83 | **-46.1%** | 8.72 ms |
| `lt-mcp` | 3 | 19 | 5121 | 816 | **-84.1%** | 43.65 ms |
| `lt-sandbox` | 2 | 19 | 2673 | 1011 | **-62.2%** | 25.10 ms |
| `lt-store` | 7 | 60 | 12522 | 3276 | **-73.8%** | 102.68 ms |
| **Total** | **29** | **182** | **45831** | **10466** | **-77.2%** | **403.04 ms** |

**Stat Cache Snapshot:** cold `20.04 ms` → warm `2.59 ms` (**7.7x faster**)
<!-- LATTICE_METRICS_END -->

---

## 🏗️ Workspace Architecture

```text
lattice/
├── Cargo.toml               # Rust Workspace Manifest
├── GLOSSARY.md              # Ubiquitous Domain Language
├── AGENTS.md                # Agent Guidelines & Workflow Rules
├── queries/                 # Declarative Tree-sitter .scm symbol queries (10 languages)
├── docs/
│   ├── adr/                 # Architecture Decision Records (ADRs 0001–0013)
│   ├── specs/               # Technical Specifications
│   ├── tickets/             # Vertical-Slice Engineering Tickets
│   └── research/            # Deep dives (Git internals, CoW sandboxes, KV prefix caching)
└── crates/
    ├── lt-core/             # Domain models: TokenNode, Symbol, AgentWorkspace, Operation
    ├── lt-ast/              # Tree-sitter parser, dual sig/body logic hashing & skeletons
    ├── lt-store/            # SHA-256 CAS, hierarchical Merkle trees, stat cache & oplog
    ├── lt-git/              # `gix`-first local Git engine (`refs/lattice/*`) + `git` fallback
    ├── lt-mcp/              # Prefix-stable Model Context Protocol stdio server
    ├── lt-sandbox/          # (Planned) Ephemeral CoW sandboxes & Promotion Gates
    ├── lt-server/           # (Planned) Self-hosted enterprise daemon & org context graph
    └── lt-cli/              # The `lt` CLI binary
```

---

## 📚 Learn More

- **[GLOSSARY.md](GLOSSARY.md)** — Canonical domain vocabulary (`Token Tree`, `AST Logic Hash`, `Symbol Skeleton`, `Agent Workspace`, `Promotion Gate`).
- **[docs/specs/0001-lattice-v1.md](docs/specs/0001-lattice-v1.md)** — Full v1 specification and testing seams.
- **[docs/adr/](docs/adr/)** — All architectural decision records (`0001`–`0013`).
- **[docs/research/](docs/research/)** — Primary-source research on Git internals, `gix`, APFS/OverlayFS CoW sandboxes, and LLM KV prefix caching.

---

## 📜 License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option.
