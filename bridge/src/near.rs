//! Some widgets are the screen of another program on this PC (OBS, Voicemod, a helper of the author)
//! or of a device at home (a printer). On the tablet 127.0.0.1 is the tablet, and a page may not
//! talk to the home network without encryption. runtime.js sends such requests here instead.
//!
//! Only with the permission of the user ("near" in widgets.json: "pc", "home"), only to this PC or
//! private addresses, and never to the ports of Tableston itself: some of those trust this PC.
use anyhow::{bail, Context, Result};
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

const MAX_HEAD: usize = 64 * 1024;
/// adb, panel, widget service, pages of the window, link to the tablet
const OURS: &[u16] = &[5037, 8767, crate::host::PORT, 18765, crate::settings::PORT, 27183, 27190, 27192];

#[derive(Debug, PartialEq)]
struct Address {
    host: String,
    port: u16,
    path: String,
}

fn parse(url: &str) -> Option<Address> {
    if url.len() > 4000 || url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') || !url.is_ascii() {
        return None;
    }
    let rest = url.strip_prefix("http://").or_else(|| url.strip_prefix("ws://"))?;
    let rest = rest.split('#').next()?;
    let end = rest.find(['/', '?']).unwrap_or(rest.len());
    let (place, path) = rest.split_at(end);
    let (host, port) = match place.strip_prefix('[') {
        Some(v6) => {
            let (host, port) = v6.split_once(']')?;
            (host, if port.is_empty() { "80" } else { port.strip_prefix(':')? })
        }
        None => place.split_once(':').unwrap_or((place, "80")),
    };
    let good = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || ".-_:".contains(c));
    let path = if path.starts_with('/') { path.to_string() } else { format!("/{path}") };
    good.then_some(Address { host: host.to_ascii_lowercase(), port: port.parse().ok()?, path })
}

/// "pc", "home" or nothing for the rest of the world.
pub fn place(ip: IpAddr) -> Option<&'static str> {
    match ip {
        IpAddr::V4(a) if a.is_loopback() => Some("pc"),
        IpAddr::V4(a) if a.is_private() => Some("home"),
        IpAddr::V4(_) => None,
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(v4) => place(v4.into()),
            None if a.is_loopback() => Some("pc"),
            None => (a.segments()[0] & 0xfe00 == 0xfc00).then_some("home"),
        },
    }
}

fn is_ours(port: u16) -> bool {
    let of = |name: &str, at: fn(&str) -> Option<&str>| std::env::var(name).ok().and_then(|v| at(&v)?.parse::<u16>().ok());
    OURS.contains(&port)
        || of("TABLESTON_CONTROL", |v| v.split(':').next()) == Some(port)
        || of("TABLESTON_PANEL", |v| v.rsplit(':').next()) == Some(port)
}

async fn connect(a: &Address, allowed: &[String]) -> Result<TcpStream> {
    if is_ours(a.port) {
        bail!("port {} belongs to Tableston", a.port);
    }
    let all: Vec<SocketAddr> = tokio::net::lookup_host((a.host.as_str(), a.port)).await?.collect();
    let mut last = anyhow::anyhow!("{} is neither this PC nor at home, or not allowed", a.host);
    for to in all {
        // the address that was checked is the one that is used
        if !place(to.ip()).is_some_and(|p| allowed.iter().any(|x| x == p)) {
            continue;
        }
        match tokio::time::timeout(Duration::from_secs(4), TcpStream::connect(to)).await {
            Ok(Ok(s)) => {
                let _ = s.set_nodelay(true);
                return Ok(s);
            }
            Ok(Err(e)) => last = e.into(),
            Err(_) => last = anyhow::anyhow!("{to} does not answer"),
        }
    }
    Err(last)
}

fn fields(head: &str) -> impl Iterator<Item = (&str, &str)> {
    head.split("\r\n").skip(1).filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim(), v.trim()))
}

fn field<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    fields(head).find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v)
}

/// The request as the program gets it. Without the origin of the frame: programs know only the
/// one of iCUE, and it is the user who has allowed this connection.
fn request(head: &str, a: &Address, socket: bool) -> String {
    let method = head.split(' ').next().unwrap_or("GET");
    let host = if a.host.contains(':') { format!("[{}]", a.host) } else { a.host.clone() };
    let mut out = format!("{method} {} HTTP/1.1\r\nHost: {host}:{}\r\n", a.path, a.port);
    for (k, v) in fields(head) {
        let n = k.to_ascii_lowercase();
        let own = matches!(n.as_str(), "host" | "origin" | "referer" | "cookie" | "connection" | "keep-alive" | "proxy-connection" | "upgrade-insecure-requests");
        if !own && !n.starts_with("sec-fetch-") && !n.starts_with("sec-ch-") && !n.starts_with("access-control-") {
            out += &format!("{k}: {v}\r\n");
        }
    }
    out += if socket { "Connection: Upgrade\r\n\r\n" } else { "Connection: close\r\n\r\n" };
    out
}

/// The answer as the widget may read it.
fn answer(head: &str) -> String {
    let mut out = format!("{}\r\n", head.split("\r\n").next().unwrap_or(""));
    for (k, v) in fields(head) {
        let n = k.to_ascii_lowercase();
        if !n.starts_with("access-control-") && !matches!(n.as_str(), "connection" | "keep-alive" | "set-cookie" | "cross-origin-resource-policy") {
            out += &format!("{k}: {v}\r\n");
        }
    }
    out + "Access-Control-Allow-Origin: *\r\nAccess-Control-Expose-Headers: *\r\nConnection: close\r\n\r\n"
}

async fn head_of(s: &mut TcpStream) -> Result<(String, Vec<u8>)> {
    let mut buf = Vec::new();
    loop {
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let rest = buf.split_off(end + 4);
            buf.truncate(end);
            return Ok((String::from_utf8_lossy(&buf).into_owned(), rest));
        }
        if buf.len() > MAX_HEAD || s.read_buf(&mut buf).await? == 0 {
            bail!("strange answer");
        }
    }
}

/// `size`: length of the request's head, which is still in the socket.
pub async fn relay(mut s: TcpStream, head: &str, size: usize, url: &str, allowed: &[String]) -> Result<()> {
    s.read_exact(&mut vec![0; size]).await?;
    if head.starts_with("OPTIONS ") {
        let ask = |n: &str| field(head, n).unwrap_or("").to_string();
        let text = format!(
            "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: {}\r\nAccess-Control-Allow-Headers: {}\r\nAccess-Control-Max-Age: 600\r\nConnection: close\r\n\r\n",
            ask("access-control-request-method"), ask("access-control-request-headers"),
        );
        s.write_all(text.as_bytes()).await?;
        return Ok(s.shutdown().await?);
    }
    let socket = field(head, "upgrade").is_some_and(|u| u.eq_ignore_ascii_case("websocket"));
    let begin = async {
        let a = parse(url).context("not an address")?;
        let mut to = connect(&a, allowed).await?;
        to.write_all(request(head, &a, socket).as_bytes()).await?;
        anyhow::Ok(to)
    };
    let mut to = match begin.await {
        Ok(to) => to,
        Err(e) => {
            // 599: not an answer of the program, see runtime.js
            let why = format!("{e:#}");
            let text = format!("HTTP/1.1 599 Not Reached\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n{why}", why.len());
            s.write_all(text.as_bytes()).await?;
            s.shutdown().await?;
            // a body that nobody reads would reset the connection before the answer arrives
            let mut sink = tokio::io::sink();
            let _ = tokio::time::timeout(Duration::from_secs(1), tokio::io::copy(&mut s, &mut sink)).await;
            return Ok(());
        }
    };
    if socket {
        // both ends speak WebSocket themselves
        tokio::io::copy_bidirectional(&mut s, &mut to).await?;
        return Ok(());
    }
    let length: u64 = field(head, "content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut left = length;
    let mut buf = vec![0u8; 16 * 1024];
    while left > 0 {
        let n = s.read(&mut buf[..left.min(16 * 1024) as usize]).await?;
        if n == 0 {
            return Ok(());
        }
        to.write_all(&buf[..n]).await?;
        left -= n as u64;
    }
    let (head, rest) = tokio::time::timeout(Duration::from_secs(60), head_of(&mut to)).await.context("no answer")??;
    s.write_all(answer(&head).as_bytes()).await?;
    s.write_all(&rest).await?;
    let (mut from_widget, mut to_widget) = s.split();
    let mut one = [0u8; 1];
    tokio::select! {
        r = tokio::io::copy(&mut to, &mut to_widget) => { r?; }
        // the widget has gone: a camera or an event stream would go on forever
        _ = from_widget.read(&mut one) => {}
    }
    let _ = s.shutdown().await;
    Ok(())
}

/// Does a program listen there right now?
pub fn alive(port: u16) -> bool {
    [IpAddr::from([127, 0, 0, 1]), IpAddr::from([0u16, 0, 0, 0, 0, 0, 0, 1])]
        .iter()
        .any(|ip| std::net::TcpStream::connect_timeout(&SocketAddr::new(*ip, port), Duration::from_millis(300)).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let a = |h: &str, p, t: &str| Some(Address { host: h.into(), port: p, path: t.into() });
        assert_eq!(parse("http://127.0.0.1:43830/api?x=1#y"), a("127.0.0.1", 43830, "/api?x=1"));
        assert_eq!(parse("ws://[::1]:59129/v1"), a("::1", 59129, "/v1"));
        assert_eq!(parse("http://Printer.local?a"), a("printer.local", 80, "/?a"));
        for bad in ["https://127.0.0.1/", "http://a@127.0.0.1/", "http://a/\r\nX: 1", "http://a/ b", "http://:80/", "file:///c:/x", "http://a:99999/"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn places() {
        for (ip, p) in [("127.0.0.1", Some("pc")), ("::1", Some("pc")), ("::ffff:127.0.0.1", Some("pc")), ("192.168.1.5", Some("home")), ("fd00::1", Some("home")), ("8.8.8.8", None), ("0.0.0.0", None), ("169.254.169.254", None), ("2a00::1", None)] {
            assert_eq!(place(ip.parse().unwrap()), p, "{ip}");
        }
    }

    #[test]
    fn heads_are_cleaned() {
        let a = parse("http://127.0.0.1:5/x").unwrap();
        let r = request("POST /near?t=secret HTTP/1.1\r\nHost: 127.0.0.1:8768\r\nOrigin: null\r\nReferer: http://h/?t=secret\r\nAuthorization: Bearer k\r\nContent-Length: 2", &a, false);
        assert_eq!(r, "POST /x HTTP/1.1\r\nHost: 127.0.0.1:5\r\nAuthorization: Bearer k\r\nContent-Length: 2\r\nConnection: close\r\n\r\n");
        let r = answer("HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: icue\r\nSet-Cookie: a=b\r\nX-A: 1");
        assert!(r.starts_with("HTTP/1.1 200 OK\r\nX-A: 1\r\nAccess-Control-Allow-Origin: *\r\n") && !r.contains("icue") && !r.contains("a=b"));
    }

    /// A program that says what it heard; the widget's side of a request to it.
    async fn talk(allowed: &[&str], port: Option<u16>, extra: &str, body: &str) -> String {
        let program = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = port.unwrap_or(program.local_addr().unwrap().port());
        tokio::spawn(async move {
            let (mut s, _) = program.accept().await.unwrap();
            let (head, mut rest) = head_of(&mut s).await.unwrap();
            while rest.len() < 2 && head.contains("Content-Length: 2") {
                s.read_buf(&mut rest).await.unwrap();
            }
            let text = format!("{} {}", head.lines().next().unwrap(), String::from_utf8_lossy(&rest));
            s.write_all(format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{text}", text.len()).as_bytes()).await.unwrap();
        });
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let mut c = TcpStream::connect(l.local_addr().unwrap()).await.unwrap();
        let (s, _) = l.accept().await.unwrap();
        let head = format!("POST /near HTTP/1.1\r\nHost: x{extra}");
        c.write_all(format!("{head}\r\n\r\n{body}").as_bytes()).await.unwrap();
        let allowed: Vec<String> = allowed.iter().map(|s| s.to_string()).collect();
        relay(s, &head, head.len() + 4, &format!("http://127.0.0.1:{at}/api"), &allowed).await.unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).await.unwrap();
        out
    }

    #[tokio::test]
    async fn reaches_a_program_only_when_allowed() {
        let good = talk(&["pc"], None, "\r\nContent-Length: 2", "hi").await;
        assert!(good.starts_with("HTTP/1.1 200 OK") && good.ends_with("POST /api HTTP/1.1 hi"), "{good}");
        assert!(talk(&["home"], None, "", "").await.starts_with("HTTP/1.1 599"));
        assert!(talk(&[], None, "", "").await.starts_with("HTTP/1.1 599"));
        for ours in OURS {
            assert!(talk(&["pc", "home"], Some(*ours), "", "").await.contains("belongs to Tableston"));
        }
    }
}
