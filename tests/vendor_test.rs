use znet::scanner::vendor::VendorLookup;

const TEST_CSV: &str =
    "Registry,Assignment,Organization Name,Organization Address
MA-L,001A2B,Test Corp,\"123 Main St, City ST US 12345\"
MA-L,AABBCC,Another Company,456 Oak Ave
MA-L,112233,\"Quoted, Name\",789 Pine Rd
MA-L,FFFFFF,Private,
MA-L,DEADBE,Wired Inc,321 Elm St
";

fn make_lookup() -> VendorLookup {
    VendorLookup::from_oui_csv(TEST_CSV)
}

#[test]
fn lookup_known_vendor_colon_separator() {
    let v = make_lookup();
    assert_eq!(v.lookup("00:1A:2B:00:00:01"), "Test Corp");
}

#[test]
fn lookup_known_vendor_dash_separator() {
    let v = make_lookup();
    assert_eq!(v.lookup("AA-BB-CC-00-00:02"), "Another Company");
}

#[test]
fn lookup_known_vendor_no_separator() {
    let v = make_lookup();
    assert_eq!(v.lookup("AABBCC000003"), "Another Company");
}

#[test]
fn lookup_quoted_org_name() {
    let v = make_lookup();
    assert_eq!(v.lookup("11:22:33:00:00:04"), "Quoted, Name");
}

#[test]
fn lookup_private_excluded() {
    let v = make_lookup();
    assert_eq!(v.lookup("FF:FF:FF:00:00:05"), "Unknown");
}

#[test]
fn lookup_unknown_mac() {
    let v = make_lookup();
    assert_eq!(v.lookup("00:00:00:00:00:00"), "Unknown");
}

#[test]
fn lookup_case_insensitive() {
    let v = make_lookup();
    assert_eq!(v.lookup("aa:bb:cc:00:00:01"), "Another Company");
}

#[test]
fn lookup_prefix_only_uses_first_6_hex() {
    let v = make_lookup();
    assert_eq!(v.lookup("DE:AD:BE:EF:00:01"), "Wired Inc");
}

#[test]
fn lookup_empty_csv() {
    let v = VendorLookup::from_oui_csv("");
    assert_eq!(v.lookup("00:1A:2B:00:00:01"), "Unknown");
}

#[test]
fn lookup_header_only_csv() {
    let v = VendorLookup::from_oui_csv(
        "Registry,Assignment,Organization Name,Organization Address\n"
    );
    assert_eq!(v.lookup("00:1A:2B:00:00:01"), "Unknown");
}

#[test]
fn lookup_real_oui_database() {
    let csv = include_str!("../assets/ieee-oui.csv");
    let v = VendorLookup::from_oui_csv(csv);
    let result = v.lookup("E8:0A:B9:00:00:01");
    assert_ne!(result, "Unknown");
    assert!(result.contains("Cisco"), "Expected Cisco, got: {}", result);
}

#[test]
fn lookup_mac_with_mixed_separators() {
    let v = make_lookup();
    assert_eq!(v.lookup("00-1A:2B:AA:BB:CC"), "Test Corp");
}

#[test]
fn csv_with_blank_lines() {
    let csv =
        "\n\nRegistry,Assignment,Organization Name,Organization Address\n\nMA-L,AAAAAA,Foo Inc,Address\n\n\n";
    let v = VendorLookup::from_oui_csv(csv);
    assert_eq!(v.lookup("AA:AA:AA:00:00:01"), "Foo Inc");
}

#[test]
fn lookup_org_name_with_escaped_quotes() {
    let v = VendorLookup::from_oui_csv("MA-L,388A21,\"UAB \"\"Teltonika Telematics\"\"\",Vilnius\n");
    assert_eq!(v.lookup("38:8A:21:00:00:01"), "UAB \"Teltonika Telematics\"");
}

#[test]
fn lookup_randomized_mac() {
    let v = make_lookup();
    assert_eq!(v.lookup("5a:11:22:33:44:55"), "Randomized MAC");
    assert_eq!(v.lookup("5b:11:22:33:44:55"), "Unknown");
}
