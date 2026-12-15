# Lattice Domain Glossary

Lattice (`lt`) is an open-source, Git-compatible, AI-native Super VCS and codebase infrastructure platform—combining a fast local tool (`lt`) for coding agents with a hosted server (**`gitpunk`**) for startup-wide context and concurrent agent sprints. Every **`gitpunk`** user uses `lt`, while `lt` works standalone without **`gitpunk`**.

## Language

**`lt`**:
The primary command-line interface and local engine for Lattice.
_Avoid_: lattice CLI, lattice-tool

**`gitpunk`**:
The hosted platform (self-hosted or cloud-hosted, analogous to GitLab) that links multiple `lt` repositories into a **Company-Wide Context Graph** and coordinates multi-agent sprints and scalable Git/CAS storage.
_Avoid_: `lt-server`, lattice cloud, lattice daemon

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

**Agent Workspace**:
An isolated, Copy-on-Write working copy and **Operation Log** branch assigned to a single coding agent so 10–100+ agents can edit concurrently without stepping on each other.
_Avoid_: Agent branch, temp folder, checkout

**Operation**:
An immutable, content-addressed record of a state transition (such as workspace creation, snapshot, verification, or promotion) linked to its preceding **Operation**.
_Avoid_: Commit, log line, event

**Operation Log**:
The append-only causal chain of **Operations** tracking how **Agent Workspaces** and shared branches evolve over time.
_Avoid_: Git log, audit table, history file

**Semantic Merge**:
A 3-way merge performed at the **Symbol** and AST node level rather than raw text lines, automatically merging disjoint symbols in the same file and ignoring formatting churn.
_Avoid_: Git merge, line merge, rebase

**Semantic Conflict**:
A first-class conflict record emitted when two concurrent changes mutate the logic of the same **Symbol** incompatibly, stored inside the resulting state without aborting operations.
_Avoid_: Conflict marker, merge failure

**Semantic Rebase**:
Replaying an **Agent Workspace**'s **Symbol**-level changes onto a newer base **Token Tree**, auto-rebasing disjoint symbols and recording any **Semantic Conflict** without leaving a broken state.
_Avoid_: Interactive rebase, detached HEAD

**Blast Radius**:
The transitive set of downstream **Symbols**, call sites, and public API contracts impacted by a proposed logic mutation.
_Avoid_: Affected files, dependency list

**Promotion Gate**:
The automated verification checkpoint that runs builds and tests inside a **Devcontainer Sandbox** before an **Agent Workspace** is promoted to a shared branch.
_Avoid_: CI job, pre-commit hook

**Semantic Pull Request**:
A proposed code change evaluated and reviewed by mutated **AST Logic Hashes**, public API contract diffs, **Blast Radius**, and **Promotion Gate** proofs rather than line-by-line text diffs.
_Avoid_: PR, line diff, patch

**Co-located Repository**:
A working directory containing both `.git/` and `.lt/`, allowing transparent synchronization between standard Git tools and the **Token Tree** engine.
_Avoid_: Dual repo, hybrid checkout

**Stat Cache**:
A per-workspace metadata index mapping file paths to filesystem attributes and their cached content hashes so unchanged files are skipped during **Token Tree** snapshots.
_Avoid_: Git index, staging area

**Company-Wide Context Graph**:
A cross-repository index of **Symbols**, **AST Logic Hashes**, public API contracts, and dependency edges hosted by **`gitpunk`** so agents can query across an entire organization's codebase.
_Avoid_: Monorepo index, global search

**Devcontainer Sandbox**:
An ephemeral, isolated container or Copy-on-Write filesystem environment used to compile, test, and verify speculative agent edits before promotion.
_Avoid_: Runner, VM, build server
