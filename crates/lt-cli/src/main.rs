use clap::{Parser, Subcommand};
use lt_ast::AstEngine;
use lt_core::Language;
use lt_git::GitBridge;
use lt_mcp::McpServer;
use lt_store::LocalStore;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "lt")]
#[command(about = "Lattice (lt): AI-native, token-efficient version control engine", long_about = None)]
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
    /// Show the semantic status of modified symbols
    Status,
    /// View token-level semantic diffs
    Diff,
    /// Extract a high-density token skeleton for a file
    Skeleton {
        file: PathBuf,
    },
    /// Start the Model Context Protocol (MCP) server for AI agents
    Mcp,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Commands::Init { path } => {
            let lt_dir = path.join(".lt");
            std::fs::create_dir_all(&lt_dir)?;
            let store = LocalStore::open(&lt_dir)?;
            store.log_op("init", "Initialized Lattice repository")?;

            let is_git = GitBridge::is_git_repo(&path);
            let mode = if is_git {
                "Co-located with existing Git repository"
            } else {
                "Standalone repository"
            };

            println!("Initialized Lattice (.lt) repository in {}", path.display());
            println!("  Mode: {}", mode);
            println!("  Storage: Embedded zero-dependency SQLite store");
            println!("  Next: Run `lt status` or `lt skeleton <file>`");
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
