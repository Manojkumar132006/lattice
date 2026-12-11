# Dual-Layer Semantic Versioning

We decided to implement a dual-layer versioning model: fine-grained AST logic hashing at the symbol level internally, paired with compiler-enforced automated package SemVer (`MAJOR.MINOR.PATCH`) externally.

## Context

Standard Git tracks line-by-line diffs. Code formatting or comment edits pollute Git history and confuse AI agents, while breaking API contract changes often slip into production unnoticed due to reliance on manual human SemVer tagging.

## Considered Options

- **Automated Conventional Commits SemVer Only**: Parses commit messages for `feat:` or `feat!:`. Fails when developers or agents write inaccurate commit descriptions.
- **Symbol-Level Content Addressing Only (Unison style)**: Eliminates traditional releases entirely. Breaks compatibility with standard package managers (Cargo, npm, PyPI).
- **Dual-Layer Versioning**: Selected. Fine-grained AST symbol hashing internally tracks exact logic mutations, while automated AST signature diffs calculate release version bumps mathematically.

## Consequences

Internal caching and agent impact analysis become immune to cosmetic churn. Package releases are mathematically verified against public API contract changes.
