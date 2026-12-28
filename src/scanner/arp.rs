use pnet::datalink::{ self, Config, DataLinkSender, DataLinkReceiver };
use pnet::packet::arp::{ ArpHardwareTypes, ArpOperations, ArpPacket, MutableArpPacket };
use pnet::packet::ethernet::{ EtherTypes, EthernetPacket, MutableEthernetPacket };
use pnet::packet::Packet as PnetPacket;
use pnet::util::MacAddr;
use std::net::Ipv4Addr;
use std::time::{ Duration, Instant };

use super::hostname::resolve_hostname;
use super::types::{ Device, ScanResult };
use super::vendor::VendorLookup;

fn get_interface_info() -> Option<(datalink::NetworkInterface, Ipv4Addr, u32)> {
    let interfaces = datalink::interfaces();
    for iface in interfaces {
        if iface.is_up() && !iface.is_loopback() {
            for ip_net in &iface.ips {
                if let std::net::IpAddr::V4(ipv4) = ip_net.ip() {
                    let prefix_len = ip_net.prefix();
                    if prefix_len == 0 || prefix_len >= 32 {
                        continue;
                    }
                    let netmask: u32 = !((1u32 << (32 - prefix_len)) - 1);
                    return Some((iface.clone(), ipv4, netmask));
                }
            }
        }
    }
    None
}

pub fn build_arp_request(sender_mac: MacAddr, sender_ip: Ipv4Addr, target_ip: Ipv4Addr) -> Vec<u8> {
    let mut ethernet_buf = [0u8; 42];
    let mut ethernet = MutableEthernetPacket::new(&mut ethernet_buf).unwrap();

    ethernet.set_destination(MacAddr::new(0xff, 0xff, 0xff, 0xff, 0xff, 0xff));
    ethernet.set_source(sender_mac);
    ethernet.set_ethertype(EtherTypes::Arp);

    let mut arp_buf = [0u8; 28];
    let mut arp = MutableArpPacket::new(&mut arp_buf).unwrap();

    arp.set_hardware_type(ArpHardwareTypes::Ethernet);
    arp.set_protocol_type(EtherTypes::Ipv4);
    arp.set_hw_addr_len(6);
    arp.set_proto_addr_len(4);
    arp.set_operation(ArpOperations::Request);
    arp.set_sender_hw_addr(sender_mac);
    arp.set_sender_proto_addr(sender_ip);
    arp.set_target_hw_addr(MacAddr::new(0xff, 0xff, 0xff, 0xff, 0xff, 0xff));
    arp.set_target_proto_addr(target_ip);

    let mut packet = Vec::with_capacity(42);
    packet.extend_from_slice(&ethernet.packet()[..14]);
    let arp_bytes = arp.packet();
    packet.extend_from_slice(&arp_bytes[..28]);
    packet
}

pub fn ip_to_range(ip: Ipv4Addr, netmask: u32) -> Vec<Ipv4Addr> {
    let ip_u32 = u32::from(ip);
    let network = ip_u32 & netmask;
    let broadcast = network | !netmask;
    let mut ips = Vec::new();
    let mut current = network + 1;
    while current < broadcast {
        if current != ip_u32 {
            ips.push(Ipv4Addr::from(current));
        }
        current += 1;
    }
    ips
}

pub fn parse_arp_reply(packet: &[u8]) -> Option<(Ipv4Addr, MacAddr)> {
    let eth = EthernetPacket::new(packet)?;
    if eth.get_ethertype() != EtherTypes::Arp {
        return None;
    }
    let arp = ArpPacket::new(eth.payload())?;
    if arp.get_operation() != ArpOperations::Reply {
        return None;
    }
    Some((arp.get_sender_proto_addr(), arp.get_sender_hw_addr()))
}

pub fn scan(vendor_lookup: &VendorLookup) -> Result<ScanResult, String> {
    let (iface, local_ip, netmask) = get_interface_info().ok_or_else(||
        "No usable network interface found".to_string()
    )?;

    let target_ips = ip_to_range(local_ip, netmask);
    let target_count = target_ips.len();

    tracing::info!("Scanning {} targets on {} ({})", target_count, iface.name, local_ip);

    let config = Config {
        read_timeout: Some(Duration::from_secs(3)),
        ..Default::default()
    };

    let (mut tx, mut rx): (Box<dyn DataLinkSender>, Box<dyn DataLinkReceiver>) = match
        datalink::channel(&iface, config)
    {
        Ok(datalink::Channel::Ethernet(tx, rx)) => (tx, rx),
        Ok(_) => {
            return Err("Unsupported channel type".to_string());
        }
        Err(e) => {
            let hint = if cfg!(target_os = "linux") {
                "Try: sudo setcap cap_net_raw+ep $(which znet)\n       Or run with: sudo znet scan"
            } else if cfg!(target_os = "macos") {
                "Run with: sudo znet scan"
            } else if cfg!(target_os = "windows") {
                "Run as Administrator, or install Npcap from https://npcap.com"
            } else {
                "Run with elevated privileges"
            };
            return Err(format!("Failed to open datalink channel: {}. {}", e, hint));
        }
    };

    let sender_mac = iface.mac.ok_or_else(|| "Interface has no MAC address".to_string())?;

    for target_ip in &target_ips {
        let packet = build_arp_request(sender_mac, local_ip, *target_ip);
        if let Some(Err(e)) = tx.send_to(&packet, None) {
            tracing::warn!("Failed to send ARP to {}: {}", target_ip, e);
        }
    }

    let mut devices: Vec<Device> = Vec::new();
    let mut seen_macs = std::collections::HashSet::new();
    let deadline = Instant::now() + Duration::from_secs(3);

    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        match rx.next() {
            Ok(packet) => {
                if packet.len() < 42 {
                    continue;
                }
                let eth = match EthernetPacket::new(packet) {
                    Some(e) => e,
                    None => {
                        continue;
                    }
                };
                if eth.get_ethertype() != EtherTypes::Arp {
                    continue;
                }
                let arp = match ArpPacket::new(eth.payload()) {
                    Some(a) => a,
                    None => {
                        continue;
                    }
                };
                if arp.get_operation() != ArpOperations::Reply {
                    continue;
                }
                let mac = arp.get_sender_hw_addr().to_string();
                if seen_macs.contains(&mac) {
                    continue;
                }
                seen_macs.insert(mac.clone());

                let ip = arp.get_sender_proto_addr().to_string();
                let hostname = resolve_hostname(&ip);
                let vendor = vendor_lookup.lookup(&mac);

                tracing::info!("Found: {} ({}) - {} [{}]", ip, mac, hostname, vendor);

                devices.push(Device {
                    ip,
                    mac,
                    hostname,
                    vendor,
                });
            }
            Err(e) => {
                tracing::debug!("Read error (likely timeout): {}", e);
                break;
            }
        }
    }

    tracing::info!("Scan complete: {} devices found", devices.len());

    Ok(ScanResult {
        interface: iface.name,
        subnet: format!("{}/{}", local_ip, netmask.count_ones()),
        devices,
    })
}
