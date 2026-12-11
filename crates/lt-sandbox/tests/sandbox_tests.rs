use lt_sandbox::{verify_workspace, LocalCowBackend};
use lt_store::{StoreError, WorkspaceStore};
use std::fs;
use tempfile::tempdir;

#[test]
fn sandbox_isolates_edits_tears_down_and_gates_promotion() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let lt_dir = root.join(".lt");
    fs::create_dir_all(&lt_dir).unwrap();
    fs::write(root.join("app.txt"), "v1\n").unwrap();

    let store = WorkspaceStore::open(&lt_dir).unwrap();
    store.create_workspace(root, "main", Some("main")).unwrap();
    store.create_workspace(root, "agent-a", Some("agent-a")).unwrap();

    // Speculative edit on agent-a
    fs::write(root.join("app.txt"), "v2\n").unwrap();
    store
        .record_snapshot(root, "agent-a", "speculative edit")
        .unwrap();

    // 1. Unverified workspace MUST be blocked from promoting to protected `main`
    let err = store
        .promote_workspace("agent-a", "main", &[])
        .unwrap_err();
    assert!(matches!(err, StoreError::UnverifiedWorkspace(_)));

    // 2. Failing verification keeps `verified = false` and still blocks promotion
    let backend = LocalCowBackend::new();
    let (fail_gate, _) =
        verify_workspace(&store, &backend, root, "agent-a", "false").unwrap();
    assert!(!fail_gate.passed);
    assert!(!store.get_workspace("agent-a").unwrap().verified);
    let err2 = store
        .promote_workspace("agent-a", "main", &[])
        .unwrap_err();
    assert!(matches!(err2, StoreError::UnverifiedWorkspace(_)));

    // 3. Passing verification in isolated sandbox (can mutate files inside sandbox without touching host)
    let (pass_gate, res) = verify_workspace(
        &store,
        &backend,
        root,
        "agent-a",
        "grep -q v2 app.txt && echo dirty > /dev/null && touch sandbox_only.txt",
    )
    .unwrap();
    assert!(res.passed);
    assert!(pass_gate.passed);
    assert!(pass_gate.attestation_hash.is_valid());

    // Host working tree must not contain `sandbox_only.txt`, and `.lt/sandboxes` must be empty
    assert!(!root.join("sandbox_only.txt").exists());
    let sandboxes_left = fs::read_dir(lt_dir.join("sandboxes"))
        .unwrap()
        .count();
    assert_eq!(sandboxes_left, 0);

    // 4. Verified workspace can now promote to `main`
    let promoted = store.promote_workspace("agent-a", "main", &[]).unwrap();
    let agent_ws = store.get_workspace("agent-a").unwrap();
    assert_eq!(promoted.head_tree, agent_ws.head_tree);
}
