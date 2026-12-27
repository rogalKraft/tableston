//! The builder of widgets (ui/src/builder.tsx): makes an ordinary iCUE widget out of a design.
//!
//! The package holds the player (widgets/builder, compiled in) and the design as JSON in
//! index.html, so the package itself is what gets opened again for changes:
//!   { "id", "name", "version", "look": "cards|one|clear",
//!     "parts": [{ "id", "type", "x", "y", "w", "h" on a grid of 12 x 6, … }] }
//! Between the window and here pictures travel inside of the design (data: addresses), in the
//! package they are files of their own.
use crate::widget::{content_type, say, Files};
use crate::NO_WINDOW;
use anyhow::{bail, Context, Result};
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

const PAGE: &str = include_str!("../../widgets/builder/index.html");
const SCRIPT: &str = "scripts/app.js";
const STYLE: &str = "styles/style.css";
const PLAYER: &[(&str, &[u8])] = &[
    (SCRIPT, include_bytes!("../../widgets/builder/scripts/app.js")),
    (STYLE, include_bytes!("../../widgets/builder/styles/style.css")),
    ("resources/icon.svg", include_bytes!("../../widgets/builder/resources/icon.svg")),
];
const HOME: &str = "com.tableston.my.";
const MAX_PICTURES: usize = 8 << 20;
const TYPES: &[&str] = &["text", "clock", "sensor", "media", "button", "weather", "image", "timer"];
/// What a part may hold beside its place; `picture` is looked at separately.
const FIELDS: &[&str] = &[
    "text", "size", "align", "seconds", "date", "h12", "sensor", "view", "max", "label", "colour", "cover", "keys", "icon", "does", "to", "range", "fit",
    "minutes",
];

/// Which player a package has: installed widgets with another one are made anew (widget::renew).
pub fn player(script: &[u8], style: &[u8]) -> String {
    // the same whether git has turned the line ends or not
    let plain = |b: &[u8]| b.iter().copied().filter(|c| *c != b'\r').collect::<Vec<u8>>();
    crate::hex(&Sha256::new().chain_update(plain(script)).chain_update(plain(style)).finalize()[..8])
}

pub fn current_player() -> String {
    player(PLAYER[0].1, PLAYER[1].1)
}

/// The player of this package, if it was made here.
pub fn made(id: &str, files: &Files) -> Option<String> {
    (is_ours(id) && design_in(files).is_some()).then(|| player(files.get(SCRIPT).map_or(&[], Vec::as_slice), files.get(STYLE).map_or(&[], Vec::as_slice)))
}

fn is_ours(id: &str) -> bool {
    id.strip_prefix(HOME).is_some_and(|r| r.len() == 8 && r.bytes().all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f')))
}

fn random() -> Result<String> {
    let mut k = [0u8; 4];
    getrandom::getrandom(&mut k).map_err(|e| anyhow::anyhow!("random: {e}"))?;
    Ok(crate::hex(&k))
}

/// The files of the package and the id of the widget. Only what is known gets in.
fn build(design: &Value) -> Result<(Files, String)> {
    let id = match design["id"].as_str().filter(|i| is_ours(i)) {
        Some(i) => i.to_string(),
        None => format!("{HOME}{}", random()?),
    };
    let name: String = design["name"].as_str().unwrap_or("").chars().filter(|c| !c.is_control()).take(30).collect();
    let name = if name.trim().is_empty() { say("Мой виджет", "My widget") } else { name.trim() };
    let version = design["version"].as_u64().unwrap_or(0).min(1 << 30) + 1;
    let look = design["look"].as_str().filter(|l| ["cards", "one", "clear"].contains(l)).unwrap_or("cards");
    let given = design["parts"].as_array().filter(|p| !p.is_empty() && p.len() <= 72).context(say("Добавьте хотя бы один элемент", "Add at least one element"))?;

    let mut files: Files = PLAYER.iter().map(|(n, b)| (n.to_string(), b.to_vec())).collect();
    let (mut parts, mut size) = (Vec::new(), 0);
    for (i, p) in given.iter().enumerate() {
        let kind = p["type"].as_str().filter(|t| TYPES.contains(t)).context("unknown element")?;
        let n = |k: &str| p[k].as_u64().with_context(|| format!("element {i}: {k}"));
        let (x, y, w, h) = (n("x")?, n("y")?, n("w")?, n("h")?);
        if w == 0 || h == 0 || x.saturating_add(w) > 12 || y.saturating_add(h) > 6 {
            bail!("element {i} is outside of the grid");
        }
        let part = p["id"].as_str().filter(|s| (1..=12).contains(&s.len()) && s.bytes().all(|c| c.is_ascii_alphanumeric())).map_or_else(|| format!("p{i}"), String::from);
        let mut out = Map::from_iter([("id".to_string(), Value::from(part)), ("type".into(), kind.into()), ("x".into(), x.into()), ("y".into(), y.into()), ("w".into(), w.into()), ("h".into(), h.into())]);
        for k in FIELDS {
            match &p[k] {
                Value::String(s) if s.chars().count() <= 2000 => out.insert(k.to_string(), s.as_str().into()),
                v @ (Value::Bool(_) | Value::Number(_)) => out.insert(k.to_string(), v.clone()),
                Value::Null => None,
                _ => bail!("element {i}: {k}"),
            };
        }
        if let Some((kind, bytes)) = p["picture"].as_str().and_then(picture) {
            size += bytes.len();
            if size > MAX_PICTURES {
                bail!("{}", say("Картинки вместе больше 8 МБ", "The pictures are larger than 8 MB together"));
            }
            let file = format!("resources/picture{i}.{kind}");
            out.insert("picture".into(), file.as_str().into());
            files.insert(file, bytes);
        }
        parts.push(Value::Object(out));
    }

    let has = |t: &str| parts.iter().any(|p| p["type"] == t);
    let mut plugins = Vec::new();
    if has("sensor") {
        plugins.push("widgetbuilder.sensorsdataprovider:Sensors:1.0");
    }
    if has("media") {
        plugins.push("widgetbuilder.mediadataprovider:Media:1.1");
    }
    if parts.iter().any(|p| p["does"] == "link") {
        plugins.push("widgetbuilder.linkprovider:Url:1.0");
    }
    let interactive = has("media") || has("button") || has("timer");
    let manifest = json!({
        "author": "Tableston", "id": id, "name": name, "description": "Made with the widget builder of Tableston.", "version": format!("1.0.{version}"),
        "preview_icon": "resources/icon.svg", "min_framework_version": "1.0.0", "min_app_version": "5.47", "os": [{ "platform": "windows" }],
        "supported_devices": [{ "type": "dashboard_lcd" }], "interactive": interactive, "required_plugins": plugins, "permissions": [],
    });
    files.insert("manifest.json".into(), serde_json::to_vec_pretty(&manifest)?);
    // the title is an expression that iCUE evaluates. The head has to be ASCII and sound XML, so
    // any other name stands in the translations.
    let key = if name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b' ') { name } else { "Name" };
    let names = json!({ "translation": { key: name } });
    files.insert("translation.json".into(), serde_json::to_vec_pretty(&json!({ "en": names, "ru": names }))?);
    let design = json!({ "id": id, "name": name, "version": version, "look": look, "parts": parts });
    let html = PAGE.replacen("tr('Name')", &format!("tr('{key}')"), 1).replacen("__DESIGN__", &ascii(&crate::widget::script_json(&design)), 1);
    files.insert("index.html".into(), html.into_bytes());
    Ok((files, id))
}

/// iCUE is particular about other letters in a page.
fn ascii(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for c in json.chars() {
        if c.is_ascii() {
            out.push(c);
        } else {
            out.extend(c.encode_utf16(&mut [0; 2]).iter().map(|u| format!("\\u{u:04x}")));
        }
    }
    out
}

/// "data:image/png;base64,…" -> ("png", bytes)
fn picture(url: &str) -> Option<(&'static str, Vec<u8>)> {
    let (kind, data) = url.strip_prefix("data:image/")?.split_once(";base64,")?;
    let kind = ["png", "jpeg", "webp", "gif"].into_iter().find(|k| *k == kind)?;
    Some((kind, from_base64(data)?))
}

fn from_base64(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(s.len() / 4 * 3);
    let (mut bits, mut n) = (0u32, 0);
    for c in s.trim_end_matches('=').bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(v);
        n += 6;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
        }
    }
    Some(out)
}

fn design_in(files: &Files) -> Option<Value> {
    let html = String::from_utf8_lossy(files.get("index.html")?).into_owned();
    let start = "<script type=\"application/json\" id=\"design\">";
    let json = html.split_once(start)?.1.split("</script>").next()?;
    serde_json::from_str::<Value>(json).ok().filter(|d| d["parts"].is_array())
}

/// The design with its pictures inside, as the window wants it.
fn read(files: &Files) -> Option<Value> {
    let mut d = design_in(files)?;
    for p in d["parts"].as_array_mut()? {
        if let Some(name) = p["picture"].as_str().map(String::from) {
            p["picture"] = files.get(&name).map_or(Value::Null, |b| format!("data:{};base64,{}", content_type(&name), crate::host::base64(b)).into());
        }
    }
    Some(d)
}

/// The design of an installed widget.
pub fn open(page: &str) -> Result<Value> {
    let file = kept(page)?;
    read(&crate::widget::read(&file)?).context(say("Этот виджет собран не в конструкторе", "This widget was not made with the builder"))
}

/// The package of an installed widget; `page` comes from the window.
fn kept(page: &str) -> Result<PathBuf> {
    if !page.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-') {
        bail!("no such widget");
    }
    Some(crate::widget::package(page)).filter(|f| f.is_file()).context("no such widget")
}

/// Installs the design, new or in place of its older version. Returns its page.
pub fn save(design: &Value) -> Result<String> {
    let (files, _) = build(design)?;
    let file = std::env::temp_dir().join(format!("tableston-{}.icuewidget", random()?));
    let r = pack(&files, &file).and_then(|()| crate::widget::put(&file, crate::widget::Access::default()));
    let _ = std::fs::remove_file(&file);
    let page = r?;
    let name = design["name"].as_str().unwrap_or("").trim();
    if !name.is_empty() {
        crate::widget::rename(&page, name)?;
    }
    Ok(page)
}

/// After an update of Tableston: the same design with the player of today.
pub fn again(page: &str) -> Result<()> {
    save(&open(page)?).map(|_| ())
}

fn pack(files: &Files, to: &Path) -> Result<()> {
    let folder = std::env::temp_dir().join(format!("tableston-build-{}", random()?));
    let work = || -> Result<()> {
        for (name, bytes) in files {
            let f = folder.join(name);
            std::fs::create_dir_all(f.parent().context("path")?)?;
            std::fs::write(f, bytes)?;
        }
        // Windows' own tar writes ZIP when the name says so
        let zip = folder.with_extension("zip");
        let tar = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default()).join(r"System32\tar.exe");
        let out = std::process::Command::new(tar).arg("-a").arg("-cf").arg(&zip).arg("-C").arg(&folder).args(files.keys()).creation_flags(NO_WINDOW).output()?;
        if !out.status.success() {
            bail!("tar: {}", String::from_utf8_lossy(&out.stderr).trim());
        }
        std::fs::copy(&zip, to)?;
        std::fs::remove_file(zip)?;
        Ok(())
    };
    let r = work();
    let _ = std::fs::remove_dir_all(&folder);
    r
}

/// Copies the package to the downloads, to give it to somebody or to iCUE. Never over another file.
pub fn export(page: &str) -> Result<PathBuf> {
    let from = kept(page)?;
    let name = open(page)?["name"].as_str().unwrap_or("").replace(|c: char| c.is_control() || r#"<>:"/\|?*"#.contains(c), " ");
    let name = name.trim().trim_end_matches('.');
    let name = if name.is_empty() { "widget" } else { name };
    let folder = dirs::download_dir().context("no folder for downloads")?;
    let to = (1..100).map(|n| folder.join(if n == 1 { format!("{name}.icuewidget") } else { format!("{name} ({n}).icuewidget") })).find(|f| !f.exists()).context("too many copies")?;
    std::fs::copy(from, &to)?;
    // show it; explorer.exe wants its argument exactly like this
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", to.display())).spawn();
    Ok(to)
}

/// What a button can do: the keys and pages of the panel.
pub fn choices() -> Result<Value> {
    let cfg = crate::widget::panel_config()?;
    let list = |what: &str, title: &str| -> Vec<Value> {
        cfg[what].as_array().into_iter().flatten().filter(|k| k["id"].is_string() && k["id"] != crate::discord::HELPER).map(|k| json!({ "id": k["id"], "title": k[title], "icon": k["icon"] })).collect()
    };
    Ok(json!({ "keys": list("shortcuts", "label"), "pages": list("pages", "title") }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn design() -> Value {
        json!({ "name": "It's <me> & \\you", "look": "one", "evil": 1, "parts": [
            { "id": "a1", "type": "sensor", "x": 0, "y": 0, "w": 6, "h": 3, "sensor": "cpu-load", "view": "ring", "label": "</script><b> ж 🔒", "evil": "x" },
            { "id": "../x", "type": "image", "x": 6, "y": 0, "w": 6, "h": 6, "picture": "data:image/png;base64,cG5nIQ==" },
            { "type": "button", "x": 0, "y": 3, "w": 6, "h": 3, "does": "link", "to": "https://a.b/" }] })
    }

    #[test]
    fn a_design_goes_into_a_package_and_back() {
        let (files, id) = build(&design()).unwrap();
        assert!(is_ours(&id));
        assert_eq!(files["resources/picture1.png"], b"png!");
        let html = String::from_utf8(files["index.html"].clone()).unwrap();
        assert!(html.is_ascii(), "iCUE wants that");
        let names: Value = serde_json::from_slice(&files["translation.json"]).unwrap();
        assert_eq!(names["ru"]["translation"]["Name"], "It's <me> & \\you");
        assert_eq!(html.matches("</script>").count(), 2, "the text of a part cannot end the script");
        let m: Value = serde_json::from_slice(&files["manifest.json"]).unwrap();
        assert_eq!((m["version"].as_str(), m["required_plugins"].as_array().unwrap().len()), (Some("1.0.1"), 2));
        let back = read(&files).unwrap();
        assert_eq!(back["parts"][0]["label"], "</script><b> ж 🔒");
        assert_eq!(back["parts"][1]["picture"], "data:image/png;base64,cG5nIQ==");
        assert_eq!(back["parts"][1]["id"], "p1");
        assert!(back["evil"].is_null() && back["parts"][0]["evil"].is_null());
        // saved again: the same widget, a newer version
        let (files, same) = build(&back).unwrap();
        assert_eq!(same, id);
        assert_eq!(read(&files).unwrap()["version"], 2);
        assert_eq!(made(&id, &files), Some(current_player()));
        assert_eq!(made("com.somebody.else", &files), None);
    }

    #[test]
    fn only_sound_designs() {
        for parts in [json!([]), json!([{ "type": "script", "x": 0, "y": 0, "w": 1, "h": 1 }]), json!([{ "type": "text", "x": 11, "y": 0, "w": 2, "h": 1 }]),
            json!([{ "type": "text", "x": 0, "y": 0, "w": 0, "h": 1 }]), json!([{ "type": "text", "x": -1, "y": 0, "w": 1, "h": 1 }]), json!([{ "type": "text", "x": 0, "y": 0, "w": 1, "h": 1, "text": {} }])] {
            assert!(build(&json!({ "parts": parts })).is_err(), "{parts}");
        }
        assert!(kept("..\\bridge").is_err() && kept("a/b").is_err());
    }

    /// Installs a design from a file: TABLESTON_DESIGN=<json> and a LOCALAPPDATA of its own
    #[test]
    #[ignore]
    fn a_design_from_a_file() {
        let d = std::fs::read(std::env::var("TABLESTON_DESIGN").unwrap()).unwrap();
        let page = save(&serde_json::from_slice(&d).unwrap()).unwrap();
        assert!(open(&page).unwrap()["parts"].is_array());
        println!("page={page}");
    }

    #[test]
    fn windows_packs_it() {
        let (files, _) = build(&design()).unwrap();
        let file = std::env::temp_dir().join(format!("tableston-pack-{}.icuewidget", std::process::id()));
        pack(&files, &file).unwrap();
        let back = crate::widget::read(&file);
        std::fs::remove_file(&file).unwrap();
        assert_eq!(back.unwrap(), files);
    }
}
