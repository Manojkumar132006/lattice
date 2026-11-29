# Lattice (`lt`)

**AI-Native Context Layer & Semantic Diff Engine for Coding Agents**

Lattice is an open-source tool co-located with standard Git repositories (inspired by Jujutsu `jj`). It solves the primary bottleneck in agentic software engineering: **context bloat** and **superficial line diff churn**.

Instead of dumping multi-thousand-line files into LLM prompts, Lattice uses Tree-sitter to serve high-density **Symbol Skeletons** and **Semantic Slices** directly to agents via the **Model Context Protocol (MCP)**—slashing token consumption while preserving full syntactic awareness.

---

## 🔑 Core Capabilities

- **🎯 Embedded MCP Server (`lt mcp`):** Connects natively to Claude Code, Cursor, and any MCP harness over stdio. Serves high-density symbol skeletons (signatures without bodies).
- **🧠 Semantic Diff & AST Logic Hashing:** Mathematically distinguishes true executable logic changes from cosmetic formatting, Rustfmt/Prettier styling, and comment updates.
- **⚡ Co-located Git Compatibility:** Operates seamlessly alongside `.git/` in any existing repository. Zero migration friction; your GitHub/GitLab remotes and team workflows remain untouched.
- **🚀 Zero-Dependency Single Binary (`lt`):** Written in high-performance Rust. No external background databases or Docker containers required.

---

## 🛠️ CLI Quickstart

```bash
# Initialize Lattice co-located with an existing Git repository
lt init

# Extract a high-density token skeleton for an agent (signatures without bodies)
lt skeleton src/main.rs

# Inspect semantic logic diffs (ignoring comments and whitespace)
lt diff

# Start the MCP server for Claude Code / Cursor
lt mcp
```

---

## 📚 Documentation & Architecture

- **[GLOSSARY.md](GLOSSARY.md)**: Ubiquitous domain language.
- **[docs/adr/](docs/adr/)**: Architectural Decision Records (ADRs 0001–0007).
- **[docs/specs/](docs/specs/)**: Detailed v1 feature specifications and testing seams.
- **[docs/research/](docs/research/)**: In-depth systems analysis of GitHub Spokes and Cursor's Continuity engine.

---

## 📜 License

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option.
