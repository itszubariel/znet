use znet::scanner::types::{ Device, ScanResult, DeviceRecord, DeviceEvent };
use chrono::Utc;

#[test]
fn device_serde_roundtrip() {
    let d = Device {
        ip: "192.168.1.50".to_string(),
        mac: "AA:BB:CC:DD:EE:FF".to_string(),
        hostname: "my-laptop".to_string(),
        vendor: "Apple Inc.".to_string(),
    };
    let json = serde_json::to_string(&d).unwrap();
    let parsed: Device = serde_json::from_str(&json).unwrap();
    assert_eq!(d, parsed);
}

#[test]
fn device_equality() {
    let a = Device {
        ip: "1.1.1.1".into(),
        mac: "AA:BB:CC:00:00:01".into(),
        hostname: "a".into(),
        vendor: "v".into(),
    };
    let b = Device {
        ip: "1.1.1.1".into(),
        mac: "AA:BB:CC:00:00:01".into(),
        hostname: "a".into(),
        vendor: "v".into(),
    };
    assert_eq!(a, b);
}

#[test]
fn device_inequality_mac() {
    let a = Device {
        ip: "1.1.1.1".into(),
        mac: "AA:BB:CC:00:00:01".into(),
        hostname: "a".into(),
        vendor: "v".into(),
    };
    let b = Device {
        ip: "1.1.1.1".into(),
        mac: "AA:BB:CC:00:00:02".into(),
        hostname: "a".into(),
        vendor: "v".into(),
    };
    assert_ne!(a, b);
}

#[test]
fn device_hashable() {
    use std::collections::HashSet;
    let a = Device {
        ip: "1.1.1.1".into(),
        mac: "AA:BB:CC:00:00:01".into(),
        hostname: "a".into(),
        vendor: "v".into(),
    };
    let b = Device {
        ip: "1.1.1.1".into(),
        mac: "AA:BB:CC:00:00:01".into(),
        hostname: "a".into(),
        vendor: "v".into(),
    };
    let c = Device {
        ip: "1.1.1.1".into(),
        mac: "AA:BB:CC:00:00:02".into(),
        hostname: "a".into(),
        vendor: "v".into(),
    };
    let mut set = HashSet::new();
    set.insert(a);
    set.insert(b); // same as a, should not increase size
    assert_eq!(set.len(), 1);
    set.insert(c); // different MAC, should increase size
    assert_eq!(set.len(), 2);
}

#[test]
fn scan_result_serde_roundtrip() {
    let sr = ScanResult {
        interface: "eth0".to_string(),
        subnet: "192.168.1.0/24".to_string(),
        devices: vec![
            Device {
                ip: "1.1.1.1".into(),
                mac: "AA:BB:CC:00:00:01".into(),
                hostname: "a".into(),
                vendor: "v".into(),
            },
            Device {
                ip: "1.1.1.2".into(),
                mac: "DD:EE:FF:00:00:02".into(),
                hostname: "b".into(),
                vendor: "w".into(),
            }
        ],
    };
    let json = serde_json::to_string(&sr).unwrap();
    let parsed: ScanResult = serde_json::from_str(&json).unwrap();
    assert_eq!(sr, parsed);
}

#[test]
fn device_record_serde() {
    let dr = DeviceRecord {
        mac: "AA:BB:CC:00:00:01".into(),
        ip: "10.0.0.1".into(),
        hostname: "host".into(),
        vendor: "Vendor".into(),
        first_seen: Utc::now(),
        last_seen: Utc::now(),
    };
    let json = serde_json::to_string(&dr).unwrap();
    let parsed: DeviceRecord = serde_json::from_str(&json).unwrap();
    assert_eq!(dr.mac, parsed.mac);
    assert_eq!(dr.ip, parsed.ip);
}

#[test]
fn device_event_serde() {
    let ev = DeviceEvent {
        mac: "AA:BB:CC:00:00:01".into(),
        ip: "10.0.0.1".into(),
        hostname: "host".into(),
        vendor: "Vendor".into(),
        event_type: "join".into(),
        timestamp: Utc::now(),
    };
    let json = serde_json::to_string(&ev).unwrap();
    let parsed: DeviceEvent = serde_json::from_str(&json).unwrap();
    assert_eq!(ev.event_type, parsed.event_type);
}

#[test]
fn empty_scan_result() {
    let sr = ScanResult {
        interface: "lo".into(),
        subnet: "127.0.0.0/8".into(),
        devices: vec![],
    };
    let json = serde_json::to_string(&sr).unwrap();
    let parsed: ScanResult = serde_json::from_str(&json).unwrap();
    assert!(parsed.devices.is_empty());
}
