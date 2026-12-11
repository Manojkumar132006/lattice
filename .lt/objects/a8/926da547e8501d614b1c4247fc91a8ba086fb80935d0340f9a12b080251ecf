use std::fs;
use std::process::Command;

#[test]
fn cli_verify_and_promote_gate_work_end_to_end() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("hello.txt"), "hello world\n").unwrap();

    let bin = env!("CARGO_BIN_EXE_lt");

    // Init + create protected `main` and agent `feat`
    assert!(Command::new(bin)
        .current_dir(root)
        .arg("init")
        .status()
        .unwrap()
        .success());
    assert!(Command::new(bin)
        .current_dir(root)
        .args(["ws", "create", "main", "--name", "main"])
        .status()
        .unwrap()
        .success());
    assert!(Command::new(bin)
        .current_dir(root)
        .args(["ws", "create", "feat", "--name", "feat"])
        .status()
        .unwrap()
        .success());

    // Edit and snapshot on `feat`
    fs::write(root.join("hello.txt"), "hello lattice\n").unwrap();
    assert!(Command::new(bin)
        .current_dir(root)
        .args(["ws", "snapshot", "feat", "-m", "update greeting"])
        .status()
        .unwrap()
        .success());

    // Unverified promote to `main` MUST fail
    let blocked = Command::new(bin)
        .current_dir(root)
        .args(["ws", "promote", "feat", "--to", "main"])
        .output()
        .unwrap();
    assert!(!blocked.status.success());
    assert!(String::from_utf8_lossy(&blocked.stderr).contains("unverified"));

    // Verify `feat` inside isolated sandbox
    let verified = Command::new(bin)
        .current_dir(root)
        .args(["verify", "feat", "--cmd", "grep -q lattice hello.txt"])
        .output()
        .unwrap();
    assert!(
        verified.status.success(),
        "lt verify failed: {}",
        String::from_utf8_lossy(&verified.stderr)
    );
    assert!(String::from_utf8_lossy(&verified.stdout).contains("PromotionGate PASSED"));

    // Verified promote to `main` now succeeds
    let promoted = Command::new(bin)
        .current_dir(root)
        .args(["ws", "promote", "feat", "--to", "main"])
        .output()
        .unwrap();
    assert!(
        promoted.status.success(),
        "lt ws promote failed: {}",
        String::from_utf8_lossy(&promoted.stderr)
    );
}
