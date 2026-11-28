# Lattice Domain Glossary

Lattice (`lt`) is an open-source, Git-compatible, AI-native version control tool and agent harness that stores code as Token Trees to eliminate token waste and accelerate developer and agent workflows.

## Language

**`lt`**:
The primary command-line interface and standalone engine for Lattice.
_Avoid_: lattice CLI, lattice-tool

**Token Tree**:
A content-addressed Merkle tree of Abstract Syntax Tree nodes and tokens representing source code logic, independent of line breaks and whitespace.
_Avoid_: File blob, raw text

**Symbol**:
A discrete, named semantic entity in source code (such as a function, method, class, struct, trait, or interface) identified by an Abstract Syntax Tree node.
_Avoid_: Code chunk, snippet, block

**AST Logic Hash**:
A cryptographic hash of a normalized Abstract Syntax Tree representing a **Symbol**, computed after stripping comments, formatting, and whitespace to capture only executable logic.
_Avoid_: File hash, commit hash, checksum

**Symbol Skeleton**:
A high-density structural outline of a source file containing exported signatures, types, and docstrings with implementation bodies stripped to maximize token efficiency for agents.
_Avoid_: Stub, mockup, header file

**Semantic Slice**:
A targeted context package provided to an AI agent containing a target **Symbol**, its type signatures, and the signatures of its immediate callers and callees.
_Avoid_: RAG context, prompt dump, file excerpt

**Co-located Repository**:
A working directory containing both `.git/` and `.lt/`, allowing transparent synchronization between standard Git tools and the **Token Tree** engine.
_Avoid_: Dual repo, hybrid checkout

**Devcontainer Sandbox**:
An ephemeral, isolated container environment provisioned with Copy-on-Write filesystem snapshots used to compile, test, and verify code before merging.
_Avoid_: Runner, VM, build server

**Agent Harness**:
The internal runtime that orchestrates AI agent tasks, provides **Semantic Slices** via MCP, executes speculative edits in a **Devcontainer Sandbox**, and scores performance.
_Avoid_: Agent runner, bot framework, test runner
