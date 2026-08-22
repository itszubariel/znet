pub mod table;

use std::path::PathBuf;

use crate::scanner;

pub fn run_scan() {
    match scanner::scan() {
        Ok(result) => table::print_scan_result(&result),
        Err(e) => {
            eprintln!("Error: {}", e);
            std::process::exit(1);
        }
    }
}

pub async fn run_serve(port: u16, interval: u64) {
    let db_path = data_dir().join("znet.db");
    tracing::info!("Database: {}", db_path.display());

    if let Err(e) = crate::serve::run(port, interval, db_path).await {
        eprintln!("Error: {}", e);
        std::process::exit(1);
    }
}

fn data_dir() -> PathBuf {
    let dir = dirs
        ::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("znet");
    std::fs::create_dir_all(&dir).ok();
    dir
}
