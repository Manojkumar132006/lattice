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

    /// Serializes a value as canonical JSON and stores it in the CAS.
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

#[cfg(test)]
mod tests {
    use super::*;
    use lt_core::{AstLogicHash, TokenNode};
    use std::collections::BTreeMap;
    use tempfile::tempdir;

    #[test]
    fn hash_bytes_matches_standard_sha256() {
        assert_eq!(
            hash_bytes(b"").as_str(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hash_bytes(b"hello\n").as_str(),
            "5891b5b522d5df086d0ff0b110fbd9d21bb4fc7163af34d08286a2e846f6be03"
        );
    }

    #[test]
    fn put_and_get_roundtrip_with_fanout_layout() {
        let dir = tempdir().unwrap();
        let store = ObjectStore::open(dir.path()).unwrap();

        let payload = b"fn main() { println!(\"lattice\"); }";
        let hash = store.put(payload).unwrap();

        let (prefix, rest) = hash.as_str().split_at(2);
        let expected_path = dir.path().join("objects").join(prefix).join(rest);
        assert!(expected_path.exists(), "expected fan-out object file");

        let loaded = store.get(&hash).unwrap();
        assert_eq!(loaded, payload);
    }

    #[test]
    fn put_is_idempotent() {
        let dir = tempdir().unwrap();
        let store = ObjectStore::open(dir.path()).unwrap();

        let h1 = store.put(b"deterministic content").unwrap();
        let h2 = store.put(b"deterministic content").unwrap();
        assert_eq!(h1, h2);
    }

    #[test]
    fn get_detects_bit_rot_corruption() {
        let dir = tempdir().unwrap();
        let store = ObjectStore::open(dir.path()).unwrap();

        let hash = store.put(b"integrity protected payload").unwrap();
        let (prefix, rest) = hash.as_str().split_at(2);
        let obj_path = dir.path().join("objects").join(prefix).join(rest);

        fs::write(&obj_path, b"tampered payload").unwrap();

        let err = store.get(&hash).unwrap_err();
        assert!(matches!(err, StoreError::CorruptedObject { .. }));
    }

    #[test]
    fn rejects_invalid_hashes_and_missing_objects() {
        let dir = tempdir().unwrap();
        let store = ObjectStore::open(dir.path()).unwrap();

        assert!(matches!(
            store.get(&ObjectHash("not-a-hash".to_string())),
            Err(StoreError::InvalidHash(_))
        ));

        let missing = hash_bytes(b"never stored");
        assert!(matches!(store.get(&missing), Err(StoreError::NotFound(_))));
    }

    #[test]
    fn token_tree_merkle_node_roundtrip() {
        let dir = tempdir().unwrap();
        let store = ObjectStore::open(dir.path()).unwrap();

        let blob_hash = store.put(b"pub fn add(a: i32, b: i32) -> i32 { a + b }").unwrap();

        let mut sym_map = BTreeMap::new();
        sym_map.insert(
            "src/lib.rs::add".to_string(),
            AstLogicHash::new("abc123"),
        );
        let sym_tree = TokenNode::SymbolTree {
            file_path: "src/lib.rs".to_string(),
            symbols: sym_map,
        };
        let sym_tree_hash = store.put_json(&sym_tree).unwrap();

        let mut root_entries = BTreeMap::new();
        root_entries.insert("src/lib.rs.blob".to_string(), blob_hash);
        root_entries.insert("src/lib.rs.symbols".to_string(), sym_tree_hash);

        let root_tree = TokenNode::Tree {
            entries: root_entries,
        };
        let root_hash = store.put_json(&root_tree).unwrap();

        let loaded: TokenNode = store.get_json(&root_hash).unwrap();
        assert_eq!(loaded, root_tree);
    }
}
