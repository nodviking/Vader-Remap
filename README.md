# Vader Remap

A small macOS menu-bar app (Tauri 2 + Rust) that lets you remap the buttons on your
Vader Pro gaming mouse. The remapping works in every app, the same way in-game key binding does.

- **Spots your mouse.** You pick your mouse once. The app watches USB/HID devices and
  sends a notification when the mouse is plugged in or unplugged. By default, remapping
  only runs while that mouse is connected.
- **Shows button presses live.** Press any button and it lights up on the diagram.
  *Detect a button* finds buttons the app doesn't know about yet, such as a 6th button.
- **Actions you can assign to a button:**
  - a keyboard shortcut (tap it, or hold it down while you hold the button, for games
    and push-to-talk)
  - a different mouse button
  - a shell command (volume, Spotify/Music play-pause, opening apps…)
  - disable the button
  - ~40 presets
- **Runs in the background.** Closing the window keeps it in the menu bar. There's an
  optional "Start when I log in" switch.

## Build & run

Prerequisites (one-time):

```bash
xcode-select --install          # Apple build tools (skip if already installed)
# Rust: already on your Mac (rustup). Node 18+ is needed for the Tauri CLI.
```

Then, in this folder:

```bash
npm install
npm run dev        # development: opens the settings window
npm run build      # release: creates the .app and a .dmg
```

The release build ends up in `src-tauri/target/release/bundle/macos/Vader Remap.app`.
Drag it to **Applications** and open it.

## The Accessibility permission (important)

macOS only lets an app see and change clicks in other apps once you allow it:

**System Settings → Privacy & Security → Accessibility → turn on the app.**

- In **dev mode** (`npm run dev`), macOS gives the permission to your **terminal app**
  (Terminal, iTerm, VS Code, Cursor…), so switch that one on.
- For the **built app**, switch on **Vader Remap**.
- Every rebuild of an unsigned app looks like a new app to macOS. If remapping stops
  working after a rebuild, remove Vader Remap from the Accessibility list with the **–**
  button and add it again.

The app retries every 2 seconds, so remapping starts as soon as you grant access. You
don't need to restart it.

## About the 6 buttons

| # | Button | Can it be remapped? |
|---|--------|---------------------|
| 1 | Left click | Locked on purpose, so you can't lock yourself out |
| 2 | Right click | Yes |
| 3 | Wheel click | Yes |
| 4 | Back (side) | Yes |
| 5 | Forward (side) | Yes |
| 6 | DPI button | Only if the mouse reports it to the computer |

Most gaming mice handle the DPI button **inside the mouse** and never send it to the
computer. To check yours, click **Detect a button** and press the DPI button. If it
shows up as "Extra button 6", you can remap it. If nothing happens, no app on your Mac
can see that button, and it keeps changing DPI as normal.

## How it works

| File | What it does |
|------|--------------|
| `src-tauri/src/hook.rs` | Quartz `CGEventTap` on its own thread. It intercepts right/middle/side-button events and then swallows each one, rewrites it, or posts keyboard events. Events the app creates itself are tagged, so it never remaps its own output. |
| `src-tauri/src/device.rs` | Uses `hidapi` to list HID mice (usage page 1, usage 2) every 2 s, for connect/disconnect detection. |
| `src-tauri/src/state.rs` | Turns the saved settings into a ready-to-use lookup table, so the event callback stays fast. |
| `src-tauri/src/config.rs` | Settings, saved to `~/Library/Application Support/com.tushar.vaderremap/config.json`. |
| `src-tauri/src/lib.rs` | Tauri setup: menu-bar icon, notifications, launch at login, and the commands the UI calls. |
| `ui/` | The settings window (plain HTML/CSS/JS, no build step). |

Run the logic tests with `cd src-tauri && cargo test`.

## Limitations / ideas for later

- macOS only for now. Windows would need a `WH_MOUSE_LL` hook in `hook.rs`.
- One profile for all apps. Per-app profiles (for example, different buttons in a game
  and in Chrome) would add a check of the frontmost app inside `hook.rs`.
- macOS can't tell which mouse a click came from. When "only while connected" is on,
  your mappings also apply to other mice and the trackpad's right click while the
  Vader Pro is plugged in.
- Some games that read raw HID input ignore synthetic key presses.
