# Local CoW Sandboxes on macOS APFS vs. Linux OverlayFS (and OCI)

**Ticket:** Wayfinder Research #11 (informs `lt-sandbox` / Ticket #5)  
**Audience:** Developers with beginner Rust & systems knowledge  
**Scope:** Primary-source comparison of Copy-on-Write (CoW) workspace isolation on macOS (APFS `clonefile(2)` / `cp -c`) and Linux (`FICLONE`, OverlayFS, and OCI/Devcontainers) for running 10–100+ concurrent **Agent Workspaces** and **Promotion Gates**, plus a minimal `SandboxBackend` trait design for `lt-sandbox`.

---

## 1. The Core Problem: Why Copying `target/` Kills Agent Concurrency

When Lattice runs 10–100+ coding agents in parallel, each agent needs its own isolated **Agent Workspace** so edits and `cargo test` runs do not collide.

If you naively copy a repository with a warm Rust `target/` directory (often **2–10 GB** of compiled crates):
- A full byte-for-byte copy (`cp -R`) takes **tens of seconds** and **100× the disk space** (e.g., 50 agents × 4 GB = **200 GB**).
- Sharing one `target/` directory causes lock contention (`Blocking waiting for file lock on build directory`) and corrupted incremental builds.

**Copy-on-Write (CoW)** solves this: the OS creates a *virtual* copy in milliseconds by sharing the unchanged data blocks on disk, and only allocates new disk blocks when an agent actually modifies a file.

> [!NOTE]
> **Beginner Systems Mental Model — Inodes vs. Data Blocks:**  
> A file on disk has two parts:
> 1. **Metadata (the *inode*)**: file name, permissions, timestamps, and a list of pointers to where the bytes live on disk.
> 2. **Data blocks (or *extents*)**: the actual file bytes on your SSD.  
>
> A normal copy duplicates *both* the metadata and all the data blocks. A **CoW clone** creates a *new inode* that points to the *same existing data blocks*—so it finishes almost instantly and uses near-zero extra disk space until someone writes to the file.

---

## 2. macOS (APFS): `clonefile(2)` and `cp -c`

On macOS, Apple File System (APFS) has native CoW file cloning built into the kernel.

### 2.1 How `clonefile(2)` Works

Apple's `<sys/clonefile.h>` (MacOSX SDK) exposes three C system calls:

```c
#include <sys/clonefile.h>

int clonefile(const char *src, const char *dst, uint32_t flags);
int clonefileat(int src_dirfd, const char *src, int dst_dirfd, const char *dst, uint32_t flags);
int fclonefileat(int srcfd, int dst_dirfd, const char *dst, uint32_t flags);
```

When `clonefile` succeeds:
1. APFS creates a **new inode** at `dst` that references the **exact same underlying data extents** as `src`—no physical bytes are copied upfront.
2. `dst` gets its own independent metadata (permissions, timestamps, extended attributes), with `setuid`/`setgid` bits cleared for security.
3. **On write:** If the agent modifies a file in `dst`, APFS writes *only the modified blocks* to a new location on disk; `src` remains untouched.

Useful flags defined in `<sys/clonefile.h>`:
- `CLONE_NOFOLLOW`: Clone a symlink itself rather than its target.
- `CLONE_NOOWNERCOPY`: Do not copy ownership info when running as root.
- `CLONE_ACL`: Copy access control lists.
- `CLONE_RESOLVE_BENEATH`: Security guard ensuring paths stay inside the starting directory.

### 2.2 The CLI Equivalent: `cp -c`

From the macOS `cp(1)` manpage:
- `cp -c` calls `clonefile(2)` under the hood.
- **Silent fallback warning:** If `src` and `dst` are on different filesystems, or the target filesystem does not support cloning, `cp -c` **silently falls back** to `copyfile(2)` (a full byte copy) so the command still succeeds. For `lt-sandbox`, you should detect or log that fallback so you don't accidentally copy a 5 GB `target/` directory at full cost!

### 2.3 Key Limitations on macOS APFS

| Limitation | What Happens | What `lt-sandbox` Should Do |
|---|---|---|
| **Same-volume requirement (`EXDEV`)** | `clonefile(2)` fails with `errno = EXDEV` if `src` and `dst` live on different APFS volumes (e.g., an external SSD vs. internal disk, or separate APFS volume mounts). | Place `.lt/sandboxes/` on the **same APFS volume** as the source repo (e.g., inside the repo or `~/.cache/lattice/sandboxes` on the main data volume). |
| **Directory cloning caveats** | While `clonefile(2)` accepts a directory path, Apple discourages raw `clonefile(2)` on directory hierarchies because edge cases (symlinks, cross-mount points, partial failures) are tricky. | Use `copyfile(3)` with `COPYFILE_CLONE`, `cp -cR`, or walk the directory in Rust and clone regular files individually while creating directories with `create_dir_all`. |
| **No process/network isolation** | APFS clones only isolate **files on disk**. Processes still share CPU, RAM, localhost ports, and environment variables. | Fine for trusted local `lt` test runs; use **Devcontainer Sandboxes** on `lt-server` when untrusted isolation or resource limits are needed. |

---

## 3. Linux: `FICLONE`, OverlayFS, and OCI/Devcontainers

Linux has **two** completely different CoW mechanisms, plus full container runtimes built on top of them.

### 3.1 `FICLONE` / `FICLONERANGE` (`ioctl_ficlonerange(2)`) — Reflinks

On Linux filesystems that support extent sharing (**Btrfs**, **XFS** with `reflink=1`, **bcachefs**), you can create APFS-style CoW clones using an `ioctl` defined in `<linux/fs.h>`:

```c
#include <linux/fs.h>
#include <sys/ioctl.h>

int ioctl(int dest_fd, FICLONE, int src_fd);
int ioctl(int dest_fd, FICLONERANGE, struct file_clone_range *arg);
```

- **How it works:** Both `src_fd` and `dest_fd` point to the same physical storage extents; writes allocate private blocks via CoW. Clones are atomic with respect to concurrent writes.
- **Limitations:**
  - **Same-filesystem only (`EXDEV`):** Fails if `src_fd` and `dest_fd` are on different mounts.
  - **Not supported on `ext4` or `tmpfs` (`EOPNOTSUPP`):** Many default Ubuntu/Debian cloud VMs use `ext4`, which does **not** support `FICLONE`.
  - **Files only:** There is no directory-level `FICLONE`; you must walk the tree and `ioctl` each file (or use `cp --reflink=auto`).

### 3.2 OverlayFS (`Documentation/filesystems/overlayfs.rst`)

OverlayFS is a **union filesystem** built into the Linux kernel. Instead of cloning files one by one, it stacks directories on top of each other:

```bash
mount -t overlay overlay \
  -o lowerdir=/repo_base,upperdir=/agent_01/upper,workdir=/agent_01/work \
  /agent_01/merged
```

The four directories have strict roles:
1. **`lowerdir` (Read-Only Base):** Your clean repo + warm `target/`. Can stack multiple read-only layers separated by `:` (e.g., `lowerdir=/layer2:/layer1`).
2. **`upperdir` (Read-Write Diff):** Starts empty. Every file the agent creates, edits, or deletes is recorded here.
3. **`workdir` (Kernel Scratchpad):** Must be an **empty directory on the same filesystem as `upperdir`**. Used internally by the kernel for atomic operations—never touch it directly.
4. **`merged` (Unified View):** The directory the agent actually works in. It sees `lowerdir` + `upperdir` combined.

```
   Agent reads/writes ──▶  /merged  (unified view)
                              ▲
              ┌───────────────┴───────────────┐
        /upperdir (RW)                  /lowerdir (RO)
     (agent edits & whiteouts)       (shared repo + target/)
```

#### Critical OverlayFS Caveats (from `overlayfs.rst`)
- **Whole-file "Copy-Up" penalty:** Unlike APFS/Btrfs/XFS (which copy only modified *blocks*), OverlayFS copies the **entire file** from `lowerdir` to `upperdir` the first time it is opened for writing. Modifying 1 byte of a 500 MB build artifact copies all 500 MB! (For most source files and incremental `.rmeta`/`.rlib` files this is fast, but huge SQLite/binary blobs in `lowerdir` can spike I/O).
- **Whiteouts for deletes:** Deleting a file that came from `lowerdir` creates a special `0/0` character device ("whiteout") in `upperdir` to hide the lower file.
- **Never mutate `lowerdir` while mounted:** `overlayfs.rst` explicitly warns that changing underlying filesystems while mounted causes **undefined behavior**.
- **Privileges (Root vs. Rootless):**
  - Historically, `mount -t overlay` required `CAP_SYS_ADMIN` (root).
  - **Linux 5.11+** added **unprivileged OverlayFS** inside user namespaces using `-o userxattr` (storing overlay metadata in `user.overlay.*` instead of `trusted.overlay.*`).
  - Older kernels (4.18–5.10) fall back to **`fuse-overlayfs`** in user-space, which works without root but incurs FUSE user/kernel context-switching overhead under heavy I/O (like `cargo build`).

### 3.3 OCI Containers & Devcontainers (`opencontainers` + `containers.dev`)

When you need **full isolation** (not just filesystem isolation, but separate PIDs, network, CPU/memory limits, and reproducible toolchains), Linux pairs OverlayFS with **OCI** and **Devcontainers**:

- **OCI Image Spec (`image-spec`):** Packages a root filesystem (OS + Rust toolchain + dependencies) as immutable, content-addressed layers.
- **OCI Runtime Spec (`runtime-spec`):** Executed by low-level runtimes like `runc`, which unpacks those layers using OverlayFS (`overlay2`) and isolates the process with Linux **namespaces**, **cgroups**, and **seccomp** filters.
- **Devcontainer Spec (`containers.dev`):** Adds `devcontainer.json` on top of OCI images to declare dev tools, env vars, and lifecycle hooks—forming Lattice's **Devcontainer Sandbox**.

---

## 4. Side-by-Side Comparison for 10–100+ Concurrent Agents

| Dimension | macOS APFS (`clonefile`) | Linux `FICLONE` (Btrfs/XFS) | Linux OverlayFS | OCI / Devcontainer |
|---|---|---|---|---|
| **Setup Latency** | ~10–100 ms (scales with file count, not bytes) | ~10–100 ms (scales with file count) | **< 5 ms** (single `mount`, O(1) regardless of file count!) | ~200 ms–2 s (container init + overlay mount) |
| **Upfront Disk Cost** | ~0 bytes (inodes only) | ~0 bytes (inodes only) | ~0 bytes (`upperdir` starts empty) | Base image layers shared; thin RW layer |
| **Write Amplification** | **Block-level** (only changed 4 KB/16 KB blocks copied) | **Block-level** (only changed extents copied) | **File-level copy-up** (entire modified file copied to `upperdir`) | **File-level copy-up** (uses `overlay2`) |
| **Filesystem / OS Req** | macOS APFS, same volume | Linux Btrfs or XFS (`reflink=1`), same mount | Linux kernel (`CAP_SYS_ADMIN` or 5.11+ `userxattr`) | Linux + `runc`/`podman`/`docker` (or VM on macOS) |
| **Process & Net Isolation** | None (disk only) | None (disk only) | None (disk only) | **Full** (namespaces, cgroups, seccomp) |
| **Best Fit in Lattice** | Local `lt` on macOS | Local `lt` on Btrfs/XFS Linux | Local `lt` on `ext4` Linux (or 100+ local runs) | `lt-server` **Promotion Gate** & untrusted code |

---

## 5. Recommended `SandboxBackend` Trait for `lt-sandbox` (Ticket #5)

To keep `lt` fast on a developer's laptop today while scaling cleanly to **Devcontainer Sandboxes** in `lt-server` later, `lt-sandbox` should hide the filesystem/container details behind a small, async-friendly Rust trait.

### 5.1 Minimal Trait Design

```rust
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Unique identifier for an isolated Agent Workspace sandbox.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct SandboxId(pub String);

/// Configuration to spin up a new sandbox from a base repository.
#[derive(Debug, Clone)]
pub struct SandboxConfig {
    pub id: SandboxId,
    /// Path to the clean base repository (must be on the same volume for CoW).
    pub source_repo: PathBuf,
    /// Optional container image / devcontainer config (used by OCI backend).
    pub devcontainer_image: Option<String>,
}

/// Command to execute inside the sandbox (e.g., `cargo test`).
#[derive(Debug, Clone)]
pub struct ExecCommand {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(String, String)>,
}

#[derive(Debug, Clone)]
pub struct ExecOutput {
    pub exit_code: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

#[derive(Debug, Error)]
pub enum SandboxError {
    #[error("cross-volume CoW not supported between {src} and {dst}")]
    CrossVolume { src: PathBuf, dst: PathBuf },
    #[error("sandbox backend unsupported on this host: {0}")]
    Unsupported(String),
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("execution failed: {0}")]
    Exec(String),
}

/// Handle to a live, isolated sandbox.
pub struct SandboxHandle {
    pub id: SandboxId,
    /// Path on disk where the agent's isolated files live.
    pub workspace_path: PathBuf,
}

/// Minimal abstraction implemented by APFS, Linux CoW/OverlayFS, and OCI backends.
#[async_trait::async_trait]
pub trait SandboxBackend: Send + Sync {
    /// Create an isolated CoW workspace from `config.source_repo`.
    async fn create(&self, config: SandboxConfig) -> Result<SandboxHandle, SandboxError>;

    /// Run a command (such as `cargo test`) inside the sandbox.
    async fn exec(
        &self,
        handle: &SandboxHandle,
        cmd: ExecCommand,
    ) -> Result<ExecOutput, SandboxError>;

    /// Tear down the sandbox and reclaim its CoW diff / upperdir.
    async fn destroy(&self, handle: SandboxHandle) -> Result<(), SandboxError>;
}
```

### 5.2 How Each Backend Implements `SandboxBackend`

1. **`ApfsCloneBackend` (macOS local `lt`):**
   - `create`: Places `.lt/sandboxes/<id>` on the **same APFS volume** as `source_repo` (avoiding `EXDEV`), clones files via `clonefile(2)` / `copyfile(COPYFILE_CLONE)` (using `libc` or `cp -cR`).
   - `exec`: Runs `tokio::process::Command` with `.current_dir(&handle.workspace_path)`.
   - `destroy`: `tokio::fs::remove_dir_all(&handle.workspace_path)`.
2. **`LinuxCowBackend` (Linux local `lt`):**
   - **Preferred on `ext4` / 5.11+:** Mounts OverlayFS (`lowerdir=source_repo`, `upperdir=.../upper`, `workdir=.../work`, `merged=.../merged`) using `userxattr` in an unprivileged user namespace—giving $O(1)$ setup even for huge `target/` trees.
   - **Alternative on Btrfs/XFS:** Walks `source_repo` and clones files via `ioctl(dest_fd, FICLONE, src_fd)` (or `cp --reflink=always`), falling back to regular copy only if explicitly allowed.
3. **`OciDevcontainerBackend` (`lt-server` **Promotion Gate**):**
   - `create`: Starts an OCI container (via `bollard`/Docker, Podman, or `containerd`) using the project's `devcontainer.json` image and an `overlay2` writable layer.
   - `exec`: Runs the command inside the container's isolated namespaces & cgroup limits.
   - `destroy`: Stops and removes the container + ephemeral overlay layer.

### 5.3 Ticket #5 Implementation Checklist (Where to Start)

- [ ] Add `crates/lt-sandbox` to workspace `Cargo.toml` with `SandboxBackend`, `SandboxConfig`, and `SandboxError`.
- [ ] Implement `ApfsCloneBackend` first on macOS (verify same-volume check so `EXDEV` is caught early with a clear error instead of silent slow copies).
- [ ] Add a `FallbackCopyBackend` (plain copy + `tempfile::TempDir`) for CI/unsupported filesystems.
- [ ] Add `LinuxOverlayBackend` and `OciDevcontainerBackend` behind `#[cfg(target_os = "linux")]` / feature flags as `lt-server` matures.

---

## 6. Primary Sources

1. **Apple macOS SDK Header `<sys/clonefile.h>`** (`/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk/usr/include/sys/clonefile.h`) — `clonefile`, `clonefileat`, `fclonefileat`, and `CLONE_*` flags (`CLONE_NOFOLLOW`, `CLONE_NOOWNERCOPY`, `CLONE_ACL`, `CLONE_NOFOLLOW_ANY`, `CLONE_RESOLVE_BENEATH`).
2. **macOS `cp(1)` Manpage** (`man cp`) — `-c` flag behavior (`clonefile(2)` invocation and silent `copyfile(2)` fallback across filesystems).
3. **Apple `clonefile(2)` / `copyfile(3)` Documentation** — APFS extent sharing, `EXDEV` cross-volume error, and directory cloning caveats.
4. **Linux `ioctl_ficlonerange(2)` / `ioctl_ficlone(2)` Manpage** (`man7.org/linux/man-pages/man2/ioctl_ficlonerange.2.html`) — `<linux/fs.h>` `FICLONE` / `FICLONERANGE`, `EXDEV`, `EOPNOTSUPP`, `EBADF`, `EINVAL`, and Btrfs/XFS reflink semantics.
5. **Linux Kernel `overlayfs.rst`** (`docs.kernel.org/filesystems/overlayfs.html`) — `lowerdir`, `upperdir`, `workdir`, `merged`, copy-up mechanics, whiteouts, undefined behavior on underlying filesystem mutation, and `userxattr` unprivileged mounts (Linux 5.11+).
6. **Open Container Initiative (OCI) Specifications** (`opencontainers.org`) — `image-spec` (layered rootfs) and `runtime-spec` (namespaces, cgroups, seccomp, `overlay2`).
7. **Development Containers Specification** (`containers.dev`) — `devcontainer.json` workspace configuration layered over OCI images.
