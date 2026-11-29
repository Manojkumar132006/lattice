# 04: Local Model Context Protocol Server (`lt mcp`)

**What to build:** A JSON-RPC 2.0 stdio server running `lt mcp` that implements the official MCP specification, exposing `lt_get_symbol_skeleton` so Claude Code or Cursor can query token-efficient skeletons as a native agent tool.

**Blocked by:** 03: High-Density Symbol Skeleton Generation & CLI (`lt skeleton`)

**Status:** ready-for-agent

## Sub-Tickets / Implementation Tasks
- [ ] **4.1: JSON-RPC 2.0 Stdio Framing:** Build a clean loop over standard input (`stdin`) that reads newline-delimited JSON requests and writes JSON responses to standard output (`stdout`).
- [ ] **4.2: MCP Protocol Handshake (`initialize` & `tools/list`):** Implement the official MCP handshake: return `serverInfo: { name: "lattice-mcp", version: "0.1.0" }`, and advertise tool `lt_get_symbol_skeleton` with its JSON schema.
- [ ] **4.3: Tool Execution (`tools/call`):** Wire the `lt_get_symbol_skeleton` tool call directly to `lt-ast`'s skeleton generator, returning the skeleton text in the tool content payload.
- [ ] **4.4: Live Agent Integration Demo:** Register `lt mcp` in your local Claude Code (`~/.claude.json`) or Cursor settings and verify an agent calling it live.
