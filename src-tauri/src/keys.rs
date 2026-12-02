//! Key-name → virtual key code tables.
//! macOS: ANSI layout codes from HIToolbox/Events.h. Windows: VK_* codes from WinUser.h.
//! The FLAG_* bits are shared; on Windows FLAG_COMMAND means the Windows key.

pub const FLAG_SHIFT: u64 = 0x0002_0000;
pub const FLAG_CONTROL: u64 = 0x0004_0000;
pub const FLAG_OPTION: u64 = 0x0008_0000;
pub const FLAG_COMMAND: u64 = 0x0010_0000;
pub const FLAG_FN: u64 = 0x0080_0000;

/// Returns the CGEventFlags bit for a modifier name.
pub fn modifier_flag(name: &str) -> Option<u64> {
    match name.to_ascii_lowercase().as_str() {
        "cmd" | "command" | "meta" | "super" => Some(FLAG_COMMAND),
        "shift" => Some(FLAG_SHIFT),
        "ctrl" | "control" => Some(FLAG_CONTROL),
        "alt" | "option" | "opt" => Some(FLAG_OPTION),
        "win" | "windows" => Some(FLAG_COMMAND),
        "fn" => Some(FLAG_FN),
        _ => None,
    }
}

/// Returns the macOS virtual key code for a key name such as "a", "f5", "up", "space".
#[cfg(not(target_os = "windows"))]
pub fn keycode(name: &str) -> Option<u16> {
    let k = name.to_ascii_lowercase();
    let code = match k.as_str() {
        "a" => 0x00,
        "s" => 0x01,
        "d" => 0x02,
        "f" => 0x03,
        "h" => 0x04,
        "g" => 0x05,
        "z" => 0x06,
        "x" => 0x07,
        "c" => 0x08,
        "v" => 0x09,
        "b" => 0x0B,
        "q" => 0x0C,
        "w" => 0x0D,
        "e" => 0x0E,
        "r" => 0x0F,
        "y" => 0x10,
        "t" => 0x11,
        "1" => 0x12,
        "2" => 0x13,
        "3" => 0x14,
        "4" => 0x15,
        "6" => 0x16,
        "5" => 0x17,
        "=" => 0x18,
        "9" => 0x19,
        "7" => 0x1A,
        "-" => 0x1B,
        "8" => 0x1C,
        "0" => 0x1D,
        "]" => 0x1E,
        "o" => 0x1F,
        "u" => 0x20,
        "[" => 0x21,
        "i" => 0x22,
        "p" => 0x23,
        "return" | "enter" => 0x24,
        "l" => 0x25,
        "j" => 0x26,
        "'" => 0x27,
        "k" => 0x28,
        ";" => 0x29,
        "\\" => 0x2A,
        "," => 0x2B,
        "/" => 0x2C,
        "n" => 0x2D,
        "m" => 0x2E,
        "." => 0x2F,
        "tab" => 0x30,
        "space" => 0x31,
        "`" => 0x32,
        "delete" | "backspace" => 0x33,
        "escape" | "esc" => 0x35,
        "f17" => 0x40,
        "f18" => 0x4F,
        "f19" => 0x50,
        "f20" => 0x5A,
        "f5" => 0x60,
        "f6" => 0x61,
        "f7" => 0x62,
        "f3" => 0x63,
        "f8" => 0x64,
        "f9" => 0x65,
        "f11" => 0x67,
        "f13" => 0x69,
        "f16" => 0x6A,
        "f14" => 0x6B,
        "f10" => 0x6D,
        "f12" => 0x6F,
        "f15" => 0x71,
        "home" => 0x73,
        "pageup" => 0x74,
        "forwarddelete" => 0x75,
        "f4" => 0x76,
        "end" => 0x77,
        "f2" => 0x78,
        "pagedown" => 0x79,
        "f1" => 0x7A,
        "left" => 0x7B,
        "right" => 0x7C,
        "down" => 0x7D,
        "up" => 0x7E,
        _ => return None,
    };
    Some(code)
}

/// Returns the Windows virtual key code (VK_*) for a key name.
#[cfg(target_os = "windows")]
pub fn keycode(name: &str) -> Option<u16> {
    let k = name.to_ascii_lowercase();
    let b = k.as_bytes();
    if b.len() == 1 && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit()) {
        return Some(b[0].to_ascii_uppercase() as u16); // VK_A..VK_Z, VK_0..VK_9
    }
    if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u16>().ok()) {
        if (1..=24).contains(&n) {
            return Some(0x6F + n); // VK_F1 = 0x70
        }
    }
    let code = match k.as_str() {
        "space" => 0x20,
        "return" | "enter" => 0x0D,
        "tab" => 0x09,
        "escape" | "esc" => 0x1B,
        "delete" | "backspace" => 0x08,
        "forwarddelete" => 0x2E,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" => 0x21,
        "pagedown" => 0x22,
        "-" => 0xBD,
        "=" => 0xBB,
        "[" => 0xDB,
        "]" => 0xDD,
        "\\" => 0xDC,
        ";" => 0xBA,
        "'" => 0xDE,
        "," => 0xBC,
        "." => 0xBE,
        "/" => 0xBF,
        "`" => 0xC0,
        "volumeup" => 0xAF,
        "volumedown" => 0xAE,
        "mute" => 0xAD,
        "playpause" => 0xB3,
        "nexttrack" => 0xB0,
        "prevtrack" => 0xB1,
        "browserback" => 0xA6,
        "browserforward" => 0xA7,
        _ => return None,
    };
    Some(code)
}

/// Windows keys that must be sent with KEYEVENTF_EXTENDEDKEY.
#[cfg(target_os = "windows")]
pub fn is_extended(vk: u16) -> bool {
    matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0xA6 | 0xA7 | 0xAD..=0xB3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "macos")]
    fn known_keys() {
        assert_eq!(keycode("A"), Some(0));
        assert_eq!(keycode("up"), Some(0x7E));
        assert_eq!(keycode("f5"), Some(0x60));
        assert_eq!(keycode("nope"), None);
        assert_eq!(modifier_flag("Cmd"), Some(FLAG_COMMAND));
    }
}
