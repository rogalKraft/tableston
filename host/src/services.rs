//! Everything Tableston runs besides the monitor: the bridge to the tablet and the panel
//! (tableston-panel.exe is the agent of PhoneBox under another file name). Both start with Tableston, are restarted when they crash and end with it.
//! Also prepares their settings on the first start, so that nothing has to be written by hand.

use crate::config::{data_dir, exe_dir};
use crate::{log, process, state};
use anyhow::{Context, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Our pages (ui/), served by the bridge
const WINDOW_URL: &str = "http://127.0.0.1:18766/tableston/";
const PANEL_PORT: &str = "18765";

pub fn bridge_exe() -> PathBuf {
    exe_dir().join("tableston-bridge.exe")
}

fn panel_config() -> PathBuf {
    data_dir().join("panel").join("config.json")
}

pub fn start() {
    // folder of the versions before 0.6.1
    let old = data_dir().join("phonebox-config");
    if old.is_dir() && !data_dir().join("panel").exists() {
        if let Err(e) = std::fs::rename(&old, data_dir().join("panel")) {
            log!("Panel: {e}");
        }
    }
    if let Err(e) = prepare_panel(&panel_config()) {
        log!("Panel: {e:#}");
    }
    remove_old_autostart();
    let control = crate::control::start().unwrap_or_else(|e| {
        log!("Control: {e:#}");
        String::new()
    });
    keep("bridge", bridge_exe(), vec!["bridge".into()], control);
    if crate::config::current().dictation {
        dictation(true);
    }
    watch_dictation();
    keep(
        "panel",
        exe_dir().join("panel").join("tableston-panel.exe"),
        vec![
            "--config".into(),
            panel_config().to_string_lossy().into_owned(),
            "--port".into(),
            PANEL_PORT.into(),
        ],
        String::new(),
    );
}

/// Runs a program for as long as Tableston runs.
fn keep(name: &'static str, exe: PathBuf, args: Vec<String>, control: String) {
    if !exe.exists() {
        log!("{name}: {} missing", exe.display());
        return;
    }
    std::thread::spawn(move || {
        if name == "bridge" {
            // The adb server must not belong to us: other programs use it too. Started here,
            // outside of the job, the bridge finds it running.
            let adb = exe_dir().join("platform-tools").join("adb.exe");
            let _ = process::command(&adb.to_string_lossy()).arg("start-server").status();
        }
        let mut pause = Duration::from_secs(1);
        while !state::shutdown() && !state::windows_ending() {
            let since = Instant::now();
            match process::command(&exe.to_string_lossy())
                .args(&args)
                .env("TABLESTON_CONTROL", &control)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
            {
                Ok(mut child) => {
                    process::bind_to_us(&child);
                    if name == "panel" {
                        hide_tray_icon(child.id());
                    }
                    let end = child.wait();
                    if state::shutdown() || state::windows_ending() {
                        return;
                    }
                    log!("{name} ended after {} s ({end:?})", since.elapsed().as_secs());
                }
                Err(e) => log!("{name}: {e}"),
            }
            // crashed right away: do not hammer
            pause = if since.elapsed() > Duration::from_secs(60) {
                Duration::from_secs(1)
            } else {
                (pause * 2).min(Duration::from_secs(60))
            };
            std::thread::sleep(pause);
        }
    });
}

/// PhoneBox puts an icon of its own next to the clock. Ours has everything that is needed, so
/// the second one goes, also when the Explorer starts anew and all icons come back.
fn hide_tray_icon(pid: u32) {
    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM};
    use windows_sys::Win32::UI::Shell::{Shell_NotifyIconW, NIM_DELETE, NOTIFYICONDATAW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId};
    /// `l` points to (process id, seen a window of it)
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let state = &mut *(l as *mut (u32, bool));
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == state.0 {
            state.1 = true;
            for id in 0..8 {
                let mut n: NOTIFYICONDATAW = std::mem::zeroed();
                n.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
                n.hWnd = h;
                n.uID = id;
                Shell_NotifyIconW(NIM_DELETE, &n);
            }
        }
        1
    }
    std::thread::spawn(move || {
        let start = Instant::now();
        while !state::shutdown() {
            let mut found = (pid, false);
            // SAFETY: `found` outlives the call, which ends before the next line
            unsafe { EnumWindows(Some(each), &mut found as *mut _ as LPARAM) };
            let young = start.elapsed() < Duration::from_secs(60);
            if !found.1 && !young {
                return; // the program is gone, its successor gets a thread of its own
            }
            std::thread::sleep(Duration::from_secs(if young { 1 } else { 30 }));
        }
    });
}

/// First start: the panel that comes with the setup. Later: paths and switches that belong to
/// the installation, everything else is the user's.
fn prepare_panel(file: &Path) -> Result<()> {
    let run = exe_dir().join("tableston-run.exe").to_string_lossy().into_owned();
    let bundled = exe_dir().join("panel").join("defaults");
    let dir = file.parent().context("no folder")?;
    let fresh = !file.exists();
    let text = std::fs::read_to_string(if fresh { bundled.join("config.json") } else { file.to_path_buf() })?;
    // pictures of our keys, also for a panel that lost or never had them
    if let Ok(icons) = std::fs::read_dir(bundled.join("icons")) {
        std::fs::create_dir_all(dir.join("icons"))?;
        for i in icons.flatten() {
            let to = dir.join("icons").join(i.file_name());
            if !to.exists() {
                std::fs::copy(i.path(), to)?;
            }
        }
    }
    let mut cfg: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
    let before = cfg.clone();
    adapt(&mut cfg, &run);
    // a key that newer versions bring: once, so that the user may remove it
    let given = dir.join("keyboard-key-added");
    if !given.exists() {
        std::fs::create_dir_all(dir)?;
        add_keyboard_key(&mut cfg, &run);
        std::fs::write(&given, "")?;
    }
    if fresh || cfg != before {
        std::fs::create_dir_all(dir)?;
        if fresh {
            let _ = std::fs::copy(bundled.join("wallpaper.jpg"), dir.join("wallpaper.jpg"));
        } else {
            std::fs::copy(file, file.with_extension("json.before-tableston"))?;
        }
        let tmp = file.with_extension("json.new");
        std::fs::write(&tmp, serde_json::to_string_pretty(&cfg)?)?;
        std::fs::rename(tmp, file)?;
    }
    Ok(())
}

/// Under "Диктовка" on the page "Монитор" (panel/add-monitor-page.js has it for new panels).
fn add_keyboard_key(cfg: &mut Value, run: &str) {
    const ID: &str = "mon-keyboard";
    let Some(keys) = cfg["shortcuts"].as_array_mut() else { return };
    let Some(mut key) = keys.iter().find(|k| k["id"] == "mon-dictate").cloned() else { return };
    if keys.iter().any(|k| k["id"] == ID) {
        return;
    }
    for (name, value) in [("id", ID), ("label", "Клавиатура"), ("icon", "⌨️"), ("color", "#c08a5a"), ("cmd", run), ("args", "keyboard")] {
        key[name] = value.into();
    }
    keys.push(key);
    for page in cfg["pages"].as_array_mut().into_iter().flatten().filter(|p| p["id"] == "monitor") {
        for w in page["widgets"].as_array_mut().into_iter().flatten() {
            if let Some(ids) = w["options"]["ids"].as_array_mut() {
                let at = ids.iter().position(|i| i == "mon-dictate").map_or(ids.len(), |i| (i + 2).min(ids.len()));
                ids.insert(at, ID.into());
            }
        }
    }
}

fn adapt(cfg: &mut Value, run: &str) {
    // the panel is part of our setup and is renewed with it
    cfg["updates"]["auto"] = false.into();
    for key in cfg["shortcuts"].as_array_mut().into_iter().flatten() {
        let Some(cmd) = key["cmd"].as_str() else { continue };
        // template, or the action runner of the time before the setup
        let file = cmd.rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
        if cmd == "%TABLESTON-RUN%" || file == "tableston.exe" || file == "tableston-run.exe" {
            key["cmd"] = run.into();
        }
    }
}

/// Before the setup existed, a shortcut in the Startup folder started the panel.
fn remove_old_autostart() {
    if let Some(p) = std::env::var_os("APPDATA") {
        let _ = std::fs::remove_file(
            PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs\Startup\Tableston panel.lnk"),
        );
    }
}

// ---------------------------------------------------------------- Window

/// The window is a program of its own, so that nothing of it stays in memory once it is closed.
pub fn open_window() {
    let exe = exe_dir().join("tableston-window.exe");
    if process::command(&exe.to_string_lossy()).arg(WINDOW_URL).spawn().is_err() {
        crate::tray::open(WINDOW_URL); // the same pages in the browser
    }
}

// ---------------------------------------------------------------- Dictation (Hex)

fn hex() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("APPDATA")?).join(r"hex\bin\hex.com");
    p.exists().then_some(p)
}

/// Hex runs while Tableston runs. Its own start with Windows would only be a second one.
pub fn dictation(on: bool) {
    let Some(hex) = hex() else { return };
    std::thread::spawn(move || {
        let run = |args: &[&str]| process::command(&hex.to_string_lossy()).args(args).output();
        if on {
            let _ = run(&["start"]);
            let _ = run(&["launch-at-login", "off"]);
        } else {
            let _ = run(&["quit"]);
        }
    });
}

/// The window of Tableston has everything about dictation, so Hex needs no icon of its own.
fn watch_dictation() {
    std::thread::spawn(|| {
        let mut known = Vec::new();
        while !state::shutdown() {
            let now = if crate::config::current().dictation { process::pids_of("hex.exe") } else { Vec::new() };
            for pid in now.iter().filter(|p| !known.contains(*p)) {
                hide_tray_icon(*pid);
            }
            known = now;
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

/// Tableston ends: so does the dictation. (Bridge and panel end by themselves, see `keep`.)
pub fn stop() {
    if crate::config::current().dictation {
        if let Some(hex) = hex() {
            let _ = process::command(&hex.to_string_lossy()).arg("quit").spawn();
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_keyboard_key_comes_under_dictation() {
        let mut c = serde_json::json!({
            "shortcuts": [{ "id": "mon-dictate", "label": "D", "iconStyle": "tile", "args": "dictate" }],
            "pages": [{ "id": "monitor", "widgets": [{ "options": { "columns": 2, "ids": ["mon-dictate", "mon-cancel", "mon-extend"] } }] }]
        });
        super::add_keyboard_key(&mut c, "run.exe");
        super::add_keyboard_key(&mut c, "run.exe");
        assert_eq!(c["pages"][0]["widgets"][0]["options"]["ids"], serde_json::json!(["mon-dictate", "mon-cancel", "mon-keyboard", "mon-extend"]));
        assert_eq!(c["shortcuts"][1]["args"], "keyboard");
        assert_eq!(c["shortcuts"][1]["iconStyle"], "tile");
        assert_eq!(c["shortcuts"].as_array().unwrap().len(), 2);
    }

    #[test]
    fn keeps_the_users_keys() {
        let mut c = serde_json::json!({
            "updates": { "auto": true, "repo": "x" },
            "shortcuts": [
                { "id": "a", "cmd": "%TABLESTON-RUN%", "args": "dictate" },
                { "id": "b", "cmd": r"C:\Users\x\AppData\Local\Tableston\tableston.exe", "args": "extend" },
                { "id": "c", "cmd": "calc.exe" }
            ]
        });
        super::adapt(&mut c, r"C:\P\tableston-run.exe");
        assert_eq!(c["shortcuts"][0]["cmd"], r"C:\P\tableston-run.exe");
        assert_eq!(c["shortcuts"][1]["cmd"], r"C:\P\tableston-run.exe");
        assert_eq!(c["shortcuts"][1]["args"], "extend");
        assert_eq!(c["shortcuts"][2]["cmd"], "calc.exe");
        assert_eq!(c["updates"], serde_json::json!({ "auto": false, "repo": "x" }));
    }
}
