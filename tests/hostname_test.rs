use znet::scanner::hostname::resolve_hostname;

#[test]
fn resolve_localhost() {
    let result = resolve_hostname("127.0.0.1");
    assert!(!result.is_empty());
    assert_ne!(result, "Unknown");
}

#[test]
fn resolve_invalid_ip_returns_unknown() {
    let result = resolve_hostname("not-an-ip");
    assert_eq!(result, "Unknown");
}

#[test]
fn resolve_private_ip() {
    let result = resolve_hostname("192.168.1.1");
    assert!(!result.is_empty());
}

#[test]
fn resolve_loopback_v6() {
    let result = resolve_hostname("::1");
    assert!(!result.is_empty());
}

#[test]
fn resolve_unreachable_ip_returns_unknown() {
    let result = resolve_hostname("192.0.2.1");
    assert_eq!(result, "Unknown");
}

#[test]
fn resolve_empty_string_returns_unknown() {
    let result = resolve_hostname("");
    assert_eq!(result, "Unknown");
}

#[test]
fn resolve_garbage_returns_unknown() {
    let result = resolve_hostname("999.999.999.999");
    assert_eq!(result, "Unknown");
}

#[test]
fn resolve_class_a() {
    let result = resolve_hostname("10.0.0.1");
    assert!(!result.is_empty());
}
