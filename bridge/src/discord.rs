//! Setting up Discord from the card of our Discord widget. PhoneBox holds the connection; it needs
//! an application of the user at Discord (ID and secret, in the settings of the panel).
//!
//! PhoneBox answers for chat, sounds and screen sharing only while a Discord block of its own stands
//! on an enabled page. Ours is a block of HTML to it. So there is a sub page with its block, which
//! nobody comes across while turning pages (HELPER).
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::windows::named_pipe::{ClientOptions, NamedPipeClient};

pub const HELPER: &str = "tableston-discord";
const BLOCK: &str = "tableston-discord-block";
const PIPE_BUSY: i32 = 231;

/// For the window. The secret itself never leaves the PC program.
pub async fn state() -> Result<Value> {
    let cfg = crate::widget::panel_config()?["discord"].take();
    let (_, body) = crate::host::panel("GET", "/api/discord", "X-PhoneBox-Panel: 1\r\n", b"").await?;
    let now: Value = serde_json::from_slice(&body).context("strange answer")?;
    let s = &now["snapshot"];
    let error = s["error"].as_str().unwrap_or("");
    let mut trouble = trouble(error);
    if trouble == "away" {
        // PhoneBox says the same when Discord does not know the application
        trouble = match known(cfg["clientId"].as_str().unwrap_or("")).await {
            Hello::Away => "away",
            Hello::Unknown => "id",
            Hello::Fine | Hello::Silent => "starting",
        };
    }
    Ok(json!({
        "on": cfg["enabled"] == true, "connected": s["connected"] == true,
        "user": s["user"].as_str().or(s["user"]["name"].as_str()).or(s["user"]["username"].as_str()),
        "id": cfg["clientId"].as_str().unwrap_or(""), "secret": cfg["clientSecret"].as_str().is_some_and(|s| !s.is_empty()),
        "control": cfg["allowControl"] == true, "chat": cfg["chat"] == true, "share": cfg["screenShare"] == true,
        "trouble": trouble, "error": error,
    }))
}

/// What PhoneBox reports, as a word for the window to explain.
fn trouble(error: &str) -> &'static str {
    let has = |what: &str| error.contains(what);
    match error {
        "" => "",
        _ if has("client ID and secret") => "empty",
        _ if has("Waiting for you") => "asking",
        _ if has("not approved") => "declined",
        _ if has("not running") => "away",
        _ if has("redirect") => "redirect",
        _ if has("token service") => "secret",
        _ if has("refused the client ID") => "id",
        _ if has("login was refused") => "refused",
        _ => "other",
    }
}

pub async fn act(what: &str, v: &Value) -> Result<()> {
    match what {
        "connect" => connect(v["id"].as_str().unwrap_or("").trim(), v["secret"].as_str().unwrap_or("").trim()).await,
        "off" => edit(|cfg| {
            turn_off(cfg);
            Ok(())
        }).await,
        "control" | "chat" | "share" => {
            let on = v.as_bool().context("true or false")?;
            let name = match what { "control" => "allowControl", "chat" => "chat", _ => "screenShare" };
            edit(move |cfg| {
                cfg["discord"][name] = on.into();
                help(cfg);
                Ok(())
            }).await
        }
        _ => bail!("unknown request"),
    }
}

async fn connect(id: &str, secret: &str) -> Result<()> {
    if !(15..=22).contains(&id.len()) || !id.bytes().all(|b| b.is_ascii_digit()) {
        bail!("id");
    }
    if secret.len() > 200 || !secret.bytes().all(|b| b.is_ascii_graphic()) {
        bail!("secret");
    }
    match hello(id).await {
        Hello::Unknown => bail!("id"),
        Hello::Away => bail!("away"),
        // silent: it cannot be checked now, PhoneBox goes on trying
        Hello::Fine | Hello::Silent => {}
    }
    let was = crate::widget::panel_config()?["discord"].take();
    if secret.is_empty() && was["clientSecret"].as_str().unwrap_or("").is_empty() {
        bail!("secret");
    }
    if was["enabled"] == true {
        // after a refusal PhoneBox asks again only when it has been off for a moment
        edit(|cfg| {
            cfg["discord"]["enabled"] = false.into();
            Ok(())
        }).await?;
        tokio::time::sleep(Duration::from_secs(4)).await;
    }
    let (id, secret) = (id.to_string(), secret.to_string());
    edit(move |cfg| {
        if !cfg["discord"].is_object() {
            cfg["discord"] = json!({});
        }
        let d = &mut cfg["discord"];
        d["enabled"] = true.into();
        d["clientId"] = id.into();
        if !secret.is_empty() {
            d["clientSecret"] = secret.into();
        }
        help(cfg);
        Ok(())
    }).await
}

/// PhoneBox tells who is in a voice channel only for favourite servers of a Discord block, for the
/// others just how many. So the servers opened in our widget become favourites of the helper, where
/// nobody sees them. `ids`: what the widget watches now.
pub async fn name_people(ids: &str) -> Result<()> {
    static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
    let _one = ONE.lock().await;
    for _ in 0..6 {
        let cfg = tokio::task::spawn_blocking(crate::widget::panel_config).await??;
        let Some((id, on)) = next_favourite(&cfg, ids) else { return Ok(()) };
        let (_, body) = crate::host::panel("GET", "/api/config", "X-PhoneBox-Panel: 1\r\n", b"").await?;
        let now: Value = serde_json::from_slice(&body).context("strange answer")?;
        let version = now["version"].as_str().filter(|v| v.bytes().all(|b| b.is_ascii_alphanumeric())).context("no version")?;
        let path = format!("/api/widget/{HELPER}/{BLOCK}/discord-favorite?kind=guild&id={id}&on={on}&version={version}");
        let (status, _) = crate::host::panel("POST", &path, "X-PhoneBox-Panel: 1\r\n", b"").await?;
        if status != 200 {
            bail!("the panel answers {status}");
        }
    }
    Ok(())
}

/// Discord is asked for every channel of a favourite again and again: only the servers opened last.
const FAVOURITES: usize = 8;

/// The next change: a server to add, or one too many to drop.
fn next_favourite(cfg: &Value, ids: &str) -> Option<(String, bool)> {
    let block = pages(cfg).iter().find(|p| p["id"] == HELPER)?["widgets"].as_array()?.iter().find(|w| w["id"] == BLOCK)?;
    let has: Vec<&str> = block["options"]["favGuilds"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let wanted: Vec<&str> = ids.split(',').filter(|i| (15..=22).contains(&i.len()) && i.bytes().all(|b| b.is_ascii_digit())).take(FAVOURITES).collect();
    let new = wanted.iter().find(|i| !has.contains(i));
    if has.len() + usize::from(new.is_some()) > FAVOURITES {
        let old = has.iter().find(|i| !wanted.contains(i))?;
        return Some((old.to_string(), false));
    }
    new.map(|i| (i.to_string(), true))
}

async fn edit(work: impl FnOnce(&mut Value) -> Result<()> + Send + 'static) -> Result<()> {
    tokio::task::spawn_blocking(move || crate::widget::edit(&crate::widget::config(), work)).await?
}

fn turn_off(cfg: &mut Value) {
    if cfg["discord"].is_object() {
        cfg["discord"]["enabled"] = false.into();
    }
    help(cfg);
}

/// Our widget is being removed: what was entered for it goes as well. Discord set up for blocks of
/// the panel stays.
pub fn forget(cfg: &mut Value) {
    if !pages(cfg).iter().any(|p| p["id"] == HELPER) {
        return;
    }
    turn_off(cfg);
    let elsewhere = pages(cfg).iter().flat_map(|p| p["widgets"].as_array().into_iter().flatten()).any(|w| w["type"].as_str().is_some_and(|t| t.starts_with("discord")));
    if elsewhere {
        cfg["discord"]["enabled"] = true.into();
    } else if let Some(d) = cfg["discord"].as_object_mut() {
        d.remove("clientId");
        d.remove("clientSecret");
        let _ = std::fs::remove_file(crate::dir().join("panel").join("discord-token.json"));
    }
}

fn pages(cfg: &Value) -> &[Value] {
    cfg["pages"].as_array().map_or(&[], Vec::as_slice)
}

/// The hidden page with PhoneBox' block: there while Discord is on, with the same rights.
fn help(cfg: &mut Value) {
    let (on, control) = (cfg["discord"]["enabled"] == true, cfg["discord"]["allowControl"] == true);
    let mut page = json!({ "id": HELPER, "title": "Discord", "icon": "", "enabled": true, "subPage": true, "widgets": [
        { "id": BLOCK, "type": "discord", "x": 0, "y": 0, "w": 12, "h": 6, "options": { "channels": true, "notifications": false, "control": control } },
    ] });
    let Some(pages) = cfg["pages"].as_array_mut() else { return };
    let at = pages.iter().position(|p| p["id"] == HELPER);
    match (at, on) {
        (Some(i), true) => {
            // see name_people
            let known = pages[i]["widgets"][0]["options"]["favGuilds"].take();
            if known.is_array() {
                page["widgets"][0]["options"]["favGuilds"] = known;
            }
            pages[i] = page;
        }
        (None, true) => pages.push(page),
        (Some(i), false) => {
            pages.remove(i);
        }
        (None, false) => {}
    }
}

/// After the start: somebody may have set up Discord in the panel, before there was our card.
pub fn settle() -> Result<()> {
    let config = crate::widget::config();
    let before = crate::widget::panel_config()?;
    let mut after = before.clone();
    if ours(&before) {
        help(&mut after);
    }
    // the panel loads anew after every change
    if after == before {
        return Ok(());
    }
    crate::widget::edit(&config, |cfg| {
        help(cfg);
        Ok(())
    })
}

/// Is our widget there?
fn ours(cfg: &Value) -> bool {
    pages(cfg).iter().any(|p| p["id"] == PAGE || p["widgets"].as_array().into_iter().flatten().any(|w| w["id"] == PAGE))
}

/// The page or block of our widget (widget::page_id)
pub const PAGE: &str = "icue-com-tableston-discord";

#[derive(Debug, Clone, Copy, PartialEq)]
enum Hello {
    /// no Discord on this PC, or it is just starting
    Away,
    /// Discord does not know this application
    Unknown,
    /// Discord is there, but does not answer: it lets those wait who ask often
    Silent,
    Fine,
}

/// The last answer: application, when, what
static KNOWN: Mutex<Option<(String, Instant, Hello)>> = Mutex::new(None);

fn remember(id: &str, h: Hello) {
    *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) = Some((id.into(), Instant::now(), h));
}

/// For the window, which asks every two seconds: Discord itself is asked once a minute.
async fn known(id: &str) -> Hello {
    let mut there = false;
    for n in 0..10 {
        there = there || open(n).await.is_some();
    }
    if !there {
        return Hello::Away;
    }
    let last = KNOWN.lock().unwrap_or_else(PoisonError::into_inner).clone().filter(|(i, ..)| i == id);
    let h = last.as_ref().map_or(Hello::Silent, |l| l.2);
    if last.is_none_or(|(_, at, _)| at.elapsed() > Duration::from_secs(60)) {
        remember(id, h); // so that the next question does not start another one
        let id = id.to_string();
        tokio::spawn(async move { hello(&id).await });
    }
    if h == Hello::Away { Hello::Silent } else { h }
}

/// Says hello to Discord in the name of the application. Nothing appears on the screen by that.
async fn hello(id: &str) -> Hello {
    let mut said = Hello::Away;
    for n in 0..10 {
        let Some(mut pipe) = open(n).await else { continue };
        said = Hello::Silent;
        let ask = async {
            let text = json!({ "v": 1, "client_id": id }).to_string();
            let mut out = [0u32.to_le_bytes(), (text.len() as u32).to_le_bytes()].concat();
            out.extend(text.as_bytes());
            pipe.write_all(&out).await?;
            let (op, len) = (pipe.read_u32_le().await?, pipe.read_u32_le().await?);
            let mut body = vec![0; len.min(64 * 1024) as usize];
            pipe.read_exact(&mut body).await?;
            anyhow::Ok((op, serde_json::from_slice::<Value>(&body).unwrap_or_default()))
        };
        match tokio::time::timeout(Duration::from_secs(9), ask).await {
            Ok(Ok((1, _))) => said = Hello::Fine,
            Ok(Ok((2, v))) if v["code"] == 4000 => said = Hello::Unknown,
            _ => continue,
        }
        break;
    }
    if said != Hello::Silent {
        remember(id, said);
    }
    said
}
async fn open(n: u32) -> Option<NamedPipeClient> {
    for _ in 0..5 {
        match ClientOptions::new().open(format!(r"\\.\pipe\discord-ipc-{n}")) {
            Ok(p) => return Some(p),
            Err(e) if e.raw_os_error() == Some(PIPE_BUSY) => tokio::time::sleep(Duration::from_millis(100)).await,
            Err(_) => return None,
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_helper_comes_and_goes_with_discord() {
        let mut cfg = json!({ "discord": { "enabled": true, "allowControl": true, "clientId": "1", "clientSecret": "2" }, "pages": [{ "id": PAGE, "widgets": [] }] });
        help(&mut cfg);
        help(&mut cfg);
        assert_eq!(cfg["pages"].as_array().unwrap().len(), 2);
        assert!(cfg["pages"][1]["subPage"] == true && cfg["pages"][1]["widgets"][0]["options"]["control"] == true);
        // what the user allows, the helper must not widen
        cfg["discord"]["allowControl"] = false.into();
        help(&mut cfg);
        assert!(cfg["pages"][1]["widgets"][0]["options"]["control"] == false);
        turn_off(&mut cfg);
        assert_eq!(cfg["pages"].as_array().unwrap().len(), 1);
        assert_eq!(cfg["discord"]["clientSecret"], "2");
    }

    #[test]
    fn servers_opened_in_the_widget_become_favourites() {
        let mut cfg = json!({ "discord": { "enabled": true }, "pages": [] });
        let id = |n: usize| format!("{}", 100_000_000_000_000_000 + n);
        assert_eq!(next_favourite(&cfg, &id(1)), None);
        help(&mut cfg);
        assert_eq!(next_favourite(&cfg, &format!("x,1&a=b,{}", id(1))), Some((id(1), true)));
        cfg["pages"][0]["widgets"][0]["options"]["favGuilds"] = json!([id(1)]);
        assert_eq!(next_favourite(&cfg, &id(1)), None);
        help(&mut cfg);
        assert_eq!(next_favourite(&cfg, &id(1)), None, "kept when the helper is renewed");
        cfg["pages"][0]["widgets"][0]["options"]["favGuilds"] = (0..FAVOURITES).map(id).collect();
        assert_eq!(next_favourite(&cfg, &format!("{},{}", id(0), id(50))), Some((id(1), false)));
        assert_eq!(next_favourite(&cfg, &id(0)), None);
    }

    #[test]
    fn removing_the_widget_leaves_blocks_of_the_panel_alone() {
        let on = json!({ "enabled": true, "clientId": "1", "clientSecret": "2" });
        // never set up by us
        let mut cfg = json!({ "discord": on, "pages": [] });
        forget(&mut cfg);
        assert_eq!(cfg["discord"], on);
        let mut cfg = json!({ "discord": on, "pages": [{ "id": "home", "widgets": [{ "type": "discord-bar" }] }] });
        help(&mut cfg);
        forget(&mut cfg);
        assert_eq!(cfg["discord"], on);
        assert_eq!(cfg["pages"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn the_name_of_the_page_is_right() {
        let own = crate::own::names().find(|n| *n == "discord").unwrap();
        let id = String::from_utf8(crate::own::files(std::path::Path::new(&format!("tableston:{own}"))).unwrap()["manifest.json"].clone()).unwrap();
        let m: Value = serde_json::from_str(&id).unwrap();
        assert_eq!(crate::widget::page_id(m["id"].as_str().unwrap()), PAGE);
    }

    #[test]
    fn reports_of_the_panel_are_understood() {
        for (e, t) in [
            ("", ""), ("Discord is not running", "away"), ("Waiting for you to approve PhoneBox in Discord", "asking"),
            ("Enter the application's client ID and secret (Settings › General › Discord)", "empty"),
            ("Discord login was refused (Missing \"redirect_uri\" in request). PhoneBox will not ask again", "redirect"),
            ("Discord login was refused (x)", "refused"), ("PhoneBox was not approved in Discord in time.", "declined"),
            ("Discord's token service answered HTTP 401", "secret"), ("something new", "other"),
        ] {
            assert_eq!(trouble(e), t, "{e}");
        }
    }

    #[tokio::test]
    async fn nonsense_is_not_saved() {
        for (id, secret) in [("", ""), ("abc", "x"), ("12345", "x"), ("123456789012345678x", "x")] {
            assert_eq!(connect(id, secret).await.unwrap_err().to_string(), "id");
        }
        assert_eq!(connect("123456789012345678", "a b").await.unwrap_err().to_string(), "secret");
    }

    /// With Discord running: `cargo test --bin tableston-bridge discord_knows -- --ignored`
    #[tokio::test]
    #[ignore]
    async fn discord_knows_no_such_application() {
        let h = hello("123456789012345678").await;
        assert!(matches!(h, Hello::Unknown | Hello::Silent), "{h:?}");
    }

    /// Against another panel (TABLESTON_PANEL) and a folder of its own (LOCALAPPDATA).
    #[tokio::test]
    #[ignore]
    async fn the_way_to_a_panel() {
        edit(|cfg| {
            cfg["discord"] = json!({ "enabled": true, "clientId": "123456789012345678", "clientSecret": "x", "allowControl": true, "chat": true, "screenShare": true });
            help(cfg);
            Ok(())
        }).await.unwrap();
        for _ in 0..8 {
            tokio::time::sleep(Duration::from_secs(4)).await;
            println!("{}", state().await.unwrap());
        }
        act("chat", &json!(false)).await.unwrap();
        act("off", &Value::Null).await.unwrap();
        tokio::time::sleep(Duration::from_secs(4)).await;
        println!("{:#}", state().await.unwrap());
    }
}
