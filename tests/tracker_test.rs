use znet::db::Database;
use znet::scanner::types::Device;
use znet::serve::tracker::Tracker;

fn make_db(name: &str) -> Database {
    let path = std::env::temp_dir().join(format!("znet_tracker_{}.db", name));
    std::fs::remove_file(&path).ok();
    Database::open(&path).unwrap()
}

fn device(mac: &str) -> Device {
    Device {
        ip: "192.168.1.5".to_string(),
        mac: mac.to_string(),
        hostname: "host".to_string(),
        vendor: "vendor".to_string(),
    }
}

fn apply(tracker: &mut Tracker, db: &Database, devices: &[Device]) -> Vec<String> {
    tracker
        .apply_scan(db, devices)
        .unwrap()
        .into_iter()
        .map(|e| format!("{} {}", e.event_type, e.mac))
        .collect()
}

fn history(db: &Database) -> Vec<String> {
    let mut events = db.get_events(None, 100).unwrap();
    events.reverse();
    events
        .into_iter()
        .map(|e| e.event_type)
        .collect()
}

#[test]
fn new_device_joins_once() {
    let db = make_db("once");
    let mut tracker = Tracker::new(3, vec![]);
    assert_eq!(apply(&mut tracker, &db, &[device("a")]), ["join a"]);
    assert!(apply(&mut tracker, &db, &[device("a")]).is_empty());
    assert!(tracker.is_online("a"));
    assert_eq!(history(&db), ["join"]);
}

#[test]
fn short_absence_is_not_a_leave() {
    let db = make_db("absence");
    let mut tracker = Tracker::new(3, vec![]);
    apply(&mut tracker, &db, &[device("a")]);
    for _ in 0..3 {
        assert!(apply(&mut tracker, &db, &[]).is_empty());
        assert!(apply(&mut tracker, &db, &[]).is_empty());
        assert!(tracker.is_online("a"));
        assert!(apply(&mut tracker, &db, &[device("a")]).is_empty());
    }
    assert_eq!(history(&db), ["join"]);
}

#[test]
fn rejoin_is_saved_to_history() {
    let db = make_db("rejoin");
    let mut tracker = Tracker::new(2, vec![]);
    apply(&mut tracker, &db, &[device("a")]);
    assert!(apply(&mut tracker, &db, &[]).is_empty());
    assert_eq!(apply(&mut tracker, &db, &[]), ["leave a"]);
    assert!(!tracker.is_online("a"));
    assert_eq!(apply(&mut tracker, &db, &[device("a")]), ["join a"]);
    assert_eq!(history(&db), ["join", "leave", "join"]);
}

#[test]
fn restart_continues_previous_session() {
    let db = make_db("restart");
    apply(&mut Tracker::new(2, vec![]), &db, &[device("a"), device("b")]);

    let mut tracker = Tracker::new(2, db.get_joined_macs().unwrap());
    assert!(!tracker.is_online("a"));
    assert!(apply(&mut tracker, &db, &[device("a")]).is_empty());
    assert!(tracker.is_online("a"));
    assert!(!tracker.is_online("b"));
    assert_eq!(apply(&mut tracker, &db, &[device("a")]), ["leave b"]);
}

#[test]
fn leaving_keeps_last_seen() {
    let db = make_db("last_seen");
    let mut tracker = Tracker::new(1, vec![]);
    apply(&mut tracker, &db, &[device("a")]);
    let before = db.get_all_devices().unwrap()[0].last_seen;
    assert_eq!(apply(&mut tracker, &db, &[]), ["leave a"]);
    assert_eq!(db.get_all_devices().unwrap()[0].last_seen, before);
}

#[test]
fn failed_write_rolls_back() {
    let db = make_db("rollback");
    let mut tracker = Tracker::new(1, vec![]);
    db.conn.execute_batch("ALTER TABLE events RENAME TO hidden").unwrap();
    assert!(tracker.apply_scan(&db, &[device("a")]).is_err());
    assert!(!tracker.is_online("a"));
    db.conn.execute_batch("ALTER TABLE hidden RENAME TO events").unwrap();
    assert!(db.get_all_devices().unwrap().is_empty());
    assert_eq!(apply(&mut tracker, &db, &[device("a")]), ["join a"]);
}
