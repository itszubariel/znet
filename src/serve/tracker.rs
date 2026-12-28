use std::collections::{ HashMap, HashSet };

use crate::db::Database;
use crate::scanner::types::{ Device, DeviceEvent };

#[derive(Clone, Default)]
struct Presence {
    misses: u32,
    confirmed: bool,
}

#[derive(Clone)]
pub struct Tracker {
    present: HashMap<String, Presence>,
    miss_limit: u32,
}

impl Tracker {
    pub fn new(miss_limit: u32, previously_joined: Vec<String>) -> Self {
        Tracker {
            present: previously_joined
                .into_iter()
                .map(|mac| (mac, Presence::default()))
                .collect(),
            miss_limit,
        }
    }

    pub fn is_online(&self, mac: &str) -> bool {
        self.present.get(mac).is_some_and(|p| p.confirmed)
    }

    fn mark_seen(&mut self, mac: &str) -> bool {
        let seen = Presence { misses: 0, confirmed: true };
        self.present.insert(mac.to_string(), seen).is_none()
    }

    fn expire_missing(&mut self, seen: &HashSet<&str>) -> Vec<String> {
        let mut left = Vec::new();
        let miss_limit = self.miss_limit;
        self.present.retain(|mac, presence| {
            if seen.contains(mac.as_str()) {
                return true;
            }
            presence.misses += 1;
            if presence.misses < miss_limit {
                return true;
            }
            left.push(mac.clone());
            false
        });
        left.sort();
        left
    }

    pub fn apply_scan(
        &mut self,
        db: &Database,
        devices: &[Device]
    ) -> Result<Vec<DeviceEvent>, String> {
        let mut next = self.clone();
        let mut events = Vec::new();
        let tx = db.transaction()?;

        for device in devices {
            let is_new = db.upsert_device(device)?;
            let joined = next.mark_seen(&device.mac);
            if joined && !is_new {
                record(db, &device.mac, "join")?;
            }
            if joined || is_new {
                events.extend(db.get_events(Some(&device.mac), 1)?);
            }
        }

        let seen = devices
            .iter()
            .map(|d| d.mac.as_str())
            .collect();
        for mac in next.expire_missing(&seen) {
            if record(db, &mac, "leave")? {
                events.extend(db.get_events(Some(&mac), 1)?);
            }
        }

        tx.commit().map_err(|e| format!("Commit scan failed: {}", e))?;
        *self = next;
        Ok(events)
    }
}

fn record(db: &Database, mac: &str, event_type: &str) -> Result<bool, String> {
    let Some(device) = db.get_device(mac)? else {
        return Ok(false);
    };
    db.record_event(&device, event_type)?;
    Ok(true)
}
