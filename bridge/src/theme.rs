//! One look for everything: the window, the panel and what the app on the tablet draws itself.
//! panel/themes.json has the colours; the name of the chosen theme lives in our folder.
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::sync::OnceLock;
use std::time::Duration;

const WALLS: &[(&str, &[u8])] = &[
    ("hearth", include_bytes!("../../panel/hearth.jpg")),
    ("dusk", include_bytes!("../../panel/dusk.jpg")),
    ("linen", include_bytes!("../../panel/linen.jpg")),
];

fn all() -> &'static Vec<Value> {
    static T: OnceLock<Vec<Value>> = OnceLock::new();
    T.get_or_init(|| serde_json::from_str(include_str!("../../panel/themes.json")).expect("panel/themes.json"))
}

fn find(id: &str) -> Option<&'static Value> {
    all().iter().find(|t| t["id"] == id)
}

pub fn current() -> &'static Value {
    let id = std::fs::read_to_string(crate::dir().join("theme.txt")).unwrap_or_default();
    find(id.trim()).unwrap_or(&all()[0])
}

/// For the window: the chosen one with all its colours, and a taste of the others.
pub fn state() -> Value {
    json!({ "now": current(), "all": all().iter().map(|t| json!({ "id": t["id"], "light": t["light"], "colors": t["colors"] })).collect::<Vec<_>>() })
}

pub fn wall(id: &str) -> Option<&'static [u8]> {
    WALLS.iter().find(|(n, _)| *n == id).map(|(_, b)| *b)
}

/// `theme <id> <back> <card> <text> <soft> <accent>`, colours without #
pub fn line() -> String {
    let t = current();
    let c = |k: &str| t["colors"][k].as_str().unwrap_or("#000000").trim_start_matches('#').to_string();
    format!("theme {} {} {} {} {} {}", t["id"].as_str().unwrap_or(""), c("back"), c("card"), c("text"), c("soft"), c("accent"))
}

/// Colours for the editor of the panel (settings.html).
pub fn editor() -> String {
    let t = current();
    let c = |k: &str| t["colors"][k].as_str().unwrap_or("#000000");
    let scheme = if t["light"] == true { "light" } else { "dark" };
    format!(
        "--bg: {b}; --panel: color-mix(in srgb, {k} 86%, {b}); --panel-2: {r}; --line: color-mix(in srgb, {t} 16%, transparent); --text: {t}; --muted: {s}; --accent: {a}; --accent-ink: {i}; --ok: {g}; --shadow: none; color-scheme: {scheme};",
        b = c("back"), k = c("card"), r = c("raised"), t = c("text"), s = c("soft"), a = c("accent"), i = c("ink"), g = c("good")
    )
}

pub async fn set(id: &str) -> Result<()> {
    let theme = find(id).context("no such theme")?;
    std::fs::write(crate::dir().join("theme.txt"), id)?;
    crate::link::send(line()); // a tablet that is away learns it when it connects
    let config = crate::dir().join("panel").join("config.json");
    let t = theme.clone();
    let old = version().await;
    tokio::task::spawn_blocking(move || crate::widget::edit(&config, |cfg| dress(cfg, &t))).await??;
    // PhoneBox reads the file anew and then takes the picture, for which it wants its version
    for _ in 0..20 {
        tokio::time::sleep(Duration::from_millis(400)).await;
        if version().await != old {
            break;
        }
    }
    let v = version().await.context("the panel does not answer")?;
    let head = format!("Content-Type: image/jpeg\r\nX-Config-Version: {v}\r\n");
    let (status, _) = crate::host::panel("POST", "/api/settings/wallpaper", &head, wall(id).unwrap_or_default()).await?;
    if status != 200 {
        bail!("the panel does not take the picture ({status})");
    }
    Ok(())
}

pub async fn version() -> Option<String> {
    let (_, body) = crate::host::panel("GET", "/api/state", "", b"").await.ok()?;
    // a number beyond what JavaScript keeps exact: take it as it is written
    let v: Value = serde_json::from_slice(&body).ok()?;
    match &v["cfgVersion"] {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

/// Changes the look of the panel, not its pages.
fn dress(cfg: &mut Value, theme: &Value) -> Result<()> {
    let p = &theme["panel"];
    let d = cfg["display"].as_object_mut().context("config.json: display")?;
    d.insert("theme".into(), p["base"].clone());
    d.insert("accent".into(), p["accent"].clone());
    let wall = d.entry("wallpaper").or_insert(json!({}));
    wall["dim"] = 0.into();
    wall["blur"] = 0.into();
    let block = regex::Regex::new(r"const THEME = \{[^\n]*\};").expect("constant pattern");
    for w in cfg["pages"].as_array_mut().into_iter().flatten().filter_map(|p| p["widgets"].as_array_mut()).flatten() {
        if w["id"] == "ai-block" {
            if let Some(h) = w["options"]["html"].as_str() {
                w["options"]["html"] = block.replace(h, regex::NoExpand(&format!("const THEME = {};", p["block"]))).into_owned().into();
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_theme_is_complete() {
        for t in all() {
            let id = t["id"].as_str().unwrap();
            assert!(wall(id).is_some_and(|w| w.starts_with(&[0xff, 0xd8])), "{id}");
            for k in ["back", "card", "raised", "text", "soft", "accent", "ink", "clay", "good"] {
                let c = t["colors"][k].as_str().unwrap_or("");
                assert!(c.len() == 7 && u32::from_str_radix(&c[1..], 16).is_ok(), "{id} {k}");
            }
        }
        assert_eq!(line().split(' ').count(), 7);
    }

    #[test]
    fn only_the_look_changes() {
        let mut c = json!({ "display": { "theme": "x", "language": "ru" }, "pages": [{ "id": "home", "widgets": [
            { "id": "ai-block", "options": { "html": "<script>\nconst THEME = {\"t\":\"#fff\",\"cozy\":true};\nrest(); const x = {};\n</script>" } }, { "id": "clock" }] }] });
        dress(&mut c, find("dusk").unwrap()).unwrap();
        assert_eq!((c["display"]["theme"].as_str(), c["display"]["language"].as_str()), (Some("slate"), Some("ru")));
        let h = c["pages"][0]["widgets"][0]["options"]["html"].as_str().unwrap();
        assert!(h.contains("\"a\":\"#f2c078\"") && h.contains("\nrest(); const x = {};\n") && !h.contains("#fff\""));
        assert_eq!(c["pages"][0]["widgets"][1], json!({ "id": "clock" }));
    }
}
