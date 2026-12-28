pub mod tracker;

use axum::{
    extract::{ Query, State, ws::{ Message, WebSocket } },
    http::StatusCode,
    routing::get,
    Router,
    Json,
};
use futures_util::{ SinkExt, StreamExt };
use serde::Deserialize;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{ Arc, Mutex };
use tokio::sync::broadcast;
use tower_http::services::{ ServeDir, ServeFile };

use crate::db::Database;
use crate::scanner::types::{ Device, DeviceEvent, DeviceRecord };

const DEFAULT_EVENTS: usize = 100;
const MAX_EVENTS: usize = 1000;

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Mutex<Database>>,
    pub broadcast_tx: broadcast::Sender<String>,
    pub online_macs: Arc<Mutex<std::collections::HashSet<String>>>,
}

pub async fn run(port: u16, scan_interval: u64, db_path: PathBuf) -> Result<(), String> {
    let db = Database::open(&db_path).map_err(|e| e)?;
    let db = Arc::new(Mutex::new(db));

    let (broadcast_tx, _) = broadcast::channel::<String>(256);

    let scan_db = db.clone();
    let scan_broadcast = broadcast_tx.clone();
    let scan_online = Arc::new(Mutex::new(std::collections::HashSet::new()));
    let state = AppState {
        db: db.clone(),
        broadcast_tx: broadcast_tx.clone(),
        online_macs: scan_online.clone(),
    };

    let dist_path = PathBuf::from("frontend/dist");

    let app = Router::new()
        .route("/api/devices", get(get_devices))
        .route("/api/events", get(get_events))
        .route("/ws", get(ws_handler))
        .route_service("/", ServeFile::new(dist_path.join("index.html")))
        .fallback_service(ServeDir::new(dist_path))
        .with_state(state);

    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    tracing::info!("Dashboard at http://localhost:{}", port);

    let listener = tokio::net::TcpListener
        ::bind(addr).await
        .map_err(|e| format!("Failed to bind port {}: {}", port, e))?;

    tokio::spawn(async move {
        run_scan_loop(scan_db, scan_broadcast, scan_online, scan_interval).await;
    });

    axum::serve(listener, app).await.map_err(|e| format!("Server error: {}", e))
}

async fn run_scan_loop(
    db: Arc<Mutex<Database>>,
    broadcast_tx: broadcast::Sender<String>,
    online_macs: Arc<Mutex<std::collections::HashSet<String>>>,
    interval_secs: u64
) {
    let vendor_db = &*crate::scanner::VENDOR_DB;
    let mut known_devices: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut offline_devices: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut first_scan = true;

    loop {
        match crate::scanner::arp::scan(vendor_db) {
            Ok(result) => {
                let mut current_macs = std::collections::HashSet::new();

                for device in &result.devices {
                    current_macs.insert(device.mac.clone());
                    let is_new = {
                        let db = db.lock().unwrap();
                        db.upsert_device(device).unwrap_or(false)
                    };

                    if first_scan || is_new || offline_devices.remove(&device.mac) {
                        let event =
                            serde_json::json!({
                            "type": "join",
                            "device": device
                        });
                        let _ = broadcast_tx.send(event.to_string());
                        tracing::info!("JOIN: {} ({})", device.hostname, device.mac);
                    }
                }

                for mac in &known_devices {
                    if !current_macs.contains(mac) {
                        let info = {
                            let db = db.lock().unwrap();
                            db.conn
                                .query_row(
                                    "SELECT ip, hostname, vendor FROM devices WHERE mac = ?1",
                                    rusqlite::params![mac],
                                    |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                                )
                                .ok()
                        };
                        if let Some((ip, hostname, vendor)) = info {
                            let device = Device {
                                ip,
                                mac: mac.clone(),
                                hostname,
                                vendor,
                            };
                            {
                                let db = db.lock().unwrap();
                                let _ = db.record_event(&device, "leave");
                                let _ = db.mark_device_offline(mac);
                            }
                            let event =
                                serde_json::json!({
                                "type": "leave",
                                "device": device
                            });
                            let _ = broadcast_tx.send(event.to_string());
                            offline_devices.insert(mac.clone());
                            tracing::info!("LEAVE: {}", mac);
                        }
                    }
                }

                *online_macs.lock().unwrap() = current_macs.clone();
                known_devices = current_macs;
                first_scan = false;
            }
            Err(e) => {
                tracing::error!("Scan failed: {}", e);
            }
        }

        tokio::time::sleep(tokio::time::Duration::from_secs(interval_secs)).await;
    }
}

async fn get_devices(State(state): State<AppState>) -> Result<Json<Vec<DeviceRecord>>, StatusCode> {
    let db = state.db.lock().unwrap();
    db.get_all_devices()
        .map(Json)
        .map_err(|e| {
            tracing::error!("get_devices: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR
        })
}

#[derive(Deserialize)]
struct EventQuery {
    mac: Option<String>,
    limit: Option<usize>,
}

async fn get_events(
    State(state): State<AppState>,
    Query(query): Query<EventQuery>
) -> Result<Json<Vec<DeviceEvent>>, StatusCode> {
    let mac = query.mac.map(|m| m.to_lowercase());
    let limit = query.limit.unwrap_or(DEFAULT_EVENTS).min(MAX_EVENTS);
    let db = state.db.lock().unwrap();
    db.get_events(mac.as_deref(), limit)
        .map(Json)
        .map_err(|e| {
            tracing::error!("get_events: {}", e);
            StatusCode::INTERNAL_SERVER_ERROR
        })
}

async fn ws_handler(
    ws: axum::extract::WebSocketUpgrade,
    State(state): State<AppState>
) -> axum::response::Response {
    ws.on_upgrade(|socket| handle_ws(socket, state))
}

async fn handle_ws(socket: WebSocket, state: AppState) {
    let mut rx = state.broadcast_tx.subscribe();

    let (mut sender, mut receiver) = socket.split();

    let devices = {
        let online = state.online_macs.lock().unwrap().clone();
        if online.is_empty() {
            vec![]
        } else {
            let db = state.db.lock().unwrap();
            db.get_all_devices()
                .unwrap_or_default()
                .into_iter()
                .filter(|d| online.contains(&d.mac))
                .collect()
        }
    };
    let snapshot = serde_json::json!({
        "type": "snapshot",
        "devices": devices
    });
    if sender.send(Message::Text(snapshot.to_string().into())).await.is_err() {
        return;
    }

    let mut send_task = tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(msg) => {
                    if sender.send(Message::Text(msg.into())).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {
                    continue;
                }
                Err(_) => {
                    break;
                }
            }
        }
    });

    let mut recv_task = tokio::spawn(async move {
        while let Some(Ok(_)) = receiver.next().await {}
    });

    tokio::select! {
        _ = &mut send_task => recv_task.abort(),
        _ = &mut recv_task => send_task.abort(),
    }
}
