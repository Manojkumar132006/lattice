use lt_core::{OperationKind, TokenNode};
use lt_store::{StoreError, WorkspaceStore};
use std::fs;
use tempfile::tempdir;

#[test]
fn snapshot_directory_builds_hierarchical_tree_and_ignores_build_dirs() {
    let dir = tempdir().unwrap();
    let repo = dir.path();

    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(repo.join("src/main.rs"), b"fn main() {}\n").unwrap();

    // Ignored directories should never be hashed into TokenNode::Tree
    fs::create_dir_all(repo.join(".git/objects")).unwrap();
    fs::write(repo.join(".git/HEAD"), b"ref: refs/heads/main\n").unwrap();
    fs::create_dir_all(repo.join("target/debug")).unwrap();
    fs::write(repo.join("target/debug/app"), b"binary").unwrap();
    fs::create_dir_all(repo.join("node_modules/pkg")).unwrap();
    fs::write(repo.join("node_modules/pkg/index.js"), b"module.exports = {}").unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    let root_hash = store.snapshot_directory(repo).unwrap();
    let root_node: TokenNode = store.cas().get_json(&root_hash).unwrap();

    let src_hash = match root_node {
        TokenNode::Tree { entries } => {
            assert_eq!(entries.len(), 1);
            entries.get("src").expect("expected 'src' subtree").clone()
        }
        other => panic!("expected TokenNode::Tree, got {other:?}"),
    };

    let src_node: TokenNode = store.cas().get_json(&src_hash).unwrap();
    match src_node {
        TokenNode::Tree { entries } => {
            assert_eq!(entries.len(), 1);
            assert!(entries.contains_key("main.rs"));
        }
        other => panic!("expected TokenNode::Tree for src, got {other:?}"),
    }
}

#[test]
fn hierarchical_tree_shares_unchanged_subtrees_and_populates_stat_cache() {
    let dir = tempdir().unwrap();
    let repo = dir.path();

    fs::create_dir_all(repo.join("dir_a")).unwrap();
    fs::create_dir_all(repo.join("dir_b")).unwrap();
    fs::write(repo.join("dir_a/a.rs"), b"pub fn a() {}\n").unwrap();
    fs::write(repo.join("dir_b/b.rs"), b"pub fn b() {}\n").unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    let root1 = store.snapshot_directory(repo).unwrap();
    assert!(repo.join(".lt/stat_cache.bin").exists());

    let tree1: TokenNode = store.cas().get_json(&root1).unwrap();
    let (a1, b1) = match tree1 {
        TokenNode::Tree { entries } => (entries["dir_a"].clone(), entries["dir_b"].clone()),
        _ => panic!("expected root Tree"),
    };

    // Mutate only dir_a/a.rs; dir_b must retain the exact same subtree ObjectHash
    fs::write(repo.join("dir_a/a.rs"), b"pub fn a_v2() {}\n").unwrap();
    let root2 = store.snapshot_directory(repo).unwrap();
    assert_ne!(root1, root2);

    let tree2: TokenNode = store.cas().get_json(&root2).unwrap();
    let (a2, b2) = match tree2 {
        TokenNode::Tree { entries } => (entries["dir_a"].clone(), entries["dir_b"].clone()),
        _ => panic!("expected root Tree"),
    };

    assert_ne!(a1, a2);
    assert_eq!(b1, b2, "unchanged subtree must keep identical ObjectHash");
}

#[test]
fn create_workspace_auto_suffixes_and_supports_custom_names() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    fs::write(repo.join("lib.rs"), b"pub fn one() {}\n").unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();

    let ws1 = store.create_workspace(repo, "claude", None).unwrap();
    assert_eq!(ws1.workspace_id, "claude");
    assert!(!ws1.verified);

    let ws2 = store.create_workspace(repo, "claude", None).unwrap();
    assert_eq!(ws2.workspace_id, "claude-2");
    assert_eq!(ws1.base_tree, ws2.base_tree);

    let ws_custom = store
        .create_workspace(repo, "claude", Some("auth-fix"))
        .unwrap();
    assert_eq!(ws_custom.workspace_id, "auth-fix");

    let dup = store.create_workspace(repo, "claude", Some("auth-fix"));
    assert!(matches!(dup, Err(StoreError::WorkspaceAlreadyExists(_))));

    let listed = store.list_workspaces().unwrap();
    let ids: Vec<_> = listed.iter().map(|w| w.workspace_id.as_str()).collect();
    assert_eq!(ids, vec!["auth-fix", "claude", "claude-2"]);
}

#[test]
fn record_snapshot_chains_operations_and_isolates_concurrent_agents() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    fs::write(repo.join("app.rs"), b"pub fn v1() {}\n").unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    let ws_a = store.create_workspace(repo, "agent-a", None).unwrap();
    let ws_b = store.create_workspace(repo, "agent-b", None).unwrap();

    // Modify file and snapshot only agent-a
    fs::write(repo.join("app.rs"), b"pub fn v2() {}\n").unwrap();
    let ws_a2 = store
        .record_snapshot(repo, &ws_a.workspace_id, "upgrade to v2")
        .unwrap();

    assert_ne!(ws_a2.head_tree, ws_a.base_tree);
    assert_ne!(ws_a2.head_op, ws_a.head_op);

    // agent-b's workspace remains pinned to the original base_tree and op
    let ws_b_reload = store.get_workspace("agent-b").unwrap();
    assert_eq!(ws_b_reload.head_tree, ws_b.base_tree);
    assert_eq!(ws_b_reload.head_op, ws_b.head_op);

    let history = store.workspace_history("agent-a").unwrap();
    assert_eq!(history.len(), 2);
    assert!(matches!(
        history[0].1.kind,
        OperationKind::SnapshotRecorded { .. }
    ));
    assert!(matches!(
        history[1].1.kind,
        OperationKind::WorkspaceCreated { .. }
    ));
    assert_eq!(history[0].1.prev_op.as_ref(), Some(&history[1].0));
    assert_eq!(history[1].1.prev_op, None);
}

#[test]
fn optimistic_cas_rejects_stale_head_op_to_prevent_lost_updates() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    fs::write(repo.join("app.rs"), b"pub fn v1() {}\n").unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    let ws = store.create_workspace(repo, "agent-1", None).unwrap();
    let stale_op = ws.head_op.clone();

    fs::write(repo.join("app.rs"), b"pub fn v2() {}\n").unwrap();
    store
        .record_snapshot_if_match(repo, "agent-1", &stale_op, "first writer")
        .unwrap();

    // Second writer still holding `stale_op` must be rejected with ConcurrentModification
    fs::write(repo.join("app.rs"), b"pub fn v3() {}\n").unwrap();
    let err = store
        .record_snapshot_if_match(repo, "agent-1", &stale_op, "stale writer")
        .unwrap_err();
    assert!(matches!(err, StoreError::ConcurrentModification { .. }));
}

#[test]
fn parallel_record_snapshot_calls_retry_cleanly_with_zero_lost_updates() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    fs::write(repo.join("seed.rs"), b"pub fn seed() {}\n").unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.create_workspace(repo, "shared-ws", None).unwrap();

    let thread_count = 8usize;
    std::thread::scope(|s| {
        for idx in 0..thread_count {
            let store_ref = &store;
            s.spawn(move || {
                let file_name = format!("worker_{idx}.rs");
                fs::write(repo.join(file_name), format!("pub fn w{idx}() {{}}\n")).unwrap();
                store_ref
                    .record_snapshot(repo, "shared-ws", &format!("worker-{idx}"))
                    .expect("optimistic CAS retry must succeed");
            });
        }
    });

    let history = store.workspace_history("shared-ws").unwrap();
    assert_eq!(
        history.len(),
        1 + thread_count,
        "expected 1 WorkspaceCreated + {thread_count} SnapshotRecorded with zero lost updates"
    );
}

#[test]
fn noop_snapshot_skips_rewriting_stat_cache_bin() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(repo.join("src/lib.rs"), b"pub fn hello() -> i32 { 1 }\n").unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    let root1 = store.snapshot_directory(repo).unwrap();

    let cache_path = repo.join(".lt/stat_cache.bin");
    assert!(cache_path.exists());
    let mtime_before = fs::metadata(&cache_path).unwrap().modified().unwrap();

    // Sleep briefly so any disk rewrite advances the filesystem mtime.
    std::thread::sleep(std::time::Duration::from_millis(20));

    // No-op snapshot must not rewrite stat_cache.bin.
    let root2 = store.snapshot_directory(repo).unwrap();
    assert_eq!(root1, root2);
    let mtime_after_noop = fs::metadata(&cache_path).unwrap().modified().unwrap();
    assert_eq!(
        mtime_before, mtime_after_noop,
        "stat_cache.bin must not be rewritten when 0 entries changed"
    );

    // Modifying a file must update stat_cache.bin.
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(repo.join("src/lib.rs"), b"pub fn hello() -> i32 { 2 }\n").unwrap();
    let root3 = store.snapshot_directory(repo).unwrap();
    assert_ne!(root1, root3);
    let mtime_after_edit = fs::metadata(&cache_path).unwrap().modified().unwrap();
    assert!(
        mtime_after_edit > mtime_before,
        "stat_cache.bin must be rewritten when a file changes"
    );
}
