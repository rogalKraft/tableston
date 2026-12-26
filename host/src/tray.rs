//! Symbol im Infobereich der Taskleiste mit Menü.
//! Läuft im Hauptthread; die Tablet-Erkennung arbeitet in einem eigenen Thread.

use crate::i18n::tr;
use crate::state::set_shutdown;
use crate::state::status;
use crate::win::wide;
use std::mem::{size_of, zeroed};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_LARGE_ICON,
    NIIF_NOSOUND, NIIF_USER, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyMenu,
    DestroyWindow, DispatchMessageW, FindWindowW, GetCursorPos, GetMessageW, LoadIconW, LoadImageW,
    MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW, RegisterWindowMessageW,
    SendMessageTimeoutW, SetForegroundWindow, SetTimer, TrackPopupMenu, TranslateMessage, HICON,
    HMENU, IDI_APPLICATION, IDYES, IMAGE_ICON, LR_DEFAULTSIZE, LR_LOADFROMFILE, MB_ICONINFORMATION,
    MB_SETFOREGROUND, MB_YESNO, MF_GRAYED, MF_SEPARATOR, MF_STRING, MSG,
    SMTO_ABORTIFHUNG, SW_SHOWNORMAL, TPM_BOTTOMALIGN, TPM_RIGHTBUTTON, WM_APP, WM_COMMAND,
    WM_CONTEXTMENU, WM_COPYDATA, WM_DESTROY, WM_ENDSESSION, WM_LBUTTONUP, WM_NULL,
    WM_POWERBROADCAST, WM_QUERYENDSESSION, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_TIMER,
    WM_WTSSESSION_CHANGE, WNDCLASSW, WS_OVERLAPPED,
};

const WM_TRAY: u32 = WM_APP + 1;
const WM_SHOW_INFO: u32 = WM_APP + 2;
const WM_NOTE: u32 = WM_APP + 3;
const TIMER_ID: usize = 1;

const ID_STATUS: usize = 1;
const ID_WINDOW: usize = 2;
const ID_QUIT: usize = 5;
const ID_LAUNCH: usize = 6;
const ID_ABOUT: usize = 7;

static HWND_G: AtomicUsize = AtomicUsize::new(0);
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
static ICON: AtomicUsize = AtomicUsize::new(0);
static BIG_ICON: AtomicUsize = AtomicUsize::new(0);
static PENDING: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());

/// Ersatz, wenn Windows-Benachrichtigungen nicht gehen: Info-Blase mit Tableston-Logo
/// (aus beliebigem Thread; wird angezeigt, sobald das Symbol existiert).
pub fn balloon_fallback(title: &str, text: &str) {
    if let Ok(mut g) = PENDING.lock() {
        g.push((title.to_string(), text.to_string()));
    }
    let h = HWND_G.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            PostMessageW(h as HWND, WM_NOTE, 0, 0);
        }
    }
}

fn copy_wstr(dst: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    dst[..w.len()].copy_from_slice(&w);
    dst[w.len()] = 0;
}

unsafe fn nid(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.hWnd = hwnd;
    n.uID = 1;
    n
}

unsafe fn add_icon(hwnd: HWND) {
    let mut n = nid(hwnd);
    n.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    n.uCallbackMessage = WM_TRAY;
    n.hIcon = ICON.load(Ordering::Relaxed) as HICON;
    copy_wstr(&mut n.szTip, &tooltip());
    Shell_NotifyIconW(NIM_ADD, &n);
}

fn tooltip() -> String {
    format!("Tableston – {}", status())
}

unsafe fn update_tip(hwnd: HWND) {
    // nur bei Änderung an Windows geben (läuft jede Sekunde)
    static LAST: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
    let tip = tooltip();
    if let Ok(mut last) = LAST.lock() {
        if *last == tip {
            return;
        }
        *last = tip.clone();
    }
    let mut n = nid(hwnd);
    n.uFlags = NIF_TIP;
    copy_wstr(&mut n.szTip, &tip);
    Shell_NotifyIconW(NIM_MODIFY, &n);
}

unsafe fn balloon(hwnd: HWND, title: &str, text: &str) {
    let mut n = nid(hwnd);
    n.uFlags = NIF_INFO;
    // eigenes Logo statt des blauen Windows-„i“
    let big = BIG_ICON.load(Ordering::Relaxed);
    if big != 0 {
        n.dwInfoFlags = NIIF_USER | NIIF_LARGE_ICON | NIIF_NOSOUND;
        n.hBalloonIcon = big as HICON;
    } else {
        n.dwInfoFlags = NIIF_USER | NIIF_NOSOUND;
    }
    copy_wstr(&mut n.szInfoTitle, title);
    copy_wstr(&mut n.szInfo, text);
    Shell_NotifyIconW(NIM_MODIFY, &n);
}

/// Version, Copyright, Lizenz und Gewährleistungsausschluss (GPL: „Appropriate Legal
/// Notices“). Eigener Thread, damit das Fenster das Tray-Menü nicht aufhält; mehrfaches
/// Öffnen holt nur das vorhandene nach vorn.
fn show_about() {
    use std::sync::atomic::AtomicBool;
    static OPEN: AtomicBool = AtomicBool::new(false);
    if OPEN.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let text = format!(
            "Tableston {}\n\nUSBCD: Copyright © 2026 Samuel E. Ramirez\ngithub.com/samuelgoestomars2607/USBCD\n\n{}\n\n{}\n\n{}\ngithub.com/rogalKraft/tableston\n\n{}",
            env!("CARGO_PKG_VERSION"),
            tr(
                "Tableston ist freie Software unter der GNU General Public License v3.0 oder später. \
                 Du darfst es benutzen, weitergeben und verändern.",
                "Tableston is free software under the GNU General Public License v3.0 or later. \
                 You may use, share and change it.",
            ),
            tr(
                "Tableston wird ohne jede Gewährleistung bereitgestellt, soweit das Gesetz es zulässt.",
                "Tableston comes with no warranty, to the extent permitted by law.",
            ),
            tr("Quellcode:", "Source code:"),
            tr(
                "Lizenztexte (auch der mitgelieferten Komponenten) jetzt öffnen?",
                "Open the license texts (including the bundled components) now?",
            ),
        );
        let (t, c) = (wide(&text), wide(tr("Über Tableston", "About Tableston")));
        let r = unsafe {
            MessageBoxW(
                null_mut(),
                t.as_ptr(),
                c.as_ptr(),
                MB_YESNO | MB_ICONINFORMATION | MB_SETFOREGROUND,
            )
        };
        if r == IDYES {
            if let Some(dir) = std::env::current_exe()
                .ok()
                .and_then(|e| e.parent().map(std::path::Path::to_path_buf))
            {
                for f in ["LICENSE.txt", "THIRD-PARTY.txt"] {
                    let p = dir.join(f);
                    if p.exists() {
                        open(&p.to_string_lossy());
                    }
                }
            }
        }
        OPEN.store(false, Ordering::SeqCst);
    });
}

/// Webseite im Browser öffnen – nur https-Adressen.
pub fn open_url(url: &str) {
    if url.starts_with("https://") && !url.chars().any(|c| c.is_whitespace() || c == '"') {
        open(url);
    }
}

pub fn open(target: &str) {
    let op = wide("open");
    let t = wide(target);
    unsafe {
        ShellExecuteW(
            null_mut(),
            op.as_ptr(),
            t.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}

const ID_PAUSE: usize = 52;
const ID_UPDATE: usize = 57;
const COPYDATA_URI: usize = 0x5553_4244; // "USBD"

// Zustand von Bildschirm und Sperre (nur im Fenster-Thread geändert)
static DISPLAY_OFF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static LOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn update_dark() {
    crate::state::set_pc_dark(
        DISPLAY_OFF.load(Ordering::Relaxed) || LOCKED.load(Ordering::Relaxed),
    );
}

static AUTOSTART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Beim Start ermittelt.
pub fn set_autostart_known(on: bool) {
    AUTOSTART.store(on, Ordering::Relaxed);
}

unsafe fn append(m: HMENU, flags: u32, id: usize, text: &str) {
    let w = wide(text);
    AppendMenuW(
        m,
        flags,
        id,
        if flags & MF_SEPARATOR != 0 {
            null()
        } else {
            w.as_ptr()
        },
    );
}

/// Menü hell oder dunkel – passend zur Taskleiste (Einstellungen → Personalisierung → Farben →
/// „Windows-Standardmodus“). Klassische Windows-Menüs folgen dem nicht von selbst; Windows
/// bietet dafür nur nicht dokumentierte Funktionen in uxtheme.dll, die Explorer und viele
/// Taskleisten-Programme genauso nutzen. Fehlen sie, bleibt das Menü hell wie bisher.
/// Wird vor jedem Öffnen aufgerufen, damit ein Wechsel des Modus sofort wirkt.
unsafe fn apply_menu_theme(hwnd: HWND) {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    // Reihenfolge-Nummern in uxtheme.dll (seit Windows 10 1903 unverändert)
    const ALLOW_DARK_MODE_FOR_WINDOW: usize = 133;
    const SET_PREFERRED_APP_MODE: usize = 135;
    const FLUSH_MENU_THEMES: usize = 136;
    const FORCE_DARK: i32 = 2;
    const FORCE_LIGHT: i32 = 3;
    let lib = LoadLibraryW(wide("uxtheme.dll").as_ptr());
    if lib.is_null() {
        return;
    }
    let (Some(allow), Some(mode), Some(flush)) = (
        GetProcAddress(lib, ALLOW_DARK_MODE_FOR_WINDOW as *const u8),
        GetProcAddress(lib, SET_PREFERRED_APP_MODE as *const u8),
        GetProcAddress(lib, FLUSH_MENU_THEMES as *const u8),
    ) else {
        return;
    };
    let allow: unsafe extern "system" fn(HWND, BOOL) -> BOOL = std::mem::transmute(allow);
    let mode: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(mode);
    let flush: unsafe extern "system" fn() = std::mem::transmute(flush);
    let dark = system_uses_dark();
    allow(hwnd, dark as BOOL);
    mode(if dark { FORCE_DARK } else { FORCE_LIGHT });
    flush();
}

/// Lädt das Symbol für den Infobereich passend zur Taskleiste: nur das Croissant, auf
/// dunkler Taskleiste mit Verlauf, auf heller in Dunkelgrau (der helle Verlauf wäre dort
/// kaum zu sehen). Liefert true, wenn sich das Symbol geändert hat.
unsafe fn load_tray_icon() -> bool {
    // 0 = noch nicht geladen, 1 = dunkel, 2 = hell
    static MODE: AtomicU32 = AtomicU32::new(0);
    let mode = if system_uses_dark() { 1 } else { 2 };
    if MODE.swap(mode, Ordering::Relaxed) == mode {
        return false;
    }
    let dir = crate::config::exe_dir();
    let mut path = dir.join(if mode == 1 {
        "Tableston-tray.ico"
    } else {
        "Tableston-tray-light.ico"
    });
    if !path.exists() {
        path = dir.join("Tableston.ico");
    }
    let ico_path = wide(&path.to_string_lossy());
    let mut icon = LoadImageW(
        null_mut(),
        ico_path.as_ptr(),
        IMAGE_ICON,
        0,
        0,
        LR_LOADFROMFILE | LR_DEFAULTSIZE,
    );
    let fallback = LoadIconW(null_mut(), IDI_APPLICATION);
    if icon.is_null() {
        icon = fallback;
    }
    let old = ICON.swap(icon as usize, Ordering::Relaxed);
    // aus Datei geladene Symbole freigeben, das geteilte Windows-Symbol nicht
    if old != 0 && old != fallback as usize && old != icon as usize {
        DestroyIcon(old as HICON);
    }
    true
}

/// Ist `p` (nullterminiert, aus lParam) gleich `s`?
unsafe fn wstr_is(p: *const u16, s: &str) -> bool {
    if p.is_null() {
        return false;
    }
    let mut i = 0;
    for c in s.encode_utf16() {
        if *p.add(i) != c {
            return false;
        }
        i += 1;
    }
    *p.add(i) == 0
}

/// Nutzt die Taskleiste den dunklen Modus? (fehlt der Eintrag: hell)
fn system_uses_dark() -> bool {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let val = wide("SystemUsesLightTheme");
    let mut v = 1u32;
    let mut len = 4u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            val.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            &mut v as *mut u32 as *mut std::ffi::c_void,
            &mut len,
        ) == 0
            && v == 0
    }
}

/// Webcam ein-/ausschalten.
pub fn set_webcam(on: bool) {
    crate::config::update(|c| c.webcam = on);
    crate::camera::set_enabled(on, on);
}

/// Autostart beim Anmelden.
pub fn set_autostart(on: bool) -> anyhow::Result<()> {
    if on {
        crate::autostart::enable()?;
    } else {
        crate::autostart::disable();
    }
    set_autostart_known(on);
    Ok(())
}

pub fn autostart_known() -> bool {
    AUTOSTART.load(Ordering::Relaxed)
}

/// Rechtsklick auf das Symbol. Alles Weitere steht im Fenster.
unsafe fn show_menu(hwnd: HWND) {
    let mut pt: POINT = zeroed();
    GetCursorPos(&mut pt);
    let m = CreatePopupMenu();
    append(m, MF_STRING | MF_GRAYED, ID_STATUS, &status());
    append(m, MF_SEPARATOR, 0, "");
    append(m, MF_STRING, ID_WINDOW, tr("Tableston öffnen", "Open Tableston"));
    append(m, MF_STRING, ID_LAUNCH, tr("Auf dem Tablet anzeigen", "Show on tablet"));
    append(
        m,
        MF_STRING,
        ID_PAUSE,
        if crate::state::paused() {
            tr("Tablet wieder einschalten", "Switch tablet back on")
        } else {
            tr("Tablet ausschalten (Bild und Ton)", "Switch tablet off (picture and sound)")
        },
    );
    if let Some(r) = crate::update::available() {
        append(m, MF_STRING, ID_UPDATE, &tr("Update auf {v} installieren …", "Install update {v} …").replace("{v}", &r.version));
    }
    append(m, MF_SEPARATOR, 0, "");
    append(m, MF_STRING, ID_ABOUT, tr("Über Tableston …", "About Tableston …"));
    append(m, MF_STRING, ID_QUIT, tr("Tableston beenden", "Quit Tableston"));

    apply_menu_theme(hwnd);
    SetForegroundWindow(hwnd);
    TrackPopupMenu(m, TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, pt.x, pt.y, 0, hwnd, null());
    PostMessageW(hwnd, WM_NULL, 0, 0);
    DestroyMenu(m);
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg != 0 && msg == TASKBAR_CREATED.load(Ordering::Relaxed) {
        add_icon(hwnd); // Explorer wurde neu gestartet
        return 0;
    }
    match msg {
        WM_TRAY => {
            let ev = (lp as u32) & 0xFFFF;
            if ev == WM_LBUTTONUP {
                crate::services::open_window();
            } else if ev == WM_RBUTTONUP || ev == WM_CONTEXTMENU {
                show_menu(hwnd);
            }
            0
        }
        WM_COMMAND => {
            on_command(hwnd, wp & 0xFFFF);
            0
        }
        WM_COPYDATA => {
            // Klick in einer Tableston-Benachrichtigung (über das zweite Tableston.exe --uri …)
            let cds = &*(lp as *const COPYDATASTRUCT);
            if cds.dwData == COPYDATA_URI && cds.cbData & 1 == 0 && cds.cbData <= 2048 {
                let w =
                    std::slice::from_raw_parts(cds.lpData as *const u16, cds.cbData as usize / 2);
                let uri = String::from_utf16_lossy(w);
                std::thread::spawn(move || handle_uri(&uri));
                return 1;
            }
            0
        }
        WM_POWERBROADCAST => {
            on_power_broadcast(wp, lp);
            1
        }
        WM_QUERYENDSESSION => {
            // Herunterfahren/Neustart/Abmelden kündigt sich an: ab jetzt keine
            // Hilfsprogramme mehr starten (ENDSESSION_CLOSEAPP: nur Tableston wird geschlossen)
            const ENDSESSION_CLOSEAPP: isize = 0x0000_0001;
            crate::session::system_ending_soon(lp & ENDSESSION_CLOSEAPP != 0);
            1
        }
        WM_ENDSESSION => {
            if wp != 0 {
                crate::session::system_ending();
            } else {
                crate::session::system_ending_cancelled();
            }
            0
        }
        WM_WTSSESSION_CHANGE => {
            const WTS_SESSION_LOCK: usize = 7;
            const WTS_SESSION_UNLOCK: usize = 8;
            match wp {
                WTS_SESSION_LOCK => LOCKED.store(true, Ordering::Relaxed),
                WTS_SESSION_UNLOCK => LOCKED.store(false, Ordering::Relaxed),
                _ => {
                    // nach dem Remotedesktop zählt, was Windows jetzt sagt
                    if let Some(l) = crate::remote::locked() {
                        LOCKED.store(l, Ordering::Relaxed);
                    }
                    crate::remote::changed(wp as u32);
                }
            }
            update_dark();
            0
        }
        WM_TIMER => {
            update_tip(hwnd);
            0
        }
        WM_NOTE => {
            let next = PENDING.lock().ok().and_then(|mut g| {
                if g.is_empty() {
                    None
                } else {
                    Some(g.remove(0))
                }
            });
            if let Some((t, x)) = next {
                balloon(hwnd, &t, &x);
            }
            0
        }
        WM_SHOW_INFO => {
            crate::notify::show(crate::notify::Toast {
                title: tr("Tableston läuft", "Tableston is running").to_string(),
                text: format!(
                    "{}\n{}",
                    status(),
                    tr(
                        "Fenster: Klick auf das Tableston-Symbol in der Taskleiste.",
                        "Click the Tableston icon in the taskbar to open the window."
                    )
                ),
                silent: true,
                ..Default::default()
            });
            0
        }
        WM_SETTINGCHANGE => {
            // hell/dunkel umgestellt: Symbol im Infobereich anpassen
            if wstr_is(lp as *const u16, "ImmersiveColorSet") && load_tray_icon() {
                let mut n = nid(hwnd);
                n.uFlags = NIF_ICON;
                n.hIcon = ICON.load(Ordering::Relaxed) as HICON;
                Shell_NotifyIconW(NIM_MODIFY, &n);
            }
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        WM_DESTROY => {
            let n = nid(hwnd);
            Shell_NotifyIconW(NIM_DELETE, &n);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Menüpunkt gewählt: erst die Einstellungen, dann die übrigen Befehle.
unsafe fn on_command(hwnd: HWND, id: usize) {
    match id {
        ID_WINDOW => crate::services::open_window(),
        ID_LAUNCH => crate::state::request_launch(),
        ID_PAUSE => crate::state::set_paused(!crate::state::paused()),
        ID_UPDATE => {
            if let Some(r) = crate::update::available() {
                crate::update::install(&r.version);
            }
        }
        ID_ABOUT => show_about(),
        ID_QUIT => {
            set_shutdown();
            DestroyWindow(hwnd);
        }
        _ => {}
    }
}

/// PC-Bildschirm an/aus (Windows meldet das auch direkt nach der Anmeldung).
unsafe fn on_power_broadcast(wp: WPARAM, lp: LPARAM) {
    const PBT_POWERSETTINGCHANGE: usize = 0x8013;
    if wp == PBT_POWERSETTINGCHANGE && lp != 0 {
        use windows_sys::Win32::System::Power::POWERBROADCAST_SETTING;
        let s = &*(lp as *const POWERBROADCAST_SETTING);
        let g = s.PowerSetting;
        let want = windows_sys::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;
        if g.data1 == want.data1
            && g.data2 == want.data2
            && g.data3 == want.data3
            && g.data4 == want.data4
            && s.DataLength >= 4
        {
            // 0 = aus, 1 = an, 2 = gedimmt (gedimmt zählt als an)
            let state = std::ptr::read_unaligned(s.Data.as_ptr() as *const u32);
            DISPLAY_OFF.store(state == 0, Ordering::Relaxed);
            update_dark();
        }
    }
}

/// Gerät zulassen bzw. auf „nie verwenden“ stellen (Menü oder Benachrichtigung).
pub fn set_device(serial: &str, name: &str, use_it: bool) {
    let name = if name.is_empty() { serial } else { name };
    crate::config::update(|c| {
        let n = c
            .devices
            .get(serial)
            .map(|d| d.name.clone())
            .unwrap_or_else(|| name.to_string());
        let decoder_prompt = c.devices.get(serial).and_then(|d| d.decoder_prompt);
        let stream_fallback = c
            .devices
            .get(serial)
            .and_then(|d| d.stream_fallback.clone());
        let webcam_camera = c.devices.get(serial).and_then(|d| d.webcam_camera.clone());
        c.devices.insert(
            serial.to_string(),
            crate::config::KnownDevice {
                name: n,
                use_as_display: use_it,
                decoder_prompt,
                stream_fallback,
                webcam_camera,
            },
        );
    });
    crate::state::remove_pending(serial);
    crate::notify::reset("device-choice");
    if use_it {
        crate::log!("Device {serial} ({name}) may be used as a screen");
    } else {
        crate::log!("Device {serial} ({name}) set to \"never use\"");
        crate::state::request_end_session();
        crate::notify::once(
            "device-choice",
            tr("Gerät wird nicht verwendet", "Device will not be used"),
            &format!(
                "{name}\n{}",
                tr(
                    "Änderbar jederzeit im Tableston-Menü unter „Geräte“.",
                    "You can change this anytime in the Tableston menu under “Devices”."
                )
            ),
            std::time::Duration::ZERO,
        );
    }
}

/// Aktion aus einem `tableston:`-Link (nur mit gültigem Sitzungs-Kennwort).
fn handle_uri(uri: &str) {
    use crate::notify::{parse_uri, Action};
    match parse_uri(uri, crate::notify::nonce()) {
        None => crate::log!("Unbekannter oder veralteter Tableston-Link ignoriert"),
        Some(Action::None) => {}
        Some(Action::OpenLog) => open(&crate::config::data_dir().to_string_lossy()),
        Some(Action::ExtendDisplays) => match crate::display::extend_all() {
            Ok(()) => {
                crate::log!("Display set to \"Extend\" (click in the notification)");
                crate::notify::reset("notextended");
                crate::state::request_launch(); // sofort neu verbinden
            }
            Err(e) => crate::notify::once(
                "failed",
                crate::i18n::tr("Tableston: Erweitern fehlgeschlagen", "Tableston: extending failed"),
                &format!(
                    "{e:#}\n{}",
                    crate::i18n::tr(
                        "Bitte Windows-Taste + P drücken und „Erweitern“ wählen.",
                        "Please press Windows key + P and choose “Extend”."
                    )
                ),
                std::time::Duration::from_secs(30),
            ),
        },
        Some(Action::ToConsole) => {
            if let Err(e) = crate::remote::hand_over() {
                crate::notify::once(
                    "remote-failed",
                    tr("Übergabe des Bildschirms fehlgeschlagen", "The screen could not be handed over"),
                    &format!("{e:#}"),
                    std::time::Duration::ZERO,
                );
            }
        }
        Some(Action::UseDevice(s)) | Some(Action::NeverDevice(s))
            if !crate::state::pending_devices().iter().any(|(p, _)| p == &s)
                && !crate::config::current().devices.contains_key(&s) =>
        {
            crate::log!("Tableston link for unknown device {s} ignored");
        }
        Some(Action::UseDevice(s)) => {
            let name = name_of(&s);
            set_device(&s, &name, true);
        }
        Some(Action::NeverDevice(s)) => {
            let name = name_of(&s);
            set_device(&s, &name, false);
        }
        Some(Action::UpdateInstall(v)) => crate::update::install(&v),
        Some(Action::UpdateNotes(v)) => crate::update::open_notes(&v),
        Some(Action::UpdateSkip(v)) => {
            crate::log!("Update {v}: no longer offered by notification");
            crate::config::update(|c| c.update_skip = v);
        }
    }
}

pub fn name_of(serial: &str) -> String {
    crate::state::pending_devices()
        .into_iter()
        .find(|(s, _)| s == serial)
        .map(|(_, n)| n)
        .or_else(|| {
            crate::config::current()
                .devices
                .get(serial)
                .map(|d| d.name.clone())
        })
        .unwrap_or_default()
}

/// Zweite Tableston-Instanz (aus einer Benachrichtigung gestartet): Link an die laufende geben.
pub fn send_uri(uri: &str) {
    if uri.len() > 1000 {
        return;
    }
    let class = wide(CLASS);
    let w: Vec<u16> = uri.encode_utf16().collect();
    unsafe {
        let h = FindWindowW(class.as_ptr(), null());
        if h.is_null() {
            return; // Tableston läuft nicht mehr – alte Benachrichtigung
        }
        let cds = COPYDATASTRUCT {
            dwData: COPYDATA_URI,
            cbData: (w.len() * 2) as u32,
            lpData: w.as_ptr() as *mut _,
        };
        let mut res = 0usize;
        SendMessageTimeoutW(
            h,
            WM_COPYDATA,
            0,
            &cds as *const _ as LPARAM,
            SMTO_ABORTIFHUNG,
            3000,
            &mut res,
        );
    }
}

/// Bittet eine bereits laufende Tableston-Instanz, ihre Info-Blase zu zeigen.
pub fn show_existing() -> bool {
    let class = wide(CLASS);
    unsafe {
        let h = FindWindowW(class.as_ptr(), null());
        if h.is_null() {
            return false;
        }
        PostMessageW(h, WM_SHOW_INFO, 0, 0) != 0
    }
}

const CLASS: &str = "Tableston_Tray";

/// Beendet Tableston wie über „Tableston beenden“ (thread-sicher; z. B. vor einem Update).
pub fn request_quit() {
    let h = HWND_G.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            PostMessageW(h as HWND, WM_COMMAND, ID_QUIT, 0);
        }
    }
}

/// Zeigt in der laufenden Instanz eine Info-Blase (thread-sicher).
pub fn post_show() {
    let h = HWND_G.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            PostMessageW(h as HWND, WM_SHOW_INFO, 0, 0);
        }
    }
}

/// Blockiert, bis „Beenden“ gewählt wird.
pub fn run(show_on_start: bool) {
    unsafe {
        let hinst = GetModuleHandleW(null());
        let class = wide(CLASS);
        let mut wc: WNDCLASSW = zeroed();
        wc.lpfnWndProc = Some(wndproc);
        wc.hInstance = hinst;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);

        load_tray_icon();
        // Info-Blase: App-Symbol mit Hintergrund (wie bei den Benachrichtigungen)
        let ico_path = wide(&crate::config::exe_dir().join("Tableston.ico").to_string_lossy());
        let big = LoadImageW(
            null_mut(),
            ico_path.as_ptr(),
            IMAGE_ICON,
            64,
            64,
            LR_LOADFROMFILE,
        );
        BIG_ICON.store(big as usize, Ordering::Relaxed);

        let title = wide("Tableston");
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            crate::log!("Tray icon: the window could not be created");
            return;
        }
        HWND_G.store(hwnd as usize, Ordering::Relaxed);

        // Explorer meldet einen Neustart der Taskleiste mit dieser Nachricht. Tableston läuft
        // ohne Administratorrechte, daher sind keine Nachrichtenfilter-Ausnahmen nötig.
        let tb = wide("TaskbarCreated");
        TASKBAR_CREATED.store(RegisterWindowMessageW(tb.as_ptr()), Ordering::Relaxed);

        add_icon(hwnd);
        SetTimer(hwnd, TIMER_ID, 1000, None);
        // Bildschirm aus/an und Sperren/Entsperren melden lassen
        windows_sys::Win32::System::Power::RegisterPowerSettingNotification(
            hwnd as _,
            &windows_sys::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE,
            0, // DEVICE_NOTIFY_WINDOW_HANDLE
        );
        windows_sys::Win32::System::RemoteDesktop::WTSRegisterSessionNotification(hwnd, 0);
        if show_on_start {
            post_show();
        }
        // Meldungen, die vor dem Erscheinen des Symbols anfielen
        let n = PENDING.lock().map(|g| g.len()).unwrap_or(0);
        for _ in 0..n {
            PostMessageW(hwnd, WM_NOTE, 0, 0);
        }

        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        HWND_G.store(0, Ordering::Relaxed);
    }
}
