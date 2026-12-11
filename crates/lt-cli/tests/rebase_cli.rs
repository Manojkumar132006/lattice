use std::fs;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn cli_rebase_and_undo_end_to_end() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    let lt_bin = env!("CARGO_BIN_EXE_lt");

    fs::write(
        repo.join("lib.rs"),
        b"pub fn one() -> i32 { 1 }\npub fn two() -> i32 { 2 }\n",
    )
    .unwrap();

    assert!(Command::new(lt_bin)
        .arg("init")
        .current_dir(repo)
        .output()
        .unwrap()
        .status
        .success());

    assert!(Command::new(lt_bin)
        .args(["ws", "create", "a"])
        .current_dir(repo)
        .output()
        .unwrap()
        .status
        .success());
    assert!(Command::new(lt_bin)
        .args(["ws", "create", "b"])
        .current_dir(repo)
        .output()
        .unwrap()
        .status
        .success());

    fs::write(
        repo.join("lib.rs"),
        b"pub fn one() -> i32 { 10 }\npub fn two() -> i32 { 2 }\n",
    )
    .unwrap();
    assert!(Command::new(lt_bin)
        .args(["ws", "snapshot", "a", "-m", "one=10"])
        .current_dir(repo)
        .output()
        .unwrap()
        .status
        .success());

    fs::write(
        repo.join("lib.rs"),
        b"pub fn one() -> i32 { 1 }\npub fn two() -> i32 { 20 }\n",
    )
    .unwrap();
    assert!(Command::new(lt_bin)
        .args(["ws", "snapshot", "b", "-m", "two=20"])
        .current_dir(repo)
        .output()
        .unwrap()
        .status
        .success());

    let rebase_out = Command::new(lt_bin)
        .args(["rebase", "a", "--onto", "b"])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(
        rebase_out.status.success(),
        "lt rebase failed: {}",
        String::from_utf8_lossy(&rebase_out.stderr)
    );

    let undo_out = Command::new(lt_bin)
        .args(["undo", "a"])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(
        undo_out.status.success(),
        "lt undo failed: {}",
        String::from_utf8_lossy(&undo_out.stderr)
    );

    let status_out = Command::new(lt_bin)
        .args(["ws", "status", "a"])
        .current_dir(repo)
        .output()
        .unwrap();
    let status_str = String::from_utf8(status_out.stdout).unwrap();
    assert!(status_str.contains("OperationRestored"));
    assert!(status_str.contains("WorkspaceRebased"));
}
