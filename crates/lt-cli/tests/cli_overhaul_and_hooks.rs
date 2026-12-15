use std::fs;
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

fn lt_bin() -> &'static str {
    env!("CARGO_BIN_EXE_lt")
}

fn run_git(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("git should run");
    assert!(
        out.status.success(),
        "git {:?} failed: {}",
        args,
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

fn run_lt(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new(lt_bin())
        .current_dir(cwd)
        .args(args)
        .output()
        .expect("lt should run");
    assert!(
        out.status.success(),
        "lt {:?} failed:\nstdout: {}\nstderr: {}",
        args,
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).to_string()
}

#[test]
fn bare_lt_sync_find_commit_push_and_pre_push_hook_work_end_to_end() {
    let temp = TempDir::new().unwrap();
    let bare = temp.path().join("remote.git");
    let repo = temp.path().join("work");
    fs::create_dir_all(&bare).unwrap();
    fs::create_dir_all(repo.join("src")).unwrap();

    run_git(&bare, &["init", "--bare"]);
    run_git(&repo, &["init"]);
    run_git(&repo, &["config", "user.email", "dev@example.com"]);
    run_git(&repo, &["config", "user.name", "Dev"]);
    run_git(&repo, &["remote", "add", "origin", bare.to_str().unwrap()]);

    fs::write(
        repo.join("src/lib.rs"),
        "pub fn exported_auth_check(token: &str) -> bool {\n    !token.is_empty()\n}\n\nfn private_helper() -> i32 {\n    1\n}\n",
    )
    .unwrap();
    run_git(&repo, &["add", "."]);
    run_git(&repo, &["commit", "-m", "initial commit"]);

    // 1. `lt init` creates .lt/context.db and installs .git/hooks/pre-push.
    let init_out = run_lt(&repo, &["init"]);
    assert!(init_out.contains("pre-push"), "{init_out}");
    assert!(repo.join(".lt/context.db").exists());
    assert!(repo.join(".git/hooks/pre-push").exists());

    // 2. Bare `lt` prints concise status + help (does not launch TUI).
    let bare_out = run_lt(&repo, &[]);
    assert!(bare_out.contains("Core commands:"), "{bare_out}");
    assert!(bare_out.contains(".lt/context.db"), "{bare_out}");

    // 3. `lt sync` and `lt find` work at top level.
    let sync_out = run_lt(&repo, &["sync"]);
    assert!(sync_out.contains("Synced .lt/context.db"), "{sync_out}");
    let find_out = run_lt(&repo, &["find", "exported_auth_check"]);
    assert!(find_out.contains("exported_auth_check"), "{find_out}");

    // 4. `lt commit` and `lt push` commit changes and push both code and refs/lattice/context.
    fs::write(
        repo.join("src/lib.rs"),
        "pub fn exported_auth_check(token: &str) -> bool {\n    token.len() > 3\n}\n\npub fn exported_v2() -> bool {\n    true\n}\n",
    )
    .unwrap();
    let commit_out = run_lt(&repo, &["commit", "-a", "-m", "add exported_v2"]);
    assert!(commit_out.contains("Updated .lt/context.db"), "{commit_out}");

    let branch = run_git(&repo, &["rev-parse", "--abbrev-ref", "HEAD"])
        .trim()
        .to_string();
    let push_out = run_lt(&repo, &["push", "origin", &branch]);
    assert!(push_out.contains("refs/lattice/context"), "{push_out}");

    let bare_refs = run_git(&bare, &["show-ref"]);
    assert!(
        bare_refs.contains("refs/lattice/context"),
        "bare remote missing refs/lattice/context:\n{bare_refs}"
    );

    // 5. Plain `git commit` + `git push` triggers pre-push hook and updates refs/lattice/context.
    let old_ctx_oid = run_git(&bare, &["rev-parse", "refs/lattice/context"])
        .trim()
        .to_string();
    fs::write(
        repo.join("src/extra.rs"),
        "pub fn plain_git_push_symbol() -> i32 { 42 }\n",
    )
    .unwrap();
    run_git(&repo, &["add", "."]);
    run_git(&repo, &["commit", "-m", "plain git commit"]);
    run_git(&repo, &["push", "origin", &branch]);

    let new_ctx_oid = run_git(&bare, &["rev-parse", "refs/lattice/context"])
        .trim()
        .to_string();
    assert_ne!(
        old_ctx_oid, new_ctx_oid,
        "pre-push hook must update refs/lattice/context on plain git push"
    );

    let blob_json = run_git(&bare, &["cat-file", "-p", &new_ctx_oid]);
    assert!(blob_json.contains("plain_git_push_symbol"), "{blob_json}");
    assert!(
        !blob_json.contains("private_helper"),
        "summary should only include exported symbols: {blob_json}"
    );
}
