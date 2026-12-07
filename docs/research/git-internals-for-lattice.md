# How Git Objects, Trees, and Packfiles Actually Work (and How `gix` Powers `lt-git`)

**Ticket:** Wayfinder Research #8  
**Audience:** Developers with beginner Rust & data structure knowledge and zero prior Git internals knowledge  
**Primary Sources:**
- *Pro Git* (2nd ed.), Chapter 10: [Git Internals — Git Objects](https://git-scm.com/book/en/v2/Git-Internals-Git-Objects), [Git References](https://git-scm.com/book/en/v2/Git-Internals-Git-References), and [Packfiles](https://git-scm.com/book/en/v2/Git-Internals-Packfiles)
- Official Git Technical Docs: [`gitformat-pack(5)`](https://git-scm.com/docs/gitformat-pack), [`git-pack-objects(1)`](https://git-scm.com/docs/git-pack-objects), and [`hash-function-transition`](https://git-scm.com/docs/hash-function-transition)
- `gitoxide` (`gix`) Primary Docs: [`GitoxideLabs/gitoxide`](https://github.com/GitoxideLabs/gitoxide), [`crate-status.md`](https://github.com/GitoxideLabs/gitoxide/blob/main/crate-status.md), and [`docs.rs/gix`](https://docs.rs/gix/latest/gix/struct.Repository.html)
- Lattice Architecture Decisions: [ADR-0001](file:///Users/manojkumarlakkala/.gemini/antigravity/worktrees/d2216a18-139d-4553-a9f6-dde143d9838c/subagent-Git-Internals-Educator-self-359b9c72/docs/adr/0001-rust-in-process-git-engine.md), [ADR-0008](file:///Users/manojkumarlakkala/.gemini/antigravity/worktrees/d2216a18-139d-4553-a9f6-dde143d9838c/subagent-Git-Internals-Educator-self-359b9c72/docs/adr/0008-super-vcs-two-tier-architecture.md), and [ADR-0009](file:///Users/manojkumarlakkala/.gemini/antigravity/worktrees/d2216a18-139d-4553-a9f6-dde143d9838c/subagent-Git-Internals-Educator-self-359b9c72/docs/adr/0009-gix-local-independence-and-remote-fallback.md)

---

## Executive Summary

At its core, Git is **not** a list of file diffs—it is a **key-value database** stored in `.git/objects/` where every value is addressed by the cryptographic hash of its contents (a **content-addressed Merkle DAG**). Mutable bookmarks called **refs** (`refs/heads/main`, `refs/lattice/*`, `HEAD`) point into that immutable graph.

To avoid storing thousands of full file copies as a repository grows, Git periodically bundles loose objects into **packfiles** (`.pack`) paired with binary lookup indexes (`.idx`), using **sliding-window delta compression** and **reachability bitmaps** to keep disk usage small and graph queries fast.

Lattice's [`lt-git`](file:///Users/manojkumarlakkala/.gemini/antigravity/worktrees/d2216a18-139d-4553-a9f6-dde143d9838c/subagent-Git-Internals-Educator-self-359b9c72/crates/lt-git/src/lib.rs) crate embeds **`gix` (`gitoxide`)** to read/write these objects, compute tree diffs for AST indexing, and update `refs/lattice/*` atomically in pure Rust—without spawning the external `git` CLI—falling back to `git` only for edge cases like enterprise `push` auth, `git gc` repacking, signing, hooks, and Git LFS.

---

## 1. The Content-Addressed Merkle DAG: Blobs, Trees, Commits, and Refs

### 1.1 What "Content-Addressed" Means

Think of a normal filesystem as a `HashMap<FilePath, Bytes>`: you look up a file by *where it lives* (e.g., `src/main.rs`).

Git's object database (`.git/objects/`) is the opposite: it is a **`HashMap<Hash, Bytes>`** ([*Pro Git*, Ch. 10.2](https://git-scm.com/book/en/v2/Git-Internals-Git-Objects)). You look up data by a cryptographic fingerprint of *what the data is*. Two immediate consequences follow:

1. **Automatic deduplication:** If 500 commits contain the exact same `LICENSE` file, Git stores its bytes **once**.
2. **Immutability:** You cannot "edit" an object in place. Changing even 1 bit produces a completely different hash, which creates a *new* object.

### 1.2 Exact Byte Layout of a Loose Object (Header + Hash + Zlib)

Before Git hashes or writes any object, it prepends a tiny ASCII header containing the **object type**, a **space**, the **uncompressed byte length** in decimal ASCII, and a **null byte (`\0`)** ([*Pro Git*, Ch. 10.2](https://git-scm.com/book/en/v2/Git-Internals-Git-Objects)):

```text
"<type> <size>\0<raw content bytes>"
```

For example, if a file contains the 12 bytes `hello world\n`:

```text
Header:  "blob 12\0"        (8 bytes: 'b','l','o','b',' ','1','2', 0x00)
Content: "hello world\n"    (12 bytes)
Full:    "blob 12\0hello world\n"  (20 bytes total)
```

Git then runs two steps on this combined byte stream:

1. **Hash (`header + content`):**
   - **SHA-1 (legacy default):** Produces a **20-byte** binary digest, displayed as **40 hexadecimal characters** (e.g., `3b18e512dba79e4fc8300dd08aeb37f8e728b8dad`).
   - **SHA-256 (`--object-format=sha256`):** Produces a **32-byte** binary digest, displayed as **64 hexadecimal characters**, adopted to eliminate SHA-1 collision risks ([`hash-function-transition`](https://git-scm.com/docs/hash-function-transition)).
2. **Compress & Write:** Git compresses `header + content` with **zlib** and writes the compressed bytes to `.git/objects/<first-2-hex-chars>/<remaining-hex-chars>` (e.g., `.git/objects/3b/18e512dba79e4fc8300dd08aeb37f8e728b8dad`) ([*Pro Git*, Ch. 10.2](https://git-scm.com/book/en/v2/Git-Internals-Git-Objects)).

> **Why split the first 2 hex characters into a directory?** Filesystems slow down when a single directory holds hundreds of thousands of files. Splitting on the first byte (`00`–`ff`) spreads objects evenly across 256 subdirectories.

### 1.3 The Three Core Object Types + How They Form a Merkle DAG

A **DAG** (Directed Acyclic Graph) is a graph with one-way arrows and no loops. A **Merkle DAG** is a DAG where every node's ID is the hash of its contents *plus* the IDs of its children.

```text
  Ref: refs/heads/main
         │
         ▼
  ┌──────────────┐
  │    Commit    │  hash = H("commit <size>\0tree <T0>\nparent ...")
  │  tree: T0    │
  │  parent: C0  │
  └──────┬───────┘
         │
         ▼
  ┌──────────────┐
  │   Tree (T0)  │  hash = H("tree <size>\0...")
  │  100644 blob │──► Blob (README.md bytes)
  │  040000 tree │──► Tree (src/) ──► Blob (src/lib.rs bytes)
  └──────────────┘
```

1. **Blob (`blob`):**
   - Stores raw file bytes **only**—no filename, no permissions, no timestamps ([*Pro Git*, Ch. 10.2](https://git-scm.com/book/en/v2/Git-Internals-Git-Objects)).
   - Leaf node of the Merkle DAG.

2. **Tree (`tree`):**
   - Represents a directory. Each entry stores a **file mode**, **filename**, **null byte (`\0`)**, and the **raw binary hash** (20 bytes for SHA-1, 32 bytes for SHA-256) of the child blob or subtree ([*Pro Git*, Ch. 10.2](https://git-scm.com/book/en/v2/Git-Internals-Git-Objects)):
     - `100644`: normal non-executable file (points to a `blob`)
     - `100755`: executable file (points to a `blob`)
     - `120000`: symbolic link (points to a `blob` containing the link target)
     - `040000`: subdirectory (points to another `tree`)
   - Note that `git cat-file -p <tree>` formats these binary entries as human-readable lines like `100644 blob a906cb2a... README`, even though the on-disk tree stores the raw binary hash without the word `blob` or `tree`.

3. **Commit (`commit`):**
   - Binds a root `tree` snapshot into history with plain-text metadata ([*Pro Git*, Ch. 10.2](https://git-scm.com/book/en/v2/Git-Internals-Git-Objects)):
     ```text
     tree 323a35551446dae86a446192bc97154b015998fe
     parent 14b89050123d9a2ca7115484f3ff670e39c4fd86
     author Asha <asha@example.com> 1795152600 +0530
     committer Asha <asha@example.com> 1795152600 +0530

     Raise price to 599.
     ```
   - Root commits have 0 `parent` lines; normal commits have 1; merge commits have 2 or more.

Because every `tree` hashes its children's hashes and every `commit` hashes its `tree` and `parent` hashes, **tampering with any file deep in history invalidates every hash above it**, while **unchanged subdirectories keep the exact same tree hash** and are shared across commits for free.

### 1.4 Refs: Mutable Bookmarks Into the Immutable Graph

Hashes are hard for humans to remember, so Git stores human-readable pointers called **references (refs)** ([*Pro Git*, Ch. 10.3](https://git-scm.com/book/en/v2/Git-Internals-Git-References)):

- **Loose refs:** Tiny text files under `.git/refs/` (e.g., `.git/refs/heads/main` contains a 40-char SHA-1 + `\n` = 41 bytes).
- **Symbolic refs & `HEAD`:** `.git/HEAD` normally holds `ref: refs/heads/main\n` (pointing to a branch name rather than a commit). In **detached `HEAD`** state, `.git/HEAD` holds a raw commit hash directly.
- **`packed-refs`:** When a repo has thousands of branches or tags, reading thousands of tiny files is slow. `git pack-refs` / `git gc` consolidates them into a single `.git/packed-refs` text file. Git checks `.git/refs/` **first** and falls back to `.git/packed-refs`; updating a ref simply writes a new loose file without rewriting `packed-refs` ([*Pro Git*, Ch. 10.3](https://git-scm.com/book/en/v2/Git-Internals-Git-References)).

> **How Lattice uses this:** In [ADR-0008](file:///Users/manojkumarlakkala/.gemini/antigravity/worktrees/d2216a18-139d-4553-a9f6-dde143d9838c/subagent-Git-Internals-Educator-self-359b9c72/docs/adr/0008-super-vcs-two-tier-architecture.md), Lattice stores semantic metadata (AST snapshots, agent operation logs) under its own ref namespace **`refs/lattice/*`**. Because `refs/lattice/*` lives in standard Git refs, standard Git remotes and `gix` can transport and lock them alongside `refs/heads/*`.

---

## 2. Packfiles (`.pack` / `.idx`), Delta Compression, and Reachability Bitmaps

### 2.1 Why Loose Objects Don't Scale

Imagine a 1 MB source file edited 1,000 times. Each edit changes a few lines, which produces a brand-new blob hash. Storing 1,000 loose zlib-compressed blobs stores **1,000 full copies** of the file—wasting hundreds of megabytes on disk and over the network ([*Pro Git*, Ch. 10.4](https://git-scm.com/book/en/v2/Git-Internals-Packfiles)).

Git solves this by packing loose objects into **packfiles** under `.git/objects/pack/`:
- `pack-<hash>.pack` — the packed, delta-compressed object data.
- `pack-<hash>.idx` — a binary lookup index for fast random access.

### 2.2 Inside a `.pack` File and `.idx` (Index v2) File

According to [`gitformat-pack(5)`](https://git-scm.com/docs/gitformat-pack):

**`.pack` layout:**
1. **12-byte header:**
   - Bytes 0–3: Magic signature `PACK`
   - Bytes 4–7: Format version in big-endian (network byte order), normally `2`
   - Bytes 8–11: Total number of object entries in big-endian
2. **Object entries:** Each entry begins with a variable-length header encoding a **3-bit object type** and the **uncompressed size**:
   - `OBJ_COMMIT` (`1`), `OBJ_TREE` (`2`), `OBJ_BLOB` (`3`), `OBJ_TAG` (`4`) — full (undeltified) zlib-compressed objects.
   - `OBJ_OFS_DELTA` (`6`) — a delta pointing **backward via a negative byte offset** to a base object inside the *same* `.pack` file.
   - `OBJ_REF_DELTA` (`7`) — a delta storing the **full 20-byte (or 32-byte) base object hash**. Used in "thin packs" sent over the network when the base object already exists on the receiver.
3. **Trailer:** A 20-byte (or 32-byte) checksum of the entire packfile.

**`.idx` (Index v2) layout** ([`gitformat-pack(5)`](https://git-scm.com/docs/gitformat-pack)):
To read a single object without scanning the whole `.pack` file sequentially, Git uses the `.idx` file:
1. **Magic + Version:** 4-byte `\377tOc` (`0xFF744F63`) + 4-byte version `2`.
2. **Fan-out table:** 256 × 4-byte integers counting how many objects have a hash starting with `<= 0x00`, `<= 0x01`, ..., `<= 0xFF`. This narrows a lookup to a tiny slice of the sorted hash table in $O(1)$ before binary searching.
3. **Sorted object hashes:** All object IDs in lexicographical order.
4. **CRC32 table:** 4-byte CRC32 checksum per object (for corruption checks without decompressing).
5. **Offset table:** 4-byte byte-offsets into the `.pack` file (with the most-significant bit acting as an index into an appended **8-byte extended offset table** for packfiles larger than 4 GiB).
6. **Checksums:** Checksum of the `.pack` file + checksum of the `.idx` file.

### 2.3 Sliding-Window Delta Compression (`--window` and `--depth`)

When Git creates a packfile (`git pack-objects` / `git gc`), how does it decide which objects to delta-compress against each other?

1. **Sort:** Git sorts candidate objects by **type, filename/path hash, and size** so different versions of the same file land next to each other ([`git-pack-objects(1)`](https://git-scm.com/docs/git-pack-objects)).
2. **Sliding window (`--window`, default `10`):** For each object, Git compares it against the previous `10` objects in the sorted list and picks whichever base produces the smallest binary delta (a compact list of `COPY <offset, len>` and `INSERT <bytes>` instructions).
3. **Chain depth limit (`--depth`, default `50`, max `4095`):** A delta object can itself serve as the base for *another* delta, forming a chain:
   ```text
   Base Blob ──► Delta 1 ──► Delta 2 ──► ... ──► Delta N
   ```

**Why walking deep delta chains hurts performance:**
To read `Delta N`, Git cannot just decompress one entry. It must locate `Delta N - 1`, then `Delta N - 2`, all the way back to the undeltified `Base Blob`, and then **apply every patch sequentially in memory** ([`git-pack-objects(1)`](https://git-scm.com/docs/git-pack-objects)).
- A chain of depth 50 means **50× the random seeks, zlib inflations, and patch allocations** for a single object read.
- Deep chains also increase memory pressure because intermediate reconstructed buffers must stay alive while applying the next delta. That is why Git caps `--depth` at `50` by default (even though the format allows up to `4095`).

### 2.4 Reachability Bitmaps (`.bitmap` and MIDX)

When you run `git clone`, `git fetch`, or `git rev-list`, Git must answer: *"Starting from commit X, what is the complete set of commits, trees, and blobs reachable from it?"*

Without bitmaps, Git walks the Merkle DAG pointer-by-pointer—which can mean traversing millions of tree and commit objects on a large monorepo.

**Reachability bitmaps** precompute this answer ([`gitformat-pack(5)`](https://git-scm.com/docs/gitformat-pack)):
- Imagine assigning every object in a packfile a bit position `0, 1, 2, ..., M - 1` in **pack order** (or **pseudo-pack order** across multiple packs via a Multi-Pack Index `MIDX` with `RIDX` and `BTMP` chunks).
- For selected commits, Git stores a compressed bit vector (using **EWAH** run-length compression) where bit `i = 1` means "object `i` is reachable from this commit."
- Because objects from the same commit/history are stored near each other in pack order, the bit vectors have long runs of `1`s and `0`s and compress dramatically.
- Computing "objects in `main` that are not in `feature`" becomes a **single CPU-fast bitwise `AND NOT` operation** instead of a graph walk—and with `BTMP` pack-range metadata, Git can copy raw compressed chunks verbatim from existing packfiles during `fetch`/`clone`.

---

## 3. How `gix` (`gitoxide`) Powers `lt-git` in Pure Rust

In [ADR-0001](file:///Users/manojkumarlakkala/.gemini/antigravity/worktrees/d2216a18-139d-4553-a9f6-dde143d9838c/subagent-Git-Internals-Educator-self-359b9c72/docs/adr/0001-rust-in-process-git-engine.md) and [ADR-0009](file:///Users/manojkumarlakkala/.gemini/antigravity/worktrees/d2216a18-139d-4553-a9f6-dde143d9838c/subagent-Git-Internals-Educator-self-359b9c72/docs/adr/0009-gix-local-independence-and-remote-fallback.md), Lattice chose **`gix` (`gitoxide`)**—a modular, pure-Rust implementation of Git—so `lt-git` can run high-frequency agent loops and AST indexing in-process without spawning `git` subprocesses.

### 3.1 Reading & Writing Git Objects (`gix-odb`, `gix-pack`)

`gix::Repository` exposes [`write_blob`](https://docs.rs/gix/latest/gix/struct.Repository.html) and [`write_object`](https://docs.rs/gix/latest/gix/struct.Repository.html), which pre-hash in memory to avoid duplicate writes and support both SHA-1 and SHA-256:

```rust
let repo = gix::open(repo_root)?;

// Write a loose blob (handles "<type> <size>\0" header, hashing, and zlib)
let blob_id = repo.write_blob(b"fn hello() {}\n")?;

// Read any object back from loose objects OR packfiles transparently
let blob = repo.find_blob(blob_id)?;
assert_eq!(blob.data, b"fn hello() {}\n");
```

For building or mutating directory snapshots without checking files out to disk, `Repository::edit_tree` returns a tree editor that writes new `tree` objects directly into `.git/objects/` ([`docs.rs/gix`](https://docs.rs/gix/latest/gix/struct.Repository.html)).

### 3.2 Computing Tree Diffs for `lt-ast` (`gix-diff`)

When an agent commits or switches branches, `lt-ast` needs to know *exactly which files changed* so it only re-parses mutated **Symbols** instead of the whole repository.

Instead of shelling out to `git diff --raw`, `gix::diff::tree` and `gix::diff::tree_with_rewrites` walk two `tree` objects in-process and invoke a closure for every added, deleted, modified, or renamed entry ([`gix::diff`](https://docs.rs/gix/latest/gix/diff/index.html)):

- Because unchanged subdirectories share the same `tree` hash in the Merkle DAG, `gix-diff` **skips entire subtrees in $O(1)$** whenever `lhs_tree_id == rhs_tree_id`.

### 3.3 Updating `refs/lattice/*` Atomically (`gix-ref`, `gix-lock`)

When 10–100+ concurrent **Agent Workspaces** update `refs/lattice/*`, naive file writes (`std::fs::write`) would race and corrupt refs.

`gix` solves this with [`Repository::edit_reference`](https://docs.rs/gix/latest/gix/struct.Repository.html) and `edit_references`, backed by `gix-lock` lockfiles (`.lock` temp file + atomic rename) and [`PreviousValue`](https://docs.rs/gix/latest/gix/refs/transaction/enum.PreviousValue.html) compare-and-swap preconditions:

```rust
use gix::refs::transaction::{Change, LogChange, PreviousValue, RefEdit};
use gix::refs::Target;

let edit = RefEdit {
    name: "refs/lattice/workspaces/agent-1".try_into()?,
    change: Change::Update {
        log: LogChange::default(),
        // Compare-and-swap: fail atomically if another writer changed this ref
        expected: PreviousValue::MustExistAndMatch(Target::Object(expected_old_id)),
        new: Target::Object(new_commit_id),
    },
    deref: false,
};

repo.edit_reference(edit)?;
```

If another agent updated `refs/lattice/workspaces/agent-1` first, `PreviousValue` rejects the transaction cleanly so `lt-git` can retry or merge—no silent overwrites.

### 3.4 Where `gix` Still Falls Back to `git`

Per [`gitoxide/crate-status.md`](https://github.com/GitoxideLabs/gitoxide/blob/main/crate-status.md) and Lattice's [ADR-0009](file:///Users/manojkumarlakkala/.gemini/antigravity/worktrees/d2216a18-139d-4553-a9f6-dde143d9838c/subagent-Git-Internals-Educator-self-359b9c72/docs/adr/0009-gix-local-independence-and-remote-fallback.md), `gix` handles local reads/writes, diffs, status, and `clone`/`fetch` in pure Rust, while `lt-git` retains an optional `git` CLI fallback for five areas:

| Capability | Status in `gix` | `lt-git` Strategy |
|---|---|---|
| **Remote `push` edge cases** | Low-level `send-pack` plumbing exists, but complex SSH configs, custom credential helpers, and corporate proxies still lag `git`. | Use `git push` fallback when remote auth/transport requires it. |
| **Garbage collection (`git gc`)** | `gix-mark-sweep-packs` can prune dead packs, but `gix` lacks a general-purpose sliding-window delta repacker. | Delegate heavy pack consolidation to `git gc` / `git repack`. |
| **Commit & tag signing** | Can *verify* signatures, but *creating* GPG/SSH signatures via external agents requires external orchestration. | Fall back to `git` for signed commits/tags. |
| **User hooks** | Hooks (`pre-commit`, `post-receive`) are arbitrary user shell scripts; libraries do not auto-run them. | Invoke explicitly or delegate to `git` when hooks must run. |
| **Git LFS & deep submodules** | `gix-filter` streams clean/smudge filters, but there is no built-in `git-lfs` client; recursive submodule checkouts need orchestration. | Shell out to `git-lfs` / `git submodule` when enabled. |
