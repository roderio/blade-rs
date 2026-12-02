use clap::Parser;

/// Fast, Node-free Laravel Blade linter and formatter.
#[derive(Parser)]
#[command(name = "blade", version)]
struct Cli {}

fn main() {
    Cli::parse();
}
