//! Dictation: speech is recognised on this PC by Hex (MIT), which our window drives through its
//! command line. The setup brings the installer of Hex along; it only runs when the user turns
//! dictation on.
use crate::NO_WINDOW;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Small, good at Russian, runs on any graphics card
const RUSSIAN: &str = "gigaam_v3";
/// Good at 25 languages
const OTHERS: &str = "parakeet_v3";
/// Settings of Hex the window may change
const SETTINGS: &[&str] = &["microphone", "shortcut_mode", "dictation_hotkey", "sound_effects", "clean_up_what_i_say", "pause_browser_media"];

/// What a long job is doing, and how the last one failed
static JOB: Mutex<(Option<&'static str>, String)> = Mutex::new((None, String::new()));
static SLOW: Mutex<Option<(Instant, Value, Value)>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn folder() -> PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("hex")
}

fn exe() -> Option<PathBuf> {
    Some(folder().join("bin").join("hex.com")).filter(|p| p.is_file())
}

fn bundled() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.parent()?.join("dictation").join("hex-setup.exe")).filter(|p| p.is_file())
}

pub fn installed() -> bool {
    exe().is_some()
}

async fn text(args: &[&str], limit: u64) -> Result<String> {
    let mut c = tokio::process::Command::new(exe().context("Hex is not installed")?);
    c.args(args).creation_flags(NO_WINDOW).stdin(std::process::Stdio::null()).kill_on_drop(true);
    let out = tokio::time::timeout(Duration::from_secs(limit), c.output()).await.context("Hex does not answer")??;
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        // its answer in JSON names the reason, otherwise the error output does
        let v: Value = serde_json::from_str(&said).unwrap_or_default();
        let why = ["message", "error", "reason"].iter().find_map(|k| v[k].as_str()).map(str::to_string);
        bail!("{}", why.unwrap_or_else(|| String::from_utf8_lossy(&out.stderr).trim().to_string()));
    }
    Ok(said)
}

async fn hex(args: &[&str]) -> Result<Value> {
    let args: Vec<&str> = args.iter().copied().chain(["--json"]).collect();
    Ok(serde_json::from_str(&text(&args, 15).await?)?)
}

/// Everything the page shows. Models and microphones change rarely and are asked less often.
pub async fn state() -> Value {
    let (job, error) = lock(&JOB).clone();
    let mut out = json!({ "installed": installed(), "bundled": bundled().is_some(), "job": job, "error": error });
    if !installed() {
        return out;
    }
    let (status, settings) = tokio::join!(hex(&["status"]), hex(&["settings", "list"]));
    out["running"] = status.is_ok().into();
    if let Ok(s) = status {
        out["recording"] = (s["capture"]["state"] != "idle").into();
        let m = &s["model"];
        out["model"] = json!({ "id": m["id"], "name": m["name"], "language": m["language"], "installed": m["installed"], "preparing": m["preparing"], "bytes": m["downloaded_bytes"], "error": m["error"] });
    }
    if let Ok(s) = settings {
        out["settings"] = s["settings"].as_array().into_iter().flatten().filter(|x| SETTINGS.contains(&x["key"].as_str().unwrap_or(""))).map(|x| (x["key"].as_str().unwrap_or("").to_string(), x["value"].clone())).collect::<serde_json::Map<_, _>>().into();
    }
    let known = lock(&SLOW).clone().filter(|(t, ..)| t.elapsed() < Duration::from_secs(20) && job.is_none());
    let (models, microphones) = match known {
        Some((_, m, d)) => (m, d),
        None => {
            let (m, d) = tokio::join!(hex(&["model", "list"]), text(&["devices"], 15));
            let m: Value = m.map_or(json!([]), |v| v["models"].as_array().into_iter().flatten().map(|m| json!({ "id": m["id"], "name": m["name"], "size": m["size"], "languages": m["languages"], "installed": m["installed"] })).collect());
            let d: Value = d.map_or(json!([]), |t| t.lines().map(str::trim).filter(|l| !l.is_empty()).map(Value::from).collect());
            *lock(&SLOW) = Some((Instant::now(), m.clone(), d.clone()));
            (m, d)
        }
    };
    out["models"] = models;
    out["microphones"] = microphones;
    out
}

/// Can a recording of the tablet be read? Otherwise the reason, in a word the app knows.
pub async fn ready() -> std::result::Result<(), &'static str> {
    if !installed() {
        return Err("no-engine");
    }
    let Ok(v) = hex(&["model", "list"]).await else { return Ok(()) }; // no answer is no proof
    let chosen = v["models"].as_array().into_iter().flatten().find(|m| m["selected"] == true);
    if chosen.is_some_and(|m| m["installed"] == true) { Ok(()) } else { Err("no-model") }
}

pub async fn act(key: &str, value: &Value) -> Result<()> {
    match key {
        "toggle" | "cancel" => {
            hex(&["dictation", key]).await?;
        }
        "start" => {
            text(&["start"], 30).await?;
        }
        "window" => {
            hex(&["window", "show"]).await?;
        }
        "install" => {
            let setup = bundled().context("this copy of Tableston came without the dictation")?;
            job("engine", install(setup))?;
        }
        // {id, language}: switches to the model, downloads it first if needed
        "model" => {
            let word = |k: &str| value[k].as_str().filter(|s| !s.is_empty() && s.len() < 60 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-.".contains(&b))).map(str::to_string);
            let id = word("id").context("which model?")?;
            job("model", model(id, word("language")))?;
        }
        k if SETTINGS.contains(&k) => {
            let v = match value {
                Value::Bool(b) => if *b { "on" } else { "off" }.to_string(),
                Value::Null => "none".into(),
                Value::String(s) if s.len() <= 200 && !s.starts_with('-') => s.clone(),
                _ => bail!("bad value"),
            };
            hex(&["settings", "set", k, &v]).await?;
        }
        _ => bail!("unknown request {key:?}"),
    }
    Ok(())
}

/// Runs in the background, one at a time; the page shows it.
fn job(name: &'static str, work: impl std::future::Future<Output = Result<()>> + Send + 'static) -> Result<()> {
    {
        let mut j = lock(&JOB);
        if j.0.is_some() {
            bail!("still busy");
        }
        *j = (Some(name), String::new());
    }
    tokio::spawn(async move {
        let r = work.await;
        if let Err(e) = &r {
            crate::link::log(&format!("dictation, {name}: {e:#}"));
        }
        *lock(&SLOW) = None;
        *lock(&JOB) = (None, r.err().map(|e| format!("{e:#}")).unwrap_or_default());
    });
    Ok(())
}

async fn install(setup: PathBuf) -> Result<()> {
    if !installed() {
        let run = tokio::process::Command::new(setup).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART"]).status();
        let r = tokio::time::timeout(Duration::from_secs(300), run).await.context("the setup of Hex does not end")??;
        if !r.success() || !installed() {
            bail!("the setup of Hex failed ({r})");
        }
        // our own page takes the place of its first-run tour
        let _ = std::fs::OpenOptions::new().create(true).append(true).open(folder().join("onboarding-complete"));
    }
    text(&["start"], 60).await?;
    if ready().await == Err("no-model") {
        *lock(&JOB) = (Some("model"), String::new());
        // SAFETY: no arguments, returns a number; 0x19 is the primary language id of Russian
        let russian = unsafe { windows_sys::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff == 0x19;
        let (id, language) = if russian { (RUSSIAN, Some("ru".to_string())) } else { (OTHERS, None) };
        model(id.into(), language).await?;
    }
    Ok(())
}

async fn model(id: String, language: Option<String>) -> Result<()> {
    let list = hex(&["model", "list"]).await?;
    let here = list["models"].as_array().into_iter().flatten().any(|m| m["id"] == id.as_str() && m["installed"] == true);
    let mut args = vec!["model", if here { "use" } else { "install" }, &id];
    if let Some(l) = &language {
        args.extend(["--language", l]);
    }
    text(&args, 3600).await?;
    // a running Hex may answer at once and go on in the background
    for _ in 0..1800 {
        let s = hex(&["status"]).await?;
        if let Some(e) = s["model"]["error"].as_str() {
            bail!("{e}");
        }
        if s["model"]["id"] == id.as_str() && s["model"]["installed"] == true && s["model"]["preparing"].is_null() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
    bail!("the download does not end")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn only_known_settings_and_plain_values() {
        for (k, v) in [
            ("labs.copy_only", json!(true)),
            ("format", Value::Null),
            ("microphone", json!("--json")),
            ("microphone", json!({ "a": 1 })),
            ("model", json!({ "id": "x y" })),
            ("model", json!({ "id": "../x" })),
            ("model", json!({})),
        ] {
            assert!(act(k, &v).await.is_err(), "{k} {v}");
        }
        assert!(lock(&JOB).0.is_none());
    }
}
