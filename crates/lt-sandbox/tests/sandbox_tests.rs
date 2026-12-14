use lt_sandbox::{verify_workspace, LocalCowBackend, SandboxBackend};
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

#[test]
fn cow_materialize_clones_warm_caches_with_isolation_and_reports_cow_status() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let lt_dir = root.join(".lt");
    fs::create_dir_all(&lt_dir).unwrap();
    fs::write(root.join("main.rs"), "pub fn hello() {}\n").unwrap();

    // Warm build caches (`target/` and `node_modules/`)
    let target_dir = root.join("target").join("debug");
    fs::create_dir_all(&target_dir).unwrap();
    fs::write(target_dir.join("artifact.rlib"), b"compiled-rlib-bytes").unwrap();

    let nm_dir = root.join("node_modules").join("pkg");
    fs::create_dir_all(&nm_dir).unwrap();
    fs::write(nm_dir.join("index.js"), b"module.exports = 1;").unwrap();

    let store = WorkspaceStore::open(&lt_dir).unwrap();
    let ws = store.create_workspace(root, "agent-cow", Some("agent-cow")).unwrap();

    let backend = LocalCowBackend::new();
    let sandbox_root = lt_dir.join("sandboxes");
    let handle = backend
        .materialize(&store, &ws, root, &sandbox_root)
        .unwrap();

    #[cfg(target_os = "macos")]
    {
        assert!(
            handle.cow_used,
            "expected APFS clonefile CoW on macOS, got fallback: {:?}",
            handle.fallback_warning
        );
        assert!(handle.fallback_warning.is_none());
    }

    // Build caches must be materialized as isolated directories (not symlinks)
    let sb_artifact = handle.root_dir.join("target").join("debug").join("artifact.rlib");
    assert!(sb_artifact.exists());
    assert!(!handle.root_dir.join("target").is_symlink());
    assert!(handle.root_dir.join("node_modules").join("pkg").join("index.js").exists());

    // Mutating sandbox cache must NOT mutate source_root cache
    fs::write(&sb_artifact, b"mutated-in-sandbox").unwrap();
    assert_eq!(
        fs::read(target_dir.join("artifact.rlib")).unwrap(),
        b"compiled-rlib-bytes"
    );

    backend.teardown(handle).unwrap();
}

#[test]
fn cow_fallback_emits_explicit_warning_and_strict_mode_errors() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let lt_dir = root.join(".lt");
    fs::create_dir_all(&lt_dir).unwrap();
    fs::write(root.join("app.rs"), "pub fn run() {}\n").unwrap();
    fs::create_dir_all(root.join("target")).unwrap();
    fs::write(root.join("target").join("cache.bin"), b"cache").unwrap();

    let store = WorkspaceStore::open(&lt_dir).unwrap();
    let ws = store.create_workspace(root, "agent-fb", Some("agent-fb")).unwrap();
    let sandbox_root = lt_dir.join("sandboxes");

    // 1. Simulated CoW-unavailable fallback must surface explicit warning & flag
    let fallback_backend = LocalCowBackend::with_copy_fallback();
    let handle = fallback_backend
        .materialize(&store, &ws, root, &sandbox_root)
        .unwrap();
    assert!(!handle.cow_used);
    let warning = handle
        .fallback_warning
        .as_deref()
        .expect("fallback_warning must be populated when CoW falls back to byte copy");
    assert!(
        warning.contains("fallback") || warning.contains("byte copy"),
        "unexpected warning text: {warning}"
    );
    assert!(handle.root_dir.join("target").join("cache.bin").exists());
    fallback_backend.teardown(handle).unwrap();

    // 2. Strict CoW mode must error instead of silently falling back when CoW is unavailable
    let report = lt_sandbox::clone_dir_cow_with_options(
        &root.join("target"),
        &sandbox_root.join("strict-dst"),
        false,
        true,
    );
    assert!(
        matches!(report, Err(lt_sandbox::SandboxError::CowUnavailable { .. })),
        "expected CowUnavailable error, got: {report:?}"
    );
}
