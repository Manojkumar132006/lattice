use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn hook_script_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("docs")
        .join("hooks")
        .join("lt-pretooluse-hook.sh")
}

fn run_hook(payload: &str) -> (i32, String, String) {
    let script = hook_script_path();
    assert!(
        script.exists(),
        "PreToolUse hook script missing at {}",
        script.display()
    );
    let mut child = Command::new("sh")
        .arg(&script)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn sh for pretooluse hook");

    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(payload.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).to_string(),
        String::from_utf8_lossy(&out.stderr).to_string(),
    )
}

#[test]
fn pretooluse_hook_redirects_raw_source_reads_and_grep_but_allows_non_source_files() {
    // 1. Raw read_file on Rust source file -> nudges toward lt_get_symbol_skeleton / lt_get_token_slice
    let (code, stdout, _stderr) =
        run_hook(r#"{"tool_name":"read_file","tool_input":{"file_path":"src/main.rs"}}"#);
    assert_eq!(code, 0);
    assert!(
        stdout.contains("lt_get_symbol_skeleton") && stdout.contains("lt_get_token_slice"),
        "expected skeleton/slice nudge for .rs read, got: {stdout}"
    );

    // 2. Raw Read on TypeScript/Python/Go source files -> nudges toward lt
    for ext_file in ["web/app.tsx", "api/handler.py", "cmd/server.go", "lib/util.js"] {
        let payload = format!(
            r#"{{"tool_name":"Read","tool_input":{{"path":"{ext_file}"}}}}"#
        );
        let (c, out, _) = run_hook(&payload);
        assert_eq!(c, 0);
        assert!(
            out.contains("lt_get_symbol_skeleton"),
            "expected nudge for {ext_file}, got: {out}"
        );
    }

    // 3. Raw grep / Grep -> nudges toward lt_find_symbols
    let (code_grep, stdout_grep, _) =
        run_hook(r#"{"tool_name":"grep","tool_input":{"pattern":"verify_token","path":"src/auth.rs"}}"#);
    assert_eq!(code_grep, 0);
    assert!(
        stdout_grep.contains("lt_find_symbols"),
        "expected lt_find_symbols nudge for grep, got: {stdout_grep}"
    );

    // 4. Non-source files (README.md, Cargo.toml, package.json) -> allowed silently
    for doc_file in ["README.md", "Cargo.toml", "package.json"] {
        let payload = format!(
            r#"{{"tool_name":"read_file","tool_input":{{"file_path":"{doc_file}"}}}}"#
        );
        let (c, out, _) = run_hook(&payload);
        assert_eq!(c, 0);
        assert!(
            out.trim().is_empty(),
            "expected no nudge for non-source {doc_file}, got: {out}"
        );
    }

    // 5. Lattice MCP tools -> allowed silently
    let (code_lt, stdout_lt, _) =
        run_hook(r#"{"tool_name":"lt_get_symbol_skeleton","tool_input":{"file_path":"src/main.rs"}}"#);
    assert_eq!(code_lt, 0);
    assert!(
        stdout_lt.trim().is_empty(),
        "expected no nudge for lt_* tool, got: {stdout_lt}"
    );
}
