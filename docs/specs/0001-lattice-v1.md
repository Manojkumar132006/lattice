# Spec: Lattice (`lt` & `lt-server`) — Enterprise AI-Native Super VCS

## Problem Statement

Software version control systems (Git) and current AI coding harnesses suffer from four compounding bottlenecks at team and enterprise scale:
1. **Context Bloat & $O(N^2)$ Prefill Cost:** Coding agents re-send full conversation histories every turn. Dumping 1,000–3,000 line files and unstable/unordered tool outputs destroys LLM KV prefix caches and burns tens of thousands of tokens per turn.
2. **Line-Oriented Merge & Diff Hell:** When 10–100+ agents edit a repository concurrently, Git's line-based diffs and merges trigger false conflicts on disjoint functions and cosmetic formatting churn.
3. **Unverified Speculative Edits:** Agents either pollute branches with broken intermediate commits or stall on 30–120s external CI runs.
4. **Lack of Company-Wide Context & Self-Hosted Infra:** Teams need a self-hosted platform (like GitLab or Bitbucket) that provides a shared **Company-Wide Context Graph** and coordinates multi-agent coding sprints without forcing migration away from existing Git hosts.

## Solution

Lattice is a **two-tier, Git-compatible Super VCS** built on one shared Rust core:
1. **Local Tool (`lt`):** A zero-dependency CLI and local MCP engine co-located with `.git/` using pure-Rust `gix` locally (with optional `git` CLI fallback for remote `push`/auth/LFS/hooks/signing).
2. **Self-Hosted Enterprise Infrastructure (`lt-server`):** A horizontally scalable daemon providing a **Company-Wide Context Graph**, coordinating **10–100+ concurrent `AgentWorkspace`s**, enforcing **Promotion Gates**, and syncing bi-directionally with GitHub/GitLab/Bitbucket via standard commits and `refs/lattice/*`.

---

## Core Architecture & Decisions

- **Content-Addressed Token-Tree Store (`lt-store`):** Atomic SHA-256 CAS (`.lt/objects/ab/cdef...`) storing `TokenNode` Merkle trees (`Blob`, `Tree`, `SymbolTree`) with read-time corruption detection.
- **Multi-Agent Concurrency (`lt-core`):** Isolated `AgentWorkspace`s backed by an append-only Operation Log and AST symbol-level 3-way `SemanticMerge`.
- **Tree-sitter AST & Logic Hashing (`lt-ast`):** Declarative `.scm` queries extracting `Symbol`s, alpha-equivalent `AstLogicHash`es, and body-stripped `SymbolSkeleton`s.
- **Ephemeral CoW Verification (`lt-sandbox`):** Sub-second Copy-on-Write snapshots (APFS/reflink/OverlayFS + OCI/Devcontainer adapter) enforcing `PromotionGate` test proofs before promotion.
- **Cache-Aware MCP & Prefix Stability (`lt-mcp` / `lt-server`):** Deterministic `tools/list` and `BTreeMap`-ordered `TokenNode` serialization, `AstLogicHash`-gated invalidation, ReFold-style reversible stubs, and two-tier shared org/repo prefixes + append-only per-workspace suffixes with scoped `cache_salt` / `prompt_cache_key`.
- **`gix`-First Git Co-Location (`lt-git`):** Pure-Rust `gix` for local object/ref/tree-diff operations and atomic `refs/lattice/*` transactions; optional `git` CLI fallback for remote `push`/auth/LFS/hooks/signing.

---

## Phased Engineering Tickets

1. **Ticket 01 (`lt-store` / `lt-cli`):** Content-Addressed Object & Token-Tree Store *(Implemented & Verified)*
2. **Ticket 02 (`lt-core` / `lt-store`):** Multi-Agent Workspaces & Operation Log (`lt ws`)
3. **Ticket 03 (`lt-ast`):** Tree-sitter AST Extraction, Logic Hashing & Skeletons (`lt skeleton`)
4. **Ticket 04 (`lt-ast` / `lt diff`):** Symbol-Level 3-Way Semantic Merge & Blast-Radius Diff
5. **Ticket 05 (`lt-sandbox`):** Ephemeral CoW Verification Sandbox & Promotion Gate (`lt verify`)
6. **Ticket 06 (`lt-mcp` / `lt-git` / `lt-server`):** Cache-Aware MCP Server, `gix` Co-Location, `lt-server` Foundation & Benchmarks

---

## Testing Seams

- **CLI Process Boundary (`lt`):** Execute compiled `lt` binary against `tempfile::tempdir()` asserting exit codes, stdout/stderr, and `.lt/` state.
- **CAS & Store Boundary (`lt-store`):** Assert SHA-256 determinism, idempotency, bit-rot corruption detection, and `TokenNode` roundtrips.
- **MCP Stdio Boundary (`lt-mcp`):** Send JSON-RPC 2.0 requests and assert deterministic, prefix-stable responses.
- **AST & Merge Boundary (`lt-ast`):** Assert identical `AstLogicHash` across reformatted code and conflict-free 3-way merge of disjoint symbols.
