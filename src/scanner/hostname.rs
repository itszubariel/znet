use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{ mpsc, Arc, Mutex };
use std::time::{ Duration, Instant };

const LOOKUP_THREADS: usize = 16;

pub fn resolve_hostname(ip: &str) -> String {
    let addr: IpAddr = match ip.parse() {
        Ok(a) => a,
        Err(_) => {
            return "Unknown".to_string();
        }
    };
    match dns_lookup::lookup_addr(&addr) {
        Ok(name) if !name.is_empty() && name != ip => name,
        _ => "Unknown".to_string(),
    }
}

pub fn resolve_hostnames(ips: Vec<String>, timeout: Duration) -> HashMap<String, String> {
    let deadline = Instant::now() + timeout;
    let expected = ips.len();
    let workers = expected.min(LOOKUP_THREADS);
    let queue = Arc::new(Mutex::new(ips));
    let (tx, rx) = mpsc::channel();

    for _ in 0..workers {
        let queue = Arc::clone(&queue);
        let tx = tx.clone();
        std::thread::spawn(move || {
            loop {
                let next = queue.lock().unwrap().pop();
                let Some(ip) = next else {
                    break;
                };
                let name = resolve_hostname(&ip);
                if tx.send((ip, name)).is_err() {
                    break;
                }
            }
        });
    }
    drop(tx);

    let mut names = HashMap::new();
    while names.len() < expected {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok((ip, name)) => {
                names.insert(ip, name);
            }
            Err(_) => {
                break;
            }
        }
    }
    queue.lock().unwrap().clear();
    names
}
