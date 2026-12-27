//! Language of the interface: Russian or English. Chosen in the window, which writes language.txt
//! (bridge/src/language.rs); without a choice the language of Windows.
//! The Russian texts are in `russian.rs`, found by the English one.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering::Relaxed};
use std::sync::Mutex;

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
    let text = if lang() == RUSSIAN { crate::russian::text(en).unwrap_or(en) } else { en };
    if PHONE.load(Relaxed) {
        for_phone(text)
    } else {
        text
    }
}

static PHONE: AtomicBool = AtomicBool::new(false);

/// The texts are written for a tablet; both words are declined alike.
pub fn set_phone(on: bool) {
    PHONE.store(on, Relaxed);
}

fn for_phone(text: &str) -> &str {
    // names of devices in Windows stay
    if text.contains("Tableston Tablet") || !(text.contains("ablet") || text.contains("ланшет")) {
        return text;
    }
    static DONE: Mutex<BTreeMap<String, &'static str>> = Mutex::new(BTreeMap::new());
    let mut done = DONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(t) = done.get(text) {
        return t;
    }
    let new = text.replace("tablet", "phone").replace("Tablet", "Phone").replace("планшет", "телефон").replace("Планшет", "Телефон");
    // there are only as many as there are texts, and each is made once
    let new: &'static str = Box::leak(new.into_boxed_str());
    done.insert(text.into(), new);
    new
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_phone_is_called_a_phone() {
        assert_eq!(super::for_phone("Tablet connected"), "Phone connected");
        assert_eq!(super::for_phone("Звук на планшете, Планшет"), "Звук на телефоне, Телефон");
        assert_eq!(super::for_phone("Tableston Tablet Speakers"), "Tableston Tablet Speakers");
        assert_eq!(super::for_phone("Quit Tableston"), "Quit Tableston");
        let h = |w, h, d| crate::proto::Hello { width: w, height: h, density_dpi: d, ..Default::default() }.is_phone();
        assert!(h(2408, 1080, 480) && !h(2560, 1600, 320) && !h(1280, 800, 0));
    }
}
