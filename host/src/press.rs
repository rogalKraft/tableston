//! Second half of the test (bench.rs): how long from a touch until the picture on the tablet has
//! changed. A window on the tablet monitor changes its colour with every touch. The app touches
//! it by itself, some twenty times, and watches one point of its picture (Latency.kt). So the
//! whole way is measured except the touch screen itself.

use crate::display::{self, VirtualDisplay};
use crate::win::wide;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, FillRect, InvalidateRect, UpdateWindow, PAINTSTRUCT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GetClientRect, GetMessageW, PostMessageW, PostQuitMessage, RegisterClassW,
    ShowWindow, MSG, SW_SHOWNOACTIVATE, WM_CLOSE, WM_DESTROY, WM_PAINT, WNDCLASSW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

pub const COUNT: usize = 20;
const GIVE_UP: Duration = Duration::from_secs(35);

static WANTED: AtomicBool = AtomicBool::new(false);
static RESULT: Mutex<Option<Vec<f64>>> = Mutex::new(None);
static LIGHT: AtomicBool = AtomicBool::new(false);

/// The stream asks: is there a request to send to the tablet?
pub fn take_request() -> bool {
    WANTED.swap(false, Ordering::SeqCst)
}

/// The answer of the tablet: {"ms": [..]}
pub fn on_result(p: &[u8]) {
    let ms = serde_json::from_slice::<serde_json::Value>(p)
        .ok()
        .and_then(|v| Some(v["ms"].as_array()?.iter().filter_map(serde_json::Value::as_f64).filter(|m| (0.0..5000.0).contains(m)).take(100).collect()))
        .unwrap_or_default();
    if let Ok(mut g) = RESULT.lock() {
        *g = Some(ms);
    }
}

/// Median, shortest, longest.
pub fn summary(mut ms: Vec<f64>) -> Option<(f64, f64, f64)> {
    ms.sort_by(f64::total_cmp);
    Some((*ms.get(ms.len() / 2)?, *ms.first()?, *ms.last()?))
}

/// Blocks until the tablet has answered. Empty: nothing measured.
pub fn measure(vd: &VirtualDisplay, go_on: impl Fn() -> bool) -> Vec<f64> {
    if let Ok(mut g) = RESULT.lock() {
        *g = None;
    }
    let Some(at) = display::current_placement(vd) else { return Vec::new() };
    let window = Window::open(at);
    std::thread::sleep(Duration::from_millis(700));
    WANTED.store(true, Ordering::SeqCst);
    let start = Instant::now();
    let mut out = Vec::new();
    while start.elapsed() < GIVE_UP && go_on() {
        if let Some(v) = RESULT.lock().ok().and_then(|mut g| g.take()) {
            out = v;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    WANTED.store(false, Ordering::SeqCst);
    drop(window);
    out
}

struct Window(std::sync::Arc<AtomicUsize>);

impl Window {
    fn open(at: display::Placement) -> Self {
        let hwnd = std::sync::Arc::new(AtomicUsize::new(0));
        let place = hwnd.clone();
        std::thread::spawn(move || unsafe {
            let class = wide("TablestonTest");
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(proc);
            wc.hInstance = GetModuleHandleW(null());
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            let h = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                class.as_ptr(),
                class.as_ptr(),
                WS_POPUP,
                at.x,
                at.y,
                at.width as i32,
                at.height as i32,
                null_mut(),
                null_mut(),
                wc.hInstance,
                null(),
            );
            if h.is_null() {
                return;
            }
            place.store(h as usize, Ordering::SeqCst);
            ShowWindow(h, SW_SHOWNOACTIVATE);
            let mut m: MSG = std::mem::zeroed();
            while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
                DispatchMessageW(&m);
            }
        });
        Window(hwnd)
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        let h = self.0.load(Ordering::SeqCst);
        if h != 0 {
            unsafe { PostMessageW(h as HWND, WM_CLOSE, 0, 0) };
        }
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    const WM_POINTERDOWN: u32 = 0x0246;
    const WM_POINTERUP: u32 = 0x0247;
    const WM_POINTERACTIVATE: u32 = 0x024B;
    const PA_NOACTIVATE: LRESULT = 3;
    match msg {
        WM_POINTERDOWN => {
            LIGHT.fetch_xor(true, Ordering::Relaxed);
            InvalidateRect(hwnd, null(), 0);
            UpdateWindow(hwnd);
            0
        }
        WM_POINTERUP => 0,
        WM_POINTERACTIVATE => PA_NOACTIVATE,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut all: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut all);
            // calm colours and only part of the screen: nothing may flash
            let field = RECT { left: all.right / 8, top: all.bottom / 8, right: all.right * 5 / 8, bottom: all.bottom * 5 / 8 };
            // 0x00BBGGRR; the app compares the green part
            let colour = if LIGHT.load(Ordering::Relaxed) { 0x0078_B890 } else { 0x0018_2028 };
            for (r, c) in [(all, 0x000D_121D), (field, colour)] {
                let b = CreateSolidBrush(c);
                FillRect(dc, &r, b);
                DeleteObject(b);
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_and_summary() {
        on_result(br#"{"ms":[60.5,48,91,-3,"x"]}"#);
        let v = RESULT.lock().unwrap().take().unwrap();
        assert_eq!(summary(v), Some((60.5, 48.0, 91.0)));
        on_result(b"nonsense");
        assert_eq!(RESULT.lock().unwrap().take(), Some(Vec::new()));
        assert_eq!(summary(Vec::new()), None);
    }
}
