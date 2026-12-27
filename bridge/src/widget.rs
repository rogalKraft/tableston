//! `tableston-bridge widget <file|folder> [--check] [--set name=value ...] [--allow-files]
//! [--allow-near] [--out page.html] [--config config.json]`: puts an iCUE widget on a page of its own in PhoneBox.
//!
//! --check only tells what the widget is and wants; --allow-files grants the file and folder
//! permissions of its manifest, --allow-near the way to programs on this PC and devices at home
//! (near.rs; ask the user first); --out only writes the finished page.
//! Nothing of the widget runs during the installation.
use crate::NO_WINDOW;
use anyhow::{bail, Context, Result};
use regex::{Captures, Regex};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

const RUNTIME: &str = include_str!("../../icue/runtime.js");
const PANEL: &str = "127.0.0.1:18765";
const MAX: usize = 12 << 20;
/// Raise it when a page made by this file changes in a way that installed widgets need too.
const FORMAT: u64 = 1;
/// Plugins that do their job
const KNOWN: &[&str] = &[
    "Sensorsdataprovider", "Mediadataprovider", "Linkprovider", "Fpsdataprovider",
    "Notificationsprovider", "Filesystemprovider", "Deviceactionprovider",
];
/// Only for our own widgets: voices and messages of other people
const PRIVATE: &str = "Discordprovider";
/// Plugins that load, but cannot do their job: the widget is told so
const PARTLY: &[&str] = &["Streamdeck"];

pub type Files = BTreeMap<String, Vec<u8>>;

#[derive(Default)]
struct Options {
    source: PathBuf,
    set: Map<String, Value>,
    config: Option<PathBuf>,
    out: Option<PathBuf>,
    access: Access,
    check: bool,
}

/// What the user has allowed beyond the plugins and sites
#[derive(Clone, Copy, Default)]
pub struct Access {
    pub files: bool,
    pub near: bool,
}

/// Programs on this PC and devices at home that a widget talks to
#[derive(Default)]
struct Near {
    pc: bool,
    home: bool,
    /// as far as the widget names them; often it is a setting
    ports: BTreeSet<u16>,
}

impl Near {
    fn places(&self) -> Vec<&'static str> {
        [(self.pc, "pc"), (self.home, "home")].into_iter().filter(|(on, _)| *on).map(|(_, p)| p).collect()
    }
}

pub fn run(args: &[&str]) -> i32 {
    if args == ["--renew"] {
        renew();
        return 0;
    }
    match options(args).and_then(install) {
        Ok(text) => {
            println!("{text}");
            0
        }
        Err(e) => {
            eprintln!("{e:#}");
            1
        }
    }
}

use crate::language::russian;

pub fn say<'a>(ru: &'a str, en: &'a str) -> &'a str {
    if russian() { ru } else { en }
}

fn options(args: &[&str]) -> Result<Options> {
    let mut o = Options::default();
    let mut it = args.iter();
    o.source = it.next().context(say("Не указан виджет", "Which widget?"))?.into();
    while let Some(a) = it.next() {
        let mut value = || it.next().with_context(|| format!("{a} ?"));
        match *a {
            "--set" => {
                let (k, v) = value()?.split_once('=').context("--set name=value")?;
                let v = serde_json::from_str(v).unwrap_or_else(|_| v.into());
                o.set.insert(k.into(), v);
            }
            "--config" => o.config = Some(value()?.into()),
            "--out" => o.out = Some(value()?.into()),
            "--allow-files" => o.access.files = true,
            "--allow-near" => o.access.near = true,
            "--check" => o.check = true,
            _ => bail!("{a} ?"),
        }
    }
    Ok(o)
}

fn install(o: Options) -> Result<String> {
    let w = Widget::from(&o.source)?;
    if o.check {
        return Ok(w.about(true));
    }
    let key = if o.out.is_some() { None } else { Some(w.grant(&crate::dir().join("widgets.json"), o.access)?) };
    let (state, language) = (state().unwrap_or_default(), if russian() { "ru" } else { "en" });
    let html = w.page(key.as_deref(), &o.set, &state, language);
    if let Some(out) = o.out {
        std::fs::write(out, html)?;
        return Ok(w.about(false));
    }
    let ours = o.config.is_none();
    edit(&o.config.unwrap_or_else(config), |cfg| add_page(cfg, &w.id, &w.name, html))?;
    if ours {
        keep(&o.source, &page_id(&w.id))?;
    }
    Ok(w.about(false))
}

/// The package of an installed widget, for renew().
pub fn package(page: &str) -> PathBuf {
    crate::dir().join("widgets").join(format!("{page}.icuewidget"))
}

/// Where the widget of this page can be made anew from.
fn origin(page: &str) -> Option<PathBuf> {
    let ours = crate::own::names().map(|n| PathBuf::from(format!("tableston:{n}")));
    let file = package(page);
    // a package first: nothing of ours is ever kept as one
    if file.is_file() { Some(file) } else { ours.into_iter().find(|s| Widget::from(s).is_ok_and(|w| page_id(&w.id) == page)) }
}

fn keep(source: &Path, page: &str) -> Result<()> {
    let to = package(page);
    if source == to {
        return Ok(());
    }
    // installed from a folder: an older package must not come back
    let _ = std::fs::remove_file(&to);
    if source.is_file() {
        std::fs::create_dir_all(crate::dir().join("widgets"))?;
        std::fs::copy(source, to)?;
    }
    Ok(())
}

/// Made by another version of this program?
fn is_old(html: &str, data: &Value) -> bool {
    let plain = |s: &str| s.replace('\r', "");
    let runtime = plain(&harmless(RUNTIME));
    let ours = runtime.split("(__WIDGET__)").next().unwrap_or("");
    data["format"].as_u64().unwrap_or(1) != FORMAT || !plain(html).contains(ours) || data["own"].as_str().is_some_and(|v| is_other(data, v))
        || data["built"].as_str().is_some_and(|p| p != crate::builder::current_player())
}

/// One of our own widgets, but not as it is compiled in now?
fn is_other(data: &Value, version: &str) -> bool {
    let id = data["uniqueId"].as_str().and_then(|u| u.strip_prefix("tableston-")).unwrap_or("");
    origin(&page_id(id)).and_then(|s| Widget::from(&s).ok()).is_some_and(|w| w.version() != version)
}

/// After an update of Tableston: makes the pages of the installed widgets anew. Settings, data and
/// permissions stay as they are.
pub fn renew() {
    let Ok(all) = all() else { return }; // no panel yet
    let granted = load(&crate::dir().join("widgets.json")).unwrap_or(Value::Null);
    for w in all.as_array().into_iter().flatten().filter(|w| w["old"] == true) {
        let page = w["page"].as_str().unwrap_or("");
        let Some(file) = origin(page) else {
            crate::link::log(&format!("widget {page} is from an older version, its package is not here"));
            continue;
        };
        let done = if w["built"] == true { crate::builder::again(page) } else { put(&file, allowed(&granted, page)).map(|_| ()) };
        match done {
            Ok(()) => crate::link::log(&format!("widget {page} renewed")),
            Err(e) => crate::link::log(&format!("widget {page} not renewed: {e:#}")),
        }
    }
}

/// What `widgets.json` grants to the widget of this page.
fn allowed(granted: &Value, page: &str) -> Access {
    let has = |what: &str| {
        granted.as_object().into_iter().flatten().any(|(_, g)| page_id(g["id"].as_str().unwrap_or("")) == page && g[what].as_array().is_some_and(|f| !f.is_empty()))
    };
    Access { files: has("files"), near: has("near") }
}

/// Gives or takes a permission later.
pub fn access(page: &str, access: Access) -> Result<()> {
    let file = origin(page).context(say("Добавьте файл виджета ещё раз", "Add the file of the widget once more"))?;
    put(&file, access).map(|_| ())
}

/// A picture for a setting of the type media-selector; its value is made by the window.
pub fn media(page: &str, property: &str, kind: &str, body: &[u8]) -> Result<String> {
    let mut cfg = load(&config())?;
    let at = find_in(&cfg, page).context("no such widget")?;
    let d = html_at(&mut cfg, at).and_then(|h| data_of(h.as_str()?)).context("this widget has to be installed again")?.1;
    if !d["properties"].as_array().into_iter().flatten().any(|p| p["name"] == property && p["type"] == "media-selector") {
        bail!("the widget has no picture {property:?}");
    }
    let id = d["uniqueId"].as_str().and_then(|u| u.strip_prefix("tableston-")).filter(|i| rx("^[a-z0-9.-]{1,100}$").is_match(i)).context("bad id")?;
    crate::host::keep_media(id, property, &kind.to_ascii_lowercase(), body)
}

pub fn config() -> PathBuf {
    crate::dir().join("panel").join("config.json")
}

/// JSON that may stand inside of a script
pub fn script_json(v: &Value) -> String {
    v.to_string().replace('<', "\\u003c").replace('\u{2028}', "\\u2028").replace('\u{2029}', "\\u2029")
}

// --- For the window (ui.rs) ---------------------------------------------------------------

/// What a package is and wants, before the user decides.
pub fn look(file: &Path) -> Result<Value> {
    let w = Widget::from(file)?;
    let about: Vec<String> = w.about(true).lines().map(|l| l.strip_prefix("files: ").or_else(|| l.strip_prefix("near: ")).unwrap_or(l).to_string()).collect();
    Ok(json!({ "about": about.join("\n"), "files": !w.paths().is_empty(), "near": !w.near().places().is_empty() }))
}

/// Our own widgets for the window: name, title, what it does, its page if it is installed.
pub fn own() -> Result<Value> {
    let all = all()?;
    let on = |page: &str| all.as_array().into_iter().flatten().any(|w| w["page"] == page);
    crate::own::names().map(|n| {
        let w = Widget::from(Path::new(&format!("tableston:{n}")))?;
        let page = page_id(&w.id);
        Ok(json!({ "name": n, "title": w.name, "installed": on(&page), "page": page }))
    }).collect::<Result<Vec<_>>>().map(Value::from)
}

/// Installs or renews a widget; what the user has set stays. Returns its page.
pub fn put(file: &Path, access: Access) -> Result<String> {
    let w = Widget::from(file)?;
    let page = page_id(&w.id);
    let old = all()?.as_array().into_iter().flatten().find(|o| o["page"] == page.as_str()).map(|o| o["settings"].clone());
    let set = old.and_then(|s| s.as_object().cloned()).unwrap_or_default();
    install(Options { source: file.into(), access, set, ..Options::default() })?;
    Ok(page)
}

/// The data that runtime.js of a finished page gets, and where it stands in the page.
fn data_of(html: &str) -> Option<(std::ops::Range<usize>, Value)> {
    let start = html.find("})({\"uniqueId\"")? + 3;
    let mut it = serde_json::Deserializer::from_str(&html[start..]).into_iter::<Value>();
    let v = it.next()?.ok()?;
    Some((start..start + it.byte_offset(), v))
}

/// Where the widget stands: its page and its place in the list there. `page` is the name it goes by
/// everywhere (page_id): that of its own page, or that of its block on another one (place.rs).
fn find_in(cfg: &Value, page: &str) -> Option<(usize, usize)> {
    if !page.starts_with("icue-") {
        return None;
    }
    cfg["pages"].as_array()?.iter().enumerate().find_map(|(i, p)| {
        let own = p["id"] == page;
        let at = p["widgets"].as_array()?.iter().position(|w| w["type"] == "html" && (own || w["id"] == page))?;
        Some((i, at))
    })
}

fn html_at(cfg: &mut Value, (page, at): (usize, usize)) -> Option<&mut Value> {
    cfg["pages"].get_mut(page)?["widgets"].get_mut(at).map(|w| &mut w["options"]["html"])
}

fn load(config: &Path) -> Result<Value> {
    let text = std::fs::read_to_string(config).with_context(|| config.display().to_string())?;
    Ok(serde_json::from_str(text.trim_start_matches('\u{feff}'))?)
}

/// All installed widgets with their settings.
pub fn all() -> Result<Value> {
    let cfg = load(&config())?;
    let granted = load(&crate::dir().join("widgets.json")).unwrap_or(Value::Null);
    let mut out = Vec::new();
    let blocks = cfg["pages"].as_array().into_iter().flatten().flat_map(|p| p["widgets"].as_array().into_iter().flatten().map(move |w| (p, w)));
    for (p, w) in blocks {
        let own = p["id"].as_str().is_some_and(|i| i.starts_with("icue-"));
        let Some(name) = (if own { p["id"].as_str() } else { w["id"].as_str() }).filter(|i| i.starts_with("icue-") && w["type"] == "html") else { continue };
        let Some(h) = w["options"]["html"].as_str() else { continue };
        let Some((_, d)) = data_of(h) else { continue };
        let old = is_old(h, &d);
        let has = allowed(&granted, name);
        let title = if own { &p["title"] } else { &d["name"] };
        out.push(json!({
            "wants": d["wants"], "access": { "files": has.files, "near": has.near },
            "page": name, "title": title, "enabled": p["enabled"], "on": if own { Value::Null } else { p["title"].clone() }, "properties": d["properties"], "settings": d["settings"],
            "translations": d["translations"], "modules": d["modules"], "groups": d["groups"], "old": old, "built": d["built"].is_string(),
        }));
    }
    Ok(out.into())
}

/// Any change of the panel's settings by us.
pub fn edit(config: &Path, work: impl FnOnce(&mut Value) -> Result<()>) -> Result<()> {
    // one change at a time, or the later one would undo the earlier
    static BUSY: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = BUSY.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut cfg = load(config)?;
    work(&mut cfg)?;
    save(config, &serde_json::to_string_pretty(&cfg)?)
}

fn change(config: &Path, page: &str, work: impl FnOnce(&mut Value, (usize, usize)) -> Result<()>) -> Result<()> {
    edit(config, |cfg| {
        let at = find_in(cfg, page).context("no such widget")?;
        work(cfg, at)
    })
}

/// Only for a widget with a page of its own: the others on a page have to stay.
pub fn show(page: &str, on: bool) -> Result<()> {
    change(&config(), page, |cfg, (p, _)| {
        if cfg["pages"][p]["id"] != page {
            bail!("this widget is a block of another page");
        }
        cfg["pages"][p]["enabled"] = on.into();
        Ok(())
    })
}

/// A widget from the builder has got another name: so does its page.
pub fn rename(page: &str, name: &str) -> Result<()> {
    change(&config(), page, |cfg, (p, _)| {
        if cfg["pages"][p]["id"] == page {
            cfg["pages"][p]["title"] = name.chars().take(30).collect::<String>().into();
        }
        Ok(())
    })
}

pub fn panel_config() -> Result<Value> {
    load(&config())
}

/// The pages of the panel with everything on them.
pub fn pages() -> Result<Value> {
    crate::place::map(&load(&config())?)
}

/// Moves a widget. `to`: a page of the panel, or None for a page of its own; `beside`: the block
/// that gives away half of its place, or None for a free one.
pub fn place(page: &str, to: Option<&str>, beside: Option<&str>) -> Result<()> {
    change(&config(), page, |cfg, at| place_in(cfg, page, at, to, beside))
}

fn place_in(cfg: &mut Value, page: &str, (p, w): (usize, usize), to: Option<&str>, beside: Option<&str>) -> Result<()> {
    if beside == Some(page) {
        bail!("beside itself");
    }
    // put together on a copy: a refusal must not leave half of the work
    let mut new = cfg.clone();
    let own = cfg["pages"][p]["id"] == page;
    let html = cfg["pages"][p]["widgets"][w]["options"]["html"].clone();
    let title = if own { cfg["pages"][p]["title"].clone() } else { data_of(html.as_str().unwrap_or("")).map_or(Value::Null, |(_, d)| d["name"].clone()) };
    let pages = new["pages"].as_array_mut().context("config.json: pages")?;
    if own {
        if to.is_none() {
            return Ok(());
        }
        pages.remove(p);
    } else {
        crate::place::take(&mut pages[p], page)?;
    }
    match to {
        None => pages.push(own_page(page, title.as_str().unwrap_or(page), html)),
        Some(id) => {
            let target = pages.iter_mut().find(|t| t["id"] == id && !id.starts_with("icue-")).context("no such page")?;
            crate::place::add(target, json!({ "id": page, "type": "html", "options": { "html": html, "swipe": true } }), beside)?;
        }
    }
    *cfg = new;
    Ok(())
}

pub fn set(page: &str, name: &str, value: &Value) -> Result<()> {
    change(&config(), page, |cfg, at| set_in(html_at(cfg, at).context("no page")?, name, value))
}

fn set_in(html: &mut Value, name: &str, value: &Value) -> Result<()> {
    if value.is_object() || value.is_null() || value.to_string().len() > 4000 {
        bail!("bad value");
    }
    let old = html.as_str().context("no page")?;
    let (place, mut d) = data_of(old).context("this widget has to be installed again")?;
    if !d["properties"].as_array().into_iter().flatten().any(|p| p["name"] == name) {
        bail!("the widget has no setting {name:?}");
    }
    if !d["settings"].is_object() {
        d["settings"] = json!({});
    }
    d["settings"][name] = value.clone();
    *html = format!("{}{}{}", &old[..place.start], script_json(&d), &old[place.end..]).into();
    Ok(())
}

/// The page, the key and what the widget has stored.
pub fn remove(page: &str) -> Result<()> {
    let mut id = String::new();
    change(&config(), page, |cfg, at| {
        if let Some((_, d)) = html_at(cfg, at).and_then(|h| data_of(h.as_str()?)) {
            id = d["uniqueId"].as_str().and_then(|u| u.strip_prefix("tableston-")).unwrap_or("").into();
        }
        let pages = cfg["pages"].as_array_mut().context("config.json: pages")?;
        if pages[at.0]["id"] == page {
            pages.remove(at.0);
        } else {
            crate::place::take(&mut pages[at.0], page)?;
        }
        if page == crate::discord::PAGE {
            crate::discord::forget(cfg);
        }
        Ok(())
    })?;
    let _ = std::fs::remove_file(package(page));
    if id.is_empty() {
        return Ok(());
    }
    let file = crate::dir().join("widgets.json");
    if let Ok(mut all) = load(&file) {
        if let Some(m) = all.as_object_mut() {
            m.retain(|_, w| w["id"] != id.as_str());
        }
        save(&file, &serde_json::to_string_pretty(&all)?)?;
    }
    crate::host::forget(&id);
    Ok(())
}

/// PhoneBox has the file open now and then.
fn save(path: &Path, text: &str) -> Result<()> {
    for _ in 0..10 {
        if std::fs::write(path, text).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    std::fs::write(path, text).with_context(|| path.display().to_string())
}

// --- Reading the package ---------------------------------------------------------------

pub fn read(source: &Path) -> Result<Files> {
    let source = std::path::absolute(source)?;
    let mut files = Files::new();
    let mut total = 0;
    if source.is_dir() {
        walk(&source, "", &mut files, &mut total)?;
        return Ok(files);
    }
    if !source.is_file() {
        bail!("{}: {}", say("Нет файла", "No such file"), source.display());
    }
    let mut r = [0u8; 8];
    getrandom::getrandom(&mut r).map_err(|e| anyhow::anyhow!("random: {e}"))?;
    let temp = std::env::temp_dir().join(format!("tableston-widget-{}", crate::hex(&r)));
    std::fs::create_dir(&temp)?;
    // Windows' own tar reads ZIP and refuses paths that leave the folder
    let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"System32\tar.exe");
    let r = std::process::Command::new(tar)
        .arg("-xf").arg(&source).arg("-C").arg(&temp)
        .creation_flags(NO_WINDOW)
        .output()
        .map_err(anyhow::Error::from)
        .and_then(|out| match out.status.success() {
            true => walk(&temp, "", &mut files, &mut total),
            false => bail!("{}", say("Файл не читается: это не пакет виджета", "Not a widget package")),
        });
    let _ = std::fs::remove_dir_all(&temp);
    r.map(|()| files)
}

fn walk(dir: &Path, prefix: &str, files: &mut Files, total: &mut usize) -> Result<()> {
    for e in std::fs::read_dir(dir)? {
        let e = e?;
        let name = format!("{prefix}{}", e.file_name().to_string_lossy());
        let kind = e.file_type()?; // links are neither and are left out
        if kind.is_dir() {
            walk(&e.path(), &format!("{name}/"), files, total)?;
        } else if kind.is_file() {
            *total += e.metadata()?.len() as usize;
            if *total > MAX {
                bail!("{}", say("Виджет больше 12 МБ", "The widget is larger than 12 MB"));
            }
            files.insert(name, std::fs::read(e.path())?);
        }
    }
    Ok(())
}

// --- One page out of many files ---------------------------------------------------------

struct Widget {
    id: String,
    name: String,
    manifest: Value,
    files: Files,
    wanted: Vec<String>,
    /// one of own.rs
    own: bool,
}

fn rx(s: &str) -> Regex {
    Regex::new(s).expect("constant pattern")
}

pub fn content_type(name: &str) -> &'static str {
    match name.rsplit_once('.').map_or(String::new(), |(_, e)| e.to_lowercase()).as_str() {
        "svg" => "image/svg+xml",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "json" => "application/json",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "webm" => "video/webm",
        "mp4" => "video/mp4",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        "wav" => "audio/wav",
        _ => "application/octet-stream",
    }
}

/// `attribute="value"` pairs of a tag, names in lower case.
fn attributes(tag: &str) -> BTreeMap<String, String> {
    rx(r#"([0-9A-Za-z_-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')"#)
        .captures_iter(tag)
        .map(|c| (c[1].to_lowercase(), unescape(first(&c, &[2, 3]))))
        .collect()
}

fn first<'a>(c: &Captures<'a>, groups: &[usize]) -> &'a str {
    groups.iter().find_map(|g| c.get(*g)).map_or("", |m| m.as_str())
}

fn unescape(s: &str) -> String {
    rx(r"(?i)&(quot|apos|lt|gt|amp|#([0-9]+)|#x([0-9a-f]+));")
        .replace_all(s, |c: &Captures| {
            let code = c.get(2).map(|m| m.as_str().parse().ok()).or_else(|| c.get(3).map(|m| u32::from_str_radix(m.as_str(), 16).ok()));
            match code {
                Some(n) => n.and_then(char::from_u32).unwrap_or('\u{fffd}').to_string(),
                None => match c[1].to_lowercase().as_str() {
                    "quot" => "\"",
                    "apos" => "'",
                    "lt" => "<",
                    "gt" => ">",
                    _ => "&",
                }
                .into(),
            }
        })
        .into_owned()
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let code = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(code.unwrap_or(b[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

impl Widget {
    fn from(source: &Path) -> Result<Self> {
        match crate::own::files(source) {
            Some(files) => Ok(Self { own: true, ..Self::new(files)? }),
            None => Self::new(read(source)?),
        }
    }

    fn version(&self) -> &str {
        self.manifest["version"].as_str().unwrap_or("")
    }

    fn new(files: Files) -> Result<Self> {
        for need in ["manifest.json", "index.html"] {
            if !files.contains_key(need) {
                bail!("{} {need}", say("Это не виджет iCUE: нет файла", "Not an iCUE widget: missing"));
            }
        }
        let manifest: Value = serde_json::from_str(&text(&files["manifest.json"])).context("manifest.json")?;
        let id = manifest["id"].as_str().unwrap_or("").to_string();
        if !rx("^[a-z0-9.-]{1,100}$").is_match(&id) {
            bail!("{}", say("Неверный id виджета", "Bad widget id"));
        }
        let wanted = manifest["required_plugins"].as_array().into_iter().flatten().filter_map(|p| {
            let n = p.as_str()?.split(':').next()?.rsplit('.').next()?.to_lowercase();
            let mut c = n.chars();
            Some(c.next()?.to_uppercase().chain(c).collect())
        });
        Ok(Self {
            wanted: wanted.collect(),
            name: manifest["name"].as_str().unwrap_or(&id).to_string(),
            id,
            manifest,
            files,
            own: false,
        })
    }

    fn text(&self, name: &str) -> String {
        text(&self.files[name])
    }

    fn find(&self, path: &str, from: &str) -> Option<String> {
        if rx(r"(?i)^([a-z][\w+.-]*:|//|#)").is_match(path) {
            return None;
        }
        let path = percent_decode(path.split(['?', '#']).next().unwrap_or(""));
        let mut parts: Vec<&str> = Vec::new();
        let folder = if path.starts_with('/') { "" } else { from };
        for p in folder.split('/').chain(path.split('/')) {
            match p {
                "" | "." => {}
                ".." => {
                    parts.pop()?;
                }
                p => parts.push(p),
            }
        }
        Some(parts.join("/")).filter(|k| self.files.contains_key(k))
    }

    fn data_url(&self, name: &str) -> String {
        format!("data:{};base64,{}", content_type(name), crate::host::base64(&self.files[name]))
    }

    fn css(&self, name: &str, depth: u8) -> String {
        let from = name.rsplit_once('/').map_or("", |(d, _)| d);
        let t = self.text(name);
        let t = rx(r#"url\(\s*(?:"([^"')]+)"|'([^"')]+)'|([^"')]+))\s*\)"#).replace_all(&t, |c: &Captures| {
            self.find(first(c, &[1, 2, 3]).trim(), from).map_or_else(|| c[0].to_string(), |k| format!("url(\"{}\")", self.data_url(&k)))
        });
        rx(r#"@import\s+(?:url\()?["']?([^"')]+)["']?\)?\s*;"#)
            .replace_all(&t, |c: &Captures| match self.find(&c[1], from) {
                Some(k) if depth < 8 => self.css(&k, depth + 1),
                _ => c[0].to_string(),
            })
            .into_owned()
    }

    fn properties(&self, html: &str) -> Vec<Value> {
        rx(r#"(?i)<meta\b(?:[^>"']|"[^"]*"|'[^']*')*>"#)
            .find_iter(html)
            .map(|m| attributes(m.as_str()))
            .filter(|a| a.get("name").is_some_and(|n| n == "x-icue-property") && a.get("content").is_some_and(|c| rx("^[A-Za-z_][0-9A-Za-z_]*$").is_match(c)))
            .map(|a| {
                let mut p = Map::new();
                for (to, from) in [("name", "content"), ("type", "data-type"), ("label", "data-label"), ("default", "data-default"), ("values", "data-values"), ("min", "data-min"), ("max", "data-max"), ("step", "data-step"), ("filters", "data-filters")] {
                    if let Some(v) = a.get(from) {
                        p.insert(to.into(), v.as_str().into());
                    }
                }
                Value::Object(p)
            })
            .collect()
    }

    /// Modules listed in the manifest are visible to the settings expressions under their file
    /// name (modules/Timezones.mjs -> Timezones.something()). They become plain functions here.
    fn modules(&self) -> Vec<Value> {
        let mut out = Vec::new();
        for file in self.manifest["modules"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            let Some(key) = self.find(file, "") else { continue };
            let code = self.text(&key);
            if rx(r"(?m)^\s*import\b").is_match(&code) {
                continue; // modules that load others are not supported
            }
            let names = std::cell::RefCell::new(Vec::<(String, String)>::new());
            let add = |outside: &str, inside: &str| {
                let mut n = names.borrow_mut();
                match n.iter_mut().find(|(o, _)| o == outside) {
                    Some(e) => e.1 = inside.into(),
                    None => n.push((outside.into(), inside.into())),
                }
            };
            let code = rx(r"(?m)^(\s*)export\s+default\s+").replace_all(&code, |c: &Captures| {
                add("default", "__default");
                format!("{}const __default = ", &c[1])
            });
            let code = rx(r"(?m)^(\s*)export\s+((?:async\s+)?function\*?|class|const|let|var)\s+([0-9A-Za-z_$]+)").replace_all(&code, |c: &Captures| {
                add(&c[3], &c[3]);
                format!("{}{} {}", &c[1], &c[2], &c[3])
            });
            let code = rx(r"(?m)^\s*export\s*\{([^}]*)\}\s*;?").replace_all(&code, |c: &Captures| {
                for part in c[1].split(',').map(str::trim).filter(|p| !p.is_empty()) {
                    let words: Vec<&str> = part.split_whitespace().collect();
                    match words[..] {
                        [a, "as", b] => add(b, a),
                        _ => add(part, part),
                    }
                }
                String::new()
            });
            let list: Vec<String> = names.borrow().iter().map(|(o, i)| format!("{}: {i}", Value::from(o.as_str()))).collect();
            let name = key.rsplit('/').next().unwrap_or(&key);
            let name = name.rsplit_once('.').map_or(name, |(n, _)| n);
            out.push(json!({ "name": name, "code": format!("{code}\nreturn {{ {} }};", list.join(", ")) }));
        }
        out
    }

    fn page(&self, key: Option<&str>, set: &Map<String, Value>, state: &Value, language: &str) -> String {
        let html = self.text("index.html");
        let properties = self.properties(&html);

        // The rules some authors give their page know nothing of our service and of scripts that
        // stand inside of the page. The frame without an origin and the permissions stay.
        let html = rx(r#"(?i)<meta\b(?:[^>"']|"[^"]*"|'[^']*')*>"#).replace_all(&html, |c: &Captures| {
            let ours = !attributes(&c[0]).get("http-equiv").is_some_and(|h| h.eq_ignore_ascii_case("content-security-policy"));
            if ours { c[0].to_string() } else { String::new() }
        });
        let html = rx(r#"(?i)<link\b(?:[^>"']|"[^"]*"|'[^']*')*>"#).replace_all(&html, |c: &Captures| {
            let a = attributes(&c[0]);
            let rel = a.get("rel").map(|r| r.to_lowercase()).unwrap_or_default();
            if !rel.contains("stylesheet") {
                return if rel.contains("icon") { String::new() } else { c[0].to_string() };
            }
            match a.get("href").and_then(|h| self.find(h, "")) {
                Some(k) => format!("<style>{}</style>", rx("(?i)</style").replace_all(&self.css(&k, 0), r"<\/style")),
                None => c[0].to_string(),
            }
        });
        // scripts that wait for the whole page: inside of it nothing waits, so they go to its end
        let waiting = std::cell::RefCell::new(String::new());
        let html = rx(r#"(?is)<script\b((?:[^>"']|"[^"]*"|'[^']*')*)>(.*?)</script>"#).replace_all(&html, |c: &Captures| {
            let a = attributes(&c[1]);
            match a.get("src").and_then(|s| self.find(s, "")) {
                Some(k) => {
                    let module = a.get("type").is_some_and(|t| t == "module");
                    if module && rx(r"\bimport\b").is_match(&self.text(&k)) {
                        return start_module(&k);
                    }
                    let kind = if module { " type=\"module\"" } else { "" };
                    let script = format!("<script{kind}>{}</script>", harmless(&self.text(&k)));
                    let words = rx(r#"=\s*(?:"[^"]*"|'[^']*')"#).replace_all(&c[1], " ").to_ascii_lowercase();
                    if module || !words.split_whitespace().any(|w| w == "defer") {
                        return script;
                    }
                    *waiting.borrow_mut() += &script;
                    String::new()
                }
                None => c[0].to_string(),
            }
        });
        let end = html.to_ascii_lowercase().rfind("</body>").unwrap_or(html.len());
        let html = format!("{}{}{}", &html[..end], waiting.borrow(), &html[end..]);
        // pictures and media written directly in the markup, outside of scripts and styles
        let link = rx(r#"(?i)\b(src|href|poster)\s*=\s*(?:"([^"']+)"|'([^"']+)')"#);
        let markup = |part: &str| {
            link.replace_all(part, |c: &Captures| {
                self.find(first(c, &[2, 3]), "").map_or_else(|| c[0].to_string(), |k| format!("{}=\"{}\"", &c[1], self.data_url(&k)))
            })
            .into_owned()
        };
        let mut joined = String::with_capacity(html.len());
        let mut at = 0;
        for m in rx(r"(?is)<script\b.*?</script>|<style\b.*?</style>").find_iter(&html) {
            joined += &markup(&html[at..m.start()]);
            joined += m.as_str();
            at = m.end();
        }
        joined += &markup(&html[at..]);
        // fonts that are built into iCUE itself: take the nearest one of the tablet
        let html = rx(r#"url\(\s*["']?qrc:/fonts/([\w-]+)\.\w+["']?\s*\)(\s*format\([^)]*\))?"#).replace_all(&joined, |c: &Captures| {
            if c[1].to_lowercase().contains("bold") {
                r#"local("Open Sans Bold"), local("Roboto Bold"), local("Roboto-Bold")"#
            } else {
                r#"local("Open Sans"), local("Roboto"), local("Roboto-Regular")"#
            }
        });

        let files: Map<String, Value> = self.files.iter()
            .filter(|(k, _)| !matches!(k.as_str(), "index.html" | "manifest.json"))
            .map(|(k, b)| (k.clone(), json!({ "type": content_type(k), "data": crate::host::base64(b) })))
            .collect();
        let translations = self.files.get("translation.json").and_then(|b| serde_json::from_str::<Value>(&text(b)).ok()).unwrap_or(json!({}));
        let mut w = json!({
            "uniqueId": format!("tableston-{}", self.id), "name": self.name, "language": language, "properties": properties, "settings": set,
            "translations": translations, "modules": self.modules(), "groups": self.groups(&self.text("index.html")), "files": files, "plugins": self.wanted,
            "state": { "pc": state["pc"], "media": state["media"] }, "format": FORMAT,
            "wants": { "files": !self.paths().is_empty(), "near": !self.near().places().is_empty() },
        });
        if let Some(k) = key {
            w["key"] = k.into();
        }
        if self.own {
            w["own"] = self.version().into();
        }
        if let Some(player) = crate::builder::made(&self.id, &self.files) {
            w["built"] = player.into();
        }
        let data = script_json(&w);
        let script = format!("<script>{}</script>", harmless(RUNTIME).replacen("(__WIDGET__)", &format!("({data})"), 1));
        match rx("(?i)<head[^>]*>").find(&html) {
            Some(m) => format!("{}{script}{}", &html[..m.end()], &html[m.end()..]),
            None => script + &html,
        }
    }

    // --- Plugins and permissions ------------------------------------------------------------

    fn permissions(&self) -> impl Iterator<Item = &Value> {
        self.manifest["permissions"].as_array().into_iter().flatten()
    }

    /// Widgets made before iCUE 5.47 name no permissions: they could do everything.
    fn is_silent(&self) -> bool {
        self.manifest["permissions"].is_null()
    }

    /// Files the widget wants to read
    fn paths(&self) -> Vec<Value> {
        if self.is_silent() {
            // a file it reads stands in its settings
            let html = self.text("index.html");
            let file = rx(r#"^['"]?([A-Za-z]:[\\/][^'"*?<>|]+\.\w{1,5})['"]?$"#);
            return self.properties(&html).iter()
                .filter_map(|p| Some(json!({ "type": "file", "path": file.captures(p["default"].as_str()?)?[1].replace("\\\\", "/") })))
                .collect();
        }
        let named = |p: &&Value| matches!(p["type"].as_str(), Some("file" | "folder")) && p["path"].is_string();
        self.permissions().filter(named).map(|p| json!({ "type": p["type"], "path": p["path"] })).collect()
    }

    fn domains(&self) -> impl Iterator<Item = &str> {
        self.permissions().filter(|p| p["type"] == "url").filter_map(|p| p["domain"].as_str())
    }

    /// Domains the widget wants to read (web.rs)
    fn sites(&self) -> Vec<&str> {
        if self.is_silent() { vec!["any"] } else { self.domains().filter(|d| here(d).is_none()).collect() }
    }

    /// Programs on this PC and devices at home (near.rs), from the manifest, the code and the settings.
    fn near(&self) -> Near {
        let mut out = Near::default();
        let mut found = |host: &str, port: Option<u16>| match here(host) {
            Some("pc") => {
                out.pc = true;
                out.ports.extend(port);
            }
            Some(_) => out.home = true,
            None => {}
        };
        for p in self.permissions().filter(|p| p["type"] == "url") {
            found(p["domain"].as_str().unwrap_or(""), p["port"].as_u64().and_then(|n| n.try_into().ok()));
        }
        // a widget that names its permissions, but none of these, would not get there in iCUE either
        if !self.is_silent() && !self.domains().any(|d| d == "any" || here(d).is_some()) {
            return out;
        }
        let link = rx(r"(?i)\b(?:http|ws)://(localhost|\[::1\]|(?:\d{1,3}\.){3}\d{1,3}|(?:192\.168|10)\.)(?::(\d{2,5}))?");
        for (name, bytes) in &self.files {
            if name == "index.html" || name.ends_with(".js") || name.ends_with(".mjs") {
                for c in link.captures_iter(&text(bytes)) {
                    found(&c[1], c.get(2).and_then(|m| m.as_str().parse().ok()));
                }
            }
        }
        let settings = self.properties(&self.text("index.html"));
        let default = |p: &Value| p["default"].as_str().unwrap_or("").trim_matches(['\'', '"', ' ']).to_string();
        for p in &settings {
            found(&default(p), None);
        }
        if out.pc {
            let port = |p: &Value| p["name"].as_str()?.to_ascii_lowercase().ends_with("port").then(|| default(p).parse::<u16>().ok())?;
            out.ports.extend(settings.iter().filter_map(port));
        }
        out
    }

    /// The author's order of the settings: [{ title, info, properties }]
    fn groups(&self, html: &str) -> Value {
        rx(r#"(?is)<script\b[^>]*\bid\s*=\s*["']x-icue-groups["'][^>]*>(.*?)</script"#)
            .captures(html)
            .and_then(|c| serde_json::from_str::<Value>(&c[1]).ok())
            .filter(Value::is_array)
            .unwrap_or_else(|| json!([]))
    }

    /// Entry in widgets.json, which the bridge checks. A widget keeps its key when installed again.
    fn grant(&self, file: &Path, access: Access) -> Result<String> {
        let mut all: Map<String, Value> = match std::fs::read_to_string(file) {
            Ok(t) => serde_json::from_str(t.trim_start_matches('\u{feff}')).with_context(|| file.display().to_string())?,
            Err(_) => Map::new(),
        };
        let key = match all.iter().find(|(_, w)| w["id"] == self.id.as_str()) {
            Some((k, _)) => k.clone(),
            None => {
                let mut k = [0u8; 32];
                getrandom::getrandom(&mut k).map_err(|e| anyhow::anyhow!("random: {e}"))?;
                crate::hex(&k)
            }
        };
        let plugins: Vec<&String> = self.wanted.iter().filter(|n| KNOWN.contains(&n.as_str()) || self.own && *n == PRIVATE).collect();
        all.insert(key.clone(), json!({
            "id": self.id, "plugins": plugins, "sites": self.sites(),
            "files": if access.files { self.paths() } else { Vec::new() },
            "near": if access.near { self.near().places() } else { Vec::new() },
        }));
        std::fs::write(file, serde_json::to_string_pretty(&all)?)?;
        Ok(key)
    }

    /// For the question before the installation; "files:" marks what --allow-files would grant,
    /// "near:" the same for --allow-near. `look`: is the program it needs running?
    fn about(&self, look: bool) -> String {
        let m = |k: &str| self.manifest[k].as_str().unwrap_or("?");
        let mut out = vec![format!("{} {}", self.name, m("version")), format!("{}: {}", say("Автор", "Author"), m("author"))];
        for n in &self.wanted {
            if PARTLY.contains(&n.as_str()) {
                out.push(format!("{n}: {}", say("нет связи, виджет покажет, что оно недоступно", "no connection, the widget will say so")));
            } else if self.own && n == PRIVATE {
                out.push(say("Discord: голос, чат и звуки", "Discord: voice, chat and sounds").into());
            } else if !KNOWN.contains(&n.as_str()) {
                out.push(format!("{n}: {}", say("не поддерживается", "not supported")));
            }
        }
        let near = self.near();
        if near.pc {
            let ports: Vec<String> = near.ports.iter().map(|p| match look {
                true if crate::near::alive(*p) => format!("{p} ({})", say("отвечает", "answers")),
                true => format!("{p} ({})", say("сейчас не отвечает", "does not answer now")),
                false => p.to_string(),
            }).collect();
            let ports = if ports.is_empty() { String::new() } else { format!(", {} {}", say("порт", "port"), ports.join(", ")) };
            out.push(format!("near: {}{ports}", say("Работает с другой программой на этом ПК", "Works with another program on this PC")));
        }
        if near.home {
            out.push(format!("near: {}", say("Подключается к устройству в домашней сети", "Connects to a device in the home network")));
        }
        for p in self.paths().iter().filter(|_| self.is_silent()) {
            out.push(format!("files: {}: {}", say("Хочет читать", "Wants to read"), p["path"].as_str().unwrap_or("")));
        }
        if self.is_silent() {
            out.push(say("Разрешений не называет: может читать любые сайты", "Names no permissions: may read any site").into());
        }
        for p in self.permissions() {
            match (p["type"].as_str(), p["path"].as_str(), p["domain"].as_str()) {
                (Some("file" | "folder"), Some(path), _) => out.push(format!("files: {}: {path}", say("Хочет читать", "Wants to read"))),
                (Some("url"), _, Some("any")) => out.push(say("Сеть: любые сайты", "Network: any site").into()),
                (Some("url"), _, Some(d)) if here(d).is_some() => {}
                (Some("url"), _, Some(d)) => out.push(format!("{}: {d}", say("Сеть", "Network"))),
                (Some(t), ..) => {
                    let t = match t {
                        "speaker" => say("звук", "sound"),
                        "microphone" => say("микрофон", "microphone"),
                        "camera" => say("камера", "camera"),
                        t => t,
                    };
                    out.push(format!("{}: {t}", say("Просит", "Asks for")));
                }
                _ => {}
            }
        }
        out.join("\n")
    }
}

/// "pc" or "home" for a host that is not in the internet
fn here(host: &str) -> Option<&'static str> {
    let host = host.trim_matches(['[', ']']);
    if host.eq_ignore_ascii_case("localhost") {
        return Some("pc");
    }
    if host == "192.168." || host == "10." {
        return Some("home"); // the beginning of an address that the script completes
    }
    crate::near::place(host.parse().ok()?)
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).trim_start_matches('\u{feff}').to_string()
}

/// A module that imports others: runtime.js gives them addresses, and written like this the page
/// treats it as if it had stood here from the beginning.
fn start_module(key: &str) -> String {
    let key = script_json(&key.into());
    format!(r#"<script>document.write('<script type="module" src="' + __tablestonModule({key}) + '"><\/script>')</script>"#)
}

fn harmless(script: &str) -> String {
    rx("(?i)</script").replace_all(script, r"<\/script").into_owned()
}

/// Current sensor list and song, so that the widget has something to start with.
fn state() -> Option<Value> {
    let mut s = std::net::TcpStream::connect_timeout(&PANEL.parse().ok()?, Duration::from_secs(1)).ok()?;
    s.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    write!(s, "GET /api/state HTTP/1.0\r\nHost: {PANEL}\r\n\r\n").ok()?;
    let mut all = Vec::new();
    s.read_to_end(&mut all).ok()?;
    let at = all.windows(4).position(|w| w == b"\r\n\r\n")? + 4;
    serde_json::from_slice(&all[at..]).ok()
}

pub fn page_id(id: &str) -> String {
    format!("icue-{}", rx("[^a-z0-9]+").replace_all(id, "-").chars().take(40).collect::<String>())
}

fn add_page(cfg: &mut Value, id: &str, name: &str, html: String) -> Result<()> {
    let keys = cfg["shortcuts"].as_array_mut().context("config.json: shortcuts")?;
    for (id, label, icon, key) in [
        ("icue-playpause", say("Пауза", "Pause"), "⏯️", "playpause"),
        ("icue-next", say("Дальше", "Next"), "⏭️", "next"),
        ("icue-prev", say("Назад", "Previous"), "⏮️", "prev"),
    ] {
        if !keys.iter().any(|k| k["id"] == id) {
            keys.push(json!({ "id": id, "label": label, "icon": icon, "cmd": "builtin:keys", "args": key, "toggle": false, "subPageHold": false }));
        }
    }
    let page = page_id(id);
    // installed again: it stays where the user has put it
    if let Some((p, w)) = find_in(cfg, &page) {
        let o = &mut cfg["pages"][p]["widgets"][w]["options"];
        o["html"] = html.into();
        o["swipe"] = true.into();
        return Ok(());
    }
    cfg["pages"].as_array_mut().context("config.json: pages")?.push(own_page(&page, name, html.into()));
    Ok(())
}

fn own_page(id: &str, name: &str, html: Value) -> Value {
    json!({
        "id": id, "title": name.chars().take(30).collect::<String>(), "icon": "🧩", "enabled": true, "upright": true,
        "widgets": [{ "id": "widget", "type": "html", "x": 0, "y": 0, "w": 12, "h": 6, "upright": { "x": 0, "y": 0, "w": 6, "h": 12 }, "options": { "html": html, "swipe": true } }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Widget {
        let mut f = Files::new();
        let mut put = |n: &str, t: &str| f.insert(n.into(), t.as_bytes().to_vec());
        put("manifest.json", r#"{"id":"a.b","name":"N","version":"1","author":"A","modules":["modules/Names.mjs"],
            "required_plugins":["widgetbuilder.linkprovider:Url:1.0","widgetbuilder.streamdeck:StreamDeck:1.2","x.other:Y:1"],
            "permissions":[{"type":"file","path":"<Temp>/x"},{"type":"url","domain":"any"}]}"#);
        put("index.html", r#"<!DOCTYPE html><HTML><head><link rel="stylesheet" href="css/a.css"><link rel="icon" href="i.svg">
            <meta name="x-icue-property" content="color" data-type="color" data-default="&#39;#fff&#39;"><script id="x-icue-groups" type="application/json">[{"title":"tr('A')","properties":["color"]}]</script></head>
            <body><img src='img/p.png'><script>x.src = "img/p.png"</script><script src="js/a.js"></script><a href="https://a.b/">a</a></body>"#);
        put("css/a.css", "@import 'b.css'; a { background: url(../img/p.png) } b { src: url(\"qrc:/fonts/OpenSans-Bold.ttf\") }");
        put("css/b.css", "i { color: red }");
        put("js/a.js", "let s = '</script>';");
        put("modules/Names.mjs", "const LIST = ['one'];\nexport function first() { return LIST[0]; }\nexport { LIST as names };\n");
        put("img/p.png", "png");
        Widget::new(f).unwrap()
    }

    #[test]
    fn everything_is_in_one_page() {
        let html = sample().page(None, &Map::new(), &Value::Null, "ru");
        let png = "data:image/png;base64,cG5n";
        assert!(html.contains("i { color: red }"));
        assert!(html.contains(&format!("url(\"{png}\")")));
        assert!(html.contains(&format!("<img src=\"{png}\">")));
        assert!(html.contains(r#"x.src = "img/p.png""#), "scripts stay as they are");
        assert!(html.contains(r"let s = '<\/script>';"));
        assert!(html.contains(r#"local("Open Sans Bold")"#));
        assert!(html.contains(r#"<a href="https://a.b/">"#));
        assert!(!html.contains(r#"rel="icon""#) && !html.contains("(__WIDGET__)"));
        assert!(html.find("<head><script>").is_some(), "runtime comes first");
        assert!(html.contains(r##""default":"'#fff'""##));
    }

    #[test]
    fn modules_become_functions() {
        let m = sample().modules();
        assert_eq!(m[0]["name"], "Names");
        assert_eq!(m[0]["code"], "const LIST = ['one'];\nfunction first() { return LIST[0]; }\n\n\nreturn { \"first\": first, \"names\": LIST };");
    }

    #[test]
    fn access_is_only_what_was_allowed() {
        let file = std::env::temp_dir().join(format!("tableston-widgets-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&file);
        let w = sample();
        let key = w.grant(&file, Access::default()).unwrap();
        let entry = |k: &str| serde_json::from_str::<Value>(&std::fs::read_to_string(&file).unwrap()).unwrap()[k].clone();
        assert_eq!(entry(&key), json!({ "id": "a.b", "plugins": ["Linkprovider"], "files": [], "sites": ["any"], "near": [] }));
        assert_eq!(w.grant(&file, Access { files: true, near: true }).unwrap(), key, "the key stays");
        assert_eq!(entry(&key)["files"], json!([{ "type": "file", "path": "<Temp>/x" }]));
        std::fs::remove_file(&file).unwrap();
        assert!(w.about(false).lines().any(|l| l.starts_with("files: ") && l.ends_with("<Temp>/x")));
    }

    #[test]
    fn deferred_scripts_wait_and_rules_of_the_author_go() {
        let mut w = sample();
        w.files.insert("js/defer.js".into(), b"last()".to_vec());
        w.files.insert("index.html".into(), br#"<head><meta http-equiv="Content-Security-Policy" content="script-src 'self'"><meta charset="utf-8"><script defer="defer" src="js/a.js"></script><script src="js/defer.js"></script></head><body><b></b></body>"#.to_vec());
        let h = w.page(None, &Map::new(), &Value::Null, "ru");
        assert!(!h.contains("Content-Security-Policy") && h.contains(r#"<meta charset="utf-8">"#));
        assert!(h.contains("<script>last()</script></head>") && h.ends_with(r"<b></b><script>let s = '<\/script>';</script></body>"));
    }

    #[test]
    fn our_own_widgets_are_complete() {
        for n in crate::own::names() {
            let w = Widget::from(Path::new(&format!("tableston:{n}"))).unwrap();
            let html = w.text("index.html");
            assert!(!w.is_silent() && w.id.starts_with("com.tableston."));
            for c in rx(r#"(?:src|href)="([^"]+)""#).captures_iter(&html) {
                assert!(w.files.contains_key(&c[1]), "{n}: {} is not compiled in", &c[1]);
            }
            assert_eq!(data_of(&w.page(Some("k"), &Map::new(), &Value::Null, "ru")).unwrap().1["own"], w.version());
            // what every setting is called, in both languages
            let t: Value = serde_json::from_str(&w.text("translation.json")).unwrap();
            for c in rx(r"tr\('([^']+)'\)").captures_iter(&html) {
                assert!(["en", "ru"].iter().all(|l| t[l]["translation"][&c[1]].is_string()), "{n}: {}", &c[1]);
            }
        }
        // somebody else's widget does not get what is only for ours
        let mut w = Widget::new(crate::own::files(Path::new("tableston:discord")).unwrap()).unwrap();
        let file = std::env::temp_dir().join(format!("tableston-own-{}.json", std::process::id()));
        let plugins = |w: &Widget| {
            let _ = std::fs::remove_file(&file);
            let k = w.grant(&file, Access::default()).unwrap();
            serde_json::from_str::<Value>(&std::fs::read_to_string(&file).unwrap()).unwrap()[&k]["plugins"].clone()
        };
        assert_eq!(plugins(&w), json!([]));
        w.own = true;
        assert_eq!(plugins(&w), json!([PRIVATE]));
        std::fs::remove_file(&file).unwrap();
    }

    #[test]
    fn programs_and_devices_are_found() {
        let near = |manifest: &str, html: &str| {
            let mut w = sample();
            w.manifest = serde_json::from_str(manifest).unwrap();
            w.files.insert("index.html".into(), html.as_bytes().to_vec());
            let n = w.near();
            (n.places().join("+"), n.ports.into_iter().collect::<Vec<_>>(), w.sites().join("+"))
        };
        let host = r#"<meta name="x-icue-property" content="appHost" data-default="'localhost'"><meta name="x-icue-property" content="appPort" data-default="'59129'">"#;
        assert_eq!(near("{}", host), ("pc".into(), vec![59129], "any".into()));
        assert_eq!(near(r#"{"permissions":[{"type":"url","domain":"127.0.0.1","port":43830},{"type":"url","domain":"a.b"}]}"#, ""), ("pc".into(), vec![43830], "a.b".into()));
        assert_eq!(near(r#"{"permissions":[{"type":"url","domain":"any"}]}"#, "<script>u = 'ws://192.168.' + x</script>"), ("home".into(), vec![], "any".into()));
        assert_eq!(near(r#"{"permissions":[{"type":"url","domain":"a.b"}]}"#, "<script>u = 'http://localhost:1234'</script>"), (String::new(), vec![], "a.b".into()));
        assert_eq!(near("{}", "<script>u = 'http://www.w3.org http://1.1.1.1'</script>").0, "");
    }

    #[test]
    fn modules_that_import_others_start_through_the_runtime() {
        let mut w = sample();
        w.files.insert("js/main.mjs".into(), b"import { a } from './b.mjs';".to_vec());
        w.files.insert("index.html".into(), br#"<head></head><script type="module" src="js/main.mjs"></script><script type="module" src="js/a.js"></script>"#.to_vec());
        let h = w.page(None, &Map::new(), &Value::Null, "ru");
        assert!(h.contains(r#"__tablestonModule("js/main.mjs") + '"><\/script>')</script>"#));
        assert!(h.contains(r#"<script type="module">let s"#), "others stay inside of the page");
    }

    #[test]
    fn paths_do_not_leave_the_package() {
        let w = sample();
        assert_eq!(w.find("../manifest.json", ""), None);
        assert_eq!(w.find("../img/p.png?x#y", "css").as_deref(), Some("img/p.png"));
        assert_eq!(w.find("/img/p.png", "css").as_deref(), Some("img/p.png"));
        assert_eq!(w.find("https://a/img/p.png", ""), None);
    }

    #[test]
    fn a_setting_changes_in_the_finished_page() {
        let w = sample();
        let mut c = json!({ "shortcuts": [], "pages": [] });
        add_page(&mut c, "a.b", "N", w.page(Some("k"), &Map::new(), &Value::Null, "ru")).unwrap();
        let page = &mut c["pages"][0]["widgets"][0]["options"]["html"];
        let before = page.as_str().unwrap().to_string();
        set_in(page, "color", &json!("</script><b>")).unwrap();
        let after = page.as_str().unwrap().to_string();
        let (place, d) = data_of(&after).unwrap();
        assert_eq!(d["settings"], json!({ "color": "</script><b>" }));
        assert_eq!(d["groups"], json!([{ "title": "tr('A')", "properties": ["color"] }]));
        assert!(!after[place.clone()].contains("</script"), "cannot leave the script");
        let (old, was) = data_of(&before).unwrap();
        assert_eq!((&before[..old.start], &before[old.end..], &was["files"]), (&after[..place.start], &after[place.end..], &d["files"]));
        assert!(set_in(page, "other", &json!(1)).is_err());
        assert!(set_in(page, "color", &json!({ "a": 1 })).is_err());
    }

    #[test]
    fn pages_of_other_versions_are_known() {
        let html = sample().page(Some("k"), &Map::new(), &Value::Null, "ru");
        let d = data_of(&html).unwrap().1;
        assert!(!is_old(&html, &d) && !is_old(&html.replace('\n', "\r\n"), &d));
        assert!(is_old(&html.replacen("__tablestonModule", "x", 1), &d), "another runtime");
        assert!(is_old(&html, &json!({ "format": 0 })));
        assert!(!is_old(&html, &json!({})), "0.12.0 did not write it");
    }

    #[test]
    fn a_widget_moves_between_pages_and_blocks() {
        let start = json!({ "shortcuts": [], "pages": [{ "id": "home", "title": "Home", "widgets": [{ "id": "clock", "type": "clock", "x": 0, "y": 0, "w": 12, "h": 6 }] }] });
        let mut c = start.clone();
        let html = |colour: &str| sample().page(Some("k"), &Map::from_iter([("color".to_string(), json!(colour))]), &Value::Null, "ru");
        add_page(&mut c, "a.b", "Name", html("#111")).unwrap();
        let go = |c: &mut Value, to: Option<&str>, beside: Option<&str>| { let at = find_in(c, "icue-a-b").unwrap(); place_in(c, "icue-a-b", at, to, beside) };
        let before = c.clone();
        assert!(go(&mut c, Some("home"), None).is_err(), "no room");
        assert!(go(&mut c, Some("icue-a-b"), None).is_err() && go(&mut c, Some("nowhere"), None).is_err());
        assert_eq!(c, before, "a refusal changes nothing");
        go(&mut c, Some("home"), Some("clock")).unwrap();
        assert_eq!((c["pages"].as_array().unwrap().len(), find_in(&c, "icue-a-b")), (1, Some((0, 1))));
        assert_eq!(c["pages"][0]["widgets"][0]["w"], 6);
        // an update finds it there
        add_page(&mut c, "a.b", "Name", html("#222")).unwrap();
        assert_eq!(c["pages"].as_array().unwrap().len(), 1);
        assert_eq!(data_of(html_at(&mut c, (0, 1)).unwrap().as_str().unwrap()).unwrap().1["settings"]["color"], "#222");
        go(&mut c, None, None).unwrap();
        assert_eq!((&c["pages"][0], &c["pages"][1]["title"], &c["pages"][1]["id"]), (&start["pages"][0], &json!("N"), &json!("icue-a-b")));
    }

    #[test]
    fn installing_again_replaces_the_page() {
        let mut c = json!({ "shortcuts": [], "pages": [{ "id": "home", "widgets": [] }] });
        add_page(&mut c, "a.b", "N", "1".into()).unwrap();
        add_page(&mut c, "a.b", "N", "2".into()).unwrap();
        assert_eq!((c["pages"].as_array().unwrap().len(), c["shortcuts"].as_array().unwrap().len()), (2, 3));
        assert_eq!(c["pages"][1]["id"], "icue-a-b");
        assert_eq!(c["pages"][1]["widgets"][0]["options"], json!({ "html": "2", "swipe": true }));
    }
}
