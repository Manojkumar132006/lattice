<div align="center">

<img src="docs/assets/banner.jpg" alt="Lattice (lt) — The AI-native, Git-compatible Super VCS" width="100%" />

<br />

[![Docs](https://img.shields.io/badge/docs-manojkumarlakkala.me%2Flattice-0ea5e9.svg)](https://manojkumarlakkala.me/lattice/)
[![Release](https://img.shields.io/github/v/release/Manojkumar132006/lattice?color=22c55e)](https://github.com/Manojkumar132006/lattice/releases/latest)
[![CI](https://github.com/Manojkumar132006/lattice/actions/workflows/ci.yml/badge.svg)](https://github.com/Manojkumar132006/lattice/actions/workflows/ci.yml)
[![Live Metrics](https://github.com/Manojkumar132006/lattice/actions/workflows/metrics.yml/badge.svg)](https://github.com/Manojkumar132006/lattice/actions/workflows/metrics.yml)
[![License: MIT OR Apache-2.0](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue.svg)](#license)

<p>
  <a href="https://manojkumarlakkala.me/lattice/"><strong>Docs</strong></a> ·
  <a href="#installation">Install</a> ·
  <a href="#how-to-use">How to Use</a> ·
  <a href="#benchmarks">Benchmarks</a> ·
  <a href="#supported-languages">Languages</a> ·
  <a href="#architecture">Architecture</a>
</p>

</div>

---

## Why Lattice?

Git tracks raw text lines for humans. Coding agents think in **symbols, syntax trees, and call graphs**. Lattice runs co-located alongside `.git/`—requiring zero migration off GitHub, GitLab, or Bitbucket—while giving agents:

- **Token-efficient context (`lt skeleton`):** Strips function bodies via Tree-sitter to serve signatures, types, and doc comments at a fraction of the token cost.
- **Formatting-immune diffs (`lt diff`, `lt merge`):** Dual AST Logic Hashing (`sig_hash` + `body_hash`) separates executable logic changes from whitespace, comments, and formatter churn.
- **Isolated Agent Workspaces (`lt ws`):** Every agent works in its own `AgentWorkspace` backed by an append-only Operation Log and hierarchical Merkle trees—without touching `.git/HEAD`.
- **Verified Promotion Gates (`lt verify`, `lt ws promote`):** Materializes workspace snapshots into ephemeral Copy-on-Write sandboxes, runs your test suite, and blocks unverified workspaces from promoting to protected branches.

---

## Installation

### Homebrew (macOS / Linux)

```bash
brew install Manojkumar132006/tap/lattice
```

### Windows (PowerShell — Prebuilt Binary)

No Rust, Cargo, or Visual Studio Build Tools required:

```powershell
irm https://raw.githubusercontent.com/Manojkumar132006/lattice/main/install.ps1 | iex
```

*(Downloads `lt.exe` to `%LOCALAPPDATA%\lattice\bin` and adds it to your user `PATH`. If you use WSL2, you can also run `brew install Manojkumar132006/tap/lattice`.)*

### From Source (Cargo)

Requires Rust 1.80+ (on Windows, also install [Visual Studio C++ Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the **Desktop development with C++** workload):

```bash
git clone https://github.com/Manojkumar132006/lattice.git
cd lattice
cargo install --path crates/lt-cli
```

Verify the `lt` binary is on your `PATH`:

```bash
lt --version
```

### Upgrading

- **macOS / Linux (Homebrew):**

  ```bash
  brew update
  brew upgrade lattice
  ```

- **Windows (PowerShell):**

  Re-run the installer to overwrite `%LOCALAPPDATA%\lattice\bin\lt.exe` with the latest GitHub release (your `PATH` entry is preserved):

  ```powershell
  irm https://raw.githubusercontent.com/Manojkumar132006/lattice/main/install.ps1 | iex
  ```

- **From Source (Cargo):**

  ```bash
  git pull
  cargo install --path crates/lt-cli --force
  ```

### Install with an AI Agent

Paste this prompt into **Claude Code**, **Antigravity**, **Cursor**, **Codex**, or any coding agent with terminal access:

> Install Lattice (`lt`) for my OS (`brew install Manojkumar132006/tap/lattice` on macOS/Linux, or `irm https://raw.githubusercontent.com/Manojkumar132006/lattice/main/install.ps1 | iex` on Windows), verify `lt --version`, run `lt init` in this repository, and configure my agent harness with `lt install --agent <antigravity|claude|cursor|codex|vscode|gemini|windsurf|opencode|all> --global --with-hook`.

---

## How to Use

### 1. Initialize in any Git repository

`.lt/` lives co-located alongside `.git/` without modifying your Git branches or history.

```bash
cd your-repo
lt init
```

### 2. Cut AI context bloat with skeletons

Extract a high-density symbol skeleton for any supported source file:

```bash
lt skeleton crates/lt-core/src/lib.rs
lt skeleton crates/lt-core/src/lib.rs --exported-only
```

### 3. Run parallel agents in isolated workspaces

Give each coding agent its own workspace and record snapshots manually or automatically on file changes:

```bash
# Create isolated workspaces (zero .git/HEAD mutation)
lt ws create claude
lt ws create codex --name auth-refactor
lt ws list

# Record snapshots manually or watch OS file events (50ms debounce)
lt ws snapshot claude -m "refactor token parser"
lt ws status claude
lt watch claude
```

### 4. Semantic diff, merge, and rebase

Inspect executable logic mutations, SemVer impact, and caller blast radius—or merge/rebase across workspaces at the symbol level:

```bash
lt diff --ws claude
lt diff old.rs new.rs
lt merge base.rs ours.rs theirs.rs
lt rebase auth-refactor --onto main
lt undo auth-refactor
```

### 5. Verify in an isolated sandbox before promoting

Run checks inside an ephemeral Copy-on-Write sandbox (`lt-sandbox`). Unverified workspaces are blocked from promoting to protected branches (`main`, `master`, `production`):

```bash
lt verify auth-refactor --cmd "cargo test --workspace"
lt ws promote auth-refactor --to main
```

### 6. Connect your AI harness via MCP

Lattice ships a prefix-cache-aware Model Context Protocol server (`lt mcp`) exposing `lt_workspace_snapshot`, `lt_find_symbols`, `lt_get_symbol_skeleton`, `lt_get_token_slice`, `lt_semantic_diff`, and `lt_workspace_verify`.

Auto-configure your harness (MCP server, workflow rules, and optional `PreToolUse` hook) with one command:

```bash
lt install --agent antigravity --global --with-hook   # or: claude, cursor, codex, vscode, gemini, windsurf, opencode, all
```

See **[docs/mcp-setup.md](docs/mcp-setup.md)** for manual configs for **Claude Code**, **Cursor**, **Antigravity**, and **Codex**.

Or add `.mcp.json` at your repository root (already included in this repo):

```json
{
  "mcpServers": {
    "lattice": {
      "command": "lt",
      "args": ["mcp"]
    }
  }
}
```

Inspect real `o200k_base` token savings from your MCP sessions or launch the interactive TUI (just run `lt` with no subcommand):

```bash
lt          # opens the interactive TUI (use `lt --help` for commands)
lt metrics
lt bench
```

---

## Benchmarks

Lattice dogfoods itself on this repository and measures real LLM BPE token savings (`tiktoken o200k_base`) on every push to `main` via [`.github/workflows/metrics.yml`](.github/workflows/metrics.yml). See [docs/benchmarks/README.md](docs/benchmarks/README.md) for methodology.

<!-- LATTICE_METRICS_START -->
Measured with `tiktoken o200k_base` across **36 files** (**256 symbols**):

| Crate / Group | Files | Symbols | Raw Tokens | Skeleton Tokens | Token Cut | Parse Time |
|---|---:|---:|---:|---:|---:|---:|
| `Formula` | 1 | 2 | 404 | 400 | **-1.0%** | 66.55 ms |
| `lt-ast` | 7 | 34 | 11521 | 1930 | **-83.2%** | 184.36 ms |
| `lt-cli` | 11 | 57 | 20727 | 2933 | **-85.8%** | 317.76 ms |
| `lt-core` | 1 | 24 | 1762 | 1699 | **-3.6%** | 25.93 ms |
| `lt-git` | 2 | 17 | 2587 | 921 | **-64.4%** | 47.73 ms |
| `lt-mcp` | 3 | 21 | 6703 | 991 | **-85.2%** | 91.60 ms |
| `lt-sandbox` | 2 | 19 | 2673 | 1011 | **-62.2%** | 48.67 ms |
| `lt-server` | 2 | 22 | 2684 | 1153 | **-57.0%** | 49.42 ms |
| `lt-store` | 7 | 60 | 12522 | 3276 | **-73.8%** | 190.07 ms |
| **Total** | **36** | **256** | **61583** | **14314** | **-76.8%** | **1022.09 ms** |

**Stat Cache Snapshot:** cold `10.68 ms` → warm `3.45 ms` (**3.1x faster**)
<!-- LATTICE_METRICS_END -->

---

## Supported Languages

Declarative Tree-sitter symbol queries (`queries/<lang>/symbols.scm`) ship for 10 languages out of the box, with a WASM grammar plugin registry designed for long-tail ecosystems ([ADR-0013](docs/adr/0013-extensible-wasm-grammar-registry.md)):

| Language | Extensions | Extracted Symbols |
| :--- | :--- | :--- |
| Rust | `.rs` | `Function`, `Method`, `Struct`, `Enum`, `Trait` |
| TypeScript | `.ts`, `.tsx` | `Function`, `Method`, `Class`, `Interface`, `Enum` |
| JavaScript | `.js`, `.jsx`, `.mjs`, `.cjs` | `Function`, `Method`, `Class` |
| Python | `.py` | `Function`, `Method`, `Class` |
| Go | `.go` | `Function`, `Method`, `Struct` |
| Java | `.java` | `Method`, `Class`, `Interface`, `Enum` |
| C | `.c`, `.h` | `Function`, `Struct`, `Enum` |
| C++ | `.cpp`, `.cc`, `.cxx`, `.hpp`, `.hh` | `Function`, `Method`, `Class`, `Struct`, `Enum` |
| C# | `.cs` | `Method`, `Class`, `Interface`, `Struct`, `Enum` |
| Ruby | `.rb` | `Method`, `Class` |

---

## Architecture

| Crate | Responsibility |
| :--- | :--- |
| [`lt-core`](crates/lt-core) | Domain models (`TokenNode`, `Symbol`, `AgentWorkspace`, `Operation`, `PromotionGate`) |
| [`lt-ast`](crates/lt-ast) | Tree-sitter parser, dual sig/body logic hashing, skeletons, slices, semantic diff/merge |
| [`lt-store`](crates/lt-store) | SHA-256 CAS, hierarchical Merkle trees, Stat Cache, Operation Log, rebase & undo |
| [`lt-git`](crates/lt-git) | In-process `gix` Git engine (`refs/lattice/*`), `git` CLI fallback & PR briefs |
| [`lt-mcp`](crates/lt-mcp) | Prefix-stable MCP stdio server (`lt_workspace_verify` + reversible KV stubs) |
| [`lt-sandbox`](crates/lt-sandbox) | Ephemeral CoW verification sandboxes (`LocalCowBackend`, `OciSandboxBackend`) |
| [`lt-server`](crates/lt-server) | Self-hosted HTTP/SSE MCP server, cache isolation & WAL/Git Smart HTTP traits |
| [`lt-cli`](crates/lt-cli) | The `lt` CLI binary & interactive `ratatui` TUI |

---

## Documentation

Read the full documentation at **[manojkumarlakkala.me/lattice](https://manojkumarlakkala.me/lattice/)**.

- **[MCP Setup Guide](docs/mcp-setup.md)** — Copy-paste configs for Claude Code, Cursor, Antigravity & Codex
- **[Benchmarks & Telemetry](docs/benchmarks/README.md)** — `o200k_base` token-reduction methodology
- **[Lattice v1 Spec](docs/specs/0001-lattice-v1.md)** — Core architecture and testing seams
- **[Glossary](GLOSSARY.md)** — Canonical domain vocabulary
- **[ADRs (`0001`–`0013`)](docs/adr/)** — Architecture Decision Records
- **[Research Notes](docs/research/)** — Git internals, CoW sandboxes & KV prefix caching

---

## License

Dual-licensed under [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option.
