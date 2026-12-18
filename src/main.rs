use std::io::IsTerminal;

use clap::{ArgAction, Parser};

#[derive(Parser, Debug)]
#[command(
    name = "k8shh",
    version,
    disable_version_flag = true,
    about = "Interactive Kubernetes secret editor (Ratatui TUI).",
    long_about = "Reads your default kubeconfig (same as kubectl). Pick a context, namespace,\nand secret, then edit entries. Nothing is written to the cluster until you\nconfirm the diff on Save."
)]
struct Cli {
    /// Print version
    #[arg(short = 'v', long = "version", action = ArgAction::Version)]
    version: (),

    /// Run with an in-memory mock cluster (offline development & testing)
    #[arg(long)]
    mock: bool,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    if !std::io::stdout().is_terminal() {
        eprintln!("k8shh requires an interactive terminal (TTY).");
        std::process::exit(1);
    }
    k8shh::app::run_with_options(cli.mock).await
}
