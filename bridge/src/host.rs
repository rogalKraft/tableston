//! What iCUE widgets get from the PC beyond PhoneBox's data: links, FPS, the number of
//! notifications, watched files, dial events, album art and lasting storage.
//!
//! The widget side is icue/runtime.js. It connects to 127.0.0.1:8768 (on the tablet the app
//! carries that port over the bridge) and shows the key that install.js gave this widget. The key
//! leads to its entry in widgets.json; nothing beyond the plugins and paths named there is served.
use crate::facts::{self, Facts};
use anyhow::{bail, Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{broadcast, watch};
use tokio_tungstenite::tungstenite::{protocol::WebSocketConfig, Message};

pub const PORT: u16 = 8768;
const PANEL: &str = "127.0.0.1:18765";
const MAX_TEXT: u64 = 1 << 20;
const MAX_STORE: usize = 5 << 20;
const MAX_FILE: u64 = 64 << 20;
const MAX_WATCHES: usize = 32;

#[derive(Deserialize, Clone, Default)]
struct Widget {
    id: String,
    #[serde(default)]
    plugins: HashSet<String>,
    /// file and folder permissions of the manifest, approved during the installation
    #[serde(default)]
    files: Vec<Allowed>,
    /// domains the widget may read through us
    #[serde(default)]
    sites: Vec<String>,
    /// "pc", "home": where near.rs may connect to for it
    #[serde(default)]
    near: Vec<String>,
}

#[derive(Deserialize, Clone)]
struct Allowed {
    #[serde(rename = "type")]
    kind: String,
    path: String,
}

fn dials() -> &'static broadcast::Sender<(String, u32)> {
    static S: OnceLock<broadcast::Sender<(String, u32)>> = OnceLock::new();
    S.get_or_init(|| broadcast::channel(16).0)
}

/// `tableston-bridge dial <index> [press|long-press]`: the tablet has no dials of its own.
pub fn dial(arg: &str) -> Result<()> {
    let (index, kind) = arg.split_once(' ').unwrap_or((arg, "press"));
    if !matches!(kind, "press" | "long-press") {
        bail!("press or long-press");
    }
    dials().send((kind.into(), index.parse()?)).map(|_| ()).map_err(|_| anyhow::anyhow!("no widget listens"))
}

pub async fn run() {
    let (tx, rx) = watch::channel(Facts::default());
    tokio::spawn(facts::sample(tx));
    loop {
        match TcpListener::bind(("127.0.0.1", PORT)).await {
            Ok(l) => {
                while let Ok((s, _)) = l.accept().await {
                    let rx = rx.clone();
                    tokio::spawn(async move {
                        if let Err(e) = serve(s, rx).await {
                            crate::link::log(&format!("widget: {e:#}"));
                        }
                    });
                }
            }
            Err(e) => crate::link::log(&format!("widget port: {e}")),
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn serve(mut s: TcpStream, rx: watch::Receiver<Facts>) -> Result<()> {
    let _ = s.set_nodelay(true);
    let (head, size) = tokio::time::timeout(Duration::from_secs(5), head(&s)).await.context("no request")??;
    let target = head.lines().next().and_then(|l| l.split(' ').nth(1)).unwrap_or("").to_string();
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    if let Some(what) = path.strip_prefix("/panel") {
        // the page of the panel itself, through Device.kt; widgets do not know this key
        let key = header(&head, "x-tableston-key");
        let Some(own) = crate::link::panel_key().filter(|k| k == key) else {
            return answer(&mut s, "403 Forbidden", "{}").await;
        };
        let (method, what, query) = (head.split(' ').next().unwrap_or("").to_string(), what.to_string(), query.to_string());
        if method == "POST" && PASSED.contains(&what.as_str()) {
            let mut body = body_of(&mut s, &head, size).await?;
            // a long text to type would not fit into the head of a request, so it travels as the body
            let query = if header(&head, "x-tableston-query").is_empty() { query } else { String::from_utf8(std::mem::take(&mut body))? };
            if query.contains(|c: char| c.is_whitespace() || c.is_control()) {
                return answer(&mut s, "400 Bad Request", "{}").await;
            }
            let kind = if body.is_empty() { "" } else { "Content-Type: application/json\r\n" };
            let r = panel_within(Duration::from_secs(45), "POST", &format!("/api{what}?{query}"), &format!("X-PhoneBox-Panel: 1\r\n{kind}"), &body).await;
            return match r {
                Ok((status, b)) => reply(&mut s, &format!("{status} Answer"), "application/json", &b).await,
                Err(_) => answer(&mut s, "502 No Panel", "{}").await,
            };
        }
        if (method.as_str(), what.as_str()) == ("GET", "/controls/state") {
            let q = if query == "levels=true" { "?levels=true" } else { "" };
            let r = panel("GET", &format!("/api/controls/state{q}"), "X-PhoneBox-Panel: 1\r\n", b"").await;
            return match r.and_then(|(status, b)| if status == 200 { crate::equalizer::into(&b) } else { bail!("panel: {status}") }) {
                Ok(b) => reply(&mut s, "200 OK", "application/json", &b).await,
                Err(_) => answer(&mut s, "502 No Panel", "{}").await,
            };
        }
        if (method.as_str(), what.as_str()) == ("POST", "/controls/command/equalizer") {
            let r = tokio::task::spawn_blocking(move || crate::equalizer::command(&query)).await?;
            let body = match r {
                Ok(()) => json!({ "ok": true }),
                Err(e) => json!({ "ok": false, "error": format!("{e:#}") }),
            };
            return answer(&mut s, "200 OK", &body.to_string()).await;
        }
        return match tokio::task::spawn_blocking(move || crate::apps::answer(&method, &what, &query, &own)).await? {
            Ok((status, kind, body)) => reply(&mut s, status, kind, &body).await,
            Err(e) => answer(&mut s, "400 Bad Request", &json!({ "error": format!("{e:#}") }).to_string()).await,
        };
    }
    let (key, rest) = query.split_once('&').unwrap_or((query, ""));
    let widget = key.strip_prefix("t=").and_then(find);
    let Some(widget) = widget else {
        return answer(&mut s, "403 Forbidden", "{}").await;
    };
    if path == "/near" {
        let url = rest.strip_prefix("u=").and_then(decode).unwrap_or_default();
        return crate::near::relay(s, &head, size, &url, &widget.near).await;
    }
    if head.to_ascii_lowercase().contains("upgrade: websocket") {
        let limits = WebSocketConfig::default().max_message_size(Some(MAX_STORE + 4096)).max_frame_size(Some(MAX_STORE + 4096));
        let ws = tokio_tungstenite::accept_async_with_config(s, Some(limits)).await?;
        return session(ws, widget, rx).await;
    }
    if path == "/fetch" && head.starts_with("GET ") {
        let page = match rest.strip_prefix("u=").and_then(decode) {
            Some(u) => crate::web::get(&u, &widget.sites).await,
            None => Err(anyhow::anyhow!("no address")),
        };
        return match page {
            Ok(p) => reply(&mut s, &format!("{} Answer", p.status), &p.kind, &p.body).await,
            // 599: not an answer of the site; runtime.js shows its own error then
            Err(e) => reply(&mut s, "599 Not Fetched", "text/plain", format!("{e:#}").as_bytes()).await,
        };
    }
    if path == "/file" {
        let page = rest.strip_prefix("p=").and_then(decode).and_then(|p| file(&widget.files, &p));
        return match page {
            Some((kind, body)) => reply(&mut s, "200 OK", kind, &body).await,
            None => reply(&mut s, "404 Not Found", "text/plain", b"").await,
        };
    }
    if path == "/media" {
        let file = rest.strip_prefix("n=").and_then(|n| media_path(&widget.id, n));
        return match file.and_then(|f| Some((crate::widget::content_type(f.to_str()?), std::fs::read(&f).ok()?))) {
            Some((kind, body)) => reply(&mut s, "200 OK", kind, &body).await,
            None => reply(&mut s, "404 Not Found", "text/plain", b"").await,
        };
    }
    if path == "/discord" && widget.plugins.contains("Discordprovider") {
        let method = head.split(' ').next().unwrap_or("");
        let ask = rest.strip_prefix("p=").and_then(decode).filter(|p| is_discord(method, p));
        if let Some(ids) = ask.as_deref().and_then(|p| p.strip_prefix("/watch?guilds=")) {
            let ids = ids.to_string();
            tokio::spawn(async move {
                if let Err(e) = crate::discord::name_people(&ids).await {
                    crate::link::log(&format!("Discord, who is in the channels: {e:#}"));
                }
            });
        }
        let answer = match ask {
            Some(p) => panel(method, &format!("/api/discord{p}"), "X-PhoneBox-Panel: 1\r\n", b"").await,
            None => Err(anyhow::anyhow!("no such request")),
        };
        return match answer {
            Ok((status, b)) => reply(&mut s, &format!("{status} Answer"), if b.starts_with(b"{") || b.starts_with(b"[") { "application/json" } else { "image/png" }, &b).await,
            Err(_) => reply(&mut s, "502 No Panel", "application/json", b"{}").await,
        };
    }
    if path != "/state" {
        return answer(&mut s, "404 Not Found", "{}").await;
    }
    let f = rx.borrow().clone();
    let body = json!({ "storage": load(&widget.id), "facts": shown(&widget, &f), "theme": crate::theme::current()["colors"] }).to_string();
    answer(&mut s, "200 OK", &body).await
}

/// What PhoneBox refuses to a panel that came in with a code, as a browser does and our app too:
/// typing, the pointer, the battery, the voice of Home Assistant. The tablet is more than a browser:
/// it holds the key of the bridge. What the settings of a block forbid stays forbidden.
const PASSED: [&str; 5] = ["/dictate", "/dictate/clipboard", "/phone/battery", "/conversation/process", "/trackpad"];

fn header<'a>(head: &'a str, name: &str) -> &'a str {
    head.lines().find_map(|l| l.split_once(':').filter(|(k, _)| k.eq_ignore_ascii_case(name))).map_or("", |(_, v)| v.trim())
}

/// Takes the request off the socket and returns its body.
async fn body_of(s: &mut TcpStream, head: &str, size: usize) -> Result<Vec<u8>> {
    let len: usize = header(head, "content-length").parse().unwrap_or(0);
    if len > 64 * 1024 {
        bail!("request too long");
    }
    let mut all = vec![0; size + len];
    tokio::time::timeout(Duration::from_secs(10), s.read_exact(&mut all)).await??;
    Ok(all.split_off(size))
}

/// Looks at the request without taking it: the WebSocket library wants to read it itself.
/// Its text and its size in the socket.
async fn head(s: &TcpStream) -> Result<(String, usize)> {
    let mut buf = vec![0u8; 8192];
    loop {
        let n = s.peek(&mut buf).await?;
        if n == 0 {
            bail!("closed");
        }
        if let Some(end) = buf[..n].windows(4).position(|w| w == b"\r\n\r\n") {
            return Ok((String::from_utf8_lossy(&buf[..end]).into_owned(), end + 4));
        }
        if n == buf.len() {
            bail!("request too long");
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

/// What the Discord widget may ask of the panel, which holds the connection to Discord.
fn is_discord(method: &str, path: &str) -> bool {
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let known = match method {
        "GET" => ["", "/chat", "/share", "/sounds", "/img"].contains(&path),
        "POST" => ["/mute", "/deafen", "/inputmode", "/leave", "/join", "/watch", "/chat/choose", "/chat/open", "/share/app", "/share/pick", "/share/stop", "/sound"].contains(&path),
        _ => false,
    };
    known && query.len() < 2000 && query.bytes().all(|b| b.is_ascii_alphanumeric() || b"=&_-.,%".contains(&b))
}

/// %xx of a query back into text
fn decode(s: &str) -> Option<String> {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'%' {
            out.push(u8::from_str_radix(std::str::from_utf8(b.get(i + 1..i + 3)?).ok()?, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

async fn answer(s: &mut TcpStream, status: &str, body: &str) -> Result<()> {
    reply(s, status, "application/json", body.as_bytes()).await
}

async fn reply(s: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> Result<()> {
    // take the request off the socket, otherwise closing it would reset the connection
    let mut buf = [0u8; 8192];
    let _ = s.try_read(&mut buf);
    // the frame of a widget has no origin of its own; the key is what protects the answer
    let text = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    s.write_all(text.as_bytes()).await?;
    s.write_all(body).await?;
    s.shutdown().await?;
    Ok(())
}

fn find(key: &str) -> Option<Widget> {
    if key.len() != 64 {
        return None;
    }
    let text = std::fs::read_to_string(crate::dir().join("widgets.json")).ok()?;
    let mut all: HashMap<String, Widget> = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    all.remove(key).filter(|w| w.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-".contains(c)))
}

fn shown(w: &Widget, f: &Facts) -> Value {
    let mut out = Map::new();
    if w.plugins.contains("Fpsdataprovider") {
        out.insert("fps".into(), json!(f.fps));
        out.insert("process".into(), json!(f.process));
    }
    if w.plugins.contains("Notificationsprovider") {
        out.insert("notifications".into(), json!(f.notifications));
    }
    Value::Object(out)
}

async fn session(
    ws: tokio_tungstenite::WebSocketStream<TcpStream>,
    w: Widget,
    mut rx: watch::Receiver<Facts>,
) -> Result<()> {
    let (mut out, mut inp) = ws.split();
    let mut dial = dials().subscribe();
    let mut files = Watches::new(&w.files);
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut last = shown(&w, &rx.borrow_and_update().clone());
    let mut opened = Instant::now() - Duration::from_secs(10);
    out.send(Message::text(json!({ "facts": last }).to_string())).await?;
    loop {
        let mut answers: Vec<Value> = Vec::new();
        tokio::select! {
            m = inp.next() => {
                let text = match m {
                    Some(Ok(Message::Text(t))) => t,
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return Ok(()),
                    Some(Ok(_)) => continue,
                };
                let Ok(Value::Object(m)) = serde_json::from_str(&text) else { continue };
                for (what, v) in m {
                    match (what.as_str(), v) {
                        ("store", Value::Object(changes)) => store(&w.id, changes)?,
                        ("open", Value::String(url)) if w.plugins.contains("Linkprovider") => {
                            if opened.elapsed() > Duration::from_secs(1) && facts::open_link(&url) {
                                opened = Instant::now();
                            }
                        }
                        ("art", Value::Number(id)) if w.plugins.contains("Mediadataprovider") => {
                            answers.push(json!({ "art": art(&id.to_string()).await.unwrap_or_default(), "artId": id }));
                        }
                        ("watch", Value::String(p)) if w.plugins.contains("Filesystemprovider") => {
                            if !files.add(&p) {
                                crate::link::log(&format!("widget {}: not allowed to read {p}", w.id));
                            }
                        }
                        ("unwatch", Value::String(p)) => files.remove(&p),
                        ("clear", _) => files.clear(),
                        _ => {}
                    }
                }
            }
            _ = rx.changed() => {
                let now = shown(&w, &rx.borrow_and_update().clone());
                if now != last {
                    answers.push(json!({ "facts": now }));
                    last = now;
                }
            }
            d = dial.recv() => {
                if let (Ok((kind, i)), true) = (d, w.plugins.contains("Deviceactionprovider")) {
                    answers.push(json!({ "dial": [kind, i] }));
                }
            }
            _ = tick.tick() => answers.extend(files.poll()),
        }
        for a in answers {
            out.send(Message::text(a.to_string())).await?;
        }
    }
}

// --- Storage: one file per widget --------------------------------------------------

fn store_path(id: &str) -> PathBuf {
    crate::dir().join("widget-data").join(format!("{id}.json"))
}

/// A removed widget: nobody else has the right to its file name (see `find`).
pub fn forget(id: &str) {
    if id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || ".-".contains(c)) {
        let _ = std::fs::remove_file(store_path(id));
        let _ = std::fs::remove_dir_all(media_folder(id));
    }
}

/// Pictures the user has chosen in the settings of a widget
fn media_folder(id: &str) -> PathBuf {
    crate::dir().join("widget-media").join(id)
}

fn media_path(id: &str, name: &str) -> Option<PathBuf> {
    let good = name.len() <= 200 && !name.starts_with('.') && !name.contains("..") && name.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b));
    good.then(|| media_folder(id).join(name))
}

/// Replaces the picture of the setting `property`; the name under which runtime.js asks for it.
pub fn keep_media(id: &str, property: &str, kind: &str, body: &[u8]) -> Result<String> {
    if !["png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "mp4", "webm"].contains(&kind) {
        bail!("not a picture or video: {kind}");
    }
    let folder = media_folder(id);
    std::fs::create_dir_all(&folder)?;
    let mut r = [0u8; 8];
    getrandom::getrandom(&mut r).map_err(|e| anyhow::anyhow!("random: {e}"))?;
    let name = format!("{property}-{}.{kind}", crate::hex(&r));
    std::fs::write(media_path(id, &name).context("bad name")?, body)?;
    for old in std::fs::read_dir(&folder)?.flatten() {
        let n = old.file_name().to_string_lossy().into_owned();
        if n != name && n.rsplit_once('-').is_some_and(|(p, _)| p == property) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    Ok(name)
}

fn load(id: &str) -> Map<String, Value> {
    std::fs::read_to_string(store_path(id)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// `changes`: key -> text, or null for a removed key.
fn store(id: &str, changes: Map<String, Value>) -> Result<()> {
    let mut all = load(id);
    for (k, v) in changes {
        match v {
            Value::String(_) => all.insert(k, v),
            _ => all.remove(&k),
        };
    }
    let text = serde_json::to_string(&all)?;
    if text.len() > MAX_STORE {
        bail!("{id}: storage is full");
    }
    let p = store_path(id);
    std::fs::create_dir_all(p.parent().context("no folder")?)?;
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(tmp, p)?;
    Ok(())
}

// --- Admission of the tablet's panel ---------------------------------------------------

/// One request to PhoneBox: status and body. `head`: further header lines.
pub async fn panel(method: &str, path: &str, head: &str, body: &[u8]) -> Result<(u16, Vec<u8>)> {
    panel_within(Duration::from_secs(10), method, path, head, body).await
}

async fn panel_within(most: Duration, method: &str, path: &str, head: &str, body: &[u8]) -> Result<(u16, Vec<u8>)> {
    // another agent for trying things out
    let at = std::env::var("TABLESTON_PANEL").unwrap_or_else(|_| PANEL.into());
    let mut s = TcpStream::connect(&at).await?;
    s.write_all(format!("{method} {path} HTTP/1.0\r\nHost: {at}\r\n{head}Content-Length: {}\r\n\r\n", body.len()).as_bytes()).await?;
    s.write_all(body).await?;
    let mut all = Vec::new();
    tokio::time::timeout(most, s.take(8 << 20).read_to_end(&mut all)).await??;
    let end = all.windows(4).position(|w| w == b"\r\n\r\n").context("no answer")?;
    let status = String::from_utf8_lossy(&all[..end]).split(' ').nth(1).and_then(|s| s.parse().ok()).context("strange answer")?;
    Ok((status, all.split_off(end + 4)))
}

/// A one-time code of PhoneBox. Whoever holds the link to us may show the panel.
pub async fn panel_code() -> Result<String> {
    let mut s = TcpStream::connect(PANEL).await?;
    s.write_all(format!("POST /api/browsers/start HTTP/1.0\r\nHost: {PANEL}\r\nContent-Length: 0\r\n\r\n").as_bytes()).await?;
    let mut all = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), s.take(1 << 20).read_to_end(&mut all)).await??;
    let end = all.windows(4).position(|w| w == b"\r\n\r\n").context("no answer")?;
    let v: Value = serde_json::from_slice(&all[end + 4..]).context("strange answer")?;
    let code = v["code"].as_str().context("PhoneBox gives no code")?;
    if code.len() > 16 || !code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-') {
        bail!("strange code");
    }
    Ok(code.to_string())
}

// --- Album art from PhoneBox ----------------------------------------------------------

async fn art(id: &str) -> Result<String> {
    if !id.bytes().all(|b| b.is_ascii_digit()) {
        bail!("bad id");
    }
    let mut s = TcpStream::connect(PANEL).await?;
    s.write_all(format!("GET /api/art?id={id} HTTP/1.0\r\nHost: {PANEL}\r\n\r\n").as_bytes()).await?;
    let mut all = Vec::new();
    tokio::time::timeout(Duration::from_secs(5), s.take(4 << 20).read_to_end(&mut all)).await??;
    let end = all.windows(4).position(|w| w == b"\r\n\r\n").context("no answer")?;
    let head = String::from_utf8_lossy(&all[..end]).to_ascii_lowercase();
    let kind = head.lines().find_map(|l| l.strip_prefix("content-type:")).map(str::trim).unwrap_or("");
    if !head.starts_with("http/1.1 200") && !head.starts_with("http/1.0 200") || !kind.starts_with("image/") {
        bail!("no picture");
    }
    Ok(format!("data:{kind};base64,{}", base64(&all[end + 4..])))
}

pub fn base64(b: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            s.push(if i <= c.len() { A[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

// --- Watched files -------------------------------------------------------------------

/// `{Documents}/x` (watchPath) or `<Documents>/x` (manifest) -> real path.
fn expand(p: &str) -> Option<PathBuf> {
    let p = p.replace('\\', "/");
    let close = match p.chars().next()? {
        '{' => '}',
        '<' => '>',
        _ => return Path::new(&p).is_absolute().then(|| PathBuf::from(&p)),
    };
    let (name, rest) = p[1..].split_once(close)?;
    let base = match name {
        "Home" | "Runtime" => dirs::home_dir(),
        "Desktop" => dirs::desktop_dir(),
        "Documents" => dirs::document_dir(),
        "Downloads" => dirs::download_dir(),
        "Music" => dirs::audio_dir(),
        "Pictures" => dirs::picture_dir(),
        "Movies" => dirs::video_dir(),
        "Temp" => Some(std::env::temp_dir()),
        "AppData" => dirs::data_local_dir().map(|d| d.join("Corsair").join("CUE5")),
        _ => None,
    }?;
    Some(base.join(rest.trim_start_matches('/')))
}

/// The place a path really leads to, links and `..` resolved; the last part may not exist yet.
fn real(p: &Path) -> Option<PathBuf> {
    if let Ok(r) = p.canonicalize() {
        return Some(r);
    }
    match p.components().next_back()? {
        Component::Normal(name) => Some(real(p.parent()?)?.join(name)),
        _ => None,
    }
}

fn lower(p: &Path) -> PathBuf {
    PathBuf::from(p.to_string_lossy().to_lowercase())
}

fn permitted(allowed: &[Allowed], p: &Path) -> bool {
    allowed.iter().any(|a| {
        let Some(base) = expand(&a.path).as_deref().and_then(real) else { return false };
        match a.kind.as_str() {
            "file" => lower(&base) == lower(p),
            "folder" => lower(p).starts_with(lower(&base)),
            _ => false,
        }
    })
}

/// What a widget gets for a file:/// address: the file, or the list of a folder the way Chromium
/// shows it, which is what widgets take apart.
fn file(allowed: &[Allowed], path: &str) -> Option<(&'static str, Vec<u8>)> {
    let may = |p: &Path| real(p).filter(|r| permitted(allowed, r));
    let p = may(&expand(path)?)?;
    if p.is_file() {
        let small = std::fs::metadata(&p).is_ok_and(|m| m.len() <= MAX_FILE);
        return small.then(|| std::fs::read(&p).ok()).flatten().map(|b| (crate::widget::content_type(&p.to_string_lossy()), b));
    }
    let mut out = String::from("<!DOCTYPE html><meta charset=\"utf-8\">\n");
    for e in std::fs::read_dir(&p).ok()?.flatten().take(5000) {
        let Some(m) = may(&e.path()).and_then(|r| std::fs::metadata(r).ok()) else { continue };
        let name = e.file_name().to_string_lossy().into_owned();
        let url: String = name.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { char::from(b).to_string() } else { format!("%{b:02X}") }).collect();
        let at = m.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let row = json!([name, url, u8::from(m.is_dir()), m.len(), "", at, ""]).to_string().replace('<', "\\u003c");
        out += &format!("<script>addRow({});</script>\n", &row[1..row.len() - 1]);
    }
    Some(("text/html; charset=utf-8", out.into_bytes()))
}

type Stamp = (SystemTime, u64);

enum Seen {
    File(Option<Stamp>, String),
    Folder(HashSet<PathBuf>),
}

struct Watches<'a> {
    allowed: &'a [Allowed],
    all: HashMap<PathBuf, Seen>,
}

impl<'a> Watches<'a> {
    fn new(allowed: &'a [Allowed]) -> Self {
        Self { allowed, all: HashMap::new() }
    }

    fn add(&mut self, path: &str) -> bool {
        let Some(p) = expand(path).as_deref().and_then(real).filter(|p| permitted(self.allowed, p)) else { return false };
        if self.all.len() < MAX_WATCHES && !self.all.contains_key(&p) {
            let seen = if p.is_dir() { Seen::Folder(self.files_in(&p)) } else { Seen::File(stamp(&p), text(&p)) };
            self.all.insert(p, seen);
        }
        true
    }

    fn remove(&mut self, path: &str) {
        if let Some(p) = expand(path).as_deref().and_then(real) {
            self.all.remove(&p);
        }
    }

    fn clear(&mut self) {
        self.all.clear();
    }

    /// Files directly in the folder. A link in it may lead elsewhere, so each one is checked again.
    fn files_in(&self, p: &Path) -> HashSet<PathBuf> {
        let entries = std::fs::read_dir(p).into_iter().flatten().flatten().take(2000);
        entries.map(|e| e.path()).filter(|f| f.is_file() && real(f).is_some_and(|r| permitted(self.allowed, &r))).collect()
    }

    fn poll(&mut self) -> Vec<Value> {
        let mut out = Vec::new();
        for p in self.all.keys().cloned().collect::<Vec<_>>() {
            let now = match self.all.get(&p) {
                Some(Seen::Folder(old)) => {
                    let new = self.files_in(&p);
                    out.extend(new.difference(old).map(|f| json!({ "added": [show(f), text(f)] })));
                    out.extend(old.difference(&new).map(|f| json!({ "removed": show(f) })));
                    Seen::Folder(new)
                }
                Some(Seen::File(at, old)) => {
                    let s = stamp(&p);
                    // checked again: the file may have been replaced by a link meanwhile
                    if s == *at || real(&p).is_none_or(|r| !permitted(self.allowed, &r)) {
                        continue;
                    }
                    let new = text(&p);
                    if new != *old {
                        let (a, b): (HashSet<_>, HashSet<_>) = (new.lines().collect(), old.lines().collect());
                        let plus: Vec<_> = new.lines().filter(|l| !b.contains(l)).collect();
                        let minus: Vec<_> = old.lines().filter(|l| !a.contains(l)).collect();
                        out.push(json!({ "file": [show(&p), new, plus, minus] }));
                    }
                    Seen::File(s, new)
                }
                None => continue,
            };
            self.all.insert(p, now);
        }
        out
    }
}

fn stamp(p: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}

fn text(p: &Path) -> String {
    match std::fs::metadata(p) {
        Ok(m) if m.is_file() && m.len() <= MAX_TEXT => {
            std::fs::read(p).map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string()).unwrap_or_default()
        }
        _ => String::new(),
    }
}

/// As iCUE writes paths: C:/Users/…
fn show(p: &Path) -> String {
    let s = p.to_string_lossy();
    s.strip_prefix(r"\\?\").unwrap_or(&s).replace('\\', "/")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_come_through() {
        assert_eq!(decode("https%3A%2F%2Fa.b%2F%D1%8F%2523").as_deref(), Some("https://a.b/я%23"));
        assert!(decode("%2").is_none() && decode("%zz").is_none() && decode("%ff").is_none());
    }

    #[test]
    fn base64_matches_the_standard() {
        for (a, b) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(base64(a.as_bytes()), b);
        }
    }

    #[tokio::test]
    async fn a_body_is_read_whole() {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut c = TcpStream::connect(l.local_addr().unwrap()).await.unwrap();
        let (mut s, _) = l.accept().await.unwrap();
        c.write_all(b"POST /panel/dictate HTTP/1.1\r\nX-Tableston-Query: 1\r\ncontent-length: 11\r\n\r\ntext=").await.unwrap();
        let (h, size) = head(&s).await.unwrap();
        assert_eq!((header(&h, "X-Tableston-Query"), header(&h, "nothing")), ("1", ""));
        c.write_all(b"a%20b!").await.unwrap();
        assert_eq!(body_of(&mut s, &h, size).await.unwrap(), b"text=a%20b!");
        assert!(body_of(&mut s, "x\r\nContent-Length: 70000", 0).await.is_err());
    }

    #[test]
    fn discord_only_by_its_own_paths() {
        assert!(is_discord("GET", "") && is_discord("GET", "/img?kind=user&id=1&hash=a_b") && is_discord("POST", "/join?channel=12"));
        for (m, p) in [("POST", ""), ("GET", "/mute"), ("GET", "/../settings"), ("GET", "?a b"), ("GET", "?a\r\nX: 1"), ("DELETE", ""), ("GET", "x")] {
            assert!(!is_discord(m, p), "{m} {p}");
        }
    }

    #[test]
    fn pictures_have_harmless_names() {
        assert!(media_path("a.b", "bg-0f.png").unwrap().ends_with(r"widget-media\a.b\bg-0f.png"));
        for bad in ["../x.png", "a/b.png", r"a\b.png", ".x", "c:x", "a..b"] {
            assert_eq!(media_path("a.b", bad), None, "{bad}");
        }
        assert!(keep_media("a.b", "bg", "exe", b"").is_err());
    }

    /// The service of the widgets for a few minutes, for trying widgets in a browser:
    /// `cargo test --bin tableston-bridge widgets_for_a_while -- --ignored` with a LOCALAPPDATA of its own
    #[tokio::test]
    #[ignore]
    async fn widgets_for_a_while() {
        let _ = tokio::time::timeout(Duration::from_secs(600), run()).await;
    }

    #[test]
    fn a_widget_reads_only_what_it_may() {
        let root = std::env::temp_dir().join(format!("tableston-test-{}", std::process::id()));
        std::fs::create_dir_all(root.join("mine")).unwrap();
        std::fs::write(root.join("secret.txt"), "no").unwrap();
        std::fs::write(root.join("mine").join("a.txt"), "one\ntwo").unwrap();
        let name = root.file_name().unwrap().to_string_lossy().into_owned();
        let allowed = [Allowed { kind: "folder".into(), path: format!("<Temp>/{name}/mine") }];
        let mut w = Watches::new(&allowed);
        assert!(!w.add(&format!("{{Temp}}/{name}/secret.txt")));
        assert!(!w.add(&format!("{{Temp}}/{name}/mine/../secret.txt")));
        assert!(!w.add("C:/Windows/win.ini"));
        assert!(!w.add("mine/a.txt"));
        assert!(w.add(&format!("{{Temp}}/{name}/MINE/a.txt")));
        assert!(w.add(&format!("{{Temp}}/{name}/mine")));
        assert!(w.poll().is_empty());

        let at = |p: &str| file(&allowed, &std::env::temp_dir().join(&name).join(p).to_string_lossy());
        assert_eq!(at("mine/a.txt").unwrap().1, b"one\ntwo");
        assert!(at("secret.txt").is_none() && at("mine/../secret.txt").is_none() && at("").is_none());
        let list = String::from_utf8(at("mine").unwrap().1).unwrap();
        assert!(list.contains(r#"<script>addRow("a.txt","a.txt",0,7,"","#), "{list}");

        std::fs::write(root.join("mine").join("a.txt"), "one\nthree!").unwrap();
        std::fs::write(root.join("mine").join("b.txt"), "new").unwrap();
        let seen = w.poll();
        assert_eq!(seen.len(), 2);
        let change = seen.iter().find_map(|v| v.get("file")).unwrap();
        assert_eq!((&change[1], &change[2], &change[3]), (&json!("one\nthree!"), &json!(["three!"]), &json!(["two"])));
        assert_eq!(seen.iter().find_map(|v| v.get("added")).unwrap()[1], "new");
        std::fs::remove_file(root.join("mine").join("b.txt")).unwrap();
        assert!(w.poll()[0]["removed"].as_str().unwrap().ends_with("/mine/b.txt"));
        std::fs::remove_dir_all(root).unwrap();
    }
}
