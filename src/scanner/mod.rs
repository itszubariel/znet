pub mod arp;
pub mod hostname;
pub mod types;
pub mod vendor;

use once_cell::sync::Lazy;
use types::ScanResult;

pub static VENDOR_DB: Lazy<vendor::VendorLookup> = Lazy::new(|| {
    let csv = include_str!("../../assets/ieee-oui.csv");
    vendor::VendorLookup::from_oui_csv(csv)
});

pub fn scan(interface: Option<&str>) -> Result<ScanResult, String> {
    arp::scan(&VENDOR_DB, interface)
}
