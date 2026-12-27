//! The block "Equalizer". PhoneBox has one for Linux only; on Windows the sound goes through
//! Equalizer APO (free, by Jonas Thedering), if the user has installed it. We keep a file of our
//! own in its folder and one line in its config.txt that includes it; it hears of changes itself.
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use windows_sys::Win32::System::Registry::HKEY_LOCAL_MACHINE;

const BANDS: [u32; 10] = [31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
/// dB up and down
const LIMIT: f64 = 12.0;
const FILE: &str = "tableston.txt";

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug, Default)]
struct Curve {
    on: bool,
    gains: [f64; 10],
}

fn folder() -> Option<PathBuf> {
    crate::games::text(HKEY_LOCAL_MACHINE, r"SOFTWARE\EqualizerAPO", "ConfigPath").map(PathBuf::from).filter(|p| p.is_dir())
}

fn saved() -> PathBuf {
    crate::dir().join("equalizer.json")
}

fn load() -> Curve {
    std::fs::read_to_string(saved()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// The part "equalizer" of the state of the panel's controls.
pub fn state() -> Value {
    if folder().is_none() {
        let how = crate::widget::say(
            "Установите бесплатный Equalizer APO (equalizerapo.com). В его списке устройств отметьте то, через что идёт звук: для планшета это «CABLE Input».",
            "Install the free Equalizer APO (equalizerapo.com). Tick the device the sound goes through in its list: for the tablet that is “CABLE Input”.",
        );
        return json!({ "available": false, "error": how });
    }
    let c = load();
    json!({ "available": true, "enabled": c.on, "freqs": BANDS, "gains": c.gains, "limit": LIMIT })
}

/// PhoneBox' answer about its controls, with our equalizer in it.
pub fn into(answer: &[u8]) -> Result<Vec<u8>> {
    let mut v: Value = serde_json::from_slice(answer).context("controls")?;
    v["equalizer"] = state();
    Ok(v.to_string().into_bytes())
}

pub fn command(query: &str) -> Result<()> {
    let get = |k: &str| query.split('&').find_map(|p| p.split_once('=').filter(|(n, _)| *n == k).map(|(_, v)| v));
    let op = get("op").unwrap_or("");
    // like PhoneBox: turning it off always works, anything else only if the block may
    if op != "off" && !allowed(&crate::widget::panel_config()?["pages"]) {
        bail!("{}", crate::widget::say("Сначала разрешите управление в настройках блока «Эквалайзер»", "Allow control in the settings of the Equalizer block first"));
    }
    let to = folder().context("Equalizer APO is not installed")?;
    let mut c = load();
    change(&mut c, op, get("id"), get("value"))?;
    apply(&to, &c)?;
    std::fs::write(saved(), serde_json::to_string(&c)?)?;
    Ok(())
}

fn change(c: &mut Curve, op: &str, band: Option<&str>, value: Option<&str>) -> Result<()> {
    match op {
        "on" => c.on = true,
        "off" => c.on = false,
        "reset" => c.gains = [0.0; 10],
        "band" => {
            let band: usize = band.and_then(|b| b.parse().ok()).filter(|b| *b < BANDS.len()).context("which band?")?;
            // tenths of a dB
            let v: f64 = value.and_then(|v| v.parse().ok()).filter(|v: &f64| v.is_finite()).context("how much?")?;
            c.gains[band] = (v / 10.0).clamp(-LIMIT, LIMIT);
        }
        _ => bail!("unknown request"),
    }
    Ok(())
}

fn allowed(v: &Value) -> bool {
    match v {
        Value::Object(m) => {
            (m.get("type").is_some_and(|t| t == "equalizer") && m.get("options").is_some_and(|o| o["control"] == true)) || m.values().any(allowed)
        }
        Value::Array(a) => a.iter().any(allowed),
        _ => false,
    }
}

fn text(c: &Curve) -> String {
    let mut t = String::from("# Tableston: the block \"Equalizer\". Changes made here get lost.\r\n");
    if c.on {
        // as much quieter as the loudest band is louder, or loud music would crackle
        let top = c.gains.iter().copied().fold(0.0, f64::max);
        t += &format!("Preamp: {:.1} dB\r\n", -top);
        for (i, (f, g)) in BANDS.iter().zip(c.gains).enumerate() {
            t += &format!("Filter {}: ON PK Fc {f} Hz Gain {g:.1} dB Q 1.41\r\n", i + 1);
        }
    }
    t
}

fn apply(folder: &Path, c: &Curve) -> Result<()> {
    let why = || format!("{}: Equalizer APO", folder.display());
    std::fs::write(folder.join(FILE), text(c)).with_context(why)?;
    let main = folder.join("config.txt");
    // may be in any encoding: only looked through and added to, never written anew
    let old = std::fs::read(&main).unwrap_or_default();
    if !String::from_utf8_lossy(&old).lines().any(|l| l.trim().eq_ignore_ascii_case(&format!("Include: {FILE}"))) {
        let line = format!("{}Include: {FILE}\r\n", if old.is_empty() || old.ends_with(b"\n") { "" } else { "\r\n" });
        std::fs::write(&main, [old, line.into_bytes()].concat()).with_context(why)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_curve_gets_into_the_files() {
        let dir = std::env::temp_dir().join(format!("tableston-eq-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.txt"), "Preamp: -6 dB\r\nInclude: example.txt").unwrap();
        let mut c = Curve::default();
        change(&mut c, "on", None, None).unwrap();
        change(&mut c, "band", Some("0"), Some("65")).unwrap();
        change(&mut c, "band", Some("9"), Some("-999")).unwrap();
        for (band, value) in [(Some("10"), Some("1")), (Some("1"), Some("NaN")), (None, None)] {
            assert!(change(&mut c, "band", band, value).is_err());
        }
        assert_eq!((c.gains[0], c.gains[9]), (6.5, -12.0));
        apply(&dir, &c).unwrap();
        apply(&dir, &c).unwrap();
        let (main, ours) = (std::fs::read_to_string(dir.join("config.txt")).unwrap(), std::fs::read_to_string(dir.join(FILE)).unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(main, "Preamp: -6 dB\r\nInclude: example.txt\r\nInclude: tableston.txt\r\n");
        assert!(ours.contains("Preamp: -6.5 dB\r\n") && ours.contains("Filter 1: ON PK Fc 31 Hz Gain 6.5 dB Q 1.41") && ours.contains("Fc 16000 Hz Gain -12.0 dB"));
        c.on = false;
        assert!(!text(&c).contains("Filter"));
    }

    #[test]
    fn only_a_block_that_may() {
        let page = |control: bool| json!([{ "widgets": [{ "type": "stack", "options": { "x": [{ "type": "equalizer", "options": { "control": control } }] } }] }]);
        assert!(allowed(&page(true)) && !allowed(&page(false)) && !allowed(&json!([])));
        assert!(into(b"nonsense").is_err());
        let v: Value = serde_json::from_slice(&into(br#"{"media":[1],"equalizer":{"available":false}}"#).unwrap()).unwrap();
        assert!(v["media"][0] == 1 && v["equalizer"]["available"].is_boolean());
    }
}
