//! Remote desktop. Windows shows a remote session only the screen of the remote desktop: the
//! tablet monitor stays with the session at the PC itself (the "console") and cannot be found
//! from there. So the tablet gets no picture until the session is back at the PC. The helper
//! service can bring it back (`to-console`), which ends the remote connection.

use crate::i18n::tr;
use crate::{config, helper, log, notify, session, state};
use anyhow::{bail, Result};
use std::time::Duration;
use windows_sys::Win32::System::RemoteDesktop::{
    ProcessIdToSessionId, WTSConnectSessionW, WTSFreeMemory, WTSGetActiveConsoleSessionId,
    WTSQuerySessionInformationW, WTSUserName, WTS_CURRENT_SERVER_HANDLE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{WTS_CONSOLE_CONNECT, WTS_CONSOLE_DISCONNECT, WTS_REMOTE_DISCONNECT};

/// Answer of the service when somebody else is signed in at the PC.
const OCCUPIED: &str = "occupied";
/// No session is at the PC right now (Windows is switching).
const NO_SESSION: u32 = u32::MAX;

pub fn session_of(pid: u32) -> Option<u32> {
    let mut id = 0;
    (unsafe { ProcessIdToSessionId(pid, &mut id) } != 0).then_some(id)
}

/// Is our session somewhere else than at the PC itself?
pub fn away() -> bool {
    let console = unsafe { WTSGetActiveConsoleSessionId() };
    session_of(std::process::id()).is_some_and(|s| s != console)
}

/// Is anybody signed in there? If Windows does not tell, assume so.
fn occupied(session: u32) -> bool {
    let mut buf = std::ptr::null_mut();
    let mut len = 0;
    unsafe {
        if WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, session, WTSUserName, &mut buf, &mut len) == 0 || buf.is_null() {
            return true;
        }
        let named = *buf != 0;
        WTSFreeMemory(buf as _);
        named
    }
}

/// In the service: puts the session of the asking Tableston.exe on the screen of the PC. Only its
/// own session, and never in place of somebody who works there.
pub fn to_console(client: u32) -> Result<String> {
    let Some(session) = session_of(client).filter(|s| *s != 0) else {
        bail!("no session");
    };
    let console = unsafe { WTSGetActiveConsoleSessionId() };
    if console == session {
        return Ok(String::new());
    }
    if console == NO_SESSION {
        bail!("Windows is switching sessions");
    }
    if occupied(console) {
        bail!("{OCCUPIED}");
    }
    let no_password = [0u16];
    if unsafe { WTSConnectSessionW(session, console, no_password.as_ptr(), 0) } == 0 {
        bail!("WTSConnectSession: {}", std::io::Error::last_os_error());
    }
    log!("Session {session} moved to the screen of the PC");
    Ok(String::new())
}

/// The button "hand the screen to the tablet".
pub fn hand_over() -> Result<()> {
    if !away() {
        return Ok(());
    }
    log!("Moving the session from the remote desktop to the PC");
    match helper::call("to-console") {
        Ok(_) => Ok(()),
        Err(e) if e.to_string() == OCCUPIED => bail!(
            "{}",
            tr(
                "Am PC ist gerade jemand anderes angemeldet.",
                "Somebody else is signed in at the PC right now."
            )
        ),
        Err(e) => {
            log!("Moving the session: {e:#}");
            Err(e)
        }
    }
}

/// Windows reports a change of our session (tray window; must not block).
pub fn changed(what: u32) {
    match what {
        // the remote desktop took the session: the monitor is out of reach, stop at once
        WTS_CONSOLE_DISCONNECT if session::active_serial().is_some() => state::request_end_session(),
        WTS_CONSOLE_CONNECT => unsafe {
            use windows_sys::Win32::System::Power::{SetThreadExecutionState, ES_DISPLAY_REQUIRED};
            // the screen of the PC may have gone to sleep while nobody was there
            SetThreadExecutionState(ES_DISPLAY_REQUIRED);
        },
        WTS_REMOTE_DISCONNECT if config::current().screen_after_remote => {
            std::thread::spawn(|| {
                // give Windows time to finish; after our own button we are back already
                for _ in 0..5 {
                    std::thread::sleep(Duration::from_secs(2));
                    if !away() || state::shutdown() || state::windows_ending() || connected() {
                        return;
                    }
                    if hand_over().is_ok() {
                        return;
                    }
                }
            });
        }
        _ => {}
    }
}

/// Is a remote desktop connected to our session again?
fn connected() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_REMOTESESSION};
    unsafe { GetSystemMetrics(SM_REMOTESESSION) != 0 && session_active() }
}

fn session_active() -> bool {
    use windows_sys::Win32::System::RemoteDesktop::{WTSActive, WTSConnectState, WTS_CURRENT_SESSION};
    let mut buf = std::ptr::null_mut();
    let mut len = 0;
    unsafe {
        if WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSConnectState, &mut buf, &mut len) == 0 || buf.is_null() {
            return false;
        }
        let state = std::ptr::read_unaligned(buf as *const i32);
        WTSFreeMemory(buf as _);
        state == WTSActive
    }
}

/// Is our session locked? None: Windows does not tell.
pub fn locked() -> Option<bool> {
    use windows_sys::Win32::System::RemoteDesktop::{WTSSessionInfoEx, WTSINFOEXW, WTS_CURRENT_SESSION};
    let mut buf = std::ptr::null_mut();
    let mut len = 0;
    unsafe {
        if WTSQuerySessionInformationW(WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSSessionInfoEx, &mut buf, &mut len) == 0 || buf.is_null() {
            return None;
        }
        let flags = (len as usize >= std::mem::size_of::<WTSINFOEXW>()).then(|| {
            let i = std::ptr::read_unaligned(buf as *const WTSINFOEXW);
            (i.Level == 1).then(|| i.Data.WTSInfoExLevel1.SessionFlags)
        });
        WTSFreeMemory(buf as _);
        match flags.flatten() {
            Some(0) => Some(true),
            Some(1) => Some(false),
            _ => None,
        }
    }
}

/// Why the tablet shows no picture, with the way out.
pub fn notice() {
    let title = tr(
        "Der Bildschirm ist im Remotedesktop",
        "The screen is in the remote desktop",
    );
    state::set_status(title);
    notify::once_with(
        "remote",
        title,
        tr(
            "Solange der PC per Remotedesktop benutzt wird, kann das Tablet kein Monitor sein. Beim Übergeben endet die Remoteverbindung, der PC bleibt entsperrt.",
            "The tablet cannot be a monitor while the PC is used through a remote desktop. Handing the screen over ends the remote connection and leaves the PC unlocked.",
        ),
        Duration::from_secs(3600),
        vec![(
            tr("Bildschirm ans Tablet übergeben", "Hand the screen to the tablet").to_string(),
            "console".to_string(),
        )],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sessions() {
        assert!(session_of(std::process::id()).is_some());
        // a session that does not exist counts as taken: never replace what we cannot see
        assert!(occupied(54321));
        // services have no screen
        assert!(to_console(0).is_err());
    }
}
