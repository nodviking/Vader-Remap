//! Lock-light runtime state read by the event-tap callback on every mouse click.

use crate::config::{Action, Config};
use crate::keys;
use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

/// An action pre-resolved into exactly what the event tap needs to do.
#[derive(Debug, Clone, PartialEq)]
pub enum Compiled {
    Disabled,
    Key { code: u16, flags: u64, hold: bool },
    Button(u32),
    Command(String),
}

#[derive(Debug, Default)]
pub struct Runtime {
    pub enabled: bool,
    /// True when remapping must wait for the chosen mouse to be connected.
    pub requires_device: bool,
    pub device_connected: bool,
    pub mappings: HashMap<u32, Compiled>,
}

impl Runtime {
    pub fn is_active(&self) -> bool {
        self.enabled && (!self.requires_device || self.device_connected)
    }
}

static RUNTIME: OnceLock<RwLock<Runtime>> = OnceLock::new();

pub fn runtime() -> &'static RwLock<Runtime> {
    RUNTIME.get_or_init(|| RwLock::new(Runtime::default()))
}

pub fn compile(action: &Action) -> Option<Compiled> {
    match action {
        Action::Default => None,
        Action::Disabled => Some(Compiled::Disabled),
        Action::Shortcut {
            key,
            modifiers,
            hold,
        } => {
            let code = keys::keycode(key)?;
            let flags = modifiers
                .iter()
                .filter_map(|m| keys::modifier_flag(m))
                .fold(0u64, |acc, f| acc | f);
            Some(Compiled::Key {
                code,
                flags,
                hold: *hold,
            })
        }
        Action::MouseButton { button } if *button < 32 => Some(Compiled::Button(*button)),
        Action::MouseButton { .. } => None,
        Action::Command { command } if !command.trim().is_empty() => {
            Some(Compiled::Command(command.clone()))
        }
        Action::Command { .. } => None,
    }
}

/// Pushes a (sanitized) config into the runtime used by the hook.
pub fn apply_config(cfg: &Config) {
    let mappings = cfg
        .mappings
        .iter()
        .filter(|(b, _)| **b != 0)
        .filter_map(|(b, m)| compile(&m.action).map(|c| (*b, c)))
        .collect();
    let mut rt = runtime().write().unwrap_or_else(|e| e.into_inner());
    rt.enabled = cfg.enabled;
    rt.requires_device = cfg.only_when_connected && cfg.device.is_some();
    rt.mappings = mappings;
}

pub fn set_connected(connected: bool) {
    runtime()
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .device_connected = connected;
}

pub fn is_active() -> bool {
    runtime()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .is_active()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "macos")]
    fn compiles_shortcut() {
        let a = Action::Shortcut {
            key: "t".into(),
            modifiers: vec!["cmd".into(), "shift".into()],
            hold: false,
        };
        assert_eq!(
            compile(&a),
            Some(Compiled::Key {
                code: 0x11,
                flags: keys::FLAG_COMMAND | keys::FLAG_SHIFT,
                hold: false
            })
        );
        let bad = Action::Shortcut {
            key: "???".into(),
            modifiers: vec![],
            hold: false,
        };
        assert_eq!(compile(&bad), None);
    }

    #[test]
    fn active_rules() {
        let mut rt = Runtime {
            enabled: true,
            requires_device: true,
            ..Default::default()
        };
        assert!(!rt.is_active());
        rt.device_connected = true;
        assert!(rt.is_active());
        rt.enabled = false;
        assert!(!rt.is_active());
    }
}
