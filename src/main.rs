use anyhow::Result;
use clap::{Parser, Subcommand};
use model_catalog::{catalog, fetch};
use std::path::PathBuf;

#[derive(Parser)]
#[command(version = env!("CARGO_PKG_VERSION_MAJOR"), about = "Collect and build a model metadata catalog")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Collect the registered requests, or retry incomplete requests in the same batch.
    Fetch {
        #[arg(long, default_value = "config/registry.json")]
        registry: PathBuf,
        #[arg(long)]
        batch: PathBuf,
    },
    /// Build and atomically install a checked SQLite file from the local capture.
    Build {
        #[arg(long)]
        batch: PathBuf,
        #[arg(long)]
        output: PathBuf,
        #[arg(long)]
        registry: Option<PathBuf>,
    },
    /// Check a standalone catalog, including format, integrity, foreign keys and dictionary.
    Verify {
        #[arg(long)]
        catalog: PathBuf,
    },
}
fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Fetch { registry, batch } => fetch::collect(&registry, &batch),
        Command::Build {
            batch,
            output,
            registry,
        } => catalog::build(&batch, &output, registry.as_deref()),
        Command::Verify { catalog: db } => catalog::verify(&db),
    }
}
