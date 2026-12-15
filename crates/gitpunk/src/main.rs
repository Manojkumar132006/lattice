use clap::{Parser, Subcommand};
use gitpunk::GitpunkServer;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "gitpunk")]
#[command(about = "gitpunk: Hosted code & Company-Wide Context Graph harness for Lattice")]
#[command(version)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Start the gitpunk HTTP + Context Graph server
    Serve {
        #[arg(long, default_value = "127.0.0.1:7432")]
        addr: String,
        #[arg(long, default_value = ".gitpunk")]
        data_dir: PathBuf,
    },
    /// Ingest a repository push (used by git post-receive hooks)
    Ingest {
        #[arg(long)]
        repo_id: String,
        #[arg(long)]
        repo_path: PathBuf,
        #[arg(long, default_value = ".gitpunk")]
        data_dir: PathBuf,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    match cli.command {
        Commands::Serve { addr, data_dir } => {
            let srv = GitpunkServer::new(&data_dir)?;
            println!("gitpunk listening on http://{addr} (data: {})", data_dir.display());
            srv.serve(&addr).await?;
        }
        Commands::Ingest {
            repo_id,
            repo_path,
            data_dir,
        } => {
            let srv = GitpunkServer::new(&data_dir)?;
            let summary = srv.ingest_repo_push(&repo_id, &repo_path)?;
            println!(
                "Ingested '{repo_id}' via {} ({} symbols, {} edges)",
                summary.source, summary.symbols_count, summary.edges_count
            );
        }
    }
    Ok(())
}
