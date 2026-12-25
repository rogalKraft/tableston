//! Language of the interface: Russian or English. Chosen in the window, which writes language.txt
//! (bridge/src/language.rs); without a choice the language of Windows.
//! The Russian texts are in `russian.rs`, found by the English one.

use std::sync::atomic::{AtomicU8, Ordering::Relaxed};

const UNKNOWN: u8 = 0;
const ENGLISH: u8 = 1;
const RUSSIAN: u8 = 2;

static LANG: AtomicU8 = AtomicU8::new(UNKNOWN);

/// Another language was chosen.
pub fn reload() {
    LANG.store(find(), Relaxed);
}

fn lang() -> u8 {
    if LANG.load(Relaxed) == UNKNOWN {
        reload();
    }
    LANG.load(Relaxed)
}

fn find() -> u8 {
    let file = crate::config::data_dir().join("language.txt");
    match std::fs::read_to_string(file).unwrap_or_default().trim() {
        "ru" => RUSSIAN,
        "en" => ENGLISH,
        _ if system_is_russian() => RUSSIAN,
        _ => ENGLISH,
    }
}

#[cfg(windows)]
fn system_is_russian() -> bool {
    // the lower bits are the language, whatever the country
    unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() & 0x3ff == 0x19 }
}

#[cfg(not(windows))]
fn system_is_russian() -> bool {
    std::env::var("LANG").unwrap_or_default().starts_with("ru")
}

/// The German text comes from USBCD and stays as a note; it is no longer shown.
pub fn tr<'a>(_de: &'a str, en: &'a str) -> &'a str {
    if lang() == RUSSIAN {
        crate::russian::text(en).unwrap_or(en)
    } else {
        en
    }
}
