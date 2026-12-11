# Research Report: LLM Prefix/KV Caching & Cache-Aware Context Engineering for AI Coding Agents

**Date:** 2026-12-06  
**Trigger:** Motivating problem statement from YouTube video *"Why your AI agent re-reads everything"* (`w6VbNcq7WAE`)  
**Scope:** Primary-source synthesis of LLM KV/prefix caching mechanics, security/determinism boundaries, 2026 agent cache-engineering literature, commercial provider APIs (Anthropic, OpenAI, DeepSeek), and concrete architectural requirements for Lattice ([`lt-core`](file:///Users/manojkumarlakkala/Work/lattice/crates/lt-core/src/lib.rs), [`lt-ast`](file:///Users/manojkumarlakkala/Work/lattice/crates/lt-ast/src/lib.rs), [`lt-mcp`](file:///Users/manojkumarlakkala/Work/lattice/crates/lt-mcp/src/lib.rs), and `lt-server`).

> [!NOTE]
> **Video `w6VbNcq7WAE` Verification Status:** Web search queries for `w6VbNcq7WAE` and `"Why your AI agent re-reads everything"` returned no indexed transcript, speaker list, or video metadata for the specific YouTube ID. Accordingly, no specific claims are attributed to `w6VbNcq7WAE`; it is treated strictly as the motivating problem statement (stateless LLMs re-reading expanding agent histories across turns).

---

## 1. Foundations: PagedAttention, Prefix Hashing, and Provider Mechanics

### 1.1 PagedAttention & vLLM Automatic Prefix Caching (APC)
- **PagedAttention (`arXiv:2309.06180`, Kwon et al., SOSP 2023):** Traditional LLM serving allocates contiguous GPU memory for each request's Key-Value (KV) cache, causing severe internal and external fragmentation. PagedAttention partitions each request's KV cache into fixed-size **blocks (pages)** allocated non-contiguously in physical GPU memory and mapped via a **block table**—eliminating near-total fragmentation, enabling KV sharing within and across requests, and improving serving throughput by $2\times$–$4\times$ over FasterTransformer and Orca.
- **vLLM Automatic Prefix Caching (`docs.vllm.ai`):** Built atop PagedAttention, APC (`--enable-prefix-caching` / `enable_prefix_caching=True`) tracks discrete KV blocks via **content hash chains** and reuses the longest sequence of full blocks at the start of a prompt that matches an existing cached entry, skipping redundant prefill compute.
- **Tenant Isolation via `cache_salt` (`docs.vllm.ai`, CVE-2025-46570):** Because global prefix sharing exposes a timing side-channel (Time-to-First-Token differences), vLLM supports an optional `cache_salt` request parameter injected into the cryptographic hash of the **first block** of a request. Only requests with the exact same `cache_salt` can share KV blocks. vLLM explicitly notes that `cache_salt` is **not** a complete standalone tenant isolation boundary—strict multi-tenant isolation requires dedicated instances or an authenticating/scoping gateway.

### 1.2 Commercial LLM Provider Prefix Caching Comparison

| Provider | Activation | Granularity & Minimums | TTL / Retention | Pricing / Metrics | Tenant / Routing Control |
|---|---|---|---|---|---|
| **Anthropic** (`docs.anthropic.com`) | Explicit `cache_control: {"type": "ephemeral"}` breakpoints or top-level automatic caching | Model-dependent minimum: **1,024**, **2,048**, or **4,096** tokens (shorter blocks silently ignored); strict prefix-match rule | **5-min** default or **1-hour** extended TTL (refreshed on hit) | **1.25×** write (5m) / **2×** write (1h); **0.1×** read (90% savings) | Organization/API-scoped |
| **OpenAI** (`platform.openai.com`) | Automatic for eligible prompts | Minimum **1,024 tokens**, cached in **128-token** increments | `prompt_cache_retention`: `"in_memory"` (5–10m, up to 1h) or `"24h"` | Discounted cached input tokens (up to ~90–95% depending on tier) | `prompt_cache_key` anchors prefix hashing / server routing and separates accounting |
| **DeepSeek** (`api-docs.deepseek.com`) | Automatic Context Caching on Disk (no SDK flags) | **64-token** storage units; strict token-by-token / byte-for-byte prefix match | Managed server-side on distributed disk array | ~90% discount on hits; `usage` reports `cache_read_input_tokens` / `prompt_cache_hit_tokens` | Managed server-side |

**Universal Invariant:** Across vLLM, Anthropic, OpenAI, and DeepSeek, prefix matching is **strictly prefix-ordered and byte/token-exact**. A single changed byte, reordered JSON key, unstable timestamp, or modified tool schema early in the prompt invalidates **every downstream KV block**.

---

## 2. Security, Auditing, and Numerical Determinism

### 2.1 Cross-User Side-Channel Risks (`arXiv:2502.07776`, Gu et al., ICML 2025)
In *"Auditing Prompt Caching in Language Model APIs"*, Gu, Li, Kuditipudi, Liang, and Hashimoto developed a statistical hypothesis-testing framework over TTFT/latency variations:
- Across **17 audited real-world LLM API providers**, **8** implemented prompt caching and **7 implemented global cache sharing across different users** (including OpenAI), enabling timing side-channel inference of whether another user recently sent a specific prefix.
- Timing variations also leaked proprietary model architecture details (e.g., behavioral evidence that OpenAI's `text-embedding-3-small` uses a decoder-only Transformer architecture).

### 2.2 Determinism vs. "Exact" Shortcuts (`arXiv:2611.29663`, Rane, 2026)
In *"Exact on Paper: Which LLM Serving Shortcuts Flip Graded Answers, Measured Against the Noise of Reordering the Same Requests"*, Sharven Rane evaluated serving optimizations documented as mathematically "exact" (prefix caching, chunked prefill, speculative decoding) in engines like vLLM:
- Under default GPU kernels, enabling prefix caching or chunked prefill flipped individual graded answers on **~1.47% to 1.78%** of requests—within the "scheduling floor" of simply reordering identical requests.
- Enabling **batch-invariant kernels** made prefix caching and speculative decoding **bitwise identical** (zero flips), whereas reduced-precision **FP8 KV caches** continued to flip outputs.

---

## 3. 2026 Agent Cache-Engineering Literature

Long-horizon coding agents turn statelessness into a quadratic prefill bottleneck while simultaneously suffering from naive context compaction (which mutates the prefix and destroys KV cache hits). Four 2026 papers directly address this tension:

1. **Cache Engineering for Agents (`arXiv:2610.28577`, Fu et al., 2026 — Tsinghua University):**
   - Proposes **cache engineering**—letting agents manipulate active KV cache directly via `drop` (excluding selected cache segments from future attention) and `repos` (adjusting position encodings of retained keys) without altering the text trajectory or re-prefilling retained context.
   - Co-designed with the **AKV** serving engine to handle history-dependent cache states under a stateless API; a tool-response rolling-drop policy improved P95 latency, throughput, cost, and benchmark accuracy over threshold-triggered summarization.

2. **Contexture: Runtime Context Eviction for High-Throughput Agent Serving (`arXiv:2611.26980`, Hong et al., Nov 2026 — NTU, A*STAR, Microsoft, SuperMem):**
   - Identifies **shared GPU HBM KV-cache pressure** as the primary throughput bottleneck for concurrent coding agents (e.g., Codex, Hermes, OpenClaw).
   - Finds that **~64% of final-history tokens** are superseded intermediate tool outputs ("observation bloat").
   - Separates full harness history from model execution context and correlates tool-execution logs with live global KV pressure and prefix residency to decide *when* memory pressure justifies sacrificing cached prefix computations to prune superseded context.

3. **ReFold: Training-Free Reversible Inter-Turn Context Folding (`arXiv:2610.07863`, Su et al., 2026):**
   - Operates purely as a **rendering layer** over append-only agent history using **chunked rendering** (updating the cached prefix periodically every few steps rather than every turn, preserving multi-turn prefix hits).
   - Applies two reversible operators: **Stub Replacement** (replacing repeated earlier content with a lightweight stub) and **Turn Folding** (folding completed turns into one-line notes), restorable from underlying history.
   - Reported gains: up to **$2.5\times$** token reduction, **$0.5\times$** KV-cache memory per session, **92%** fewer forced compactions, **$1.7\times$** throughput, and **$3.4\times$** serving cost reduction.

4. **DMC-5: Dual-Model Collaboration with Cache-Aware Context Compression (`arXiv:2611.30412`, Li et al., 2026):**
   - Decouples full-history integration from active step-by-step decision-making across two collaborating models, using cache-aware compression so the active decision model preserves high prefix-cache hit rates across long horizons.

---

## 4. Concrete Design Requirements for Lattice

Lattice's existing architecture ([ADR-0003](file:///Users/manojkumarlakkala/Work/lattice/docs/adr/0003-embedded-mcp-context-slicing.md), [ADR-0008](file:///Users/manojkumarlakkala/Work/lattice/docs/adr/0008-super-vcs-two-tier-architecture.md)) already contains key primitives that map directly onto prefix-cache-aware context engineering. Below are the concrete requirements per component:

### 4.1 `lt-mcp`: Deterministic Tool & Skeleton Serialization
In [`crates/lt-mcp/src/lib.rs`](file:///Users/manojkumarlakkala/Work/lattice/crates/lt-mcp/src/lib.rs), `McpServer` currently serves `tools/list` (`lt_get_symbol_skeleton`, `lt_semantic_diff`) via `serde_json::json!`. Because every provider enforces strict byte/token prefix matching:
1. **Stable Tool Ordering & Schemas:** `tools/list` MUST emit tool definitions and `inputSchema` properties in a fixed, canonical order with zero dynamic timestamps, UUIDs, or runtime-dependent descriptions so the agent's system + tool-definition prefix (typically $>1,024$ tokens) never invalidates across turns or sessions.
2. **Deterministic Skeleton & Slice Rendering:** `SymbolSkeleton` and `SemanticSlice` ([`crates/lt-core/src/lib.rs#L115-L130`](file:///Users/manojkumarlakkala/Work/lattice/crates/lt-core/src/lib.rs#L115-L130)) currently hold `Vec<Symbol>`, `Vec<String>` (`caller_signatures`, `dependency_signatures`). `lt-mcp` MUST sort these deterministically (e.g., by canonical symbol ID / dependency order) and strip ephemeral metadata (line/byte offsets if unused, or volatile workspace IDs) from cached prefix blocks.
3. **Chunked / Append-Only Prefix Layout & Reversible Stubs:** Adopt **ReFold**-style chunked rendering and **Contexture**-style supersession tracking:
   - Front-load static repo/module skeletons and tool schemas at the start of the prompt (exceeding the **1,024-token** Anthropic/OpenAI threshold and aligning cleanly to **64/128-token** block boundaries).
   - Never mutate earlier turns' `SymbolSkeleton` outputs in place on every step; emit superseded file reads as lightweight reversible stubs referencing `ObjectHash` / `AstLogicHash` so agents can re-fetch via `lt_get_token_slice` if needed without blowing HBM KV capacity.

### 4.2 `lt-core`: `BTreeMap`-Ordered `TokenNode`s as a Canonical Cache Key
[`crates/lt-core/src/lib.rs#L67-L79`](file:///Users/manojkumarlakkala/Work/lattice/crates/lt-core/src/lib.rs#L67-L79) already defines `TokenNode::Tree { entries: BTreeMap<String, ObjectHash> }` and `TokenNode::SymbolTree { file_path: String, symbols: BTreeMap<String, AstLogicHash> }`.
- Because Rust's `BTreeMap` guarantees deterministic lexicographical key ordering (unlike `HashMap`), serializing a `TokenNode` produces a **byte-identical canonical representation** across runs, machines, and concurrent agents.
- **Requirement:** Formalize a canonical serializer (e.g., sorted JSON or canonical CBOR/bincode for hashing, plus deterministic Markdown/text projection for LLM prompts) keyed by `TokenNode` `ObjectHash`. Any two agents reading the same `TokenNode` subtree will generate the exact same prompt bytes, guaranteeing a **100% prefix match** on shared repo context.

### 4.3 `lt-ast`: `AstLogicHash` for Cache-Friendly Invalidation
[`crates/lt-ast/src/lib.rs#L13-L24`](file:///Users/manojkumarlakkala/Work/lattice/crates/lt-ast/src/lib.rs#L13-L24) computes `AstLogicHash` by normalizing whitespace and stripping `//` and `#` comments (with Tree-sitter CST/AST normalization planned in [Ticket 03](file:///Users/manojkumarlakkala/Work/lattice/docs/tickets/03-symbol-skeleton-generation-and-cli.md)).
- **Why this matters for KV caches:** In standard Git-based agent harnesses, reformatting a file, adding a comment, or changing an internal function body changes the raw file text and **invalidates the agent's entire downstream KV prefix**.
- **Requirement:** Gate context-prefix invalidation on **`AstLogicHash`** (and public signature hashes for `SymbolSkeleton`s) rather than raw Git blob SHA-1/SHA-256:
  - Formatting-only or comment-only edits produce an unchanged `AstLogicHash` $\rightarrow$ **zero KV prefix invalidation**.
  - Internal body edits that preserve a symbol's signature leave `SymbolSkeleton` unchanged $\rightarrow$ agents inspecting callers/architecture retain their cached skeleton prefix and only append the updated `SemanticSlice` at the tail of the prompt.

### 4.4 `lt-server`: Shared Company-Wide Prefix + `cache_salt` Tenant Isolation (10–100+ Concurrent Agents)
Per [ADR-0008](file:///Users/manojkumarlakkala/Work/lattice/docs/adr/0008-super-vcs-two-tier-architecture.md), `lt-server` coordinates **10–100+ concurrent `AgentWorkspace`s** against a **Company-Wide Context Graph**. Running 100 agents concurrently without shared prefix caching multiplies prefill compute and HBM KV pressure by $100\times$, while naive global sharing introduces Gu et al.'s (`arXiv:2502.07776`) cross-tenant timing side-channel:
1. **Two-Tier Prefix Architecture:**
   - **Shared Org/Repo Prefix:** Canonical `lt-mcp` tool schemas + sorted `TokenNode` company/repo-level `SymbolSkeleton`s placed at the front of every agent's prompt so all 10–100+ agents within the same trust boundary share the same prefilled KV blocks.
   - **Per-Workspace Dynamic Suffix:** `AgentWorkspace` diffs (`base_tree` $\rightarrow$ `head_tree`), active `SemanticSlice`s, and turn-by-turn tool outputs placed strictly *after* the shared prefix.
2. **Scoped `cache_salt` / `prompt_cache_key` Injection:**
   - When `lt-server` proxies or routes inference to **vLLM**, inject a cryptographically derived `cache_salt` scoped to `(org_id, repo_visibility_tier / trust_group)`—preventing cross-tenant TTFT timing leaks while still allowing intra-org agents to share repo KV blocks.
   - When targeting **OpenAI**, pass a stable `prompt_cache_key` per `(org_id, repo_id, base_tree_hash)` to anchor server routing and prevent cross-tenant pollution.
   - Following vLLM's own security guidance, pair `cache_salt` with `lt-server`'s auth/scoping gateway (and dedicated inference pools for strict multi-tenant SaaS boundaries).
3. **Reproducibility & Evaluation:** For `PromotionGate` / eval harnesses running deterministic checks, prefer batch-invariant inference kernels (`arXiv:2611.29663`) over FP8 KV caches if bitwise reproducibility of graded outputs is required.

---

## 5. Primary Sources Cited
1. Kwon, W., et al. (2023). *Efficient Memory Management for Large Language Model Serving with PagedAttention*. SOSP 2023. [`arXiv:2309.06180`](https://arxiv.org/abs/2309.06180)
2. vLLM Documentation. *Automatic Prefix Caching* & `cache_salt` security guidance. [`docs.vllm.ai/en/latest/design/prefix_caching.html`](https://docs.vllm.ai/en/latest/design/prefix_caching.html)
3. Gu, C., Li, X. L., Kuditipudi, R., Liang, P., & Hashimoto, T. (2025). *Auditing Prompt Caching in Language Model APIs*. ICML 2025. [`arXiv:2502.07776`](https://arxiv.org/abs/2502.07776)
4. Fu, et al. (2026). *Cache Engineering for Agents*. [`arXiv:2610.28577`](https://arxiv.org/abs/2610.28577)
5. Hong, et al. (2026). *Contexture: Runtime Context Eviction for High-Throughput Agent Serving*. [`arXiv:2611.26980`](https://arxiv.org/abs/2611.26980)
6. Su, et al. (2026). *ReFold: Training-Free Reversible Inter-Turn Context Folding for Long-Horizon Agents*. [`arXiv:2610.07863`](https://arxiv.org/abs/2610.07863)
7. Li, H., Tu, X., Wang, Y., Ren, J., & Zhang, X. (2026). *DMC-5: Dual-Model Collaboration with Cache-aware Context Compression for Long-horizon Agents*. [`arXiv:2611.30412`](https://arxiv.org/abs/2611.30412)
8. Rane, S. (2026). *Exact on Paper: Which LLM Serving Shortcuts Flip Graded Answers, Measured Against the Noise of Reordering the Same Requests*. [`arXiv:2611.29663`](https://arxiv.org/abs/2611.29663)
9. Anthropic Documentation. *Prompt Caching*. `docs.anthropic.com`
10. OpenAI Platform Documentation. *Prompt Caching* (`prompt_cache_retention`, `prompt_cache_key`). `platform.openai.com`
11. DeepSeek API Documentation. *Context Caching on Disk*. `api-docs.deepseek.com`
