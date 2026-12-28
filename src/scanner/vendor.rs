use std::collections::HashMap;

pub struct VendorLookup {
    prefixes: HashMap<String, String>,
}

impl VendorLookup {
    pub fn from_oui_csv(csv_data: &str) -> Self {
        let mut prefixes = HashMap::new();
        for line in csv_data.lines() {
            let Some(rest) = line.trim().strip_prefix("MA-L,") else {
                continue;
            };
            let Some((prefix, after_prefix)) = rest.split_once(',') else {
                continue;
            };
            let org_name = first_field(after_prefix).trim().to_string();
            if !org_name.is_empty() && org_name != "Private" {
                prefixes.insert(prefix.trim().to_uppercase(), org_name);
            }
        }
        VendorLookup { prefixes }
    }

    pub fn lookup(&self, mac: &str) -> String {
        let prefix: String = mac
            .chars()
            .filter(|c| *c != ':' && *c != '-')
            .take(6)
            .collect::<String>()
            .to_uppercase();
        if let Some(name) = self.prefixes.get(&prefix) {
            return name.clone();
        }
        if is_randomized(&prefix) {
            return "Randomized MAC".to_string();
        }
        "Unknown".to_string()
    }
}

fn is_randomized(prefix: &str) -> bool {
    prefix
        .get(..2)
        .and_then(|octet| u8::from_str_radix(octet, 16).ok())
        .is_some_and(|octet| (octet & 0b11) == 0b10)
}

fn first_field(input: &str) -> String {
    let Some(quoted) = input.strip_prefix('"') else {
        return input.split(',').next().unwrap_or(input).to_string();
    };
    let mut field = String::new();
    let mut chars = quoted.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '"' {
            field.push(c);
        } else if chars.next_if_eq(&'"').is_some() {
            field.push('"');
        } else {
            break;
        }
    }
    field
}
