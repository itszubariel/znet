use axum::body::{ to_bytes, Body };
use axum::http::{ header, HeaderMap, Request, StatusCode };
use tower::ServiceExt;
use znet::db::Database;
use znet::scanner::types::{ Device, DeviceEvent, DeviceRecord, ScanResult };
use znet::serve::{ is_same_origin, router, AppState };

fn make_state(name: &str) -> AppState {
    let path = std::env::temp_dir().join(format!("znet_serve_{}.db", name));
    std::fs::remove_file(&path).ok();
    AppState::new(Database::open(&path).unwrap()).unwrap()
}

fn scan_of(macs: &[&str]) -> Result<ScanResult, String> {
    Ok(ScanResult {
        interface: "eth0".to_string(),
        subnet: "192.168.1.0/24".to_string(),
        devices: macs
            .iter()
            .enumerate()
            .map(|(i, mac)| Device {
                ip: format!("192.168.1.{}", i + 2),
                mac: mac.to_string(),
                hostname: "host".to_string(),
                vendor: "vendor".to_string(),
            })
            .collect(),
    })
}

async fn get(state: &AppState, uri: &str) -> (StatusCode, HeaderMap, Vec<u8>) {
    let request = Request::builder().uri(uri).body(Body::empty()).unwrap();
    let response = router(state.clone()).oneshot(request).await.unwrap();
    let (parts, body) = response.into_parts();
    let bytes = to_bytes(body, usize::MAX).await.unwrap();
    (parts.status, parts.headers, bytes.to_vec())
}

#[tokio::test]
async fn api_returns_scanned_devices_and_events() {
    let state = make_state("api");
    state.handle_scan(scan_of(&["aa:00", "bb:00"]));

    let (status, _, body) = get(&state, "/api/devices").await;
    assert_eq!(status, StatusCode::OK);
    let devices: Vec<DeviceRecord> = serde_json::from_slice(&body).unwrap();
    assert_eq!(devices.len(), 2);

    let (_, _, body) = get(&state, "/api/events?limit=1").await;
    let events: Vec<DeviceEvent> = serde_json::from_slice(&body).unwrap();
    assert_eq!(events.len(), 1);

    let (_, _, body) = get(&state, "/api/events?mac=AA:00").await;
    let events: Vec<DeviceEvent> = serde_json::from_slice(&body).unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].mac, "aa:00");
}

#[tokio::test]
async fn invalid_limit_is_rejected() {
    let state = make_state("limit");
    assert_eq!(get(&state, "/api/events?limit=abc").await.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn stylesheet_is_embedded() {
    let state = make_state("assets");
    let (status, headers, body) = get(&state, "/style.css").await;
    assert_eq!(status, StatusCode::OK);
    assert!(headers[header::CONTENT_TYPE].to_str().unwrap().starts_with("text/css"));
    assert!(!body.is_empty());
}

#[test]
fn websocket_origin_must_match_host() {
    let headers = |origin: Option<&str>| {
        let mut map = HeaderMap::new();
        map.insert(header::HOST, "localhost:3000".parse().unwrap());
        if let Some(origin) = origin {
            map.insert(header::ORIGIN, origin.parse().unwrap());
        }
        map
    };
    assert!(is_same_origin(&headers(None)));
    assert!(is_same_origin(&headers(Some("http://localhost:3000"))));
    assert!(!is_same_origin(&headers(Some("https://evil.example"))));
    assert!(!is_same_origin(&headers(Some("null"))));
}
