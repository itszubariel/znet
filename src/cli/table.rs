use comfy_table::{ Table, presets::UTF8_FULL, modifiers::UTF8_ROUND_CORNERS };
use crate::scanner::types::ScanResult;

pub fn print_scan_result(result: &ScanResult) {
    let mut table = Table::new();
    table
        .load_preset(UTF8_FULL)
        .apply_modifier(UTF8_ROUND_CORNERS)
        .set_header(vec!["IP Address", "MAC Address", "Hostname", "Vendor"]);

    let mut sorted = result.devices.clone();
    sorted.sort_by(|a, b| { ip_sort_key(&a.ip).cmp(&ip_sort_key(&b.ip)) });

    for device in &sorted {
        table.add_row(vec![&device.ip, &device.mac, &device.hostname, &device.vendor]);
    }

    println!();
    println!("  Interface: {}", result.interface);
    println!("  Subnet:    {}", result.subnet);
    println!();
    println!("{}", table);
    println!();
    println!("  {} device(s) found", sorted.len());
}

fn ip_sort_key(ip: &str) -> Vec<u8> {
    ip.split('.')
        .filter_map(|s| s.parse::<u8>().ok())
        .collect()
}
