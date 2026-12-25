//! Named commands the tablet may trigger. The tablet only ever sends a name; what it runs is
//! written here on the PC, in `%LOCALAPPDATA%\Tableston\actions.json`:
//! `{ "dictate": ["C:\\…\\hex.com", "dictation", "toggle"] }`
use std::collections::HashMap;
use std::os::windows::process::CommandExt;

const NO_WINDOW: u32 = 0x0800_0000;

/// Program and arguments of an action.
pub fn command(name: &str) -> Result<Vec<String>, String> {
    let path = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("Tableston")
        .join("actions.json");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut all: HashMap<String, Vec<String>> =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    all.remove(name).ok_or(format!("no action {name:?}"))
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
