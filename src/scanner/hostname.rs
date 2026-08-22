use std::net::IpAddr;

pub fn resolve_hostname(ip: &str) -> String {
    let addr: IpAddr = match ip.parse() {
        Ok(a) => a,
        Err(_) => {
            return "Unknown".to_string();
        }
    };
    match dns_lookup::lookup_addr(&addr) {
        Ok(name) => name,
        Err(_) => "Unknown".to_string(),
    }
}
