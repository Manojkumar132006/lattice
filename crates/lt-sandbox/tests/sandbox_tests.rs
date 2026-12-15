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

#[test]
fn dir_cow_overlays_dirty_and_deleted_files_with_sibling_and_cache_isolation() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let lt_dir = root.join(".lt");
    fs::create_dir_all(&lt_dir).unwrap();

    fs::create_dir_all(root.join("src")).unwrap();
    fs::write(root.join("src").join("keep.rs"), "pub fn keep() -> i32 { 1 }\n").unwrap();
    fs::write(root.join("src").join("modify.rs"), "pub fn val() -> i32 { 10 }\n").unwrap();
    fs::write(root.join("src").join("obsolete.rs"), "pub fn old() {}\n").unwrap();

    // Warm build cache
    let target_dir = root.join("target").join("debug");
    fs::create_dir_all(&target_dir).unwrap();
    fs::write(target_dir.join("deps.rlib"), b"base-cache-bytes").unwrap();

    let store = WorkspaceStore::open(&lt_dir).unwrap();
    store.create_workspace(root, "agent-1", Some("ws-dirty")).unwrap();
    let ws_clean = store.create_workspace(root, "agent-2", Some("ws-clean")).unwrap();

    // Mutate working tree for ws-dirty: modify 1 file, add 1 nested file, delete 1 file
    fs::write(root.join("src").join("modify.rs"), "pub fn val() -> i32 { 99 }\n").unwrap();
    fs::create_dir_all(root.join("src").join("extra")).unwrap();
    fs::write(
        root.join("src").join("extra").join("added.rs"),
        "pub fn added() -> bool { true }\n",
    )
    .unwrap();
    fs::remove_file(root.join("src").join("obsolete.rs")).unwrap();

    let ws_dirty = store
        .record_snapshot(root, "ws-dirty", "modify, add, delete")
        .unwrap();

    let backend = LocalCowBackend::new();
    let sandbox_root = lt_dir.join("sandboxes");

    let h_dirty = backend
        .materialize(&store, &ws_dirty, root, &sandbox_root)
        .unwrap();
    let h_clean = backend
        .materialize(&store, &ws_clean, root, &sandbox_root)
        .unwrap();

    #[cfg(target_os = "macos")]
    {
        assert!(h_dirty.cow_used, "expected CoW on macOS: {:?}", h_dirty.fallback_warning);
        assert!(h_clean.cow_used, "expected CoW on macOS: {:?}", h_clean.fallback_warning);
        assert!(h_dirty.fallback_warning.is_none());
        assert!(h_clean.fallback_warning.is_none());
    }

    // Dirty sandbox sees modified, added, kept, and does NOT see deleted file
    assert_eq!(
        fs::read_to_string(h_dirty.root_dir.join("src").join("modify.rs")).unwrap(),
        "pub fn val() -> i32 { 99 }\n"
    );
    assert_eq!(
        fs::read_to_string(h_dirty.root_dir.join("src").join("keep.rs")).unwrap(),
        "pub fn keep() -> i32 { 1 }\n"
    );
    assert_eq!(
        fs::read_to_string(h_dirty.root_dir.join("src").join("extra").join("added.rs")).unwrap(),
        "pub fn added() -> bool { true }\n"
    );
    assert!(!h_dirty.root_dir.join("src").join("obsolete.rs").exists());

    // Sibling clean sandbox sees base state (no leaked edits or deletions)
    assert_eq!(
        fs::read_to_string(h_clean.root_dir.join("src").join("modify.rs")).unwrap(),
        "pub fn val() -> i32 { 10 }\n"
    );
    assert!(h_clean.root_dir.join("src").join("obsolete.rs").exists());
    assert!(!h_clean.root_dir.join("src").join("extra").join("added.rs").exists());

    // Warm cache isolation across dirty sandbox, clean sibling, and source_root
    let dirty_cache = h_dirty.root_dir.join("target").join("debug").join("deps.rlib");
    let clean_cache = h_clean.root_dir.join("target").join("debug").join("deps.rlib");
    assert_eq!(fs::read(&dirty_cache).unwrap(), b"base-cache-bytes");
    assert_eq!(fs::read(&clean_cache).unwrap(), b"base-cache-bytes");

    fs::write(&dirty_cache, b"dirty-mutated-cache").unwrap();
    assert_eq!(fs::read(&clean_cache).unwrap(), b"base-cache-bytes");
    assert_eq!(fs::read(target_dir.join("deps.rlib")).unwrap(), b"base-cache-bytes");

    backend.teardown(h_dirty).unwrap();
    backend.teardown(h_clean).unwrap();
    assert_eq!(fs::read_dir(&sandbox_root).unwrap().count(), 0);
}

#[test]
fn dir_cow_overlay_preserves_fallback_warning_and_strict_mode() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let lt_dir = root.join(".lt");
    fs::create_dir_all(&lt_dir).unwrap();
    fs::write(root.join("a.txt"), "v1\n").unwrap();
    fs::write(root.join("gone.txt"), "bye\n").unwrap();
    fs::create_dir_all(root.join("node_modules").join("dep")).unwrap();
    fs::write(root.join("node_modules").join("dep").join("index.js"), "1").unwrap();

    let store = WorkspaceStore::open(&lt_dir).unwrap();
    store.create_workspace(root, "agent-fb", Some("ws-fb")).unwrap();
    fs::write(root.join("a.txt"), "v2\n").unwrap();
    fs::remove_file(root.join("gone.txt")).unwrap();
    let ws_dirty = store.record_snapshot(root, "ws-fb", "edit and delete").unwrap();

    let sandbox_root = lt_dir.join("sandboxes");
    let fallback_backend = LocalCowBackend::with_copy_fallback();
    let handle = fallback_backend
        .materialize(&store, &ws_dirty, root, &sandbox_root)
        .unwrap();

    assert!(!handle.cow_used);
    assert!(handle.fallback_warning.is_some());
    assert_eq!(
        fs::read_to_string(handle.root_dir.join("a.txt")).unwrap(),
        "v2\n"
    );
    assert!(!handle.root_dir.join("gone.txt").exists());
    assert!(handle
        .root_dir
        .join("node_modules")
        .join("dep")
        .join("index.js")
        .exists());

    fallback_backend.teardown(handle).unwrap();
    assert_eq!(fs::read_dir(&sandbox_root).unwrap().count(), 0);
}

#[test]
fn oci_sandbox_uses_injected_command_runner_without_docker_daemon() {
    use lt_sandbox::{CommandOutput, CommandRunner, OciSandboxBackend, SandboxError};
    use std::sync::{Arc, Mutex};

    struct FakeRunner {
        docker_available: bool,
        exit_code: i32,
        calls: Mutex<Vec<(String, Vec<String>)>>,
    }

    impl CommandRunner for FakeRunner {
        fn run(
            &self,
            program: &str,
            args: &[&str],
            _current_dir: Option<&std::path::Path>,
        ) -> Result<CommandOutput, SandboxError> {
            self.calls.lock().unwrap().push((
                program.to_string(),
                args.iter().map(|s| s.to_string()).collect(),
            ));
            if args == ["--version"] && !self.docker_available {
                return Ok(CommandOutput {
                    exit_code: 127,
                    stdout: String::new(),
                    stderr: "docker not found".to_string(),
                });
            }
            Ok(CommandOutput {
                exit_code: self.exit_code,
                stdout: "ok".to_string(),
                stderr: String::new(),
            })
        }
    }

    let dir = tempdir().unwrap();
    let root = dir.path();
    let lt_dir = root.join(".lt");
    fs::create_dir_all(&lt_dir).unwrap();
    fs::write(root.join("app.txt"), "hi\n").unwrap();

    let store = WorkspaceStore::open(&lt_dir).unwrap();
    let ws = store.create_workspace(root, "oci-ws", None).unwrap();
    let sandbox_root = lt_dir.join("sandboxes");

    // 1. Unavailable Docker daemon returns BackendUnavailable cleanly
    let unavailable = Arc::new(FakeRunner {
        docker_available: false,
        exit_code: 0,
        calls: Mutex::new(Vec::new()),
    });
    let oci_off = OciSandboxBackend::with_runner("rust:1.85", unavailable);
    let handle1 = oci_off.materialize(&store, &ws, root, &sandbox_root).unwrap();
    let err = oci_off.exec(&handle1, "cargo test").unwrap_err();
    assert!(matches!(err, SandboxError::BackendUnavailable("oci-container")));
    oci_off.teardown(handle1).unwrap();

    // 2. Available Docker runner forwards expected `docker run` arguments and exit code
    let runner = Arc::new(FakeRunner {
        docker_available: true,
        exit_code: 0,
        calls: Mutex::new(Vec::new()),
    });
    let oci_on = OciSandboxBackend::with_runner("rust:1.85", runner.clone());
    let handle2 = oci_on.materialize(&store, &ws, root, &sandbox_root).unwrap();
    let res = oci_on.exec(&handle2, "cargo test").unwrap();
    assert!(res.passed);
    oci_on.teardown(handle2).unwrap();

    let calls = runner.calls.lock().unwrap();
    assert_eq!(calls.len(), 2);
    assert_eq!(calls[1].0, "docker");
    assert!(calls[1].1.contains(&"rust:1.85".to_string()));
    assert!(calls[1].1.contains(&"cargo test".to_string()));
}
