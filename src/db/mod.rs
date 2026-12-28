use rusqlite::{ Connection, OptionalExtension, Row, Transaction, params };
use chrono::{ DateTime, Utc };
use crate::scanner::types::{ ip_sort_key, Device, DeviceEvent, DeviceRecord };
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
                );

                CREATE INDEX IF NOT EXISTS idx_events_mac ON events (mac, id);"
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
                     hostname = CASE excluded.hostname
                         WHEN 'Unknown' THEN hostname
                         ELSE excluded.hostname
                     END,
                     vendor = excluded.vendor,
                     last_seen = excluded.last_seen",
                params![device.mac, device.ip, device.hostname, device.vendor, now]
            )
            .map_err(|e| format!("Upsert device failed: {}", e))?;

        if was_new {
            self.record_event(device, "join")?;
        }

        Ok(was_new)
    }

    pub fn transaction(&self) -> Result<Transaction<'_>, String> {
        self.conn.unchecked_transaction().map_err(|e| format!("Begin transaction failed: {}", e))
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

    pub fn get_device(&self, mac: &str) -> Result<Option<Device>, String> {
        self.conn
            .query_row(
                "SELECT mac, ip, hostname, vendor, first_seen, last_seen FROM devices
                 WHERE mac = ?1",
                params![mac],
                parse_record
            )
            .optional()
            .map(|record| record.map(Device::from))
            .map_err(|e| format!("Get device failed: {}", e))
    }

    pub fn get_all_devices(&self) -> Result<Vec<DeviceRecord>, String> {
        let mut stmt = self.conn
            .prepare("SELECT mac, ip, hostname, vendor, first_seen, last_seen FROM devices")
            .map_err(|e| format!("Query failed: {}", e))?;
        let mut devices = stmt
            .query_map([], parse_record)
            .and_then(|rows| rows.collect::<rusqlite::Result<Vec<_>>>())
            .map_err(|e| format!("Read devices failed: {}", e))?;
        devices.sort_by_key(|d| ip_sort_key(&d.ip));
        Ok(devices)
    }

    pub fn get_joined_macs(&self) -> Result<Vec<String>, String> {
        let mut stmt = self.conn
            .prepare(
                "SELECT mac FROM events
                 WHERE id IN (SELECT MAX(id) FROM events GROUP BY mac) AND event_type = 'join'"
            )
            .map_err(|e| format!("Query failed: {}", e))?;
        let macs = stmt
            .query_map([], |row| row.get(0))
            .and_then(|rows| rows.collect::<rusqlite::Result<Vec<_>>>())
            .map_err(|e| format!("Read joined devices failed: {}", e))?;
        Ok(macs)
    }

    pub fn get_events(&self, mac: Option<&str>, limit: usize) -> Result<Vec<DeviceEvent>, String> {
        let limit = i64::try_from(limit).unwrap_or(i64::MAX);
        let filter = if mac.is_some() { "WHERE mac = ?2" } else { "" };
        let sql = format!(
            "SELECT mac, ip, hostname, vendor, event_type, timestamp FROM events
             {} ORDER BY id DESC LIMIT ?1",
            filter
        );
        let mut stmt = self.conn.prepare(&sql).map_err(|e| format!("Query failed: {}", e))?;
        let rows = match mac {
            Some(mac) => stmt.query_map(params![limit, mac], parse_event),
            None => stmt.query_map(params![limit], parse_event),
        };
        rows.and_then(|rows| rows.collect::<rusqlite::Result<Vec<_>>>()).map_err(|e|
            format!("Read events failed: {}", e)
        )
    }
}

fn parse_timestamp(row: &Row, index: usize) -> rusqlite::Result<DateTime<Utc>> {
    Ok(
        DateTime::parse_from_rfc3339(&row.get::<_, String>(index)?)
            .unwrap_or_default()
            .with_timezone(&Utc)
    )
}

fn parse_record(row: &Row) -> rusqlite::Result<DeviceRecord> {
    Ok(DeviceRecord {
        mac: row.get(0)?,
        ip: row.get(1)?,
        hostname: row.get(2)?,
        vendor: row.get(3)?,
        first_seen: parse_timestamp(row, 4)?,
        last_seen: parse_timestamp(row, 5)?,
    })
}

fn parse_event(row: &Row) -> rusqlite::Result<DeviceEvent> {
    Ok(DeviceEvent {
        mac: row.get(0)?,
        ip: row.get(1)?,
        hostname: row.get(2)?,
        vendor: row.get(3)?,
        event_type: row.get(4)?,
        timestamp: parse_timestamp(row, 5)?,
    })
}
