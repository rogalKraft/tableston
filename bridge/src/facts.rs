//! Facts about the PC that change by themselves: the program in front, its FPS, the number of
//! notifications. Sampled once a second, and only while a widget is connected.
use std::time::Duration;
use tokio::sync::watch;
use windows_sys::Win32::Foundation::CloseHandle;
use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows_sys::Win32::System::Memory::{
    MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, VirtualQuery, FILE_MAP_READ, MEMORY_BASIC_INFORMATION,
};
use windows_sys::Win32::System::SystemInformation::GetTickCount;
use windows_sys::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

#[derive(Clone, Default, PartialEq)]
pub struct Facts {
    /// None: nothing measures it (RivaTuner Statistics Server not running, no game in front)
    pub fps: Option<u32>,
    pub process: String,
    pub notifications: u32,
}

pub async fn sample(tx: watch::Sender<Facts>) {
    let mut program = (0u32, String::new());
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        // one receiver belongs to the listener, further ones to connected widgets
        if tx.receiver_count() < 2 {
            continue;
        }
        let pid = foreground();
        if pid != program.0 {
            program = (pid, description(pid).unwrap_or_default());
        }
        let now = Facts { fps: fps(pid), process: program.1.clone(), notifications: notifications().unwrap_or(0) };
        tx.send_if_modified(|f| {
            let changed = *f != now;
            *f = now;
            changed
        });
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn foreground() -> u32 {
    let mut pid = 0;
    // SAFETY: `pid` outlives the call
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    pid
}

/// Is RivaTuner Statistics Server there?
pub fn measures() -> bool {
    // SAFETY: only opened and closed
    unsafe {
        let h = OpenFileMappingW(FILE_MAP_READ, 0, wide("RTSSSharedMemoryV2").as_ptr());
        !h.is_null() && CloseHandle(h) != 0
    }
}

/// How far local time is ahead of UTC, never negative (a day more then).
pub fn offset_ms() -> u64 {
    use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    // SAFETY: a plain structure for the answer; 2 = daylight saving time
    let minutes = unsafe {
        let mut z: TIME_ZONE_INFORMATION = std::mem::zeroed();
        let summer = GetTimeZoneInformation(&mut z) == 2;
        z.Bias + if summer { z.DaylightBias } else { z.StandardBias }
    };
    ((24 * 60 - i64::from(minutes)) * 60_000) as u64
}

/// The file of a running program.
pub fn program(pid: u32) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: buffer and length belong together; the handle is closed right away
    let ok = unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let ok = QueryFullProcessImageNameW(h, 0, path.as_mut_ptr(), &mut len);
        CloseHandle(h);
        ok
    };
    if ok == 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&path[..len as usize]))
}

/// The file description of the program, like the Task Manager shows it; else its file name.
fn description(pid: u32) -> Option<String> {
    let file = program(pid)?;
    let name = std::path::Path::new(&file).file_stem()?.to_string_lossy().into_owned();
    Some(version_text(&file).filter(|d| !d.trim().is_empty()).unwrap_or(name))
}

fn version_text(file: &str) -> Option<String> {
    let file = wide(file);
    // SAFETY: every pointer VerQueryValueW returns lies in `data`, which lives to the end
    unsafe {
        let size = GetFileVersionInfoSizeW(file.as_ptr(), std::ptr::null_mut());
        let mut data = vec![0u8; size as usize];
        if size == 0 || GetFileVersionInfoW(file.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
        let key = wide(r"\VarFileInfo\Translation");
        if VerQueryValueW(data.as_ptr().cast(), key.as_ptr(), &mut p, &mut n) == 0 || n < 4 {
            return None;
        }
        let lang = p.cast::<u16>();
        let key = wide(&format!(r"\StringFileInfo\{:04x}{:04x}\FileDescription", lang.read_unaligned(), lang.add(1).read_unaligned()));
        if VerQueryValueW(data.as_ptr().cast(), key.as_ptr(), &mut p, &mut n) == 0 || n == 0 {
            return None;
        }
        let text: Vec<u16> = (0..n as usize).map(|i| p.cast::<u16>().add(i).read_unaligned()).take_while(|c| *c != 0).collect();
        Some(String::from_utf16_lossy(&text))
    }
}

/// FPS of a process from the shared memory of RivaTuner Statistics Server ("RTSSSharedMemoryV2").
pub fn fps(pid: u32) -> Option<u32> {
    let name = wide("RTSSSharedMemoryV2");
    // SAFETY: reads stay inside the mapped region, whose size VirtualQuery reports
    unsafe {
        let h = OpenFileMappingW(FILE_MAP_READ, 0, name.as_ptr());
        if h.is_null() {
            return None;
        }
        let view = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0);
        let base = view.Value.cast::<u8>().cast_const();
        let mut result = None;
        if !base.is_null() {
            let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            VirtualQuery(base.cast(), &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>());
            let size = info.RegionSize;
            let read = |at: usize| (at + 4 <= size).then(|| base.add(at).cast::<u32>().read_unaligned());
            result = rtss(&read, pid, GetTickCount());
            UnmapViewOfFile(view);
        }
        CloseHandle(h);
        result
    }
}

/// Header: signature, version, size / offset / number of the application entries.
/// Entry: process id, name (260 bytes), flags, then start and end (ms) and frames of the last period.
fn rtss(read: &dyn Fn(usize) -> Option<u32>, pid: u32, now: u32) -> Option<u32> {
    const SIGNATURE: u32 = 0x5254_5353; // 'RTSS'
    if read(0)? != SIGNATURE || read(4)? < 0x0002_0000 {
        return None;
    }
    let (entry, offset, count) = (read(8)? as usize, read(12)? as usize, read(16)? as usize);
    for i in 0..count.min(1024) {
        let e = offset.checked_add(entry.checked_mul(i)?)?;
        if read(e)? != pid || pid == 0 {
            continue;
        }
        let (start, end, frames) = (read(e + 268)?, read(e + 272)?, read(e + 276)?);
        let ms = end.wrapping_sub(start);
        if ms == 0 || ms > 60_000 || now.wrapping_sub(end) > 3_000 {
            return None;
        }
        return Some((u64::from(frames) * 1000 / u64::from(ms)) as u32);
    }
    None
}

/// Only the number of notifications in the Windows notification centre, never their content.
fn notifications() -> Option<u32> {
    let db = dirs::data_local_dir()?.join(r"Microsoft\Windows\Notifications\wpndatabase.db");
    let flags = rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let c = rusqlite::Connection::open_with_flags(db, flags).ok()?;
    c.query_row("SELECT COUNT(*) FROM Notification WHERE Type = 'toast'", [], |r| r.get(0)).ok()
}

/// Opens a web address in the default browser. Anything else could start programs.
pub fn open_link(url: &str) -> bool {
    if !web_address(url) {
        return false;
    }
    let (verb, url) = (wide("open"), wide(url));
    // SAFETY: both strings end with a zero and outlive the call; 1 = normal window
    unsafe { ShellExecuteW(std::ptr::null_mut(), verb.as_ptr(), url.as_ptr(), std::ptr::null(), std::ptr::null(), 1) as usize > 32 }
}

fn web_address(url: &str) -> bool {
    let l = url.to_ascii_lowercase();
    let rest = l.strip_prefix("https://").or_else(|| l.strip_prefix("http://"));
    url.len() <= 2048
        && rest.is_some_and(|r| r.starts_with(|c: char| c.is_alphanumeric() || c == '['))
        && !url.contains(|c: char| c.is_control() || c.is_whitespace() || "\"<>\\^`{|}".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_addresses_open() {
        for ok in ["https://www.espn.com/nhl/game/_/gameId/1", "http://a.b?x=1&y=%20#z"] {
            assert!(web_address(ok), "{ok}");
        }
        for bad in ["file:///C:/x.exe", "calc.exe", "ms-settings:", "javascript:1", "https://", "https:///x", "https://a b", "https://a\"b", " https://a", "\\\\host\\x"] {
            assert!(!web_address(bad), "{bad}");
        }
    }

    #[test]
    fn reads_fps_of_the_program_in_front() {
        let mut m = vec![0u8; 64 + 2 * 300];
        let mut put = |at: usize, v: u32| m[at..at + 4].copy_from_slice(&v.to_le_bytes());
        for (at, v) in [(0, 0x5254_5353), (4, 0x0002_0014), (8, 300), (12, 64), (16, 2)] {
            put(at, v);
        }
        let e = 64 + 300; // second entry
        for (at, v) in [(0, 77), (268, 1000), (272, 2000), (276, 144)] {
            put(e + at, v);
        }
        let read = |at: usize| m.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        assert_eq!(rtss(&read, 77, 2100), Some(144));
        assert_eq!(rtss(&read, 78, 2100), None); // another program
        assert_eq!(rtss(&read, 77, 9000), None); // game stands still or is gone
    }
}
