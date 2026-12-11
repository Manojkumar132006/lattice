# Embedded Model Context Protocol (MCP) Server for Context Slicing

We decided to embed a native Model Context Protocol (MCP) server directly into the Lattice core engine, exposing Tree-sitter skeletons, SCIP symbol graphs, and semantic slices to AI agents.

## Context

AI agents operating over standard REST APIs must dump full files or coarse text chunks into their context windows, consuming tens of thousands of tokens per turn and triggering "lost-in-the-middle" reasoning errors.

## Considered Options

- **REST / GraphQL Document API**: Dumps full file contents. Results in ~97% token bloat and high inference latency for autonomous agents.
- **Client-side Local Indexing Tool**: Requires every developer and agent to run separate local parsers and embedding databases.
- **Embedded MCP Server in Lattice**: Selected. Standardized agent interface serving high-density symbol skeletons and precise caller/callee slices directly from the forge kernel.

## Consequences

Reduces agent token consumption per interaction by up to 97%. Agents interact via standard MCP tools (`get_symbol_skeleton`, `get_semantic_slice`, `find_callers`).
