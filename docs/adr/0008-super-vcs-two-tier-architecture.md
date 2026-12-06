# Two-Tier Enterprise Super VCS Architecture

**Status:** Accepted (Supersedes ADR-0007)

We decided to architect Lattice as a **two-tier, Git-compatible Super VCS** built on one shared Rust core:
1. **Local Tool (`lt`)**: A zero-dependency CLI and local MCP engine co-located with `.git/` that makes agent harnesses faster, cheaper, and conflict-free on a developer's machine.
2. **Self-Hosted Enterprise Infrastructure (`lt-server`)**: A horizontally scalable, self-hosted platform (deployable like GitLab or Bitbucket) that provides a **Company-Wide Context Graph**, coordinates **10–100+ concurrent Agent Workspaces**, enforces **Promotion Gates**, and syncs bi-directionally with existing Git remotes.

## Context

ADR-0007 narrowed Lattice to a local-only MCP context-saving plugin. While local context slicing solves single-agent token bloat, AI-native engineering teams face a larger systemic bottleneck: scaling 10–100+ autonomous agents concurrently across an organization's repositories without Git line-merge hell, unverified code promotion, or human review bottlenecks.

## Considered Options

- **Local Context Plugin Only (ADR-0007)**: Fast to demo, but cannot provide cross-repo company-wide context, multi-agent sprint orchestration, or enterprise audit trails. Superseded.
- **Proprietary Cloud-Only VCS (Anthropic Scion model)**: Abandons Git compatibility, creating prohibitive migration friction for enterprises with existing GitHub/GitLab/Bitbucket workflows.
- **Two-Tier Co-Located Super VCS (`lt` + `lt-server`)**: Selected. Local `lt` shares the exact `lt-core`, `lt-ast`, `lt-store`, `lt-git`, `lt-mcp`, and `lt-sandbox` crates with `lt-server`. Teams adopt `lt` locally with zero infra, and enterprises deploy `lt-server` for company-wide context and multi-agent concurrency.

## Consequences

1. **Shared Core Crates**: `lt-core`, `lt-ast`, `lt-store`, `lt-git`, `lt-mcp`, and `lt-sandbox` power both the local CLI and the enterprise server.
2. **Co-located Git Compatibility**: `.lt/` operates alongside `.git/`, syncing code via standard Git commits and semantic metadata via `refs/lattice/*` (or an S3/object-store WAL in `lt-server`).
3. **AST Semantic Merging**: Disjoint symbol edits in the same file auto-merge cleanly; formatting-only edits never conflict.
4. **Verification Before Promotion**: Speculative agent edits remain in isolated `AgentWorkspace`s until `lt-sandbox` passes the `PromotionGate`.
