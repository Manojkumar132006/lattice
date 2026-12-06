# Cache-Aware MCP Serialization and Prefix Stability

**Status:** Accepted

We decided to make **KV/prefix-cache stability** a first-class architectural invariant across `lt-core`, `lt-ast`, `lt-mcp`, and `lt-server`.

## Context

LLM serving engines (vLLM PagedAttention/APC, Anthropic, OpenAI, DeepSeek) enforce strict byte/token-exact prefix matching. Reordering tool schemas, injecting volatile metadata (timestamps/UUIDs) early in a prompt, or mutating mid-history tool outputs invalidates every downstream KV block, causing $O(N^2)$ prefill latency and cost spikes. Furthermore, multi-agent sprints on `lt-server` can share immutable repository prefixes across 10–100+ concurrent agents if serialization is deterministic and tenant-isolated.

## Considered Options

- **Unordered / Ad-Hoc MCP Payloads**: Simpler serialization, but breaks provider KV prefix caches on every turn and prevents cross-agent prefix sharing.
- **Strict Prefix-Stable, Cache-Aware Context Rendering**: Selected.

## Consequences

1. **Deterministic Ordering (`lt-core` / `lt-mcp`)**: `tools/list` schemas, `TokenNode`s (`BTreeMap`), and `SymbolSkeleton`/`SemanticSlice` outputs are serialized deterministically with zero volatile fields in static prefixes.
2. **Logic-Gated Invalidation (`lt-ast`)**: `AstLogicHash` prevents formatting or comment churn from invalidating an agent's cached symbol context.
3. **Reversible Observation Folding (`lt-mcp`)**: Superseded tool outputs can be collapsed into reversible stubs rather than deleted mid-history, preserving earlier KV blocks.
4. **Two-Tier Multi-Agent Prompts (`lt-server`)**: Prompts are structured as an immutable shared org/repo prefix (`Company-Wide Context Graph` + `SymbolSkeleton`s) followed by an append-only per-`AgentWorkspace` suffix, isolated with org/repo-scoped `cache_salt` / `prompt_cache_key` (and batch-invariant kernels for `PromotionGate` evals).
