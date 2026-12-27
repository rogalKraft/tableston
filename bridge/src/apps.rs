//! The programs of this PC for the block "All apps". PhoneBox only knows them on macOS and Linux;
//! on Windows we answer its question ourselves: Device.kt hands /agent/api/apps… to host.rs.
//!
//! The list is what the Start menu shows (the folder shell:AppsFolder), so ordinary programs and
//! those from the Store alike.
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::ffi::c_void;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const SIZE: i32 = 96;
const FRESH: Duration = Duration::from_secs(300);

#[derive(Clone)]
struct App {
    /// what the tablet gets to see; without the secret nobody can guess it from a name
    id: String,
    name: String,
    /// its name in shell:AppsFolder
    path: String,
}

static LIST: Mutex<Option<(Instant, Vec<App>)>> = Mutex::new(None);

fn list(secret: &str) -> Result<Vec<App>> {
    let mut known = LIST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((at, all)) = known.as_ref() {
        if at.elapsed() < FRESH {
            return Ok(all.clone());
        }
    }
    let _com = Com::new();
    let mut all: Vec<App> = folder()?
        .into_iter()
        .filter(|(name, path)| wanted(name, path))
        .map(|(name, path)| App { id: crate::hex(&Sha256::digest(format!("{secret}\n{path}")))[..24].into(), name, path })
        .collect();
    all.sort_by_key(|a| a.name.to_lowercase());
    all.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
    *known = Some((Instant::now(), all.clone()));
    Ok(all)
}

/// The Start menu also holds manuals, links and uninstallers.
fn wanted(name: &str, path: &str) -> bool {
    let (n, p) = (name.to_lowercase(), path.to_lowercase());
    let papers = [".txt", ".url", ".chm", ".pdf", ".htm", ".html", ".rtf", ".md"];
    !n.is_empty() && !p.contains("://") && !papers.iter().any(|e| p.ends_with(e)) && !["uninstall", "удалить", "деинсталл"].iter().any(|w| n.contains(w))
}

/// Answers PhoneBox' three questions: status, kind, body.
pub fn answer(method: &str, path: &str, query: &str, secret: &str) -> Result<(&'static str, &'static str, Vec<u8>)> {
    let id = query.split('&').find_map(|p| p.strip_prefix("id=")).unwrap_or("");
    let find = || list(secret)?.into_iter().find(|a| a.id == id).context("no such program");
    let json = |status, v: Value| Ok((status, "application/json", v.to_string().into_bytes()));
    match (method, path) {
        ("GET", "/apps") => {
            let all: Vec<Value> = list(secret)?.iter().map(|a| json!({ "id": a.id, "name": a.name })).collect();
            json("200 OK", json!({ "supported": true, "canOpen": true, "apps": all }))
        }
        ("GET", "/apps/icon") => Ok(("200 OK", "image/png", icon(&find()?.path)?)),
        ("POST", "/apps/open") => {
            std::process::Command::new("explorer.exe").arg(format!(r"shell:AppsFolder\{}", find()?.path)).spawn()?;
            json("200 OK", json!({ "ok": true }))
        }
        _ => json("404 Not Found", json!({ "error": "no such request" })),
    }
}

// --- The shell of Windows ------------------------------------------------------------------

type Hr = i32;
type Ptr = *mut c_void;

#[repr(C)]
struct Guid(u32, u16, u16, [u8; 8]);
const ITEM: Guid = Guid(0x43826d1e, 0xe718, 0x42ee, [0xbc, 0x55, 0xa1, 0xe2, 0x61, 0xc3, 0x7b, 0xfe]);
const ENUM: Guid = Guid(0x70629033, 0xe363, 0x4a28, [0xa5, 0x67, 0x0d, 0xb7, 0x80, 0x06, 0xe6, 0xd7]);
const IMAGES: Guid = Guid(0xbcc18b79, 0xba16, 0x442f, [0x80, 0xc4, 0x8a, 0x59, 0xc3, 0x0c, 0x46, 0x3b]);
const ENUM_ITEMS: Guid = Guid(0x94f60519, 0x2850, 0x4924, [0xaa, 0x5a, 0xd1, 0x5e, 0x84, 0x86, 0x80, 0x39]);

#[repr(C)]
#[derive(Clone, Copy)]
struct Size {
    w: i32,
    h: i32,
}

#[repr(C)]
#[derive(Default)]
struct Info {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    rest: [u32; 6],
}

#[link(name = "ole32")]
extern "system" {
    fn CoInitializeEx(reserved: Ptr, kind: u32) -> Hr;
    fn CoUninitialize();
    fn CoTaskMemFree(p: Ptr);
}
#[link(name = "shell32")]
extern "system" {
    fn SHCreateItemFromParsingName(name: *const u16, bind: Ptr, iid: *const Guid, out: *mut Ptr) -> Hr;
}
#[link(name = "gdi32")]
extern "system" {
    fn GetDIBits(dc: Ptr, bitmap: Ptr, start: u32, lines: u32, bits: Ptr, info: *mut Info, usage: u32) -> i32;
    fn DeleteObject(o: Ptr) -> i32;
}
#[link(name = "user32")]
extern "system" {
    fn GetDC(window: Ptr) -> Ptr;
    fn ReleaseDC(window: Ptr, dc: Ptr) -> i32;
}

struct Com(bool);

impl Com {
    fn new() -> Self {
        // SAFETY: undone in drop, on the same thread
        Self(unsafe { CoInitializeEx(std::ptr::null_mut(), 0) } >= 0)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: only after a successful CoInitializeEx on this thread
            unsafe { CoUninitialize() }
        }
    }
}

/// A COM object: a pointer to a table of functions, the third of which lets go of it.
struct Object(Ptr);

impl Object {
    /// SAFETY of all uses: `F` has to be the type of function number `n` of the interface.
    unsafe fn call<F: Copy>(&self, n: usize) -> F {
        let table = *(self.0 as *const *const Ptr);
        std::mem::transmute_copy::<Ptr, F>(&*table.add(n))
    }

    fn named(name: &str, iid: &Guid) -> Result<Self> {
        let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let mut p = std::ptr::null_mut();
        // SAFETY: a string that ends with zero and a place for the answer
        let hr = unsafe { SHCreateItemFromParsingName(wide.as_ptr(), std::ptr::null_mut(), iid, &mut p) };
        if hr < 0 || p.is_null() {
            bail!("{name}: {hr:#x}");
        }
        Ok(Self(p))
    }

    /// IShellItem::GetDisplayName
    fn name(&self, kind: u32) -> Option<String> {
        let mut p: *mut u16 = std::ptr::null_mut();
        // SAFETY: function 5 of IShellItem; the string ends with zero and is ours to free
        unsafe {
            let get: unsafe extern "system" fn(Ptr, u32, *mut *mut u16) -> Hr = self.call(5);
            if get(self.0, kind, &mut p) < 0 || p.is_null() {
                return None;
            }
            let len = (0..32 * 1024).take_while(|i| *p.add(*i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
            CoTaskMemFree(p.cast());
            Some(s)
        }
    }
}

impl Drop for Object {
    fn drop(&mut self) {
        // SAFETY: function 2 of every COM interface is Release
        unsafe {
            let release: unsafe extern "system" fn(Ptr) -> u32 = self.call(2);
            release(self.0);
        }
    }
}

/// Name and place of everything in the Start menu.
fn folder() -> Result<Vec<(String, String)>> {
    const SHOWN: u32 = 0;
    const PLACE: u32 = 0x8001_8001;
    let folder = Object::named("shell:AppsFolder", &ITEM)?;
    let mut p = std::ptr::null_mut();
    // SAFETY: function 3 of IShellItem is BindToHandler
    let hr = unsafe {
        let bind: unsafe extern "system" fn(Ptr, Ptr, *const Guid, *const Guid, *mut Ptr) -> Hr = folder.call(3);
        bind(folder.0, std::ptr::null_mut(), &ENUM_ITEMS, &ENUM, &mut p)
    };
    if hr < 0 || p.is_null() {
        bail!("Start menu: {hr:#x}");
    }
    let all = Object(p);
    let mut out = Vec::new();
    while out.len() < 5000 {
        let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
        // SAFETY: function 3 of IEnumShellItems is Next; one item is asked for
        let hr = unsafe {
            let next: unsafe extern "system" fn(Ptr, u32, *mut Ptr, *mut u32) -> Hr = all.call(3);
            next(all.0, 1, &mut p, &mut n)
        };
        if hr != 0 || n == 0 || p.is_null() {
            break;
        }
        let item = Object(p);
        if let (Some(name), Some(place)) = (item.name(SHOWN), item.name(PLACE)) {
            out.push((name, place));
        }
    }
    Ok(out)
}

fn icon(path: &str) -> Result<Vec<u8>> {
    const ICON_ONLY: u32 = 4;
    let _com = Com::new();
    let item = Object::named(&format!(r"shell:AppsFolder\{path}"), &IMAGES)?;
    let mut bitmap = std::ptr::null_mut();
    // SAFETY: function 3 of IShellItemImageFactory is GetImage
    let hr = unsafe {
        let get: unsafe extern "system" fn(Ptr, Size, u32, *mut Ptr) -> Hr = item.call(3);
        get(item.0, Size { w: SIZE, h: SIZE }, ICON_ONLY, &mut bitmap)
    };
    if hr < 0 || bitmap.is_null() {
        bail!("icon: {hr:#x}");
    }
    let mut px = vec![0u8; (SIZE * SIZE * 4) as usize];
    // a negative height: the first line is the upper one
    let mut info = Info { size: 40, width: SIZE, height: -SIZE, planes: 1, bits: 32, ..Default::default() };
    // SAFETY: room for all lines at 32 bits; bitmap and context are given back
    let lines = unsafe {
        let dc = GetDC(std::ptr::null_mut());
        let n = GetDIBits(dc, bitmap, 0, SIZE as u32, px.as_mut_ptr().cast(), &mut info, 0);
        ReleaseDC(std::ptr::null_mut(), dc);
        DeleteObject(bitmap);
        n
    };
    if lines != SIZE {
        bail!("icon: {lines} lines");
    }
    Ok(png(SIZE as u32, SIZE as u32, &colours(px)))
}

/// Windows: blue, green, red, already multiplied by the opacity. PNG: red, green, blue, as they are.
fn colours(mut px: Vec<u8>) -> Vec<u8> {
    // very old icons have no opacity at all
    let flat = px.chunks_exact(4).all(|p| p[3] == 0);
    for p in px.chunks_exact_mut(4) {
        let a = if flat { 255 } else { u32::from(p[3]) };
        let back = |c: u8| if a == 0 { 0 } else { (u32::from(c) * 255 / a).min(255) as u8 };
        let (b, g, r) = (back(p[0]), back(p[1]), back(p[2]));
        p.copy_from_slice(&[r, g, b, a as u8]);
    }
    px
}

/// Without compression: it only travels to the tablet once.
fn png(w: u32, h: u32, rgba: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(rgba.len() + h as usize);
    for line in rgba.chunks_exact(w as usize * 4) {
        raw.push(0);
        raw.extend(line);
    }
    let mut z = vec![0x78, 1];
    let parts = raw.chunks(0xffff).count();
    for (i, part) in raw.chunks(0xffff).enumerate() {
        z.push(u8::from(i + 1 == parts));
        z.extend((part.len() as u16).to_le_bytes());
        z.extend((!(part.len() as u16)).to_le_bytes());
        z.extend(part);
    }
    let (a, b) = raw.iter().fold((1u32, 0u32), |(a, b), x| {
        let a = (a + u32::from(*x)) % 65521;
        (a, (b + a) % 65521)
    });
    z.extend((b << 16 | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8], data: &[u8]| {
        let body = [kind, data].concat();
        out.extend((data.len() as u32).to_be_bytes());
        out.extend(&body);
        out.extend(crc(&body).to_be_bytes());
    };
    chunk(b"IHDR", &[&w.to_be_bytes()[..], &h.to_be_bytes(), &[8, 6, 0, 0, 0]].concat());
    chunk(b"IDAT", &z);
    chunk(b"IEND", b"");
    out
}

fn crc(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |c, x| (0..8).fold(c ^ u32::from(*x), |c, _| if c & 1 == 1 { c >> 1 ^ 0xedb8_8320 } else { c >> 1 }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_programs() {
        assert!(wanted("Steam", r"{6D809377-6AF0-444B-8957-A3773F02200E}\Steam\steam.exe") && wanted("Почта", "microsoft.windowslive_8wekyb3d8bbwe!App"));
        for (n, p) in [("Uninstall X", "x.exe"), ("Удалить X", "x.exe"), ("Readme", r"C:\a\readme.txt"), ("Site", "https://example.com/"), ("", "x.exe")] {
            assert!(!wanted(n, p), "{n}");
        }
    }

    #[test]
    fn pictures_are_whole() {
        assert_eq!(crc(b"IEND"), 0xae42_6082);
        assert_eq!(colours(vec![10, 20, 30, 0]), [30, 20, 10, 255]);
        assert_eq!(colours(vec![64, 0, 128, 128, 0, 0, 0, 0]), [255, 0, 127, 128, 0, 0, 0, 0]);
    }

    /// Lists and draws what this PC has: `cargo test --bin tableston-bridge the_start_menu -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_start_menu_of_this_pc() {
        let all = list("s").unwrap();
        let drawn = all.iter().filter(|a| icon(&a.path).is_ok()).count();
        println!("{} programs, {drawn} icons: {}", all.len(), all.iter().take(12).map(|a| a.name.as_str()).collect::<Vec<_>>().join(", "));
        if let Ok(to) = std::env::var("TABLESTON_ICONS") {
            for a in all.iter().take(40) {
                std::fs::write(std::path::Path::new(&to).join(format!("{}.png", a.id)), icon(&a.path).unwrap()).unwrap();
            }
        }
        assert!(all.len() > 5 && drawn * 10 > all.len() * 9);
    }
}
