//! The adb role: a short-lived process per call, like adb itself.
use crate::{Config, NO_WINDOW, PIPE, WIFI_SERIAL};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};

pub fn run(args: &[String]) -> i32 {
    if args.first().is_some_and(|a| a == "widget") {
        return crate::widget::run(&args[1..].iter().map(String::as_str).collect::<Vec<_>>());
    }
    let cfg = match Config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("tableston: {e:#}");
            return 1;
        }
    };
    let a: Vec<&str> = args.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["start-server"] => {
            let code = real(&cfg, &a);
            ensure_bridge();
            code
        }
        ["devices"] => {
            ensure_bridge();
            print!("List of devices attached\n{}\n", list(&cfg));
            0
        }
        ["track-devices"] => track(&cfg),
        // Tableston found a tablet on the cable that may be used: from now on it is WIFI_SERIAL
        ["adopt", serial] => reply(ask(&format!("adopt {serial}"))),
        // not adb commands: dial <index> [long-press], update <file.apk>
        ["dial", rest @ ..] if !rest.is_empty() => reply(ask(&format!("dial {}", rest.join(" ")))),
        ["update", apk] => match std::path::absolute(apk) {
            Ok(p) => reply(ask(&format!("update {}", p.display()))),
            Err(e) => reply(Some(e.to_string())),
        },
        ["-s", serial, rest @ ..] if *serial == WIFI_SERIAL => wifi(&cfg, rest),
        ["-s", _, "forward", port, ..] if port.starts_with("tcp:") => {
            // the cable takes over: free the port the bridge may still be listening on
            let _ = ask(&format!("unlisten {}", &port[4..]));
            real(&cfg, &a)
        }
        _ => real(&cfg, &a),
    }
}

fn real(cfg: &Config, args: &[&str]) -> i32 {
    match Command::new(&cfg.adb).args(args).creation_flags(NO_WINDOW).status() {
        Ok(s) => s.code().unwrap_or(1),
        Err(e) => {
            eprintln!("{}: {e}", cfg.adb);
            1
        }
    }
}

/// `serial<TAB>state` lines as Tableston should see them.
fn list(cfg: &Config) -> String {
    ask("list").unwrap_or_else(|| {
        // bridge not there: at least the cable keeps working
        let out = Command::new(&cfg.adb).arg("devices").creation_flags(NO_WINDOW).output();
        let text = out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        text.lines().filter(|l| l.contains('\t') && !l.contains("_adb-tls-")).map(|l| format!("{l}\n")).collect()
    })
}

/// adb's format: four hex digits of length, then the lines; again on every change.
fn track(cfg: &Config) -> i32 {
    let mut last: Option<String> = None;
    loop {
        ensure_bridge();
        let now = list(cfg);
        if last.as_ref() != Some(&now) {
            let mut out = std::io::stdout().lock();
            if write!(out, "{:04x}{now}", now.len()).and_then(|_| out.flush()).is_err() {
                return 0;
            }
            last = Some(now);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// The commands Tableston uses, for the tablet behind the bridge.
fn wifi(cfg: &Config, args: &[&str]) -> i32 {
    match args {
        ["forward", "--remove", port] => reply(ask(&format!("unlisten {}", port.trim_start_matches("tcp:")))),
        ["forward", port, _] => {
            free_from_adb(cfg, port);
            reply(ask(&format!("listen {}", port.trim_start_matches("tcp:"))))
        }
        ["shell", "am", "start", rest @ ..] => match rest.iter().position(|a| *a == "usbcd_token") {
            Some(i) if i + 1 < rest.len() => reply(ask(&format!("start {}", rest[i + 1]))),
            _ => 1,
        },
        ["shell", "dumpsys", "package", p] => {
            if *p == cfg.package {
                println!("    versionCode={} minSdk=29 targetSdk=35", cfg.version_code);
            }
            0
        }
        ["install", .., apk] => reply(ask(&format!("install {apk}"))),
        ["shell", "settings", "get", ..] => say(&cfg.name),
        ["shell", "getprop", "ro.product.model"] => say(&cfg.model),
        ["shell", "getprop", "ro.product.manufacturer"] => say(&cfg.maker),
        // display on/off: needs the cable; without it not an error for Tableston
        ["shell", "input", ..] if ask("cable").as_deref() == Some("ok") => {
            real(cfg, &[&["-s", cfg.serial.as_str()], args].concat())
        }
        ["shell", "input", ..] => 0,
        _ => {
            eprintln!("tableston: not available over Wi-Fi: {args:?}");
            1
        }
    }
}

/// The real adb may still forward this port, for the cable or an old wireless debugging session.
fn free_from_adb(cfg: &Config, port: &str) {
    let adb = |args: &[&str]| Command::new(&cfg.adb).args(args).creation_flags(NO_WINDOW).output();
    let Ok(out) = adb(&["forward", "--list"]) else { return };
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let mut it = line.split_whitespace();
        if let (Some(serial), Some(local)) = (it.next(), it.next()) {
            if local == port {
                let _ = adb(&["-s", serial, "forward", "--remove", port]);
            }
        }
    }
}

fn say(text: &str) -> i32 {
    println!("{text}");
    0
}

fn reply(r: Option<String>) -> i32 {
    match r.as_deref() {
        Some("ok") => 0,
        other => {
            eprintln!("tableston: {}", other.unwrap_or("bridge not running"));
            1
        }
    }
}

// --- Talking to the bridge ------------------------------------------------------

fn ask(cmd: &str) -> Option<String> {
    let start = Instant::now();
    let mut pipe = loop {
        match std::fs::OpenOptions::new().read(true).write(true).open(PIPE) {
            Ok(p) => break p,
            // 231 = every instance busy
            Err(e) if e.raw_os_error() == Some(231) && start.elapsed() < Duration::from_secs(3) => {
                std::thread::sleep(Duration::from_millis(20))
            }
            Err(_) => return None,
        }
    };
    pipe.write_all(format!("{cmd}\n").as_bytes()).ok()?;
    let mut out = Vec::new();
    let mut buf = [0u8; 1024];
    while out.last() != Some(&0) {
        match pipe.read(&mut buf) {
            Ok(n) if n > 0 => out.extend_from_slice(&buf[..n]),
            _ => return None,
        }
    }
    out.pop();
    Some(String::from_utf8_lossy(&out).into_owned())
}

fn ensure_bridge() {
    if ask("hello").is_some() {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    keep_std_handles_private();
    const DETACHED: u32 = 0x0000_0008;
    let _ = Command::new(exe)
        .arg("bridge")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .creation_flags(DETACHED)
        .spawn();
    for _ in 0..30 {
        std::thread::sleep(Duration::from_millis(100));
        if ask("hello").is_some() {
            return;
        }
    }
}

/// Tableston reads our output until every holder of the pipe is gone. The bridge outlives us, so it
/// must not inherit our standard handles.
fn keep_std_handles_private() {
    extern "system" {
        fn GetStdHandle(n: u32) -> isize;
        fn SetHandleInformation(h: isize, mask: u32, flags: u32) -> i32;
    }
    for n in [-10i32, -11, -12] {
        // SAFETY: plain Win32 calls; an invalid handle only makes them fail
        unsafe {
            SetHandleInformation(GetStdHandle(n as u32), 1, 0);
        }
    }
}
