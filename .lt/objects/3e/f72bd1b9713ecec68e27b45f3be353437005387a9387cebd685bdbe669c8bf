# Extensible WASM Grammar & Declarative Query Registry

**Status:** Accepted

We decided to pair Lattice's **built-in 10-language battery-included pack** (Rust, TypeScript, JavaScript, Python, Go, Java, C, C++, C#, Ruby) with a **dynamic WASM / plugin grammar + `.scm` registry** (`~/.lt/grammars/` and `.lt/grammars/`) for long-tail and proprietary languages.

## Context

Compiling every `tree-sitter-*` C/C++ grammar into the `lt` binary does not scale to a global audience (Kotlin, Swift, Scala, Zig, Elixir, PHP, SQL, Solidity, HCL, internal DSLs) without bloating binary size and forcing a Rust release for every new language.

## Considered Options

- **Compiled-In Grammars Only**: Simple, but limits global adoption to whatever languages are baked into `Cargo.toml`.
- **Dynamic WASM Grammar + `.scm` Registry + Built-In Top-10**: Selected. Top 10 languages work out of the box with zero setup; any additional language loads a standard Tree-sitter `.wasm` grammar + `symbols.scm` manifest dynamically at runtime.

## Consequences

1. Zero-config experience for 10 major ecosystems immediately.
2. Community contributors and enterprises can add new languages by dropping a `.wasm` + `symbols.scm` bundle without recompiling `lt`.
