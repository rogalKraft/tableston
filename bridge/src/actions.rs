//! Named commands the tablet may trigger. The tablet only ever sends a name; what it runs is
//! written here on the PC, in `%LOCALAPPDATA%\Tableston\actions.json`:
//! `{ "dictate": ["C:\\…\\hex.com", "dictation", "toggle"] }`
use std::collections::HashMap;
use std::os::windows::process::CommandExt;

const NO_WINDOW: u32 = 0x0800_0000;

pub fn run(name: &str) -> Result<(), String> {
    let path = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("Tableston")
        .join("actions.json");
    let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let all: HashMap<String, Vec<String>> =
        serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?;
    let (exe, args) = all.get(name).and_then(|c| c.split_first()).ok_or(format!("no action {name:?}"))?;
    std::process::Command::new(exe)
        .args(args)
        .creation_flags(NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("{exe}: {e}"))
}
