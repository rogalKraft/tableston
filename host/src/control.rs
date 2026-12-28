//! What the window (ui/, served by the bridge) asks of this program: its state, settings and a
//! few actions. One line of JSON in, one line out, over a loopback port that changes with every
//! start; the bridge gets the port and a random key through its environment.

use crate::config::{self, KnownDevice};
use crate::{state, tray};
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

/// Starts listening; returns `port:key` for the bridge.
pub fn start() -> Result<String> {
    let l = TcpListener::bind(("127.0.0.1", 0))?;
    let port = l.local_addr()?.port();
    let mut k = [0u8; 32];
    getrandom::getrandom(&mut k).map_err(|e| anyhow::anyhow!("random: {e}"))?;
    let key = crate::auth::hex(&k);
    let expected = key.clone();
    std::thread::spawn(move || {
        for s in l.incoming().flatten() {
            let key = expected.clone();
            std::thread::spawn(move || {
                let _ = serve(s, &key);
            });
        }
    });
    Ok(format!("{port}:{key}"))
}

fn serve(s: TcpStream, key: &str) -> Result<()> {
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut line = String::new();
    BufReader::new(std::io::Read::take(&s, 64 * 1024)).read_line(&mut line)?;
    let (k, request) = line.trim().split_once(' ').context("bad request")?;
    if k != key {
        bail!("bad key");
    }
    let r: Value = serde_json::from_str(request)?;
    let answer = match answer(&r) {
        Ok(v) => json!({ "ok": v }),
        Err(e) => json!({ "error": format!("{e:#}") }),
    };
    writeln!(&s, "{answer}")?;
    Ok(())
}

fn answer(r: &Value) -> Result<Value> {
    let v = &r["value"];
    match r["do"].as_str().unwrap_or("") {
        "state" => return Ok(current()),
        // a key of the on-screen keyboard; false: the bridge presses it itself
        "key" => return Ok(crate::admin::hand_over(b'K', v.as_str().context("key")?.as_bytes()).into()),
        "set" => set(r["key"].as_str().unwrap_or(""), v)?,
        "show" => {
            state::set_paused(false);
            state::request_launch();
        }
        "pause" => state::set_paused(v.as_bool().context("true or false")?),
        "sound" => crate::audio::choose_output(&config::current(), v == "tablet")?,
        "console" => crate::remote::hand_over()?,
        "test" => crate::bench::request()?,
        "test-load" => crate::load::request(v.as_str().unwrap_or(""))?,
        "test-apply" => crate::bench::apply()?,
        "device" => {
            let serial = r["key"].as_str().filter(|s| crate::notify::valid_serial(s)).context("serial")?;
            tray::set_device(serial, &tray::name_of(serial), v.as_bool().context("true or false")?);
        }
        "language" => crate::i18n::reload(),
        "update" => crate::update::install(v.as_str().context("version")?),
        "folder" => tray::open(&config::data_dir().to_string_lossy()),
        "windows" => match v.as_str() {
            Some(p @ ("display" | "sound")) => tray::open(&format!("ms-settings:{p}")),
            Some("camera") => tray::open("microsoft.windows.camera:"),
            _ => bail!("display, sound or camera"),
        },
        other => bail!("unknown request {other:?}"),
    }
    Ok(Value::Null)
}

fn current() -> Value {
    let c = config::current();
    let quality = match c.bitrate_mbps {
        _ if c.quality_max => "max",
        0 => "auto",
        1..=12 => "low",
        _ => "high",
    };
    let pending = state::pending_devices();
    let (cams, camera) = crate::camera::cameras();
    let labels = crate::camera::labels(&cams);
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "update": crate::update::available().map(|r| r.version),
        "status": state::status(),
        "connected": crate::session::active_serial().is_some(),
        "paused": state::paused(),
        // for tools/load.ps1: what has arrived since the app was started
        "shown": crate::video::tablet_totals().map(|t| json!({ "frames": t.shown, "decoded": t.decoded, "decode_ns": t.decode_ns, "round_trip_us": crate::video::LAST_RTT_US.load(std::sync::atomic::Ordering::Relaxed) })),
        "remote": crate::remote::away(),
        "test": crate::bench::state(),
        "load": crate::load::state(),
        "screen": crate::display::find_virtual_display(&c.display_match).map(|d| if crate::display::mirrored(&d) { "clone" } else { "extend" }),
        "sound": crate::audio::output_is_tablet(&c).map(|t| if t { "tablet" } else { "pc" }),
        "pending": pending.iter().map(|(serial, name)| json!({ "serial": serial, "name": name })).collect::<Vec<_>>(),
        "devices": c.devices.iter().map(|(serial, KnownDevice { name, use_as_display, .. })| json!({ "serial": serial, "name": name, "use": use_as_display })).collect::<Vec<_>>(),
        "cameras": cams.iter().zip(labels).map(|(c, label)| json!({ "id": c.id, "label": label, "fps": c.fps, "zoom": c.zoom, "light": c.light })).collect::<Vec<_>>(),
        "settings": {
            "monitor": c.monitor,
            "quality": quality,
            "codec": c.codec.as_str(),
            "lossless_stills": c.lossless_stills,
            "brightness": c.tablet_brightness,
            "input": c.tablet_input,
            "admin_input": crate::admin::allowed(),
            "pen_pressure": c.pen_pressure.as_str(),
            "pen_button": c.pen_button.as_str(),
            "stats": c.show_stats,
            "follow_pc_power": c.follow_pc_power,
            "screen_after_remote": c.screen_after_remote,
            "dnd": c.tablet_dnd,
            "audio": c.audio_enabled,
            "volume_keys": c.tablet_volume_keys,
            "webcam": c.webcam,
            "camera": camera,
            "webcam_height": c.webcam_height,
            "webcam_fps": c.webcam_fps,
            "webcam_quality": c.webcam_quality.as_str(),
            "webcam_steady": c.webcam_steady,
            "webcam_zoom": c.webcam_zoom,
            "webcam_light": c.webcam_light,
            "webcam_mirror": c.webcam_mirror,
            "webcam_fill": c.webcam_fill,
            "autostart": tray::autostart_known(),
            "dictation": c.dictation,
            "update_check": c.update_check,
        },
    })
}

fn set(key: &str, v: &Value) -> Result<()> {
    let on = || v.as_bool().context("true or false");
    let text = || v.as_str().context("text");
    match key {
        "monitor" => crate::session::set_monitor(on()?),
        "quality" => {
            let (mbps, max) = crate::bench::quality(text()?).context("quality")?;
            config::update(|c| (c.bitrate_mbps, c.quality_max) = (mbps, max));
            state::request_reconnect();
        }
        "codec" => {
            let codec = text()?.parse().map_err(|()| anyhow::anyhow!("codec"))?;
            config::update(|c| c.codec = codec);
            crate::bench::new_codec();
        }
        "lossless_stills" => {
            let on = on()?;
            config::update(|c| c.lossless_stills = on);
            state::request_reconnect();
        }
        "brightness" => {
            let n = v.as_u64().filter(|n| (5..=100).contains(n)).context("5 to 100")? as u32;
            config::update(|c| c.tablet_brightness = n);
            state::mark_settings_dirty();
        }
        "input" | "stats" | "dnd" | "volume_keys" => {
            let on = on()?;
            config::update(|c| match key {
                "input" => c.tablet_input = on,
                "stats" => c.show_stats = on,
                "dnd" => c.tablet_dnd = on,
                _ => c.tablet_volume_keys = on,
            });
            state::mark_settings_dirty();
        }
        "admin_input" => {
            let on = on()?;
            // Windows may ask, and the user may take their time
            std::thread::spawn(move || {
                if let Err(e) = crate::admin::switch(on) {
                    crate::log!("Input with administrator rights: {e:#}");
                }
            });
        }
        "pen_pressure" => {
            let p = text()?.parse().map_err(|()| anyhow::anyhow!("pen_pressure"))?;
            config::update(|c| c.pen_pressure = p);
        }
        "pen_button" => {
            let b = text()?.parse().map_err(|()| anyhow::anyhow!("pen_button"))?;
            config::update(|c| c.pen_button = b);
        }
        "follow_pc_power" => {
            let on = on()?;
            config::update(|c| c.follow_pc_power = on);
        }
        "screen_after_remote" => {
            let on = on()?;
            config::update(|c| c.screen_after_remote = on);
        }
        "audio" => {
            let on = on()?;
            config::update(|c| c.audio_enabled = on);
            state::mark_settings_dirty(); // the volume keys depend on it
            state::request_reconnect();
        }
        "webcam" => tray::set_webcam(on()?),
        "webcam_height" | "webcam_fps" => {
            let all: &[u64] = if key == "webcam_fps" { &crate::camera::RATES } else { &crate::camera::HEIGHTS };
            let n = v.as_u64().filter(|n| all.contains(n)).with_context(|| format!("one of {all:?}"))? as u32;
            config::update(|c| if key == "webcam_fps" { c.webcam_fps = n } else { c.webcam_height = n });
            crate::camera::changed();
        }
        "webcam_quality" => {
            let q = text()?.parse().map_err(|()| anyhow::anyhow!("webcam_quality"))?;
            config::update(|c| c.webcam_quality = q);
            crate::camera::changed();
        }
        "webcam_zoom" => {
            let n = v.as_u64().filter(|n| (100..=1000).contains(n)).context("100 to 1000")? as u32;
            config::update(|c| c.webcam_zoom = n);
            crate::camera::changed();
        }
        "webcam_light" => {
            let n = v.as_i64().filter(|n| (-20..=20).contains(n)).context("-20 to 20")? as i32;
            config::update(|c| c.webcam_light = n);
            crate::camera::changed();
        }
        "webcam_steady" | "webcam_mirror" | "webcam_fill" => {
            let on = on()?;
            config::update(|c| match key {
                "webcam_steady" => c.webcam_steady = on,
                "webcam_mirror" => c.webcam_mirror = on,
                _ => c.webcam_fill = on,
            });
            crate::camera::changed();
        }
        "update_check" => {
            let on = on()?;
            config::update(|c| c.update_check = on);
            if on {
                crate::update::check_now();
            }
        }
        "camera" => crate::camera::choose(text()?),
        "autostart" => tray::set_autostart(on()?)?,
        "dictation" => {
            let on = on()?;
            config::update(|c| c.dictation = on);
            crate::services::dictation(on);
        }
        _ => bail!("unknown setting {key:?}"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_the_key_and_known_names() {
        let (port, key) = {
            let s = start().unwrap();
            let (p, k) = s.split_once(':').unwrap();
            (p.parse::<u16>().unwrap(), k.to_string())
        };
        let ask = |line: String| {
            let s = TcpStream::connect(("127.0.0.1", port)).unwrap();
            writeln!(&s, "{line}").unwrap();
            let mut out = String::new();
            let _ = BufReader::new(&s).read_line(&mut out);
            out
        };
        assert_eq!(ask(r#"wrong {"do":"state"}"#.into()), "");
        assert!(ask(format!(r#"{key} {{"do":"format"}}"#)).contains("unknown request"));
        assert!(ask(format!(r#"{key} {{"do":"set","key":"adb_path","value":"x.exe"}}"#)).contains("unknown setting"));
        assert!(ask(format!(r#"{key} {{"do":"windows","value":"x"}}"#)).contains("display, sound or camera"));
        assert!(ask(format!(r#"{key} {{"do":"set","key":"brightness","value":900}}"#)).contains("5 to 100"));
        assert!(ask(format!(r#"{key} {{"do":"set","key":"webcam_fps","value":29}}"#)).contains("one of"));
        assert!(ask(format!(r#"{key} {{"do":"set","key":"webcam_light","value":-21}}"#)).contains("-20 to 20"));
    }
}
