//! Sprache der Oberfläche: Deutsch oder Russisch, wenn Windows so eingestellt ist, sonst Englisch.
//! Russisch steht in `russian.rs`, zugeordnet über den englischen Text.

use std::sync::OnceLock;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lang {
    German,
    Russian,
    English,
}

static LANG: OnceLock<Lang> = OnceLock::new();

fn lang() -> Lang {
    *LANG.get_or_init(ui_language)
}

#[cfg(windows)]
fn ui_language() -> Lang {
    // primäre Sprach-ID, gilt für alle Länder (de-DE, de-AT …)
    match unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff {
        0x07 => Lang::German,
        0x19 => Lang::Russian,
        _ => Lang::English,
    }
}

#[cfg(not(windows))]
fn ui_language() -> Lang {
    match std::env::var("LANG").unwrap_or_default().get(..2) {
        Some("de") => Lang::German,
        Some("ru") => Lang::Russian,
        _ => Lang::English,
    }
}

/// Text in der Sprache von Windows.
pub fn tr<'a>(de: &'a str, en: &'a str) -> &'a str {
    match lang() {
        Lang::German => de,
        Lang::Russian => crate::russian::text(en).unwrap_or(en),
        Lang::English => en,
    }
}
