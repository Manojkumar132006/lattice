# Embedded Zero-Dependency Storage and the `lt` CLI

We decided to build Lattice primarily as a standalone, zero-dependency developer and agent tool named `lt` (analogous to `jj` and `git`), using embedded local storage (`.lt/` directory with SQLite / `redb`) instead of requiring an external PostgreSQL database. This supersedes the centralized database model described in ADR-0005.

## Context

While a centralized cloud forge architecture can utilize a shared PostgreSQL + `pgvector` cluster, requiring developers and agents to run a PostgreSQL container locally creates prohibitive friction. Tools like Git and Jujutsu succeed because they are single, lightweight binaries that execute in milliseconds with zero background daemons or infrastructure dependencies.

## Considered Options

- **External PostgreSQL + pgvector (ADR-0005)**: High operational complexity, requires Docker/Postgres daemon, unacceptable for local CLI developer experience. Superseded.
- **Embedded Zero-Dependency Storage (`.lt/`)**: Selected. Pure-Rust embedded storage (SQLite / `redb`) stored locally inside the repository. Boots in milliseconds, uses minimal memory, and requires no external software.

## Consequences

1. Developers install a single binary: `lt`.
2. Repositories store semantic data locally in `.lt/`, co-located with `.git/`.
3. Commands are fast and ergonomic: `lt init`, `lt status`, `lt diff`, `lt slice`.
4. AI agents interact with `lt mcp` directly as a local process.
