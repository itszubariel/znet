use pnet::datalink::{ self, Config, DataLinkSender, DataLinkReceiver, NetworkInterface };
use pnet::packet::arp::{ ArpHardwareTypes, ArpOperations, ArpPacket, MutableArpPacket };
use pnet::packet::ethernet::{ EtherTypes, EthernetPacket, MutableEthernetPacket };
use pnet::packet::Packet as PnetPacket;
use pnet::util::MacAddr;
use std::net::{ IpAddr, Ipv4Addr, UdpSocket };
use std::time::{ Duration, Instant };

use super::hostname::resolve_hostname;
use super::types::{ Device, ScanResult };
use super::vendor::VendorLookup;

const MIN_PREFIX: u8 = 16;
const VIRTUAL_PREFIXES: [&str; 10] = [
    "docker",
    "br-",
    "veth",
    "virbr",
    "vmnet",
    "vboxnet",
    "tun",
    "tap",
    "tailscale",
    "zt",
];

struct Target {
    iface: NetworkInterface,
    mac: MacAddr,
    ip: Ipv4Addr,
    prefix: u8,
}

fn usable_target(iface: &NetworkInterface) -> Option<Target> {
    if iface.is_loopback() || (cfg!(unix) && !iface.is_up()) {
        return None;
    }
    let mac = iface.mac.filter(|mac| *mac != MacAddr::zero())?;
    iface.ips.iter().find_map(|net| {
        match net.ip() {
            IpAddr::V4(ip) if
                !ip.is_loopback() &&
                !ip.is_unspecified() &&
                (1..=30).contains(&net.prefix())
            => Some(Target { iface: iface.clone(), mac, ip, prefix: net.prefix() }),
            _ => None,
        }
    })
}

fn default_route_ip() -> Option<Ipv4Addr> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    socket.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
    match socket.local_addr().ok()?.ip() {
        IpAddr::V4(ip) => Some(ip),
        IpAddr::V6(_) => None,
    }
}

fn select_target() -> Result<Target, String> {
    let interfaces = datalink::interfaces();
    let mut targets: Vec<Target> = interfaces.iter().filter_map(usable_target).collect();
    let default_ip = default_route_ip();
    targets.sort_by_key(|t| {
        let is_virtual = VIRTUAL_PREFIXES.iter().any(|p| t.iface.name.starts_with(p));
        (Some(t.ip) != default_ip, is_virtual)
    });
    targets
        .into_iter()
        .next()
        .ok_or_else(|| "No usable network interface found".to_string())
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

fn privilege_hint() -> &'static str {
    if cfg!(target_os = "linux") {
        "Try: sudo setcap cap_net_raw+ep $(which znet)\n       Or run with: sudo znet scan"
    } else if cfg!(target_os = "macos") {
        "Run with: sudo znet scan"
    } else if cfg!(target_os = "windows") {
        "Run as Administrator, or install Npcap from https://npcap.com"
    } else {
        "Run with elevated privileges"
    }
}

pub fn scan(vendor_lookup: &VendorLookup) -> Result<ScanResult, String> {
    let Target { iface, mac: local_mac, ip: local_ip, prefix } = select_target()?;
    if prefix < MIN_PREFIX {
        return Err(
            format!(
                "Network {}/{} on {} is too large to scan (limit is /{})",
                local_ip,
                prefix,
                iface.name,
                MIN_PREFIX
            )
        );
    }

    let netmask = u32::MAX << (32 - prefix);

    let network = Ipv4Addr::from(u32::from(local_ip) & netmask);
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
            return Err(format!("Failed to open datalink channel: {}. {}", e, privilege_hint()));
        }
    };

    for target_ip in &target_ips {
        let packet = build_arp_request(local_mac, local_ip, *target_ip);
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
        subnet: format!("{}/{}", network, prefix),
        devices,
    })
}
