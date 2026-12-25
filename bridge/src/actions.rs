//! Named commands the tablet may trigger. The tablet only ever sends a name; what it runs is
//! written here on the PC, in `%LOCALAPPDATA%\Tableston\actions.json`:
//! `{ "dictate": ["C:\\…\\hex.com", "dictation", "toggle"] }`
use std::collections::HashMap;
use std::os::windows::process::CommandExt;

const NO_WINDOW: u32 = 0x0800_0000;

/// What works without actions.json; an entry there with the same name wins.
fn builtin(name: &str) -> Option<Vec<String>> {
    let hex = || std::path::PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join(r"hex\bin\hex.com");
    let own = || std::env::current_exe().ok().map(|p| p.with_file_name("Tableston.exe"));
    let bridge = || std::env::current_exe().ok().map(|p| p.with_file_name("tableston-bridge.exe"));
    let (exe, args): (std::path::PathBuf, &[&str]) = match name {
        "dictate" => (hex(), &["dictation", "toggle"]),
        "dictate-cancel" => (hex(), &["dictation", "cancel"]),
        "paste-last" => (hex(), &["paste-last"]),
        "transcribe" => (hex(), &["transcribe"]),
        "tablet-sound" => (own()?, &["--sound", "tablet"]),
        "speakers" => (own()?, &["--sound", "pc"]),
        "keyboard" => (bridge()?, &["keyboard"]),
        "extend" => ("DisplaySwitch.exe".into(), &["3"]),
        "clone" => ("DisplaySwitch.exe".into(), &["2"]),
        _ => return None,
    };
    Some(std::iter::once(exe.to_string_lossy().into_owned()).chain(args.iter().map(|a| a.to_string())).collect())
}

/// Program and arguments of an action.
pub fn command(name: &str) -> Result<Vec<String>, String> {
    let path = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("Tableston")
        .join("actions.json");
    let mut all: HashMap<String, Vec<String>> = match std::fs::read_to_string(&path) {
        Ok(t) => serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| format!("{}: {e}", path.display()))?,
        Err(_) => HashMap::new(),
    };
    all.remove(name).or_else(|| builtin(name)).ok_or(format!("no action {name:?}"))
}

pub fn run(name: &str) -> Result<(), String> {
    let cmd = command(name)?;
    let (exe, args) = cmd.split_first().ok_or("empty action")?;
    std::process::Command::new(exe)
        .args(args)
        .creation_flags(NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{exe}: {e}"))
}
