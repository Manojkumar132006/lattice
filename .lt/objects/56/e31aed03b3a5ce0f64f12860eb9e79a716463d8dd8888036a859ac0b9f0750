# User Notes & System Context: Lattice Client/Engine over Any Git Host

## Core Vision
Build Lattice as a next-generation version control and agent infrastructure engine (analogous to how Jujutsu `jj` or Git-LFS operate over Git) that:
1. Works with **any existing Git host** (GitHub, GitLab, Gitea, Bitbucket, self-hosted).
2. Completely bypasses Git's internal bottlenecks for developers and AI agents (no packfile generation overhead, no line-diff churn, sub-token context slicing, sub-second sandbox execution).
3. Synchronizes cleanly with standard Git remotes when human developers or agents publish changes.

## The Loops
1. **Agent Inner Loop**: Agent receives task -> Queries Lattice MCP for symbol skeletons & slices -> Proposes AST edits -> Executes tests in ephemeral CoW devcontainer sandbox -> Verification checkpoint.
2. **Sync & Translation Loop**: Bi-directional sync between Lattice's rich AST symbol graph and standard Git remotes (GitHub/GitLab) without losing semantic metadata.
3. **Semantic Review Loop**: Generating Semantic PRs, SemVer impact badges, and symbol-level blast radiuses directly onto GitHub/GitLab PRs or local review interfaces.
