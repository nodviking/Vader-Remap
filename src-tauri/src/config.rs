//! Persistent user settings (stored as JSON in the app's config folder).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// What a mouse button should do.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    /// Leave the button alone.
    Default,
    /// Swallow the click entirely.
    Disabled,
    /// Press a keyboard shortcut. With `hold`, the key stays down while the button is held.
    Shortcut {
        key: String,
        #[serde(default)]
        modifiers: Vec<String>,
        #[serde(default)]
        hold: bool,
    },
    /// Act like a different mouse button (0 left, 1 right, 2 middle, 3 back, 4 forward).
    MouseButton { button: u32 },
    /// Run a shell command (e.g. `open -a Spotify`, an osascript one-liner).
    Command { command: String },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Mapping {
    pub action: Action,
    /// Friendly name shown in the UI, e.g. "Copy" or "Mission Control".
    #[serde(default)]
    pub label: Option<String>,
}

/// The mouse the user picked, identified by its USB vendor/product id.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DeviceId {
    pub vendor_id: u16,
    pub product_id: u16,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    /// Master switch.
    pub enabled: bool,
    /// Only remap while the chosen mouse is plugged in.
    pub only_when_connected: bool,
    pub device: Option<DeviceId>,
    /// Button numbers shown in the UI (extra buttons get added when detected).
    pub known_buttons: Vec<u32>,
    /// Button number → mapping. Button 0 (left click) is never remapped.
    pub mappings: BTreeMap<u32, Mapping>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            only_when_connected: true,
            device: None,
            known_buttons: vec![0, 1, 2, 3, 4],
            mappings: BTreeMap::new(),
        }
    }
}

impl Config {
    pub fn load(path: &Path) -> Self {
        match fs::read_to_string(path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_else(|e| {
                eprintln!(
                    "config: could not parse {}: {e}; using defaults",
                    path.display()
                );
                Config::default()
            }),
            Err(_) => Config::default(),
        }
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        // Write to a temp file then rename, so a crash never leaves a half-written config.
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, text).map_err(|e| e.to_string())?;
        fs::rename(&tmp, path).map_err(|e| e.to_string())
    }

    /// Drops anything unsafe or meaningless before the config is used.
    pub fn sanitize(&mut self) {
        // Remapping left click could leave you unable to click anything, so it's locked.
        self.mappings.remove(&0);
        self.mappings
            .retain(|b, m| *b < 32 && m.action != Action::Default);
        for b in [0, 1, 2, 3, 4] {
            if !self.known_buttons.contains(&b) {
                self.known_buttons.push(b);
            }
        }
        self.known_buttons.retain(|b| *b < 32);
        self.known_buttons.sort_unstable();
        self.known_buttons.dedup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_json_from_ui() {
        let json = r#"{
            "enabled": true,
            "only_when_connected": false,
            "device": {"vendor_id": 1234, "product_id": 5678, "name": "Vader Pro"},
            "known_buttons": [0,1,2,3,4,5],
            "mappings": {
                "0": {"action": {"type": "disabled"}},
                "3": {"action": {"type": "shortcut", "key": "c", "modifiers": ["cmd"]}, "label": "Copy"},
                "4": {"action": {"type": "mouse_button", "button": 2}},
                "5": {"action": {"type": "command", "command": "open -a Calculator"}},
                "2": {"action": {"type": "default"}}
            }
        }"#;
        let mut c: Config = serde_json::from_str(json).unwrap();
        c.sanitize();
        assert!(!c.mappings.contains_key(&0));
        assert!(!c.mappings.contains_key(&2));
        assert_eq!(c.mappings.len(), 3);
        assert_eq!(
            c.mappings[&3].action,
            Action::Shortcut {
                key: "c".into(),
                modifiers: vec!["cmd".into()],
                hold: false
            }
        );
        let back = serde_json::to_string(&c).unwrap();
        let again: Config = serde_json::from_str(&back).unwrap();
        assert_eq!(again, c);
    }

    #[test]
    fn partial_config_uses_defaults() {
        let c: Config = serde_json::from_str("{}").unwrap();
        assert!(c.enabled);
        assert_eq!(c.known_buttons, vec![0, 1, 2, 3, 4]);
    }
}
