use lt_core::{AstLogicHash, ObjectHash, TokenNode};
use lt_store::{hash_bytes, ObjectStore, StoreError};
use std::collections::BTreeMap;
use std::fs;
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

    let blob_hash = store
        .put(b"pub fn add(a: i32, b: i32) -> i32 { a + b }")
        .unwrap();

    let mut sym_map = BTreeMap::new();
    sym_map.insert("src/lib.rs::add".to_string(), AstLogicHash::new("abc123"));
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
