use znet::db::Database;
use znet::scanner::types::{ Device, DeviceEvent, DeviceRecord };

fn make_db(name: &str) -> Database {
    let mut path = std::env::temp_dir();
    path.push(format!("znet_test_{}.db", name));
    std::fs::remove_file(&path).ok();
    Database::open(&path).expect("Failed to create test DB")
}

fn make_device(mac: &str, ip: &str, hostname: &str, vendor: &str) -> Device {
    Device {
        ip: ip.to_string(),
        mac: mac.to_string(),
        hostname: hostname.to_string(),
        vendor: vendor.to_string(),
    }
}

#[test]
fn schema_creation() {
    let db = make_db("schema");
    let device_count: i64 = db.conn
        .query_row("SELECT COUNT(*) FROM devices", [], |row| row.get(0))
        .expect("devices table should exist");
    let event_count: i64 = db.conn
        .query_row("SELECT COUNT(*) FROM events", [], |row| row.get(0))
        .expect("events table should exist");
    assert_eq!(device_count, 0);
    assert_eq!(event_count, 0);
}

#[test]
fn upsert_new_device() {
    let db = make_db("upsert_new");
    let device = make_device("AA:BB:CC:DD:EE:01", "192.168.1.10", "laptop", "Apple");
    let is_new = db.upsert_device(&device).expect("upsert should succeed");
    assert!(is_new);
}

#[test]
fn upsert_existing_device_updates() {
    let db = make_db("upsert_update");
    let mac = "AA:BB:CC:DD:EE:02";
    let first = make_device(mac, "192.168.1.11", "old-hostname", "Intel");
    let is_new = db.upsert_device(&first).expect("first upsert should succeed");
    assert!(is_new);

    let second = make_device(mac, "192.168.1.11", "new-hostname", "Intel");
    let is_new = db.upsert_device(&second).expect("second upsert should succeed");
    assert!(!is_new);

    let updated: String = db.conn
        .query_row("SELECT hostname FROM devices WHERE mac = ?1", [mac], |row| row.get(0))
        .expect("device row should exist");
    assert_eq!(updated, "new-hostname");
}

#[test]
fn multiple_devices() {
    let db = make_db("multiple");
    let devices = [
        make_device("AA:BB:CC:DD:EE:A1", "192.168.1.20", "alpha", "Vendor A"),
        make_device("AA:BB:CC:DD:EE:A2", "192.168.1.21", "beta", "Vendor B"),
        make_device("AA:BB:CC:DD:EE:A3", "192.168.1.22", "gamma", "Vendor C"),
    ];
    for device in &devices {
        db.upsert_device(device).expect("upsert should succeed");
    }

    let all: Vec<DeviceRecord> = db.get_all_devices().expect("get_all_devices should succeed");
    assert_eq!(all.len(), 3);
}

#[test]
fn record_join_event() {
    let db = make_db("join_event");
    let device = make_device("AA:BB:CC:DD:EE:B1", "192.168.1.30", "joiner", "Netgear");
    db.record_event(&device, "join").expect("record_event should succeed");

    let events: Vec<DeviceEvent> = db.get_events(None, 10).expect("get_events should succeed");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event_type, "join");
    assert_eq!(events[0].mac, device.mac);
}

#[test]
fn record_leave_event() {
    let db = make_db("leave_event");
    let device = make_device("AA:BB:CC:DD:EE:C1", "192.168.1.31", "leaver", "TP-Link");
    db.record_event(&device, "leave").expect("record_event should succeed");

    let events: Vec<DeviceEvent> = db.get_events(None, 10).expect("get_events should succeed");
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].event_type, "leave");
    assert_eq!(events[0].mac, device.mac);
}

#[test]
fn events_ordered_by_timestamp_desc() {
    let db = make_db("event_order");
    let device = make_device("AA:BB:CC:DD:EE:D1", "192.168.1.32", "flipper", "Dell");

    db.record_event(&device, "join").expect("join 1 failed");
    std::thread::sleep(std::time::Duration::from_millis(10));
    db.record_event(&device, "leave").expect("leave failed");
    std::thread::sleep(std::time::Duration::from_millis(10));
    db.record_event(&device, "join").expect("join 2 failed");

    let events: Vec<DeviceEvent> = db.get_events(None, 10).expect("get_events should succeed");
    assert_eq!(events.len(), 3);
    assert_eq!(events[0].event_type, "join");
    assert_eq!(events[1].event_type, "leave");
    assert_eq!(events[2].event_type, "join");
    assert!(events[0].timestamp >= events[1].timestamp);
    assert!(events[1].timestamp >= events[2].timestamp);
}

#[test]
fn events_filter_by_mac() {
    let db = make_db("event_filter");
    let device_a = make_device("AA:BB:CC:DD:EE:E1", "192.168.1.33", "device-a", "Asus");
    let device_b = make_device("AA:BB:CC:DD:EE:E2", "192.168.1.34", "device-b", "Cisco");

    db.record_event(&device_a, "join").expect("event a1 failed");
    db.record_event(&device_b, "join").expect("event b1 failed");
    db.record_event(&device_a, "leave").expect("event a2 failed");

    let filtered: Vec<DeviceEvent> = db
        .get_events(Some(&device_a.mac), 10)
        .expect("get_events should succeed");
    assert_eq!(filtered.len(), 2);
    for event in &filtered {
        assert_eq!(event.mac, device_a.mac);
    }

    let unfiltered: Vec<DeviceEvent> = db.get_events(None, 10).expect("get_events should succeed");
    assert_eq!(unfiltered.len(), 3);
}

#[test]
fn events_limit() {
    let db = make_db("event_limit");
    let device = make_device("AA:BB:CC:DD:EE:F1", "192.168.1.35", "chatty", "HP");

    for _ in 0..5 {
        db.record_event(&device, "join").expect("record failed");
    }

    let limited: Vec<DeviceEvent> = db.get_events(None, 3).expect("get_events should succeed");
    assert_eq!(limited.len(), 3);

    let unlimited: Vec<DeviceEvent> = db.get_events(None, 100).expect("get_events should succeed");
    assert_eq!(unlimited.len(), 5);
}

#[test]
fn mark_device_offline() {
    let db = make_db("mark_offline");
    let device = make_device("AA:BB:CC:00:00:01", "192.168.1.36", "sleeper", "Samsung");
    db.upsert_device(&device).expect("upsert should succeed");

    let before: Vec<DeviceRecord> = db.get_all_devices().expect("get_all_devices should succeed");
    assert_eq!(before.len(), 1);
    let first_seen_before = before[0].last_seen;

    std::thread::sleep(std::time::Duration::from_millis(10));

    db.mark_device_offline(&device.mac).expect("mark_device_offline should succeed");

    let after: Vec<DeviceRecord> = db.get_all_devices().expect("get_all_devices should succeed");
    assert_eq!(after.len(), 1);
    assert!(
        after[0].last_seen > first_seen_before,
        "last_seen should be updated after mark_device_offline"
    );
    assert_eq!(after[0].first_seen, before[0].first_seen);
}

#[test]
fn get_all_devices_empty() {
    let db = make_db("empty_devices");
    let devices: Vec<DeviceRecord> = db.get_all_devices().expect("get_all_devices should succeed");
    assert!(devices.is_empty());
}

#[test]
fn upsert_preserves_first_seen() {
    let db = make_db("preserve_first_seen");
    let device = make_device("AA:BB:CC:00:00:02", "192.168.1.37", "steady", "Lenovo");

    db.upsert_device(&device).expect("first upsert should succeed");
    let after_first: Vec<DeviceRecord> = db
        .get_all_devices()
        .expect("get_all_devices should succeed");
    assert_eq!(after_first.len(), 1);
    let first_seen_initial = after_first[0].first_seen;
    let last_seen_initial = after_first[0].last_seen;

    std::thread::sleep(std::time::Duration::from_millis(10));

    db.upsert_device(&device).expect("second upsert should succeed");
    let after_second: Vec<DeviceRecord> = db
        .get_all_devices()
        .expect("get_all_devices should succeed");
    assert_eq!(after_second.len(), 1);
    assert_eq!(
        after_second[0].first_seen,
        first_seen_initial,
        "first_seen must not change on re-upsert"
    );
    assert_ne!(
        after_second[0].last_seen,
        last_seen_initial,
        "last_seen should be refreshed on re-upsert"
    );
}

#[test]
fn devices_sorted_numerically_by_ip() {
    let db = make_db("numeric_sort");
    for (mac, ip) in [("a", "192.168.1.100"), ("b", "192.168.1.20"), ("c", "192.168.1.3")] {
        db.upsert_device(&make_device(mac, ip, "h", "v")).unwrap();
    }
    let ips: Vec<String> = db
        .get_all_devices()
        .unwrap()
        .into_iter()
        .map(|d| d.ip)
        .collect();
    assert_eq!(ips, ["192.168.1.3", "192.168.1.20", "192.168.1.100"]);
}

#[test]
fn failed_lookup_keeps_known_hostname() {
    let db = make_db("keep_hostname");
    let mac = "aa:bb:cc:00:00:03";
    db.upsert_device(&make_device(mac, "192.168.1.38", "printer", "HP")).unwrap();
    db.upsert_device(&make_device(mac, "192.168.1.39", "Unknown", "HP Inc")).unwrap();

    let device = db.get_device(mac).unwrap().unwrap();
    assert_eq!(device.hostname, "printer");
    assert_eq!(device.ip, "192.168.1.39");
    assert_eq!(device.vendor, "HP Inc");
}

#[test]
fn get_device_missing_returns_none() {
    let db = make_db("missing_device");
    assert_eq!(db.get_device("aa:bb:cc:00:00:04").unwrap(), None);
}

#[test]
fn joined_macs_follow_latest_event() {
    let db = make_db("joined_macs");
    let stays = make_device("a", "192.168.1.2", "h", "v");
    let leaves = make_device("b", "192.168.1.3", "h", "v");
    db.upsert_device(&stays).unwrap();
    db.upsert_device(&leaves).unwrap();
    db.record_event(&leaves, "leave").unwrap();
    assert_eq!(db.get_joined_macs().unwrap(), ["a"]);
}
