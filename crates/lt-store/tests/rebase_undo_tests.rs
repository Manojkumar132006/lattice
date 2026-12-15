use lt_core::OperationKind;
use lt_store::{StoreError, WorkspaceStore};
use std::fs;
use tempfile::tempdir;

#[test]
fn rebase_auto_merges_disjoint_symbols_in_same_file() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(
        repo.join("src/lib.rs"),
        b"pub fn alpha() -> i32 {\n    1\n}\n\npub fn beta() -> i32 {\n    2\n}\n",
    )
    .unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    store.create_workspace(repo, "agent-a", None).unwrap();
    store.create_workspace(repo, "agent-b", None).unwrap();

    // Agent A modifies `alpha`
    fs::write(
        repo.join("src/lib.rs"),
        b"pub fn alpha() -> i32 {\n    10\n}\n\npub fn beta() -> i32 {\n    2\n}\n",
    )
    .unwrap();
    store.record_snapshot(repo, "agent-a", "update alpha").unwrap();

    // Agent B modifies `beta` (from the same base!)
    fs::write(
        repo.join("src/lib.rs"),
        b"pub fn alpha() -> i32 {\n    1\n}\n\npub fn beta() -> i32 {\n    20\n}\n",
    )
    .unwrap();
    let ws_b = store.record_snapshot(repo, "agent-b", "update beta").unwrap();

    // Rebase agent-a onto agent-b -> disjoint symbols auto-merge cleanly!
    let rebased = store.rebase_workspace("agent-a", "agent-b", false).unwrap();
    assert!(rebased.conflicts.is_empty());
    assert_eq!(rebased.base_tree, ws_b.head_tree);

    let files = store.flatten_tree_files(&rebased.head_tree).unwrap();
    let merged_bytes = store.cas().get(&files["src/lib.rs"]).unwrap();
    let merged_text = String::from_utf8(merged_bytes).unwrap();
    assert!(merged_text.contains("10"));
    assert!(merged_text.contains("20"));
}

#[test]
fn rebase_records_first_class_conflicts_and_undo_reverts_cleanly() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    fs::write(repo.join("calc.rs"), b"pub fn calc() -> i32 { 1 }\n").unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    let ws_a0 = store.create_workspace(repo, "agent-a", None).unwrap();
    store.create_workspace(repo, "agent-b", None).unwrap();

    fs::write(repo.join("calc.rs"), b"pub fn calc() -> i32 { 2 }\n").unwrap();
    let ws_a1 = store.record_snapshot(repo, "agent-a", "set 2").unwrap();

    fs::write(repo.join("calc.rs"), b"pub fn calc() -> i32 { 3 }\n").unwrap();
    store.record_snapshot(repo, "agent-b", "set 3").unwrap();

    // Rebase finishes without aborting, recording a first-class SemanticConflict
    let rebased = store.rebase_workspace("agent-a", "agent-b", false).unwrap();
    assert_eq!(rebased.conflicts.len(), 1);
    assert_eq!(rebased.conflicts[0].symbol_name, "calc");

    // Rebasing another workspace onto conflicted `agent-a` is rejected unless forced
    let err = store.rebase_workspace("agent-b", "agent-a", false).unwrap_err();
    assert!(matches!(err, StoreError::TargetHasConflicts(_)));

    // `undo_workspace` reverts `agent-a` back to `ws_a1` and appends OperationRestored
    let undone = store.undo_workspace("agent-a").unwrap();
    assert_eq!(undone.base_tree, ws_a0.base_tree);
    assert_eq!(undone.head_tree, ws_a1.head_tree);
    assert!(undone.conflicts.is_empty());

    let history = store.workspace_history("agent-a").unwrap();
    assert!(matches!(
        history[0].1.kind,
        OperationKind::OperationRestored { .. }
    ));
}

#[test]
fn cross_branch_workspace_merge_resolves_common_base_and_merges_symbols() {
    let dir = tempdir().unwrap();
    let repo = dir.path();

    // Simulate branch `main`
    fs::create_dir_all(repo.join(".git")).unwrap();
    fs::write(repo.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(
        repo.join("service.rs"),
        b"pub fn auth() -> bool { true }\npub fn metrics() -> u64 { 0 }\n",
    )
    .unwrap();

    let store = WorkspaceStore::open(repo.join(".lt")).unwrap();
    let ws_main = store.create_workspace(repo, "main-agent", None).unwrap();
    assert_eq!(ws_main.git_branch.as_deref(), Some("main"));

    // Agent on `main` edits `auth`
    fs::write(
        repo.join("service.rs"),
        b"pub fn auth() -> bool { false }\npub fn metrics() -> u64 { 0 }\n",
    )
    .unwrap();
    store
        .record_snapshot(repo, "main-agent", "disable auth")
        .unwrap();

    // Simulate `git switch feat/metrics` and fork a second workspace from `main`'s base
    fs::write(repo.join(".git/HEAD"), "ref: refs/heads/feat/metrics\n").unwrap();
    fs::write(
        repo.join("service.rs"),
        b"pub fn auth() -> bool { true }\npub fn metrics() -> u64 { 42 }\n",
    )
    .unwrap();
    let ws_feat = store.create_workspace(repo, "feat-agent", None).unwrap();
    assert_eq!(ws_feat.git_branch.as_deref(), Some("feat/metrics"));

    // Merge `feat-agent` into `main-agent` across branches using explicit common base
    let merged = store
        .merge_workspaces("main-agent", "feat-agent", Some(ws_main.base_tree))
        .unwrap();
    assert!(merged.conflicts.is_empty());

    let files = store.flatten_tree_files(&merged.head_tree).unwrap();
    let merged_text = String::from_utf8(store.cas().get(&files["service.rs"]).unwrap()).unwrap();
    assert!(merged_text.contains("false"));
    assert!(merged_text.contains("42"));
}

#[test]
fn workspace_store_diff_workspace_computes_cross_file_blast_radius_and_tree_diff() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(
        root.join("src/math.rs"),
        "pub fn add(a: i32, b: i32) -> i32 { a + b }\n",
    )
    .unwrap();
    fs::write(
        root.join("src/app.rs"),
        "pub fn run() -> i32 { add(1, 2) }\n",
    )
    .unwrap();

    let store = WorkspaceStore::open(root.join(".lt")).unwrap();
    let ws = store.create_workspace(root, "dev", None).unwrap();

    fs::write(
        root.join("src/math.rs"),
        "pub fn add(a: i32, b: i32, c: i32) -> i32 { a + b + c }\n",
    )
    .unwrap();
    let updated = store.record_snapshot(root, "dev", "change sig").unwrap();

    // 1. Structural TokenNode::Tree diff (Ticket #44)
    let tree_diff = store
        .diff_trees(&ws.base_tree, &updated.head_tree)
        .unwrap();
    assert_eq!(tree_diff.upserts.len(), 1);
    assert_eq!(tree_diff.upserts[0].0, "src/math.rs");
    assert!(tree_diff.deletes.is_empty());

    // 2. Workspace-level SemanticDiff + cross-file Blast Radius (Ticket #43)
    let report = store.diff_workspace("dev").unwrap();
    assert_eq!(report.changes.len(), 1);
    assert!(
        report.changes[0]
            .impacted_callers
            .iter()
            .any(|c| c.contains("run")),
        "expected cross-file caller `run`, got {:?}",
        report.changes[0].impacted_callers
    );

    // 3. Cached SymbolIndex queries via WorkspaceStore (Ticket #45)
    let combined = store.search_symbols_combined("add", 10).unwrap();
    assert!(combined.iter().any(|s| s.symbol.name == "add"));
    assert!(!store.all_symbols().unwrap().is_empty());
    assert!(!store.all_edges().unwrap().is_empty());
}
