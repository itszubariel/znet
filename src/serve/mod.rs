mod assets;
pub mod tracker;

use axum::{
    extract::{ Query, State, WebSocketUpgrade, ws::{ Message, WebSocket } },
    http::{ header, HeaderMap, StatusCode },
    response::{ IntoResponse, Response },
    routing::get,
    Router,
    Json,
};
use futures_util::{ SinkExt, StreamExt };
use serde::Deserialize;
use std::net::{ IpAddr, SocketAddr };
use std::path::PathBuf;
use std::sync::{ Arc, Mutex, MutexGuard };
use std::time::Duration;
use tokio::sync::broadcast;

use crate::db::Database;
use crate::scanner::types::{ Device, DeviceEvent, DeviceRecord, ScanResult, ServerMessage };
use tracker::Tracker;

const MISS_LIMIT: u32 = 3;
const SNAPSHOT_EVENTS: usize = 200;
const DEFAULT_EVENTS: usize = 100;
const MAX_EVENTS: usize = 1000;

struct Shared {
    db: Database,
    tracker: Tracker,
    error: Option<String>,
}

impl Shared {
    fn online_devices(&self) -> Result<Vec<Device>, String> {
        let records = self.db.get_all_devices()?;
        Ok(
            records
                .into_iter()
                .filter(|d| self.tracker.is_online(&d.mac))
                .map(Device::from)
                .collect()
        )
    }
}

#[derive(Clone)]
pub struct AppState {
    shared: Arc<Mutex<Shared>>,
    broadcast_tx: broadcast::Sender<String>,
}

impl AppState {
    pub fn new(db: Database) -> Result<Self, String> {
        let tracker = Tracker::new(MISS_LIMIT, db.get_joined_macs()?);
        let (broadcast_tx, _) = broadcast::channel(256);
        Ok(AppState {
            shared: Arc::new(Mutex::new(Shared { db, tracker, error: None })),
            broadcast_tx,
        })
    }

    fn lock(&self) -> MutexGuard<'_, Shared> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn send(&self, message: &ServerMessage) {
        let _ = self.broadcast_tx.send(encode(message));
    }

    pub fn handle_scan(&self, outcome: Result<ScanResult, String>) {
        let mut shared = self.lock();
        let Shared { db, tracker, error } = &mut *shared;

        let applied = outcome.and_then(|result| tracker.apply_scan(db, &result.devices));
        let events = match applied {
            Ok(events) => events,
            Err(message) => {
                tracing::error!("Scan failed: {}", message);
                *error = Some(message.clone());
                self.send(&(ServerMessage::Error { message }));
                return;
            }
        };
        *error = None;

        for event in events {
            tracing::info!(
                "{}: {} ({}) at {}",
                event.event_type.to_uppercase(),
                event.hostname,
                event.mac,
                event.ip
            );
            self.send(&(ServerMessage::Event { event }));
        }
        match shared.online_devices() {
            Ok(devices) => self.send(&(ServerMessage::Devices { devices })),
            Err(e) => tracing::error!("Failed to read online devices: {}", e),
        }
    }

    fn subscribe(&self) -> Result<(ServerMessage, broadcast::Receiver<String>), String> {
        let shared = self.lock();
        let snapshot = ServerMessage::Snapshot {
            devices: shared.online_devices()?,
            events: shared.db.get_events(None, SNAPSHOT_EVENTS)?,
            error: shared.error.clone(),
        };
        Ok((snapshot, self.broadcast_tx.subscribe()))
    }
}

fn encode(message: &ServerMessage) -> String {
    serde_json::to_string(message).expect("server messages always serialize")
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/", get(assets::index))
        .route("/index.html", get(assets::index))
        .route("/style.css", get(assets::style))
        .route("/znet_frontend.js", get(assets::script))
        .route("/znet_frontend_bg.wasm", get(assets::wasm))
        .route("/api/devices", get(get_devices))
        .route("/api/events", get(get_events))
        .route("/ws", get(ws_handler))
        .with_state(state)
}

pub async fn run(
    host: IpAddr,
    port: u16,
    scan_interval: u64,
    interface: Option<String>,
    db_path: PathBuf
) -> Result<(), String> {
    let state = AppState::new(Database::open(&db_path)?)?;

    let addr = SocketAddr::new(host, port);
    let listener = tokio::net::TcpListener
        ::bind(addr).await
        .map_err(|e| format!("Failed to bind {}: {}", addr, e))?;
    tracing::info!("Dashboard at http://{}", addr);
    if !host.is_loopback() {
        tracing::warn!("Listening on {}: anyone who can reach it can view the dashboard", addr);
    }

    tokio::spawn(run_scan_loop(state.clone(), interface, Duration::from_secs(scan_interval)));

    axum::serve(listener, router(state)).await.map_err(|e| format!("Server error: {}", e))
}

async fn run_scan_loop(state: AppState, interface: Option<String>, interval: Duration) {
    loop {
        let state = state.clone();
        let interface = interface.clone();
        let scan = tokio::task::spawn_blocking(move || {
            state.handle_scan(crate::scanner::scan(interface.as_deref()));
        });
        if let Err(e) = scan.await {
            tracing::error!("Scan task crashed: {}", e);
        }
        tokio::time::sleep(interval).await;
    }
}

fn internal_error(e: String) -> StatusCode {
    tracing::error!("Request failed: {}", e);
    StatusCode::INTERNAL_SERVER_ERROR
}

async fn get_devices(State(state): State<AppState>) -> Result<Json<Vec<DeviceRecord>>, StatusCode> {
    state.lock().db.get_all_devices().map(Json).map_err(internal_error)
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
    state.lock().db.get_events(mac.as_deref(), limit).map(Json).map_err(internal_error)
}

pub fn is_same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN) else {
        return true;
    };
    let origin_host = origin
        .to_str()
        .ok()
        .and_then(|o| o.split_once("://"))
        .map(|(_, host)| host);
    let host = headers.get(header::HOST).and_then(|h| h.to_str().ok());
    origin_host.is_some() && origin_host == host
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    headers: HeaderMap,
    State(state): State<AppState>
) -> Response {
    if !is_same_origin(&headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    ws.on_upgrade(|socket| handle_ws(socket, state))
}

async fn handle_ws(socket: WebSocket, state: AppState) {
    let (snapshot, mut updates) = match state.subscribe() {
        Ok(subscription) => subscription,
        Err(e) => {
            tracing::error!("Failed to build snapshot: {}", e);
            return;
        }
    };
    let (mut sender, mut receiver) = socket.split();
    if sender.send(Message::Text(encode(&snapshot))).await.is_err() {
        return;
    }

    loop {
        tokio::select! {
            update = updates.recv() => match update {
                Ok(text) => {
                    if sender.send(Message::Text(text)).await.is_err() {
                        break;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => {}
                Err(broadcast::error::RecvError::Closed) => {
                    break;
                }
            },
            incoming = receiver.next() => match incoming {
                Some(Ok(_)) => {}
                _ => {
                    break;
                }
            }
        }
    }
}
