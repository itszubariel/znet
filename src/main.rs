use clap::{ Parser, Subcommand };

use znet::cli;

#[derive(Parser)]
#[command(name = "znet", version, about = "Local network device scanner + live visualizer")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// One-shot scan of the local network, prints device table
    Scan,
    /// Run continuous scan loop and serve live web dashboard
    Serve {
        #[arg(long, default_value_t = 3000)]
        port: u16,
        #[arg(long, default_value_t = 5)]
        interval: u64,
    },
}

#[tokio::main]
async fn main() {
    tracing_subscriber
        ::fmt()
        .with_target(false)
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter
                ::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"))
        )
        .init();

    let cli = Cli::parse();

    match cli.command {
        Commands::Scan => cli::run_scan(),
        Commands::Serve { port, interval } => {
            cli::run_serve(port, interval).await;
        }
    }
}
