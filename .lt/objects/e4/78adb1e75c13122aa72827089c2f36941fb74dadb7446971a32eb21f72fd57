use std::fs;
use std::process::Command;
use tempfile::tempdir;

#[test]
fn cli_diff_ws_and_merge_end_to_end() {
    let dir = tempdir().unwrap();
    let repo = dir.path();
    let lt_bin = env!("CARGO_BIN_EXE_lt");

    fs::create_dir_all(repo.join("src")).unwrap();
    fs::write(
        repo.join("src/auth.rs"),
        b"pub fn check(a: i32) -> bool { a > 0 }\n",
    )
    .unwrap();
    fs::write(
        repo.join("src/api.rs"),
        b"pub fn handle() -> bool { check(1) }\n",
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
        .args(["ws", "create", "agent-x"])
        .current_dir(repo)
        .output()
        .unwrap()
        .status
        .success());

    // Mutate `check` body and snapshot
    fs::write(
        repo.join("src/auth.rs"),
        b"pub fn check(a: i32) -> bool { a >= 1 }\n",
    )
    .unwrap();
    assert!(Command::new(lt_bin)
        .args(["ws", "snapshot", "agent-x", "-m", "tighten check"])
        .current_dir(repo)
        .output()
        .unwrap()
        .status
        .success());

    let diff_out = Command::new(lt_bin)
        .args(["diff", "--ws", "agent-x"])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(
        diff_out.status.success(),
        "lt diff --ws failed: {}",
        String::from_utf8_lossy(&diff_out.stderr)
    );
    let diff_str = String::from_utf8(diff_out.stdout).unwrap();
    assert!(diff_str.contains("[MODIFIED LOGIC] src/auth.rs::check"));
    assert!(diff_str.contains("Blast Radius: src/api.rs::handle"));
    assert!(diff_str.contains("Overall SemVer Impact: Patch"));

    // Test `lt merge` auto-merging disjoint symbols
    fs::write(repo.join("base.rs"), b"pub fn f1() -> i32 { 1 }\npub fn f2() -> i32 { 2 }\n").unwrap();
    fs::write(repo.join("ours.rs"), b"pub fn f1() -> i32 { 10 }\npub fn f2() -> i32 { 2 }\n").unwrap();
    fs::write(repo.join("theirs.rs"), b"pub fn f1() -> i32 { 1 }\npub fn f2() -> i32 { 20 }\n").unwrap();

    let merge_out = Command::new(lt_bin)
        .args(["merge", "base.rs", "ours.rs", "theirs.rs"])
        .current_dir(repo)
        .output()
        .unwrap();
    assert!(merge_out.status.success());
    let merged = String::from_utf8(merge_out.stdout).unwrap();
    assert!(merged.contains("10"));
    assert!(merged.contains("20"));
}
