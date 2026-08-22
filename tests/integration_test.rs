use std::net::Ipv4Addr;
use std::sync::{ Arc, Mutex };

use znet::db::Database;
use znet::scanner::arp::{ build_arp_request, ip_to_range };
use znet::scanner::types::{ Device, ScanResult };
use znet::scanner::vendor::VendorLookup;

fn make_db(name: &str) -> Database {
    let mut path = std::env::temp_dir();
    path.push(format!("znet_integration_{}.db", name));
    std::fs::remove_file(&path).ok();
    Database::open(&path).expect("Failed to create integration test DB")
}

fn make_device(mac: &str, ip: &str) -> Device {
    Device {
        ip: ip.to_string(),
        mac: mac.to_string(),
        hostname: format!("host-{}", ip.replace('.', "-")),
        vendor: "TestVendor".to_string(),
    }
}

#[test]
fn vendor_db_loads_from_real_csv() {
    let lookup = VendorLookup::from_oui_csv(include_str!("../assets/ieee-oui.csv"));

    let cisco = lookup.lookup("E8:0A:B9:11:22:33");
    assert_ne!(cisco, "Unknown");
    assert!(cisco.contains("Cisco"), "Expected Cisco, got: {}", cisco);

    let intel = lookup.lookup("00:1B:21:AA:BB:CC");
    assert_ne!(intel, "Unknown");
    assert!(intel.contains("Intel"), "Expected Intel, got: {}", intel);
}

#[test]
fn full_upsert_and_query_flow() {
    let db = make_db("flow");
    let macs = [
        ("AA:BB:CC:00:00:01", "192.168.1.10"),
        ("AA:BB:CC:00:00:02", "192.168.1.11"),
        ("AA:BB:CC:00:00:03", "192.168.1.12"),
    ];
    for (mac, ip) in &macs {
        assert!(db.upsert_device(&make_device(mac, ip)).expect("upsert failed"));
    }

    let all = db.get_all_devices().expect("get_all_devices failed");
    assert_eq!(all.len(), 3);
    for (mac, _) in &macs {
        assert!(
            all.iter().any(|d| d.mac == *mac),
            "{} missing",
            mac
        );
    }

    assert!(!db.upsert_device(&make_device(macs[0].0, macs[0].1)).expect("upsert failed"));
    assert_eq!(db.get_all_devices().expect("get_all_devices failed").len(), 3);
}

#[test]
fn scan_result_json_roundtrip() {
    let original = ScanResult {
        interface: "eth0".to_string(),
        subnet: "192.168.1.0/24".to_string(),
        devices: vec![
            make_device("AA:BB:CC:00:00:01", "192.168.1.10"),
            make_device("AA:BB:CC:00:00:02", "192.168.1.11")
        ],
    };

    let json = serde_json::to_string(&original).expect("serialization failed");
    let parsed: ScanResult = serde_json::from_str(&json).expect("deserialization failed");
    assert_eq!(parsed, original);
}

#[test]
fn db_concurrent_upsert() {
    let db = Arc::new(Mutex::new(make_db("concurrent")));
    let targets = [
        make_device("BB:BB:BB:00:00:01", "192.168.1.20"),
        make_device("BB:BB:BB:00:00:02", "192.168.1.21"),
        make_device("BB:BB:BB:00:00:03", "192.168.1.22"),
    ];

    let handles: Vec<_> = targets
        .into_iter()
        .map(|device| {
            let db = Arc::clone(&db);
            std::thread::spawn(move || {
                db.lock().unwrap().upsert_device(&device).expect("upsert failed");
            })
        })
        .collect();
    for handle in handles {
        handle.join().expect("thread panicked");
    }

    let all = db.lock().unwrap().get_all_devices().expect("get_all_devices failed");
    assert_eq!(all.len(), 3);
}

#[test]
fn event_lifecycle() {
    let db = make_db("lifecycle");
    let device = make_device("CC:CC:CC:00:00:01", "192.168.1.30");

    db.upsert_device(&device).expect("upsert failed");
    std::thread::sleep(std::time::Duration::from_millis(10));
    db.record_event(&device, "leave").expect("record_event failed");

    let events = db.get_events(None, 10).expect("get_events failed");
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].event_type, "leave");
    assert_eq!(events[1].event_type, "join");
    assert!(events[0].timestamp >= events[1].timestamp);
    assert_eq!(events[0].mac, device.mac);
    assert_eq!(events[1].mac, device.mac);
}

#[test]
fn arp_packet_matches_scan_result_type() {
    use pnet::util::MacAddr;

    let sender_mac = MacAddr::new(0xde, 0xad, 0xbe, 0xef, 0x00, 0x01);
    let sender_ip = Ipv4Addr::new(192, 168, 1, 127);
    let target_ip = Ipv4Addr::new(192, 168, 1, 42);

    let packet = build_arp_request(sender_mac, sender_ip, target_ip);

    assert_eq!(packet.len(), 42);
    assert_eq!(&packet[..6], &[0xff; 6]);
    assert_eq!(&packet[6..12], &sender_mac.octets());
    assert_eq!(&packet[12..14], &[0x08, 0x06]);

    let arp = &packet[14..];
    assert_eq!(&arp[0..2], &[0x00, 0x01]);
    assert_eq!(&arp[2..4], &[0x08, 0x00]);
    assert_eq!((arp[4], arp[5]), (6, 4));
    assert_eq!(&arp[6..8], &[0x00, 0x01]);
    assert_eq!(&arp[8..14], &sender_mac.octets());
    assert_eq!(&arp[14..18], &sender_ip.octets());
    assert_eq!(&arp[24..28], &target_ip.octets());
}

#[test]
fn ip_range_matches_subnet_size() {
    let ip = Ipv4Addr::new(192, 168, 1, 127);

    let r24 = ip_to_range(ip, u32::from(Ipv4Addr::new(255, 255, 255, 0)));
    assert_eq!(r24.len(), 253);

    let r25 = ip_to_range(ip, u32::from(Ipv4Addr::new(255, 255, 255, 128)));
    assert_eq!(r25.len(), 126);

    let r28 = ip_to_range(ip, u32::from(Ipv4Addr::new(255, 255, 255, 240)));
    assert_eq!(r28.len(), 14);

    assert!(!r24.contains(&ip), "own IP must never be scanned");
}

#[test]
fn db_mark_offline_and_rejoin() {
    let db = make_db("mark_rejoin");
    let device = make_device("DD:DD:DD:00:00:01", "192.168.1.40");

    db.upsert_device(&device).expect("upsert failed");
    assert_eq!(db.get_all_devices().expect("query failed").len(), 1);
    let first_seen = db.get_all_devices().expect("query failed")[0].first_seen;

    std::thread::sleep(std::time::Duration::from_millis(10));
    db.mark_device_offline(&device.mac).expect("mark_offline failed");
    let offline = &db.get_all_devices().expect("query failed")[0];
    assert_eq!(offline.first_seen, first_seen);
    assert!(offline.last_seen > first_seen);
    let offline_last_seen = offline.last_seen;

    std::thread::sleep(std::time::Duration::from_millis(10));
    db.upsert_device(&device).expect("rejoin upsert failed");
    let rejoined = &db.get_all_devices().expect("query failed")[0];
    assert_eq!(rejoined.first_seen, first_seen, "first_seen must survive rejoin");
    assert!(rejoined.last_seen > offline_last_seen, "rejoin must refresh last_seen");
}
