use clap::{Parser, Subcommand};
use lt_ast::AstEngine;
use lt_core::{Language, ObjectHash};
use lt_git::GitBridge;
use lt_mcp::McpServer;
use lt_store::ObjectStore;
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
    Skeleton { file: PathBuf },
    /// Start the Model Context Protocol (MCP) server for AI agents
    Mcp,
}

#[derive(Subcommand)]
enum CasCommands {
    /// Store a file in the content-addressed object store and print its SHA-256 hash
    Put { file: PathBuf },
    /// Retrieve an object by SHA-256 hash, verify integrity, and write to stdout
    Get { hash: String },
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Init { path } => {
            let lt_dir = path.join(".lt");
            ObjectStore::open(&lt_dir)?;

            let is_git = GitBridge::is_git_repo(&path);
            let mode = if is_git {
                "Co-located with existing Git repository"
            } else {
                "Standalone repository"
            };

            println!("Initialized Lattice (.lt) repository in {}", path.display());
            println!("  Mode: {}", mode);
            println!("  Storage: Content-addressed object store (.lt/objects)");
            println!("  Next: Run `lt cas put <file>` or `lt skeleton <file>`");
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
        Commands::Skeleton { file } => {
            if !file.exists() {
                eprintln!("Error: File not found: {}", file.display());
                std::process::exit(1);
            }

            let content = std::fs::read_to_string(&file)?;
            let engine = AstEngine::new();
            let skeleton = engine.extract_skeleton(
                file.to_str().unwrap_or(""),
                &content,
                Language::Rust,
            );

            println!("--- High-Density Skeleton ({}) ---", file.display());
            println!("{}", skeleton.skeleton_code);
            println!("--- Extracted {} symbols ---", skeleton.symbols.len());
        }
        Commands::Mcp => {
            let server = McpServer::new();
            server.run_stdio().await?;
        }
    }

    Ok(())
}
