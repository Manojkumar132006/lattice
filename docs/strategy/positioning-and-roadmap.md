# Lattice (`lt`) Positioning & Roadmap

**Status:** Agreed baseline strategy  
**Last Updated:** December 2026  

---

## 1. Core Wedge (Four Pillars)

Lattice (`lt`) positions around four tightly linked pillars inside a single **Co-located Repository** engine (`.lt/` alongside `.git/`):

1. **Speed** — Incremental AST hashing and Copy-on-Write (CoW) workspace isolation eliminate full-repo re-indexing and build-directory contention (`target/`, `node_modules/`).
2. **Token Saving** — Dual **AST Logic Hashing** (`sig_hash` + `body_hash`), **Symbol Skeletons**, **Semantic Slices**, and KV prefix-cache-aware delivery minimize redundant context tokens per session.
3. **Software Factory** — An **agent-agnostic** local runtime and verification substrate (`AgentWorkspace` + `PromotionGate` + `SemanticMerge` + MCP). External coding agents bring the models and planning loops; `lt` owns state, context, isolation, and verification.
4. **Parallel Agents** — Multiple concurrent **Agent Workspaces** share an append-only **Operation Log** without mutating `.git/HEAD`, merging disjoint symbols cleanly and gating promotion behind ephemeral **Devcontainer Sandboxes**.

---

## 2. Ideal Customer Profile (ICP)

| Segment | Role | Rationale |
| :--- | :--- | :--- |
| **Primary ICP: AI-native startups (5–50 engineers)** | Core product & UX target | Already run multiple concurrent coding agents per engineer; hit merge conflicts, formatting churn, token bills, and slow build contention daily; adopt a local CLI in minutes. |
| **Top-of-funnel: Solo developers** | OSS community & feedback | Great for early testing, bug reports, and viral demos, but low urgency for multi-agent orchestration or team verification gates. |
| **Deferred: Enterprise** | Post-PMF | Long procurement cycles, compliance requirements, and multi-repo governance belong in a later phase (and in `gitpunk`). |

---

## 3. Product Boundary: `lt` vs. `gitpunk`

- **`lt` (Active Focus):** Local, open-source, Git-compatible CLI and MCP server (`lt-core`, `lt-ast`, `lt-store`, `lt-git`, `lt-mcp`, `lt-sandbox`, `lt-cli`).
- **`gitpunk` (Separate Scope — Parked Until Graduation):** A standalone multi-repo knowledge-graph forge where associated repositories share a queryable knowledge graph to clarify cross-repo questions and maintain consistency across services.

### Graduation Bar to Start `gitpunk`
All four objective gates must pass on `lt` first:

1. **Startup-scale speed gate:** Measured on a real **1,000–5,000 file** repository:
   - Incremental changed-file AST re-indexing / hashing: **< 50 ms**
   - CoW **Agent Workspace** clone on warm build caches (`target/` / `node_modules/`): **< 1 s**
2. **End-to-end A/B benchmark win (`docs/benchmarks/ab-results.md`):** Beats plain Git worktrees + raw file reads on **speed**, **net session tokens**, and **parallel-agent outcomes** (task pass rate and conflict rate).
3. **Better MCP experience:** Lower net tokens, faster tool response latency, and measurably higher agent preference for `lt` tools over raw `read_file` / `grep` calls.
4. **External real-world adoption:** At least **5–10 external developers or teams** actively using `lt` on non-Lattice repositories with no showstopper bugs.

---

## 4. Technical Priorities

### 4.1 Token-Saving & Retrieval Depth (4 Core Stacks First)
- Focus optimization depth on the four dominant startup stacks: **TypeScript/JavaScript, Python, Go, and Rust**. Defer long-tail / WASM grammar expansion beyond the existing 10 built-in languages until pulled by real user demand.
- Build a persistent **symbol/edge graph + FTS5/BM25 lexical index** internally so single-call queries cover definitions, references, and caller/callee hops in milliseconds.
- Add **PageRank-biased ranking** to **Semantic Slices** weighted toward files active in the current **Agent Workspace**.
- Track **KV prefix-cache stability & hit telemetry** alongside `o200k_base` token savings in `lt metrics`.

### 4.2 MCP Architecture & `read_file` Steering
Based on primary-source engineering tradeoffs across tool-schema token cost, KV prefix-cache invalidation, latency, and tool-selection accuracy:

- **Chosen design: Compact, static MCP surface (~6–10 non-overlapping composable tools)** backed internally by the deterministic persistent symbol/edge + FTS5/BM25 graph.
  - Keeps per-turn schema overhead low (**~1.2K–5K tokens/turn**) compared to large granular catalogs (**~15K–55K+ tokens/turn** upfront).
  - Keeps the `tools` array static so root KV prefix caches (`tools` → `system` → `messages`) stay warm.
  - Avoids the **3×–15× total token burn** and added serial latency of nesting an LLM inside a delegated subagent.
- **Steering agents to prefer `lt` over `read_file` / `grep`:**
  1. **Contrastive tool descriptions** explicitly stating *when to use this tool instead of `read_file`/`grep`* and *when to use a sibling tool instead*.
  2. **Compact, paginated return shapes** with exact spans/line ranges and counts (preventing raw file dumps and context rot).
  3. **Actionable error hints** naming the exact corrective call/parameter so agents never fall back to shell `grep`/`cat`.
  4. **Soft + hard harness steering:** Repo instruction rules (`AGENTS.md` / equivalent) paired with an optional **`PreToolUse` hook** that nudges or redirects raw file-read / grep calls on supported source files toward `lt`.

### 4.3 Baseline Benchmark Reference
Current automated dogfood metrics from [`docs/benchmarks/README.md`](../benchmarks/README.md) (`tiktoken o200k_base`, 36 files / 256 symbols):
- Skeleton token reduction: **-76.8%** (61,583 → 14,314 tokens) in `1,022.09 ms`
- Stat Cache snapshot: cold `10.68 ms` → warm `3.45 ms` (**3.1× faster**)

Next required benchmark artifact: **`docs/benchmarks/ab-results.md`** — reproducible multi-agent A/B evaluation vs. plain Git worktrees on a real 1,000–5,000 file codebase covering:
- Wall-clock speed (indexing, CoW clone, verify, total task duration)
- Net session tokens (including MCP schema overhead and cache-friendly prefix stability)
- Parallel-agent outcomes (task pass rate, semantic vs. line conflict rate, formatting-churn immunity)

---

## 5. Launch & Adoption Loop

- **Free & open source** (dual MIT OR Apache-2.0) — zero paywall friction during adoption.
- **Flagship launch asset:** One **reproducible side-by-side A/B demo** (short ~60-second video + runnable benchmark repo) running parallel coding agents on a 2,000+ file codebase: `lt` vs. plain Git worktrees across speed, net tokens, conflict rate, and CoW `lt verify` proofs.
- **Onboarding path:** 2-command install (`brew install` + `lt init`) with copy-paste MCP config and optional `PreToolUse` hook.

---

## 6. Deferred Monetization Ideas (For Later — Not Active Focus)

Everything remains **free** today. These options are documented strictly for future reference once `lt` achieves strong team retention:

1. **First candidate paid SKU — Team PR & Verification Layer (zero compute infra):** A hosted Git integration / app that renders **Semantic Pull Requests** (mutated **AST Logic Hashes**, public API diffs, **Blast Radius**) and verifies signed **`PromotionGate`** proof badges produced locally or on customer CI (e.g., per-seat team pricing).
2. **Later expansion — Managed CoW Verification Runners:** Usage-based cloud sandbox compute for teams that want to offload `lt verify` runs from local hardware.
3. **Long-term — `gitpunk` Self-Hosted / Enterprise:** Multi-repo knowledge-graph forge, org-wide consistency checks, SSO, and audit logs.
