//! The settings page of the panel under our name: http://127.0.0.1:18766/ hands everything to
//! PhoneBox and only changes how its settings page looks. PhoneBox itself stays as it is.
//!
//! PhoneBox refuses requests from other web pages by their Host and Origin. That has to keep
//! working through us: only our own address is translated, anything else is refused or passed on
//! unchanged, for PhoneBox to refuse.
use anyhow::{bail, Result};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub const PORT: u16 = 18766;
const PANEL: &str = "127.0.0.1:18765";
const ICON: &[u8] = include_bytes!("../../installer/Tableston.ico");
const LOOK: &str = include_str!("settings.html");

pub async fn run() {
    loop {
        match TcpListener::bind(("127.0.0.1", PORT)).await {
            Ok(l) => {
                while let Ok((s, _)) = l.accept().await {
                    tokio::spawn(async move {
                        let _ = serve(s).await; // the browser went away, or PhoneBox is just starting
                    });
                }
            }
            Err(e) => crate::link::log(&format!("settings port: {e}")),
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
    }
}

async fn serve(mut s: TcpStream) -> Result<()> {
    let _ = s.set_nodelay(true);
    let mut got = Vec::new();
    let end = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Some(i) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                return Ok(i);
            }
            if got.len() > 64 * 1024 || s.read_buf(&mut got).await? == 0 {
                bail!("no request");
            }
        }
    })
    .await??;
    let head = String::from_utf8_lossy(&got[..end]).into_owned();
    let Some(r) = translate(&head) else {
        return answer(&mut s, "403 Forbidden", "text/plain", b"").await;
    };
    if r.path == "/tableston" {
        s.write_all(b"HTTP/1.1 302 Found\r\nLocation: /tableston/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await?;
        return Ok(());
    }
    if r.path.starts_with("/tableston/") {
        let a = crate::ui::serve(&mut s, &head, &got[end + 4..]).await?;
        return answer(&mut s, a.status, a.kind, &a.body).await;
    }
    if r.path == "/favicon.ico" {
        return answer(&mut s, "200 OK", "image/x-icon", ICON).await;
    }
    let mut panel = match TcpStream::connect(PANEL).await {
        Ok(p) => p,
        Err(_) => {
            let wait = "<!doctype html><meta charset=\"utf-8\"><meta http-equiv=\"refresh\" content=\"2\"><title>Tableston</title>…";
            return answer(&mut s, "503 Service Unavailable", "text/html; charset=utf-8", wait.as_bytes()).await;
        }
    };
    panel.write_all(r.head.as_bytes()).await?;
    panel.write_all(&got[end + 4..]).await?;
    if !r.page {
        tokio::io::copy_bidirectional(&mut s, &mut panel).await?;
        return Ok(());
    }
    let mut all = Vec::new();
    tokio::time::timeout(Duration::from_secs(20), panel.take(16 << 20).read_to_end(&mut all)).await??;
    let Some(i) = all.windows(4).position(|w| w == b"\r\n\r\n").filter(|_| all.starts_with(b"HTTP/1.1 200") || all.starts_with(b"HTTP/1.0 200")) else {
        s.write_all(&all).await?;
        return Ok(());
    };
    answer(&mut s, "200 OK", "text/html; charset=utf-8", dress(&String::from_utf8_lossy(&all[i + 4..])).as_bytes()).await
}

async fn answer(s: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> Result<()> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Frame-Options: SAMEORIGIN\r\nConnection: close\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes()).await?;
    s.write_all(body).await?;
    s.shutdown().await?;
    Ok(())
}

struct Request {
    path: String,
    /// the settings page itself: read as a whole and changed
    page: bool,
    head: String,
}

/// The request as PhoneBox should see it. None: it was not meant for us (see above).
fn translate(head: &str) -> Option<Request> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let (method, target) = (first.next()?, first.next()?);
    let path = target.split('?').next()?.to_string();
    let page = method == "GET" && path == "/";
    let ours = [format!("127.0.0.1:{PORT}"), format!("localhost:{PORT}")];
    let headers: Vec<(&str, &str)> = lines.filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim(), v.trim())).collect();
    let mut hosts = headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("host"));
    if !hosts.next().is_some_and(|(_, v)| ours.iter().any(|o| o == v)) || hosts.next().is_some() {
        return None;
    }
    let upgrade = headers.iter().any(|(k, _)| k.eq_ignore_ascii_case("upgrade"));
    // 1.0 for the page: the answer then comes in one piece, without chunks
    let mut out = format!("{method} {target} HTTP/1.{}\r\nHost: {PANEL}\r\n", u8::from(!page));
    for (k, v) in headers {
        let value = match k.to_ascii_lowercase().as_str() {
            "host" => continue,
            "connection" if !upgrade => continue,
            "accept-encoding" if page => continue,
            "origin" | "referer" => ours
                .iter()
                .find_map(|o| v.strip_prefix(&format!("http://{o}")))
                .filter(|rest| rest.is_empty() || rest.starts_with('/'))
                .map_or_else(|| v.to_string(), |rest| format!("http://{PANEL}{rest}")),
            _ => v.to_string(),
        };
        out += &format!("{k}: {value}\r\n");
    }
    if !upgrade {
        out += "Connection: close\r\n";
    }
    out += "\r\n";
    Some(Request { path, page, head: out })
}

fn dress(html: &str) -> String {
    html.replacen("<title>PhoneBox", "<title>Tableston", 1)
        .replacen("<h1>PhoneBox</h1>", "<h1>Tableston</h1>", 1)
        .replacen("</head>", &format!("{}</head>", LOOK.replace("/*THEME*/", &crate::theme::editor()).replace("/*LANG*/", if crate::language::russian() { "ru" } else { "en" })), 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_own_address_is_translated() {
        let ask = |h: &str| translate(&format!("POST /api/x?a=1 HTTP/1.1\r\n{h}"));
        let r = ask("Host: 127.0.0.1:18766\r\nOrigin: http://127.0.0.1:18766\r\nConnection: keep-alive\r\nContent-Length: 2").unwrap();
        assert_eq!(r.head, "POST /api/x?a=1 HTTP/1.1\r\nHost: 127.0.0.1:18765\r\nOrigin: http://127.0.0.1:18765\r\nContent-Length: 2\r\nConnection: close\r\n\r\n");
        assert!(!r.page);
        // a page elsewhere, also one whose address only begins like ours: PhoneBox gets to see it
        for evil in ["http://evil.example", "http://127.0.0.1:187660", "http://127.0.0.1:18766.evil.example", "null"] {
            let r = ask(&format!("Host: 127.0.0.1:18766\r\nOrigin: {evil}")).unwrap();
            assert!(r.head.contains(&format!("Origin: {evil}\r\n")), "{evil}");
        }
        // a foreign name that leads to this PC
        assert!(ask("Host: evil.example:18766").is_none());
        assert!(ask("Host: 127.0.0.1:18766\r\nHost: evil.example").is_none());
        assert!(ask("Accept: */*").is_none());
    }

    #[test]
    fn the_page_gets_our_name() {
        let r = translate("GET /?x HTTP/1.1\r\nHost: localhost:18766\r\nAccept-Encoding: gzip").unwrap();
        assert!(r.page && r.head.starts_with("GET /?x HTTP/1.0\r\n") && !r.head.contains("gzip"));
        let h = dress("<head><title>PhoneBox Settings</title></head><h1>PhoneBox</h1><script>'X-PhoneBox-Panel'</script>");
        assert!(h.contains("<title>Tableston Settings") && h.contains("<h1>Tableston</h1>") && h.contains("X-PhoneBox-Panel"));
        assert!(h.find("MutationObserver").unwrap() < h.find("</head>").unwrap());
    }

    /// For a look with a browser: `cargo test --bin tableston-bridge look -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn look_at_it_for_a_minute() {
        let _ = tokio::time::timeout(Duration::from_secs(60), run()).await;
    }
}
