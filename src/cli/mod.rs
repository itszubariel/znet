pub mod table;

use std::net::IpAddr;
use std::path::PathBuf;

use crate::scanner;

pub fn run_scan(interface: Option<&str>, json: bool) {
    let result = scanner::scan(interface).unwrap_or_else(|e| fail(&e));
    if json {
        match serde_json::to_string_pretty(&result) {
            Ok(out) => println!("{}", out),
            Err(e) => fail(&e.to_string()),
        }
    } else {
        table::print_scan_result(&result);
    }
}

pub async fn run_serve(host: IpAddr, port: u16, interval: u64, interface: Option<String>) {
    let db_path = data_dir().unwrap_or_else(|e| fail(&e)).join("znet.db");
    tracing::info!("Database: {}", db_path.display());

    if let Err(e) = crate::serve::run(host, port, interval, interface, db_path).await {
        fail(&e);
    }
}

fn fail(message: &str) -> ! {
    eprintln!("Error: {}", message);
    std::process::exit(1);
}

fn data_dir() -> Result<PathBuf, String> {
    let dir = dirs
        ::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("znet");
    std::fs
        ::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create {}: {}", dir.display(), e))?;
    Ok(dir)
}
