use std::net::Ipv4Addr;

use chrono::{ DateTime, Utc };
use serde::{ Deserialize, Serialize };

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct Device {
    pub ip: String,
    pub mac: String,
    pub hostname: String,
    pub vendor: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ScanResult {
    pub interface: String,
    pub subnet: String,
    pub devices: Vec<Device>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceRecord {
    pub mac: String,
    pub ip: String,
    pub hostname: String,
    pub vendor: String,
    pub first_seen: DateTime<Utc>,
    pub last_seen: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceEvent {
    pub mac: String,
    pub ip: String,
    pub hostname: String,
    pub vendor: String,
    pub event_type: String,
    pub timestamp: DateTime<Utc>,
}

pub fn ip_sort_key(ip: &str) -> Option<Ipv4Addr> {
    ip.parse().ok()
}
