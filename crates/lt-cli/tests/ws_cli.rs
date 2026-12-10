use std::fs;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn cli_ws_lifecycle_without_touching_git_head() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    let lt_bin = env!("CARGO_BIN_EXE_lt");

    // Simulate a co-located .git repository
    fs::create_dir_all(repo.join(".git")).unwrap();
    let git_head_before = "ref: refs/heads/main\n";
    fs::write(repo.join(".git/HEAD"), git_head_before).unwrap();
    fs::write(repo.join("main.rs"), b"fn main() {}\n").unwrap();

    assert!(Command::new(lt_bin)
        .arg("init")
        .current_dir(repo)
        .output()
        .unwrap()
        .status
        .success());

    let create_out = Command::new(lt_bin)
        .args(["ws", "create", "agent-1"])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(
        create_out.status.success(),
        "lt ws create failed: {}",
        String::from_utf8_lossy(&create_out.stderr)
    );

    fs::write(repo.join("main.rs"), b"fn main() { println!(\"v2\"); }\n").unwrap();
    let snap_out = Command::new(lt_bin)
        .args(["ws", "snapshot", "agent-1", "-m", "print v2"])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(
        snap_out.status.success(),
        "lt ws snapshot failed: {}",
        String::from_utf8_lossy(&snap_out.stderr)
    );

    let list_out = Command::new(lt_bin)
        .args(["ws", "list"])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(list_out.status.success());
    let list_str = String::from_utf8(list_out.stdout).unwrap();
    assert!(list_str.contains("agent-1"));

    let status_out = Command::new(lt_bin)
        .args(["ws", "status", "agent-1"])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(status_out.status.success());
    let status_str = String::from_utf8(status_out.stdout).unwrap();
    assert!(status_str.contains("Operation Log (2 entries)"));
    assert!(status_str.contains("SnapshotRecorded (print v2)"));
    assert!(status_str.contains("WorkspaceCreated"));

    // Verify .git/HEAD was never mutated
    let git_head_after = fs::read_to_string(repo.join(".git/HEAD")).unwrap();
    assert_eq!(git_head_after, git_head_before);
}
