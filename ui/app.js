// Vader Remap settings UI (plain JS, talks to the Rust side through Tauri commands/events).

// ---------- Tauri bridge (with a mock so the page also opens in a normal browser) ----------
const T = window.__TAURI__;
const invoke = T ? T.core.invoke : mockInvoke;
const listen = T ? T.event.listen : () => Promise.resolve(() => {});

function mockInvoke(cmd, args) {
  const mock = (window.__mock ||= {
    config: {
      enabled: true, only_when_connected: true,
      device: { vendor_id: 0x258a, product_id: 0x1007, name: "Vader Pro" },
      known_buttons: [0, 1, 2, 3, 4],
      mappings: {
        3: { action: { type: "shortcut", key: "[", modifiers: ["cmd"], hold: false }, label: "Back" },
        4: { action: { type: "mouse_button", button: 2 }, label: "Middle click" },
      },
    },
    devices: [
      { vendor_id: 0x258a, product_id: 0x1007, name: "Vader Pro", manufacturer: "Portronics" },
      { vendor_id: 0x05ac, product_id: 0x0342, name: "Apple Internal Keyboard / Trackpad", manufacturer: "Apple Inc." },
    ],
    status: { connected: true, device_name: "Vader Pro", trusted: true, hook_running: true, active: true },
    autostart: false,
  });
  if (cmd === "get_snapshot") return Promise.resolve(structuredClone(mock));
  if (cmd === "save_config") { mock.config = structuredClone(args.config); return Promise.resolve(structuredClone(mock.config)); }
  if (cmd === "set_autostart") return Promise.resolve(args.enabled);
  if (cmd === "request_permission") return Promise.resolve(mock.status);
  return Promise.resolve(null);
}

// ---------- data ----------
// The Windows build also runs this UI (preview it in a browser with ?win).
const IS_WIN = /Windows/i.test(navigator.userAgent) || location.search.includes("win");
const BUTTON_NAMES = { 0: "Left click", 1: "Right click", 2: "Wheel click", 3: "Back (side)", 4: "Forward (side)" };
const buttonName = (b) => BUTTON_NAMES[b] ?? `Extra button ${b + 1}`;

const MOD_ORDER = ["ctrl", "alt", "shift", "cmd", "fn"];
// On Windows "cmd" is the Windows key.
const MOD_GLYPH = IS_WIN
  ? { cmd: "Win", shift: "Shift", ctrl: "Ctrl", alt: "Alt", fn: "fn" }
  : { cmd: "⌘", shift: "⇧", ctrl: "⌃", alt: "⌥", fn: "fn" };
const MOD_LABEL = IS_WIN
  ? { cmd: "Win", shift: "Shift", ctrl: "Ctrl", alt: "Alt", fn: "fn" }
  : { cmd: "⌘ Cmd", shift: "⇧ Shift", ctrl: "⌃ Ctrl", alt: "⌥ Option", fn: "fn" };
const MOD_BUTTONS = IS_WIN ? ["ctrl", "shift", "alt", "cmd"] : ["cmd", "shift", "ctrl", "alt"];
const PRIMARY_MOD = IS_WIN ? "ctrl" : "cmd";

const KEYS = [
  ..."abcdefghijklmnopqrstuvwxyz".split(""),
  ..."0123456789".split(""),
  ...Array.from({ length: 20 }, (_, i) => `f${i + 1}`),
  "space", "return", "tab", "escape", "delete", "forwarddelete",
  "up", "down", "left", "right", "home", "end", "pageup", "pagedown",
  "-", "=", "[", "]", "\\", ";", "'", ",", ".", "/", "`",
  ...(IS_WIN ? ["volumeup", "volumedown", "mute", "playpause", "nexttrack", "prevtrack", "browserback", "browserforward"] : []),
];
const KEY_GLYPH = {
  space: "Space", return: "↩ Return", tab: "⇥ Tab", escape: "Esc", delete: "⌫", forwarddelete: "⌦",
  up: "↑", down: "↓", left: "←", right: "→", home: "Home", end: "End", pageup: "PgUp", pagedown: "PgDn",
  volumeup: "Volume up", volumedown: "Volume down", mute: "Mute", playpause: "Play/Pause",
  nexttrack: "Next track", prevtrack: "Previous track", browserback: "Browser back", browserforward: "Browser forward",
  ...(IS_WIN ? { return: "Enter", tab: "Tab", delete: "Backspace", forwarddelete: "Delete" } : {}),
};
const keyLabel = (k) => KEY_GLYPH[k] ?? k.toUpperCase();

// KeyboardEvent.code → our key names
function codeToKey(code) {
  if (/^Key[A-Z]$/.test(code)) return code.slice(3).toLowerCase();
  if (/^Digit\d$/.test(code)) return code.slice(5);
  if (/^F\d{1,2}$/.test(code)) return code.toLowerCase();
  return ({
    Space: "space", Enter: "return", NumpadEnter: "return", Tab: "tab", Escape: "escape",
    Backspace: "delete", Delete: "forwarddelete", ArrowUp: "up", ArrowDown: "down",
    ArrowLeft: "left", ArrowRight: "right", Home: "home", End: "end", PageUp: "pageup", PageDown: "pagedown",
    Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Backslash: "\\", Semicolon: ";",
    Quote: "'", Comma: ",", Period: ".", Slash: "/", Backquote: "`",
    AudioVolumeUp: "volumeup", AudioVolumeDown: "volumedown", AudioVolumeMute: "mute",
    MediaPlayPause: "playpause", MediaTrackNext: "nexttrack", MediaTrackPrevious: "prevtrack",
    BrowserBack: "browserback", BrowserForward: "browserforward",
  })[code] ?? null;
}

const sc = (label, key, modifiers = [], hold = false) => ({ label, action: { type: "shortcut", key, modifiers, hold } });
const cmd = (label, command) => ({ label, action: { type: "command", command } });
const mb = (label, button) => ({ label, action: { type: "mouse_button", button } });

const MAC_PRESETS = [
  ["Editing", [sc("Copy", "c", ["cmd"]), sc("Paste", "v", ["cmd"]), sc("Cut", "x", ["cmd"]), sc("Undo", "z", ["cmd"]),
    sc("Redo", "z", ["cmd", "shift"]), sc("Select all", "a", ["cmd"]), sc("Save", "s", ["cmd"])]],
  ["Browser", [sc("Back", "[", ["cmd"]), sc("Forward", "]", ["cmd"]), sc("New tab", "t", ["cmd"]),
    sc("Close tab", "w", ["cmd"]), sc("Reopen closed tab", "t", ["cmd", "shift"]), sc("Next tab", "tab", ["ctrl"]),
    sc("Previous tab", "tab", ["ctrl", "shift"]), sc("Reload", "r", ["cmd"])]],
  ["macOS", [sc("Mission Control", "up", ["ctrl"]), sc("App windows", "down", ["ctrl"]),
    sc("Desktop on the left", "left", ["ctrl"]), sc("Desktop on the right", "right", ["ctrl"]),
    sc("Spotlight", "space", ["cmd"]), sc("Screenshot an area", "4", ["cmd", "shift"]),
    sc("Screenshot tool", "5", ["cmd", "shift"]), sc("Switch to last app", "tab", ["cmd"]),
    sc("Lock screen", "q", ["ctrl", "cmd"])]],
  ["Media & system", [
    cmd("Volume up", "osascript -e 'set volume output volume ((output volume of (get volume settings)) + 6)'"),
    cmd("Volume down", "osascript -e 'set volume output volume ((output volume of (get volume settings)) - 6)'"),
    cmd("Mute / unmute", "osascript -e 'set volume output muted (not (output muted of (get volume settings)))'"),
    cmd("Spotify play / pause", "osascript -e 'tell application \"Spotify\" to playpause'"),
    cmd("Apple Music play / pause", "osascript -e 'tell application \"Music\" to playpause'"),
    cmd("Open Calculator", "open -a Calculator")]],
  ["Gaming (held while you hold the button)", [sc("Hold Space (jump)", "space", [], true),
    sc("Hold E (interact)", "e", [], true), sc("Hold R (reload)", "r", [], true), sc("Hold F", "f", [], true),
    sc("Hold V (push-to-talk)", "v", [], true), sc("Hold Tab (scoreboard)", "tab", [], true)]],
  ["Mouse", [mb("Middle click", 2), mb("Back button", 3), mb("Forward button", 4), mb("Right click", 1), mb("Left click", 0)]],
];

const WIN_PRESETS = [
  ["Editing", [sc("Copy", "c", ["ctrl"]), sc("Paste", "v", ["ctrl"]), sc("Cut", "x", ["ctrl"]), sc("Undo", "z", ["ctrl"]),
    sc("Redo", "y", ["ctrl"]), sc("Select all", "a", ["ctrl"]), sc("Save", "s", ["ctrl"])]],
  ["Browser", [sc("Back", "left", ["alt"]), sc("Forward", "right", ["alt"]), sc("New tab", "t", ["ctrl"]),
    sc("Close tab", "w", ["ctrl"]), sc("Reopen closed tab", "t", ["ctrl", "shift"]), sc("Next tab", "tab", ["ctrl"]),
    sc("Previous tab", "tab", ["ctrl", "shift"]), sc("Reload", "f5")]],
  ["Windows", [sc("Task View", "tab", ["cmd"]), sc("Show desktop", "d", ["cmd"]),
    sc("Desktop on the left", "left", ["ctrl", "cmd"]), sc("Desktop on the right", "right", ["ctrl", "cmd"]),
    sc("Search", "s", ["cmd"]), sc("Screenshot an area", "s", ["cmd", "shift"]), sc("File Explorer", "e", ["cmd"]),
    sc("Switch to last app", "tab", ["alt"]), sc("Close window", "f4", ["alt"])]],
  ["Media & system", [sc("Volume up", "volumeup"), sc("Volume down", "volumedown"), sc("Mute / unmute", "mute"),
    sc("Play / pause", "playpause"), sc("Next track", "nexttrack"), sc("Previous track", "prevtrack"),
    cmd("Open Calculator", "start calc")]],
  MAC_PRESETS[4],
  MAC_PRESETS[5],
];
const PRESETS = IS_WIN ? WIN_PRESETS : MAC_PRESETS;

// ---------- state ----------
let cfg = null;
let devices = [];
let status = {};
let selected = 3;
let detecting = false;
let recording = false;
const pressed = new Set();

const $ = (id) => document.getElementById(id);
const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

function mappingFor(b) {
  return cfg.mappings[b] ?? { action: { type: "default" }, label: null };
}

function describe(m) {
  const a = m.action;
  switch (a.type) {
    case "default": return "Default";
    case "disabled": return "Disabled";
    case "shortcut": {
      if (m.label) return m.label;
      const combo = comboText(a);
      return a.hold ? `${combo} (hold)` : combo;
    }
    case "mouse_button": return m.label ?? `Acts as ${buttonName(a.button)}`;
    case "command": return m.label ?? "Run command";
  }
  return "";
}

function comboText(a) {
  const mods = MOD_ORDER.filter((m) => a.modifiers?.includes(m)).map((m) => MOD_GLYPH[m]);
  return [...mods, keyLabel(a.key)].join(" ");
}

// ---------- saving ----------
let saveTimer = null;
function scheduleSave() {
  clearTimeout(saveTimer);
  saveTimer = setTimeout(async () => {
    try {
      cfg = await invoke("save_config", { config: cfg });
      toast("Saved");
      render();
    } catch (e) {
      toast(`Couldn't save: ${e}`);
    }
  }, 250);
}

function setMapping(b, mapping) {
  if (b === 0) return;
  if (!mapping || mapping.action.type === "default") delete cfg.mappings[b];
  else cfg.mappings[b] = mapping;
  render();
  scheduleSave();
}

let toastTimer = null;
function toast(msg) {
  const t = $("toast");
  t.textContent = msg;
  t.classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => t.classList.remove("show"), 1400);
}

// ---------- rendering ----------
function dpiButton() {
  return cfg.known_buttons.find((b) => b >= 5);
}

function render() {
  if (!cfg) return;
  renderStatus();
  renderMouse();
  renderList();
  renderEditor();
  renderSettings();
  renderNav();
}

// ---------- sidebar navigation ----------
const PAGES = {
  buttons: ["Buttons", "Custom mouse buttons, in every app"],
  device: ["Device", "Choose which mouse gets remapped"],
  startup: ["Startup", "How Vader Remap runs in the background"],
};
let page = "buttons";

function showPage(p) {
  page = p;
  document.querySelectorAll(".nav-item[data-page]").forEach((el) => el.classList.toggle("active", el.dataset.page === p));
  document.querySelectorAll(".page").forEach((el) => el.classList.toggle("hidden", el.dataset.page !== p));
  $("page-title").textContent = PAGES[p][0];
  $("page-sub").textContent = PAGES[p][1];
}

function renderNav() {
  $("perm-dot").className = `dot ${status.trusted ? "ok" : "bad"}`;
  $("nav-perm").title = status.trusted ? "Accessibility access granted" : "Accessibility access needed";
}

document.querySelectorAll(".nav-item[data-page]").forEach((el) => { el.onclick = () => showPage(el.dataset.page); });
$("nav-perm").onclick = async () => {
  if (status.trusted) { invoke("open_accessibility_settings"); return; }
  status = await invoke("request_permission");
  render();
};

function renderStatus() {
  $("master").checked = cfg.enabled;

  const pm = $("pill-mouse");
  const line = (el, cls, label, value) => { el.className = `pill ${cls}`; el.innerHTML = `${esc(label)}: <b>${esc(value)}</b>`; };
  if (!cfg.device) line(pm, "warn", "Mouse", "none chosen");
  else line(pm, status.connected ? "ok" : "", cfg.device.name, status.connected ? "connected" : "not connected");

  const ph = $("pill-hook");
  if (!status.trusted) line(ph, "bad", "Remapping", "needs permission");
  else if (!status.hook_running) line(ph, "warn", "Remapping", "starting");
  else if (status.active) line(ph, "ok", "Remapping", "on");
  else line(ph, "warn", "Remapping", cfg.enabled ? "paused, mouse not connected" : "off");

  $("perm-banner").classList.toggle("hidden", !!status.trusted);
}

function renderMouse() {
  const dpi = dpiButton();
  document.querySelectorAll("#mouse .btn-zone").forEach((el) => {
    const b = el.dataset.slot === "dpi" ? dpi : Number(el.dataset.button);
    const isSel = el.dataset.slot === "dpi" ? (selected === "dpi" || (dpi !== undefined && selected === dpi)) : selected === b;
    el.classList.toggle("selected", isSel);
    el.classList.toggle("mapped", b !== undefined && !!cfg.mappings[b]);
    el.classList.toggle("pressed", b !== undefined && pressed.has(b));
    el.classList.toggle("locked", b === 0);
  });
  $("btn-detect").classList.toggle("active", detecting);
  $("btn-detect").textContent = detecting ? "Cancel" : "Detect a button";
  $("detect-hint").classList.toggle("hidden", !detecting);
}

function renderList() {
  const ul = $("button-list");
  ul.innerHTML = cfg.known_buttons.map((b) => {
    const m = mappingFor(b);
    const on = m.action.type !== "default";
    const what = b === 0 ? "Locked" : describe(m);
    return `<li data-button="${b}" class="${selected === b ? "selected" : ""} ${pressed.has(b) ? "pressed" : ""}">
      <span class="num">${b + 1}</span><span class="name">${esc(buttonName(b))}</span>
      <span class="what ${on ? "on" : ""}">${esc(what)}</span></li>`;
  }).join("");
}

function presetOptions(current) {
  const curKey = JSON.stringify(current.action);
  let html = `<option value="">Choose a preset…</option>`;
  PRESETS.forEach(([group, items], gi) => {
    html += `<optgroup label="${esc(group)}">`;
    items.forEach((p, i) => {
      const sel = JSON.stringify(p.action) === curKey ? "selected" : "";
      html += `<option value="${gi}:${i}" ${sel}>${esc(p.label)}</option>`;
    });
    html += `</optgroup>`;
  });
  return html;
}

function renderEditor() {
  const ed = $("editor");

  if (selected === "dpi") {
    ed.innerHTML = `
      <div class="editor-title"><h3>DPI button</h3><span class="tag">not detected yet</span></div>
      <p class="hint">${IS_WIN ? "Windows" : "macOS"} hasn't seen this button yet. Click <b>Detect a button</b>, then press it.</p>
      <div class="note">Many gaming mice change DPI inside the mouse itself and never tell the computer
        the button was pressed. If detection doesn't react, this button can't be remapped by any app
        on this computer. It will keep switching DPI as usual.</div>
      <div class="editor-actions"><button class="btn primary" id="ed-detect">Detect now</button></div>`;
    $("ed-detect").onclick = toggleDetect;
    return;
  }

  const b = selected;
  if (b === 0) {
    ed.innerHTML = `
      <div class="editor-title"><h3>Left click</h3><span class="tag">button 1 · locked</span></div>
      <div class="note">Left click is locked. Remapping it could leave you unable to click anything,
        including this window. All the other buttons can be customised.</div>`;
    return;
  }

  const m = mappingFor(b);
  const a = m.action;
  const types = [["default", "Default"], ["shortcut", "Keyboard shortcut"], ["mouse_button", "Mouse button"],
    ["command", "Run command"], ["disabled", "Disable"]];

  let body = "";
  if (a.type === "default") {
    body = `<p class="hint" style="margin-top:12px">This button works normally. Pick a preset or an action type above to change it.</p>`;
  } else if (a.type === "disabled") {
    body = `<div class="note">Clicks from this button are ignored everywhere.</div>`;
  } else if (a.type === "shortcut") {
    const keyOpts = KEYS.map((k) => `<option value="${esc(k)}" ${k === a.key ? "selected" : ""}>${esc(keyLabel(k))}</option>`).join("");
    body = `
      <div class="combo ${recording ? "recording" : ""}" id="combo">
        ${recording ? `<span class="placeholder">Press the key combination now…</span>`
          : comboText(a).split(" ").map((k) => `<span class="kbd">${esc(k)}</span>`).join("")}
        <button class="btn small ${recording ? "active" : ""}" id="ed-record">${recording ? "Cancel" : "Record"}</button>
      </div>
      <div class="row">
        <label class="field"><span>Modifiers</span>
          <div class="mods">${MOD_BUTTONS.map((mo) =>
            `<button data-mod="${mo}" class="${a.modifiers?.includes(mo) ? "on" : ""}">${MOD_LABEL[mo]}</button>`).join("")}</div>
        </label>
        <label class="field"><span>Key</span><select id="ed-key">${keyOpts}</select></label>
      </div>
      <label class="switch"><input type="checkbox" id="ed-hold" ${a.hold ? "checked" : ""}/>
        <span class="track"><span class="thumb"></span></span>
        <span class="switch-label">Hold the key down for as long as the button is held (games, push-to-talk)</span></label>`;
  } else if (a.type === "mouse_button") {
    body = `<label class="field"><span>Acts as</span><select id="ed-target">
      ${[0, 1, 2, 3, 4].filter((t) => t !== b).map((t) => `<option value="${t}" ${t === a.button ? "selected" : ""}>${buttonName(t)}</option>`).join("")}
      </select></label>`;
  } else if (a.type === "command") {
    body = `<label class="field"><span>Shell command (runs when you press the button)</span>
      <textarea id="ed-cmd" spellcheck="false" placeholder="${IS_WIN ? "start notepad" : "open -a Spotify"}">${esc(a.command)}</textarea></label>
      <p class="hint">${IS_WIN
        ? `Runs in the Windows command prompt. Examples: <code>start notepad</code>, <code>start https://youtube.com</code>.`
        : `Examples: <code>open -a Safari</code>, <code>open https://youtube.com</code>, or any <code>osascript -e '...'</code> one-liner.`}</p>`;
  }

  ed.innerHTML = `
    <div class="editor-title"><h3>${esc(buttonName(b))}</h3><span class="tag">button ${b + 1}${m.label ? " · " + esc(m.label) : ""}</span></div>
    <label class="field"><span>Quick presets</span><select id="ed-preset">${presetOptions(m)}</select></label>
    <div class="segmented">${types.map(([t, l]) => `<button data-type="${t}" class="${a.type === t ? "on" : ""}">${l}</button>`).join("")}</div>
    ${body}
    <div class="editor-actions">${a.type !== "default" ? `<button class="btn" id="ed-reset">Reset to default</button>` : ""}</div>`;

  // wire up
  $("ed-preset").onchange = (e) => {
    if (!e.target.value) return;
    const [gi, i] = e.target.value.split(":").map(Number);
    setMapping(b, structuredClone(PRESETS[gi][1][i]));
  };
  ed.querySelectorAll(".segmented button").forEach((btn) => {
    btn.onclick = () => {
      const t = btn.dataset.type;
      if (t === a.type) return;
      recording = false;
      const fresh = {
        default: { type: "default" },
        disabled: { type: "disabled" },
        shortcut: { type: "shortcut", key: "c", modifiers: [PRIMARY_MOD], hold: false },
        mouse_button: { type: "mouse_button", button: b === 2 ? 3 : 2 },
        command: { type: "command", command: "" },
      }[t];
      setMapping(b, { action: fresh, label: null });
      if (t === "shortcut") { recording = true; render(); }
    };
  });
  const reset = $("ed-reset");
  if (reset) reset.onclick = () => { recording = false; setMapping(b, null); };

  if (a.type === "shortcut") {
    $("ed-record").onclick = () => { recording = !recording; render(); };
    ed.querySelectorAll(".mods button").forEach((btn) => {
      btn.onclick = () => {
        const mo = btn.dataset.mod;
        const mods = new Set(a.modifiers ?? []);
        mods.has(mo) ? mods.delete(mo) : mods.add(mo);
        setMapping(b, { label: null, action: { ...a, modifiers: MOD_ORDER.filter((x) => mods.has(x)) } });
      };
    });
    $("ed-key").onchange = (e) => setMapping(b, { label: null, action: { ...a, key: e.target.value } });
    $("ed-hold").onchange = (e) => setMapping(b, { label: m.label, action: { ...a, hold: e.target.checked } });
  }
  if (a.type === "mouse_button") {
    $("ed-target").onchange = (e) => setMapping(b, { label: null, action: { type: "mouse_button", button: Number(e.target.value) } });
  }
  if (a.type === "command") {
    $("ed-cmd").oninput = (e) => {
      cfg.mappings[b] = { label: null, action: { type: "command", command: e.target.value } };
      renderList();
      scheduleSave();
    };
  }
}

function renderSettings() {
  const sel = $("device-select");
  const opts = [`<option value="">None (remap any mouse)</option>`];
  const seen = new Set();
  devices.forEach((d) => {
    const id = `${d.vendor_id}:${d.product_id}`;
    seen.add(id);
    const hex = `${d.vendor_id.toString(16).padStart(4, "0")}:${d.product_id.toString(16).padStart(4, "0")}`;
    const mine = cfg.device && cfg.device.vendor_id === d.vendor_id && cfg.device.product_id === d.product_id;
    opts.push(`<option value="${id}" ${mine ? "selected" : ""}>${esc(d.name)}${d.manufacturer ? ", " + esc(d.manufacturer) : ""} (${hex})</option>`);
  });
  if (cfg.device && !seen.has(`${cfg.device.vendor_id}:${cfg.device.product_id}`)) {
    opts.push(`<option value="${cfg.device.vendor_id}:${cfg.device.product_id}" selected>${esc(cfg.device.name)} (not connected)</option>`);
  }
  sel.innerHTML = opts.join("");
  $("only-connected").checked = cfg.only_when_connected;
  $("only-connected").disabled = !cfg.device;
}

// ---------- interactions ----------
function select(b) {
  if (detecting) return;
  recording = false;
  selected = b;
  render();
}

function toggleDetect() {
  detecting = !detecting;
  recording = false;
  render();
}

function onMouseButton({ button, down }) {
  if (down) pressed.add(button); else pressed.delete(button);
  if (down && detecting && page !== "buttons") showPage("buttons");
  if (down) $("last-input").textContent = `Last input: ${buttonName(button)} (button ${button + 1})`;
  if (down && detecting) {
    detecting = false;
    if (!cfg.known_buttons.includes(button)) {
      cfg.known_buttons = [...cfg.known_buttons, button].sort((x, y) => x - y);
      scheduleSave();
      toast(`New button found: button ${button + 1}`);
    }
    selected = button;
  }
  render();
}

document.querySelectorAll("#mouse .btn-zone").forEach((el) => {
  el.addEventListener("click", () => {
    if (el.dataset.slot === "dpi") {
      const d = dpiButton();
      select(d !== undefined ? d : "dpi");
    } else select(Number(el.dataset.button));
  });
});
$("button-list").addEventListener("click", (e) => {
  const li = e.target.closest("li");
  if (li) select(Number(li.dataset.button));
});
$("btn-detect").onclick = toggleDetect;

$("master").onchange = (e) => { cfg.enabled = e.target.checked; render(); scheduleSave(); };
$("only-connected").onchange = (e) => { cfg.only_when_connected = e.target.checked; scheduleSave(); };
$("device-select").onchange = (e) => {
  const v = e.target.value;
  if (!v) cfg.device = null;
  else {
    const [vid, pid] = v.split(":").map(Number);
    const d = devices.find((x) => x.vendor_id === vid && x.product_id === pid);
    cfg.device = { vendor_id: vid, product_id: pid, name: d ? d.name : cfg.device?.name ?? "Mouse" };
  }
  render();
  scheduleSave();
};
$("autostart").onchange = async (e) => {
  try { e.target.checked = await invoke("set_autostart", { enabled: e.target.checked }); }
  catch (err) { toast(`Couldn't change login item: ${err}`); e.target.checked = !e.target.checked; }
};
$("btn-grant").onclick = async () => { status = await invoke("request_permission"); render(); };
$("btn-open-settings").onclick = () => invoke("open_accessibility_settings");

// Shortcut recorder
window.addEventListener("keydown", (e) => {
  if (!recording || typeof selected !== "number") return;
  e.preventDefault();
  e.stopPropagation();
  const key = codeToKey(e.code);
  if (!key) return; // a bare modifier; wait for the real key
  const modifiers = [];
  if (e.ctrlKey) modifiers.push("ctrl");
  if (e.altKey) modifiers.push("alt");
  if (e.shiftKey) modifiers.push("shift");
  if (e.metaKey) modifiers.push("cmd");
  const hold = mappingFor(selected).action.hold ?? false;
  recording = false;
  setMapping(selected, { label: null, action: { type: "shortcut", key, modifiers, hold } });
}, true);

// ---------- platform text ----------
if (IS_WIN) {
  $("nav-perm").classList.add("hidden"); // Windows needs no Accessibility permission
  $("tray-hint").textContent =
    "Closing this window keeps the app running in the system tray. Quit it from the tray icon.";
}

// ---------- boot ----------
async function refresh() {
  const snap = await invoke("get_snapshot");
  cfg = snap.config;
  devices = snap.devices;
  status = snap.status;
  $("autostart").checked = snap.autostart;
  render();
}

listen("mouse-button", (e) => onMouseButton(e.payload));
listen("devices", (e) => { devices = e.payload; render(); });
listen("status", (e) => { status = e.payload; render(); });
listen("config-changed", (e) => { cfg = e.payload; render(); });
window.addEventListener("focus", refresh);
refresh();
