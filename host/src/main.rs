// Release-Build ohne Konsolenfenster (läuft im Hintergrund, Log: tableston.log)
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// the state for the window (control.rs) is one long json!
#![recursion_limit = "256"]

mod adb;
mod admin;
mod audio;
mod auth;
mod autostart;
mod bench;
mod camera;
mod config;
mod control;
mod devices;
mod display;
mod driver;
mod edid;
mod helper;
mod i18n;
mod input;
mod ladder;
mod load;
mod log;
mod nal;
mod pcinfo;
mod notify;
mod process;
mod press;
mod proto;
mod remote;
mod russian;
mod scene;
mod services;
mod session;
mod state;
mod still;
mod tray;
mod update;
mod vdd;
mod video;
mod wallpaper;
mod win;

use config::Config;
use i18n::tr;
use std::time::{Duration, Instant};

/// Log-Ordner für Dienst und Setup-Befehle (laufen mit Administratorrechten und
/// schreiben deshalb nie ins Nutzerprofil). Das Setup schränkt die Rechte darauf ein.
fn program_data() -> std::path::PathBuf {
    let base = std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into());
    let d = std::path::PathBuf::from(base).join("Tableston");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn admin_log(name: &str) {
    log::set_log_file(program_data().join(name));
    log::init_log();
}

/// Befehle für Setup, Deinstallation und Hilfsdienst (laufen mit Administratorrechten).
/// true = ein solcher Befehl wurde ausgeführt, das Programm endet danach.
fn admin_command(args: &[String]) -> bool {
    let first = args.first().map(String::as_str);
    match first {
        Some(scene::ARG) => std::process::exit(scene::main(&args[1..])),
        Some("--service") => {
            admin_log("helper.log");
            std::process::exit(helper::run_service());
        }
        Some("--install-service") => {
            admin_log("setup.log");
            if let Err(e) = helper::install() {
                log!("Helper: {e:#}");
                std::process::exit(1);
            }
            true
        }
        Some("--remove-autostart-tasks") => {
            // Deinstallation: Autostart-Aufgaben aller Nutzer entfernen
            admin_log("setup.log");
            autostart::remove_all_tasks();
            true
        }
        Some("--uninstall-service") => {
            admin_log("setup.log");
            helper::uninstall();
            let _ = admin::store(false);
            true
        }
        Some("--allow-admin-input") => {
            // Schalter im Fenster, nach der Rückfrage von Windows
            admin_log("setup.log");
            if let Err(e) = admin::store(true) {
                log!("{e:#}");
                std::process::exit(1);
            }
            true
        }
        Some("--restore-audio") => {
            // Deinstallation, VB-CABLE bleibt: Namen und Sichtbarkeit zurücksetzen
            admin_log("setup.log");
            unsafe {
                windows_sys::Win32::System::Com::CoInitializeEx(
                    std::ptr::null(),
                    windows_sys::Win32::System::Com::COINIT_MULTITHREADED as u32,
                )
            };
            if let Err(e) = audio::restore_system() {
                log!("Resetting audio: {e:#}");
            }
            true
        }
        Some("--install-driver") if args.len() >= 3 => {
            admin_log("setup.log");
            match driver::install(&args[1], &args[2]) {
                Ok(reboot) => {
                    log!(
                        "Driver {} installed{}",
                        args[2],
                        if reboot { " (restart needed)" } else { "" }
                    );
                    std::process::exit(if reboot { 3010 } else { 0 });
                }
                Err(e) => {
                    log!("Installing the driver: {e:#}");
                    std::process::exit(1);
                }
            }
        }
        // Selbsttest des Build-Skripts: prüft Setup und Signatur wie beim Update (0 = gültig)
        Some("--verify-update") if args.len() >= 3 => {
            std::process::exit(update::verify_cli(&args[1], &args[2]));
        }
        Some("--remove-device") if args.len() >= 2 => {
            admin_log("setup.log");
            let n = driver::remove(&args[1]);
            log!("{n} device(s) {} removed", args[1]);
            true
        }
        _ => false,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let first = args.first().map(String::as_str);

    // --- Befehle für Setup und Hilfsdienst (Administratorrechte) ---
    if admin_command(&args) {
        return;
    }

    // Abstürze in Hintergrund-Threads ins Log schreiben statt unsichtbar zu verschwinden
    std::panic::set_hook(Box::new(|info| {
        crate::log::log_line(&format!("Program error: {info}"));
    }));

    // --- normales Programm (ohne Administratorrechte) ---
    process::quiet_error_boxes();
    // Echte Pixel-Koordinaten (wichtig für Touch/Stift und Monitorlage bei Skalierung)
    unsafe {
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
    }
    // vom Hilfsdienst mit Administratorrechten gestartet: schreibt nie ins Nutzerprofil
    if first == Some(admin::ARG) {
        admin_log("admin-input.log");
        std::process::exit(admin::run_agent());
    }
    // Klick in einer Tableston-Benachrichtigung: an die laufende Instanz weitergeben
    if first == Some("--uri") {
        if let Some(u) = args.get(1) {
            tray::send_uri(u);
        }
        return;
    }
    log::init_log();
    let cfg = Config::load();
    config::set_current(cfg.clone());

    if args.iter().any(|a| a == "--list-audio") {
        match audio::list_devices() {
            Ok(v) => v.iter().for_each(|n| println!("{n}")),
            Err(e) => eprintln!("{e:#}"),
        }
        return;
    }
    if first == Some("--autostart") {
        match args.get(1).map(String::as_str) {
            Some("off") => autostart::disable(),
            _ => {
                if let Err(e) = autostart::enable() {
                    log!("{e:#}");
                    std::process::exit(1);
                }
            }
        }
        return;
    }
    // Tasten der Panel: Ton aufs Tablet oder zurück auf den PC
    if first == Some("--sound") {
        let tablet = args.get(1).map(String::as_str) == Some("tablet");
        if let Err(e) = audio::choose_output(&cfg, tablet) {
            log!("--sound: {e:#}");
            std::process::exit(1);
        }
        return;
    }
    if first == Some("--open-folder") {
        // Startmenü „Einstellungen und Log“
        let _ = process::command("explorer.exe")
            .arg(config::data_dir())
            .spawn();
        return;
    }
    if args.iter().any(|a| a == "--init-config") {
        return; // Config::load() hat die Datei bereits angelegt
    }
    if args.iter().any(|a| a == "--find-display") {
        println!("{:?}", display::find_virtual_display(&cfg.display_match));
        return;
    }

    if admin::step_down() {
        return;
    }

    // nur eine Instanz je Anmeldung; ein zweiter Start (z. B. über das Startmenü)
    // bittet die laufende Instanz, ihre Info-Blase zu zeigen
    if !single_instance() {
        for _ in 0..20 {
            services::open_window();
            if tray::show_existing() {
                break;
            }
            std::thread::sleep(Duration::from_millis(250));
        }
        return;
    }

    log!("Tableston {} started", env!("CARGO_PKG_VERSION"));
    if first == Some(autostart::LOGON_ARG) {
        match autostart::secs_since_logon() {
            Some(s) => log!("Autostart: started {s:.1} s after the Windows sign-in"),
            None => log!("Autostart: started"),
        }
    }
    notify::init();
    services::start();
    camera::init();
    update::cleanup();
    update::start(args.iter().any(|a| a == "--update-test"));
    state::set_status(tr("Wird vorbereitet …", "Getting ready …"));

    // Vorbereitung und Tablet-Erkennung im Hintergrund – das Symbol erscheint sofort
    let worker_cfg = cfg.clone();
    let worker = std::thread::spawn(move || {
        prepare(&worker_cfg);
        devices::run(worker_cfg);
    });

    if args.iter().any(|a| a == "--show") {
        services::open_window();
    }
    tray::run(false); // blockiert bis „Beenden“
    state::set_shutdown();
    services::stop();
    log!("Tableston is closing …");
    let t = Instant::now();
    while !worker.is_finished() && t.elapsed() < Duration::from_secs(8) {
        std::thread::sleep(Duration::from_millis(100));
    }
    log!("Tableston closed");
}

fn single_instance() -> bool {
    use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows_sys::Win32::System::Threading::CreateMutexW;
    let name = win::wide(r"Local\Tableston-Instanz");
    // Handle bleibt bis Programmende offen
    let h = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    !h.is_null() && unsafe { GetLastError() } != ERROR_ALREADY_EXISTS
}

/// Einmalige Vorbereitung beim Start (dauert je nach System einige Sekunden).
fn prepare(cfg: &Config) {
    log!("adb: {} | ffmpeg: {}", cfg.adb_exe, cfg.ffmpeg_exe);
    match video::check_ffmpeg(&cfg.ffmpeg_exe) {
        Ok(true) => {}
        Ok(false) => notify::once(
            "ffmpeg",
            tr("Tableston: Bildübertragung nicht möglich", "Tableston: cannot transmit the picture"),
            tr("Die mitgelieferte FFmpeg-Version ist zu alt. Bitte das Tableston-Setup neu bauen und installieren.", "The bundled FFmpeg version is too old. Please rebuild and reinstall the Tableston setup."),
            Duration::from_secs(3600),
        ),
        Err(e) => notify::once(
            "ffmpeg",
            tr("Tableston: Bildübertragung nicht möglich", "Tableston: cannot transmit the picture"),
            &format!("{} ({e})", tr("FFmpeg fehlt. Bitte das Tableston-Setup erneut ausführen.", "FFmpeg is missing. Please run the Tableston setup again.")),
            Duration::from_secs(3600),
        ),
    }
    match helper::call("ping") {
        Ok(v) => {
            log!("Helper {v} answers");
            if cfg.disable_display_when_unplugged {
                if let Err(e) = helper::vdd_off() {
                    log!("Switching the monitor off: {e:#}");
                }
            }
            wallpaper::remember();
        }
        Err(e) => {
            log!("Helper: {e:#}");
            notify::once(
                "helper",
                tr("Tableston: Hilfsdienst fehlt", "Tableston: helper service missing"),
                &format!("{e}"),
                Duration::from_secs(3600),
            );
        }
    }
    audio::prepare_endpoint(cfg);
    // schtasks braucht einen Moment – die Geräteerkennung soll nicht darauf warten
    std::thread::spawn(|| tray::set_autostart_known(autostart::check()));
    state::set_status(waiting());
}

fn waiting() -> &'static str {
    tr(
        "Wartet auf Tablet (per USB-C anschließen)",
        "Waiting for tablet (connect via USB-C)",
    )
}
