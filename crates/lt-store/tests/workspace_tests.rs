use lt_core::{OperationKind, TokenNode};
use lt_store::{StoreError, WorkspaceStore};
use std::fs;
use tempfile::tempdir;

#[test]
fn snapshot_directory_ignores_git_lt_target_and_node_modules() {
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
    let tree_hash = store.snapshot_directory(repo).unwrap();
    let node: TokenNode = store.cas().get_json(&tree_hash).unwrap();

    match node {
        TokenNode::Tree { entries } => {
            assert_eq!(entries.len(), 1);
            assert!(entries.contains_key("src/main.rs"));
        }
        other => panic!("expected TokenNode::Tree, got {other:?}"),
    }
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
