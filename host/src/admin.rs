//! Touch, mouse and keys for windows with administrator rights (setups, Task Manager …).
//!
//! Windows drops input that a program without these rights sends to such windows (UIPI). If the
//! user has allowed it, the helper service starts a second Tableston.exe (`--input-agent`) in
//! the session of the user, with the administrator token of the same user. It does nothing but
//! hand input to Windows, and takes it only from the installed Tableston.exe.
//!
//! This weakens the protection between programs, so it is off by default. The permission lies in
//! HKLM, where only an administrator can write: switching it on needs the question of Windows,
//! a program without rights cannot do it secretly. The service looks there as well.
//!
//! Pipe, Tableston -> agent: [kind u8][length u16][payload]
//!   B {device, mirrored, w, h, pressure, button}  a tablet is connected
//!   S {pressure, button}                          settings changed
//!   I INPUT message (input.rs)      K key of the on-screen keyboard (bridge/src/keys.rs)
//!   E                               the tablet is gone, let go of everything

use crate::helper::{self, norm_path, process_image};
use crate::input::{ButtonMode, PenPressure, Receiver};
use crate::win::{wide, Handle};
use crate::{config, log};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::ffi::c_void;
use std::io::{Read, Write};
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::ptr::{null, null_mut};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{GetLastError, LocalFree, ERROR_PIPE_CONNECTED, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Registry::{
    RegDeleteTreeW, RegGetValueW, RegSetKeyValueW, HKEY_LOCAL_MACHINE, REG_DWORD, RRF_RT_REG_DWORD,
};

pub const ARG: &str = "--input-agent";
const KEY: &str = r"SOFTWARE\Tableston";
const VALUE: &str = "AdminInput";

// ---------------------------------------------------------------- permission

pub fn allowed() -> bool {
    let (key, val) = (wide(KEY), wide(VALUE));
    let (mut v, mut len) = (0u32, 4u32);
    let r = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), val.as_ptr(), RRF_RT_REG_DWORD, null_mut(), (&raw mut v).cast(), &mut len)
    };
    r == 0 && v == 1
}

/// With administrator rights only: the service, the setup, `--allow-admin-input`.
pub fn store(on: bool) -> Result<()> {
    let (key, val, v) = (wide(KEY), wide(VALUE), 1u32);
    let r = unsafe {
        if on {
            RegSetKeyValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), val.as_ptr(), REG_DWORD, (&raw const v).cast(), 4)
        } else {
            match RegDeleteTreeW(HKEY_LOCAL_MACHINE, key.as_ptr()) {
                2 => 0, // was not there
                r => r,
            }
        }
    };
    if r != 0 {
        bail!("registry: error {r}");
    }
    log!("Input for windows with administrator rights: {}", if on { "allowed" } else { "not allowed" });
    Ok(())
}

/// The switch in the window. On: Windows asks the user. Off needs no question.
pub fn switch(on: bool) -> Result<()> {
    if on {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        let exe = std::env::current_exe()?;
        let (verb, file, args) = (wide("runas"), wide(&exe.to_string_lossy()), wide("--allow-admin-input"));
        let r = unsafe { ShellExecuteW(null_mut(), verb.as_ptr(), file.as_ptr(), args.as_ptr(), null(), 0) };
        if r as usize <= 32 {
            bail!("Windows did not give permission");
        }
    } else {
        *agent() = None;
        helper::call("admin-input-off")?;
    }
    Ok(())
}

// ---------------------------------------------------------------- Tableston

struct Agent {
    pipe: std::fs::File,
    settings: Value,
}

impl Agent {
    fn send(&mut self, kind: u8, payload: &[u8]) -> std::io::Result<()> {
        self.pipe.write_all(&frame(kind, payload))
    }
}

fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut v = vec![kind];
    v.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    v.extend_from_slice(payload);
    v
}

static AGENT: Mutex<Option<Agent>> = Mutex::new(None);
/// The connected tablet, for an agent that starts later
static TABLET: Mutex<Option<Value>> = Mutex::new(None);
static NEXT_TRY: Mutex<Option<Instant>> = Mutex::new(None);

fn agent() -> std::sync::MutexGuard<'static, Option<Agent>> {
    AGENT.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn settings() -> Value {
    let c = config::current();
    json!({ "pressure": c.pen_pressure.as_str(), "button": c.pen_button.as_str() })
}

/// A tablet is connected.
pub fn begin(vd: &crate::display::VirtualDisplay, tablet: (u32, u32)) {
    let v = json!({ "device": vd.device_name, "mirrored": vd.mirrored, "w": tablet.0, "h": tablet.1 });
    if let Some(a) = agent().as_mut() {
        let _ = a.send(b'B', v.to_string().as_bytes());
        a.settings = Value::Null;
    }
    *TABLET.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(v);
}

/// The tablet is gone or must not control the PC any more.
pub fn end() {
    if let Some(a) = agent().as_mut() {
        let _ = a.send(b'E', &[]);
    }
}

pub fn forget_tablet() {
    end();
    *TABLET.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = None;
}

/// true = the agent has it. false = not allowed or not possible, do it without rights.
pub fn hand_over(kind: u8, payload: &[u8]) -> bool {
    let mut g = agent();
    if g.is_none() {
        let mut next = NEXT_TRY.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if next.is_some_and(|t| Instant::now() < t) {
            return false;
        }
        *next = Some(Instant::now() + Duration::from_secs(5));
        if !allowed() {
            return false;
        }
        match start() {
            Ok(a) => *g = Some(a),
            Err(e) => {
                *next = Some(Instant::now() + Duration::from_secs(60));
                log!("Input with administrator rights: {e:#}");
                return false;
            }
        }
    }
    let Some(a) = g.as_mut() else { return false };
    let now = settings();
    let sent = (|| {
        if a.settings != now {
            a.send(b'S', now.to_string().as_bytes())?;
            a.settings = now;
        }
        a.send(kind, payload)
    })();
    if let Err(e) = sent {
        log!("Input with administrator rights ended: {e}");
        *g = None;
        return false;
    }
    true
}

fn start() -> Result<Agent> {
    helper::call("input-agent")?;
    let end = Instant::now() + Duration::from_secs(4);
    let pipe = loop {
        match std::fs::OpenOptions::new().write(true).open(pipe_name()) {
            Ok(p) => break p,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e).context("the second Tableston does not answer"),
        }
    };
    let mut pid = 0;
    unsafe { windows_sys::Win32::System::Pipes::GetNamedPipeServerProcessId(pipe.as_raw_handle() as HANDLE, &mut pid) };
    if !ours(pid) {
        bail!("another program uses our pipe");
    }
    let mut a = Agent { pipe, settings: Value::Null };
    if let Some(t) = &*TABLET.lock().unwrap_or_else(std::sync::PoisonError::into_inner) {
        a.send(b'B', t.to_string().as_bytes())?;
    }
    log!("Input also reaches windows with administrator rights");
    Ok(a)
}

fn ours(pid: u32) -> bool {
    let me = std::env::current_exe().map(|p| norm_path(&p.to_string_lossy())).unwrap_or_default();
    !me.is_empty() && process_image(pid).is_some_and(|p| norm_path(&p) == me)
}

fn pipe_name() -> String {
    let session = crate::remote::session_of(std::process::id()).unwrap_or(0);
    format!(r"\\.\pipe\Tableston-Input-{session}")
}

// ---------------------------------------------------------------- service

/// Starts the agent for the asking Tableston.exe: same user, same session, but the token with
/// administrator rights that Windows keeps beside the normal one.
pub fn start_agent(client: u32) -> Result<String> {
    use windows_sys::Win32::Security::{
        GetTokenInformation, TokenElevationType, TokenElevationTypeLimited, TokenLinkedToken, TOKEN_LINKED_TOKEN, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock};
    use windows_sys::Win32::System::Threading::{
        CreateProcessAsUserW, OpenProcess, OpenProcessToken, CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, PROCESS_INFORMATION,
        PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
    };
    if !allowed() {
        bail!("not allowed");
    }
    let err = |what: &str| anyhow::anyhow!("{what}: {}", std::io::Error::last_os_error());
    unsafe {
        let process = Handle(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, client));
        if process.0.is_null() {
            return Err(err("process"));
        }
        let mut t: HANDLE = null_mut();
        if OpenProcessToken(process.0, TOKEN_QUERY, &mut t) == 0 {
            return Err(err("token"));
        }
        let token = Handle(t);
        let (mut kind, mut len) = (0i32, 0u32);
        if GetTokenInformation(token.0, TokenElevationType, (&raw mut kind).cast(), 4, &mut len) == 0 {
            return Err(err("kind of token"));
        }
        if kind != TokenElevationTypeLimited {
            bail!("this account has no administrator rights");
        }
        let mut linked: TOKEN_LINKED_TOKEN = std::mem::zeroed();
        let size = std::mem::size_of::<TOKEN_LINKED_TOKEN>() as u32;
        if GetTokenInformation(token.0, TokenLinkedToken, (&raw mut linked).cast(), size, &mut len) == 0 {
            return Err(err("administrator token"));
        }
        let admin = Handle(linked.LinkedToken);
        let exe = std::env::current_exe().context("path of the exe")?;
        let exe = exe.to_string_lossy().trim_start_matches(r"\\?\").to_string();
        let app = wide(&exe);
        let mut line = wide(&format!("\"{exe}\" {ARG}"));
        let mut desktop = wide(r"winsta0\default");
        let mut env: *mut c_void = null_mut();
        if CreateEnvironmentBlock(&mut env, admin.0, 0) == 0 {
            return Err(err("environment"));
        }
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        si.lpDesktop = desktop.as_mut_ptr();
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let ok = CreateProcessAsUserW(
            admin.0,
            app.as_ptr(),
            line.as_mut_ptr(),
            null(),
            null(),
            0,
            CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT,
            env,
            null(),
            &si,
            &mut pi,
        );
        let e = err("start");
        DestroyEnvironmentBlock(env);
        if ok == 0 {
            return Err(e);
        }
        drop((Handle(pi.hProcess), Handle(pi.hThread)));
        log!("Input agent started (PID {})", pi.dwProcessId);
    }
    Ok(String::new())
}

// ---------------------------------------------------------------- agent

/// `Tableston.exe --input-agent`: ends with the connection.
pub fn run_agent() -> i32 {
    // nobody connects: do not stay around with these rights
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(10));
        if !CONNECTED.load(std::sync::atomic::Ordering::SeqCst) {
            std::process::exit(1);
        }
    });
    match listen(&pipe_name()) {
        Ok(()) => 0,
        Err(e) => {
            log!("Input agent: {e:#}");
            1
        }
    }
}

static CONNECTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn listen(name: &str) -> Result<()> {
    use windows_sys::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
    use windows_sys::Win32::Security::SECURITY_ATTRIBUTES;
    use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
    };
    // like the pipe of the service; the label lets the normal Tableston write to us
    let sddl = wide(&format!("{}S:(ML;;NW;;;ME)", helper::PIPE_SDDL));
    let mut sd: *mut c_void = null_mut();
    if unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, null_mut()) } == 0 {
        bail!("bad security descriptor of the pipe");
    }
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd,
        bInheritHandle: 0,
    };
    let name = wide(name);
    let h = unsafe {
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            1,
            0,
            64 * 1024,
            0,
            &sa,
        )
    };
    let e = std::io::Error::last_os_error();
    unsafe { LocalFree(sd as _) };
    if h == INVALID_HANDLE_VALUE {
        return Err(e).context("pipe");
    }
    // SAFETY: a fresh handle that nobody else owns
    let mut pipe = unsafe { std::fs::File::from_raw_handle(h as _) };
    if unsafe { ConnectNamedPipe(h, null_mut()) } == 0 && unsafe { GetLastError() } != ERROR_PIPE_CONNECTED {
        return Err(std::io::Error::last_os_error()).context("pipe");
    }
    let mut pid = 0;
    unsafe { GetNamedPipeClientProcessId(h, &mut pid) };
    if !ours(pid) {
        bail!("another program wanted to send input (PID {pid})");
    }
    CONNECTED.store(true, std::sync::atomic::Ordering::SeqCst);
    let mut tablet: Option<Receiver> = None;
    let (mut pressure, mut button) = (PenPressure::default(), ButtonMode::default());
    while let Ok((kind, p)) = read(&mut pipe) {
        match kind {
            b'B' => tablet = serde_json::from_slice(&p).ok().and_then(|v| receiver(&v)),
            b'S' => {
                let v: Value = serde_json::from_slice(&p).unwrap_or_default();
                pressure = v["pressure"].as_str().and_then(|s| s.parse().ok()).unwrap_or_default();
                button = v["button"].as_str().and_then(|s| s.parse().ok()).unwrap_or_default();
            }
            b'I' => {
                if let Some(t) = &mut tablet {
                    t.take(&p, pressure, button);
                }
            }
            b'K' => {
                if let Err(e) = crate::input::type_key(&String::from_utf8_lossy(&p)) {
                    log!("Input agent: {e}");
                }
            }
            b'E' => {
                if let Some(t) = &mut tablet {
                    t.let_go();
                }
            }
            _ => break,
        }
    }
    Ok(())
}

fn read(r: &mut impl Read) -> std::io::Result<(u8, Vec<u8>)> {
    let mut head = [0u8; 3];
    r.read_exact(&mut head)?;
    let mut p = vec![0u8; u16::from_be_bytes([head[1], head[2]]) as usize];
    r.read_exact(&mut p)?;
    Ok((head[0], p))
}

fn receiver(v: &Value) -> Option<Receiver> {
    let n = |k: &str| v[k].as_u64().and_then(|n| u32::try_from(n).ok());
    let vd = crate::display::VirtualDisplay {
        device_name: v["device"].as_str()?.to_string(),
        description: String::new(),
        attached: true,
        mirrored: v["mirrored"].as_bool()?,
    };
    Some(Receiver::new(vd, (n("w")?, n("h")?)))
}

/// Started with administrator rights although the user has a desktop without them: the updater
/// before 0.14.2 did that. Then touches from the tablet do not reach our own window. Starts
/// Tableston anew through the shell, which has the usual rights; true = this one should end.
pub fn step_down() -> bool {
    use windows_sys::Win32::Security::{GetTokenInformation, TokenElevationType, TokenElevationTypeFull, TOKEN_QUERY};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    let mut kind = 0i32;
    unsafe {
        let mut token = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let token = crate::win::Handle(token);
        let mut len = 0;
        if GetTokenInformation(token.0, TokenElevationType, (&raw mut kind).cast(), 4, &mut len) == 0 {
            return false;
        }
    }
    if kind != TokenElevationTypeFull {
        return false; // usual rights, or a Windows that knows no difference
    }
    // the shell itself may have these rights: only one try
    let mark = crate::config::data_dir().join("step-down");
    let tried = std::fs::metadata(&mark).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|t| t < std::time::Duration::from_secs(60));
    if tried || std::fs::write(&mark, "").is_err() {
        return false;
    }
    // explorer hands no arguments on, the shortcut of the start menu brings "--show"
    let link = std::env::var_os("ProgramData").map(|p| std::path::PathBuf::from(p).join(r"Microsoft\Windows\Start Menu\Programs\Tableston.lnk")).filter(|p| p.exists());
    let Some(target) = link.or_else(|| std::env::current_exe().ok()) else { return false };
    crate::log!("Started with administrator rights, starting anew without them");
    crate::process::command("explorer.exe").arg(target).spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames() {
        let f = frame(b'I', &[4, 1, 65]);
        assert_eq!(f, [b'I', 0, 3, 4, 1, 65]);
        assert_eq!(read(&mut &f[..]).unwrap(), (b'I', vec![4, 1, 65]));
        assert!(read(&mut &f[..4]).is_err());
        assert!(receiver(&json!({ "device": "x", "mirrored": false, "w": 2560, "h": 1600 })).is_some());
        assert!(receiver(&json!({ "device": "x", "mirrored": false, "w": -1, "h": 1600 })).is_none());
    }

    /// Without rights, but the same pipe: takes our own program, ends with the connection.
    #[test]
    fn pipe_serves_our_program() {
        let name = format!(r"\\.\pipe\Tableston-Input-test-{}", std::process::id());
        let n = name.clone();
        let server = std::thread::spawn(move || listen(&n));
        let mut pipe = loop {
            match std::fs::OpenOptions::new().write(true).open(&name) {
                Ok(p) => break p,
                Err(_) => std::thread::sleep(Duration::from_millis(20)),
            }
        };
        // nothing here reaches Windows: no tablet, strange key
        for (k, p) in [(b'I', &[4u8, 1, 65][..]), (b'S', br#"{"pressure":"soft","button":"eraser"}"#), (b'K', b"x 1 1"), (b'E', b"")] {
            pipe.write_all(&frame(k, p)).unwrap();
        }
        drop(pipe);
        assert!(server.join().unwrap().is_ok());
    }

    #[test]
    fn the_service_refuses_without_permission() {
        if !allowed() {
            assert_eq!(start_agent(std::process::id()).unwrap_err().to_string(), "not allowed");
        }
    }
}
