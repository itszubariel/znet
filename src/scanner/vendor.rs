use std::collections::HashMap;

pub struct VendorLookup {
    prefixes: HashMap<String, String>,
}

impl VendorLookup {
    pub fn from_oui_csv(csv_data: &str) -> Self {
        let mut prefixes = HashMap::new();
        for line in csv_data.lines().skip(1) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            if let Some(rest) = trimmed.strip_prefix("MA-L,") {
                if let Some(comma_pos) = rest.find(',') {
                    let mac_prefix = rest[..comma_pos].trim().to_uppercase();
                    let after_name = &rest[comma_pos + 1..];
                    let org_name = if after_name.starts_with('"') {
                        after_name
                            .strip_prefix('"')
                            .and_then(|s| s.find('"'))
                            .map(|i| &after_name[1..=i])
                            .unwrap_or(after_name)
                            .trim()
                            .to_string()
                    } else {
                        after_name.split(',').next().unwrap_or(after_name).trim().to_string()
                    };
                    if !org_name.is_empty() && org_name != "Private" {
                        prefixes.insert(mac_prefix, org_name);
                    }
                }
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
        self.prefixes
            .get(&prefix)
            .cloned()
            .unwrap_or_else(|| "Unknown".to_string())
    }
}
