use lt_core::{AgentWorkspace, ObjectHash, PromotionGate};
use lt_store::{hash_bytes, StoreError, WorkspaceStore};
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
}

/// Handle to a materialized ephemeral sandbox on disk.
#[derive(Debug)]
pub struct SandboxHandle {
    pub sandbox_id: String,
    pub root_dir: PathBuf,
    pub backend_name: &'static str,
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

/// Local Copy-on-Write / CAS-materialized sandbox backend.
#[derive(Debug, Default, Clone, Copy)]
pub struct LocalCowBackend;

impl LocalCowBackend {
    pub fn new() -> Self {
        Self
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
        fs::create_dir_all(&root_dir)?;

        let files = store.flatten_tree_files(&workspace.head_tree)?;
        for (rel_path, blob_hash) in files {
            let dest = root_dir.join(&rel_path);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent)?;
            }
            let bytes = store.cas().get(&blob_hash)?;
            fs::write(dest, bytes)?;
        }

        // Reuse compiled build cache if `target` exists in source_root (symlinked so teardown never deletes source_root/target).
        #[cfg(unix)]
        {
            let target_src = source_root.join("target");
            let target_dst = root_dir.join("target");
            if target_src.exists() && !target_dst.exists() {
                let _ = std::os::unix::fs::symlink(target_src, target_dst);
            }
        }

        Ok(SandboxHandle {
            sandbox_id,
            root_dir,
            backend_name: self.name(),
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
