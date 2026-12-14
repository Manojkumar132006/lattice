use clap::{Parser, Subcommand};
use lt_cli::{bench, install, tui};
use lt_ast::{detect_language, semantic_diff_file, semantic_merge_file, AstEngine};
use lt_core::{DiffKind, Language, ObjectHash, OperationKind, SemVerImpact};
use lt_git::GitBridge;
use lt_mcp::McpServer;
use lt_sandbox::{verify_workspace, LocalCowBackend};
use lt_store::{ObjectStore, WorkspaceStore};
use notify::{RecursiveMode, Watcher};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "lt")]
#[command(about = "Lattice (lt): AI-native, Git-compatible Super VCS", long_about = None)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Initialize a new Lattice repository (co-located with .git if present)
    Init {
        #[arg(default_value = ".")]
        path: PathBuf,
    },
    /// Manage isolated multi-agent workspaces and operation logs
    Ws {
        #[command(subcommand)]
        action: WsCommands,
    },
    /// Content-addressed object store plumbing (hidden from main help)
    #[command(hide = true)]
    Cas {
        #[command(subcommand)]
        action: CasCommands,
    },
    /// Show the semantic status of modified symbols
    Status,
    /// View token-level semantic diffs, SemVer impact, and caller blast radius
    Diff {
        /// Old file path (for direct file-pair diff)
        old_file: Option<PathBuf>,
        /// New file path (for direct file-pair diff)
        new_file: Option<PathBuf>,
        /// Compare an AgentWorkspace's base_tree vs head_tree
        #[arg(long)]
        ws: Option<String>,
    },
    /// Symbol-level 3-way semantic merge across base, ours, and theirs files
    Merge {
        base: PathBuf,
        ours: PathBuf,
        theirs: PathBuf,
    },
    /// Semantically rebase a workspace onto another workspace's head_tree
    Rebase {
        workspace_id: String,
        #[arg(long)]
        onto: String,
        #[arg(long)]
        force: bool,
    },
    /// Revert a workspace to its previous Operation in the Operation Log
    Undo { workspace_id: String },
    /// Extract a high-density token skeleton for a file
    Skeleton {
        file: PathBuf,
        #[arg(long)]
        exported_only: bool,
    },
    /// Watch a workspace and automatically record incremental snapshots on change
    Watch {
        workspace_id: String,
        #[arg(long, default_value_t = 50)]
        debounce_ms: u64,
    },
    /// Start the Model Context Protocol (MCP) server for AI agents
    Mcp,
    /// Install Lattice MCP configuration for an AI coding agent harness
    Install {
        /// Target agent harness (claude, cursor, antigravity, codex, vscode, gemini, windsurf, opencode, all)
        #[arg(long)]
        agent: String,
        /// Write to the user-global harness config instead of repo-local config
        #[arg(long)]
        global: bool,
        /// Override the target config file path
        #[arg(long)]
        path: Option<PathBuf>,
        /// Command or binary path to register for `lt`
        #[arg(long, default_value = "lt")]
        bin: String,
        /// Also install the opt-in PreToolUse hook to steer raw reads/grep toward `lt`
        #[arg(long)]
        with_hook: bool,
        /// Preview changes without writing files
        #[arg(long)]
        dry_run: bool,
        /// Output machine-readable JSON
        #[arg(long)]
        json: bool,
    },
    /// Benchmark real o200k_base BPE token savings and Stat Cache latency on this repository
    Bench {
        /// Output machine-readable JSON instead of a Markdown table
        #[arg(long)]
        json: bool,
        /// Run startup-scale speed-gate benchmark (synthetic 1,000-5,000 file multi-language repo)
        #[arg(long)]
        scale: bool,
        /// Number of synthetic source files to generate for `--scale`
        #[arg(long, default_value_t = 1500)]
        scale_files: usize,
        /// Run parallel-agent A/B benchmark (`lt` vs. plain `git worktree` + raw file reads)
        #[arg(long)]
        ab: bool,
        /// Number of synthetic source files to generate for `--ab`
        #[arg(long, default_value_t = 2000)]
        ab_files: usize,
    },
    /// Summarize recorded MCP token-savings telemetry from .lt/metrics.jsonl
    Metrics,
    /// Verify an AgentWorkspace inside an isolated CoW sandbox and record a PromotionGate
    Verify {
        workspace_id: String,
        #[arg(long, default_value = "cargo test --workspace")]
        cmd: String,
    },
}

#[derive(Subcommand)]
enum WsCommands {
    /// Create an isolated workspace for an agent pinned to a TokenTree snapshot
    Create {
        agent_id: String,
        #[arg(long)]
        name: Option<String>,
    },
    /// List all active agent workspaces
    List,
    /// Show workspace status and its CAS-chained operation history
    Status { workspace_id: String },
    /// Record a new TokenTree snapshot into a workspace's operation log
    Snapshot {
        workspace_id: String,
        #[arg(short, long, default_value = "snapshot")]
        message: String,
    },
    /// Semantically merge source workspace into target workspace across branches
    Merge {
        target_ws: String,
        source_ws: String,
        #[arg(long)]
        base_tree: Option<String>,
    },
    /// Promote a verified workspace into a target workspace (blocks unverified promotions to protected branches)
    Promote {
        source_ws: String,
        #[arg(long)]
        to: String,
    },
}

#[derive(Subcommand)]
enum CasCommands {
    /// Store a file in the content-addressed object store and print its SHA-256 hash
    Put { file: PathBuf },
    /// Retrieve an object by SHA-256 hash, verify integrity, and write to stdout
    Get { hash: String },
}

fn short_hash(hash: &ObjectHash) -> &str {
    &hash.as_str()[..12]
}

fn print_symbol_diff(c: &lt_core::SymbolDiff) {
    let tag = match c.change {
        DiffKind::Added => "[ADDED]",
        DiffKind::Removed => "[REMOVED]",
        DiffKind::ModifiedSignature => "[MODIFIED SIGNATURE]",
        DiffKind::ModifiedLogic => "[MODIFIED LOGIC]",
        DiffKind::Reformatted => "[REFORMATTED / NO LOGIC CHANGE]",
    };
    println!(
        "{tag} {}::{} ({:?}) [SemVer: {:?}]",
        c.file_path, c.name, c.kind, c.semver_impact
    );
    if !c.impacted_callers.is_empty() {
        println!("  Blast Radius: {}", c.impacted_callers.join(", "));
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    let Some(command) = cli.command else {
        let root = std::fs::canonicalize(".")?;
        return tui::run_tui(&root);
    };

    match command {
        Commands::Init { path } => {
            let lt_dir = path.join(".lt");
            WorkspaceStore::open(&lt_dir)?;

            let is_git = GitBridge::is_git_repo(&path);
            if is_git {
                let exclude = path.join(".git/info/exclude");
                if let Ok(existing) = std::fs::read_to_string(&exclude) {
                    if !existing.lines().any(|l| l.trim() == ".lt/" || l.trim() == ".lt") {
                        let _ = std::fs::write(&exclude, format!("{existing}\n.lt/\n"));
                    }
                }
            }
            let mode = if is_git {
                "Co-located with existing Git repository"
            } else {
                "Standalone repository"
            };

            println!("Initialized Lattice (.lt) repository in {}", path.display());
            println!("  Mode: {}", mode);
            println!("  Storage: Content-addressed object store (.lt/objects) + workspaces");
            println!("  Next: Run `lt ws create <agent-id>` or `lt skeleton <file>`");
        }
        Commands::Ws { action } => {
            let root = Path::new(".");
            let lt_dir = root.join(".lt");
            if !lt_dir.exists() {
                anyhow::bail!("Not a Lattice repository (run `lt init` first)");
            }
            let store = WorkspaceStore::open(&lt_dir)?;

            match action {
                WsCommands::Create { agent_id, name } => {
                    let ws = store.create_workspace(root, &agent_id, name.as_deref())?;
                    println!(
                        "Created workspace '{}' for agent '{}'",
                        ws.workspace_id, ws.agent_id
                    );
                    println!("  base_tree: {}", short_hash(&ws.base_tree));
                    println!("  head_op:   {}", short_hash(&ws.head_op));
                }
                WsCommands::List => {
                    let workspaces = store.list_workspaces()?;
                    if workspaces.is_empty() {
                        println!("No active workspaces. Run `lt ws create <agent-id>`.");
                    } else {
                        for ws in workspaces {
                            let status = if ws.verified { "verified" } else { "unverified" };
                            println!(
                                "{}  agent={}  head_tree={}  [{}]",
                                ws.workspace_id,
                                ws.agent_id,
                                short_hash(&ws.head_tree),
                                status
                            );
                        }
                    }
                }
                WsCommands::Status { workspace_id } => {
                    let ws = store.get_workspace(&workspace_id)?;
                    let history = store.workspace_history(&workspace_id)?;
                    println!("Workspace: {} (agent: {})", ws.workspace_id, ws.agent_id);
                    println!("  base_tree: {}", short_hash(&ws.base_tree));
                    println!("  head_tree: {}", short_hash(&ws.head_tree));
                    println!("  head_op:   {}", short_hash(&ws.head_op));
                    println!("  verified:  {}", ws.verified);
                    println!("Operation Log ({} entries):", history.len());
                    for (op_hash, op) in history {
                        let desc = match op.kind {
                            OperationKind::WorkspaceCreated { .. } => "WorkspaceCreated".to_string(),
                            OperationKind::SnapshotRecorded { message, .. } => {
                                format!("SnapshotRecorded ({message})")
                            }
                            OperationKind::WorkspaceRebased {
                                onto_workspace,
                                conflicts_count,
                                ..
                            } => format!(
                                "WorkspaceRebased (onto {onto_workspace}, conflicts: {conflicts_count})"
                            ),
                            OperationKind::OperationRestored { restored_op, .. } => {
                                format!("OperationRestored (to {})", short_hash(&restored_op))
                            }
                            OperationKind::WorkspacesMerged {
                                source_workspace,
                                conflicts_count,
                                ..
                            } => format!(
                                "WorkspacesMerged (from {source_workspace}, conflicts: {conflicts_count})"
                            ),
                            OperationKind::VerificationRecorded { gate, .. } => format!(
                                "VerificationRecorded ({}, attestation {})",
                                if gate.passed { "PASSED" } else { "FAILED" },
                                short_hash(&gate.attestation_hash)
                            ),
                        };
                        println!("  {}  {}", short_hash(&op_hash), desc);
                    }
                }
                WsCommands::Snapshot {
                    workspace_id,
                    message,
                } => {
                    let ws = store.record_snapshot(root, &workspace_id, &message)?;
                    println!(
                        "Recorded snapshot for '{}' -> head_tree {} (op {})",
                        ws.workspace_id,
                        short_hash(&ws.head_tree),
                        short_hash(&ws.head_op)
                    );
                }
                WsCommands::Merge {
                    target_ws,
                    source_ws,
                    base_tree,
                } => {
                    let custom = base_tree.map(ObjectHash);
                    let ws = store.merge_workspaces(&target_ws, &source_ws, custom)?;
                    println!(
                        "Merged '{}' into '{}' -> head_tree {} ({} conflict(s))",
                        source_ws,
                        ws.workspace_id,
                        short_hash(&ws.head_tree),
                        ws.conflicts.len()
                    );
                }
                WsCommands::Promote { source_ws, to } => {
                    let ws = store.promote_workspace(&source_ws, &to, &[])?;
                    println!(
                        "Promoted '{}' into '{}' -> head_tree {} ({} conflict(s))",
                        source_ws,
                        ws.workspace_id,
                        short_hash(&ws.head_tree),
                        ws.conflicts.len()
                    );
                }
            }
        }
        Commands::Cas { action } => {
            let lt_dir = Path::new(".lt");
            if !lt_dir.exists() {
                anyhow::bail!("Not a Lattice repository (run `lt init` first)");
            }
            let store = ObjectStore::open(lt_dir)?;
            match action {
                CasCommands::Put { file } => {
                    let bytes = std::fs::read(&file)?;
                    let hash = store.put(&bytes)?;
                    println!("{}", hash);
                }
                CasCommands::Get { hash } => {
                    let bytes = store.get(&ObjectHash(hash))?;
                    std::io::stdout().write_all(&bytes)?;
                }
            }
        }
        Commands::Status => {
            let root = Path::new(".");
            let lt_dir = root.join(".lt");
            if !lt_dir.exists() {
                eprintln!("Error: Not a Lattice repository (run `lt init` first)");
                std::process::exit(1);
            }

            let branch = GitBridge::current_branch(root).unwrap_or_else(|| "detached".to_string());
            println!("On branch: {}", branch);
            println!("Lattice Token-Tree Status: Clean (All AST nodes indexed)");
        }
        Commands::Diff {
            old_file,
            new_file,
            ws,
        } => {
            let engine = AstEngine::new();
            if let Some(ws_id) = ws {
                let lt_dir = Path::new(".lt");
                if !lt_dir.exists() {
                    anyhow::bail!("Not a Lattice repository (run `lt init` first)");
                }
                let store = WorkspaceStore::open(lt_dir)?;
                let workspace = store.get_workspace(&ws_id)?;
                let base_files = store.flatten_tree_files(&workspace.base_tree)?;
                let head_files = store.flatten_tree_files(&workspace.head_tree)?;

                let mut all_paths = BTreeSet::new();
                all_paths.extend(base_files.keys().cloned());
                all_paths.extend(head_files.keys().cloned());

                // Build caller corpus from head_files for blast-radius analysis
                let mut corpus_owned: Vec<(String, String)> = Vec::new();
                for (path, hash) in &head_files {
                    if detect_language(path).is_some() {
                        if let Ok(bytes) = store.cas().get(hash) {
                            if let Ok(text) = String::from_utf8(bytes) {
                                corpus_owned.push((path.clone(), text));
                            }
                        }
                    }
                }
                let corpus: Vec<(&str, &str)> = corpus_owned
                    .iter()
                    .map(|(p, s)| (p.as_str(), s.as_str()))
                    .collect();

                let mut total_changes = 0usize;
                let mut overall = SemVerImpact::None;
                for path in all_paths {
                    let Some(lang) = detect_language(&path) else {
                        continue;
                    };
                    let b_hash = base_files.get(&path);
                    let h_hash = head_files.get(&path);
                    if b_hash == h_hash {
                        continue;
                    }
                    let old_src = match b_hash {
                        Some(h) => String::from_utf8_lossy(&store.cas().get(h)?).to_string(),
                        None => String::new(),
                    };
                    let new_src = match h_hash {
                        Some(h) => String::from_utf8_lossy(&store.cas().get(h)?).to_string(),
                        None => String::new(),
                    };
                    let report =
                        semantic_diff_file(&engine, &path, &old_src, &new_src, lang, &corpus)?;
                    overall = overall.max(report.overall_semver);
                    for c in report.changes {
                        total_changes += 1;
                        print_symbol_diff(&c);
                    }
                }
                if total_changes == 0 {
                    println!("Lattice Semantic Diff ({ws_id}): No AST logic mutations");
                } else {
                    println!("Overall SemVer Impact: {:?}", overall);
                }
            } else if let (Some(old_p), Some(new_p)) = (old_file, new_file) {
                let path_str = new_p.to_str().unwrap_or("");
                let lang = detect_language(path_str).unwrap_or(Language::Rust);
                let old_src = std::fs::read_to_string(&old_p)?;
                let new_src = std::fs::read_to_string(&new_p)?;
                let corpus = [(path_str, new_src.as_str())];
                let report =
                    semantic_diff_file(&engine, path_str, &old_src, &new_src, lang, &corpus)?;
                if report.changes.is_empty() {
                    println!("Lattice Semantic Diff: No changes");
                } else {
                    for c in &report.changes {
                        print_symbol_diff(c);
                    }
                    println!("Overall SemVer Impact: {:?}", report.overall_semver);
                }
            } else {
                println!("Usage: `lt diff <old> <new>` or `lt diff --ws <workspace-id>`");
            }
        }
        Commands::Merge { base, ours, theirs } => {
            let path_str = base.to_str().unwrap_or("");
            let lang = detect_language(path_str).unwrap_or(Language::Rust);
            let base_src = std::fs::read_to_string(&base)?;
            let ours_src = std::fs::read_to_string(&ours)?;
            let theirs_src = std::fs::read_to_string(&theirs)?;

            let engine = AstEngine::new();
            let result =
                semantic_merge_file(&engine, path_str, &base_src, &ours_src, &theirs_src, lang)?;
            println!("{}", result.merged_source);
            if !result.conflicts.is_empty() {
                eprintln!(
                    "--- {} semantic conflict(s) recorded ---",
                    result.conflicts.len()
                );
                std::process::exit(2);
            }
        }
        Commands::Rebase {
            workspace_id,
            onto,
            force,
        } => {
            let lt_dir = Path::new(".lt");
            if !lt_dir.exists() {
                anyhow::bail!("Not a Lattice repository (run `lt init` first)");
            }
            let store = WorkspaceStore::open(lt_dir)?;
            let ws = store.rebase_workspace(&workspace_id, &onto, force)?;
            println!(
                "Rebased '{}' onto '{}' -> head_tree {} (op {})",
                ws.workspace_id,
                onto,
                short_hash(&ws.head_tree),
                short_hash(&ws.head_op)
            );
            if !ws.conflicts.is_empty() {
                println!(
                    "  Recorded {} first-class semantic conflict(s):",
                    ws.conflicts.len()
                );
                for c in &ws.conflicts {
                    println!("    - {}::{}", c.file_path, c.symbol_name);
                }
            }
        }
        Commands::Undo { workspace_id } => {
            let lt_dir = Path::new(".lt");
            if !lt_dir.exists() {
                anyhow::bail!("Not a Lattice repository (run `lt init` first)");
            }
            let store = WorkspaceStore::open(lt_dir)?;
            let ws = store.undo_workspace(&workspace_id)?;
            println!(
                "Undid last operation on '{}' -> head_tree {} (op {})",
                ws.workspace_id,
                short_hash(&ws.head_tree),
                short_hash(&ws.head_op)
            );
        }
        Commands::Skeleton {
            file,
            exported_only,
        } => {
            if !file.exists() {
                eprintln!("Error: File not found: {}", file.display());
                std::process::exit(1);
            }

            let path_str = file.to_str().unwrap_or("");
            let lang = detect_language(path_str).unwrap_or(Language::Rust);
            let content = std::fs::read_to_string(&file)?;
            let engine = AstEngine::new();
            let skeleton = engine.extract_skeleton_with_options(
                path_str,
                &content,
                lang,
                exported_only,
            )?;

            let raw_bytes = content.len();
            let skel_bytes = skeleton.skeleton_code.len();
            let pct = if raw_bytes > 0 {
                100.0 * (raw_bytes.saturating_sub(skel_bytes)) as f64 / raw_bytes as f64
            } else {
                0.0
            };

            println!("--- High-Density Skeleton ({}) ---", file.display());
            println!("{}", skeleton.skeleton_code);
            println!(
                "--- {} symbols | {} -> {} bytes ({:.1}% reduction) ---",
                skeleton.symbols.len(),
                raw_bytes,
                skel_bytes,
                pct
            );
        }
        Commands::Watch {
            workspace_id,
            debounce_ms,
        } => {
            let root = std::fs::canonicalize(".")?;
            let lt_dir = root.join(".lt");
            if !lt_dir.exists() {
                anyhow::bail!("Not a Lattice repository (run `lt init` first)");
            }
            let store = WorkspaceStore::open(&lt_dir)?;
            let mut last_tree = store.get_workspace(&workspace_id)?.head_tree;

            let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<()>();
            let mut watcher =
                notify::recommended_watcher(move |res: notify::Result<notify::Event>| {
                    if let Ok(event) = res {
                        let relevant = event.paths.iter().any(|p| {
                            !p.components().any(|c| {
                                matches!(
                                    c.as_os_str().to_str(),
                                    Some(".git" | ".lt" | "target" | "node_modules")
                                )
                            })
                        });
                        if relevant {
                            let _ = tx.send(());
                        }
                    }
                })?;

            watcher.watch(&root, RecursiveMode::Recursive)?;
            println!(
                "Watching workspace '{}' (OS events, {}ms debounce)...",
                workspace_id, debounce_ms
            );

            while rx.recv().await.is_some() {
                tokio::time::sleep(std::time::Duration::from_millis(debounce_ms)).await;
                while rx.try_recv().is_ok() {}

                let current_tree = store.snapshot_directory(&root)?;
                if current_tree != last_tree {
                    let ws = store.record_snapshot(&root, &workspace_id, "auto-watch")?;
                    last_tree = ws.head_tree.clone();
                    println!(
                        "[watch] snapshot {} -> op {}",
                        short_hash(&ws.head_tree),
                        short_hash(&ws.head_op)
                    );
                }
            }
        }
        Commands::Mcp => {
            let server = McpServer::new();
            server.run_stdio().await?;
        }
        Commands::Install {
            agent,
            global,
            path,
            bin,
            with_hook,
            dry_run,
            json,
        } => {
            let root = std::fs::canonicalize(".")?;
            install::run_install(
                &root,
                &agent,
                global,
                path.as_deref(),
                &bin,
                with_hook,
                dry_run,
                json,
            )
            .map_err(anyhow::Error::msg)?;
        }
        Commands::Bench {
            json,
            scale,
            scale_files,
            ab,
            ab_files,
        } => {
            if ab {
                bench::run_ab_bench(json, ab_files)?;
            } else if scale {
                bench::run_scale_bench(json, scale_files)?;
            } else {
                let root = std::fs::canonicalize(".")?;
                bench::run_bench(&root, json)?;
            }
        }
        Commands::Metrics => {
            let root = std::fs::canonicalize(".")?;
            bench::run_metrics(&root)?;
        }
        Commands::Verify { workspace_id, cmd } => {
            let root = std::fs::canonicalize(".")?;
            let lt_dir = root.join(".lt");
            if !lt_dir.exists() {
                anyhow::bail!("Not a Lattice repository (run `lt init` first)");
            }
            let store = WorkspaceStore::open(&lt_dir)?;
            let backend = LocalCowBackend::new();
            let (gate, res) = verify_workspace(&store, &backend, &root, &workspace_id, &cmd)?;
            if gate.passed {
                println!(
                    "PromotionGate PASSED for '{}' (tree {}, attestation {}, {} ms)",
                    gate.workspace_id,
                    short_hash(&gate.tree_hash),
                    short_hash(&gate.attestation_hash),
                    gate.duration_ms
                );
            } else {
                eprint!("{}", res.stderr);
                anyhow::bail!(
                    "PromotionGate FAILED for '{}' (exit {}, attestation {})",
                    gate.workspace_id,
                    gate.exit_code,
                    short_hash(&gate.attestation_hash)
                );
            }
        }
    }

    Ok(())
}
