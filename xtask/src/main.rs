//! Developer tasks for blade-rs. Run with `cargo xtask <command>`.

mod collect;
mod fetch;
mod playground;
mod sources;

use std::path::{Path, PathBuf};

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "xtask")]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Fetch the real-world Blade corpus listed in corpus/sources.toml.
    Corpus {
        /// Only count the files already fetched.
        #[arg(long)]
        stats: bool,
    },
    /// Build the WASM playground into playground/pkg.
    Playground,
}

fn main() -> anyhow::Result<()> {
    match Cli::parse().command {
        Cmd::Corpus { stats } => corpus(stats),
        Cmd::Playground => playground::run(&workspace_root()),
    }
}

fn corpus(stats: bool) -> anyhow::Result<()> {
    let corpus = workspace_root().join("corpus");
    let sources = sources::load_sources(&corpus.join("sources.toml"))?;
    let mut total = 0;
    for source in &sources {
        let dest = corpus.join("files").join(&source.name);
        let n = if stats {
            count_blade_files(&dest)
        } else {
            let checkout = fetch::ensure_checkout(source, &corpus.join(".cache"))?;
            collect::collect_blade_files(&checkout, &source.include, &dest)?
        };
        println!("{}: {n} files", source.name);
        total += n;
    }
    println!("total: {total} files from {} sources", sources.len());
    Ok(())
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("xtask lives inside the workspace")
        .to_path_buf()
}

fn count_blade_files(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .map(|e| e.path())
        .map(|p| {
            if p.is_dir() {
                count_blade_files(&p)
            } else {
                usize::from(p.to_string_lossy().ends_with(".blade.php"))
            }
        })
        .sum()
}
