use crate::cas::{ObjectStore, StoreError};
use lt_core::{AgentWorkspace, ObjectHash, Operation, OperationKind, TokenNode};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tempfile::NamedTempFile;

const IGNORED_DIRS: &[&str] = &[".git", ".lt", "target", "node_modules"];

/// Manages isolated `AgentWorkspace` pointer files under `.lt/workspaces/`
/// and CAS-chained `Operation` objects inside `ObjectStore`.
#[derive(Debug, Clone)]
pub struct WorkspaceStore {
    cas: ObjectStore,
    workspaces_dir: PathBuf,
}

impl WorkspaceStore {
    /// Opens or initializes workspace storage inside `<lt_dir>/workspaces`.
    pub fn open(lt_dir: impl AsRef<Path>) -> Result<Self, StoreError> {
        let lt_root = lt_dir.as_ref();
        let cas = ObjectStore::open(lt_root)?;
        let workspaces_dir = lt_root.join("workspaces");
        fs::create_dir_all(&workspaces_dir)?;
        Ok(Self {
            cas,
            workspaces_dir,
        })
    }

    pub fn cas(&self) -> &ObjectStore {
        &self.cas
    }

    fn validate_id(id: &str) -> Result<(), StoreError> {
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_'))
        {
            return Err(StoreError::InvalidWorkspaceId(id.to_string()));
        }
        Ok(())
    }

    fn workspace_path(&self, workspace_id: &str) -> Result<PathBuf, StoreError> {
        Self::validate_id(workspace_id)?;
        Ok(self.workspaces_dir.join(format!("{workspace_id}.json")))
    }

    fn write_workspace_atomic(&self, ws: &AgentWorkspace) -> Result<(), StoreError> {
        let dest = self.workspace_path(&ws.workspace_id)?;
        let bytes = serde_json::to_vec_pretty(ws)?;
        let mut temp = NamedTempFile::new_in(&self.workspaces_dir)?;
        temp.write_all(&bytes)?;
        temp.as_file().sync_all()?;
        temp.persist(&dest).map_err(|e| StoreError::Io(e.error))?;
        Ok(())
    }

    fn now_secs() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    /// Recursively snapshots `repo_root` into content-addressed blobs and
    /// stores a deterministic `TokenNode::Tree` root in `ObjectStore`.
    pub fn snapshot_directory(&self, repo_root: &Path) -> Result<ObjectHash, StoreError> {
        let mut entries = BTreeMap::new();
        self.collect_dir_entries(repo_root, repo_root, &mut entries)?;
        let tree = TokenNode::Tree { entries };
        self.cas.put_json(&tree)
    }

    fn collect_dir_entries(
        &self,
        root: &Path,
        current: &Path,
        entries: &mut BTreeMap<String, ObjectHash>,
    ) -> Result<(), StoreError> {
        for entry in fs::read_dir(current)? {
            let entry = entry?;
            let path = entry.path();
            let file_name = entry.file_name();
            let name_str = file_name.to_string_lossy();
            let file_type = entry.file_type()?;

            if file_type.is_dir() {
                if IGNORED_DIRS.contains(&name_str.as_ref()) {
                    continue;
                }
                self.collect_dir_entries(root, &path, entries)?;
            } else if file_type.is_file() {
                let rel = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let bytes = fs::read(&path)?;
                let blob_hash = self.cas.put(&bytes)?;
                entries.insert(rel, blob_hash);
            }
        }
        Ok(())
    }

    /// Creates a new isolated `AgentWorkspace` pinned to a snapshot of `repo_root`.
    /// If `custom_name` is `None`, defaults to `agent_id` or auto-suffixes (`<agent_id>-2`, ...).
    pub fn create_workspace(
        &self,
        repo_root: &Path,
        agent_id: &str,
        custom_name: Option<&str>,
    ) -> Result<AgentWorkspace, StoreError> {
        Self::validate_id(agent_id)?;

        let workspace_id = match custom_name {
            Some(name) => {
                let path = self.workspace_path(name)?;
                if path.exists() {
                    return Err(StoreError::WorkspaceAlreadyExists(name.to_string()));
                }
                name.to_string()
            }
            None => {
                let base_path = self.workspace_path(agent_id)?;
                if !base_path.exists() {
                    agent_id.to_string()
                } else {
                    let mut n = 2usize;
                    loop {
                        let candidate = format!("{agent_id}-{n}");
                        if !self.workspace_path(&candidate)?.exists() {
                            break candidate;
                        }
                        n += 1;
                    }
                }
            }
        };

        let base_tree = self.snapshot_directory(repo_root)?;
        let op = Operation {
            prev_op: None,
            timestamp_secs: Self::now_secs(),
            actor: agent_id.to_string(),
            kind: OperationKind::WorkspaceCreated {
                workspace_id: workspace_id.clone(),
                agent_id: agent_id.to_string(),
                base_tree: base_tree.clone(),
            },
        };
        let head_op = self.cas.put_json(&op)?;

        let ws = AgentWorkspace {
            workspace_id,
            agent_id: agent_id.to_string(),
            base_tree: base_tree.clone(),
            head_tree: base_tree,
            head_op,
            verified: false,
        };
        self.write_workspace_atomic(&ws)?;
        Ok(ws)
    }

    /// Snapshots `repo_root` and appends a `SnapshotRecorded` operation to `workspace_id`.
    pub fn record_snapshot(
        &self,
        repo_root: &Path,
        workspace_id: &str,
        message: &str,
    ) -> Result<AgentWorkspace, StoreError> {
        let mut ws = self.get_workspace(workspace_id)?;
        let tree_hash = self.snapshot_directory(repo_root)?;

        let op = Operation {
            prev_op: Some(ws.head_op.clone()),
            timestamp_secs: Self::now_secs(),
            actor: ws.agent_id.clone(),
            kind: OperationKind::SnapshotRecorded {
                workspace_id: ws.workspace_id.clone(),
                tree_hash: tree_hash.clone(),
                message: message.to_string(),
            },
        };
        let new_op = self.cas.put_json(&op)?;

        ws.head_tree = tree_hash;
        ws.head_op = new_op;
        ws.verified = false;
        self.write_workspace_atomic(&ws)?;
        Ok(ws)
    }

    /// Loads a single `AgentWorkspace` by ID.
    pub fn get_workspace(&self, workspace_id: &str) -> Result<AgentWorkspace, StoreError> {
        let path = self.workspace_path(workspace_id)?;
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(StoreError::WorkspaceNotFound(workspace_id.to_string()));
            }
            Err(e) => return Err(StoreError::Io(e)),
        };
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// Lists all active workspaces sorted by `workspace_id`.
    pub fn list_workspaces(&self) -> Result<Vec<AgentWorkspace>, StoreError> {
        let mut result = Vec::new();
        for entry in fs::read_dir(&self.workspaces_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("json") {
                let bytes = fs::read(&path)?;
                let ws: AgentWorkspace = serde_json::from_slice(&bytes)?;
                result.push(ws);
            }
        }
        result.sort_by(|a, b| a.workspace_id.cmp(&b.workspace_id));
        Ok(result)
    }

    /// Walks the CAS-chained `Operation` log from newest to oldest for `workspace_id`.
    pub fn workspace_history(
        &self,
        workspace_id: &str,
    ) -> Result<Vec<(ObjectHash, Operation)>, StoreError> {
        let ws = self.get_workspace(workspace_id)?;
        let mut history = Vec::new();
        let mut cursor = Some(ws.head_op);

        while let Some(op_hash) = cursor {
            let op: Operation = self.cas.get_json(&op_hash)?;
            cursor = op.prev_op.clone();
            history.push((op_hash, op));
        }
        Ok(history)
    }
}
