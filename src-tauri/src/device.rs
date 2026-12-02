//! Watches USB/Bluetooth HID devices so the app knows when your mouse is plugged in.

use crate::config::DeviceId;
use hidapi::HidApi;
use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MouseDevice {
    pub vendor_id: u16,
    pub product_id: u16,
    pub name: String,
    pub manufacturer: String,
}

/// Latest list of connected mice (shared with the UI commands).
pub static DEVICES: Mutex<Vec<MouseDevice>> = Mutex::new(Vec::new());

pub fn current() -> Vec<MouseDevice> {
    DEVICES.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub fn is_connected(target: &Option<DeviceId>, mice: &[MouseDevice]) -> bool {
    match target {
        Some(t) => mice
            .iter()
            .any(|m| m.vendor_id == t.vendor_id && m.product_id == t.product_id),
        None => false,
    }
}

fn list_mice(api: &mut HidApi) -> Vec<MouseDevice> {
    if let Err(e) = api.refresh_devices() {
        eprintln!("hid: refresh failed: {e}");
    }
    let mut out: Vec<MouseDevice> = Vec::new();
    for d in api.device_list() {
        // HID usage page 0x01 (Generic Desktop), usage 0x02 (Mouse).
        if d.usage_page() != 0x01 || d.usage() != 0x02 {
            continue;
        }
        let m = MouseDevice {
            vendor_id: d.vendor_id(),
            product_id: d.product_id(),
            name: d
                .product_string()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("Unknown mouse")
                .trim()
                .to_string(),
            manufacturer: d.manufacturer_string().unwrap_or("").trim().to_string(),
        };
        if !out
            .iter()
            .any(|x| x.vendor_id == m.vendor_id && x.product_id == m.product_id)
        {
            out.push(m);
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Polls the HID device list every 2 s and calls `on_change(mice)` whenever it changes.
pub fn spawn_watcher<F>(mut on_change: F)
where
    F: FnMut(Vec<MouseDevice>) + Send + 'static,
{
    std::thread::Builder::new()
        .name("device-watcher".into())
        .spawn(move || {
            let mut api = match HidApi::new() {
                Ok(api) => api,
                Err(e) => {
                    eprintln!("hid: could not start: {e}");
                    return;
                }
            };
            let mut last: Option<Vec<MouseDevice>> = None;
            loop {
                let mice = list_mice(&mut api);
                if last.as_ref() != Some(&mice) {
                    *DEVICES.lock().unwrap_or_else(|e| e.into_inner()) = mice.clone();
                    on_change(mice.clone());
                    last = Some(mice);
                }
                std::thread::sleep(Duration::from_secs(2));
            }
        })
        .expect("failed to start device watcher");
}
