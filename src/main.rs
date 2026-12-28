use std::net::{ IpAddr, Ipv4Addr };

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
    #[command(about = "One-shot scan of the local network, prints device table")]
    Scan {
        #[arg(long, help = "Network interface to scan (default: the one with the default route)")]
        interface: Option<String>,
        #[arg(long, help = "Print the result as JSON")]
        json: bool,
    },
    #[command(about = "Run continuous scan loop and serve live web dashboard")]
    Serve {
        #[arg(
            long,
            default_value_t = IpAddr::V4(Ipv4Addr::LOCALHOST),
            help = "Address to listen on; 0.0.0.0 exposes the dashboard to the whole network"
        )]
        host: IpAddr,
        #[arg(long, default_value_t = 3000, help = "Dashboard port")]
        port: u16,
        #[arg(
            long,
            default_value_t = 5,
            value_parser = clap::value_parser!(u64).range(1..=86400),
            help = "Seconds to wait between scans"
        )]
        interval: u64,
        #[arg(long, help = "Network interface to scan (default: the one with the default route)")]
        interface: Option<String>,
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

    match Cli::parse().command {
        Commands::Scan { interface, json } => cli::run_scan(interface.as_deref(), json),
        Commands::Serve { host, port, interval, interface } => {
            cli::run_serve(host, port, interval, interface).await;
        }
    }
}
