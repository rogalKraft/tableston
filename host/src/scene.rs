//! A stand-in for a game, so that everybody can measure what Tableston costs one (load.rs): it
//! draws as fast as it can and says every second how many frames it got. It is a process of its
//! own (`Tableston.exe --scene …`), so that its load is not taken for ours. Esc or a click ends it.

use anyhow::{Context, Result};
use std::io::{BufRead, BufReader, Write};
use std::process::{Child, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{s, w, PCSTR};
use windows::Win32::Foundation::{HMODULE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{ID3DBlob, D3D_DRIVER_TYPE_UNKNOWN, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC};
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE};
use windows::Win32::UI::WindowsAndMessaging::*;

pub const ARG: &str = "--scene";
/// Milliseconds a frame should take: a quick game on a good PC, where every bit of extra work shows.
const FRAME: f64 = 2.5;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// the graphics chip is the limit, the whole screen
    Graphics,
    /// the same in a window: the desktop is put together by Windows
    Window,
    /// one thread of the processor is the limit, as in many quick games
    Processor,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Graphics => "graphics",
            Kind::Window => "window",
            Kind::Processor => "processor",
        }
    }

    fn from(name: &str) -> Option<Self> {
        [Kind::Graphics, Kind::Window, Kind::Processor].into_iter().find(|k| k.name() == name)
    }
}

/// One second: (since when it runs, frames per second, those of the slowest hundredth)
type Second = (Instant, f64, f64);

pub struct Scene {
    child: Child,
    seconds: Arc<Mutex<Vec<Second>>>,
    work: Arc<Mutex<Option<u32>>>,
}

impl Scene {
    /// `work`: how much there is to do per frame, from an earlier `work()`; None: find out.
    pub fn start(kind: Kind, work: Option<u32>) -> Result<Self> {
        let exe = std::env::current_exe()?;
        let mut child = crate::process::command(&exe.to_string_lossy())
            .args([ARG, kind.name(), &work.unwrap_or(0).to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("the test scene does not start")?;
        crate::process::bind_to_us(&child);
        let out = child.stdout.take().context("stdout")?;
        let (seconds, found) = (Arc::new(Mutex::new(Vec::new())), Arc::new(Mutex::new(None)));
        let (s, f) = (seconds.clone(), found.clone());
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(std::result::Result::ok) {
                match parse(&line) {
                    Some(Said::Work(n)) => *f.lock().unwrap_or_else(|e| e.into_inner()) = Some(n),
                    Some(Said::Second(fps, low)) => s.lock().unwrap_or_else(|e| e.into_inner()).push((Instant::now(), fps, low)),
                    None => {}
                }
            }
        });
        Ok(Scene { child, seconds, work: found })
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn runs(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn work(&self) -> Option<u32> {
        *self.work.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Frames per second and those of the slowest hundredth, on average over whole seconds since `t`.
    pub fn since(&self, t: Instant) -> Option<(f64, f64)> {
        let g = self.seconds.lock().unwrap_or_else(|e| e.into_inner());
        let v: Vec<_> = g.iter().filter(|x| x.0 >= t + Duration::from_secs(1)).collect();
        let n = v.len() as f64;
        (n > 0.0).then(|| (v.iter().map(|x| x.1).sum::<f64>() / n, v.iter().map(|x| x.2).sum::<f64>() / n))
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Debug, PartialEq)]
enum Said {
    Work(u32),
    Second(f64, f64),
}

fn parse(line: &str) -> Option<Said> {
    let mut it = line.split_whitespace();
    match it.next()? {
        "work" => Some(Said::Work(it.next()?.parse().ok()?)),
        "fps" => Some(Said::Second(it.next()?.parse().ok()?, it.next()?.parse().ok()?)),
        _ => None,
    }
}

/// Frames per second and those of the slowest hundredth, from milliseconds per frame.
fn summary(mut ms: Vec<f64>) -> Option<(f64, f64)> {
    let sum: f64 = ms.iter().sum();
    if sum <= 0.0 {
        return None;
    }
    ms.sort_by(|a, b| b.total_cmp(a));
    let slow = &ms[..(ms.len() / 100).max(1)];
    Some((ms.len() as f64 * 1000.0 / sum, slow.len() as f64 * 1000.0 / slow.iter().sum::<f64>()))
}

/// The work that brings a frame closer to `FRAME`, from what `work` took.
fn better(work: u32, ms: f64) -> u32 {
    let f = (FRAME / ms.max(0.01)).clamp(0.1, 8.0);
    ((work as f64 * f) as u32).clamp(1, 200_000)
}

// --- the process itself ---------------------------------------------------------------------

/// `--scene <kind> <work>`
pub fn main(args: &[String]) -> i32 {
    let Some(kind) = args.first().and_then(|a| Kind::from(a)) else { return 2 };
    let work = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(0);
    match unsafe { draw(kind, work) } {
        Ok(()) => 0,
        Err(e) => {
            crate::log!("Scene: {e:#}");
            1
        }
    }
}

const SHADER: &str = "cbuffer c { float t; uint n; float2 u; }
float4 vs(uint i : SV_VertexID) : SV_Position { return float4(i == 2 ? 3 : -1, i == 1 ? 3 : -1, 0, 1); }
float4 ps(float4 p : SV_Position) : SV_Target {
  float v = p.x * 0.001 + t;
  [loop] for (uint i = 0; i < n; i++) v = sin(v * 1.7 + p.y * 0.01) + 0.3;
  return float4(0.16 + v * 0.08, 0.09 + v * 0.05, 0.06 + v * 0.02, 1);
}";

unsafe extern "system" fn window(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_CLOSE => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(h, m, w, l),
    }
}

unsafe fn draw(kind: Kind, mut work: u32) -> Result<()> {
    let inst = GetModuleHandleW(None)?;
    let class = WNDCLASSW { lpfnWndProc: Some(window), hInstance: inst.into(), lpszClassName: w!("TablestonScene"), ..Default::default() };
    RegisterClassW(&class);
    let screen = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
    let (x, y, w, h) = if kind == Kind::Window { (screen.0 / 6, screen.1 / 6, screen.0 * 2 / 3, screen.1 * 2 / 3) } else { (0, 0, screen.0, screen.1) };
    let win = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("TablestonScene"), w!("Tableston"), WS_POPUP, x, y, w, h, None, None, Some(inst.into()), None)?;
    let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
    let factory: IDXGIFactory2 = CreateDXGIFactory1()?;
    // the graphics chip a game would get: the strongest one
    let adapter: IDXGIAdapter1 = match windows::core::Interface::cast::<IDXGIFactory6>(&factory) {
        Ok(f) => f.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)?,
        Err(_) => factory.EnumAdapters1(0)?,
    };
    let (mut dev, mut ctx) = (None, None);
    D3D11CreateDevice(&adapter, D3D_DRIVER_TYPE_UNKNOWN, HMODULE::default(), D3D11_CREATE_DEVICE_FLAG(0), None, D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut ctx))?;
    let (dev, ctx): (ID3D11Device, ID3D11DeviceContext) = (dev.context("device")?, ctx.context("context")?);
    let desc = DXGI_SWAP_CHAIN_DESC1 {
        Width: w as u32,
        Height: h as u32,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
        BufferCount: 3,
        SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
        Flags: DXGI_SWAP_CHAIN_FLAG_ALLOW_TEARING.0 as u32,
        ..Default::default()
    };
    let chain = factory.CreateSwapChainForHwnd(&dev, win, &desc, None, None)?;
    let compile = |entry: PCSTR, target: PCSTR| -> Result<ID3DBlob> {
        let mut b = None;
        D3DCompile(SHADER.as_ptr().cast(), SHADER.len(), None, None, None, entry, target, 0, 0, &mut b, None)?;
        b.context("shader")
    };
    let bytes = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>().cast_const(), b.GetBufferSize());
    let (vb, pb) = (compile(s!("vs"), s!("vs_5_0"))?, compile(s!("ps"), s!("ps_5_0"))?);
    let (mut vs, mut ps, mut cb) = (None, None, None);
    dev.CreateVertexShader(bytes(&vb), None, Some(&mut vs))?;
    dev.CreatePixelShader(bytes(&pb), None, Some(&mut ps))?;
    dev.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: 16, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut cb))?;
    let cb = cb.context("buffer")?;

    let mut tries = if work == 0 { 5 } else { 0 };
    if work == 0 {
        work = 50;
    }
    let say = |t: String| -> bool { writeln!(std::io::stdout(), "{t}").and_then(|()| std::io::stdout().flush()).is_ok() };
    if tries == 0 {
        say(format!("work {work}"));
    }
    let start = Instant::now();
    let (mut last, mut since, mut ms) = (Instant::now(), Instant::now(), Vec::new());
    let mut number = 0.5f64;
    loop {
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            if m.message == WM_QUIT {
                return Ok(());
            }
            DispatchMessageW(&m);
        }
        if GetAsyncKeyState(VK_ESCAPE.0 as i32) < 0 {
            return Ok(());
        }
        let on_processor = kind == Kind::Processor;
        if on_processor {
            for _ in 0..u64::from(work) * 100 {
                number = (number * 1.7 + 0.1).sin();
            }
            std::hint::black_box(number);
        }
        let back: ID3D11Texture2D = chain.GetBuffer(0)?;
        let mut rtv = None;
        dev.CreateRenderTargetView(&back, None, Some(&mut rtv))?;
        let c = [start.elapsed().as_secs_f32().to_bits(), if on_processor { 1 } else { work }, 0, 0];
        ctx.UpdateSubresource(&cb, 0, None, c.as_ptr().cast(), 0, 0);
        ctx.RSSetViewports(Some(&[D3D11_VIEWPORT { Width: w as f32, Height: h as f32, MaxDepth: 1.0, ..Default::default() }]));
        ctx.OMSetRenderTargets(Some(&[rtv]), None);
        ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        ctx.VSSetShader(vs.as_ref().context("vs")?, None);
        ctx.PSSetShader(ps.as_ref().context("ps")?, None);
        ctx.PSSetConstantBuffers(0, Some(&[Some(cb.clone())]));
        ctx.Draw(3, 0);
        chain.Present(0, DXGI_PRESENT_ALLOW_TEARING).ok()?;
        let now = Instant::now();
        ms.push((now - last).as_secs_f64() * 1000.0);
        last = now;
        let span = if tries > 0 { 0.5 } else { 1.0 };
        if since.elapsed().as_secs_f64() >= span {
            let taken = std::mem::take(&mut ms);
            since = now;
            let Some((fps, low)) = summary(taken) else { continue };
            if tries > 0 {
                tries -= 1;
                work = better(work, 1000.0 / fps);
                if tries == 0 && !say(format!("work {work}")) {
                    return Ok(());
                }
            } else if !say(format!("fps {fps:.1} {low:.1}")) {
                return Ok(()); // nobody listens any more
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_the_scene() {
        assert_eq!(parse("work 812"), Some(Said::Work(812)));
        assert_eq!(parse("fps 401.5 210"), Some(Said::Second(401.5, 210.0)));
        assert_eq!((parse("fps x"), parse("")), (None, None));
        let mut ms = vec![2.0; 198];
        ms.extend([10.0, 10.0]);
        let (fps, low) = summary(ms).unwrap();
        assert!((fps - 200_000.0 / 416.0).abs() < 0.1 && (low - 100.0).abs() < 0.1);
        assert_eq!(summary(Vec::new()), None);
        assert_eq!((better(100, 1.25), better(100, 5.0), better(1, 900.0)), (200, 50, 1));
        assert!([Kind::Graphics, Kind::Window, Kind::Processor].iter().all(|k| Kind::from(k.name()) == Some(*k)));
    }
}
