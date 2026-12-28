use pnet::datalink::{ self, Channel, Config, DataLinkReceiver, NetworkInterface };
use pnet::packet::arp::{ ArpHardwareTypes, ArpOperations, ArpPacket, MutableArpPacket };
use pnet::packet::ethernet::{ EtherTypes, EthernetPacket, MutableEthernetPacket };
use pnet::packet::Packet as PnetPacket;
use pnet::util::MacAddr;
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::net::{ IpAddr, Ipv4Addr, UdpSocket };
use std::sync::mpsc;
use std::time::{ Duration, Instant };

use super::hostname::resolve_hostnames;
use super::types::{ Device, ScanResult };
use super::vendor::VendorLookup;

const MIN_PREFIX: u8 = 16;
const SEND_PASSES: usize = 2;
const PASS_GAP: Duration = Duration::from_millis(500);
const BURST_SIZE: usize = 64;
const BURST_GAP: Duration = Duration::from_millis(5);
const REPLY_WAIT: Duration = Duration::from_secs(2);
const READ_TIMEOUT: Duration = Duration::from_millis(200);
const HOSTNAME_TIMEOUT: Duration = Duration::from_secs(3);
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

fn select_target(requested: Option<&str>) -> Result<Target, String> {
    let interfaces = datalink::interfaces();

    if let Some(name) = requested {
        let iface = interfaces
            .iter()
            .find(|i| i.name == name || (!i.description.is_empty() && i.description == name))
            .ok_or_else(|| {
                let names: Vec<_> = interfaces
                    .iter()
                    .map(|i| i.name.as_str())
                    .collect();
                format!("Interface '{}' not found. Available: {}", name, names.join(", "))
            })?;
        return usable_target(iface).ok_or_else(||
            format!("Interface '{}' is down or has no usable IPv4 network", name)
        );
    }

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

fn read_replies(
    mut rx: Box<dyn DataLinkReceiver>,
    replies: mpsc::Sender<Result<(Ipv4Addr, MacAddr), String>>,
    stop: mpsc::Receiver<()>
) {
    while stop.try_recv() == Err(mpsc::TryRecvError::Empty) {
        let message = match rx.next() {
            Ok(packet) =>
                match parse_arp_reply(packet) {
                    Some(reply) => Ok(reply),
                    None => {
                        continue;
                    }
                }
            Err(e) if
                matches!(
                    e.kind(),
                    ErrorKind::TimedOut | ErrorKind::WouldBlock | ErrorKind::Interrupted
                )
            => {
                continue;
            }
            Err(e) => Err(e.to_string()),
        };
        let failed = message.is_err();
        if replies.send(message).is_err() || failed {
            break;
        }
    }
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

pub fn scan(vendor_lookup: &VendorLookup, interface: Option<&str>) -> Result<ScanResult, String> {
    let Target { iface, mac: local_mac, ip: local_ip, prefix } = select_target(interface)?;
    if prefix < MIN_PREFIX {
        return Err(
            format!(
                "Network {}/{} on {} is too large to scan (limit is /{}). Pick another with --interface",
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

    tracing::info!("Scanning {} targets on {} ({})", target_ips.len(), iface.name, local_ip);

    let config = Config {
        read_timeout: Some(READ_TIMEOUT),
        promiscuous: cfg!(windows),
        ..Default::default()
    };
    let (mut tx, rx) = match datalink::channel(&iface, config) {
        Ok(Channel::Ethernet(tx, rx)) => (tx, rx),
        Ok(_) => {
            return Err("Unsupported channel type".to_string());
        }
        Err(e) => {
            return Err(format!("Failed to open datalink channel: {}. {}", e, privilege_hint()));
        }
    };

    let (reply_tx, reply_rx) = mpsc::channel();
    let (_stop_guard, stop_rx) = mpsc::channel();
    std::thread::spawn(move || read_replies(rx, reply_tx, stop_rx));

    let mut send_errors = 0;
    let mut last_error = None;
    for pass in 0..SEND_PASSES {
        if pass > 0 {
            std::thread::sleep(PASS_GAP);
        }
        for burst in target_ips.chunks(BURST_SIZE) {
            for target_ip in burst {
                let packet = build_arp_request(local_mac, local_ip, *target_ip);
                if let Some(Err(e)) = tx.send_to(&packet, None) {
                    send_errors += 1;
                    last_error = Some(e);
                }
            }
            std::thread::sleep(BURST_GAP);
        }
    }
    if let Some(e) = last_error {
        if send_errors == target_ips.len() * SEND_PASSES {
            return Err(format!("Failed to send ARP requests on {}: {}", iface.name, e));
        }
        tracing::warn!("{} ARP requests failed to send, last error: {}", send_errors, e);
    }

    let mut found: BTreeMap<MacAddr, Ipv4Addr> = BTreeMap::new();
    let deadline = Instant::now() + REPLY_WAIT;
    while
        let Ok(reply) = reply_rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
    {
        let (ip, mac) = reply.map_err(|e| format!("Failed to read from {}: {}", iface.name, e))?;
        if mac == local_mac || ip == local_ip || (u32::from(ip) & netmask) != u32::from(network) {
            continue;
        }
        found
            .entry(mac)
            .and_modify(|known| {
                *known = ip.min(*known);
            })
            .or_insert(ip);
    }

    let ips = found.values().map(Ipv4Addr::to_string).collect();
    let mut hostnames = resolve_hostnames(ips, HOSTNAME_TIMEOUT);
    let mut devices: Vec<(Ipv4Addr, Device)> = found
        .into_iter()
        .map(|(mac, addr)| {
            let ip = addr.to_string();
            let mac = mac.to_string();
            let hostname = hostnames.remove(&ip).unwrap_or_else(|| "Unknown".to_string());
            let vendor = vendor_lookup.lookup(&mac);
            tracing::debug!("Found: {} ({}) - {} [{}]", ip, mac, hostname, vendor);
            (addr, Device { ip, mac, hostname, vendor })
        })
        .collect();
    devices.sort_by_key(|(addr, _)| *addr);

    tracing::info!("Scan complete: {} devices found", devices.len());

    Ok(ScanResult {
        interface: iface.name,
        subnet: format!("{}/{}", network, prefix),
        devices: devices
            .into_iter()
            .map(|(_, device)| device)
            .collect(),
    })
}
