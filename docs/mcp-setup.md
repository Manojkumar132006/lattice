# Connecting Lattice (`lt mcp`) to AI Coding Harnesses

Running `lt mcp` inside your coding harness lets the agent call `lt_get_symbol_skeleton`, `lt_get_token_slice`, `lt_semantic_diff`, `lt_workspace_snapshot`, and `lt_workspace_verify` natively — cutting prompt tokens and logging every real saving to `.lt/metrics.jsonl`.

## 1. Prerequisites

Install `lt` and initialize your repository once:

```bash
brew install Manojkumar132006/tap/lattice   # or: cargo install --path crates/lt-cli
cd your-repo
lt init
lt ws create dev
```

Confirm `lt` is on your `PATH`:

```bash
which lt
lt --version
```

---

## 2. Configure Your Harness

The fastest way to register `lt mcp` (and optionally the `PreToolUse` hook) is:

```bash
lt install --agent claude --with-hook   # or: cursor, antigravity, codex, vscode, gemini, windsurf, opencode, all
```

*(Supports `--global` for user-level configs, `--bin <path>` for GUI PATH overrides, `--path <file>`, and `--dry-run`.)*

Or configure manually:

### Claude Code

Either run the CLI command:

```bash
claude mcp add lattice -- lt mcp
```

Or commit a `.mcp.json` at the root of your repository:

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

### Cursor

Add `.cursor/mcp.json` in your repository (or configure globally in Cursor Settings → MCP):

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

### Antigravity

Open **MCP Servers** in Antigravity settings and add:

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

*(If your GUI does not inherit `PATH`, use the full path from `which lt` on macOS/Linux — e.g. `"/opt/homebrew/bin/lt"` — or `where lt` on Windows — e.g. `"C:\\Users\\<you>\\.cargo\\bin\\lt.exe"`.)*

### OpenAI Codex CLI

Add to `~/.codex/config.toml`:

```toml
[mcp_servers.lattice]
command = "lt"
args = ["mcp"]
```

---

## 3. Tell Agents to Use Lattice First

Even with MCP enabled, coding agents default to reading whole files unless instructed otherwise. Add this short snippet to your repo's `AGENTS.md` or `CLAUDE.md`:

```markdown
## Lattice Workflow
- Call `lt_workspace_snapshot` before editing files in a workspace.
- Prefer `lt_get_symbol_skeleton` and `lt_get_token_slice` over reading entire source files.
- Call `lt_workspace_verify` to verify changes inside an isolated sandbox before promoting.
```

---

## 4. Verify & Measure Token Savings

After a few agent turns, run:

```bash
lt metrics
```

You should see exact `tiktoken o200k_base` token counts logged from `.lt/metrics.jsonl` (gitignored):

```text
Lattice MCP Session Metrics (12 calls | 18420 raw -> 3104 served tokens | 15316 saved, -83.1%)
```

*(Tip: `lt_get_symbol_skeleton` and `lt_get_token_slice` return compact reversible stubs `[lt:cached hash=...]` when called again on unchanged output. Pass `"refresh": true` whenever you need the full text re-emitted.)*

---

## 5. Opt-in `PreToolUse` Hook

To nudge agents away from raw `read_file` or `grep` calls on supported source files (`.rs`, `.ts`, `.tsx`, `.js`, `.py`, `.go`, etc.) while allowing non-source files (`README.md`, `Cargo.toml`, `package.json`) through untouched, wire the provided [`docs/hooks/lt-pretooluse-hook.sh`](hooks/lt-pretooluse-hook.sh) script as a `PreToolUse` hook in your harness configuration:

```json
{
  "hooks": {
    "PreToolUse": [
      {
        "matcher": "read_file|Read|view_file|grep|Grep|grep_search",
        "hooks": [
          {
            "type": "command",
            "command": "sh docs/hooks/lt-pretooluse-hook.sh"
          }
        ]
      }
    ]
  }
}
```
