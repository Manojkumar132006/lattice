use gix::refs::transaction::PreviousValue;
use gix::ObjectId;
use lt_core::{DiffKind, SemanticDiffReport};
use std::path::Path;
use std::process::Command;
use std::str::FromStr;
use thiserror::Error;

/// Errors returned by `lt-git` local `gix` operations or optional `git` CLI fallback.
#[derive(Debug, Error)]
pub enum GitError {
    #[error("failed to open git repository at '{path}': {message}")]
    Open { path: String, message: String },

    #[error("invalid object id '{0}'")]
    InvalidOid(String),

    #[error("invalid lattice ref name '{0}'")]
    InvalidRefName(String),

    #[error("git ref error: {0}")]
    Ref(String),

    #[error("git CLI fallback failed: {0}")]
    CliFallback(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
}

/// Summary brief generated from a `SemanticDiffReport` for GitHub/GitLab PR descriptions.
#[derive(Debug, Clone)]
pub struct SemanticPullRequest {
    pub title: String,
    pub workspace_id: String,
    pub body_markdown: String,
}

pub struct GitBridge;

impl GitBridge {
    /// Checks if a directory contains a `.git` folder (co-located mode).
    pub fn is_git_repo(root: &Path) -> bool {
        root.join(".git").exists()
    }

    fn open_repo(root: &Path) -> Result<gix::Repository, GitError> {
        gix::open(root).map_err(|e| GitError::Open {
            path: root.display().to_string(),
            message: e.to_string(),
        })
    }

    fn full_lattice_ref(name: &str) -> Result<String, GitError> {
        if name.is_empty()
            || name.contains("..")
            || name.contains(' ')
            || name.starts_with('/')
            || name.ends_with('/')
        {
            return Err(GitError::InvalidRefName(name.to_string()));
        }
        Ok(format!("refs/lattice/{name}"))
    }

    /// Discovers the current Git HEAD branch using in-process `gix` (zero `git` binary dependency).
    pub fn current_branch(root: &Path) -> Option<String> {
        if let Ok(repo) = gix::open(root) {
            if let Ok(Some(name)) = repo.head_name() {
                if let Some(short) = name.as_bstr().to_string().strip_prefix("refs/heads/") {
                    return Some(short.to_string());
                }
            }
        }
        let head_file = root.join(".git").join("HEAD");
        if let Ok(content) = std::fs::read_to_string(head_file) {
            if let Some(branch) = content.trim().strip_prefix("ref: refs/heads/") {
                return Some(branch.to_string());
            }
        }
        None
    }

    /// Returns the hex OID of `HEAD` if it resolves to a commit, via in-process `gix`.
    pub fn head_commit_oid(root: &Path) -> Result<Option<String>, GitError> {
        let repo = Self::open_repo(root)?;
        match repo.head_id() {
            Ok(id) => Ok(Some(id.to_hex().to_string())),
            Err(_) => Ok(None),
        }
    }

    /// Stores arbitrary bytes as a Git blob in `.git/objects` in-process via `gix`.
    pub fn write_blob(root: &Path, data: &[u8]) -> Result<String, GitError> {
        let repo = Self::open_repo(root)?;
        let id = repo
            .write_blob(data)
            .map_err(|e| GitError::Ref(e.to_string()))?;
        Ok(id.to_hex().to_string())
    }

    /// Reads raw bytes for a Git object ID in-process via `gix`.
    pub fn read_object(root: &Path, oid_hex: &str) -> Result<Vec<u8>, GitError> {
        let repo = Self::open_repo(root)?;
        let oid = ObjectId::from_str(oid_hex)
            .map_err(|_| GitError::InvalidOid(oid_hex.to_string()))?;
        let obj = repo
            .find_object(oid)
            .map_err(|e| GitError::Ref(e.to_string()))?;
        Ok(obj.data.to_vec())
    }

    /// Atomically writes `refs/lattice/<name>` pointing to `oid_hex` using in-process `gix`.
    pub fn write_lattice_ref(
        root: &Path,
        name: &str,
        oid_hex: &str,
        log_message: &str,
    ) -> Result<String, GitError> {
        let repo = Self::open_repo(root)?;
        let full_ref = Self::full_lattice_ref(name)?;
        let oid = ObjectId::from_str(oid_hex)
            .map_err(|_| GitError::InvalidOid(oid_hex.to_string()))?;

        repo.reference(full_ref.clone(), oid, PreviousValue::Any, log_message)
            .map_err(|e| GitError::Ref(e.to_string()))?;
        Ok(full_ref)
    }

    /// Reads `refs/lattice/<name>` and returns its hex OID if present.
    pub fn read_lattice_ref(root: &Path, name: &str) -> Result<Option<String>, GitError> {
        let repo = Self::open_repo(root)?;
        let full_ref = Self::full_lattice_ref(name)?;
        match repo.try_find_reference(full_ref.as_str()) {
            Ok(Some(mut r)) => {
                let id = r
                    .peel_to_id_in_place()
                    .map_err(|e| GitError::Ref(e.to_string()))?;
                Ok(Some(id.to_hex().to_string()))
            }
            Ok(None) => Ok(None),
            Err(e) => Err(GitError::Ref(e.to_string())),
        }
    }

    /// Lists all `refs/lattice/*` references sorted deterministically by name.
    pub fn list_lattice_refs(root: &Path) -> Result<Vec<(String, String)>, GitError> {
        let repo = Self::open_repo(root)?;
        let refs = repo
            .references()
            .map_err(|e| GitError::Ref(e.to_string()))?;
        let iter = refs
            .prefixed("refs/lattice/")
            .map_err(|e| GitError::Ref(e.to_string()))?;

        let mut out = Vec::new();
        for item in iter {
            let Ok(mut r) = item else {
                continue;
            };
            let name = r.name().as_bstr().to_string();
            let short = name
                .strip_prefix("refs/lattice/")
                .unwrap_or(&name)
                .to_string();
            if let Ok(id) = r.peel_to_id_in_place() {
                out.push((short, id.to_hex().to_string()));
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(out)
    }

    fn run_git_cli(root: &Path, args: &[&str], extra_env: Option<(&str, &str)>) -> Result<String, GitError> {
        let mut cmd = Command::new("git");
        cmd.current_dir(root).args(args);
        if let Some((k, v)) = extra_env {
            cmd.env(k, v);
        }
        let output = cmd.output()?;
        if !output.status.success() {
            return Err(GitError::CliFallback(
                String::from_utf8_lossy(&output.stderr).trim().to_string(),
            ));
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }

    /// Optional `git` CLI fallback for pushing `refs/lattice/*` to a remote
    /// (preserves SSH/HTTPS credential helpers, hooks, LFS, and commit signing).
    pub fn push_lattice_refs(root: &Path, remote: &str) -> Result<String, GitError> {
        Self::run_git_cli(
            root,
            &["push", "--no-verify", remote, "+refs/lattice/*:refs/lattice/*"],
            Some(("LATTICE_PUSHING_CONTEXT", "1")),
        )
    }

    /// Commits staged (or all tracked with `all = true`) changes using `git` CLI.
    pub fn commit(root: &Path, message: &str, all: bool) -> Result<String, GitError> {
        let mut args = vec!["commit"];
        if all {
            args.push("-a");
        }
        args.extend(["-m", message]);
        Self::run_git_cli(root, &args, None)
    }

    /// Pushes commits to a remote using `git` CLI.
    pub fn push(
        root: &Path,
        remote: Option<&str>,
        branch: Option<&str>,
    ) -> Result<String, GitError> {
        let mut args = vec!["push"];
        if let Some(r) = remote {
            args.push(r);
            if let Some(b) = branch {
                args.push(b);
            }
        }
        Self::run_git_cli(root, &args, None)
    }

    /// Builds a structured `SemanticPullRequest` brief from a `SemanticDiffReport`.
    pub fn build_semantic_pr(
        title: impl Into<String>,
        workspace_id: impl Into<String>,
        report: &SemanticDiffReport,
    ) -> SemanticPullRequest {
        let title = title.into();
        let workspace_id = workspace_id.into();
        let mut md = format!(
            "## Semantic Summary (`{workspace_id}`)\n\n**Overall SemVer Impact:** `{:?}`\n\n",
            report.overall_semver
        );
        if report.changes.is_empty() {
            md.push_str("_No executable AST logic mutations._\n");
        } else {
            md.push_str("| Change | Symbol | Kind | File | SemVer | Callers |\n");
            md.push_str("|---|---|---|---|---|---|\n");
            for c in &report.changes {
                let tag = match c.change {
                    DiffKind::Added => "Added",
                    DiffKind::Removed => "Removed",
                    DiffKind::ModifiedSignature => "Modified Sig",
                    DiffKind::ModifiedLogic => "Modified Logic",
                    DiffKind::Reformatted => "Reformatted",
                };
                let callers = if c.impacted_callers.is_empty() {
                    "—".to_string()
                } else {
                    c.impacted_callers.join(", ")
                };
                md.push_str(&format!(
                    "| {tag} | `{}` | `{:?}` | `{}` | `{:?}` | {} |\n",
                    c.name, c.kind, c.file_path, c.semver_impact, callers
                ));
            }
        }
        SemanticPullRequest {
            title,
            workspace_id,
            body_markdown: md,
        }
    }
}
