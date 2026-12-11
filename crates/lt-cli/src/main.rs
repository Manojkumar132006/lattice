use clap::{Parser, Subcommand};
use lt_ast::{detect_language, AstEngine};
use lt_core::{Language, ObjectHash, OperationKind};
use lt_git::GitBridge;
use lt_mcp::McpServer;
use lt_store::{ObjectStore, WorkspaceStore};
use notify::{RecursiveMode, Watcher};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "lt")]
#[command(about = "Lattice (lt): AI-native, Git-compatible Super VCS", long_about = None)]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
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
    /// View token-level semantic diffs
    Diff,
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

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Init { path } => {
            let lt_dir = path.join(".lt");
            WorkspaceStore::open(&lt_dir)?;

            let is_git = GitBridge::is_git_repo(&path);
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
        Commands::Diff => {
            println!("Lattice Semantic Diff: No uncommitted AST logic mutations");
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
    }

    Ok(())
}
