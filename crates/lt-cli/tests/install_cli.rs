use serde_json::Value;
use std::fs;
use std::process::Command;
use tempfile::TempDir;

fn lt_bin() -> &'static str {
    env!("CARGO_BIN_EXE_lt")
}

#[test]
fn install_agent_merges_json_preserves_existing_servers_and_is_idempotent() {
    let dir = TempDir::new().unwrap();
    let mcp_path = dir.path().join(".mcp.json");
    fs::write(
        &mcp_path,
        r#"{
  "mcpServers": {
    "other-tool": {
      "command": "other",
      "args": ["serve"]
    }
  }
}"#,
    )
    .unwrap();

    // First install for claude
    let out = Command::new(lt_bin())
        .current_dir(dir.path())
        .args(["install", "--agent", "claude"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "lt install failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );

    let first = fs::read_to_string(&mcp_path).unwrap();
    let parsed: Value = serde_json::from_str(&first).unwrap();
    assert_eq!(parsed["mcpServers"]["other-tool"]["command"], "other");
    assert_eq!(parsed["mcpServers"]["lattice"]["command"], "lt");
    assert_eq!(parsed["mcpServers"]["lattice"]["args"][0], "mcp");

    // Second install is idempotent
    let out2 = Command::new(lt_bin())
        .current_dir(dir.path())
        .args(["install", "--agent", "claude-code"])
        .output()
        .unwrap();
    assert!(out2.status.success());
    let second = fs::read_to_string(&mcp_path).unwrap();
    assert_eq!(first, second);
}

#[test]
fn install_agent_supports_cursor_vscode_codex_gemini_windsurf_and_antigravity() {
    let dir = TempDir::new().unwrap();
    let fake_home = TempDir::new().unwrap();

    // Cursor (project)
    let out = Command::new(lt_bin())
        .current_dir(dir.path())
        .args(["install", "--agent", "cursor"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let cursor_json: Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join(".cursor/mcp.json")).unwrap())
            .unwrap();
    assert_eq!(cursor_json["mcpServers"]["lattice"]["command"], "lt");

    // VS Code / Copilot (uses "servers" + "type": "stdio")
    let out = Command::new(lt_bin())
        .current_dir(dir.path())
        .args(["install", "--agent", "vscode"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let vscode_json: Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join(".vscode/mcp.json")).unwrap())
            .unwrap();
    assert_eq!(vscode_json["servers"]["lattice"]["type"], "stdio");
    assert_eq!(vscode_json["servers"]["lattice"]["command"], "lt");

    // Codex (TOML format, preserves existing sections & updates idempotently)
    let codex_dir = dir.path().join(".codex");
    fs::create_dir_all(&codex_dir).unwrap();
    fs::write(
        codex_dir.join("config.toml"),
        "model = \"o3\"\n\n[mcp_servers.existing]\ncommand = \"foo\"\nargs = [\"bar\"]\n",
    )
    .unwrap();
    let out = Command::new(lt_bin())
        .current_dir(dir.path())
        .args(["install", "--agent", "codex", "--bin", "/usr/local/bin/lt"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let codex_toml = fs::read_to_string(codex_dir.join("config.toml")).unwrap();
    assert!(codex_toml.contains("model = \"o3\""));
    assert!(codex_toml.contains("[mcp_servers.existing]"));
    assert!(codex_toml.contains("[mcp_servers.lattice]"));
    assert!(codex_toml.contains("command = \"/usr/local/bin/lt\""));
    assert!(codex_toml.contains("args = [\"mcp\"]"));

    // Re-running codex install does not duplicate [mcp_servers.lattice]
    let out2 = Command::new(lt_bin())
        .current_dir(dir.path())
        .args(["install", "--agent", "codex", "--bin", "/usr/local/bin/lt"])
        .output()
        .unwrap();
    assert!(out2.status.success());
    let codex_toml2 = fs::read_to_string(codex_dir.join("config.toml")).unwrap();
    assert_eq!(codex_toml2.matches("[mcp_servers.lattice]").count(), 1);

    // Gemini CLI & Windsurf (project)
    for (agent, rel_path) in [
        ("gemini", ".gemini/settings.json"),
        ("windsurf", ".windsurf/mcp.json"),
    ] {
        let out = Command::new(lt_bin())
            .current_dir(dir.path())
            .args(["install", "--agent", agent])
            .output()
            .unwrap();
        assert!(out.status.success(), "{agent} failed");
        let parsed: Value =
            serde_json::from_str(&fs::read_to_string(dir.path().join(rel_path)).unwrap()).unwrap();
        assert_eq!(parsed["mcpServers"]["lattice"]["command"], "lt");
    }

    // Antigravity (global HOME default, respects HOME)
    let out = Command::new(lt_bin())
        .current_dir(dir.path())
        .env("HOME", fake_home.path())
        .args(["install", "--agent", "antigravity"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let agy_path = fake_home
        .path()
        .join(".gemini/antigravity/mcp_config.json");
    let agy_json: Value = serde_json::from_str(&fs::read_to_string(agy_path).unwrap()).unwrap();
    assert_eq!(agy_json["mcpServers"]["lattice"]["command"], "lt");

    // OpenCode (project opencode.json, preserves $schema & existing servers; also --global)
    fs::write(
        dir.path().join("opencode.json"),
        r#"{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "other": {
        "type": "local",
        "command": ["other", "mcp"]
      }
    }
  }
}"#,
    )
    .unwrap();
    let out = Command::new(lt_bin())
        .current_dir(dir.path())
        .args(["install", "--agent", "opencode"])
        .output()
        .unwrap();
    assert!(out.status.success());
    let opencode_json: Value =
        serde_json::from_str(&fs::read_to_string(dir.path().join("opencode.json")).unwrap())
            .unwrap();
    assert_eq!(opencode_json["$schema"], "https://opencode.ai/config.json");
    assert_eq!(opencode_json["mcp"]["servers"]["other"]["type"], "local");
    assert_eq!(opencode_json["mcp"]["servers"]["lattice"]["type"], "local");
    assert_eq!(opencode_json["mcp"]["servers"]["lattice"]["command"][0], "lt");
    assert_eq!(opencode_json["mcp"]["servers"]["lattice"]["command"][1], "mcp");
    assert_eq!(opencode_json["mcp"]["servers"]["lattice"]["enabled"], true);

    let out_global = Command::new(lt_bin())
        .current_dir(dir.path())
        .env("HOME", fake_home.path())
        .args(["install", "--agent", "opencode", "--global"])
        .output()
        .unwrap();
    assert!(out_global.status.success());
    let opencode_global: Value = serde_json::from_str(
        &fs::read_to_string(fake_home.path().join(".config/opencode/opencode.json")).unwrap(),
    )
    .unwrap();
    assert_eq!(opencode_global["mcp"]["servers"]["lattice"]["type"], "local");
}

#[test]
fn install_with_hook_dry_run_and_unknown_agent_behave_correctly() {
    let dir = TempDir::new().unwrap();

    // --dry-run does not write files
    let dry = Command::new(lt_bin())
        .current_dir(dir.path())
        .args(["install", "--agent", "claude", "--dry-run", "--json"])
        .output()
        .unwrap();
    assert!(dry.status.success());
    assert!(!dir.path().join(".mcp.json").exists());
    let dry_json: Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(dry_json["dry_run"], true);

    // --with-hook writes hook script and .claude/settings.json
    let out = Command::new(lt_bin())
        .current_dir(dir.path())
        .args(["install", "--agent", "claude", "--with-hook"])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "claude --with-hook failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(dir.path().join(".lt/hooks/lt-pretooluse-hook.sh").exists());
    let settings: Value = serde_json::from_str(
        &fs::read_to_string(dir.path().join(".claude/settings.json")).unwrap(),
    )
    .unwrap();
    assert!(settings["hooks"]["PreToolUse"].is_array());
    assert_eq!(
        settings["hooks"]["PreToolUse"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Unknown agent exits non-zero with supported list
    let bad = Command::new(lt_bin())
        .current_dir(dir.path())
        .args(["install", "--agent", "unknown-ide"])
        .output()
        .unwrap();
    assert!(!bad.status.success());
    let stderr = String::from_utf8_lossy(&bad.stderr);
    assert!(stderr.contains("claude"));
    assert!(stderr.contains("cursor"));
    assert!(stderr.contains("codex"));
}
