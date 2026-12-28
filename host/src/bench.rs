//! The voluntary test (window, "Program"): how well this PC and this tablet get along. For two or
//! three minutes the tablet shows a moving test picture in every codec, size and way to encode that
//! the two can have, and the best one in every quality. Measured is
//! what the encoder could do at most, and what really arrives: frames shown, time to decode,
//! round trip, processor load. At the end stands a proposal that the user can accept. The result stays on this PC (test.json) until the user sends it.
//!
//! It runs in the thread of the session, between two streams (session.rs), so that the usual
//! picture does not disturb the measurement.

use crate::config::Config;
use crate::i18n::tr;
use crate::ladder::Step;
use crate::nal::{AnnexBSplitter, Codec};
use crate::proto::{write_frame, write_video, Hello, T_CONFIG, VF_CONFIG, VF_KEY};
use crate::session::{Disconnected, Paused, LINK};
use crate::video::{self, Encoder, StreamParams};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Read};
use std::net::TcpStream;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::RecvTimeoutError;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const HEADROOM: Duration = Duration::from_secs(3);
const LIVE: Duration = Duration::from_secs(6);
/// The start of a stream says nothing about its speed.
const WARM_UP: Duration = Duration::from_secs(2);

#[derive(Default)]
struct State {
    running: bool,
    step: usize,
    of: usize,
    error: String,
    report: Option<Value>,
}

static WANTED: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<Option<State>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&mut State) -> T) -> T {
    let mut g = STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    f(g.get_or_insert_with(State::default))
}

/// For the window.
pub fn state() -> Value {
    with(|s| json!({ "running": s.running, "step": s.step, "of": s.of, "error": s.error, "report": s.report }))
}

/// The button.
pub fn request() -> Result<()> {
    if crate::load::running() {
        bail!("{}", tr("Es läuft schon ein Test.", "Another test is running."));
    }
    if crate::session::active_serial().is_none() || !crate::config::current().monitor {
        bail!("{}", tr("Erst das Tablet als Monitor verbinden.", "Connect the tablet as a monitor first."));
    }
    with(|s| {
        if !s.running {
            *s = State { running: true, ..State::default() };
            WANTED.store(true, Ordering::SeqCst);
            crate::state::request_reconnect();
        }
    });
    Ok(())
}

pub fn running() -> bool {
    with(|s| s.running)
}

pub fn wanted() -> bool {
    WANTED.swap(false, Ordering::SeqCst)
}

/// The connection is over: a test cannot go on.
pub fn connection_ended() {
    WANTED.store(false, Ordering::SeqCst);
    with(|s| {
        if s.running {
            s.running = false;
            s.error = tr("Die Verbindung zum Tablet ist abgebrochen.", "The connection to the tablet broke off.").into();
        }
    });
}

#[derive(Clone)]
struct Case {
    codec: Codec,
    encoder: Encoder,
    decoder: String,
    width: u32,
    height: u32,
    quality: &'static str,
}

/// The choice "quality" in the window (control.rs): Mbit/s (0 = by size), constant quality.
pub fn quality(name: &str) -> Option<(u32, bool)> {
    Some(match name {
        "low" => (10, false),
        "auto" => (0, false),
        "high" => (40, false),
        "max" => (0, true),
        _ => return None,
    })
}

/// The sizes Windows offers, and the largest one the tablet decodes: when that is below its own
/// resolution, the usual picture is sent in it (session.rs) and Windows does not know it.
fn sizes(steps: &[Step], offered: &[(u32, u32)]) -> Vec<(u32, u32)> {
    let mut v = offered.to_vec();
    if let Some(top) = steps.iter().filter(|s| s.hw).map(|s| (s.width, s.height)).max_by_key(|s| s.0 as u64 * s.1 as u64) {
        if !v.contains(&top) {
            v.push(top);
        }
    }
    v.sort_by_key(|s| std::cmp::Reverse(s.0 as u64 * s.1 as u64));
    v
}

/// Every size Windows offers for the tablet, in both codecs by the graphics chip and in H.264 by
/// the processor. `steps`: what the tablet decodes in hardware.
fn cases(steps: &[Step], sizes: &[(u32, u32)], encoder: Encoder) -> Vec<Case> {
    // the smallest step that holds the size names the decoder
    let decoder = |codec: Codec, (w, h): (u32, u32)| {
        steps
            .iter()
            .filter(|s| s.hw && s.codec == codec.name() && s.width + 8 >= w && s.height + 8 >= h)
            .min_by_key(|s| s.width as u64 * s.height as u64)
            .map(|s| s.decoder.clone())
    };
    let mut v = Vec::new();
    for &(width, height) in sizes {
        for (codec, encoder) in [(Codec::Hevc, encoder), (Codec::Avc, encoder), (Codec::Avc, Encoder::Software)] {
            if codec == Codec::Hevc && encoder == Encoder::Software || v.iter().any(|c: &Case| c.codec == codec && c.encoder == encoder && c.width == width) {
                continue;
            }
            if let Some(decoder) = decoder(codec, (width, height)) {
                v.push(Case { codec, encoder, decoder, width, height, quality: "auto" });
            }
        }
    }
    v
}

/// Milliseconds from the encoder to the picture.
fn delay(v: &Value) -> f64 {
    let n = |k: &str| v[k].as_f64();
    n("round_trip_ms").unwrap_or(50.0) / 2.0 + n("decode_ms").unwrap_or(50.0) + 1000.0 / n("max_fps").unwrap_or(1.0).max(1.0)
}

fn smooth(v: &Value) -> bool {
    let n = |k: &str| v[k].as_f64().unwrap_or(0.0);
    v["error"].is_null() && n("shown_fps") >= 0.92 * n("fps")
}

/// The best run: smooth with something to spare and without wearing out the processor; then the
/// sharpest, then the quickest. If nothing is smooth, the one with the most frames.
fn best(runs: &[Value]) -> Option<usize> {
    let n = |v: &Value, k: &str| v[k].as_f64().unwrap_or(0.0);
    let by_processor = |v: &Value| v["encoder"] == encoder_name(Encoder::Software);
    let score = |v: &Value| {
        let spare = n(v, "max_fps") >= 1.15 * n(v, "fps");
        let calm = !by_processor(v) || n(v, "cpu") <= 40.0;
        // HEVC shows more detail at the same rate: worth a few milliseconds
        let quick = -delay(v) + if v["codec"] == "hevc" { 3.0 } else { 0.0 };
        if smooth(v) {
            [1.0 + spare as u8 as f64 + (spare && calm) as u8 as f64, n(v, "width"), !by_processor(v) as u8 as f64, quick]
        } else {
            [0.0, n(v, "shown_fps"), 0.0, quick]
        }
    };
    (0..runs.len())
        .filter(|i| runs[*i]["error"].is_null() && runs[*i]["shown_fps"].is_number())
        .max_by(|a, b| score(&runs[*a]).partial_cmp(&score(&runs[*b])).unwrap_or(std::cmp::Ordering::Equal))
}

/// Does the better quality cost nothing that one would notice?
fn as_good(better: &Value, base: &Value) -> bool {
    smooth(better) && delay(better) <= delay(base) + 8.0 && better["round_trip_max_ms"].as_f64().is_some_and(|m| m < 100.0)
}

/// "Use it": the proposal becomes the setting.
pub fn apply() -> Result<()> {
    let (b, tablet) = with(|s| s.report.as_ref().filter(|_| !s.running).map(|r| (r["best"].clone(), r["tablet"].clone()))).unwrap_or_default();
    let (mbps, max) = b["quality"].as_str().and_then(quality).context("no proposal")?;
    let software = b["encoder"] == encoder_name(Encoder::Software);
    let hevc = b["codec"] == "hevc";
    crate::config::update(|c| {
        use crate::video::{CodecSetting, EncoderSetting};
        // automatic prefers HEVC and still has a way out
        c.codec = if hevc { CodecSetting::Auto } else { CodecSetting::Avc };
        if software {
            c.encoder = EncoderSetting::Software;
        } else if c.encoder == EncoderSetting::Software {
            c.encoder = EncoderSetting::Auto;
        }
        (c.bitrate_mbps, c.quality_max) = (mbps, max);
    });
    let of = |v: &Value| (v["width"].as_u64().unwrap_or(0) as u32, v["height"].as_u64().unwrap_or(0) as u32);
    let full = of(&tablet);
    let mut size = of(&b);
    if full.0 > 0 && !crate::vdd::offered_modes(full.0, full.1, 60).iter().any(|m| (m.0, m.1) == size) {
        size = full; // Windows keeps the resolution of the tablet, the picture is made smaller for it
    }
    if let Some(d) = crate::display::find_virtual_display(&crate::config::current().display_match) {
        let now = crate::display::mode_of(&d.device_name);
        if size.0 > 0 && !crate::display::mirrored(&d) && now.is_some_and(|(w, h, _)| (w, h) != size) {
            crate::display::set_resolution(&d.device_name, size.0, size.1)?;
        }
    }
    crate::log!("Test: proposal used: {b}");
    new_codec();
    Ok(())
}

/// Another codec needs other steps: connect again, and forget what once failed.
pub fn new_codec() {
    crate::config::update(|c| c.devices.values_mut().for_each(|d| d.stream_fallback = None));
    if crate::session::active_serial().is_some() {
        crate::state::request_end_session();
    }
}

/// `now`: how the usual picture is sent. Err only when the connection is over.
pub fn run(cfg: &Config, hello: &Hello, now: &StreamParams, vd: &crate::display::VirtualDisplay, gen: &mut u32, sock: &mut TcpStream) -> Result<()> {
    let encoder = if now.encoder == Encoder::Software {
        // the usual picture may have fallen back; test what the graphics chip could do
        let render = crate::display::render_gpu(&vd.device_name).map(|g| crate::display::GpuVendor::from_pci(g.vendor_id));
        Encoder::pick(&Config::default(), render.unwrap_or_else(crate::display::primary_gpu_vendor))
    } else {
        now.encoder
    };
    // everything the tablet can do, whatever is set now
    let steps = crate::session::plan(&Config::default(), hello, Encoder::Nvenc);
    let modes = crate::vdd::offered_modes(hello.width, hello.height, now.fps);
    let sizes = sizes(&steps, &modes.iter().map(|m| (m.0, m.1)).collect::<Vec<_>>());
    let mut list = cases(&steps, &sizes, encoder);
    crate::log!("Test: {} runs", list.len());
    with(|s| s.of = list.len() + 3); // two more qualities and the touches
    // a steady stream: the watchers for "only on changes" must not draw conclusions from it
    let sparse = LINK.sparse();
    LINK.set_sparse(false);
    let mut results: Vec<Value> = Vec::new();
    let mut end = Ok(());
    let mut chosen = None;
    let mut i = 0;
    while i < list.len() {
        let c = list[i].clone();
        let c = &c;
        with(|s| s.step = i + 1);
        *gen += 1;
        match one(cfg, c, now.fps, *gen, sock) {
            Ok(v) => {
                crate::log!("Test: {v}");
                results.push(v);
                i += 1;
                if i == list.len() && chosen.is_none() {
                    chosen = best(&results);
                    if let Some(b) = chosen {
                        list.extend(["high", "max"].map(|quality| Case { quality, ..list[b].clone() }));
                    }
                }
            }
            Err(e) => {
                end = Err(e);
                break;
            }
        }
    }
    *gen += 1;
    LINK.set_sparse(sparse);
    end?;
    let proposal = chosen.map(|b| {
        let base = results[b].clone();
        let last = results[b + 1..].iter().rev().find(|r| r["quality"] != "auto" && as_good(r, &base)).unwrap_or(&base);
        json!({ "codec": last["codec"], "encoder": last["encoder"], "width": last["width"], "height": last["height"], "quality": last["quality"], "smooth": smooth(&base) })
    });
    let pc = crate::pcinfo::read(cfg);
    let mut report = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "windows": windows_build(),
        "pc": { "cpu": pc.cpu, "cores": pc.cores, "threads": pc.threads, "ram": pc.ram_gb, "gpus": pc.gpus },
        "tablet": { "model": hello.model, "app": hello.app_version, "width": hello.width, "height": hello.height, "hz": hello.refresh.round() },
        "now": {
            "codec": now.codec.name(), "encoder": encoder_name(now.encoder), "width": now.width, "height": now.height, "fps": now.fps,
            "cpu_colour": now.encoder == Encoder::Qsv && now.qsv_cpu_colour,
        },
        "runs": results,
        "best": proposal,
    });
    with(|s| s.step = s.of);
    // the touches need the usual picture: it starts again as soon as we return
    let (vd, touch) = (vd.clone(), cfg.tablet_input);
    std::thread::spawn(move || {
        let running = || with(|s| s.running);
        if touch {
            std::thread::sleep(Duration::from_secs(3));
            let ms = crate::press::measure(&vd, running);
            crate::log!("Test: touch to picture, ms: {ms:?}");
            let n = ms.len();
            if let Some((median, min, max)) = crate::press::summary(ms) {
                report["presses"] = json!({ "median": median, "min": min, "max": max, "count": n, "of": crate::press::COUNT });
            }
        }
        if !running() {
            return; // the connection broke off
        }
        let _ = std::fs::write(crate::config::data_dir().join("test.json"), format!("{report:#}"));
        with(|s| {
            s.running = false;
            s.report = Some(report);
        });
        crate::log!("Test: finished");
    });
    Ok(())
}

pub fn encoder_name(e: Encoder) -> &'static str {
    match e {
        Encoder::Nvenc => "NVENC",
        Encoder::Amf => "AMF",
        Encoder::Qsv => "Quick Sync",
        Encoder::Software => "x264",
    }
}

fn one(cfg: &Config, c: &Case, fps: u32, gen: u32, sock: &mut TcpStream) -> Result<Value> {
    let mut cfg = cfg.clone();
    (cfg.bitrate_mbps, cfg.quality_max) = quality(c.quality).unwrap_or_default();
    let cfg = &cfg;
    let p = StreamParams {
        hmonitor: 0,
        width: c.width,
        height: c.height,
        fps,
        codec: c.codec,
        encoder: c.encoder,
        bitrate: video::bitrate_for(cfg, c.width, c.height, fps, c.codec),
        capture_gpu: c.encoder.vendor_id(),
        qsv_cpu_colour: true,
        dup_frames: true,
        probe: false,
        native: true,
        pixel_exact: false,
    };
    let mut v = json!({
        "codec": c.codec.name(), "encoder": encoder_name(c.encoder), "width": c.width, "height": c.height, "fps": fps, "quality": c.quality, "mbit": p.bitrate / 1_000_000,
    });
    match headroom(cfg, &p, sock)? {
        Ok(max) => v["max_fps"] = json!(round(max)),
        Err(e) => {
            v["error"] = e.into();
            return Ok(v);
        }
    }
    let conf = json!({
        "codec": c.codec.name(), "width": c.width, "height": c.height, "fps": fps, "check": false, "decoder": c.decoder, "gen": gen, "test_fail": false,
    });
    write_frame(sock, T_CONFIG, conf.to_string().as_bytes()).map_err(|_| Disconnected)?;
    live(cfg, &p, gen, sock, &mut v)?;
    Ok(v)
}

fn round(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// Things that end every test.
fn go_on() -> Result<()> {
    if crate::state::paused() {
        return Err(Paused.into());
    }
    if crate::state::shutdown() || crate::state::take_end_session() {
        return Err(Disconnected.into());
    }
    Ok(())
}

/// ffmpeg that ends with us, also when the connection breaks.
struct Child(std::process::Child);
impl Drop for Child {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn spawn(cfg: &Config, args: &[String]) -> Result<Child> {
    let mut cmd = crate::process::command(&cfg.ffmpeg_exe);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    Ok(Child(crate::process::spawn_stream(&mut cmd, cfg.stream_priority).context("ffmpeg could not be started")?))
}

/// The first line of an error, as ffmpeg says it; paths and addresses do not belong into a report.
fn complaint(child: &mut Child) -> String {
    let _ = child.0.kill();
    let mut s = String::new();
    if let Some(e) = child.0.stderr.take() {
        let _ = e.take(16 * 1024).read_to_string(&mut s);
    }
    let line = s.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("no picture");
    let line = line.split_once("] ").map_or(line, |(_, l)| l);
    line.chars().filter(|c| c.is_ascii() && !c.is_control()).take(120).collect()
}

/// Frames per second without any brake, including the way of the picture into the encoder.
/// Inner Err: this encoder does not work here.
fn headroom(cfg: &Config, p: &StreamParams, sock: &mut TcpStream) -> Result<Result<f64, String>> {
    let mut child = spawn(cfg, &video::test_args(cfg, p, false))?;
    let out = child.0.stdout.take().context("ffmpeg stdout")?;
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            if let Some(n) = l.strip_prefix("frame=").and_then(|n| n.trim().parse::<u64>().ok()) {
                if tx.send((Instant::now(), n)).is_err() {
                    break;
                }
            }
        }
    });
    let start = Instant::now();
    let mut ping = Instant::now();
    let mut seen: Vec<(Instant, u64)> = Vec::new();
    while start.elapsed() < HEADROOM {
        go_on()?;
        if ping.elapsed() > Duration::from_secs(1) {
            ping = Instant::now();
            video::send_ping(sock).map_err(|_| Disconnected)?;
        }
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(x) if x.1 > 0 => seen.push(x),
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    Ok(speed(&seen).ok_or_else(|| complaint(&mut child)))
}

fn speed(seen: &[(Instant, u64)]) -> Option<f64> {
    let (first, last) = (seen.first()?, seen.last()?);
    let t = last.0.duration_since(first.0).as_secs_f64();
    (t > 0.5 && last.1 > first.1).then(|| (last.1 - first.1) as f64 / t)
}

/// Sends the test picture at its usual speed and reads what the tablet reports.
fn live(cfg: &Config, p: &StreamParams, gen: u32, sock: &mut TcpStream, v: &mut Value) -> Result<()> {
    let mut child = spawn(cfg, &video::test_args(cfg, p, true))?;
    let mut out = child.0.stdout.take().context("ffmpeg stdout")?;
    let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(256);
    std::thread::spawn(move || {
        let mut buf = vec![0u8; 256 * 1024];
        while let Ok(n @ 1..) = out.read(&mut buf) {
            if tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut splitter = AnnexBSplitter::new(p.codec);
    let mut frames = Vec::new();
    let (mut pending, mut sent, mut bytes) = (false, 0u64, 0u64);
    let start = Instant::now();
    let mut ping = Instant::now();
    let mut from = None;
    while start.elapsed() < LIVE {
        go_on()?;
        match rx.recv_timeout(if pending { Duration::from_micros(1500) } else { Duration::from_millis(20) }) {
            Ok(chunk) => {
                splitter.push(&chunk, &mut frames);
                pending = true;
            }
            Err(RecvTimeoutError::Timeout) if pending => {
                splitter.flush_pending(&mut frames);
                pending = false;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        for f in frames.drain(..) {
            let pts = video::clock_ns() / 1000;
            if !f.config.is_empty() {
                write_video(sock, VF_CONFIG, pts, &f.config).map_err(|_| Disconnected)?;
            }
            write_video(sock, if f.key { VF_KEY } else { 0 }, pts, &f.data).map_err(|_| Disconnected)?;
            sent += 1;
            bytes += f.data.len() as u64;
        }
        if ping.elapsed() > Duration::from_millis(100) {
            ping = Instant::now();
            video::send_ping(sock).map_err(|_| Disconnected)?;
        }
        if let Some(why) = LINK.take_failure(gen) {
            v["error"] = format!("tablet: {why}").into();
            return Ok(());
        }
        if from.is_none() && start.elapsed() > WARM_UP {
            video::take_round_trips();
            from = Some((Instant::now(), sent, bytes, video::tablet_totals(), cpu_times()));
        }
    }
    let Some((at, sent0, bytes0, before, cpu0)) = from.filter(|f| f.1 > 0) else {
        v["error"] = complaint(&mut child).into();
        return Ok(());
    };
    let secs = at.elapsed().as_secs_f64();
    v["sent_fps"] = json!(round((sent - sent0) as f64 / secs));
    v["sent_mbit"] = json!(round((bytes - bytes0) as f64 * 8.0 / 1e6 / secs));
    v["cpu"] = json!(load(cpu0, cpu_times()));
    let trips = video::take_round_trips();
    if !trips.is_empty() {
        let ms = |us: u32| round(us as f64 / 1000.0);
        v["round_trip_ms"] = json!(ms((trips.iter().map(|t| *t as u64).sum::<u64>() / trips.len() as u64) as u32));
        v["round_trip_max_ms"] = json!(ms(trips.iter().copied().max().unwrap_or(0)));
    }
    if let (Some(a), Some(b)) = (before, video::tablet_totals()) {
        let t = b.at.duration_since(a.at).as_secs_f64();
        if t > 0.5 {
            v["shown_fps"] = json!(round(b.shown.wrapping_sub(a.shown) as f64 / t));
        }
        let n = b.decoded.wrapping_sub(a.decoded);
        if n > 0 {
            v["decode_ms"] = json!(round(b.decode_ns.wrapping_sub(a.decode_ns) as f64 / n as f64 / 1e6));
        }
    }
    Ok(())
}

/// Idle and all time of the processors so far.
pub fn cpu_times() -> (u64, u64) {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::GetSystemTimes;
    let mut t: [FILETIME; 3] = unsafe { std::mem::zeroed() };
    let [idle, kernel, user] = &mut t;
    unsafe { GetSystemTimes(idle, kernel, user) };
    let n = |f: &FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
    (n(&t[0]), n(&t[1]) + n(&t[2])) // kernel time contains the idle time
}

/// Percent.
pub fn load(a: (u64, u64), b: (u64, u64)) -> u64 {
    let (idle, all) = (b.0.saturating_sub(a.0), b.1.saturating_sub(a.1));
    (all.saturating_sub(idle) * 100).checked_div(all).unwrap_or(0)
}

pub fn windows_build() -> String {
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
    let key = crate::win::wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let val = crate::win::wide("CurrentBuildNumber");
    let mut buf = [0u16; 32];
    let mut len = std::mem::size_of_val(&buf) as u32;
    let r = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, key.as_ptr(), val.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut len)
    };
    if r == 0 { crate::win::from_wide(&buf) } else { String::new() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(codec: &str, hw: bool, width: u32) -> Step {
        Step { codec: codec.into(), decoder: format!("dec.{codec}"), hw, width, height: width * 5 / 8, fps: 60 }
    }

    #[test]
    fn everything_the_two_can_do() {
        let steps: Vec<Step> = [2560, 2048, 1632].iter().flat_map(|w| [step("hevc", true, *w), step("avc", true, *w), step("hevc", false, *w)]).collect();
        let sizes = [(2560, 1600), (2048, 1280), (1280, 800)];
        let list = |s: &[Step], e| cases(s, &sizes, e).iter().map(|c| format!("{} {} {}", encoder_name(c.encoder), c.codec.name(), c.width)).collect::<Vec<_>>();
        assert_eq!(list(&steps, Encoder::Qsv), [
            "Quick Sync hevc 2560", "Quick Sync avc 2560", "x264 avc 2560", "Quick Sync hevc 2048", "Quick Sync avc 2048", "x264 avc 2048",
            "Quick Sync hevc 1280", "Quick Sync avc 1280", "x264 avc 1280",
        ]);
        assert_eq!(list(&steps, Encoder::Software), ["x264 avc 2560", "x264 avc 2048", "x264 avc 1280"]);
        // a tablet that decodes only H.264, and only up to 2048
        assert_eq!(list(&[step("avc", true, 2048)], Encoder::Nvenc), ["NVENC avc 2048", "x264 avc 2048", "NVENC avc 1280", "x264 avc 1280"]);
        assert!(list(&[], Encoder::Qsv).is_empty());
    }

    /// realme RMX3511: a screen of 2408x1080, a decoder up to 1920
    #[test]
    fn tests_the_size_that_is_in_use() {
        let steps = [Step { height: 864, ..step("hevc", true, 1920) }, Step { height: 688, ..step("hevc", true, 1528) }];
        let s = sizes(&steps, &[(2408, 1080), (1204, 540)]);
        assert_eq!(s, [(2408, 1080), (1920, 864), (1204, 540)]);
        assert_eq!(cases(&steps, &s, Encoder::Software).len(), 0);
        assert_eq!(cases(&steps, &s, Encoder::Nvenc).iter().map(|c| c.width).collect::<Vec<_>>(), [1920, 1204]);
        assert_eq!(sizes(&steps, &[(1920, 864)]), [(1920, 864)]);
    }

    fn run_of(encoder: &str, codec: &str, width: u32, shown: f64, max: f64, cpu: u32) -> Value {
        json!({ "encoder": encoder, "codec": codec, "width": width, "fps": 60, "shown_fps": shown, "max_fps": max, "cpu": cpu, "decode_ms": 12.0, "round_trip_ms": 6.0, "round_trip_max_ms": 20.0 })
    }

    #[test]
    fn proposes_the_sharpest_smooth_one() {
        // weak graphics chip: full size stutters or has nothing to spare, the processor would be worn out
        let runs = [
            run_of("Quick Sync", "hevc", 2560, 41.0, 44.0, 30),
            run_of("Quick Sync", "avc", 2560, 58.0, 62.0, 30),
            run_of("x264", "avc", 2560, 59.0, 90.0, 85),
            run_of("Quick Sync", "hevc", 2048, 59.5, 80.0, 25),
            run_of("Quick Sync", "avc", 2048, 59.5, 90.0, 25),
            json!({ "encoder": "x264", "error": "x", "width": 2560 }),
        ];
        assert_eq!(best(&runs), Some(3));
        // strong PC: full size
        let runs = [run_of("NVENC", "hevc", 2560, 60.0, 300.0, 8), run_of("NVENC", "avc", 2560, 60.0, 310.0, 8), run_of("x264", "avc", 2560, 60.0, 400.0, 16)];
        assert_eq!(best(&runs), Some(0));
        // nothing smooth: most frames
        let runs = [run_of("x264", "avc", 2560, 20.0, 22.0, 100), run_of("x264", "avc", 1280, 45.0, 50.0, 100)];
        assert_eq!(best(&runs), Some(1));
        assert_eq!(best(&[json!({ "error": "x" })]), None);
        let base = run_of("NVENC", "hevc", 2560, 60.0, 300.0, 8);
        let mut slow = base.clone();
        slow["round_trip_ms"] = json!(40.0);
        assert!(as_good(&base, &base) && !as_good(&slow, &base));
        assert_eq!((quality("max"), quality("x")), (Some((0, true)), None));
    }

    #[test]
    fn numbers() {
        let t = Instant::now();
        assert_eq!(speed(&[(t, 10), (t + Duration::from_secs(2), 130)]), Some(60.0));
        assert_eq!(speed(&[(t, 10)]), None);
        assert_eq!(speed(&[]), None);
        assert_eq!(load((100, 200), (150, 400)), 75);
        assert_eq!(load((1, 1), (1, 1)), 0);
        assert!(windows_build().parse::<u32>().is_ok());
        let a = cpu_times();
        assert!(a.1 >= a.0 && a.1 > 0);
    }

    /// `cargo test -- --ignored test_picture`: needs TABLESTON_FFMPEG and a graphics card
    #[test]
    #[ignore]
    fn test_picture() {
        let cfg = Config { ffmpeg_exe: std::env::var("TABLESTON_FFMPEG").unwrap(), ..Config::default() };
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut sock = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let (mut far, _) = l.accept().unwrap();
        std::thread::spawn(move || std::io::copy(&mut far, &mut std::io::sink()));
        for encoder in [Encoder::pick(&cfg, crate::display::primary_gpu_vendor()), Encoder::Software, Encoder::Amf] {
            let c = Case { codec: Codec::Avc, encoder, decoder: String::new(), width: 2560, height: 1600, quality: "auto" };
            println!("{}", one(&cfg, &c, 60, 1, &mut sock).unwrap());
        }
    }
}
