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
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _cli = Cli::parse();
    k8shh::app::run().await
}
