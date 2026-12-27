//! tableston_cam.dll – die virtuelle Windows-11-Kamera „Tableston Tablet Webcam“.
//!
//! Aufbau (Windows 11, MFCreateVirtualCamera):
//!   Tableston.exe ruft `TablestonCamStart` auf → Windows legt die Kamera für den angemeldeten
//!   Nutzer an, solange Tableston läuft (Lebensdauer „Sitzung“, keine Administratorrechte,
//!   wird nie zur Standardkamera gemacht).
//!   Öffnet eine App (Teams, Discord, Zoom, Browser, Kamera-App …) die Kamera, lädt der
//!   Windows-Kameradienst („Frame Server“, Dienstkonto LocalService) diese DLL über die
//!   CLSID und holt die Bilder aus der Media-Foundation-Quelle unten.
//!   Die Quelle verbindet sich nur, solange eine App die Kamera wirklich benutzt, mit
//!   Tableston.exe (Named Pipe `\\.\pipe\Tableston-Kamera`) und bekommt dort fertige NV12-Bilder.
//!   Verbindung steht ⇔ Kamera in Benutzung → erst dann schaltet Tableston die Kamera des
//!   Tablets ein.
#![allow(non_snake_case)]
#![cfg_attr(not(windows), allow(dead_code))]

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::*;
use windows::Win32::Media::KernelStreaming::{
    IKsControl, IKsControl_Impl, KSIDENTIFIER, PINNAME_VIDEO_CAPTURE,
};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows::Win32::System::Com::*;
use windows_core::*;

// --- gemeinsam mit host/src/camera.rs -------------------------------------------

/// CLSID der Kameraquelle (Registrierung unter HKLM\Software\Classes\CLSID durch das Setup)
pub const CLSID_TABLESTON_CAM: GUID = GUID::from_u128(0x9bdfa402_55dc_4cb7_bf0c_bf9a0f609886);
pub const CLSID_TABLESTON_CAM_STR: &str = "{9BDFA402-55DC-4CB7-BF0C-BF9A0F609886}";
pub const PIPE_NAME: &str = r"\\.\pipe\Tableston-Kamera";
/// says size and frame rate to everybody who connects: "UCAM", width, height, frames per second
pub const FORMAT_PIPE: &str = r"\\.\pipe\Tableston-Kamera-Format";
/// Kopf jedes Bildes in der Pipe: "UCAM", Breite, Höhe, Länge (je u32 little-endian)
pub const MAGIC: &[u8; 4] = b"UCAM";
pub const HEADER_LEN: usize = 16;

/// Size and frame rate of this camera. They are fixed when Windows opens it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Format {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
}

impl Default for Format {
    fn default() -> Self {
        Format { width: 1280, height: 720, fps: 30 }
    }
}

fn numbers(h: &[u8; HEADER_LEN]) -> Option<[u32; 3]> {
    let u = |i: usize| u32::from_le_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
    (&h[..4] == MAGIC).then(|| [u(4), u(8), u(12)])
}

impl Format {
    /// The answer of Tableston.exe; None if it makes no sense.
    pub fn parse(h: &[u8; HEADER_LEN]) -> Option<Format> {
        let [width, height, fps] = numbers(h)?;
        let side = |n: u32| n % 2 == 0 && (160..=3840).contains(&n);
        (side(width) && side(height) && (1..=120).contains(&fps)).then_some(Format { width, height, fps })
    }

    /// Asks Tableston.exe. Between two questions its pipe is gone for a moment.
    fn ask() -> Format {
        for _ in 0..20 {
            if let Ok(h) = open_pipe(FORMAT_PIPE) {
                let mut m = [0u8; HEADER_LEN];
                let read = read_exact(h, &mut m);
                unsafe {
                    let _ = CloseHandle(h);
                }
                if let Some(f) = Some(()).filter(|_| read).and_then(|_| Format::parse(&m)) {
                    return f;
                }
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        log("Tableston nennt kein Bildformat, nehme 1280x720");
        Format::default()
    }

    pub fn frame_len(self) -> usize {
        (self.width * self.height * 3 / 2) as usize
    }

    /// Prüft den Kopf eines Bildes aus der Pipe.
    pub fn header_ok(self, h: &[u8; HEADER_LEN]) -> bool {
        numbers(h) == Some([self.width, self.height, self.frame_len() as u32])
    }

    /// Schwarzes NV12-Bild (Y = 16, U/V = 128).
    pub fn black_frame(self) -> Vec<u8> {
        let y = (self.width * self.height) as usize;
        let mut v = vec![16u8; self.frame_len()];
        v[y..].fill(128);
        v
    }
}

fn open_pipe(name: &str) -> Result<HANDLE> {
    let name: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    unsafe {
        CreateFileW(
            PCWSTR(name.as_ptr()),
            FILE_GENERIC_READ.0,
            FILE_SHARE_NONE,
            None,
            OPEN_EXISTING,
            // Tableston darf sich nicht als Kameradienst ausgeben können
            SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
            None,
        )
    }
}

// --- Protokoll (nur Fehler; nach ProgramData\Tableston\kamera.log, falls beschreibbar) ---

fn log(msg: &str) {
    use std::io::Write;
    let Some(dir) = std::env::var_os("ProgramData") else {
        return;
    };
    let path = std::path::PathBuf::from(dir)
        .join("Tableston")
        .join("kamera.log");
    if std::fs::metadata(&path)
        .map(|m| m.len() > 512 << 10)
        .unwrap_or(false)
    {
        let _ = std::fs::write(&path, b"");
    }
    // nur eine vom Setup angelegte Datei beschreiben (keine neuen Dateien anlegen)
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).open(&path) {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{t}] {msg}");
    }
}

/// Media-Foundation-Objekte sind frei verwendbar (MTA) – für die eigenen Threads.
struct Agile<T>(T);
unsafe impl<T> Send for Agile<T> {}
unsafe impl<T> Sync for Agile<T> {}

// --- Bildquelle: liest NV12-Bilder von Tableston.exe ----------------------------------

#[derive(Default)]
struct FeedState {
    latest: Option<Arc<Vec<u8>>>,
    /// zählt jedes neue Bild und jede neue Anfrage hoch (weckt die Ausgabe)
    seq: u64,
    stop: bool,
}

struct Feed {
    format: Format,
    state: Mutex<FeedState>,
    cv: Condvar,
}

impl Feed {
    fn start(format: Format) -> Arc<Feed> {
        let feed = Arc::new(Feed {
            format,
            state: Mutex::new(FeedState::default()),
            cv: Condvar::new(),
        });
        let f = feed.clone();
        std::thread::spawn(move || f.run());
        feed
    }

    fn stopped(&self) -> bool {
        self.state.lock().map(|g| g.stop).unwrap_or(true)
    }

    fn stop(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.stop = true;
        }
        self.cv.notify_all();
    }

    fn wake(&self) {
        if let Ok(mut g) = self.state.lock() {
            g.seq += 1;
        }
        self.cv.notify_all();
    }

    fn run(&self) {
        let mut logged = false;
        while !self.stopped() {
            let h = match open_pipe(PIPE_NAME) {
                Ok(h) => h,
                Err(e) => {
                    if !logged {
                        log(&format!("Tableston nicht erreichbar ({PIPE_NAME}): {e}"));
                        logged = true;
                    }
                    std::thread::sleep(Duration::from_millis(300));
                    continue;
                }
            };
            logged = false;
            log("mit Tableston verbunden");
            let mut head = [0u8; HEADER_LEN];
            loop {
                if self.stopped() || !read_exact(h, &mut head) || !self.format.header_ok(&head) {
                    break;
                }
                let mut frame = vec![0u8; self.format.frame_len()];
                if !read_exact(h, &mut frame) {
                    break;
                }
                if let Ok(mut g) = self.state.lock() {
                    g.latest = Some(Arc::new(frame));
                    g.seq += 1;
                }
                self.cv.notify_all();
            }
            unsafe {
                let _ = CloseHandle(h);
            }
            if let Ok(mut g) = self.state.lock() {
                g.latest = None;
            }
            log("Verbindung zu Tableston beendet");
        }
    }
}

fn read_exact(h: HANDLE, buf: &mut [u8]) -> bool {
    let mut off = 0;
    while off < buf.len() {
        let mut n = 0u32;
        let ok = unsafe { ReadFile(h, Some(&mut buf[off..]), Some(&mut n), None) };
        if ok.is_err() || n == 0 {
            return false;
        }
        off += n as usize;
    }
    true
}

// --- Bildausgabe: beantwortet Anfragen der Kamera-Pipeline ------------------------

/// Hält Anfragen (RequestSample) fest und beantwortet sie mit dem nächsten Bild –
/// im Takt der Tablet-Kamera, ohne Bild spätestens alle 100 ms (Standbild/Schwarz).
struct Pump {
    format: Format,
    queue: Agile<IMFMediaEventQueue>,
    requests: Mutex<VecDeque<Agile<Option<IUnknown>>>>,
    running: AtomicBool,
    feed: Mutex<Option<Arc<Feed>>>,
}

impl Pump {
    fn start(self: &Arc<Self>) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let feed = Feed::start(self.format);
        if let Ok(mut g) = self.feed.lock() {
            *g = Some(feed.clone());
        }
        let me = self.clone();
        std::thread::spawn(move || me.run(feed));
    }

    fn stop(&self) {
        self.running.store(false, Ordering::SeqCst);
        if let Some(f) = self.feed.lock().ok().and_then(|mut g| g.take()) {
            f.stop();
        }
        if let Ok(mut g) = self.requests.lock() {
            g.clear();
        }
    }

    fn request(&self, token: Option<IUnknown>) {
        if let Ok(mut g) = self.requests.lock() {
            // Puffer begrenzen – mehr als ein paar offene Anfragen gibt es nie
            if g.len() >= 8 {
                g.pop_front();
            }
            g.push_back(Agile(token));
        }
        if let Some(f) = self.feed.lock().ok().and_then(|g| g.clone()) {
            f.wake();
        }
    }

    fn run(&self, feed: Arc<Feed>) {
        let black = Arc::new(self.format.black_frame());
        let mut seen = 0u64;
        let mut last_sent = Instant::now();
        let mut last_time: i64 = 0;
        while self.running.load(Ordering::SeqCst) {
            // auf ein neues Bild warten (oder eine neue Anfrage), höchstens 100 ms
            let frame = {
                let Ok(g) = feed.state.lock() else { break };
                let Ok((g, _)) = feed
                    .cv
                    .wait_timeout_while(g, Duration::from_millis(100), |s| {
                        s.seq == seen && !s.stop
                    })
                else {
                    break;
                };
                if g.stop {
                    break;
                }
                let fresh = g.seq != seen;
                seen = g.seq;
                let has_frame = g.latest.is_some();
                // neues Bild: sofort; sonst Standbild bzw. Schwarz alle 100 ms
                if !fresh && last_sent.elapsed() < Duration::from_millis(100) {
                    continue;
                }
                if fresh && has_frame && last_sent.elapsed() < Duration::from_millis(15) {
                    // nicht schneller als ~60 Bilder/s ausliefern
                    std::thread::sleep(Duration::from_millis(5));
                }
                g.latest.clone().unwrap_or_else(|| black.clone())
            };
            let Some(token) = self.requests.lock().ok().and_then(|mut g| g.pop_front()) else {
                continue;
            };
            let now = unsafe { MFGetSystemTime() };
            let dur = if last_time > 0 {
                (now - last_time).clamp(1, 10_000_000)
            } else {
                10_000_000 / self.format.fps as i64
            };
            last_time = now;
            last_sent = Instant::now();
            if let Err(e) = self.deliver(&frame, now, dur, token.0) {
                if e.code() != MF_E_SHUTDOWN {
                    log(&format!("Bild ausliefern: {e}"));
                }
            }
        }
    }

    fn deliver(&self, frame: &[u8], time: i64, dur: i64, token: Option<IUnknown>) -> Result<()> {
        let len = self.format.frame_len();
        unsafe {
            let buf = MFCreateMemoryBuffer(len as u32)?;
            let mut p: *mut u8 = std::ptr::null_mut();
            buf.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(frame.as_ptr(), p, len.min(frame.len()));
            buf.Unlock()?;
            buf.SetCurrentLength(len as u32)?;
            let s = MFCreateSample()?;
            s.AddBuffer(&buf)?;
            s.SetSampleTime(time)?;
            s.SetSampleDuration(dur)?;
            if let Some(t) = &token {
                s.SetUnknown(&MFSampleExtension_Token, t)?;
            }
            self.queue
                .0
                .QueueEventParamUnk(MEMediaSample.0 as u32, &GUID::zeroed(), S_OK, &s)
        }
    }
}

// --- IMFMediaStream2 ---------------------------------------------------------------

#[implement(IMFMediaStream2)]
struct Stream {
    source: Mutex<Option<IMFMediaSource>>,
    queue: IMFMediaEventQueue,
    desc: IMFStreamDescriptor,
    attrs: IMFAttributes,
    state: Mutex<MF_STREAM_STATE>,
    shutdown: AtomicBool,
    pump: Arc<Pump>,
}

fn shut() -> Error {
    Error::from(MF_E_SHUTDOWN)
}

impl Stream {
    fn new(format: Format) -> Result<Stream> {
        let Format { width, height, fps } = format;
        let len = format.frame_len() as u32;
        unsafe {
            let mt = MFCreateMediaType()?;
            mt.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            mt.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            mt.SetUINT64(&MF_MT_FRAME_SIZE, ((width as u64) << 32) | height as u64)?;
            mt.SetUINT64(&MF_MT_FRAME_RATE, ((fps as u64) << 32) | 1)?;
            mt.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1u64 << 32) | 1)?;
            mt.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
            mt.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
            mt.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
            mt.SetUINT32(&MF_MT_SAMPLE_SIZE, len)?;
            mt.SetUINT32(&MF_MT_DEFAULT_STRIDE, width)?;
            mt.SetUINT32(&MF_MT_AVG_BITRATE, (len * 8).saturating_mul(fps))?;

            let desc = MFCreateStreamDescriptor(0, &[Some(mt.clone())])?;
            desc.GetMediaTypeHandler()?.SetCurrentMediaType(&mt)?;
            let mut attrs = None;
            MFCreateAttributes(&mut attrs, 4)?;
            let attrs = attrs.ok_or_else(|| Error::from(E_OUTOFMEMORY))?;
            for a in [&attrs, &desc.cast::<IMFAttributes>()?] {
                a.SetGUID(&MF_DEVICESTREAM_STREAM_CATEGORY, &PINNAME_VIDEO_CAPTURE)?;
                a.SetUINT32(&MF_DEVICESTREAM_STREAM_ID, 0)?;
                a.SetUINT32(&MF_DEVICESTREAM_FRAMESERVER_SHARED, 1)?;
                a.SetUINT32(
                    &MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES,
                    MFFrameSourceTypes_Color.0 as u32,
                )?;
            }
            let queue = MFCreateEventQueue()?;
            Ok(Stream {
                source: Mutex::new(None),
                pump: Arc::new(Pump {
                    format,
                    queue: Agile(queue.clone()),
                    requests: Mutex::new(VecDeque::new()),
                    running: AtomicBool::new(false),
                    feed: Mutex::new(None),
                }),
                queue,
                desc,
                attrs,
                state: Mutex::new(MF_STREAM_STATE_STOPPED),
                shutdown: AtomicBool::new(false),
            })
        }
    }

    fn set_state(&self, s: MF_STREAM_STATE) -> Result<()> {
        if self.shutdown.load(Ordering::SeqCst) {
            return Err(shut());
        }
        if let Ok(mut g) = self.state.lock() {
            *g = s;
        }
        if s == MF_STREAM_STATE_RUNNING {
            self.pump.start();
        } else {
            self.pump.stop();
        }
        Ok(())
    }

    fn start(&self, pos: *const PROPVARIANT) -> Result<()> {
        self.set_state(MF_STREAM_STATE_RUNNING)?;
        unsafe {
            self.queue
                .QueueEventParamVar(MEStreamStarted.0 as u32, &GUID::zeroed(), S_OK, pos)
        }
    }

    fn stop(&self) -> Result<()> {
        self.set_state(MF_STREAM_STATE_STOPPED)?;
        unsafe {
            self.queue.QueueEventParamVar(
                MEStreamStopped.0 as u32,
                &GUID::zeroed(),
                S_OK,
                std::ptr::null(),
            )
        }
    }

    fn close(&self) {
        self.shutdown.store(true, Ordering::SeqCst);
        self.pump.stop();
        unsafe {
            let _ = self.queue.Shutdown();
        }
        if let Ok(mut g) = self.source.lock() {
            *g = None; // Kreisbezug Quelle ↔ Strom auflösen
        }
    }
}

impl IMFMediaEventGenerator_Impl for Stream_Impl {
    fn GetEvent(&self, dwflags: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS) -> Result<IMFMediaEvent> {
        let q = self.queue.clone();
        unsafe { q.GetEvent(dwflags.0) }
    }
    fn BeginGetEvent(
        &self,
        pcallback: Ref<'_, IMFAsyncCallback>,
        punkstate: Ref<'_, IUnknown>,
    ) -> Result<()> {
        unsafe {
            self.queue
                .BeginGetEvent(pcallback.as_ref(), punkstate.as_ref())
        }
    }
    fn EndGetEvent(&self, presult: Ref<'_, IMFAsyncResult>) -> Result<IMFMediaEvent> {
        unsafe { self.queue.EndGetEvent(presult.as_ref()) }
    }
    fn QueueEvent(
        &self,
        met: u32,
        guidextendedtype: *const GUID,
        hrstatus: HRESULT,
        pvvalue: *const PROPVARIANT,
    ) -> Result<()> {
        unsafe {
            self.queue
                .QueueEventParamVar(met, guidextendedtype, hrstatus, pvvalue)
        }
    }
}

impl IMFMediaStream_Impl for Stream_Impl {
    fn GetMediaSource(&self) -> Result<IMFMediaSource> {
        self.source
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .ok_or_else(shut)
    }
    fn GetStreamDescriptor(&self) -> Result<IMFStreamDescriptor> {
        if self.shutdown.load(Ordering::SeqCst) {
            return Err(shut());
        }
        Ok(self.desc.clone())
    }
    fn RequestSample(&self, ptoken: Ref<'_, IUnknown>) -> Result<()> {
        if self.shutdown.load(Ordering::SeqCst) {
            return Err(shut());
        }
        let running = self
            .state
            .lock()
            .map(|g| *g == MF_STREAM_STATE_RUNNING)
            .unwrap_or(false);
        if !running {
            return Err(Error::from(MF_E_MEDIA_SOURCE_WRONGSTATE));
        }
        self.pump.request(ptoken.as_ref().cloned());
        Ok(())
    }
}

impl IMFMediaStream2_Impl for Stream_Impl {
    fn SetStreamState(&self, value: MF_STREAM_STATE) -> Result<()> {
        self.set_state(value)
    }
    fn GetStreamState(&self) -> Result<MF_STREAM_STATE> {
        if self.shutdown.load(Ordering::SeqCst) {
            return Err(shut());
        }
        Ok(self
            .state
            .lock()
            .map(|g| *g)
            .unwrap_or(MF_STREAM_STATE_STOPPED))
    }
}

// --- IMFMediaSourceEx ----------------------------------------------------------------

#[implement(IMFMediaSourceEx, IMFGetService, IKsControl)]
struct Source {
    queue: IMFMediaEventQueue,
    attrs: IMFAttributes,
    pd: IMFPresentationDescriptor,
    stream: Mutex<Option<ComObject<Stream>>>,
    announced: AtomicBool,
    shutdown: AtomicBool,
}

impl Source {
    fn create() -> Result<IMFMediaSourceEx> {
        let stream = ComObject::new(Stream::new(Format::ask())?);
        let pd = unsafe { MFCreatePresentationDescriptor(Some(&[Some(stream.desc.clone())]))? };
        unsafe { pd.SelectStream(0)? };
        let mut attrs = None;
        unsafe { MFCreateAttributes(&mut attrs, 4)? };
        let src = ComObject::new(Source {
            queue: unsafe { MFCreateEventQueue()? },
            attrs: attrs.ok_or_else(|| Error::from(E_OUTOFMEMORY))?,
            pd,
            stream: Mutex::new(Some(stream.clone())),
            announced: AtomicBool::new(false),
            shutdown: AtomicBool::new(false),
        });
        if let Ok(mut g) = stream.source.lock() {
            *g = Some(
                src.to_interface::<IMFMediaSourceEx>()
                    .cast::<IMFMediaSource>()?,
            );
        }
        Ok(src.to_interface())
    }

    fn check(&self) -> Result<ComObject<Stream>> {
        if self.shutdown.load(Ordering::SeqCst) {
            return Err(shut());
        }
        self.stream
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .ok_or_else(shut)
    }
}

impl IMFMediaEventGenerator_Impl for Source_Impl {
    fn GetEvent(&self, dwflags: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS) -> Result<IMFMediaEvent> {
        let q = self.queue.clone();
        unsafe { q.GetEvent(dwflags.0) }
    }
    fn BeginGetEvent(
        &self,
        pcallback: Ref<'_, IMFAsyncCallback>,
        punkstate: Ref<'_, IUnknown>,
    ) -> Result<()> {
        unsafe {
            self.queue
                .BeginGetEvent(pcallback.as_ref(), punkstate.as_ref())
        }
    }
    fn EndGetEvent(&self, presult: Ref<'_, IMFAsyncResult>) -> Result<IMFMediaEvent> {
        unsafe { self.queue.EndGetEvent(presult.as_ref()) }
    }
    fn QueueEvent(
        &self,
        met: u32,
        guidextendedtype: *const GUID,
        hrstatus: HRESULT,
        pvvalue: *const PROPVARIANT,
    ) -> Result<()> {
        unsafe {
            self.queue
                .QueueEventParamVar(met, guidextendedtype, hrstatus, pvvalue)
        }
    }
}

impl IMFMediaSource_Impl for Source_Impl {
    fn GetCharacteristics(&self) -> Result<u32> {
        self.check()?;
        Ok(MFMEDIASOURCE_IS_LIVE.0 as u32)
    }

    fn CreatePresentationDescriptor(&self) -> Result<IMFPresentationDescriptor> {
        self.check()?;
        unsafe { self.pd.Clone() }
    }

    fn Start(
        &self,
        ppresentationdescriptor: Ref<'_, IMFPresentationDescriptor>,
        pguidtimeformat: *const GUID,
        pvarstartposition: *const PROPVARIANT,
    ) -> Result<()> {
        let stream = self.check()?;
        unsafe {
            if !pguidtimeformat.is_null() && *pguidtimeformat != GUID::zeroed() {
                return Err(Error::from(MF_E_UNSUPPORTED_TIME_FORMAT));
            }
            let pd = ppresentationdescriptor.ok()?;
            let mut selected = BOOL(0);
            let mut sd = None;
            pd.GetStreamDescriptorByIndex(0, &mut selected, &mut sd)?;
            if selected.as_bool() {
                let unk: IUnknown = stream.to_interface();
                let met = if self.announced.swap(true, Ordering::SeqCst) {
                    MEUpdatedStream
                } else {
                    MENewStream
                };
                self.queue
                    .QueueEventParamUnk(met.0 as u32, &GUID::zeroed(), S_OK, &unk)?;
                stream.start(pvarstartposition)?;
            } else {
                stream.stop()?;
            }
            self.queue.QueueEventParamVar(
                MESourceStarted.0 as u32,
                &GUID::zeroed(),
                S_OK,
                pvarstartposition,
            )
        }
    }

    fn Stop(&self) -> Result<()> {
        let stream = self.check()?;
        stream.stop()?;
        unsafe {
            self.queue.QueueEventParamVar(
                MESourceStopped.0 as u32,
                &GUID::zeroed(),
                S_OK,
                std::ptr::null(),
            )
        }
    }

    fn Pause(&self) -> Result<()> {
        self.check()?;
        Err(Error::from(MF_E_INVALID_STATE_TRANSITION))
    }

    fn Shutdown(&self) -> Result<()> {
        if self.shutdown.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        if let Some(s) = self.stream.lock().ok().and_then(|mut g| g.take()) {
            s.close();
        }
        unsafe { self.queue.Shutdown() }
    }
}

impl IMFMediaSourceEx_Impl for Source_Impl {
    fn GetSourceAttributes(&self) -> Result<IMFAttributes> {
        self.check()?;
        Ok(self.attrs.clone())
    }
    fn GetStreamAttributes(&self, dwstreamidentifier: u32) -> Result<IMFAttributes> {
        let s = self.check()?;
        if dwstreamidentifier != 0 {
            return Err(Error::from(MF_E_INVALIDSTREAMNUMBER));
        }
        Ok(s.attrs.clone())
    }
    fn SetD3DManager(&self, _pmanager: Ref<'_, IUnknown>) -> Result<()> {
        // Bilder liegen im Arbeitsspeicher – kein Direct3D nötig
        self.check()?;
        Ok(())
    }
}

impl IMFGetService_Impl for Source_Impl {
    fn GetService(
        &self,
        _guidservice: *const GUID,
        _riid: *const GUID,
        _ppvobject: *mut *mut c_void,
    ) -> Result<()> {
        Err(Error::from(MF_E_UNSUPPORTED_SERVICE))
    }
}

fn not_found() -> Error {
    Error::from(HRESULT::from_win32(ERROR_SET_NOT_FOUND.0))
}

impl IKsControl_Impl for Source_Impl {
    // keine Kamera-Einstellungen (Zoom, Fokus …) – wie eine einfache Webcam
    fn KsProperty(
        &self,
        _p: *const KSIDENTIFIER,
        _pl: u32,
        _d: *mut c_void,
        _dl: u32,
        _r: *mut u32,
    ) -> Result<()> {
        Err(not_found())
    }
    fn KsMethod(
        &self,
        _p: *const KSIDENTIFIER,
        _pl: u32,
        _d: *mut c_void,
        _dl: u32,
        _r: *mut u32,
    ) -> Result<()> {
        Err(not_found())
    }
    fn KsEvent(
        &self,
        _p: *const KSIDENTIFIER,
        _pl: u32,
        _d: *mut c_void,
        _dl: u32,
        _r: *mut u32,
    ) -> Result<()> {
        Err(not_found())
    }
}

// --- IMFActivate (das legt der Kameradienst über die CLSID an) ----------------------

#[implement(IMFActivate)]
struct Activator {
    attrs: IMFAttributes,
    source: Mutex<Option<IMFMediaSourceEx>>,
}

impl Activator {
    fn create() -> Result<IMFActivate> {
        let mut attrs = None;
        unsafe { MFCreateAttributes(&mut attrs, 4)? };
        Ok(Activator {
            attrs: attrs.ok_or_else(|| Error::from(E_OUTOFMEMORY))?,
            source: Mutex::new(None),
        }
        .into())
    }
}

impl IMFActivate_Impl for Activator_Impl {
    fn ActivateObject(&self, riid: *const GUID, ppv: *mut *mut c_void) -> Result<()> {
        let mut g = self.source.lock().map_err(|_| Error::from(E_FAIL))?;
        if g.is_none() {
            *g = Some(Source::create().inspect_err(|e| log(&format!("Quelle anlegen: {e}")))?);
        }
        let src = g.as_ref().ok_or_else(|| Error::from(E_FAIL))?;
        unsafe { src.query(riid, ppv).ok() }
    }
    fn ShutdownObject(&self) -> Result<()> {
        if let Some(s) = self.source.lock().ok().and_then(|mut g| g.take()) {
            unsafe {
                let _ = s.Shutdown();
            }
        }
        Ok(())
    }
    fn DetachObject(&self) -> Result<()> {
        if let Ok(mut g) = self.source.lock() {
            *g = None;
        }
        Ok(())
    }
}

/// IMFActivate erbt IMFAttributes – alles an den eigenen Attributspeicher weiterreichen.
impl IMFAttributes_Impl for Activator_Impl {
    fn GetItem(&self, k: *const GUID, v: *mut PROPVARIANT) -> Result<()> {
        unsafe { self.attrs.GetItem(k, Some(v)) }
    }
    fn GetItemType(&self, k: *const GUID) -> Result<MF_ATTRIBUTE_TYPE> {
        unsafe { self.attrs.GetItemType(k) }
    }
    fn CompareItem(&self, k: *const GUID, v: *const PROPVARIANT) -> Result<BOOL> {
        unsafe { self.attrs.CompareItem(k, v) }
    }
    fn Compare(&self, theirs: Ref<'_, IMFAttributes>, t: MF_ATTRIBUTES_MATCH_TYPE) -> Result<BOOL> {
        unsafe { self.attrs.Compare(theirs.as_ref(), t) }
    }
    fn GetUINT32(&self, k: *const GUID) -> Result<u32> {
        unsafe { self.attrs.GetUINT32(k) }
    }
    fn GetUINT64(&self, k: *const GUID) -> Result<u64> {
        unsafe { self.attrs.GetUINT64(k) }
    }
    fn GetDouble(&self, k: *const GUID) -> Result<f64> {
        unsafe { self.attrs.GetDouble(k) }
    }
    fn GetGUID(&self, k: *const GUID) -> Result<GUID> {
        unsafe { self.attrs.GetGUID(k) }
    }
    fn GetStringLength(&self, k: *const GUID) -> Result<u32> {
        unsafe { self.attrs.GetStringLength(k) }
    }
    fn GetString(&self, k: *const GUID, v: PWSTR, cch: u32, len: *mut u32) -> Result<()> {
        unsafe {
            let buf = std::slice::from_raw_parts_mut(v.0, cch as usize);
            self.attrs.GetString(k, buf, Some(len))
        }
    }
    fn GetAllocatedString(&self, k: *const GUID, v: *mut PWSTR, len: *mut u32) -> Result<()> {
        unsafe { self.attrs.GetAllocatedString(k, v, len) }
    }
    fn GetBlobSize(&self, k: *const GUID) -> Result<u32> {
        unsafe { self.attrs.GetBlobSize(k) }
    }
    fn GetBlob(&self, k: *const GUID, buf: *mut u8, size: u32, got: *mut u32) -> Result<()> {
        unsafe {
            let b = std::slice::from_raw_parts_mut(buf, size as usize);
            self.attrs.GetBlob(k, b, Some(got))
        }
    }
    fn GetAllocatedBlob(&self, k: *const GUID, buf: *mut *mut u8, size: *mut u32) -> Result<()> {
        unsafe { self.attrs.GetAllocatedBlob(k, buf, size) }
    }
    fn GetUnknown(&self, k: *const GUID, riid: *const GUID, ppv: *mut *mut c_void) -> Result<()> {
        unsafe {
            let vt = Interface::vtable(&self.attrs);
            (vt.GetUnknown)(Interface::as_raw(&self.attrs), k, riid, ppv).ok()
        }
    }
    fn SetItem(&self, k: *const GUID, v: *const PROPVARIANT) -> Result<()> {
        unsafe { self.attrs.SetItem(k, v) }
    }
    fn DeleteItem(&self, k: *const GUID) -> Result<()> {
        unsafe { self.attrs.DeleteItem(k) }
    }
    fn DeleteAllItems(&self) -> Result<()> {
        unsafe { self.attrs.DeleteAllItems() }
    }
    fn SetUINT32(&self, k: *const GUID, v: u32) -> Result<()> {
        unsafe { self.attrs.SetUINT32(k, v) }
    }
    fn SetUINT64(&self, k: *const GUID, v: u64) -> Result<()> {
        unsafe { self.attrs.SetUINT64(k, v) }
    }
    fn SetDouble(&self, k: *const GUID, v: f64) -> Result<()> {
        unsafe { self.attrs.SetDouble(k, v) }
    }
    fn SetGUID(&self, k: *const GUID, v: *const GUID) -> Result<()> {
        unsafe { self.attrs.SetGUID(k, v) }
    }
    fn SetString(&self, k: *const GUID, v: &PCWSTR) -> Result<()> {
        unsafe { self.attrs.SetString(k, *v) }
    }
    fn SetBlob(&self, k: *const GUID, buf: *const u8, size: u32) -> Result<()> {
        unsafe {
            let b = std::slice::from_raw_parts(buf, size as usize);
            self.attrs.SetBlob(k, b)
        }
    }
    fn SetUnknown(&self, k: *const GUID, u: Ref<'_, IUnknown>) -> Result<()> {
        unsafe { self.attrs.SetUnknown(k, u.as_ref()) }
    }
    fn LockStore(&self) -> Result<()> {
        unsafe { self.attrs.LockStore() }
    }
    fn UnlockStore(&self) -> Result<()> {
        unsafe { self.attrs.UnlockStore() }
    }
    fn GetCount(&self) -> Result<u32> {
        unsafe { self.attrs.GetCount() }
    }
    fn GetItemByIndex(&self, i: u32, k: *mut GUID, v: *mut PROPVARIANT) -> Result<()> {
        unsafe { self.attrs.GetItemByIndex(i, k, Some(v)) }
    }
    fn CopyAllItems(&self, dest: Ref<'_, IMFAttributes>) -> Result<()> {
        unsafe { self.attrs.CopyAllItems(dest.as_ref()) }
    }
}

// --- COM-Einstieg ------------------------------------------------------------------

#[implement(IClassFactory)]
struct Factory;

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<'_, IUnknown>,
        riid: *const GUID,
        ppv: *mut *mut c_void,
    ) -> Result<()> {
        if outer.is_some() {
            return Err(Error::from(CLASS_E_NOAGGREGATION));
        }
        let a = Activator::create()?;
        unsafe { a.query(riid, ppv).ok() }
    }
    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

/// # Safety
/// Von COM aufgerufen.
#[no_mangle]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut c_void,
) -> HRESULT {
    if ppv.is_null() || rclsid.is_null() {
        return E_POINTER;
    }
    *ppv = std::ptr::null_mut();
    if *rclsid != CLSID_TABLESTON_CAM {
        return CLASS_E_CLASSNOTAVAILABLE;
    }
    let f: IClassFactory = Factory.into();
    f.query(riid, ppv)
}

/// Die DLL bleibt geladen, solange der Kameradienst läuft.
#[no_mangle]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

// --- für Tableston.exe: Kamera anlegen und wieder entfernen ------------------------------

/// Legt die virtuelle Kamera für den angemeldeten Nutzer an (verschwindet spätestens,
/// wenn Tableston beendet wird). `out` erhält einen Zeiger für `TablestonCamStop`.
///
/// # Safety
/// `name` muss ein nullterminierter UTF-16-Text sein, `out` gültig.
#[no_mangle]
pub unsafe extern "system" fn TablestonCamStart(name: PCWSTR, out: *mut *mut c_void) -> HRESULT {
    if out.is_null() || name.is_null() {
        return E_POINTER;
    }
    *out = std::ptr::null_mut();
    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    let r = (|| -> Result<IMFVirtualCamera> {
        MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        let id: Vec<u16> = CLSID_TABLESTON_CAM_STR.encode_utf16().chain(Some(0)).collect();
        let cam = MFCreateVirtualCamera(
            MFVirtualCameraType_SoftwareCameraSource,
            MFVirtualCameraLifetime_Session,
            MFVirtualCameraAccess_CurrentUser,
            name,
            PCWSTR(id.as_ptr()),
            None,
        )?;
        cam.Start(None)?;
        Ok(cam)
    })();
    match r {
        Ok(cam) => {
            *out = cam.into_raw();
            S_OK
        }
        Err(e) => e.code(),
    }
}

/// Entfernt die mit `TablestonCamStart` angelegte Kamera.
///
/// # Safety
/// `cam` muss von `TablestonCamStart` stammen und darf danach nicht mehr benutzt werden.
#[no_mangle]
pub unsafe extern "system" fn TablestonCamStop(cam: *mut c_void) {
    if cam.is_null() {
        return;
    }
    let cam = IMFVirtualCamera::from_raw(cam);
    let _ = cam.Stop();
    let _ = cam.Remove();
    let _ = cam.Shutdown();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(width: u32, height: u32, last: u32) -> [u8; HEADER_LEN] {
        let mut h = [0u8; HEADER_LEN];
        h[..4].copy_from_slice(MAGIC);
        for (i, n) in [width, height, last].iter().enumerate() {
            h[4 + i * 4..8 + i * 4].copy_from_slice(&n.to_le_bytes());
        }
        h
    }

    #[test]
    fn headers() {
        let f = Format::parse(&message(1920, 1080, 60)).unwrap();
        assert_eq!(f, Format { width: 1920, height: 1080, fps: 60 });
        assert!(f.header_ok(&message(1920, 1080, 1920 * 1080 * 3 / 2)));
        assert!(!f.header_ok(&message(1280, 720, 1280 * 720 * 3 / 2)));
        assert!(!f.header_ok(&[0; HEADER_LEN]));
        for (w, h, fps) in [(1921, 1080, 30), (0, 0, 30), (1280, 720, 0), (100_000, 720, 30)] {
            assert_eq!(Format::parse(&message(w, h, fps)), None);
        }
    }

    #[test]
    fn black_is_nv12() {
        let f = Format::default();
        let b = f.black_frame();
        assert_eq!(b.len(), 1280 * 720 * 3 / 2);
        assert_eq!((b[0], b[b.len() - 1]), (16, 128));
    }

    /// The real source in this process, read like a program would do it. Needs a free pipe:
    /// Tableston.exe must not have its webcam on.
    #[test]
    #[ignore]
    fn delivers_the_format_and_the_pictures() {
        use std::io::Write;
        use std::os::windows::io::FromRawHandle;
        use windows::Win32::System::Pipes::*;
        let f = Format { width: 1920, height: 1080, fps: 60 };
        let serve = |name: &'static str, all: Vec<Vec<u8>>| {
            std::thread::spawn(move || unsafe {
                let n: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
                let h = CreateNamedPipeW(PCWSTR(n.as_ptr()), PIPE_ACCESS_OUTBOUND, PIPE_TYPE_BYTE, 1, 1 << 22, 0, 0, None);
                let _ = ConnectNamedPipe(h, None);
                let mut p = std::fs::File::from_raw_handle(h.0);
                for part in all {
                    let _ = p.write_all(&part);
                }
                std::thread::sleep(Duration::from_secs(3));
            })
        };
        serve(FORMAT_PIPE, vec![message(1920, 1080, 60).to_vec()]);
        serve(PIPE_NAME, vec![message(1920, 1080, f.frame_len() as u32).to_vec(), vec![200; f.frame_len()]]);
        std::thread::sleep(Duration::from_millis(300));
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            MFStartup(MF_VERSION, MFSTARTUP_LITE).unwrap();
            let src: IMFMediaSource = Source::create().unwrap().cast().unwrap();
            let r = MFCreateSourceReaderFromMediaSource(&src, None).unwrap();
            let mt = r.GetCurrentMediaType(0).unwrap();
            assert_eq!(mt.GetUINT64(&MF_MT_FRAME_SIZE).unwrap(), (1920 << 32) | 1080);
            assert_eq!(mt.GetUINT64(&MF_MT_FRAME_RATE).unwrap(), (60 << 32) | 1);
            let mut bright = false;
            for _ in 0..30 {
                let mut sample = None;
                let mut flags = 0;
                r.ReadSample(0, 0, None, Some(&mut flags), None, Some(&mut sample)).unwrap();
                let Some(s) = sample else { continue };
                let b = s.ConvertToContiguousBuffer().unwrap();
                assert_eq!(b.GetCurrentLength().unwrap() as usize, f.frame_len());
                let mut p = std::ptr::null_mut();
                b.Lock(&mut p, None, None).unwrap();
                bright |= *p == 200;
                b.Unlock().unwrap();
            }
            assert!(bright);
        }
    }

    #[test]
    fn clsid_string_matches() {
        assert_eq!(format!("{{{:?}}}", CLSID_TABLESTON_CAM), CLSID_TABLESTON_CAM_STR);
    }
}
