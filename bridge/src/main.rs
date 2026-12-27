//! Tableston bridge.
//!
//! One program, two roles:
//! - `tableston-bridge bridge`: background process that keeps the link to the tablet
//!   (over the cable when it is plugged in, otherwise over Wi-Fi);
//! - anything else: behaves like adb. Tableston is pointed here through `adb_path`. Calls for the
//!   Wi-Fi tablet are answered by the bridge, all others go to the real adb.
mod actions;
mod apps;
mod builder;
mod cursor;
mod dictation;
mod discord;
mod equalizer;
mod facts;
mod games;
mod host;
mod keys;
mod near;
mod own;
mod place;
mod language;
mod link;
mod settings;
mod shim;
mod theme;
mod ui;
mod voice;
mod web;
mod widget;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Serial under which Tableston sees the tablet, over Wi-Fi and over the cable alike. (The name is
/// older than the second half of that; it stays because Tableston remembers its settings by it.)
pub const WIFI_SERIAL: &str = "tableston-wifi";
pub const PIPE: &str = r"\\.\pipe\tableston-bridge";
pub const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// real adb.exe
    pub adb: String,
    /// serial of the tablet on the cable; empty until the first one is adopted
    pub serial: String,
    pub package: String,
    /// what is installed on the tablet; it tells on every connection
    pub version_code: u32,
    pub maker: String,
    pub model: String,
    pub name: String,
    /// it is a phone; texts then say so
    pub phone: bool,
    /// PhoneBox: local HTTPS port and SHA-256 of its certificate
    pub panel_port: u16,
    pub panel_pin: String,
    /// shared secret, created here and handed to the tablet over the cable
    pub key: String,
    /// SHA-256 of the tablet's certificate, learnt over the cable
    pub pin: String,
    /// last known Wi-Fi address of the tablet
    pub ip: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            adb: "adb".into(),
            serial: String::new(),
            package: "app.tableston".into(),
            version_code: 0,
            maker: String::new(),
            model: String::new(),
            phone: false,
            name: String::new(),
            panel_port: 8766,
            panel_pin: String::new(),
            key: String::new(),
            pin: String::new(),
            ip: String::new(),
        }
    }
}

pub fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Tableston")
}

impl Config {
    pub fn load() -> Result<Self> {
        let p = dir().join("bridge.json");
        let mut cfg: Config = match std::fs::read_to_string(&p) {
            Ok(text) => serde_json::from_str(text.trim_start_matches('\u{feff}')).with_context(|| p.display().to_string())?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir_all(dir())?;
                Config::default()
            }
            Err(e) => return Err(e).with_context(|| p.display().to_string()),
        };
        if !std::path::Path::new(&cfg.adb).is_file() {
            // the one that comes with the setup
            if let Some(p) = std::env::current_exe()?.parent().map(|d| d.join("platform-tools").join("adb.exe")) {
                cfg.adb = p.to_string_lossy().into_owned();
            }
        }
        if cfg.key.is_empty() {
            let mut k = [0u8; 32];
            getrandom::getrandom(&mut k).map_err(|e| anyhow::anyhow!("random: {e}"))?;
            cfg.key = hex(&k);
            cfg.save()?;
        }
        Ok(cfg)
    }

    pub fn save(&self) -> Result<()> {
        let p = dir().join("bridge.json");
        let tmp = dir().join("bridge.json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self)?)?;
        std::fs::rename(tmp, p)?;
        Ok(())
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn unhex(s: &str) -> Option<[u8; 32]> {
    if s.len() != 64 || !s.is_ascii() {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, o) in out.iter_mut().enumerate() {
        *o = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = if args.first().map(String::as_str) == Some("bridge") {
        match link::run() {
            Ok(()) => 0,
            Err(e) => {
                link::log(&format!("stopped: {e:#}"));
                1
            }
        }
    } else {
        shim::run(&args)
    };
    std::process::exit(code);
}
