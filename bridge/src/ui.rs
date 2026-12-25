//! The pages of the Tableston window (ui/, built with Vite) and what they ask for. settings.rs
//! hands over everything below /tableston/ after it has checked the Host of the request.
//!
//!   GET  /tableston/api/state   everything the pages show
//!   GET  /tableston/api/dictation   for its page only, it asks Hex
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
    page!("hearth.jpg", "image/jpeg"),
];

/// `rest`: bytes of the body that came together with the head.
pub async fn serve(s: &mut TcpStream, head: &str, rest: &[u8]) -> Result<Answer> {
    let mut first = head.split("\r\n").next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or(""), first.next().unwrap_or(""));
    let path = target.split('?').next().unwrap_or("").strip_prefix("/tableston/").unwrap_or("");
    let Some(call) = path.strip_prefix("api/") else {
        let name = if path.is_empty() { "index.html" } else { path };
        return Ok(match FILES.iter().find(|(n, ..)| *n == name) {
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
        ("POST", "do") => {
            let n: usize = header("content-length").and_then(|v| v.parse().ok()).filter(|n| *n <= MAX_BODY).context("length")?;
            let mut body = rest.to_vec();
            body.truncate(n);
            let have = body.len();
            body.resize(n, 0);
            tokio::time::timeout(Duration::from_secs(5), s.read_exact(&mut body[have..])).await??;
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

async fn state() -> Value {
    let host = host(&json!({ "do": "state" })).await.unwrap_or(Value::Null);
    json!({
        "host": host,
        "tablet": crate::link::tablet(),
        "dictation": { "installed": crate::dictation::installed() },
    })
}

async fn act(r: &Value) -> Result<Value> {
    if r["do"] == "dictation" {
        return crate::dictation::act(r["key"].as_str().unwrap_or(""), &r["value"]).await.map(|()| Value::Null);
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
