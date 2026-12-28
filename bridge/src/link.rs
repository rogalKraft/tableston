//! The bridge role: finds the tablet, keeps the control connection, carries the streams.
//! The tablet's half and the wire format: android/…/Bridge.kt.
use crate::{hex, unhex, Config, NO_WINDOW, PIPE, WIFI_SERIAL};
use anyhow::{bail, Context, Result};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{mpsc, watch, Notify};
use tokio::time::timeout;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls;

const PORT: u16 = 27190;
/// local end of `adb forward` to the tablet's bridge port
const USB_PORT: u16 = 27192;
const VIDEO_PORT: u16 = 27183;
/// Interruptions shorter than this (Wi-Fi hiccup, cable plugged or pulled) do not make the tablet disappear for Tableston
const GRACE: Duration = Duration::from_secs(10);

#[derive(Clone, Copy, PartialEq, Debug)]
enum Via {
    Usb,
    Wifi,
}

struct Link {
    via: Via,
    addr: SocketAddr,
    tx: mpsc::UnboundedSender<String>,
}

struct Shared {
    cfg: Mutex<Config>,
    /// `serial, state` from the real adb
    devices: Mutex<Vec<(String, String)>>,
    link: Mutex<Option<Link>>,
    seen: Mutex<Option<Instant>>,
    /// the way in use; streams on the other way end when it changes, Tableston then reconnects at once
    way: watch::Sender<Option<Via>>,
    listeners: Mutex<HashMap<u16, tokio::task::JoinHandle<()>>>,
    started: Notify,
    /// app reinstalled: learn its certificate anew, over the cable only
    relearn: AtomicBool,
    /// the tablet is on the cable, but its app does not answer: Tableston has to look at it
    trouble: AtomicBool,
    /// the tablet knows us, but another PC is the chosen one
    elsewhere: AtomicBool,
    /// it has gone to another PC: the panel must not go on working on this one
    gone: Notify,
    /// what the tablet shows: PANEL, MONITOR or BOTH; empty while unknown
    mode: Mutex<String>,
    /// the app told its version (after a connection)
    version: Notify,
    /// the version as people know it, empty with apps before 1022
    version_name: Mutex<String>,
    last_stream_error: Mutex<String>,
}

static SHARED: std::sync::OnceLock<Arc<Shared>> = std::sync::OnceLock::new();

/// The tablet for the window (ui.rs).
pub fn tablet() -> serde_json::Value {
    let Some(sh) = SHARED.get() else { return serde_json::Value::Null };
    let via = lock(&sh.link).as_ref().map(|l| if l.via == Via::Usb { "usb" } else { "wifi" });
    let c = lock(&sh.cfg).clone();
    // a cable with a tablet that does not allow debugging yet shows up as "unauthorized"
    let cable: Vec<String> = lock(&sh.devices).iter().filter(|(s, _)| !s.contains("_adb-tls-") && !s.contains(':')).map(|(_, st)| st.clone()).collect();
    serde_json::json!({
        "paired": !c.pin.is_empty(), "elsewhere": via.is_none() && sh.elsewhere.load(SeqCst), "via": via, "cable": cable, "name": c.name, "model": c.model, "phone": c.phone, "app": c.version_code, "version": *lock(&sh.version_name),
        "mode": Some(lock(&sh.mode).clone()).filter(|m| !m.is_empty() && via.is_some()),
    })
}

pub fn is_phone() -> bool {
    SHARED.get().is_some_and(|sh| lock(&sh.cfg).phone)
}

/// What the page of the panel shows to host.rs. Both sides make it from the shared key (Bridge.kt).
pub fn panel_key() -> Option<String> {
    let key = lock(&SHARED.get()?.cfg).key.clone();
    Some(panel_key_of(&key))
}

fn panel_key_of(key: &str) -> String {
    hex(&Sha256::digest(format!("tableston-panel:{key}")))
}

/// Tells the tablet something, if it is there.
pub fn send(line: String) {
    if let Some(l) = SHARED.get().and_then(|sh| lock(&sh.link).as_ref().map(|l| l.tx.clone())) {
        let _ = l.send(line);
    }
}

/// The user wants the tablet back from another PC.
pub async fn take() -> Result<()> {
    let sh = SHARED.get().context("the bridge is starting")?;
    let addr = if cable(sh) { SocketAddr::from(([127, 0, 0, 1], USB_PORT)) } else { SocketAddr::new(lock(&sh.cfg).ip.parse()?, PORT) };
    dial(sh, addr, b'T', 0).await.map(|_| ())
}

pub fn set_mode(mode: &str) -> Result<()> {
    let sh = SHARED.get().context("the bridge is starting")?;
    match lock(&sh.link).as_ref() {
        Some(l) => l.tx.send(format!("mode {mode}"))?,
        None => bail!("tablet not connected"),
    }
    Ok(())
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn log(msg: &str) {
    use std::io::Write;
    let p = crate::dir().join("bridge.log");
    if std::fs::metadata(&p).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = std::fs::rename(&p, p.with_extension("old.log"));
    }
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
        let _ = writeln!(f, "{t} {msg}");
    }
}

pub fn run() -> Result<()> {
    tokio::runtime::Builder::new_multi_thread().worker_threads(3).enable_all().build()?.block_on(serve())
}

async fn serve() -> Result<()> {
    // only one bridge: the first instance of the pipe belongs to exactly one process
    let first = tokio::net::windows::named_pipe::ServerOptions::new().first_pipe_instance(true).create(PIPE)?;
    let sh = Arc::new(Shared {
        cfg: Mutex::new(Config::load()?),
        devices: Mutex::default(),
        link: Mutex::default(),
        seen: Mutex::default(),
        way: watch::Sender::new(None),
        listeners: Mutex::default(),
        started: Notify::new(),
        relearn: AtomicBool::new(false),
        trouble: AtomicBool::new(false),
        elsewhere: AtomicBool::new(false),
        gone: Notify::new(),
        mode: Mutex::default(),
        version: Notify::new(),
        version_name: Mutex::new(String::new()),
        last_stream_error: Mutex::default(),
    });
    let _ = SHARED.set(sh.clone());
    log("started");
    tokio::spawn(watch_adb(sh.clone()));
    tokio::spawn(keep_link(sh.clone()));
    crate::cursor::init();
    tokio::spawn(crate::host::run());
    tokio::spawn(crate::settings::run());
    tokio::spawn(crate::games::run());
    tokio::spawn(async {
        let _ = tokio::task::spawn_blocking(|| {
            crate::widget::renew();
            if let Err(e) = crate::discord::settle() {
                log(&format!("discord: {e:#}"));
            }
        }).await;
        crate::language::settle().await;
    });
    tokio::spawn(async {
        let mut t = tokio::time::interval(Duration::from_millis(120));
        loop {
            t.tick().await;
            crate::cursor::tick();
        }
    });
    let mut pipe = first;
    loop {
        pipe.connect().await?;
        let client = pipe;
        pipe = tokio::net::windows::named_pipe::ServerOptions::new().create(PIPE)?;
        let sh = sh.clone();
        tokio::spawn(async move {
            let mut r = BufReader::new(client);
            let mut line = String::new();
            if timeout(Duration::from_secs(5), r.read_line(&mut line)).await.is_ok() {
                // the zero byte ends the answer: the client need not wait for the pipe to close
                let answer = command(&sh, line.trim()).await + "\0";
                let _ = r.write_all(answer.as_bytes()).await;
                let _ = r.flush().await;
                // waits until the client has read everything
                let _ = timeout(Duration::from_secs(2), r.read_line(&mut line)).await;
            }
        });
    }
}

// --- Commands from the adb role -------------------------------------------------

async fn command(sh: &Arc<Shared>, cmd: &str) -> String {
    let (name, arg) = cmd.split_once(' ').unwrap_or((cmd, ""));
    let r = match name {
        "hello" => Ok(()),
        "list" => return list(sh),
        "update" => update(sh, arg).await,
        "adopt" => adopt(sh, arg).await,
        "install" => install(sh, arg).await,
        "dial" => crate::host::dial(arg),
        "keyboard" => match lock(&sh.link).as_ref() {
            Some(l) => l.tx.send("keyboard".into()).map_err(Into::into),
            None => Err(anyhow::anyhow!("tablet not connected")),
        },
        "cable" if !cable(sh) => Err(anyhow::anyhow!("no cable")),
        "cable" => Ok(()),
        "start" => start_app(sh, arg).await,
        "listen" => listen(sh, arg).await,
        "unlisten" => {
            if let Some(t) = arg.parse().ok().and_then(|p: u16| lock(&sh.listeners).remove(&p)) {
                t.abort();
                let _ = t.await; // the port is free only after this
            }
            Ok(())
        }
        _ => Err(anyhow::anyhow!("unknown command")),
    };
    r.map_or_else(|e| format!("{e:#}"), |()| "ok".into())
}

fn cable(sh: &Shared) -> bool {
    let serial = lock(&sh.cfg).serial.clone();
    lock(&sh.devices).iter().any(|(s, st)| *s == serial && st == "device")
}

/// The tablet is always the same device for Tableston, whichever way it is reached: otherwise the
/// monitor would be removed and added again on every plugging, and the windows on it moved away.
fn list(sh: &Shared) -> String {
    let own = lock(&sh.cfg).serial.clone();
    let linked = lock(&sh.link).is_some() || lock(&sh.seen).is_some_and(|t| t.elapsed() < GRACE);
    let mut out: String = lock(&sh.devices)
        .iter()
        .filter(|(s, st)| !s.contains("_adb-tls-") && (*s != own || !linked && (st != "device" || sh.trouble.load(SeqCst))))
        .map(|(s, st)| format!("{s}\t{st}\n"))
        .collect();
    if linked {
        out += &format!("{WIFI_SERIAL}\tdevice\n");
    }
    out
}

/// Makes a tablet on the cable ours. Its app is installed already (Tableston saw to that).
async fn adopt(sh: &Shared, serial: &str) -> Result<()> {
    if !lock(&sh.devices).iter().any(|(s, st)| s == serial && st == "device") {
        bail!("{serial} is not connected");
    }
    {
        let mut c = lock(&sh.cfg);
        if c.serial != serial {
            c.serial = serial.into();
            // another tablet: its certificate and address are learnt anew
            c.pin.clear();
            c.ip.clear();
            c.save()?;
            log("new tablet adopted");
        }
    }
    let ask = |args: &'static [&'static str]| async move { adb_run(sh, args).await.map(|o| o.trim().to_string()).unwrap_or_default() };
    let (maker, model) = (ask(&["shell", "getprop", "ro.product.manufacturer"]).await, ask(&["shell", "getprop", "ro.product.model"]).await);
    let name = ask(&["shell", "settings", "get", "global", "device_name"]).await;
    describe(sh, None, &maker, &model, &name)?;
    sh.trouble.store(false, SeqCst);
    Ok(())
}

fn describe(sh: &Shared, version: Option<u32>, maker: &str, model: &str, name: &str) -> Result<()> {
    let clean = |s: &str| s.chars().filter(|c| !c.is_control()).take(48).collect::<String>().trim().to_string();
    let mut c = lock(&sh.cfg);
    let old = (c.version_code, c.maker.clone(), c.model.clone(), c.name.clone());
    c.version_code = version.unwrap_or(c.version_code);
    (c.maker, c.model) = (clean(maker), clean(model));
    c.name = Some(clean(name)).filter(|n| !n.is_empty() && n != "null").unwrap_or_else(|| c.model.clone());
    if old != (c.version_code, c.maker.clone(), c.model.clone(), c.name.clone()) {
        c.save()?;
    }
    Ok(())
}

/// New version of the app: over the cable with adb, otherwise the app installs it itself.
/// Done only when the new version has reported back.
async fn install(sh: &Shared, apk: &str) -> Result<()> {
    let old = lock(&sh.cfg).version_code;
    if cable(sh) {
        let serial = lock(&sh.cfg).serial.clone();
        let out = timeout(Duration::from_secs(280), adb(sh).args(["-s", &serial, "install", "-r", apk]).output()).await.context("the tablet does not answer")??;
        let said = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
        if !out.status.success() || said.contains("Failure") {
            bail!("{}", said.trim());
        }
    } else {
        update(sh, apk).await?;
    }
    // true: the new version is there; false: the tablet has come back with the old one
    let back = || async {
        // created before the look, so that no message falls in between
        let told = sh.version.notified();
        if lock(&sh.cfg).version_code <= old {
            told.await;
        }
        lock(&sh.cfg).version_code > old
    };
    let newer = || async { while !back().await {} };
    // Android 11 and Play Protect want the user to agree on the tablet. Older apps lose the
    // question when they are not in front, and often the first try only starts the app anew: so it
    // is sent once more, at once when that has happened.
    if timeout(Duration::from_secs(120), back()).await == Ok(true) {
        return Ok(());
    }
    if !cable(sh) {
        log("update: no answer, sending it again");
        if let Err(e) = update(sh, apk).await {
            log(&format!("update: {e:#}"));
        }
    }
    timeout(Duration::from_secs(120), newer()).await.context("the tablet did not come back with the new version")
}

/// SHA-256 of the certificate PhoneBox shows on its local HTTPS port; the tablet pins it.
async fn panel_pin(port: u16) -> Result<String> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let check = Arc::new(Pinned { pin: None, seen: Mutex::default(), provider: provider.clone() });
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(check.clone())
        .with_no_client_auth();
    let tcp = TcpStream::connect(("127.0.0.1", port)).await?;
    let name = rustls::pki_types::ServerName::try_from("localhost")?;
    let shake = tokio_rustls::TlsConnector::from(Arc::new(tls)).connect(name, tcp);
    let _ = timeout(Duration::from_secs(3), shake).await?;
    let seen = *lock(&check.seen);
    Ok(hex(&seen.context("no certificate")?))
}

/// Remembers the panel's certificate. true = it is another one than the tablet knows.
async fn learn_panel(sh: &Shared, tries: u32) -> bool {
    let port = lock(&sh.cfg).panel_port;
    // right after the first start PhoneBox may still be busy, on a slow PC for long
    for i in 0..tries {
        if i > 0 {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        if let Ok(p) = panel_pin(port).await {
            let mut c = lock(&sh.cfg);
            if c.panel_pin == p {
                return false;
            }
            c.panel_pin = p;
            let _ = c.save();
            return true;
        }
    }
    false
}

async fn start_app(sh: &Shared, token: &str) -> Result<()> {
    if unhex(token).is_none() {
        bail!("bad token");
    }
    let done = sh.started.notified();
    match lock(&sh.link).as_ref() {
        Some(l) => l.tx.send(format!("start {token}"))?,
        None => bail!("tablet not connected"),
    }
    timeout(Duration::from_secs(8), done).await.context("tablet did not answer")
}

/// Stands in for `adb forward tcp:port tcp:port`.
async fn listen(sh: &Arc<Shared>, port: &str) -> Result<()> {
    let port: u16 = port.parse()?;
    if lock(&sh.listeners).get(&port).is_some_and(|t| !t.is_finished()) {
        return Ok(());
    }
    let l = TcpListener::bind(("127.0.0.1", port)).await?;
    let kind = if port == VIDEO_PORT { b'V' } else { b'A' };
    let s = sh.clone();
    let task = tokio::spawn(async move {
        while let Ok((local, _)) = l.accept().await {
            let sh = s.clone();
            tokio::spawn(async move {
                // between two ways there is no link for a moment: wait instead of hanging up
                let mut way = sh.way.subscribe();
                let found = timeout(Duration::from_secs(6), async {
                    loop {
                        let link = lock(&sh.link).as_ref().map(|l| (l.via, l.addr));
                        match link {
                            Some(l) => return l,
                            None => tokio::time::sleep(Duration::from_millis(50)).await,
                        }
                    }
                });
                let Ok((via, addr)) = found.await else { return };
                match dial(&sh, addr, kind, 0).await {
                    Ok(remote) => tokio::select! {
                        () = join(local, remote, kind == b'V') => {}
                        _ = way.wait_for(|w| w.is_some_and(|w| w != via)) => {}
                    },
                    Err(e) => {
                        // Tableston.exe tries again all the time: say it once
                        let e = format!("stream {}: {e:#}", kind as char);
                        let mut last = lock(&sh.last_stream_error);
                        if *last != e {
                            log(&e);
                            *last = e;
                        }
                    }
                }
            });
        }
    });
    lock(&sh.listeners).insert(port, task);
    Ok(())
}

/// `touch`: the stream carries touches from the tablet, which the pointer keeper wants to see.
async fn join(mut a: TcpStream, mut b: TlsStream<TcpStream>, touch: bool) {
    let _ = a.set_nodelay(true);
    if !touch {
        let _ = tokio::io::copy_bidirectional_with_sizes(&mut a, &mut b, 64 * 1024, 64 * 1024).await;
        return;
    }
    let (mut ar, mut aw) = a.split();
    let (mut br, mut bw) = tokio::io::split(b);
    let out = async {
        let mut buf = vec![0; 64 * 1024];
        while let Ok(n @ 1..) = ar.read(&mut buf).await {
            if bw.write_all(&buf[..n]).await.is_err() || bw.flush().await.is_err() {
                break;
            }
        }
    };
    let back = async {
        let mut tap = crate::cursor::Tap::default();
        let mut buf = vec![0; 64 * 1024];
        while let Ok(n @ 1..) = br.read(&mut buf).await {
            tap.see(&buf[..n]);
            if aw.write_all(&buf[..n]).await.is_err() {
                break;
            }
        }
    };
    // one end closed: the whole stream is over
    tokio::select! { () = out => {} () = back => {} }
}

// --- Real adb: is the cable there? ------------------------------------------------

fn adb(sh: &Shared) -> tokio::process::Command {
    let mut c = tokio::process::Command::new(&lock(&sh.cfg).adb);
    c.creation_flags(NO_WINDOW).kill_on_drop(true).stdin(std::process::Stdio::null());
    c
}

async fn adb_run(sh: &Shared, args: &[&str]) -> Result<String> {
    let serial = lock(&sh.cfg).serial.clone();
    let out = timeout(Duration::from_secs(10), adb(sh).args(["-s", &serial]).args(args).output())
        .await
        .context("adb does not answer")??;
    if !out.status.success() {
        bail!("adb {}: {}", args[0], String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

async fn watch_adb(sh: Arc<Shared>) {
    loop {
        if let Err(e) = track(&sh).await {
            log(&format!("adb: {e:#}"));
        }
        lock(&sh.devices).clear();
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

async fn track(sh: &Shared) -> Result<()> {
    // a server that starts only now would write its greeting into the list
    let _ = adb(sh).arg("start-server").output().await;
    let mut child = adb(sh)
        .arg("track-devices")
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()?;
    let mut out = child.stdout.take().context("no output")?;
    loop {
        let mut n = [0u8; 4];
        out.read_exact(&mut n).await?;
        let mut body = vec![0; usize::from_str_radix(std::str::from_utf8(&n)?, 16)?];
        out.read_exact(&mut body).await?;
        *lock(&sh.devices) = String::from_utf8_lossy(&body)
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .map(|(s, st)| (s.to_string(), st.trim().to_string()))
            .collect();
    }
}

// --- Link ------------------------------------------------------------------------

async fn keep_link(sh: Arc<Shared>) {
    let mut provisioned: Option<Instant> = None;
    let mut last_error = String::new();
    loop {
        let via = if cable(&sh) { Via::Usb } else { Via::Wifi };
        let r = match via {
            Via::Usb => usb(&sh, &mut provisioned).await,
            Via::Wifi => wifi(&sh).await,
        };
        *lock(&sh.link) = None;
        if let Err(e) = r {
            let e = format!("{via:?}: {e:#}");
            if e != last_error {
                log(&e);
                last_error = e;
            }
        } else {
            last_error.clear();
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

async fn usb(sh: &Arc<Shared>, provisioned: &mut Option<Instant>) -> Result<()> {
    adb_run(sh, &["forward", &format!("tcp:{USB_PORT}"), &format!("tcp:{PORT}")]).await?;
    let r = control(sh, Via::Usb, SocketAddr::from(([127, 0, 0, 1], USB_PORT))).await;
    // chosen on the tablet: plugging in a cable must not undo that
    if r.is_err() && !sh.elsewhere.load(SeqCst) && provisioned.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
        // first time, app reinstalled or not running: hand over the key again
        if provisioned.is_some() {
            sh.trouble.store(true, SeqCst); // it did not help the last time
        }
        *provisioned = Some(Instant::now());
        learn_panel(sh, 1).await; // not known yet: control() tells it later
        hand_over(sh).await?;
        sh.relearn.store(true, SeqCst);
        log("key handed to the tablet over the cable");
    }
    r
}

/// Only adb may open ".Connect", so the tablet knows that this comes from the cable.
async fn hand_over(sh: &Shared) -> Result<()> {
    let c = lock(&sh.cfg).clone();
    let activity = format!("{}/{}.Connect", c.package, c.package);
    let mut args = vec!["shell", "am", "start", "-n", &activity, "--es", "bridge_key", &c.key];
    if c.panel_pin.len() == 64 {
        args.extend(["--es", "panel_url", "https://127.0.0.1:8767/panel/", "--es", "panel_pin", &c.panel_pin]);
    }
    let said = adb_run(sh, &args).await?;
    if said.contains("Error") {
        bail!("{}", said.trim());
    }
    Ok(())
}

async fn wifi(sh: &Arc<Shared>) -> Result<()> {
    if unhex(&lock(&sh.cfg).pin).is_none() {
        bail!("not paired yet: plug in the cable once");
    }
    let ip = lock(&sh.cfg).ip.clone();
    let first = match ip.parse() {
        Ok(ip) => control(sh, Via::Wifi, SocketAddr::new(ip, PORT)).await,
        Err(_) => Err(anyhow::anyhow!("address unknown")),
    };
    let Err(e) = first else { return Ok(()) };
    if e.to_string().contains("another PC") {
        // found, only not ours at the moment: no search, and soon again
        tokio::time::sleep(Duration::from_millis(700)).await;
        return Err(e);
    }
    let found = search().await.with_context(|| format!("{e:#}"))?;
    if found.ip().to_string() == ip {
        return Err(e);
    }
    control(sh, Via::Wifi, found).await?;
    Ok(())
}

/// Asks the local network where the tablet is. Whoever answers still has to prove itself
/// with the pinned certificate.
async fn search() -> Result<SocketAddr> {
    let u = UdpSocket::bind("0.0.0.0:0").await?;
    u.set_broadcast(true)?;
    u.send_to(b"tableston?", ("255.255.255.255", PORT)).await?;
    let mut buf = [0u8; 64];
    let (n, from) = timeout(Duration::from_secs(2), u.recv_from(&mut buf)).await.context("tablet not found")??;
    if &buf[..n] != b"tableston!" {
        bail!("strange answer from {from}");
    }
    Ok(SocketAddr::new(from.ip(), PORT))
}

/// Holds the control connection until it breaks or the other way (cable / Wi-Fi) is wanted.
async fn control(sh: &Arc<Shared>, via: Via, addr: SocketAddr) -> Result<()> {
    let stream = dial(sh, addr, b'C', 0).await?;
    let (r, mut w) = tokio::io::split(stream);
    let mut lines = BufReader::new(r).lines();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    *lock(&sh.link) = Some(Link { via, addr, tx });
    sh.way.send_replace(Some(via));
    log(&format!("connected: {via:?} {addr}"));
    sh.trouble.store(false, SeqCst);
    send(crate::theme::line());
    send(crate::language::line());
    send(format!("pc {}", std::env::var("COMPUTERNAME").unwrap_or_default()));
    {
        let sh = sh.clone();
        tokio::spawn(async move {
            let new = learn_panel(&sh, 60).await;
            let pin = lock(&sh.cfg).panel_pin.clone();
            if pin.len() == 64 {
                send(format!("panel {pin}"));
            } else {
                log("the panel does not answer");
            }
            // apps before 1028 do not know this line
            if new && via == Via::Usb && lock(&sh.cfg).version_code < 1028 {
                let _ = hand_over(&sh).await;
            }
        });
    }
    if via == Via::Wifi {
        remember_ip(sh, addr.ip().to_string());
    } else if let Ok(o) = adb_run(sh, &["shell", "ip", "-f", "inet", "addr", "show", "wlan0"]).await {
        if let Some(ip) = o.split("inet ").nth(1).and_then(|s| s.split('/').next()) {
            remember_ip(sh, ip.trim().to_string());
        }
    }
    let mut tick = tokio::time::interval(Duration::from_secs(2));
    let mut heard = Instant::now();
    loop {
        tokio::select! {
            _ = tick.tick() => {
                if cable(sh) != (via == Via::Usb) {
                    log("switching between cable and Wi-Fi");
                    return Ok(());
                }
                if heard.elapsed() > Duration::from_secs(7) {
                    bail!("tablet went silent");
                }
                w.write_all(b"ping\n").await?;
            }
            Some(line) = rx.recv() => w.write_all(format!("{line}\n").as_bytes()).await?,
            line = lines.next_line() => {
                let Some(line) = line? else { bail!("tablet closed the connection") };
                heard = Instant::now();
                *lock(&sh.seen) = Some(heard);

                if line == "ok" {
                    sh.started.notify_waiters();
                } else if let Some((code, rest)) = line.strip_prefix("app ").and_then(|s| s.split_once(' ')) {
                    // app <versionCode> <maker>|<model>|<name>
                    let mut it = rest.splitn(3, '|');
                    let mut next = || it.next().unwrap_or("");
                    let (maker, model, name) = (next(), next(), next());
                    describe(sh, code.parse().ok(), maker, model, name)?;
                    sh.version.notify_waiters();
                } else if let Some((what, id)) = line.split_once(' ').and_then(|(w, s)| Some((w, s.parse::<u32>().ok()?))).filter(|(w, _)| matches!(*w, "voice" | "hear")) {
                    // hear: a block of the panel wants the text for itself
                    let typed = what == "voice";
                    let (sh, tx) = (sh.clone(), lock(&sh.link).as_ref().map(|l| l.tx.clone()));
                    tokio::spawn(async move {
                        let answer = match dictation(&sh, addr, id, typed).await {
                            Ok(text) => format!("said {id} {text}"),
                            Err(e) => {
                                log(&format!("dictation: {e:#}"));
                                format!("unsaid {id} {}", crate::dictation::ready().await.err().unwrap_or(""))
                            }
                        };
                        if let Some(tx) = tx {
                            let _ = tx.send(answer);
                        }
                    });
                } else if let Some(v) = line.strip_prefix("version ").filter(|v| v.len() <= 20 && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '.')) {
                    *lock(&sh.version_name) = v.into();
                } else if let Some(k) = line.strip_prefix("kind ") {
                    let changed = {
                        let mut c = lock(&sh.cfg);
                        let changed = c.phone != (k == "phone");
                        if changed {
                            c.phone = !c.phone;
                            c.save()?;
                        }
                        changed
                    };
                    if changed {
                        tokio::spawn(crate::language::settle());
                    }
                } else if let Some(m) = line.strip_prefix("mode ").filter(|m| matches!(*m, "PANEL" | "MONITOR" | "BOTH")) {
                    *lock(&sh.mode) = m.into();
                } else if let Some(k) = line.strip_prefix("key ") {
                    if !crate::ui::admin_key(k).await {
                        if let Err(e) = crate::keys::press(k) {
                            log(&format!("keyboard: {e:#}"));
                        }
                    }
                } else if line == "voice?" {
                    // asked when the user starts to speak: better told now than after a minute of talking
                    if let Some(tx) = lock(&sh.link).as_ref().map(|l| l.tx.clone()) {
                        tokio::spawn(async move { tx.send(format!("voice {}", crate::dictation::ready().await.err().unwrap_or("ok"))) });
                    }
                } else if line == "pair" {
                    // the panel on the tablet is new to PhoneBox and shows its question for a code
                    if let Some(tx) = lock(&sh.link).as_ref().map(|l| l.tx.clone()) {
                        tokio::spawn(async move {
                            match crate::host::panel_code().await {
                                Ok(code) => {
                                    let _ = tx.send(format!("code {code}"));
                                }
                                Err(e) => log(&format!("panel pairing: {e:#}")),
                            }
                        });
                    }
                } else if let Some(text) = line.strip_prefix("log ") {
                    log(&format!("tablet: {text}"));
                } else if let Some(name) = line.strip_prefix("run ") {
                    if let Err(e) = crate::actions::run(name) {
                        log(&e);
                    }
                } else if let Some((what, id)) = line.split_once(' ').and_then(|(w, s)| Some((w, s.parse::<u32>().ok()?))).filter(|(w, _)| matches!(*w, "panel" | "host")) {
                    let port = if what == "panel" { lock(&sh.cfg).panel_port } else { crate::host::PORT };
                    let sh = sh.clone();
                    tokio::spawn(async move {
                        let Ok(local) = TcpStream::connect(("127.0.0.1", port)).await else { return };
                        if let Ok(remote) = dial(&sh, addr, b'P', id).await {
                            tokio::select! { () = join(local, remote, false) => {} () = sh.gone.notified() => {} }
                        }
                    });
                }
            }
        }
        w.flush().await?;
    }
}

/// Sends a new version of the app. Android only accepts it when it is signed like the old one.
async fn update(sh: &Shared, path: &str) -> Result<()> {
    let apk = std::fs::read(path).with_context(|| path.to_string())?;
    let addr = lock(&sh.link).as_ref().map(|l| l.addr).context("tablet not connected")?;
    let mut s = dial(sh, addr, b'U', 0).await?;
    s.write_u32(u32::try_from(apk.len())?).await?;
    s.write_all(&apk).await?;
    s.flush().await?;
    let mut ok = [0u8; 1];
    timeout(Duration::from_secs(60), s.read_exact(&mut ok)).await.context("no answer")?.context("tablet refused the update")?;
    log(&format!("update sent: {} bytes", apk.len()));
    Ok(())
}

/// Fetches a recording from the tablet, lets Hex read it and types the result if wanted.
async fn dictation(sh: &Shared, addr: SocketAddr, id: u32, typed: bool) -> Result<String> {
    let mut s = dial(sh, addr, b'R', id).await?;
    let wav = timeout(Duration::from_secs(20), async {
        let n = s.read_u32().await? as usize;
        if n > 20_000_000 {
            bail!("recording too long");
        }
        let mut wav = vec![0; n];
        s.read_exact(&mut wav).await?;
        Ok(wav)
    })
    .await
    .context("recording did not arrive")??;
    let text = crate::voice::transcribe(&wav).await?;
    if typed && !text.is_empty() {
        let typed = format!("{text} ");
        tokio::task::spawn_blocking(move || crate::voice::type_text(&typed)).await??;
    }
    Ok(text)
}

fn remember_ip(sh: &Shared, ip: String) {
    let mut c = lock(&sh.cfg);
    if c.ip != ip && ip.parse::<std::net::IpAddr>().is_ok() {
        c.ip = ip;
        let _ = c.save();
    }
}

async fn dial(sh: &Shared, addr: SocketAddr, kind: u8, id: u32) -> Result<TlsStream<TcpStream>> {
    let (key, pin) = {
        let c = lock(&sh.cfg);
        let anew = addr.ip().is_loopback() && sh.relearn.load(SeqCst);
        (unhex(&c.key).context("bad key")?, unhex(&c.pin).filter(|_| !anew))
    };
    if pin.is_none() && !addr.ip().is_loopback() {
        bail!("not paired");
    }
    let tcp = timeout(Duration::from_secs(3), TcpStream::connect(addr)).await.context("no connection")??;
    tcp.set_nodelay(true)?;
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let check = Arc::new(Pinned { pin, seen: Mutex::default(), provider: provider.clone() });
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(check.clone())
        .with_no_client_auth();
    let name = rustls::pki_types::ServerName::try_from("tableston.local")?;
    let connector = tokio_rustls::TlsConnector::from(Arc::new(tls));
    let mut s = timeout(Duration::from_secs(5), connector.connect(name, tcp)).await.context("TLS timeout")??;
    let mut head = Vec::from(key);
    head.push(kind);
    head.extend(id.to_be_bytes());
    s.write_all(&head).await?;
    s.flush().await?;
    let mut ok = [0u8; 1];
    timeout(Duration::from_secs(5), s.read_exact(&mut ok)).await.context("no answer")??;
    sh.elsewhere.store(ok[0] == 2, SeqCst);
    if ok[0] == 2 {
        sh.gone.notify_waiters();
        bail!("the tablet is with another PC");
    }
    if ok[0] != 1 {
        bail!("tablet rejects the key");
    }
    if pin.is_none() {
        // reached through the cable, which USB debugging already authenticates: trust and remember
        let seen = *lock(&check.seen);
        if let Some(p) = seen {
            let mut c = lock(&sh.cfg);
            c.pin = hex(&p);
            c.save()?;
            sh.relearn.store(false, SeqCst);
        }
    }
    Ok(s)
}

/// Accepts exactly the tablet's certificate, whatever its name or dates say.
#[derive(Debug)]
struct Pinned {
    pin: Option<[u8; 32]>,
    seen: Mutex<Option<[u8; 32]>>,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl rustls::client::danger::ServerCertVerifier for Pinned {
    fn verify_server_cert(
        &self,
        cert: &rustls::pki_types::CertificateDer<'_>,
        _: &[rustls::pki_types::CertificateDer<'_>],
        _: &rustls::pki_types::ServerName<'_>,
        _: &[u8],
        _: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        let sha: [u8; 32] = Sha256::digest(cert.as_ref()).into();
        *lock(&self.seen) = Some(sha);
        if self.pin.is_some_and(|p| p != sha) {
            return Err(rustls::Error::General("not the paired tablet".into()));
        }
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &rustls::pki_types::CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls12_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }

    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &rustls::pki_types::CertificateDer<'_>,
        d: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(m, c, d, &self.provider.signature_verification_algorithms)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

#[cfg(test)]
mod tests {
    /// The same value as in DeviceTest.kt
    #[test]
    fn both_sides_make_the_same_key() {
        assert_eq!(super::panel_key_of("00ff"), "3c29907131dcb5968a4e47856d7b8dffc11265e880beedd0518fcd2336f5a2af");
    }
}
