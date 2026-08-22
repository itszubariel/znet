use rusqlite::{ Connection, params };
use chrono::Utc;
use crate::scanner::types::{ Device, DeviceEvent, DeviceRecord };
use std::path::Path;

pub struct Database {
    pub conn: Connection,
}

impl Database {
    pub fn open(db_path: &Path) -> Result<Self, String> {
        let conn = Connection::open(db_path).map_err(|e|
            format!("Failed to open database {}: {}", db_path.display(), e)
        )?;
        let db = Database { conn };
        db.init_schema()?;
        Ok(db)
    }

    fn init_schema(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS devices (
                    mac TEXT PRIMARY KEY,
                    ip TEXT NOT NULL,
                    hostname TEXT NOT NULL,
                    vendor TEXT NOT NULL,
                    first_seen TEXT NOT NULL,
                    last_seen TEXT NOT NULL
                );

                CREATE TABLE IF NOT EXISTS events (
                    id INTEGER PRIMARY KEY AUTOINCREMENT,
                    mac TEXT NOT NULL,
                    ip TEXT NOT NULL,
                    hostname TEXT NOT NULL,
                    vendor TEXT NOT NULL,
                    event_type TEXT NOT NULL,
                    timestamp TEXT NOT NULL
                );"
            )
            .map_err(|e| format!("Failed to init schema: {}", e))?;
        Ok(())
    }

    pub fn upsert_device(&self, device: &Device) -> Result<bool, String> {
        let now = Utc::now().to_rfc3339();

        let was_new: bool = self.conn
            .query_row(
                "SELECT NOT EXISTS(SELECT 1 FROM devices WHERE mac = ?1)",
                params![device.mac],
                |row| row.get(0)
            )
            .map_err(|e| format!("Check device failed: {}", e))?;

        self.conn
            .execute(
                "INSERT INTO devices (mac, ip, hostname, vendor, first_seen, last_seen)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?5)
                 ON CONFLICT(mac) DO UPDATE SET
                     ip = excluded.ip,
                     hostname = excluded.hostname,
                     last_seen = excluded.last_seen",
                params![device.mac, device.ip, device.hostname, device.vendor, now]
            )
            .map_err(|e| format!("Upsert device failed: {}", e))?;

        if was_new {
            self.record_event(device, "join")?;
        }

        Ok(was_new)
    }

    pub fn record_event(&self, device: &Device, event_type: &str) -> Result<(), String> {
        let now = Utc::now().to_rfc3339();
        self.conn
            .execute(
                "INSERT INTO events (mac, ip, hostname, vendor, event_type, timestamp)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![device.mac, device.ip, device.hostname, device.vendor, event_type, now]
            )
            .map_err(|e| format!("Record event failed: {}", e))?;
        Ok(())
    }

    pub fn mark_device_offline(&self, mac: &str) -> Result<(), String> {
        let now = Utc::now().to_rfc3339();
        self.conn
            .execute("UPDATE devices SET last_seen = ?2 WHERE mac = ?1", params![mac, now])
            .map_err(|e| format!("Mark offline failed: {}", e))?;
        Ok(())
    }

    pub fn get_current_devices(&self) -> Result<Vec<DeviceRecord>, String> {
        let mut stmt = self.conn
            .prepare(
                "SELECT mac, ip, hostname, vendor, first_seen, last_seen FROM devices
                 WHERE mac NOT IN (SELECT mac FROM events WHERE event_type = 'leave'
                 AND timestamp > last_seen)
                 OR mac IN (SELECT mac FROM events WHERE event_type = 'join'
                 AND timestamp > (SELECT COALESCE(MAX(timestamp), '') FROM events
                 WHERE event_type = 'leave' AND mac = devices.mac))
                 ORDER BY ip"
            )
            .map_err(|e| format!("Query failed: {}", e))?;

        let rows = stmt
            .query_map([], |row| {
                Ok(DeviceRecord {
                    mac: row.get(0)?,
                    ip: row.get(1)?,
                    hostname: row.get(2)?,
                    vendor: row.get(3)?,
                    first_seen: chrono::DateTime
                        ::parse_from_rfc3339(&row.get::<_, String>(4)?)
                        .unwrap_or_default()
                        .with_timezone(&Utc),
                    last_seen: chrono::DateTime
                        ::parse_from_rfc3339(&row.get::<_, String>(5)?)
                        .unwrap_or_default()
                        .with_timezone(&Utc),
                })
            })
            .map_err(|e| format!("Query map failed: {}", e))?;

        let mut devices = Vec::new();
        for row in rows {
            devices.push(row.map_err(|e| format!("Row read failed: {}", e))?);
        }
        Ok(devices)
    }

    pub fn get_all_devices(&self) -> Result<Vec<DeviceRecord>, String> {
        let mut stmt = self.conn
            .prepare(
                "SELECT mac, ip, hostname, vendor, first_seen, last_seen FROM devices ORDER BY ip"
            )
            .map_err(|e| format!("Query failed: {}", e))?;

        let rows = stmt
            .query_map([], |row| {
                Ok(DeviceRecord {
                    mac: row.get(0)?,
                    ip: row.get(1)?,
                    hostname: row.get(2)?,
                    vendor: row.get(3)?,
                    first_seen: chrono::DateTime
                        ::parse_from_rfc3339(&row.get::<_, String>(4)?)
                        .unwrap_or_default()
                        .with_timezone(&Utc),
                    last_seen: chrono::DateTime
                        ::parse_from_rfc3339(&row.get::<_, String>(5)?)
                        .unwrap_or_default()
                        .with_timezone(&Utc),
                })
            })
            .map_err(|e| format!("Query map failed: {}", e))?;

        let mut devices = Vec::new();
        for row in rows {
            devices.push(row.map_err(|e| format!("Row read failed: {}", e))?);
        }
        Ok(devices)
    }

    pub fn get_events(&self, mac: Option<&str>, limit: usize) -> Result<Vec<DeviceEvent>, String> {
        fn parse_event(row: &rusqlite::Row) -> rusqlite::Result<DeviceEvent> {
            Ok(DeviceEvent {
                mac: row.get(0)?,
                ip: row.get(1)?,
                hostname: row.get(2)?,
                vendor: row.get(3)?,
                event_type: row.get(4)?,
                timestamp: chrono::DateTime
                    ::parse_from_rfc3339(&row.get::<_, String>(5)?)
                    .unwrap_or_default()
                    .with_timezone(&Utc),
            })
        }

        let mut events = Vec::new();

        if let Some(m) = mac {
            let mut stmt = self.conn
                .prepare(
                    "SELECT mac, ip, hostname, vendor, event_type, timestamp FROM events
                     WHERE mac = ?1 ORDER BY timestamp DESC LIMIT ?2"
                )
                .map_err(|e| format!("Query failed: {}", e))?;
            let rows = stmt
                .query_map(params![m, limit as i64], parse_event)
                .map_err(|e| format!("Query map failed: {}", e))?;
            for row in rows {
                events.push(row.map_err(|e| format!("Row read failed: {}", e))?);
            }
        } else {
            let mut stmt = self.conn
                .prepare(
                    "SELECT mac, ip, hostname, vendor, event_type, timestamp FROM events
                     ORDER BY timestamp DESC LIMIT ?1"
                )
                .map_err(|e| format!("Query failed: {}", e))?;
            let rows = stmt
                .query_map(params![limit as i64], parse_event)
                .map_err(|e| format!("Query map failed: {}", e))?;
            for row in rows {
                events.push(row.map_err(|e| format!("Row read failed: {}", e))?);
            }
        }

        Ok(events)
    }
}
