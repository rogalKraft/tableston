//! Fetches a public web address for a widget. iCUE lets widgets read other sites; a page in a
//! browser may only when the site agrees (CORS), and calendars or feeds rarely do.
//!
//! The widget gets no way into the home network by this: https only, only domains its manifest
//! names, only public addresses, checked again for every redirect and pinned for the request.
use anyhow::{bail, Context, Result};
use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::sync::Semaphore;

const MAX: u64 = 8 << 20;
static AT_ONCE: Semaphore = Semaphore::const_new(4);

pub struct Page {
    pub status: u16,
    pub kind: String,
    pub body: Vec<u8>,
}

/// `domains`: from the manifest; "any" is every public one.
pub async fn get(url: &str, domains: &[String]) -> Result<Page> {
    let _turn = AT_ONCE.acquire().await?;
    tokio::time::timeout(Duration::from_secs(25), follow(url.to_string(), domains)).await.context("the site does not answer")?
}

async fn follow(mut url: String, domains: &[String]) -> Result<Page> {
    for _ in 0..5 {
        let (host, port) = address(&url).context("only https addresses")?;
        if !domains.iter().any(|d| fits(&host, d)) {
            bail!("the widget has no permission for {host}");
        }
        let ip = tokio::net::lookup_host((host.as_str(), port)).await?.map(|a| a.ip()).find(|ip| public(*ip)).context("not a public address")?;
        let (page, next) = once(&url, &host, port, ip).await?;
        match next {
            Some(n) if (300..400).contains(&page.status) => url = n,
            _ => return Ok(page),
        }
    }
    bail!("too many redirects")
}

/// Windows brings curl along; it uses the certificates and the proxy of Windows.
async fn once(url: &str, host: &str, port: u16, ip: IpAddr) -> Result<(Page, Option<String>)> {
    let curl = std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"System32\curl.exe");
    let ip = if ip.is_ipv6() { format!("[{ip}]") } else { ip.to_string() };
    let mut child = tokio::process::Command::new(curl)
        // -q first: no settings file of the user
        .args(["-q", "-s", "-g", "--compressed", "--proto", "=https", "--max-time", "20", "--max-filesize", &MAX.to_string()])
        .args(["--resolve", &format!("{host}:{port}:{ip}"), "-A", "Tableston", "-H", "Accept: */*"])
        .args(["-w", "%{stderr}%{http_code}\n%{content_type}\n%{redirect_url}", "--url", url])
        .creation_flags(crate::NO_WINDOW)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut out = child.stdout.take().context("no output")?.take(MAX + 1);
    let mut err = child.stderr.take().context("no output")?.take(16 * 1024);
    let (mut body, mut about) = (Vec::new(), String::new());
    tokio::try_join!(out.read_to_end(&mut body), err.read_to_string(&mut about))?;
    if body.len() as u64 > MAX {
        bail!("the answer is too large");
    }
    let done = child.wait().await?;
    if !done.success() {
        bail!("curl: {}", done.code().unwrap_or(-1));
    }
    let mut l = about.lines();
    let status = l.next().and_then(|s| s.trim().parse().ok()).context("strange answer")?;
    let kind = l.next().unwrap_or("").trim().chars().filter(|c| c.is_ascii() && !c.is_ascii_control()).take(120).collect();
    let next = l.next().map(str::trim).filter(|n| !n.is_empty()).map(String::from);
    Ok((Page { status, kind, body }, next))
}

/// Host and port of an https address without name and password.
fn address(url: &str) -> Option<(String, u16)> {
    if url.len() > 4000 || url.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\') {
        return None;
    }
    let rest = url.strip_prefix("https://")?;
    let place = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    let (host, port) = place.split_once(':').unwrap_or((place, "443"));
    let good = !host.is_empty() && host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-');
    good.then_some((host.to_ascii_lowercase(), port.parse().ok()?))
}

fn fits(host: &str, domain: &str) -> bool {
    let d = domain.trim_start_matches("*.").to_ascii_lowercase();
    d == "any" || host == d || !d.is_empty() && host.strip_suffix(&d).is_some_and(|h| h.ends_with('.'))
}

fn public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => public4(a),
        IpAddr::V6(a) => {
            let s = a.segments();
            // 2000::/3 without the ranges that carry an IPv4 address inside
            s[0] & 0xe000 == 0x2000 && s[0] != 0x2002 && !(s[0] == 0x2001 && s[1] == 0)
        }
    }
}

fn public4(a: Ipv4Addr) -> bool {
    let o = a.octets();
    let shared = o[0] == 100 && o[1] & 0xc0 == 64;
    let tests = o[0] == 198 && o[1] & 0xfe == 18 || o[0] == 192 && o[1] == 0 && o[2] == 0;
    !(a.is_private() || a.is_loopback() || a.is_link_local() || a.is_documentation() || shared || tests || o[0] == 0 || o[0] >= 224)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_public_https() {
        assert_eq!(address("https://Calendar.google.com/a?b"), Some(("calendar.google.com".into(), 443)));
        assert_eq!(address("https://a.b:8443"), Some(("a.b".into(), 8443)));
        for bad in ["http://a.b/", "https://u:p@a.b/", "https://[::1]/", "https:///x", "file:///c:/x", "https://a.b\\@c/", "https://a.b/ -o x"] {
            assert_eq!(address(bad), None, "{bad}");
        }
        for (ip, yes) in [
            ("142.250.74.46", true), ("127.0.0.1", false), ("192.168.1.1", false), ("10.0.0.1", false), ("172.16.5.5", false), ("169.254.169.254", false),
            ("100.64.0.1", false), ("0.0.0.0", false), ("224.0.0.1", false), ("2a00:1450:4001::1", true), ("::1", false), ("fe80::1", false), ("fd00::1", false), ("::ffff:10.0.0.1", false), ("2002:a00:1::", false),
        ] {
            assert_eq!(public(ip.parse().unwrap()), yes, "{ip}");
        }
    }

    #[test]
    fn domains_of_the_manifest() {
        assert!(fits("api.nhle.com", "any") && fits("api.nhle.com", "nhle.com") && fits("nhle.com", "*.nhle.com"));
        assert!(!fits("evilnhle.com", "nhle.com") && !fits("a.b", "") && !fits("nhle.com.evil.org", "nhle.com"));
    }

    #[tokio::test]
    async fn refuses_the_home_network() {
        let any = ["any".to_string()];
        assert!(get("https://localhost/", &any).await.is_err());
        assert!(get("https://192.168.1.1/", &any).await.is_err());
        assert!(get("https://example.com/", &["other.org".to_string()]).await.is_err());
        assert!(get("https://example.com/", &[]).await.is_err());
    }

    /// Needs the internet: `cargo test --bin tableston-bridge reads_a_calendar -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn reads_a_calendar() {
        let p = get("https://calendar.google.com/calendar/ical/en.usa%23holiday%40group.v.calendar.google.com/public/basic.ics", &["any".to_string()]).await.unwrap();
        println!("{} {} {}", p.status, p.kind, p.body.len());
        assert!(p.status == 200 && p.body.starts_with(b"BEGIN:VCALENDAR"));
    }
}
