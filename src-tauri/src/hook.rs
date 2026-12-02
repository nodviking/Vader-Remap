//! System-wide mouse hook.
//!
//! On Windows it uses a low-level mouse hook; see the `win` module.
//! On macOS this installs a Quartz event tap (needs Accessibility permission). The tap
//! sees every right/middle/side-button event before any app does, so it can swallow the
//! click, send a keyboard shortcut instead, or turn it into a different mouse button.

use crate::state::Compiled;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::OnceLock;

/// Messages from the hook thread to the app (handled off the hot path).
#[derive(Debug)]
pub enum HookMsg {
    Button { button: u32, down: bool },
    RunCommand(String),
}

static SENDER: OnceLock<Sender<HookMsg>> = OnceLock::new();

pub fn init_channel() -> Receiver<HookMsg> {
    let (tx, rx) = channel();
    let _ = SENDER.set(tx);
    rx
}

fn send(msg: HookMsg) {
    if let Some(tx) = SENDER.get() {
        let _ = tx.send(msg);
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Phase {
    Down,
    Up,
    Drag,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Effect {
    /// Let the original event through untouched.
    Pass,
    /// Swallow the event.
    Drop,
    /// Turn the event into this mouse button.
    Rewrite(u32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum KeyOp {
    None,
    Tap(u16, u64),
    Down(u16, u64),
    Up(u16, u64),
}

/// Pure decision logic: given a button phase and its mapping, what should happen.
pub fn plan(phase: Phase, action: Option<&Compiled>) -> (Effect, KeyOp, Option<String>) {
    match action {
        None => (Effect::Pass, KeyOp::None, None),
        Some(Compiled::Disabled) => (Effect::Drop, KeyOp::None, None),
        Some(Compiled::Button(t)) => (Effect::Rewrite(*t), KeyOp::None, None),
        Some(Compiled::Key { code, flags, hold }) => {
            let op = match (phase, hold) {
                (Phase::Down, false) => KeyOp::Tap(*code, *flags),
                (Phase::Down, true) => KeyOp::Down(*code, *flags),
                (Phase::Up, true) => KeyOp::Up(*code, *flags),
                _ => KeyOp::None,
            };
            (Effect::Drop, op, None)
        }
        Some(Compiled::Command(cmd)) => {
            let run = if phase == Phase::Down {
                Some(cmd.clone())
            } else {
                None
            };
            (Effect::Drop, KeyOp::None, run)
        }
    }
}

/// Quartz event type for `button` in a given phase.
pub fn event_type_for(button: u32, phase: Phase) -> u32 {
    match (button, phase) {
        (0, Phase::Down) => 1,
        (0, Phase::Up) => 2,
        (0, Phase::Drag) => 6,
        (1, Phase::Down) => 3,
        (1, Phase::Up) => 4,
        (1, Phase::Drag) => 7,
        (_, Phase::Down) => 25,
        (_, Phase::Up) => 26,
        (_, Phase::Drag) => 27,
    }
}

#[cfg(target_os = "macos")]
pub use macos::{is_running, is_trusted, start};

#[cfg(target_os = "windows")]
pub use win::{is_running, is_trusted, start};

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn is_trusted(_prompt: bool) -> bool {
    false
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn is_running() -> bool {
    false
}
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub fn start() -> Result<(), String> {
    Err("Only macOS and Windows are supported".into())
}

/// Windows: a low-level mouse hook (WH_MOUSE_LL). No permission is needed, but like
/// every non-elevated app it cannot see clicks inside windows running as administrator.
#[cfg(target_os = "windows")]
mod win {
    use super::*;
    use crate::{keys, state};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Mutex;
    use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    /// Tag stamped on input we inject, so we never remap our own output.
    const MAGIC: usize = 0x5641_4452; // "VADR"

    static RUNNING: AtomicBool = AtomicBool::new(false);
    static PRESSED: Mutex<[Option<Compiled>; 32]> = Mutex::new([const { None }; 32]);

    pub fn is_running() -> bool {
        RUNNING.load(Ordering::SeqCst)
    }

    pub fn is_trusted(_prompt: bool) -> bool {
        true
    }

    pub fn start() -> Result<(), String> {
        if RUNNING.load(Ordering::SeqCst) {
            return Ok(());
        }
        let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
        std::thread::Builder::new()
            .name("mouse-hook".into())
            .spawn(move || unsafe {
                let hook =
                    SetWindowsHookExW(WH_MOUSE_LL, Some(hook_proc), GetModuleHandleW(null()), 0);
                if hook.is_null() {
                    let _ = tx.send(Err("Windows refused the mouse hook".into()));
                    return;
                }
                RUNNING.store(true, Ordering::SeqCst);
                let _ = tx.send(Ok(()));
                // The hook only fires while this thread pumps messages.
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                UnhookWindowsHookEx(hook);
                RUNNING.store(false, Ordering::SeqCst);
            })
            .map_err(|e| e.to_string())?;
        rx.recv().map_err(|e| e.to_string())?
    }

    unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            let info = &*(lparam as *const MSLLHOOKSTRUCT);
            // Never let a panic unwind into Windows.
            let swallow =
                std::panic::catch_unwind(|| handle(wparam as u32, info)).unwrap_or(false);
            if swallow {
                return 1;
            }
        }
        CallNextHookEx(null_mut(), code, wparam, lparam)
    }

    /// Returns true when the original click must be swallowed.
    fn handle(msg: u32, info: &MSLLHOOKSTRUCT) -> bool {
        if info.dwExtraInfo == MAGIC {
            return false;
        }
        let (button, phase) = match msg {
            WM_RBUTTONDOWN => (1, Phase::Down),
            WM_RBUTTONUP => (1, Phase::Up),
            WM_MBUTTONDOWN => (2, Phase::Down),
            WM_MBUTTONUP => (2, Phase::Up),
            WM_XBUTTONDOWN | WM_XBUTTONUP => {
                let b = match (info.mouseData >> 16) as u16 {
                    x if x == XBUTTON1 as u16 => 3, // back
                    x if x == XBUTTON2 as u16 => 4, // forward
                    _ => return false,
                };
                (b, if msg == WM_XBUTTONDOWN { Phase::Down } else { Phase::Up })
            }
            _ => return false,
        };
        send(HookMsg::Button {
            button,
            down: phase == Phase::Down,
        });

        let action: Option<Compiled> = {
            let mut pressed = PRESSED.lock().unwrap_or_else(|e| e.into_inner());
            let slot = &mut pressed[button as usize];
            match phase {
                Phase::Down => {
                    let rt = state::runtime().read().unwrap_or_else(|e| e.into_inner());
                    *slot = if rt.is_active() {
                        rt.mappings.get(&button).cloned()
                    } else {
                        None
                    };
                    slot.clone()
                }
                Phase::Drag => slot.clone(),
                Phase::Up => slot.take(),
            }
        };

        let (effect, key_op, command) = plan(phase, action.as_ref());
        match key_op {
            KeyOp::None => {}
            KeyOp::Tap(code, flags) => {
                send_key(code, flags, true);
                send_key(code, flags, false);
            }
            KeyOp::Down(code, flags) => send_key(code, flags, true),
            KeyOp::Up(code, flags) => send_key(code, flags, false),
        }
        if let Some(cmd) = command {
            send(HookMsg::RunCommand(cmd));
        }
        match effect {
            Effect::Pass => false,
            Effect::Drop => true,
            Effect::Rewrite(target) => {
                send_mouse(target, phase == Phase::Down);
                true
            }
        }
    }

    fn key_input(vk: u16, up: bool) -> INPUT {
        let mut flags = 0;
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        if keys::is_extended(vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: MAGIC,
                },
            },
        }
    }

    /// Presses (or releases) the key together with its modifiers.
    fn send_key(vk: u16, flags: u64, down: bool) {
        let mods: Vec<u16> = [
            (keys::FLAG_CONTROL, 0x11u16), // VK_CONTROL
            (keys::FLAG_SHIFT, 0x10),      // VK_SHIFT
            (keys::FLAG_OPTION, 0x12),     // VK_MENU (Alt)
            (keys::FLAG_COMMAND, 0x5B),    // VK_LWIN
        ]
        .iter()
        .filter(|(f, _)| flags & f != 0)
        .map(|(_, v)| *v)
        .collect();
        let mut inputs = Vec::with_capacity(mods.len() + 1);
        if down {
            inputs.extend(mods.iter().map(|m| key_input(*m, false)));
            inputs.push(key_input(vk, false));
        } else {
            inputs.push(key_input(vk, true));
            inputs.extend(mods.iter().rev().map(|m| key_input(*m, true)));
        }
        unsafe {
            SendInput(
                inputs.len() as u32,
                inputs.as_ptr(),
                std::mem::size_of::<INPUT>() as i32,
            );
        }
    }

    fn send_mouse(button: u32, down: bool) {
        let (flags, data) = match (button, down) {
            (0, true) => (MOUSEEVENTF_LEFTDOWN, 0),
            (0, false) => (MOUSEEVENTF_LEFTUP, 0),
            (1, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
            (1, false) => (MOUSEEVENTF_RIGHTUP, 0),
            (2, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
            (2, false) => (MOUSEEVENTF_MIDDLEUP, 0),
            (3, d) => (if d { MOUSEEVENTF_XDOWN } else { MOUSEEVENTF_XUP }, XBUTTON1 as i32),
            (4, d) => (if d { MOUSEEVENTF_XDOWN } else { MOUSEEVENTF_XUP }, XBUTTON2 as i32),
            _ => return,
        };
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: data as _,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: MAGIC,
                },
            },
        };
        unsafe {
            SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
        }
    }
}

#[cfg(target_os = "macos")]
#[allow(non_upper_case_globals, non_snake_case)]
mod macos {
    use super::*;
    use crate::state;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};
    use std::sync::Mutex;

    type CGEventRef = *mut c_void;
    type CFMachPortRef = *mut c_void;
    type CFRunLoopSourceRef = *mut c_void;
    type CFRunLoopRef = *mut c_void;
    type CFStringRef = *const c_void;
    type CFDictionaryRef = *const c_void;
    type CGEventTapProxy = *mut c_void;
    type TapCallback = extern "C" fn(CGEventTapProxy, u32, CGEventRef, *mut c_void) -> CGEventRef;

    #[repr(C)]
    struct Opaque {
        _private: [u8; 0],
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn CGEventTapCreate(
            tap: u32,
            place: u32,
            options: u32,
            events_of_interest: u64,
            callback: TapCallback,
            user_info: *mut c_void,
        ) -> CFMachPortRef;
        fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
        fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
        fn CGEventSetIntegerValueField(event: CGEventRef, field: u32, value: i64);
        fn CGEventSetType(event: CGEventRef, event_type: u32);
        fn CGEventCreateKeyboardEvent(
            source: *const c_void,
            key: u16,
            key_down: bool,
        ) -> CGEventRef;
        fn CGEventSetFlags(event: CGEventRef, flags: u64);
        fn CGEventPost(tap: u32, event: CGEventRef);
        fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> u8;
        static kAXTrustedCheckOptionPrompt: CFStringRef;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFMachPortCreateRunLoopSource(
            alloc: *const c_void,
            port: CFMachPortRef,
            order: isize,
        ) -> CFRunLoopSourceRef;
        fn CFRunLoopGetCurrent() -> CFRunLoopRef;
        fn CFRunLoopAddSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFStringRef);
        fn CFRunLoopRun();
        fn CFRelease(cf: *const c_void);
        fn CFDictionaryCreate(
            alloc: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            count: isize,
            key_callbacks: *const Opaque,
            value_callbacks: *const Opaque,
        ) -> CFDictionaryRef;
        static kCFRunLoopCommonModes: CFStringRef;
        static kCFBooleanTrue: *const c_void;
        static kCFBooleanFalse: *const c_void;
        static kCFTypeDictionaryKeyCallBacks: Opaque;
        static kCFTypeDictionaryValueCallBacks: Opaque;
    }

    const SESSION_EVENT_TAP: u32 = 1; // kCGSessionEventTap
    const HID_EVENT_TAP: u32 = 0; // kCGHIDEventTap
    const HEAD_INSERT: u32 = 0; // kCGHeadInsertEventTap
    const TAP_OPTION_DEFAULT: u32 = 0; // active tap: may modify / drop events

    const RIGHT_DOWN: u32 = 3;
    const RIGHT_UP: u32 = 4;
    const RIGHT_DRAGGED: u32 = 7;
    const OTHER_DOWN: u32 = 25;
    const OTHER_UP: u32 = 26;
    const OTHER_DRAGGED: u32 = 27;
    const TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
    const TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;

    const FIELD_BUTTON_NUMBER: u32 = 3; // kCGMouseEventButtonNumber
    const FIELD_USER_DATA: u32 = 42; // kCGEventSourceUserData
    /// Tag stamped on events we create, so we never remap our own output.
    const MAGIC: i64 = 0x5641_4452; // "VADR"

    static TAP: AtomicPtr<c_void> = AtomicPtr::new(null_mut());
    static RUNNING: AtomicBool = AtomicBool::new(false);
    /// The action chosen when each button went down, so its up/drag events
    /// get the same treatment even if settings change mid-press.
    static PRESSED: Mutex<[Option<Compiled>; 32]> = Mutex::new([const { None }; 32]);

    pub fn is_running() -> bool {
        RUNNING.load(Ordering::SeqCst)
    }

    /// Whether this app has Accessibility permission. With `prompt`, macOS shows its
    /// "allow this app to control your computer" dialog if not yet granted.
    pub fn is_trusted(prompt: bool) -> bool {
        unsafe {
            let keys = [kAXTrustedCheckOptionPrompt];
            let values = [if prompt {
                kCFBooleanTrue
            } else {
                kCFBooleanFalse
            }];
            let dict = CFDictionaryCreate(
                null(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                &kCFTypeDictionaryKeyCallBacks,
                &kCFTypeDictionaryValueCallBacks,
            );
            let trusted = AXIsProcessTrustedWithOptions(dict) != 0;
            if !dict.is_null() {
                CFRelease(dict);
            }
            trusted
        }
    }

    /// Starts the event tap on its own thread with its own run loop.
    pub fn start() -> Result<(), String> {
        if RUNNING.load(Ordering::SeqCst) {
            return Ok(());
        }
        let (tx, rx) = std::sync::mpsc::channel::<Result<(), String>>();
        std::thread::Builder::new()
            .name("mouse-hook".into())
            .spawn(move || unsafe {
                let mask: u64 = [
                    RIGHT_DOWN,
                    RIGHT_UP,
                    RIGHT_DRAGGED,
                    OTHER_DOWN,
                    OTHER_UP,
                    OTHER_DRAGGED,
                ]
                .iter()
                .fold(0, |m, t| m | (1u64 << t));
                let tap = CGEventTapCreate(
                    SESSION_EVENT_TAP,
                    HEAD_INSERT,
                    TAP_OPTION_DEFAULT,
                    mask,
                    tap_callback,
                    null_mut(),
                );
                if tap.is_null() {
                    let _ = tx.send(Err(
                        "macOS refused the event tap. Give Vader Remap Accessibility access."
                            .into(),
                    ));
                    return;
                }
                TAP.store(tap, Ordering::SeqCst);
                let source = CFMachPortCreateRunLoopSource(null(), tap, 0);
                CFRunLoopAddSource(CFRunLoopGetCurrent(), source, kCFRunLoopCommonModes);
                CGEventTapEnable(tap, true);
                RUNNING.store(true, Ordering::SeqCst);
                let _ = tx.send(Ok(()));
                CFRunLoopRun();
                RUNNING.store(false, Ordering::SeqCst);
            })
            .map_err(|e| e.to_string())?;
        rx.recv().map_err(|e| e.to_string())?
    }

    extern "C" fn tap_callback(
        _proxy: CGEventTapProxy,
        etype: u32,
        event: CGEventRef,
        _info: *mut c_void,
    ) -> CGEventRef {
        if etype == TAP_DISABLED_BY_TIMEOUT || etype == TAP_DISABLED_BY_USER_INPUT {
            // macOS switches slow taps off; switch ours straight back on.
            let tap = TAP.load(Ordering::SeqCst);
            if !tap.is_null() {
                unsafe { CGEventTapEnable(tap, true) };
            }
            return event;
        }
        // Never let a panic unwind into Quartz.
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe {
            handle(etype, event)
        }))
        .unwrap_or(event)
    }

    unsafe fn handle(etype: u32, event: CGEventRef) -> CGEventRef {
        if CGEventGetIntegerValueField(event, FIELD_USER_DATA) == MAGIC {
            return event;
        }
        let phase = match etype {
            RIGHT_DOWN | OTHER_DOWN => Phase::Down,
            RIGHT_UP | OTHER_UP => Phase::Up,
            RIGHT_DRAGGED | OTHER_DRAGGED => Phase::Drag,
            _ => return event,
        };
        let button = CGEventGetIntegerValueField(event, FIELD_BUTTON_NUMBER);
        if !(1..32).contains(&button) {
            return event;
        }
        let button = button as u32;
        if phase != Phase::Drag {
            send(HookMsg::Button {
                button,
                down: phase == Phase::Down,
            });
        }

        let action: Option<Compiled> = {
            let mut pressed = PRESSED.lock().unwrap_or_else(|e| e.into_inner());
            let slot = &mut pressed[button as usize];
            match phase {
                Phase::Down => {
                    let rt = state::runtime().read().unwrap_or_else(|e| e.into_inner());
                    *slot = if rt.is_active() {
                        rt.mappings.get(&button).cloned()
                    } else {
                        None
                    };
                    slot.clone()
                }
                Phase::Drag => slot.clone(),
                Phase::Up => slot.take(),
            }
        };

        let (effect, key_op, command) = plan(phase, action.as_ref());
        match key_op {
            KeyOp::None => {}
            KeyOp::Tap(code, flags) => {
                post_key(code, flags, true);
                post_key(code, flags, false);
            }
            KeyOp::Down(code, flags) => post_key(code, flags, true),
            KeyOp::Up(code, flags) => post_key(code, flags, false),
        }
        if let Some(cmd) = command {
            send(HookMsg::RunCommand(cmd));
        }
        match effect {
            Effect::Pass => event,
            Effect::Drop => null_mut(),
            Effect::Rewrite(target) => {
                CGEventSetType(event, event_type_for(target, phase));
                CGEventSetIntegerValueField(event, FIELD_BUTTON_NUMBER, target as i64);
                CGEventSetIntegerValueField(event, FIELD_USER_DATA, MAGIC);
                event
            }
        }
    }

    unsafe fn post_key(code: u16, flags: u64, down: bool) {
        let ev = CGEventCreateKeyboardEvent(null(), code, down);
        if ev.is_null() {
            return;
        }
        CGEventSetFlags(ev, flags);
        CGEventSetIntegerValueField(ev, FIELD_USER_DATA, MAGIC);
        CGEventPost(HID_EVENT_TAP, ev);
        CFRelease(ev);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tap_shortcut_fires_once_on_down() {
        let a = Compiled::Key {
            code: 8,
            flags: 1,
            hold: false,
        };
        assert_eq!(
            plan(Phase::Down, Some(&a)),
            (Effect::Drop, KeyOp::Tap(8, 1), None)
        );
        assert_eq!(
            plan(Phase::Drag, Some(&a)),
            (Effect::Drop, KeyOp::None, None)
        );
        assert_eq!(plan(Phase::Up, Some(&a)), (Effect::Drop, KeyOp::None, None));
    }

    #[test]
    fn hold_shortcut_follows_button() {
        let a = Compiled::Key {
            code: 49,
            flags: 0,
            hold: true,
        };
        assert_eq!(plan(Phase::Down, Some(&a)).1, KeyOp::Down(49, 0));
        assert_eq!(plan(Phase::Up, Some(&a)).1, KeyOp::Up(49, 0));
    }

    #[test]
    fn command_runs_only_on_down() {
        let a = Compiled::Command("say hi".into());
        assert_eq!(plan(Phase::Down, Some(&a)).2.as_deref(), Some("say hi"));
        assert_eq!(plan(Phase::Up, Some(&a)).2, None);
    }

    #[test]
    fn unmapped_passes() {
        assert_eq!(plan(Phase::Down, None), (Effect::Pass, KeyOp::None, None));
    }

    #[test]
    fn rewrite_types() {
        assert_eq!(event_type_for(2, Phase::Down), 25);
        assert_eq!(event_type_for(1, Phase::Up), 4);
        assert_eq!(event_type_for(0, Phase::Drag), 6);
    }
}
