# Unified PostgreSQL and pgvector Storage

We decided to persist repository metadata, SCIP symbol graph relationships, AST logic hashes, and dense semantic embeddings within a single PostgreSQL database using the `pgvector` extension.

## Context

Lattice manages relational data (branches, commits, users, PRs), graph edges (symbol calls, definitions, dependencies), and dense vector embeddings (code search). Distributing these across separate relational, graph (e.g. Neo4j), and vector (e.g. Qdrant) databases creates operational complexity for self-hosting.

## Considered Options

- **Polyglot Database Cluster (Postgres + Neo4j + Qdrant)**: High specialized performance, but prohibitive memory footprint and operational complexity for single-server self-hosting.
- **Embedded SQLite + LanceDB**: Single-binary simplicity, but limited concurrent write scalability for multi-agent teams.
- **Unified PostgreSQL + `pgvector`**: Selected. Robust multi-tenant transactional scaling, graph edge queries via recursive CTEs, and integrated vector similarity search in a simple two-container `docker-compose` topology.

## Consequences

Self-hosting requires only a Postgres container alongside Lattice. Relational metadata, code graph nodes, and embeddings are updated transactionally.
