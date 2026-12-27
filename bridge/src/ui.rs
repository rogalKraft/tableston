//! The pages of the Tableston window (ui/, built with Vite) and what they ask for. settings.rs
//! hands over everything below /tableston/ after it has checked the Host of the request.
//!
//!   GET  /tableston/api/state   everything the pages show
//!   GET  /tableston/api/dictation   for its page only, it asks Hex
//!   GET  /tableston/api/widgets
//!   GET  /tableston/api/discord   for the card of our Discord widget (discord.rs)
//!   GET  /tableston/api/panel-pages   what stands where (place.rs)
//!   GET  /tableston/api/own-widgets   those that come with Tableston (own.rs)
//!   GET  /tableston/api/builder   what a button of a widget can do
//!   GET  /tableston/api/design?<page>   of a widget made with the builder (builder.rs)
//!   POST /tableston/api/design  installs it; the answer names its page
//!   POST /tableston/api/widget  a package; the answer says what it wants
//!   POST /tableston/api/media?<page>&<setting>&<png|mp4|…>  a picture for a widget; its name
//!   POST /tableston/api/do      {"do": …, "key": …, "value": …}
//!
//! Both need the header "X-Tableston: 1". A foreign web page cannot send it without asking us
//! first (CORS preflight), and we never agree.
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpStream;

const MAX_BODY: usize = 64 * 1024;
const MAX_WIDGET: usize = 16 << 20;
const MAX_MEDIA: usize = 32 << 20;

/// A widget that waits for the answer of the user: token, file
static WAITING: std::sync::Mutex<Option<(String, std::path::PathBuf)>> = std::sync::Mutex::new(None);

pub struct Answer {
    pub status: &'static str,
    pub kind: &'static str,
    pub body: Vec<u8>,
}

impl Answer {
    fn json(status: &'static str, v: &Value) -> Self {
        Self { status, kind: "application/json", body: v.to_string().into_bytes() }
    }
}

macro_rules! page {
    ($name:literal, $kind:literal) => {
        ($name, $kind, include_bytes!(concat!("../../ui/dist/", $name)).as_slice())
    };
}

const FILES: &[(&str, &str, &[u8])] = &[
    page!("index.html", "text/html; charset=utf-8"),
    page!("app.js", "text/javascript; charset=utf-8"),
    page!("app.css", "text/css; charset=utf-8"),
];

/// `rest`: bytes of the body that came together with the head.
pub async fn serve(s: &mut TcpStream, head: &str, rest: &[u8]) -> Result<Answer> {
    let mut first = head.split("\r\n").next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let path = target.split('?').next().unwrap_or("").strip_prefix("/tableston/").unwrap_or("");
    let Some(call) = path.strip_prefix("api/") else {
        // wall-<theme>.jpg
        if let Some(w) = path.strip_prefix("wall-").and_then(|n| crate::theme::wall(n.strip_suffix(".jpg")?)) {
            return Ok(Answer { status: "200 OK", kind: "image/jpeg", body: w.to_vec() });
        }
        let name = if path.is_empty() { "index.html" } else { path };
        return Ok(match FILES.iter().find(|(n, ..)| *n == name) {
            Some((_, kind, body)) if method == "GET" && name == "index.html" => {
                Answer { status: "200 OK", kind, body: crate::language::mark(&String::from_utf8_lossy(body)).into_bytes() }
            }
            Some((_, kind, body)) if method == "GET" => Answer { status: "200 OK", kind, body: body.to_vec() },
            _ => Answer { status: "404 Not Found", kind: "text/plain", body: Vec::new() },
        });
    };
    let header = |name: &str| head.split("\r\n").skip(1).filter_map(|l| l.split_once(':')).find(|(k, _)| k.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim());
    if header("x-tableston") != Some("1") {
        return Ok(Answer::json("403 Forbidden", &json!({ "error": "not our page" })));
    }
    let r = match (method, call) {
        ("GET", "state") => Ok(state().await),
        ("GET", "dictation") => Ok(crate::dictation::state().await),
        ("GET", "discord") => crate::discord::state().await,
        ("GET", "widgets") => blocking(crate::widget::all).await,
        ("GET", "panel-pages") => blocking(crate::widget::pages).await,
        ("GET", "own-widgets") => blocking(crate::widget::own).await,
        ("GET", "builder") => blocking(crate::builder::choices).await,
        ("GET", "design") => {
            let page = target.split_once('?').map_or("", |(_, q)| q).to_string();
            blocking(move || crate::builder::open(&page)).await
        }
        ("POST", "design") => match body(s, header("content-length"), rest, MAX_WIDGET).await {
            Ok(b) => blocking(move || Ok(json!({ "page": crate::builder::save(&serde_json::from_slice(&b)?)? }))).await,
            Err(e) => Err(e),
        },
        ("POST", "widget") => match body(s, header("content-length"), rest, MAX_WIDGET).await {
            Ok(b) => blocking(move || look(&b)).await,
            Err(e) => Err(e),
        },
        ("POST", "media") => match body(s, header("content-length"), rest, MAX_MEDIA).await {
            Ok(b) => {
                let q: Vec<String> = target.split_once('?').map_or("", |(_, q)| q).split('&').map(String::from).collect();
                blocking(move || match &q[..] {
                    [page, setting, kind] => crate::widget::media(page, setting, kind, &b).map(Value::from),
                    _ => bail!("which setting?"),
                })
                .await
            }
            Err(e) => Err(e),
        },
        ("POST", "do") => {
            let body = body(s, header("content-length"), rest, MAX_BODY).await?;
            match serde_json::from_slice(&body) {
                Ok(v) => act(&v).await,
                Err(e) => Err(e.into()),
            }
        }
        _ => return Ok(Answer::json("404 Not Found", &Value::Null)),
    };
    Ok(match r {
        Ok(v) => Answer::json("200 OK", &v),
        Err(e) => Answer::json("400 Bad Request", &json!({ "error": format!("{e:#}") })),
    })
}

async fn body(s: &mut TcpStream, length: Option<&str>, rest: &[u8], max: usize) -> Result<Vec<u8>> {
    let n: usize = length.and_then(|v| v.parse().ok()).context("length")?;
    if n > max {
        bail!("too large");
    }
    let mut body = rest.to_vec();
    body.truncate(n);
    let have = body.len();
    body.resize(n, 0);
    tokio::time::timeout(Duration::from_secs(20), s.read_exact(&mut body[have..])).await??;
    Ok(body)
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(work).await?
}

fn waiting() -> std::sync::MutexGuard<'static, Option<(String, std::path::PathBuf)>> {
    WAITING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Keeps the package until the user has decided and tells what it wants.
fn look(package: &[u8]) -> Result<Value> {
    drop_waiting();
    let mut k = [0u8; 16];
    getrandom::getrandom(&mut k).map_err(|e| anyhow::anyhow!("random: {e}"))?;
    let token = crate::hex(&k);
    let file = std::env::temp_dir().join(format!("tableston-{token}.icuewidget"));
    std::fs::write(&file, package)?;
    *waiting() = Some((token.clone(), file.clone()));
    let mut about = crate::widget::look(&file).inspect_err(|_| drop_waiting())?;
    about["token"] = token.into();
    Ok(about)
}

fn drop_waiting() {
    if let Some((_, file)) = waiting().take() {
        let _ = std::fs::remove_file(file);
    }
}

/// What the window learns from it: the page of a widget just installed.
fn widget(what: &str, key: &str, value: &Value) -> Result<Value> {
    let on = || value.as_bool().context("true or false");
    let access = crate::widget::Access { files: value["files"] == true, near: value["near"] == true };
    match what {
        "install" => {
            let file = waiting().as_ref().filter(|(t, _)| t == key).map(|(_, f)| f.clone()).context("choose the file again")?;
            let r = crate::widget::put(&file, access);
            drop_waiting();
            return Ok(json!({ "page": r? }));
        }
        "own" => {
            if !crate::own::names().any(|n| n == key) {
                bail!("no such widget");
            }
            // pressed in our own list: what our widget needs is part of what was asked for
            let all = crate::widget::Access { files: true, near: true };
            return Ok(json!({ "page": crate::widget::put(std::path::Path::new(&format!("tableston:{key}")), all)? }));
        }
        "export" => return Ok(json!({ "file": crate::builder::export(key)?.display().to_string() })),
        "show" => crate::widget::show(key, on()?)?,
        "set" => crate::widget::set(key, value["name"].as_str().unwrap_or(""), &value["value"])?,
        "access" => crate::widget::access(key, access)?,
        "place" => crate::widget::place(key, value["page"].as_str(), value["beside"].as_str())?,
        "remove" => crate::widget::remove(key)?,
        _ => bail!("unknown request"),
    }
    Ok(Value::Null)
}

async fn state() -> Value {
    let host = host(&json!({ "do": "state" })).await.unwrap_or(Value::Null);
    json!({
        "host": host,
        "tablet": crate::link::tablet(),
        "theme": crate::theme::state(),
        "language": crate::language::state(),
        "dictation": { "installed": crate::dictation::installed() },
    })
}

async fn act(r: &Value) -> Result<Value> {
    if r["do"] == "dictation" {
        return crate::dictation::act(r["key"].as_str().unwrap_or(""), &r["value"]).await.map(|()| Value::Null);
    }
    if r["do"] == "take" {
        return crate::link::take().await.map(|()| Value::Null);
    }
    if r["do"] == "discord" {
        return crate::discord::act(r["key"].as_str().unwrap_or(""), &r["value"]).await.map(|()| Value::Null);
    }
    if let Some(what) = r["do"].as_str().and_then(|d| d.strip_prefix("widget-")) {
        let (what, key, value) = (what.to_string(), r["key"].as_str().unwrap_or("").to_string(), r["value"].clone());
        return blocking(move || widget(&what, &key, &value)).await;
    }
    if r["do"] == "theme" {
        return crate::theme::set(r["value"].as_str().unwrap_or("")).await.map(|()| Value::Null);
    }
    if r["do"] == "language" {
        crate::language::set(r["value"].as_str().unwrap_or("")).await?;
        return host(&json!({ "do": "language" })).await; // the menu next to the clock
    }
    let run = |name: &str| crate::actions::run(name).map_err(anyhow::Error::msg).map(|()| Value::Null);
    match (r["do"].as_str().unwrap_or(""), r["value"].as_str().unwrap_or("")) {
        ("mode", m @ ("PANEL" | "MONITOR" | "BOTH")) => crate::link::set_mode(m).map(|()| Value::Null),
        ("screen", s @ ("extend" | "clone")) => run(s),
        ("dictate", "") => run("dictate"),
        ("mode" | "screen", _) => bail!("bad value"),
        _ => host(r).await,
    }
}

/// A key of the on-screen keyboard for a window with administrator rights (host/src/admin.rs).
/// false: Tableston.exe does not do that, press it here.
pub async fn admin_key(key: &str) -> bool {
    let r = json!({ "do": "key", "value": key });
    matches!(tokio::time::timeout(Duration::from_millis(500), host(&r)).await, Ok(Ok(Value::Bool(true))))
}

/// Asks Tableston.exe (host/src/control.rs).
async fn host(r: &Value) -> Result<Value> {
    let place = std::env::var("TABLESTON_CONTROL").unwrap_or_default();
    let (port, key) = place.split_once(':').context("Tableston is not running")?;
    let ask = async {
        let mut s = TcpStream::connect(("127.0.0.1", port.parse::<u16>()?)).await?;
        s.write_all(format!("{key} {r}\n").as_bytes()).await?;
        let mut line = String::new();
        BufReader::new(s.take(1 << 20)).read_line(&mut line).await?;
        anyhow::Ok(serde_json::from_str::<Value>(&line)?)
    };
    let mut v = tokio::time::timeout(Duration::from_secs(8), ask).await.context("Tableston does not answer")??;
    match v["error"].as_str() {
        Some(e) => bail!("{e}"),
        None => Ok(v["ok"].take()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn ask(head: &str, body: &str) -> Answer {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let _c = TcpStream::connect(l.local_addr().unwrap()).await.unwrap();
        let (mut s, _) = l.accept().await.unwrap();
        serve(&mut s, head, body.as_bytes()).await.unwrap()
    }

    #[tokio::test]
    async fn only_our_pages_may_ask() {
        assert_eq!(ask("GET /tableston/api/state HTTP/1.1\r\nHost: x", "").await.status, "403 Forbidden");
        assert_eq!(ask("POST /tableston/api/do HTTP/1.1\r\nContent-Length: 2", "{}").await.status, "403 Forbidden");
        assert_eq!(ask("OPTIONS /tableston/api/do HTTP/1.1\r\nAccess-Control-Request-Headers: x-tableston", "").await.status, "403 Forbidden");
        assert_eq!(ask("GET /tableston/api/state HTTP/1.1\r\nX-Tableston: 1", "").await.status, "200 OK");
    }

    #[tokio::test]
    async fn bad_values_go_nowhere() {
        for body in [r#"{"do":"mode","value":"X"}"#, r#"{"do":"screen","value":"calc"}"#, r#"{"do":"mode","value":"BOTH"}"#, "nonsense"] {
            let a = ask(&format!("POST /tableston/api/do HTTP/1.1\r\nX-Tableston: 1\r\nContent-Length: {}", body.len()), body).await;
            assert_eq!(a.status, "400 Bad Request", "{body}");
        }
    }

    #[tokio::test]
    async fn pages_are_inside() {
        assert!(ask("GET /tableston/ HTTP/1.1", "").await.body.starts_with(b"<!"));
        assert_eq!(ask("GET /tableston/app.js?x HTTP/1.1", "").await.kind, "text/javascript; charset=utf-8");
        assert_eq!(ask("GET /tableston/../bridge.json HTTP/1.1", "").await.status, "404 Not Found");
    }
}
