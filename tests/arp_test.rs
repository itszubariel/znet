use std::net::Ipv4Addr;
use znet::scanner::arp::{ build_arp_request, ip_to_range, parse_arp_reply };

#[test]
fn build_arp_request_length() {
    let sender_mac = pnet::util::MacAddr::new(0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff);
    let sender_ip = Ipv4Addr::new(192, 168, 1, 100);
    let target_ip = Ipv4Addr::new(192, 168, 1, 1);
    let pkt = build_arp_request(sender_mac, sender_ip, target_ip);
    assert_eq!(pkt.len(), 42);
}

#[test]
fn build_arp_request_ethernet_header() {
    let sender_mac = pnet::util::MacAddr::new(0x11, 0x22, 0x33, 0x44, 0x55, 0x66);
    let sender_ip = Ipv4Addr::new(10, 0, 0, 1);
    let target_ip = Ipv4Addr::new(10, 0, 0, 2);
    let pkt = build_arp_request(sender_mac, sender_ip, target_ip);

    assert_eq!(pkt[0], 0xff);
    assert_eq!(pkt[1], 0xff);
    assert_eq!(pkt[2], 0xff);
    assert_eq!(pkt[3], 0xff);
    assert_eq!(pkt[4], 0xff);
    assert_eq!(pkt[5], 0xff);

    assert_eq!(pkt[6], 0x11);
    assert_eq!(pkt[7], 0x22);
    assert_eq!(pkt[8], 0x33);
    assert_eq!(pkt[9], 0x44);
    assert_eq!(pkt[10], 0x55);
    assert_eq!(pkt[11], 0x66);

    assert_eq!(pkt[12], 0x08);
    assert_eq!(pkt[13], 0x06);
}

#[test]
fn build_arp_request_arp_payload() {
    let sender_mac = pnet::util::MacAddr::new(0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff);
    let sender_ip = Ipv4Addr::new(192, 168, 1, 10);
    let target_ip = Ipv4Addr::new(192, 168, 1, 1);
    let pkt = build_arp_request(sender_mac, sender_ip, target_ip);

    assert_eq!(pkt[14], 0x00);
    assert_eq!(pkt[15], 0x01);

    assert_eq!(pkt[16], 0x08);
    assert_eq!(pkt[17], 0x00);

    assert_eq!(pkt[18], 6);

    assert_eq!(pkt[19], 4);

    assert_eq!(pkt[20], 0x00);
    assert_eq!(pkt[21], 0x01);

    assert_eq!(pkt[22], 0xaa);
    assert_eq!(pkt[23], 0xbb);
    assert_eq!(pkt[24], 0xcc);
    assert_eq!(pkt[25], 0xdd);
    assert_eq!(pkt[26], 0xee);
    assert_eq!(pkt[27], 0xff);

    assert_eq!(pkt[28], 192);
    assert_eq!(pkt[29], 168);
    assert_eq!(pkt[30], 1);
    assert_eq!(pkt[31], 10);

    assert_eq!(pkt[32], 0xff);
    assert_eq!(pkt[33], 0xff);
    assert_eq!(pkt[34], 0xff);
    assert_eq!(pkt[35], 0xff);
    assert_eq!(pkt[36], 0xff);
    assert_eq!(pkt[37], 0xff);

    assert_eq!(pkt[38], 192);
    assert_eq!(pkt[39], 168);
    assert_eq!(pkt[40], 1);
    assert_eq!(pkt[41], 1);
}

#[test]
fn ip_to_range_simple_slash_24() {
    let ip = Ipv4Addr::new(192, 168, 1, 100);
    let netmask: u32 = !((1u32 << (32 - 24)) - 1);
    let range = ip_to_range(ip, netmask);

    assert_eq!(range.len(), 253);
    assert!(range.contains(&Ipv4Addr::new(192, 168, 1, 1)));
    assert!(range.contains(&Ipv4Addr::new(192, 168, 1, 254)));
    assert!(!range.contains(&Ipv4Addr::new(192, 168, 1, 100)));
}

#[test]
fn ip_to_range_excludes_self() {
    let ip = Ipv4Addr::new(10, 0, 0, 5);
    let netmask: u32 = !((1u32 << (32 - 24)) - 1);
    let range = ip_to_range(ip, netmask);
    assert!(!range.contains(&Ipv4Addr::new(10, 0, 0, 5)));
}

#[test]
fn ip_to_range_small_slash_30() {
    let ip = Ipv4Addr::new(10, 0, 0, 1);
    let netmask: u32 = !((1u32 << (32 - 30)) - 1);
    let range = ip_to_range(ip, netmask);
    assert_eq!(range.len(), 1);
    assert_eq!(range[0], Ipv4Addr::new(10, 0, 0, 2));
}

#[test]
fn ip_to_range_slash_16() {
    let ip = Ipv4Addr::new(172, 16, 0, 1);
    let netmask: u32 = !((1u32 << (32 - 16)) - 1);
    let range = ip_to_range(ip, netmask);
    assert_eq!(range.len(), 65533);
    assert!(!range.contains(&Ipv4Addr::new(172, 16, 0, 1)));
    assert!(range.contains(&Ipv4Addr::new(172, 16, 0, 2)));
    assert!(range.contains(&Ipv4Addr::new(172, 16, 255, 254)));
}

#[test]
fn ip_to_range_slash_28() {
    let ip = Ipv4Addr::new(192, 168, 1, 16);
    let netmask: u32 = !((1u32 << (32 - 28)) - 1);
    let range = ip_to_range(ip, netmask);
    assert_eq!(range.len(), 14);
    assert!(range.contains(&Ipv4Addr::new(192, 168, 1, 17)));
    assert!(range.contains(&Ipv4Addr::new(192, 168, 1, 30)));
}

#[test]
fn arp_request_different_ips() {
    let mac = pnet::util::MacAddr::new(0x00, 0x11, 0x22, 0x33, 0x44, 0x55);
    let pkt1 = build_arp_request(mac, Ipv4Addr::new(10, 0, 0, 1), Ipv4Addr::new(10, 0, 0, 2));
    let pkt2 = build_arp_request(mac, Ipv4Addr::new(10, 0, 0, 1), Ipv4Addr::new(10, 0, 0, 99));
    assert_ne!(&pkt1[38..42], &pkt2[38..42]);
}

#[test]
fn parse_arp_reply_accepts_only_replies() {
    let mac = pnet::util::MacAddr::new(0x00, 0x11, 0x22, 0x33, 0x44, 0x55);
    let ip = Ipv4Addr::new(10, 0, 0, 7);
    let mut packet = build_arp_request(mac, ip, Ipv4Addr::new(10, 0, 0, 1));
    assert_eq!(parse_arp_reply(&packet), None);

    packet[21] = 2;
    assert_eq!(parse_arp_reply(&packet), Some((ip, mac)));
    assert_eq!(parse_arp_reply(&packet[..30]), None);
    assert_eq!(parse_arp_reply(&[]), None);

    packet[12] = 0x86;
    assert_eq!(parse_arp_reply(&packet), None);
}
