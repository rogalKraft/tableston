//! `tableston-window.exe <address>`: one window with our pages. A program of its own, so that
//! nothing of it stays in memory after closing. Without WebView2 the browser shows them.
#![windows_subsystem = "windows"]

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop};
use tao::platform::windows::{IconExtWindows, WindowExtWindows};
use tao::window::{Icon, WindowBuilder};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE};
use wry::{NewWindowResponse, WebContext, WebViewBuilder};

const TITLE: &str = "Tableston";
const CLASS: &str = "TablestonWindow";
/// Background of our pages, shown until they are there
const BACK: (u8, u8, u8, u8) = (29, 18, 13, 255);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn main() {
    let url = std::env::args().nth(1).unwrap_or_default();
    if !ours(&url) {
        return;
    }
    if already_open() {
        return;
    }
    if show(&url).is_err() {
        browser(&url);
    }
}

/// Only our own pages belong into this window.
fn ours(url: &str) -> bool {
    url.starts_with("http://127.0.0.1:18766/")
}

fn already_open() -> bool {
    // SAFETY: all strings end with a zero and outlive the calls; the mutex lives as long as we do
    unsafe {
        CreateMutexW(std::ptr::null(), 0, wide(r"Local\Tableston-Window").as_ptr());
        if GetLastError() != ERROR_ALREADY_EXISTS {
            return false;
        }
        let h = FindWindowW(wide(CLASS).as_ptr(), std::ptr::null());
        if !h.is_null() {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetForegroundWindow(h);
        }
        true
    }
}

fn browser(url: &str) {
    // SAFETY: strings end with a zero and outlive the call; 1 = normal window
    unsafe {
        ShellExecuteW(std::ptr::null_mut(), wide("open").as_ptr(), wide(url).as_ptr(), std::ptr::null(), std::ptr::null(), 1);
    }
}

fn show(url: &str) -> Result<(), Box<dyn std::error::Error>> {
    use tao::platform::windows::WindowBuilderExtWindows;
    let events = EventLoop::new();
    let icon = std::env::current_exe()?.with_file_name("Tableston.ico");
    let window = WindowBuilder::new()
        .with_title(TITLE)
        .with_window_classname(CLASS)
        .with_inner_size(LogicalSize::new(1080.0, 720.0))
        .with_min_inner_size(LogicalSize::new(760.0, 560.0))
        .with_background_color(BACK)
        .with_window_icon(Icon::from_path(icon, None).ok())
        .build(&events)?;
    // title bar in the colour of the pages (Windows 11; older versions ignore it)
    const CAPTION_COLOR: u32 = 35;
    const DARK_MODE: u32 = 20;
    let h = window.hwnd() as *mut _;
    for (what, value) in [(DARK_MODE, 1u32), (CAPTION_COLOR, 0x000D_121D)] {
        // SAFETY: `value` is the four bytes the call reads
        unsafe { DwmSetWindowAttribute(h, what, (&raw const value).cast(), 4) };
    }

    let data = std::env::var_os("LOCALAPPDATA").map(|p| std::path::PathBuf::from(p).join("Tableston").join("window"));
    let mut context = WebContext::new(data);
    let view = WebViewBuilder::new_with_web_context(&mut context)
        .with_background_color(BACK)
        .with_url(url)
        // links to other places open in the browser, never in here
        .with_navigation_handler(|to| {
            let stay = ours(&to) || to == "about:blank" || to.starts_with("about:srcdoc");
            if !stay && to.starts_with("https://") {
                browser(&to);
            }
            stay
        })
        .with_new_window_req_handler(|to, _| {
            if to.starts_with("https://") || ours(&to) {
                browser(&to);
            }
            NewWindowResponse::Deny
        })
        .build(&window)?;

    events.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        let _keep = (&view, &window);
        if let Event::WindowEvent { event: WindowEvent::CloseRequested, .. } = event {
            *flow = ControlFlow::Exit;
        }
    })
}
