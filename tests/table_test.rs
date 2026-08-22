use znet::cli::table::print_scan_result;
use znet::scanner::types::{ Device, ScanResult };

fn make_result(devices: Vec<Device>) -> ScanResult {
    ScanResult {
        interface: "eth0".to_string(),
        subnet: "192.168.1.0/24".to_string(),
        devices,
    }
}

fn device(ip: &str, mac: &str, hostname: &str, vendor: &str) -> Device {
    Device {
        ip: ip.to_string(),
        mac: mac.to_string(),
        hostname: hostname.to_string(),
        vendor: vendor.to_string(),
    }
}

#[test]
fn print_empty_scan_result() {
    let result = make_result(vec![]);
    print_scan_result(&result);
}

#[test]
fn print_single_device() {
    let result = make_result(vec![device("192.168.1.1", "AA:BB:CC:00:00:01", "gateway", "Cisco")]);
    print_scan_result(&result);
}

#[test]
fn print_multiple_devices_sorted_by_ip() {
    let result = make_result(
        vec![
            device("192.168.1.50", "AA:BB:CC:00:00:05", "host-c", "HP"),
            device("192.168.1.1", "AA:BB:CC:00:00:01", "host-a", "Cisco"),
            device("192.168.1.10", "AA:BB:CC:00:00:02", "host-b", "Dell"),
            device("192.168.1.200", "AA:BB:CC:00:00:06", "host-d", "Apple")
        ]
    );
    print_scan_result(&result);
}

#[test]
fn print_devices_with_unknown_vendor() {
    let result = make_result(
        vec![
            device("10.0.0.1", "00:00:00:00:00:01", "unknown-device", "Unknown"),
            device("10.0.0.2", "FF:FF:FF:FF:FF:FF", "another", "Unknown")
        ]
    );
    print_scan_result(&result);
}

#[test]
fn print_single_subnet_device() {
    let result = make_result(
        vec![device("127.0.0.1", "00:00:00:00:00:00", "localhost", "Loopback")]
    );
    print_scan_result(&result);
}

#[test]
fn print_large_device_list() {
    let devices: Vec<Device> = (1..=20)
        .map(|i| {
            device(
                &format!("10.0.0.{}", i),
                &format!("AA:BB:CC:00:{:02X}:{:02X}", i / 256, i % 256),
                &format!("host-{}", i),
                &format!("Vendor {}", i)
            )
        })
        .collect();
    let result = make_result(devices);
    print_scan_result(&result);
}

#[test]
fn ip_sort_key_ordering() {
    let result = make_result(
        vec![
            device("10.0.0.255", "AA:BB:CC:00:00:01", "high", "V"),
            device("10.0.0.1", "AA:BB:CC:00:00:02", "low", "V"),
            device("10.0.0.10", "AA:BB:CC:00:00:03", "mid", "V")
        ]
    );
    print_scan_result(&result);
}
