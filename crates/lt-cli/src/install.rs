use serde::Serialize;
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

const PRETOOLUSE_HOOK_SCRIPT: &str = include_str!("../../../docs/hooks/lt-pretooluse-hook.sh");
const PRETOOLUSE_MATCHER: &str = "read_file|Read|view_file|grep|Grep|grep_search";
const HOOK_REL_PATH: &str = ".lt/hooks/lt-pretooluse-hook.sh";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentTarget {
    Claude,
    Cursor,
    Antigravity,
    Codex,
    VsCode,
    Gemini,
    Windsurf,
    OpenCode,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfigFormat {
    JsonMcpServers,
    JsonVsCodeServers,
    JsonOpenCode,
    CodexToml,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstalledTarget {
    pub agent: String,
    pub path: String,
    pub format: String,
    pub changed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstallReport {
    pub dry_run: bool,
    pub command: String,
    pub targets: Vec<InstalledTarget>,
    pub hook_installed: Option<String>,
    pub rules_installed: Vec<String>,
}

const LATTICE_RULE_MD: &str = r#"# Lattice (`lt`) Agent Rules

Prefer Lattice MCP tools (`lt_find_symbols`, `lt_get_symbol_skeleton`, `lt_get_token_slice`, `lt_semantic_diff`) over reading whole source files or running raw grep:

1. **Snapshot before edits:** Call `lt_workspace_snapshot` before editing code in an Agent Workspace.
2. **Search & slice first:** Use `lt_find_symbols` to locate symbols, `lt_get_symbol_skeleton` to inspect file structure, and `lt_get_token_slice` to fetch only the target symbol body + immediate callers.
3. **Verify before promoting:** Call `lt_workspace_verify` to run tests inside an isolated CoW sandbox before promoting changes.
4. **Multi-project / global MCP:** Pass `repo_root` (absolute path to the active repository) if your MCP client does not advertise workspace roots.
"#;

fn resolve_lt_command(explicit: Option<&str>) -> String {
    if let Some(cmd) = explicit {
        return cmd.to_string();
    }
    if let Ok(exe) = std::env::current_exe() {
        let exe_str = exe.to_string_lossy();
        let is_cargo_test_bin = exe_str.contains("/target/debug/")
            || exe_str.contains("\\target\\debug\\");
        if !is_cargo_test_bin && exe.exists() {
            return exe_str.into_owned();
        }
    }
    "lt".to_string()
}

fn install_agent_rules(
    agents: &[AgentTarget],
    repo_root: &Path,
    global: bool,
    dry_run: bool,
) -> Result<Vec<String>, String> {
    let mut installed = Vec::new();
    for agent in agents {
        let rule_path = match agent {
            AgentTarget::Antigravity => Some(home_dir()?.join(".gemini/config/rules/lattice.md")),
            AgentTarget::Claude => Some(if global {
                home_dir()?.join(".claude/rules/lattice.md")
            } else {
                repo_root.join(".claude/rules/lattice.md")
            }),
            AgentTarget::Cursor if !global => Some(repo_root.join(".cursor/rules/lattice.mdc")),
            _ => None,
        };
        if let Some(path) = rule_path {
            let _ = write_if_changed(&path, LATTICE_RULE_MD, dry_run)?;
            installed.push(path.display().to_string());
        }
    }
    Ok(installed)
}

pub fn supported_agents_help() -> &'static str {
    "claude (claude-code), cursor, antigravity, codex, vscode (copilot), gemini, windsurf, opencode, all"
}

pub fn parse_agent(name: &str) -> Result<AgentTarget, String> {
    match name.trim().to_ascii_lowercase().as_str() {
        "claude" | "claude-code" | "claudecode" => Ok(AgentTarget::Claude),
        "cursor" => Ok(AgentTarget::Cursor),
        "antigravity" | "agy" => Ok(AgentTarget::Antigravity),
        "codex" | "openai-codex" => Ok(AgentTarget::Codex),
        "vscode" | "vs-code" | "copilot" => Ok(AgentTarget::VsCode),
        "gemini" | "gemini-cli" => Ok(AgentTarget::Gemini),
        "windsurf" => Ok(AgentTarget::Windsurf),
        "opencode" | "open-code" => Ok(AgentTarget::OpenCode),
        "all" => Ok(AgentTarget::All),
        other => Err(format!(
            "Unknown agent '{other}'. Supported agents: {}",
            supported_agents_help()
        )),
    }
}

fn home_dir() -> Result<PathBuf, String> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .ok_or_else(|| "Could not determine HOME directory; pass --path explicitly".to_string())
}

fn target_spec(
    agent: AgentTarget,
    repo_root: &Path,
    global: bool,
    custom_path: Option<&Path>,
) -> Result<(&'static str, PathBuf, ConfigFormat), String> {
    let (label, rel_project, rel_global, format, default_global) = match agent {
        AgentTarget::Claude => (
            "claude",
            ".mcp.json",
            ".claude.json",
            ConfigFormat::JsonMcpServers,
            false,
        ),
        AgentTarget::Cursor => (
            "cursor",
            ".cursor/mcp.json",
            ".cursor/mcp.json",
            ConfigFormat::JsonMcpServers,
            false,
        ),
        AgentTarget::Antigravity => (
            "antigravity",
            ".gemini/antigravity/mcp_config.json",
            ".gemini/antigravity/mcp_config.json",
            ConfigFormat::JsonMcpServers,
            true,
        ),
        AgentTarget::Codex => (
            "codex",
            ".codex/config.toml",
            ".codex/config.toml",
            ConfigFormat::CodexToml,
            false,
        ),
        AgentTarget::VsCode => (
            "vscode",
            ".vscode/mcp.json",
            ".vscode/mcp.json",
            ConfigFormat::JsonVsCodeServers,
            false,
        ),
        AgentTarget::Gemini => (
            "gemini",
            ".gemini/settings.json",
            ".gemini/settings.json",
            ConfigFormat::JsonMcpServers,
            false,
        ),
        AgentTarget::Windsurf => (
            "windsurf",
            ".windsurf/mcp.json",
            ".codeium/windsurf/mcp_config.json",
            ConfigFormat::JsonMcpServers,
            false,
        ),
        AgentTarget::OpenCode => (
            "opencode",
            "opencode.json",
            ".config/opencode/opencode.json",
            ConfigFormat::JsonOpenCode,
            false,
        ),
        AgentTarget::All => unreachable!("All expands into concrete agents"),
    };

    let path = if let Some(p) = custom_path {
        p.to_path_buf()
    } else if global || default_global {
        home_dir()?.join(rel_global)
    } else {
        repo_root.join(rel_project)
    };
    Ok((label, path, format))
}

fn render_json_config(
    existing: Option<&str>,
    format: ConfigFormat,
    bin_cmd: &str,
) -> Result<String, String> {
    let mut root: Map<String, Value> = match existing {
        Some(raw) if !raw.trim().is_empty() => serde_json::from_str(raw)
            .map_err(|e| format!("Invalid existing JSON config: {e}"))?,
        _ => Map::new(),
    };

    match format {
        ConfigFormat::JsonMcpServers => {
            let servers_obj = root
                .entry("mcpServers".to_string())
                .or_insert_with(|| Value::Object(Map::new()))
                .as_object_mut()
                .ok_or("Expected 'mcpServers' to be a JSON object")?;
            servers_obj.insert(
                "lattice".to_string(),
                json!({
                    "command": bin_cmd,
                    "args": ["mcp"]
                }),
            );
        }
        ConfigFormat::JsonVsCodeServers => {
            let servers_obj = root
                .entry("servers".to_string())
                .or_insert_with(|| Value::Object(Map::new()))
                .as_object_mut()
                .ok_or("Expected 'servers' to be a JSON object")?;
            servers_obj.insert(
                "lattice".to_string(),
                json!({
                    "type": "stdio",
                    "command": bin_cmd,
                    "args": ["mcp"]
                }),
            );
        }
        ConfigFormat::JsonOpenCode => {
            let mcp_obj = root
                .entry("mcp".to_string())
                .or_insert_with(|| Value::Object(Map::new()))
                .as_object_mut()
                .ok_or("Expected 'mcp' to be a JSON object")?;
            let servers_obj = mcp_obj
                .entry("servers".to_string())
                .or_insert_with(|| Value::Object(Map::new()))
                .as_object_mut()
                .ok_or("Expected 'mcp.servers' to be a JSON object")?;
            servers_obj.insert(
                "lattice".to_string(),
                json!({
                    "type": "local",
                    "command": [bin_cmd, "mcp"],
                    "enabled": true
                }),
            );
        }
        ConfigFormat::CodexToml => unreachable!(),
    }

    let mut out = serde_json::to_string_pretty(&Value::Object(root))
        .map_err(|e| format!("Failed to serialize JSON config: {e}"))?;
    out.push('\n');
    Ok(out)
}

fn render_codex_toml(existing: Option<&str>, bin_cmd: &str) -> String {
    let mut kept_lines: Vec<String> = Vec::new();
    if let Some(raw) = existing {
        let mut skipping = false;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with('[') && trimmed.ends_with(']') {
                if trimmed == "[mcp_servers.lattice]"
                    || trimmed.starts_with("[mcp_servers.lattice.")
                {
                    skipping = true;
                    continue;
                }
                skipping = false;
            }
            if !skipping {
                kept_lines.push(line.to_string());
            }
        }
    }

    while kept_lines
        .last()
        .is_some_and(|l| l.trim().is_empty())
    {
        kept_lines.pop();
    }

    let mut out = kept_lines.join("\n");
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    let escaped_bin = bin_cmd.replace('\\', "\\\\").replace('"', "\\\"");
    out.push_str(&format!(
        "[mcp_servers.lattice]\ncommand = \"{escaped_bin}\"\nargs = [\"mcp\"]\n"
    ));
    out
}

fn write_if_changed(path: &Path, content: &str, dry_run: bool) -> Result<bool, String> {
    let existing = fs::read_to_string(path).ok();
    let changed = existing.as_deref() != Some(content);
    if !dry_run && changed {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
        }
        fs::write(path, content)
            .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    }
    Ok(changed)
}

fn install_pretooluse_hook(
    repo_root: &Path,
    install_claude_settings: bool,
    dry_run: bool,
) -> Result<String, String> {
    let hook_path = repo_root.join(HOOK_REL_PATH);
    let _ = write_if_changed(&hook_path, PRETOOLUSE_HOOK_SCRIPT, dry_run)?;
    #[cfg(unix)]
    if !dry_run {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(&hook_path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o755);
            let _ = fs::set_permissions(&hook_path, perms);
        }
    }

    if install_claude_settings {
        let settings_path = repo_root.join(".claude/settings.json");
        let existing = fs::read_to_string(&settings_path).ok();
        let mut root: Map<String, Value> = match existing.as_deref() {
            Some(raw) if !raw.trim().is_empty() => serde_json::from_str(raw)
                .map_err(|e| format!("Invalid {}: {e}", settings_path.display()))?,
            _ => Map::new(),
        };
        let hooks_obj = root
            .entry("hooks".to_string())
            .or_insert_with(|| Value::Object(Map::new()))
            .as_object_mut()
            .ok_or("Expected 'hooks' in .claude/settings.json to be an object")?;
        let pre_arr = hooks_obj
            .entry("PreToolUse".to_string())
            .or_insert_with(|| Value::Array(Vec::new()))
            .as_array_mut()
            .ok_or("Expected 'hooks.PreToolUse' to be an array")?;

        let hook_cmd = format!("sh {HOOK_REL_PATH}");
        let already_wired = pre_arr.iter().any(|entry| {
            entry["hooks"]
                .as_array()
                .is_some_and(|arr| arr.iter().any(|h| h["command"] == hook_cmd))
        });
        if !already_wired {
            pre_arr.push(json!({
                "matcher": PRETOOLUSE_MATCHER,
                "hooks": [
                    {
                        "type": "command",
                        "command": hook_cmd
                    }
                ]
            }));
        }
        let mut rendered = serde_json::to_string_pretty(&Value::Object(root))
            .map_err(|e| format!("Failed to serialize .claude/settings.json: {e}"))?;
        rendered.push('\n');
        let _ = write_if_changed(&settings_path, &rendered, dry_run)?;
    }

    Ok(hook_path.display().to_string())
}

pub fn run_install(
    repo_root: &Path,
    agent_name: &str,
    global: bool,
    custom_path: Option<&Path>,
    bin_cmd: Option<&str>,
    with_hook: bool,
    dry_run: bool,
    json_out: bool,
) -> Result<(), String> {
    let resolved_bin = resolve_lt_command(bin_cmd);
    let bin_cmd = resolved_bin.as_str();
    let target = parse_agent(agent_name)?;
    let agents: Vec<AgentTarget> = match target {
        AgentTarget::All => vec![
            AgentTarget::Claude,
            AgentTarget::Cursor,
            AgentTarget::Codex,
            AgentTarget::VsCode,
            AgentTarget::Gemini,
            AgentTarget::Windsurf,
            AgentTarget::OpenCode,
        ],
        single => vec![single],
    };

    if target == AgentTarget::All && custom_path.is_some() {
        return Err("--path cannot be combined with --agent all".to_string());
    }

    let mut targets = Vec::new();
    for a in &agents {
        let (label, path, format) = target_spec(*a, repo_root, global, custom_path)?;
        let existing = fs::read_to_string(&path).ok();
        let rendered = match format {
            ConfigFormat::JsonMcpServers
            | ConfigFormat::JsonVsCodeServers
            | ConfigFormat::JsonOpenCode => {
                render_json_config(existing.as_deref(), format, bin_cmd)?
            }
            ConfigFormat::CodexToml => render_codex_toml(existing.as_deref(), bin_cmd),
        };
        let changed = write_if_changed(&path, &rendered, dry_run)?;
        let fmt_name = match format {
            ConfigFormat::CodexToml => "toml",
            ConfigFormat::JsonMcpServers
            | ConfigFormat::JsonVsCodeServers
            | ConfigFormat::JsonOpenCode => "json",
        };
        targets.push(InstalledTarget {
            agent: label.to_string(),
            path: path.display().to_string(),
            format: fmt_name.to_string(),
            changed,
        });
    }

    let hook_installed = if with_hook {
        let wire_claude = agents.contains(&AgentTarget::Claude);
        Some(install_pretooluse_hook(repo_root, wire_claude, dry_run)?)
    } else {
        None
    };

    let rules_installed = if custom_path.is_none() {
        install_agent_rules(&agents, repo_root, global, dry_run)?
    } else {
        Vec::new()
    };

    let report = InstallReport {
        dry_run,
        command: bin_cmd.to_string(),
        targets,
        hook_installed,
        rules_installed,
    };

    if json_out {
        println!(
            "{}",
            serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?
        );
    } else {
        let prefix = if report.dry_run { "[dry-run] " } else { "" };
        for t in &report.targets {
            let status = if t.changed { "configured" } else { "up-to-date" };
            println!("{prefix}Installed Lattice MCP for {} -> {} ({status})", t.agent, t.path);
        }
        for rule in &report.rules_installed {
            println!("{prefix}Installed Lattice agent rule -> {rule}");
        }
        if let Some(hook) = &report.hook_installed {
            println!("{prefix}Installed PreToolUse hook -> {hook}");
        }
    }

    Ok(())
}
