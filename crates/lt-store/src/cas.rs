use lt_core::ObjectHash;
use serde::{de::DeserializeOwned, Serialize};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;
use thiserror::Error;

/// Errors returned by the content-addressed object store.
#[derive(Debug, Error)]
pub enum StoreError {
    #[error("invalid object hash: {0}")]
    InvalidHash(String),

    #[error("object not found: {0}")]
    NotFound(ObjectHash),

    #[error("corrupted object on disk (expected {expected}, got {actual})")]
    CorruptedObject {
        expected: ObjectHash,
        actual: ObjectHash,
    },

    #[error("invalid workspace id: {0}")]
    InvalidWorkspaceId(String),

    #[error("workspace already exists: {0}")]
    WorkspaceAlreadyExists(String),

    #[error("workspace not found: {0}")]
    WorkspaceNotFound(String),

    #[error("concurrent modification on workspace '{workspace_id}' (expected {expected}, got {actual})")]
    ConcurrentModification {
        workspace_id: String,
        expected: ObjectHash,
        actual: ObjectHash,
    },

    #[error("target workspace '{0}' has unresolved semantic conflicts (pass --force to override)")]
    TargetHasConflicts(String),

    #[error("workspace '{0}' has no previous operation to undo")]
    NothingToUndo(String),

    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),

    #[error("workspace '{0}' is unverified and cannot be promoted to a protected branch (run `lt verify {0}` first)")]
    UnverifiedWorkspace(String),

    #[error("AST error: {0}")]
    Ast(#[from] lt_ast::AstError),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
}

/// Computes the lowercase 64-character SHA-256 hex digest of raw bytes.
pub fn hash_bytes(data: &[u8]) -> ObjectHash {
    let mut hasher = Sha256::new();
    hasher.update(data);
    ObjectHash(hex::encode(hasher.finalize()))
}

/// Content-addressed object store backed by a 2-character fan-out directory
/// layout under `<lt_dir>/objects/ab/cdef...`.
#[derive(Debug, Clone)]
pub struct ObjectStore {
    objects_dir: PathBuf,
}

impl ObjectStore {
    /// Opens or initializes an `ObjectStore` inside `<lt_dir>/objects`.
    pub fn open(lt_dir: impl AsRef<Path>) -> Result<Self, StoreError> {
        let objects_dir = lt_dir.as_ref().join("objects");
        fs::create_dir_all(&objects_dir)?;
        Ok(Self { objects_dir })
    }

    /// Returns the root `objects` directory path.
    pub fn objects_dir(&self) -> &Path {
        &self.objects_dir
    }

    /// Returns the on-disk CAS file path for `hash` without reading its bytes.
    pub fn object_file_path(&self, hash: &ObjectHash) -> Result<PathBuf, StoreError> {
        let (_, file_path) = self.object_path(hash)?;
        Ok(file_path)
    }

    /// Computes the fan-out path (`objects/ab/cdef...`) for a validated hash.
    fn object_path(&self, hash: &ObjectHash) -> Result<(PathBuf, PathBuf), StoreError> {
        if !hash.is_valid() {
            return Err(StoreError::InvalidHash(hash.0.clone()));
        }
        let (prefix, rest) = hash.as_str().split_at(2);
        let fanout_dir = self.objects_dir.join(prefix);
        let file_path = fanout_dir.join(rest);
        Ok((fanout_dir, file_path))
    }

    /// Atomically stores `data` and returns its `ObjectHash`.
    /// Skips writing if an object with the same hash already exists.
    pub fn put(&self, data: &[u8]) -> Result<ObjectHash, StoreError> {
        let hash = hash_bytes(data);
        let (fanout_dir, dest_path) = self.object_path(&hash)?;

        if dest_path.exists() {
            return Ok(hash);
        }

        fs::create_dir_all(&fanout_dir)?;

        // Write to a temporary file inside the same fan-out directory so
        // persist() is an atomic same-filesystem rename.
        let mut temp = NamedTempFile::new_in(&fanout_dir)?;
        temp.write_all(data)?;
        temp.as_file().sync_all()?;

        match temp.persist(&dest_path) {
            Ok(_) => Ok(hash),
            Err(err) if dest_path.exists() => {
                // Another concurrent writer persisted the identical content-addressed object.
                let _ = err.file.close();
                Ok(hash)
            }
            Err(err) => Err(StoreError::Io(err.error)),
        }
    }

    /// Reads the object for `hash` and verifies its SHA-256 integrity on read.
    pub fn get(&self, hash: &ObjectHash) -> Result<Vec<u8>, StoreError> {
        let (_fanout_dir, dest_path) = self.object_path(hash)?;
        let bytes = match fs::read(&dest_path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(StoreError::NotFound(hash.clone()));
            }
            Err(e) => return Err(StoreError::Io(e)),
        };

        let actual = hash_bytes(&bytes);
        if &actual != hash {
            return Err(StoreError::CorruptedObject {
                expected: hash.clone(),
                actual,
            });
        }

        Ok(bytes)
    }

    /// Serializes a value as JSON and stores it in the CAS.
    pub fn put_json<T: Serialize>(&self, value: &T) -> Result<ObjectHash, StoreError> {
        let bytes = serde_json::to_vec(value)?;
        self.put(&bytes)
    }

    /// Retrieves and deserializes a JSON object after verifying its SHA-256 integrity.
    pub fn get_json<T: DeserializeOwned>(&self, hash: &ObjectHash) -> Result<T, StoreError> {
        let bytes = self.get(hash)?;
        Ok(serde_json::from_slice(&bytes)?)
    }
}
