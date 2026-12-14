use lt_core::{AgentWorkspace, ObjectHash, PromotionGate, TokenNode};
use lt_store::{hash_bytes, StoreError, WorkspaceStore};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use thiserror::Error;

/// Errors returned by `lt-sandbox` backends and verification runners.
#[derive(Debug, Error)]
pub enum SandboxError {
    #[error("store error: {0}")]
    Store(#[from] StoreError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("sandbox backend '{0}' is unavailable on this host")]
    BackendUnavailable(&'static str),

    #[error("copy-on-write cloning unavailable ({reason}); refusing silent byte-copy fallback")]
    CowUnavailable { reason: String },
}

/// Summary of a Copy-on-Write directory or workspace materialization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CowCloneReport {
    pub files_cloned: usize,
    pub cow_files: usize,
    pub fallback_files: usize,
    pub used_cow: bool,
    pub fallback_warning: Option<String>,
}

/// Handle to a materialized ephemeral sandbox on disk.
#[derive(Debug)]
pub struct SandboxHandle {
    pub sandbox_id: String,
    pub root_dir: PathBuf,
    pub backend_name: &'static str,
    pub cow_used: bool,
    pub fallback_warning: Option<String>,
}

/// Output captured from executing a verification command inside a sandbox.
#[derive(Debug, Clone)]
pub struct SandboxResult {
    pub passed: bool,
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub duration_ms: u64,
}

/// Pluggable sandbox execution backend (local CoW, OverlayFS, or OCI/Devcontainer).
pub trait SandboxBackend {
    fn name(&self) -> &'static str;

    /// Materializes `workspace.head_tree` into an isolated ephemeral directory under `sandbox_root`.
    fn materialize(
        &self,
        store: &WorkspaceStore,
        workspace: &AgentWorkspace,
        source_root: &Path,
        sandbox_root: &Path,
    ) -> Result<SandboxHandle, SandboxError>;

    /// Executes `command` inside the materialized sandbox.
    fn exec(&self, handle: &SandboxHandle, command: &str) -> Result<SandboxResult, SandboxError>;

    /// Tears down the ephemeral sandbox cleanly.
    fn teardown(&self, handle: SandboxHandle) -> Result<(), SandboxError>;
}

/// Attempts a native CoW file clone (`clonefile(2)` on macOS APFS, `FICLONE` on Linux).
/// Returns `Ok(true)` if native CoW succeeded, or `Err(reason)` if CoW is unavailable.
fn try_native_cow_file(src: &Path, dst: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        use std::ffi::CString;
        use std::os::raw::{c_char, c_int};
        use std::os::unix::ffi::OsStrExt;

        const CLONE_NOFOLLOW: u32 = 0x0001;
        extern "C" {
            fn clonefile(src: *const c_char, dst: *const c_char, flags: u32) -> c_int;
        }

        let c_src = CString::new(src.as_os_str().as_bytes())
            .map_err(|e| format!("invalid source path: {e}"))?;
        let c_dst = CString::new(dst.as_os_str().as_bytes())
            .map_err(|e| format!("invalid destination path: {e}"))?;

        // SAFETY: `c_src` and `c_dst` are valid NUL-terminated C strings.
        let rc = unsafe { clonefile(c_src.as_ptr(), c_dst.as_ptr(), CLONE_NOFOLLOW) };
        if rc == 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        return Err(format!("APFS clonefile failed: {err}"));
    }

    #[cfg(target_os = "linux")]
    {
        use std::os::raw::{c_int, c_ulong};
        use std::os::unix::io::AsRawFd;

        // `<linux/fs.h>` `_IOW(0x94, 9, int)` = 0x40049409
        const FICLONE: c_ulong = 0x4004_9409;
        extern "C" {
            fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
        }

        let src_file = fs::File::open(src).map_err(|e| format!("open src failed: {e}"))?;
        let dst_file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dst)
            .map_err(|e| format!("create dst failed: {e}"))?;

        // SAFETY: Both file descriptors are valid open files for the duration of the ioctl.
        let rc = unsafe { ioctl(dst_file.as_raw_fd(), FICLONE, src_file.as_raw_fd()) };
        if rc == 0 {
            return Ok(());
        }
        let err = std::io::Error::last_os_error();
        drop(dst_file);
        let _ = fs::remove_file(dst);
        return Err(format!("Linux FICLONE ioctl failed: {err}"));
    }

    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        let _ = (src, dst);
        Err("native CoW cloning is not supported on this operating system".to_string())
    }
}

/// Attempts a 1-syscall native CoW directory clone (`clonefile(src_dir, dst_dir, CLONE_NOFOLLOW)`
/// on macOS APFS). `dst` must not exist beforehand, while `dst.parent()` must exist.
fn try_native_cow_dir(src: &Path, dst: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        try_native_cow_file(src, dst)
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = (src, dst);
        Err("1-syscall directory CoW is only supported on macOS APFS".to_string())
    }
}

/// Clones `src` directory into `dst` using 1-syscall directory CoW when available,
/// falling back to per-file CoW / byte copy according to `allow_fallback` and `force_fallback`.
fn clone_dir_cow_fast(
    src: &Path,
    dst: &Path,
    allow_fallback: bool,
    force_fallback: bool,
) -> Result<(bool, Option<String>), SandboxError> {
    if !force_fallback && try_native_cow_dir(src, dst).is_ok() {
        return Ok((true, None));
    }
    let report = clone_dir_cow_with_options(src, dst, allow_fallback, force_fallback)?;
    Ok((report.used_cow, report.fallback_warning))
}

#[derive(Default)]
struct TreeFileDiff {
    upserts: Vec<(String, ObjectHash)>,
    deletes: Vec<String>,
}

fn is_cas_tree_node(store: &WorkspaceStore, hash: &ObjectHash) -> bool {
    let maybe_tree = match store.cas().object_file_path(hash) {
        Ok(path) if path.exists() => {
            let mut is_tree = false;
            if let Ok(mut f) = fs::File::open(&path) {
                use std::io::Read;
                let mut prefix = [0u8; 8];
                if let Ok(n) = f.read(&mut prefix) {
                    is_tree = n == 8 && &prefix == b"{\"Tree\":";
                }
            }
            is_tree
        }
        _ => true,
    };
    maybe_tree && matches!(store.cas().get_json::<TokenNode>(hash), Ok(TokenNode::Tree { .. }))
}

fn collect_subtree_entries(
    store: &WorkspaceStore,
    hash: &ObjectHash,
    prefix: &str,
    out: &mut Vec<(String, ObjectHash)>,
) -> Result<(), StoreError> {
    if is_cas_tree_node(store, hash) {
        if let TokenNode::Tree { entries } = store.cas().get_json::<TokenNode>(hash)? {
            for (name, child_hash) in entries {
                let rel = if prefix.is_empty() {
                    name
                } else {
                    format!("{prefix}/{name}")
                };
                collect_subtree_entries(store, &child_hash, &rel, out)?;
            }
            return Ok(());
        }
    }
    if !prefix.is_empty() {
        out.push((prefix.to_string(), hash.clone()));
    }
    Ok(())
}

fn diff_tree_nodes(
    store: &WorkspaceStore,
    base_hash: &ObjectHash,
    head_hash: &ObjectHash,
    prefix: &str,
    diff: &mut TreeFileDiff,
) -> Result<(), StoreError> {
    if base_hash == head_hash {
        return Ok(());
    }

    let base_is_tree = is_cas_tree_node(store, base_hash);
    let head_is_tree = is_cas_tree_node(store, head_hash);

    match (base_is_tree, head_is_tree) {
        (true, true) => {
            let TokenNode::Tree {
                entries: base_entries,
            } = store.cas().get_json::<TokenNode>(base_hash)?
            else {
                return Ok(());
            };
            let TokenNode::Tree {
                entries: head_entries,
            } = store.cas().get_json::<TokenNode>(head_hash)?
            else {
                return Ok(());
            };

            let mut all_names: BTreeMap<&str, (Option<&ObjectHash>, Option<&ObjectHash>)> =
                BTreeMap::new();
            for (name, hash) in &base_entries {
                all_names.entry(name.as_str()).or_default().0 = Some(hash);
            }
            for (name, hash) in &head_entries {
                all_names.entry(name.as_str()).or_default().1 = Some(hash);
            }

            for (name, (b_opt, h_opt)) in all_names {
                let rel = if prefix.is_empty() {
                    name.to_string()
                } else {
                    format!("{prefix}/{name}")
                };
                match (b_opt, h_opt) {
                    (Some(b), Some(h)) => {
                        if b != h {
                            diff_tree_nodes(store, b, h, &rel, diff)?;
                        }
                    }
                    (Some(b), None) => {
                        let mut removed = Vec::new();
                        collect_subtree_entries(store, b, &rel, &mut removed)?;
                        diff.deletes.extend(removed.into_iter().map(|(p, _)| p));
                    }
                    (None, Some(h)) => {
                        collect_subtree_entries(store, h, &rel, &mut diff.upserts)?;
                    }
                    (None, None) => {}
                }
            }
        }
        (true, false) => {
            let mut removed = Vec::new();
            collect_subtree_entries(store, base_hash, prefix, &mut removed)?;
            diff.deletes.extend(removed.into_iter().map(|(p, _)| p));
            if !prefix.is_empty() {
                diff.upserts.push((prefix.to_string(), head_hash.clone()));
            }
        }
        (false, true) => {
            if !prefix.is_empty() {
                diff.deletes.push(prefix.to_string());
            }
            collect_subtree_entries(store, head_hash, prefix, &mut diff.upserts)?;
        }
        (false, false) => {
            if !prefix.is_empty() {
                diff.upserts.push((prefix.to_string(), head_hash.clone()));
            }
        }
    }

    Ok(())
}

fn write_cas_blob_cow(
    store: &WorkspaceStore,
    blob_hash: &ObjectHash,
    dest: &Path,
    allow_fallback: bool,
    force_fallback: bool,
) -> Result<(bool, Option<String>), SandboxError> {
    if let Ok(cas_path) = store.cas().object_file_path(blob_hash) {
        if cas_path.exists() {
            return clone_file_cow_with_options(
                &cas_path,
                dest,
                allow_fallback,
                force_fallback,
            );
        }
    }
    let bytes = store.cas().get(blob_hash)?;
    fs::write(dest, bytes)?;
    Ok((!force_fallback, None))
}

fn sandbox_base_dir(
    store: &WorkspaceStore,
    sandbox_root: &Path,
    base_tree: &ObjectHash,
) -> PathBuf {
    let bases_root = sandbox_root
        .parent()
        .map(|p| p.join("sandbox_bases"))
        .unwrap_or_else(|| store.lt_root().join("sandbox_bases"));
    bases_root.join(format!("_base_{base_tree}"))
}

fn ensure_base_snapshot(
    store: &WorkspaceStore,
    base_tree: &ObjectHash,
    source_root: &Path,
    base_dir: &Path,
    allow_fallback: bool,
    force_fallback: bool,
) -> Result<(bool, Option<String>), SandboxError> {
    if base_dir.exists() {
        return Ok((!force_fallback, None));
    }

    let bases_root = base_dir
        .parent()
        .expect("base_dir must have a parent directory");
    fs::create_dir_all(bases_root)?;

    let ts_ns = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let tmp_dir = bases_root.join(format!("_tmp_{base_tree}_{ts_ns}"));
    fs::create_dir_all(&tmp_dir)?;

    let populate_res: Result<(bool, Option<String>), SandboxError> = (|| {
        let mut any_fallback = force_fallback;
        let mut fallback_warning: Option<String> = None;
        let mut created_dirs = std::collections::HashSet::new();

        let files = store.flatten_tree_files(base_tree)?;
        for (rel_path, blob_hash) in files {
            let dest = tmp_dir.join(&rel_path);
            if let Some(parent) = dest.parent() {
                if created_dirs.insert(parent.to_path_buf()) {
                    fs::create_dir_all(parent)?;
                }
            }
            let (used_cow, warn) =
                write_cas_blob_cow(store, &blob_hash, &dest, allow_fallback, force_fallback)?;
            if !used_cow {
                any_fallback = true;
                if fallback_warning.is_none() {
                    fallback_warning = warn;
                }
            }
        }

        for cache_dir in ["target", "node_modules"] {
            let cache_src = source_root.join(cache_dir);
            let cache_dst = tmp_dir.join(cache_dir);
            if cache_src.is_dir() && !cache_dst.exists() {
                let (used_cow, warn) =
                    clone_dir_cow_fast(&cache_src, &cache_dst, allow_fallback, force_fallback)?;
                if !used_cow {
                    any_fallback = true;
                    if fallback_warning.is_none() {
                        fallback_warning = warn;
                    }
                }
            }
        }

        Ok((!any_fallback, fallback_warning))
    })();

    match populate_res {
        Ok(status) => {
            match fs::rename(&tmp_dir, base_dir) {
                Ok(()) => {}
                Err(_) if base_dir.exists() => {
                    let _ = fs::remove_dir_all(&tmp_dir);
                }
                Err(e) => {
                    let _ = fs::remove_dir_all(&tmp_dir);
                    return Err(e.into());
                }
            }
            Ok(status)
        }
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp_dir);
            Err(e)
        }
    }
}

/// Clones a single file using native CoW when available, or falls back to byte copy
/// when `allow_fallback` is true. Returns `(used_cow, fallback_reason)`.
pub fn clone_file_cow_with_options(
    src: &Path,
    dst: &Path,
    allow_fallback: bool,
    force_fallback: bool,
) -> Result<(bool, Option<String>), SandboxError> {
    if !force_fallback {
        match try_native_cow_file(src, dst) {
            Ok(()) => return Ok((true, None)),
            Err(reason) => {
                if !allow_fallback {
                    return Err(SandboxError::CowUnavailable { reason });
                }
                fs::copy(src, dst)?;
                return Ok((
                    false,
                    Some(format!(
                        "CoW clone unavailable ({reason}); fell back to full byte copy"
                    )),
                ));
            }
        }
    }

    let reason = "CoW disabled by fallback mode".to_string();
    if !allow_fallback {
        return Err(SandboxError::CowUnavailable { reason });
    }
    fs::copy(src, dst)?;
    Ok((
        false,
        Some(format!(
            "CoW clone unavailable ({reason}); fell back to full byte copy"
        )),
    ))
}

/// Recursively clones `src` directory into `dst` using native CoW per file.
/// Surfaces an explicit warning if any file fell back to full byte copy, or errors
/// with `SandboxError::CowUnavailable` if `allow_fallback` is false.
pub fn clone_dir_cow_with_options(
    src: &Path,
    dst: &Path,
    allow_fallback: bool,
    force_fallback: bool,
) -> Result<CowCloneReport, SandboxError> {
    let mut files_cloned = 0usize;
    let mut cow_files = 0usize;
    let mut fallback_files = 0usize;
    let mut first_warning: Option<String> = None;

    let mut stack = vec![(src.to_path_buf(), dst.to_path_buf())];
    while let Some((cur_src, cur_dst)) = stack.pop() {
        fs::create_dir_all(&cur_dst)?;
        for entry in fs::read_dir(&cur_src)? {
            let entry = entry?;
            let meta = fs::symlink_metadata(entry.path())?;
            let target_path = cur_dst.join(entry.file_name());
            let file_type = meta.file_type();

            if file_type.is_symlink() {
                #[cfg(unix)]
                {
                    let link_target = fs::read_link(entry.path())?;
                    std::os::unix::fs::symlink(link_target, &target_path)?;
                }
                #[cfg(not(unix))]
                {
                    if entry.path().is_dir() {
                        stack.push((entry.path(), target_path));
                    } else {
                        let (used_cow, warn) = clone_file_cow_with_options(
                            &entry.path(),
                            &target_path,
                            allow_fallback,
                            force_fallback,
                        )?;
                        files_cloned += 1;
                        if used_cow {
                            cow_files += 1;
                        } else {
                            fallback_files += 1;
                            if first_warning.is_none() {
                                first_warning = warn;
                            }
                        }
                    }
                }
            } else if file_type.is_dir() {
                stack.push((entry.path(), target_path));
            } else if file_type.is_file() {
                let (used_cow, warn) = clone_file_cow_with_options(
                    &entry.path(),
                    &target_path,
                    allow_fallback,
                    force_fallback,
                )?;
                files_cloned += 1;
                if used_cow {
                    cow_files += 1;
                } else {
                    fallback_files += 1;
                    if first_warning.is_none() {
                        first_warning = warn;
                    }
                }
            }
        }
    }

    let used_cow = fallback_files == 0 && !force_fallback;
    if let Some(ref warn) = first_warning {
        eprintln!("WARNING: lt-sandbox: {warn} (copied {fallback_files} file(s))");
    }

    Ok(CowCloneReport {
        files_cloned,
        cow_files,
        fallback_files,
        used_cow,
        fallback_warning: first_warning,
    })
}

/// Convenience wrapper for `clone_dir_cow_with_options(src, dst, allow_fallback, false)`.
pub fn clone_dir_cow(
    src: &Path,
    dst: &Path,
    allow_fallback: bool,
) -> Result<CowCloneReport, SandboxError> {
    clone_dir_cow_with_options(src, dst, allow_fallback, false)
}

/// Local Copy-on-Write / CAS-materialized sandbox backend.
#[derive(Debug, Clone, Copy)]
pub struct LocalCowBackend {
    pub allow_fallback: bool,
    pub force_fallback: bool,
}

impl Default for LocalCowBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl LocalCowBackend {
    pub fn new() -> Self {
        Self {
            allow_fallback: true,
            force_fallback: false,
        }
    }

    /// Requires native CoW cloning and fails with `SandboxError::CowUnavailable`
    /// instead of falling back to full byte copy.
    pub fn strict_cow() -> Self {
        Self {
            allow_fallback: false,
            force_fallback: false,
        }
    }

    /// Simulates an environment where CoW is unavailable and forces the explicit
    /// byte-copy fallback path with warning diagnostics.
    pub fn with_copy_fallback() -> Self {
        Self {
            allow_fallback: true,
            force_fallback: true,
        }
    }
}

impl SandboxBackend for LocalCowBackend {
    fn name(&self) -> &'static str {
        #[cfg(target_os = "macos")]
        {
            "local-apfs-cow"
        }
        #[cfg(target_os = "linux")]
        {
            "local-reflink-cow"
        }
        #[cfg(not(any(target_os = "macos", target_os = "linux")))]
        {
            "local-copy-sandbox"
        }
    }

    fn materialize(
        &self,
        store: &WorkspaceStore,
        workspace: &AgentWorkspace,
        source_root: &Path,
        sandbox_root: &Path,
    ) -> Result<SandboxHandle, SandboxError> {
        fs::create_dir_all(sandbox_root)?;
        let ts_ns = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let sandbox_id = format!("{}-{ts_ns}", workspace.workspace_id);
        let root_dir = sandbox_root.join(&sandbox_id);

        let mut any_fallback = self.force_fallback;
        let mut fallback_warning: Option<String> = None;

        // 1. Ensure a clean CoW base snapshot exists for `workspace.base_tree` + warm caches,
        //    then clone the entire base directory into `root_dir` in 1 OS CoW syscall.
        let base_dir = sandbox_base_dir(store, sandbox_root, &workspace.base_tree);
        let (base_cow, base_warn) = ensure_base_snapshot(
            store,
            &workspace.base_tree,
            source_root,
            &base_dir,
            self.allow_fallback,
            self.force_fallback,
        )?;
        if !base_cow {
            any_fallback = true;
            if fallback_warning.is_none() {
                fallback_warning = base_warn;
            }
        }

        let (dir_cow, dir_warn) = clone_dir_cow_fast(
            &base_dir,
            &root_dir,
            self.allow_fallback,
            self.force_fallback,
        )?;
        if !dir_cow {
            any_fallback = true;
            if fallback_warning.is_none() {
                fallback_warning = dir_warn;
            }
        }

        // 2. Overlay only modified, added, or deleted files between `base_tree` and `head_tree`.
        if workspace.head_tree != workspace.base_tree {
            let mut diff = TreeFileDiff::default();
            diff_tree_nodes(
                store,
                &workspace.base_tree,
                &workspace.head_tree,
                "",
                &mut diff,
            )?;

            for rel_path in diff.deletes {
                let target = root_dir.join(&rel_path);
                if target.is_dir() {
                    fs::remove_dir_all(&target)?;
                } else if target.exists() || target.is_symlink() {
                    fs::remove_file(&target)?;
                }
            }

            let mut created_dirs = std::collections::HashSet::new();
            for (rel_path, blob_hash) in diff.upserts {
                let dest = root_dir.join(&rel_path);
                if dest.is_dir() {
                    fs::remove_dir_all(&dest)?;
                } else if dest.exists() || dest.is_symlink() {
                    fs::remove_file(&dest)?;
                }
                if let Some(parent) = dest.parent() {
                    if created_dirs.insert(parent.to_path_buf()) {
                        fs::create_dir_all(parent)?;
                    }
                }
                let (used_cow, warn) = write_cas_blob_cow(
                    store,
                    &blob_hash,
                    &dest,
                    self.allow_fallback,
                    self.force_fallback,
                )?;
                if !used_cow {
                    any_fallback = true;
                    if fallback_warning.is_none() {
                        fallback_warning = warn;
                    }
                }
            }
        }

        // 3. CoW-clone warm build caches (`target/`, `node_modules/`) if they appeared after
        //    the base snapshot was cached.
        for cache_dir in ["target", "node_modules"] {
            let cache_src = source_root.join(cache_dir);
            let cache_dst = root_dir.join(cache_dir);
            if cache_src.is_dir() && !cache_dst.exists() {
                let (used_cow, warn) = clone_dir_cow_fast(
                    &cache_src,
                    &cache_dst,
                    self.allow_fallback,
                    self.force_fallback,
                )?;
                if !used_cow {
                    any_fallback = true;
                    if fallback_warning.is_none() {
                        fallback_warning = warn;
                    }
                }
            }
        }

        if any_fallback && fallback_warning.is_none() {
            fallback_warning = Some(
                "CoW clone unavailable; fell back to full byte copy".to_string(),
            );
        }
        if let Some(ref warn) = fallback_warning {
            eprintln!("WARNING: lt-sandbox ({}): {warn}", self.name());
        }

        Ok(SandboxHandle {
            sandbox_id,
            root_dir,
            backend_name: self.name(),
            cow_used: !any_fallback,
            fallback_warning,
        })
    }

    fn exec(&self, handle: &SandboxHandle, command: &str) -> Result<SandboxResult, SandboxError> {
        let t0 = Instant::now();
        #[cfg(unix)]
        let output = Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(&handle.root_dir)
            .output()?;
        #[cfg(windows)]
        let output = Command::new("cmd")
            .arg("/C")
            .arg(command)
            .current_dir(&handle.root_dir)
            .output()?;

        let duration_ms = t0.elapsed().as_millis() as u64;
        let exit_code = output.status.code().unwrap_or(-1);
        Ok(SandboxResult {
            passed: output.status.success(),
            exit_code,
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            duration_ms,
        })
    }

    fn teardown(&self, handle: SandboxHandle) -> Result<(), SandboxError> {
        if handle.root_dir.exists() {
            fs::remove_dir_all(&handle.root_dir)?;
        }
        Ok(())
    }
}

/// OCI / Devcontainer adapter stub for containerized verification.
#[derive(Debug, Clone)]
pub struct OciSandboxBackend {
    pub image: String,
}

impl OciSandboxBackend {
    pub fn new(image: impl Into<String>) -> Self {
        Self {
            image: image.into(),
        }
    }
}

impl SandboxBackend for OciSandboxBackend {
    fn name(&self) -> &'static str {
        "oci-container"
    }

    fn materialize(
        &self,
        store: &WorkspaceStore,
        workspace: &AgentWorkspace,
        source_root: &Path,
        sandbox_root: &Path,
    ) -> Result<SandboxHandle, SandboxError> {
        // Materialize workspace files on host so they can be bind-mounted into the container.
        LocalCowBackend::new().materialize(store, workspace, source_root, sandbox_root)
    }

    fn exec(&self, handle: &SandboxHandle, command: &str) -> Result<SandboxResult, SandboxError> {
        let has_docker = Command::new("docker")
            .arg("--version")
            .output()
            .is_ok_and(|o| o.status.success());
        if !has_docker {
            return Err(SandboxError::BackendUnavailable("oci-container"));
        }

        let t0 = Instant::now();
        let mount = format!("{}:/workspace", handle.root_dir.display());
        let output = Command::new("docker")
            .args([
                "run",
                "--rm",
                "-v",
                &mount,
                "-w",
                "/workspace",
                &self.image,
                "sh",
                "-c",
                command,
            ])
            .output()?;
        let duration_ms = t0.elapsed().as_millis() as u64;
        let exit_code = output.status.code().unwrap_or(-1);
        Ok(SandboxResult {
            passed: output.status.success(),
            exit_code,
            stdout: String::from_utf8_lossy(&output.stdout).to_string(),
            stderr: String::from_utf8_lossy(&output.stderr).to_string(),
            duration_ms,
        })
    }

    fn teardown(&self, handle: SandboxHandle) -> Result<(), SandboxError> {
        LocalCowBackend::new().teardown(handle)
    }
}

/// Computes a deterministic SHA-256 `PromotionGate` attestation hash.
pub fn compute_gate_attestation(
    workspace_id: &str,
    tree_hash: &ObjectHash,
    command: &str,
    passed: bool,
    exit_code: i32,
    timestamp_secs: u64,
) -> ObjectHash {
    let payload = format!(
        "lattice-gate-v1:{workspace_id}:{tree_hash}:{command}:{passed}:{exit_code}:{timestamp_secs}"
    );
    hash_bytes(payload.as_bytes())
}

/// Materializes `workspace_id` into an ephemeral sandbox, runs `command`, tears down cleanly,
/// and records a signed `PromotionGate` in the Operation Log.
pub fn verify_workspace(
    store: &WorkspaceStore,
    backend: &dyn SandboxBackend,
    source_root: &Path,
    workspace_id: &str,
    command: &str,
) -> Result<(PromotionGate, SandboxResult), SandboxError> {
    let ws = store.get_workspace(workspace_id)?;
    let sandbox_root = store.lt_root().join("sandboxes");
    let handle = backend.materialize(store, &ws, source_root, &sandbox_root)?;

    let exec_res = backend.exec(&handle, command);
    let teardown_res = backend.teardown(handle);

    let result = exec_res?;
    teardown_res?;

    let timestamp_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let attestation_hash = compute_gate_attestation(
        &ws.workspace_id,
        &ws.head_tree,
        command,
        result.passed,
        result.exit_code,
        timestamp_secs,
    );

    let gate = PromotionGate {
        workspace_id: ws.workspace_id,
        tree_hash: ws.head_tree,
        command: command.to_string(),
        passed: result.passed,
        exit_code: result.exit_code,
        duration_ms: result.duration_ms,
        timestamp_secs,
        attestation_hash,
    };

    store.record_verification(workspace_id, gate.clone())?;
    Ok((gate, result))
}
