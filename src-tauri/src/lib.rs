mod config;
mod device;
mod hook;
mod keys;
mod state;

use config::Config;
use device::MouseDevice;
use hook::HookMsg;
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Emitter, Manager, Wry};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_notification::NotificationExt;

struct TrayItems {
    status: MenuItem<Wry>,
    toggle: CheckMenuItem<Wry>,
}

struct AppState {
    config: Mutex<Config>,
    path: PathBuf,
    connected: Mutex<bool>,
    tray: Mutex<Option<TrayItems>>,
}

#[derive(Serialize, Clone)]
struct Status {
    connected: bool,
    device_name: Option<String>,
    trusted: bool,
    hook_running: bool,
    active: bool,
}

#[derive(Serialize)]
struct Snapshot {
    config: Config,
    devices: Vec<MouseDevice>,
    status: Status,
    autostart: bool,
}

#[derive(Serialize, Clone)]
struct ButtonPayload {
    button: u32,
    down: bool,
}

fn status(app: &AppHandle) -> Status {
    let st = app.state::<AppState>();
    let device_name = st
        .config
        .lock()
        .unwrap()
        .device
        .as_ref()
        .map(|d| d.name.clone());
    let connected = *st.connected.lock().unwrap();
    Status {
        connected,
        device_name,
        trusted: hook::is_trusted(false),
        hook_running: hook::is_running(),
        active: state::is_active(),
    }
}

fn emit_status(app: &AppHandle) {
    update_tray(app);
    let _ = app.emit("status", status(app));
}

fn update_tray(app: &AppHandle) {
    let st = app.state::<AppState>();
    let (enabled, device) = {
        let c = st.config.lock().unwrap();
        (c.enabled, c.device.clone())
    };
    let connected = *st.connected.lock().unwrap();
    let text = match (&device, connected) {
        (None, _) => "Mouse: none selected".to_string(),
        (Some(d), true) => format!("● {} connected", d.name),
        (Some(d), false) => format!("○ {} not connected", d.name),
    };
    if let Some(items) = st.tray.lock().unwrap().as_ref() {
        let _ = items.status.set_text(&text);
        let _ = items.toggle.set_checked(enabled);
    }
    if let Some(tray) = app.tray_by_id("main") {
        let _ = tray.set_tooltip(Some(format!("Vader Remap: {text}")));
    }
}

/// Re-checks whether the chosen mouse is among `mice`, and notifies on change.
fn refresh_connection(app: &AppHandle, mice: &[MouseDevice], notify: bool) {
    let st = app.state::<AppState>();
    let target = st.config.lock().unwrap().device.clone();
    let now = device::is_connected(&target, mice);
    let was = std::mem::replace(&mut *st.connected.lock().unwrap(), now);
    state::set_connected(now);
    if was != now && notify {
        if let Some(t) = &target {
            let (title, body) = if now {
                (
                    format!("{} connected", t.name),
                    "Your custom buttons are active.".to_string(),
                )
            } else {
                (
                    format!("{} disconnected", t.name),
                    "Button remapping is paused.".to_string(),
                )
            };
            let _ = app.notification().builder().title(title).body(body).show();
        }
    }
    emit_status(app);
}

fn show_window(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn toggle_enabled(app: &AppHandle) {
    let st = app.state::<AppState>();
    let cfg = {
        let mut c = st.config.lock().unwrap();
        c.enabled = !c.enabled;
        c.clone()
    };
    if let Err(e) = cfg.save(&st.path) {
        eprintln!("config: save failed: {e}");
    }
    state::apply_config(&cfg);
    let _ = app.emit("config-changed", &cfg);
    emit_status(app);
}

fn shell(cmd: &str) -> std::process::Command {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let mut c = std::process::Command::new("cmd");
        c.arg("/C").raw_arg(cmd).creation_flags(CREATE_NO_WINDOW);
        c
    }
    #[cfg(not(target_os = "windows"))]
    {
        let mut c = std::process::Command::new("/bin/sh");
        c.arg("-c").arg(cmd);
        c
    }
}

fn run_command(cmd: &str) {
    match shell(cmd).spawn() {
        // Reap the child in the background so it doesn't linger as a zombie.
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
        Err(e) => eprintln!("command failed to start: {e}"),
    }
}

/// Waits (without blocking the UI) for Accessibility permission, then starts the hook.
fn start_hook_when_trusted(app: AppHandle) {
    std::thread::spawn(move || {
        let mut prompted = false;
        let mut last_trusted: Option<bool> = None;
        loop {
            let trusted = hook::is_trusted(false);
            if last_trusted != Some(trusted) {
                last_trusted = Some(trusted);
                emit_status(&app);
            }
            if trusted {
                match hook::start() {
                    Ok(()) => {
                        emit_status(&app);
                        return;
                    }
                    Err(e) => eprintln!("hook: {e}"),
                }
            } else if !prompted {
                hook::is_trusted(true); // shows the macOS permission dialog once
                prompted = true;
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let enabled = app.state::<AppState>().config.lock().unwrap().enabled;
    let status_item = MenuItem::with_id(app, "status", "Mouse: checking…", false, None::<&str>)?;
    let open = MenuItem::with_id(app, "open", "Open Vader Remap…", true, None::<&str>)?;
    let toggle = CheckMenuItem::with_id(
        app,
        "toggle",
        "Remapping enabled",
        true,
        enabled,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Quit Vader Remap", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&status_item, &sep1, &open, &toggle, &sep2, &quit])?;

    // macOS tints the black template icon itself; Windows gets the full-color app icon.
    #[cfg(target_os = "macos")]
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?;
    #[cfg(not(target_os = "macos"))]
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;
    TrayIconBuilder::with_id("main")
        .icon(icon)
        .icon_as_template(true)
        .tooltip("Vader Remap")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_window(app),
            "toggle" => toggle_enabled(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;

    *app.state::<AppState>().tray.lock().unwrap() = Some(TrayItems {
        status: status_item,
        toggle,
    });
    Ok(())
}

/// Minimal app menu: keeps copy/paste working in text fields, but drops the default
/// ⌘Q / ⌘W items so recording a shortcut like ⌘W doesn't close or quit the app.
fn app_menu(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let app_sub = Submenu::with_items(
        app,
        "Vader Remap",
        true,
        &[&PredefinedMenuItem::hide(app, None)?],
    )?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &PredefinedMenuItem::separator(app)?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    Menu::with_items(app, &[&app_sub, &edit])
}

// ---------- commands called from the settings UI ----------

#[tauri::command]
fn get_snapshot(app: AppHandle) -> Snapshot {
    let config = app.state::<AppState>().config.lock().unwrap().clone();
    Snapshot {
        config,
        devices: device::current(),
        status: status(&app),
        autostart: app.autolaunch().is_enabled().unwrap_or(false),
    }
}

#[tauri::command]
fn save_config(app: AppHandle, mut config: Config) -> Result<Config, String> {
    config.sanitize();
    {
        let st = app.state::<AppState>();
        config.save(&st.path)?;
        *st.config.lock().unwrap() = config.clone();
    }
    state::apply_config(&config);
    refresh_connection(&app, &device::current(), false);
    Ok(config)
}

#[tauri::command]
fn request_permission(app: AppHandle) -> Status {
    if hook::is_trusted(true) && !hook::is_running() {
        if let Err(e) = hook::start() {
            eprintln!("hook: {e}");
        }
    }
    emit_status(&app);
    status(&app)
}

#[tauri::command]
fn open_accessibility_settings() {
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open")
        .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
        .spawn();
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let launcher = app.autolaunch();
    let res = if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    };
    res.map_err(|e| e.to_string())?;
    launcher.is_enabled().map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--hidden"]),
        ))
        .plugin(tauri_plugin_notification::init())
        .menu(app_menu)
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            save_config,
            request_permission,
            open_accessibility_settings,
            set_autostart
        ])
        .setup(|app| {
            // Menu-bar app: no Dock icon.
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let path = app.path().app_config_dir()?.join("config.json");
            let mut cfg = Config::load(&path);
            cfg.sanitize();
            state::apply_config(&cfg);
            app.manage(AppState {
                config: Mutex::new(cfg),
                path,
                connected: Mutex::new(false),
                tray: Mutex::new(None),
            });

            let handle = app.handle().clone();

            // Hook → app messages (UI events, shell commands) run here, off the hot path.
            let rx = hook::init_channel();
            let h = handle.clone();
            std::thread::spawn(move || {
                for msg in rx {
                    match msg {
                        HookMsg::Button { button, down } => {
                            let _ = h.emit("mouse-button", ButtonPayload { button, down });
                        }
                        HookMsg::RunCommand(cmd) => run_command(&cmd),
                    }
                }
            });

            build_tray(&handle)?;

            let h = handle.clone();
            let mut first = true;
            device::spawn_watcher(move |mice| {
                let _ = h.emit("devices", &mice);
                refresh_connection(&h, &mice, !first);
                first = false;
            });

            start_hook_when_trusted(handle.clone());

            if !std::env::args().any(|a| a == "--hidden") {
                show_window(&handle);
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window just hides it; the app keeps running in the menu bar.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Vader Remap");
}
