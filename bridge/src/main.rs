//! Tableston bridge.
//!
//! One program, two roles:
//! - `tableston-bridge bridge`: background process that keeps the link to the tablet
//!   (over the cable when it is plugged in, otherwise over Wi-Fi);
//! - anything else: behaves like adb. USBCD is pointed here through `adb_path`. Calls for the
//!   Wi-Fi tablet are answered by the bridge, all others go to the real adb.
mod actions;
mod cursor;
mod facts;
mod host;
mod link;
mod shim;
mod voice;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Serial under which USBCD sees the tablet, over Wi-Fi and over the cable alike. (The name is
/// older than the second half of that; it stays because USBCD remembers its settings by it.)
pub const WIFI_SERIAL: &str = "tableston-wifi";
pub const PIPE: &str = r"\\.\pipe\tableston-bridge";
pub const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Serialize, Deserialize)]
pub struct Config {
    /// real adb.exe
    pub adb: String,
    /// serial of the tablet on the cable
    pub serial: String,
    pub package: String,
    pub version_code: u32,
    /// PhoneBox: local HTTPS port and SHA-256 of its certificate
    pub panel_port: u16,
    pub panel_pin: String,
    /// shared secret, created here and handed to the tablet over the cable
    #[serde(default)]
    pub key: String,
    /// SHA-256 of the tablet's certificate, learnt over the cable
    #[serde(default)]
    pub pin: String,
    /// last known Wi-Fi address of the tablet
    #[serde(default)]
    pub ip: String,
}

pub fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Tableston")
}

impl Config {
    pub fn load() -> Result<Self> {
        let p = dir().join("bridge.json");
        let text = std::fs::read_to_string(&p).with_context(|| p.display().to_string())?;
        let mut cfg: Config = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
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
