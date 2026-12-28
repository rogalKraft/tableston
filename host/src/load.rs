//! What Tableston costs this PC (window, "Program"): processor, graphics and the frames of a
//! game: of the one that runs, with RivaTuner Statistics Server, or of our own scene (scene.rs). It is measured in a few situations, the last of them
//! with the tablet switched off, and compared. The result stays on this PC (load.json).
//!
//! It runs beside the usual session and only asks it for a situation: `wanted_picture()` for the
//! stream, `state::set_paused` for "off". `Restore` gives everything back, whatever happens.
//! Measuring with Tableston closed needs somebody outside: tools/load.ps1.

use crate::i18n::tr;
use crate::scene::{Kind, Scene};
use crate::state;
use crate::video;
use crate::win::wide;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, LRESULT, RECT, WPARAM};

const MEASURE: Duration = Duration::from_secs(12);
/// After a change: ffmpeg starts or ends, the desktop comes to rest.
const SETTLE: Duration = Duration::from_secs(5);
/// Time to go back into the game.
const TO_THE_GAME: Duration = Duration::from_secs(20);
const RECONNECT: Duration = Duration::from_secs(60);

#[derive(Default)]
struct State {
    running: bool,
    kind: &'static str,
    step: usize,
    of: usize,
    error: String,
    report: Option<Value>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
/// 0: as the tablet says, 1: send the picture in any case, 2: send none.
static PICTURE: AtomicU8 = AtomicU8::new(0);
static STREAM: Mutex<Option<video::StreamParams>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut g = STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    f(g.get_or_insert_with(State::default))
}

/// For the window.
pub fn state() -> Value {
    with(|s| json!({ "running": s.running, "kind": s.kind, "step": s.step, "of": s.of, "error": s.error, "report": s.report }))
}

pub fn running() -> bool {
    with(|s| s.running)
}

/// Does the measurement want the picture sent (true) or not (false)?
pub fn wanted_picture() -> Option<bool> {
    match PICTURE.load(Ordering::SeqCst) {
        1 => Some(true),
        2 => Some(false),
        _ => None,
    }
}

/// How the usual picture is sent, for the report.
pub fn stream_is(p: &video::StreamParams) {
    if let Ok(mut g) = STREAM.lock() {
        *g = Some(p.clone());
    }
}

fn stream() -> Option<video::StreamParams> {
    STREAM.lock().ok().and_then(|g| g.clone())
}

fn describe(p: &video::StreamParams) -> String {
    format!("{} by {}, {}x{} @ {}", p.codec.name(), crate::bench::encoder_name(p.encoder), p.width, p.height, p.fps)
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Situation {
    AsIs,
    Still,
    Moving,
    NoPicture,
    /// besides, the screen of the PC is captured, as when the tablet shows a copy of it
    Copy,
    Off,
    Again,
}

impl Situation {
    fn name(self) -> &'static str {
        match self {
            Situation::AsIs => "as-is",
            Situation::Still => "still",
            Situation::Moving => "moving",
            Situation::NoPicture => "no-picture",
            Situation::Copy => "copy",
            Situation::Off => "off",
            Situation::Again => "again",
        }
    }
}

/// `own_screen`: the tablet is a monitor of its own; on a copy of the PC screen the moving
/// window would cover that one.
fn plan(game: bool, monitor: bool, own_screen: bool) -> Vec<Situation> {
    use Situation::*;
    match (game, monitor) {
        (true, true) => vec![AsIs, NoPicture, Off, Again],
        (true, false) => vec![AsIs, Off, Again],
        (false, true) if own_screen => vec![Still, Moving, NoPicture, Off],
        (false, true) => vec![Still, NoPicture, Off],
        (false, false) => vec![AsIs, Off],
    }
}

/// With our own scene. Off comes in between, so that a PC that gets slower with the heat shows it.
fn scene_plan(monitor: bool, own_screen: bool) -> Vec<(Kind, Situation)> {
    use Situation::*;
    if !monitor {
        return vec![(Kind::Graphics, AsIs), (Kind::Processor, AsIs), (Kind::Processor, Off), (Kind::Graphics, Off), (Kind::Graphics, Again)];
    }
    // a copy already captures the screen the scene is on
    let busy = if own_screen { Moving } else { Still };
    let mut v = vec![(Kind::Graphics, Still)];
    if own_screen {
        v.extend([(Kind::Graphics, Moving), (Kind::Graphics, Copy)]);
    }
    v.extend([(Kind::Window, busy), (Kind::Processor, busy), (Kind::Processor, Off), (Kind::Window, Off), (Kind::Graphics, Off), (Kind::Graphics, Again)]);
    v
}

/// The buttons: "plain", "game" or "scene".
pub fn request(kind: &str) -> Result<()> {
    let kind = ["plain", "game", "scene"].into_iter().find(|k| *k == kind).context("plain, game or scene")?;
    if crate::bench::running() {
        bail!("{}", tr("Es läuft schon ein Test.", "Another test is running."));
    }
    if crate::session::active_serial().is_none() {
        bail!("{}", tr("Erst das Tablet verbinden.", "Connect the tablet first."));
    }
    let new = with(|s| {
        let new = !s.running;
        if new {
            *s = State { running: true, kind, ..State::default() };
        }
        new
    });
    if new {
        std::thread::spawn(move || {
            let r = {
                let _restore = Restore;
                if kind == "scene" { run_scene() } else { run(kind == "game") }
            };
            with(|s| {
                s.running = false;
                match r {
                    Ok(v) => {
                        let _ = std::fs::write(crate::config::data_dir().join("load.json"), format!("{v:#}"));
                        s.report = Some(v);
                    }
                    Err(e) => s.error = format!("{e:#}"),
                }
            });
            crate::log!("Load: finished");
        });
    }
    Ok(())
}

struct Restore;
impl Drop for Restore {
    fn drop(&mut self) {
        PICTURE.store(0, Ordering::SeqCst);
        state::set_paused(false);
    }
}

/// The tablet monitor, and whether it is one of its own (not a copy of the PC screen).
fn monitor(cfg: &crate::config::Config) -> (Option<crate::display::VirtualDisplay>, bool) {
    let vd = crate::display::find_virtual_display(&cfg.display_match).filter(|_| cfg.monitor);
    let own_screen = vd.as_ref().is_some_and(|d| !crate::display::mirrored(d));
    (vd, own_screen)
}

/// Brings a situation about; the window ends with what is returned.
fn arrange(what: Situation, vd: Option<&crate::display::VirtualDisplay>) -> Result<Option<Movement>> {
    let off = what == Situation::Off;
    PICTURE.store(
        match what {
            Situation::Still | Situation::Moving => 1,
            Situation::NoPicture => 2,
            _ => 0,
        },
        Ordering::SeqCst,
    );
    state::set_paused(off);
    if !off {
        connected()?;
    }
    Ok(vd.filter(|_| what == Situation::Moving).and_then(crate::display::current_placement).map(Movement::open))
}

fn still_there(what: Situation) -> Result<()> {
    if what != Situation::Off && crate::session::active_serial().is_none() {
        bail!("{}", tr("Die Verbindung zum Tablet ist abgebrochen.", "The connection to the tablet broke off."));
    }
    Ok(())
}

fn report(cfg: &crate::config::Config, kind: &str, copy: bool, runs: Vec<Value>) -> Value {
    let pc = crate::pcinfo::read(cfg);
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "windows": crate::bench::windows_build(),
        "kind": kind,
        "pc": { "cpu": pc.cpu, "cores": pc.cores, "threads": pc.threads, "ram": pc.ram_gb, "gpus": pc.gpus },
        "stream": stream().map(|p| describe(&p)).unwrap_or_default(),
        "copy": copy,
        "runs": runs,
    })
}

fn run_scene() -> Result<Value> {
    let cfg = crate::config::current();
    let (vd, own_screen) = monitor(&cfg);
    let list = scene_plan(vd.is_some(), own_screen);
    with(|s| s.of = list.len());
    let mut scene: Option<(Kind, Scene)> = None;
    // the same work in every situation
    let mut work: HashMap<&str, u32> = HashMap::new();
    let mut runs = Vec::new();
    for (i, &(kind, what)) in list.iter().enumerate() {
        with(|s| s.step = i + 1);
        let window = arrange(what, vd.as_ref())?;
        if scene.as_ref().is_none_or(|s| s.0 != kind) {
            drop(scene.take());
            scene = Some((kind, Scene::start(kind, work.get(kind.name()).copied())?));
        }
        let (_, s) = scene.as_mut().context("scene")?;
        let copy = if what == Situation::Copy { stream().and_then(|p| Capture::start(&cfg, &p)) } else { None };
        wait(SETTLE)?;
        if what == Situation::Copy && copy.is_none() {
            continue;
        }
        let started = Instant::now();
        let mut v = measure(window.as_ref(), Some(s.pid()))?;
        still_there(what)?;
        if !s.runs() {
            bail!("{}", tr("Die Testszene wurde beendet.", "The test scene was ended."));
        }
        if let Some(n) = s.work() {
            work.insert(kind.name(), n);
        }
        if let Some((fps, low)) = s.since(started) {
            (v["fps"], v["low"]) = (json!(fps.round()), json!(low.round()));
        }
        (v["situation"], v["scene"]) = (what.name().into(), kind.name().into());
        crate::log!("Load: {v}");
        runs.push(v);
    }
    Ok(report(&cfg, "scene", vd.is_some() && !own_screen, runs))
}

/// Captures and encodes the main screen like the tablet picture; the result is thrown away.
struct Capture(std::process::Child);

impl Capture {
    fn start(cfg: &crate::config::Config, now: &video::StreamParams) -> Option<Self> {
        use windows_sys::Win32::Foundation::POINT;
        use windows_sys::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
        let mut p = now.clone();
        p.hmonitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) } as u64;
        p.pixel_exact = false;
        p.native = false;
        let mut cmd = crate::process::command(&cfg.ffmpeg_exe);
        cmd.args(video::ffmpeg_args(cfg, &p)).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
        let mut child = crate::process::spawn_stream(&mut cmd, cfg.stream_priority).ok()?;
        let mut out = child.stdout.take()?;
        std::thread::spawn(move || std::io::copy(&mut out, &mut std::io::sink()));
        Some(Capture(child))
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn run(game: bool) -> Result<Value> {
    let cfg = crate::config::current();
    let (vd, own_screen) = monitor(&cfg);
    let list = plan(game, vd.is_some(), own_screen);
    with(|s| s.of = list.len());
    if game {
        wait(TO_THE_GAME)?;
    }
    let mut runs = Vec::new();
    for (i, &what) in list.iter().enumerate() {
        with(|s| s.step = i + 1);
        let window = arrange(what, vd.as_ref())?;
        if game {
            beeps(i + 1);
        }
        wait(SETTLE)?;
        let mut v = measure(window.as_ref(), None)?;
        still_there(what)?;
        v["situation"] = what.name().into();
        crate::log!("Load: {v}");
        runs.push(v);
    }
    if game {
        beeps(1);
    }
    Ok(report(&cfg, if game { "game" } else { "plain" }, vd.is_some() && !own_screen, runs))
}

fn go_on() -> Result<()> {
    if state::shutdown() {
        bail!("Tableston ends");
    }
    Ok(())
}

fn wait(d: Duration) -> Result<()> {
    let start = Instant::now();
    while start.elapsed() < d {
        go_on()?;
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

fn connected() -> Result<()> {
    let start = Instant::now();
    let mut waited = false;
    while crate::session::active_serial().is_none() {
        go_on()?;
        if start.elapsed() > RECONNECT {
            bail!("{}", tr("Die Verbindung zum Tablet ist abgebrochen.", "The connection to the tablet broke off."));
        }
        waited = true;
        std::thread::sleep(Duration::from_millis(200));
    }
    // a new connection sets up monitor and sound first
    if waited { wait(SETTLE) } else { Ok(()) }
}

/// Says in the game which step begins.
fn beeps(n: usize) {
    for _ in 0..n {
        unsafe { windows_sys::Win32::System::Diagnostics::Debug::Beep(880, 120) };
        std::thread::sleep(Duration::from_millis(90));
    }
}

// --- measuring ------------------------------------------------------------------------------

struct Process {
    pid: u32,
    parent: u32,
    name: String,
    /// processor time so far, 100 ns
    time: u64,
    mb: u64,
}

fn ticks(f: &FILETIME) -> u64 {
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}

fn processes() -> Vec<Process> {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
    };
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
    let mut out = Vec::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snap, &mut e) != 0;
        while more {
            let mut p = Process { pid: e.th32ProcessID, parent: e.th32ParentProcessID, name: crate::win::from_wide(&e.szExeFile), time: 0, mb: 0 };
            let h = if p.pid == 0 { std::ptr::null_mut() } else { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, p.pid) };
            if !h.is_null() {
                let mut t: [FILETIME; 4] = std::mem::zeroed();
                let [a, b, kernel, user] = &mut t;
                if GetProcessTimes(h, a, b, kernel, user) != 0 {
                    p.time = ticks(kernel) + ticks(user);
                }
                let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
                m.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
                if K32GetProcessMemoryInfo(h, &mut m, m.cb) != 0 {
                    p.mb = m.PagefileUsage as u64 >> 20;
                }
                CloseHandle(h);
                out.push(p);
            }
            more = Process32NextW(snap, &mut e) != 0;
        }
        CloseHandle(snap);
    }
    out
}

/// This program and everything it has started, directly or not. Window and dictation were started
/// by a process that has ended since, so they are known by their names.
fn family(all: &[Process], root: u32) -> HashSet<u32> {
    let named = |p: &Process| p.name.to_ascii_lowercase().starts_with("tableston") || p.name.eq_ignore_ascii_case("hex.exe");
    let mut ids: HashSet<u32> = all.iter().filter(|p| named(p)).map(|p| p.pid).chain([root]).collect();
    loop {
        let n = ids.len();
        for p in all {
            if p.pid != 0 && ids.contains(&p.parent) {
                ids.insert(p.pid);
            }
        }
        if ids.len() == n {
            return ids;
        }
    }
}

fn round(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// `scene`: a process of ours that plays a game.
fn measure(window: Option<&Movement>, scene: Option<u32>) -> Result<Value> {
    let mut gpu = Gpu::open();
    let list = || processes().into_iter().filter(|p| Some(p.pid) != scene).collect::<Vec<_>>();
    let before = list();
    let (cpu, totals, start) = (crate::bench::cpu_times(), video::tablet_totals(), Instant::now());
    let window_before = window.map_or(0, Movement::time);
    video::take_round_trips();
    let mut ours = family(&before, std::process::id());
    let (mut encode, mut ours3d, mut all3d) = (Vec::new(), Vec::new(), Vec::new());
    let mut fps = Vec::new();
    while start.elapsed() < MEASURE {
        wait(Duration::from_secs(1))?;
        if let Some(g) = gpu.as_mut().and_then(Gpu::read) {
            let sum = |f: &dyn Fn(u32, &str) -> bool| g.iter().filter(|(pid, kind, _)| f(*pid, kind)).map(|x| x.2).sum::<f64>();
            encode.push(sum(&|pid, k| ours.contains(&pid) && k.contains("Encode")));
            ours3d.push(sum(&|pid, k| ours.contains(&pid) && k == "3D"));
            all3d.push(sum(&|_, k| k == "3D"));
        }
        fps.extend(game_fps());
    }
    let secs = start.elapsed().as_secs_f64();
    let cpu = crate::bench::load(cpu, crate::bench::cpu_times());
    let after = list();
    ours.extend(family(&after, std::process::id()));
    let old: HashMap<u32, u64> = before.iter().map(|p| (p.pid, p.time)).collect();
    // percent of one core, comparable between PCs with few and with many
    let share = |t: u64| t as f64 / 1e7 / secs * 100.0;
    let used = |p: &Process| p.time.saturating_sub(old.get(&p.pid).copied().unwrap_or(0));
    let mut mine: u64 = after.iter().filter(|p| ours.contains(&p.pid)).map(&used).sum();
    // painting the movement is not what Tableston usually does
    mine = mine.saturating_sub(window.map_or(0, Movement::time).saturating_sub(window_before));
    let mut others: HashMap<&str, u64> = HashMap::new();
    for p in after.iter().filter(|p| !ours.contains(&p.pid)) {
        *others.entry(p.name.strip_suffix(".exe").unwrap_or(&p.name)).or_default() += used(p);
    }
    let mut others: Vec<_> = others.into_iter().map(|(n, t)| (n, share(t))).filter(|x| x.1 >= 2.0).collect();
    others.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mean = |v: &[f64]| (!v.is_empty()).then(|| round(v.iter().sum::<f64>() / v.len() as f64) + 0.0) /* no -0 */;
    let trips = video::take_round_trips();
    let frames = match (totals, video::tablet_totals()) {
        (Some(a), Some(b)) if b.at > a.at && b.shown >= a.shown => Some(round((b.shown - a.shown) as f64 / secs)),
        _ => None,
    };
    Ok(json!({
        "pc": cpu,
        "ours": round(share(mine)),
        "mb": after.iter().filter(|p| ours.contains(&p.pid)).map(|p| p.mb).sum::<u64>(),
        "encode": mean(&encode),
        "gpu": mean(&ours3d),
        "gpu_all": mean(&all3d),
        "frames": frames,
        "round_trip_ms": mean(&trips.iter().map(|t| *t as f64 / 1000.0).collect::<Vec<_>>()),
        "fps": mean(&fps).map(f64::round),
        "others": others.iter().take(5).map(|(n, c)| json!({ "name": n, "cpu": c.round() })).collect::<Vec<_>>(),
    }))
}

/// The counters behind the graphics page of the task manager.
struct Gpu(isize, isize);

impl Gpu {
    fn open() -> Option<Self> {
        use windows_sys::Win32::System::Performance::{PdhAddEnglishCounterW, PdhCollectQueryData, PdhOpenQueryW};
        unsafe {
            let mut g = Gpu(0, 0);
            if PdhOpenQueryW(std::ptr::null(), 0, &mut g.0) != 0 {
                std::mem::forget(g);
                return None;
            }
            // missing on old drivers
            if PdhAddEnglishCounterW(g.0, wide(r"\GPU Engine(*)\Utilization Percentage").as_ptr(), 0, &mut g.1) != 0 {
                return None;
            }
            PdhCollectQueryData(g.0);
            Some(g)
        }
    }

    /// Process, engine, percent since the last call.
    fn read(&mut self) -> Option<Vec<(u32, String, f64)>> {
        use windows_sys::Win32::System::Performance::{PdhCollectQueryData, PdhGetFormattedCounterArrayW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE};
        unsafe {
            if PdhCollectQueryData(self.0) != 0 {
                return None;
            }
            let (mut bytes, mut n) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(self.1, PDH_FMT_DOUBLE, &mut bytes, &mut n, std::ptr::null_mut());
            if bytes == 0 {
                return None;
            }
            // u64: aligned for the entries, the names lie behind them
            let mut buf = vec![0u64; bytes as usize / 8 + 1];
            let items = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(self.1, PDH_FMT_DOUBLE, &mut bytes, &mut n, items) != 0 {
                return None;
            }
            let mut out = Vec::new();
            for i in std::slice::from_raw_parts(items, n as usize) {
                let v = i.FmtValue.Anonymous.doubleValue;
                if i.FmtValue.CStatus > 1 || v <= 0.0 {
                    continue;
                }
                let len = (0..512).take_while(|k| *i.szName.add(*k) != 0).count();
                if let Some((pid, kind)) = engine(&String::from_utf16_lossy(std::slice::from_raw_parts(i.szName, len))) {
                    out.push((pid, kind, v));
                }
            }
            Some(out)
        }
    }
}

impl Drop for Gpu {
    fn drop(&mut self) {
        unsafe { windows_sys::Win32::System::Performance::PdhCloseQuery(self.0) };
    }
}

/// "pid_1234_luid_0x0_0x1_phys_0_eng_3_engtype_VideoEncode"
fn engine(name: &str) -> Option<(u32, String)> {
    let pid = name.strip_prefix("pid_")?.split('_').next()?.parse().ok()?;
    Some((pid, name.split_once("engtype_")?.1.to_string()))
}

/// Frames per second of the busiest game RivaTuner Statistics Server (MSI Afterburner) watches.
fn game_fps() -> Option<f64> {
    use windows_sys::Win32::System::Memory::{MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, VirtualQuery, FILE_MAP_READ, MEMORY_BASIC_INFORMATION};
    // SAFETY: reads stay inside the mapped region, whose size VirtualQuery reports
    unsafe {
        let h = OpenFileMappingW(FILE_MAP_READ, 0, wide("RTSSSharedMemoryV2").as_ptr());
        if h.is_null() {
            return None;
        }
        let view = MapViewOfFile(h, FILE_MAP_READ, 0, 0, 0);
        let base = view.Value.cast::<u8>().cast_const();
        let mut best = None;
        if !base.is_null() {
            let mut info: MEMORY_BASIC_INFORMATION = std::mem::zeroed();
            VirtualQuery(base.cast(), &mut info, std::mem::size_of::<MEMORY_BASIC_INFORMATION>());
            let size = info.RegionSize;
            let read = |at: usize| (at + 4 <= size).then(|| base.add(at).cast::<u32>().read_unaligned());
            best = rtss(&read, windows_sys::Win32::System::SystemInformation::GetTickCount());
            UnmapViewOfFile(view);
        }
        CloseHandle(h);
        best
    }
}

/// Layout as in bridge/src/facts.rs: header with size, offset and number of the entries; entry with
/// process id, then at 268 start and end (ms) and frames of the last period.
fn rtss(read: &dyn Fn(usize) -> Option<u32>, now: u32) -> Option<f64> {
    if read(0)? != 0x5254_5353 || read(4)? < 0x0002_0000 {
        return None;
    }
    let (entry, offset, count) = (read(8)? as usize, read(12)? as usize, read(16)? as usize);
    let mut best: Option<f64> = None;
    for i in 0..count.min(1024) {
        let e = offset.checked_add(entry.checked_mul(i)?)?;
        if read(e)? == 0 {
            continue;
        }
        let (start, end, frames) = (read(e + 268)?, read(e + 272)?, read(e + 276)?);
        let ms = end.wrapping_sub(start);
        if ms == 0 || ms > 60_000 || now.wrapping_sub(end) > 3_000 {
            continue;
        }
        let f = f64::from(frames) * 1000.0 / f64::from(ms);
        if best.is_none_or(|b| f > b) {
            best = Some(f);
        }
    }
    best
}

// --- a window full of movement on the tablet ------------------------------------------------

/// Processor time of the thread that paints, 100 ns.
static PAINTING: AtomicU64 = AtomicU64::new(0);

struct Movement(Arc<AtomicUsize>);

impl Movement {
    fn time(&self) -> u64 {
        PAINTING.load(Ordering::Relaxed)
    }

    fn open(at: crate::display::Placement) -> Self {
        use windows_sys::Win32::Foundation::HWND;
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DispatchMessageW, GetMessageW, RegisterClassW, SetTimer, ShowWindow, MSG, SW_SHOWNOACTIVATE, WNDCLASSW,
            WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        };
        PAINTING.store(0, Ordering::Relaxed);
        let hwnd = Arc::new(AtomicUsize::new(0));
        let place = hwnd.clone();
        std::thread::spawn(move || unsafe {
            let class = wide("TablestonLoad");
            let none: HWND = std::ptr::null_mut();
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(movement);
            wc.hInstance = GetModuleHandleW(std::ptr::null());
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
                none,
                std::ptr::null_mut(),
                wc.hInstance,
                std::ptr::null(),
            );
            if h.is_null() {
                return;
            }
            place.store(h as usize, Ordering::SeqCst);
            ShowWindow(h, SW_SHOWNOACTIVATE);
            SetTimer(h, 1, 10, None);
            let mut m: MSG = std::mem::zeroed();
            while GetMessageW(&mut m, std::ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&m);
            }
        });
        Movement(hwnd)
    }
}

impl Drop for Movement {
    fn drop(&mut self) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
        let h = self.0.load(Ordering::SeqCst);
        if h != 0 {
            unsafe { PostMessageW(h as HWND, WM_CLOSE, 0, 0) };
        }
    }
}

/// Lines of text that slide at different speeds; calm colours, nothing flashes.
unsafe extern "system" fn movement(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    use windows_sys::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateSolidBrush, DeleteDC, DeleteObject, EndPaint, FillRect,
        InvalidateRect, SelectObject, SetBkMode, SetTextColor, TextOutW, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
    };
    use windows_sys::Win32::System::Threading::{GetCurrentThread, GetThreadTimes};
    use windows_sys::Win32::UI::WindowsAndMessaging::{DefWindowProcW, GetClientRect, PostQuitMessage, WM_DESTROY, WM_PAINT, WM_TIMER};
    match msg {
        WM_TIMER => {
            InvalidateRect(hwnd, std::ptr::null(), 0);
            0
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(hwnd, &mut ps);
            let mut all: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut all);
            let mem = CreateCompatibleDC(dc);
            let bitmap = CreateCompatibleBitmap(dc, all.right, all.bottom);
            let old = SelectObject(mem, bitmap);
            let brush = CreateSolidBrush(0x000D_121D);
            FillRect(mem, &all, brush);
            DeleteObject(brush);
            SetBkMode(mem, TRANSPARENT as _);
            SetTextColor(mem, 0x0093_ABC9);
            let text: Vec<u16> = "Tableston  ".repeat(60).encode_utf16().collect();
            let t = video::clock_ns() / 1_000_000;
            for row in 0..all.bottom / 24 {
                let speed = 60 + (row as u64 % 5) * 40; // pixels per second
                let x = -((t * speed / 1000 % 600) as i32);
                TextOutW(mem, x, row * 24, text.as_ptr(), text.len() as i32);
            }
            BitBlt(dc, 0, 0, all.right, all.bottom, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bitmap);
            DeleteDC(mem);
            EndPaint(hwnd, &ps);
            let mut f: [FILETIME; 4] = std::mem::zeroed();
            let [a, b, kernel, user] = &mut f;
            if GetThreadTimes(GetCurrentThread(), a, b, kernel, user) != 0 {
                PAINTING.store(ticks(kernel) + ticks(user), Ordering::Relaxed);
            }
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
    fn situations() {
        use Situation::*;
        assert_eq!(plan(false, true, true), [Still, Moving, NoPicture, Off]);
        assert!(!plan(false, true, false).contains(&Moving), "would cover the screen of the PC");
        assert_eq!(plan(true, true, true), [AsIs, NoPicture, Off, Again]);
        for g in [true, false] {
            for m in [true, false] {
                assert!(plan(g, m, m).contains(&Off));
            }
        }
    }

    #[test]
    fn the_scene_always_has_something_to_compare_with() {
        for (m, o) in [(true, true), (true, false), (false, false)] {
            let l = scene_plan(m, o);
            for (kind, _) in &l {
                assert!(l.contains(&(*kind, Situation::Off)), "{kind:?}");
            }
            assert!(o || !l.iter().any(|x| matches!(x.1, Situation::Moving | Situation::Copy)));
        }
    }

    #[test]
    fn who_belongs_to_us() {
        let p = |pid, parent| Process { pid, parent, name: String::new(), time: 0, mb: 0 };
        let all = [p(9, 5), p(1, 0), p(5, 3), p(3, 1), p(7, 1)];
        assert_eq!(family(&all, 3), HashSet::from([3, 5, 9]));
        let window = Process { name: "tableston-window.exe".into(), ..p(20, 999) };
        assert_eq!(family(&[window, p(21, 20), p(7, 1)], 3), HashSet::from([3, 20, 21]));
    }

    #[test]
    fn names_of_engines() {
        assert_eq!(engine("pid_1234_luid_0x0_0x1_phys_0_eng_3_engtype_VideoEncode"), Some((1234, "VideoEncode".into())));
        assert_eq!(engine("_Total"), None);
    }

    #[test]
    fn frames_of_the_game() {
        let mut m = vec![0u32; 200];
        (m[0], m[1], m[2], m[3], m[4]) = (0x5254_5353, 0x0002_0000, 280, 20, 2);
        for (i, frames, end) in [(0, 60, 9_000), (1, 300, 9_500)] {
            let e = (20 + 280 * i) / 4;
            (m[e], m[e + 67], m[e + 68], m[e + 69]) = (7, end - 1000, end, frames);
        }
        let read = |at: usize| m.get(at / 4).copied();
        assert_eq!(rtss(&read, 10_000), Some(300.0));
        assert_eq!(rtss(&read, 12_100), Some(300.0));
        assert_eq!(rtss(&read, 20_000), None, "old numbers");
    }

    #[test]
    fn this_pc_can_be_measured() {
        let all = processes();
        let me = all.iter().find(|p| p.pid == std::process::id()).unwrap();
        assert!(me.mb > 0 && all.len() > 5);
    }

    /// `cargo test measures -- --ignored --nocapture`: takes 12 seconds
    #[test]
    #[ignore]
    fn measures() {
        println!("{:#}", measure(None, None).unwrap());
    }
}
