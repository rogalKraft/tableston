//! Steuerung des "Virtual Display Driver" (github.com/VirtualDrivers/Virtual-Display-Driver).
//! Der Treiber erzeugt einen echten Monitor in Windows. Wir tragen die native
//! Auflösung und Bildrate des Tablets in seine vdd_settings.xml ein und schalten
//! das Gerät beim An-/Abstecken ein bzw. aus.

use anyhow::{bail, Context, Result};

/// Ersetzt den Inhalt des ersten `<tag>…</tag>`; fehlt der Abschnitt, wird er vor
/// `</vdd_settings>` eingefügt.
fn replace_section(xml: &str, tag: &str, inner: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    if let Some(a) = xml.find(&open) {
        if let Some(b_rel) = xml[a..].find(&close) {
            let b = a + b_rel;
            return format!("{}{}{}{}", &xml[..a], open, inner, &xml[b..]);
        }
    }
    let block = format!("  {open}{inner}{close}\n");
    match xml.rfind("</vdd_settings>") {
        Some(p) => format!("{}{}{}", &xml[..p], block, &xml[p..]),
        None => format!(
            "<?xml version='1.0' encoding='utf-8'?>\n<vdd_settings>\n{block}</vdd_settings>\n"
        ),
    }
}

/// Auflösungen, die Windows für den Tablet-Monitor anbietet: die des Tablets und kleinere
/// im selben Seitenverhältnis (ca. 80 %, 64 %, 50 %; Kanten durch 8 teilbar, mind. 480 px
/// hoch). Eine kleinere Auflösung wird so übertragen und erst vom Tablet hochgerechnet –
/// das entlastet den PC. Ganz ohne passende kleinere Größe bleibt 1080p als Rückfall.
pub fn offered_modes(w: u32, h: u32, hz: u32) -> Vec<(u32, u32, u32)> {
    fn gcd(a: u32, b: u32) -> u32 {
        if b == 0 {
            a
        } else {
            gcd(b, a % b)
        }
    }
    let mut modes = vec![(w, h, hz)];
    let g = gcd(w, h).max(1);
    let (aw, ah) = (w / g, h / g);
    for pct in [80u32, 64, 50] {
        let target = (g * pct + 50) / 100;
        // nächstes n mit (n·aw, n·ah) durch 8 teilbar, sonst wenigstens gerade
        let pick = |m: u32| {
            (0..=g)
                .flat_map(|d| [target.saturating_sub(d), target + d])
                .find(|&n| n > 0 && n < g && (n * aw) % m == 0 && (n * ah) % m == 0)
        };
        if let Some(n) = pick(8).or_else(|| pick(2)) {
            let mut m = (n * aw, n * ah, hz);
            // sides with hardly a common divisor (2408x1080): the next exact size is far off.
            // Then the one the app counts with, a few pixels wider or narrower
            if (n * 100 / g).abs_diff(pct) > 4 {
                let s = crate::ladder::scaled((w, h), pct as f32 / 100.0);
                m = (s.0, s.1, hz);
            }
            if m.1 >= 480 && !modes.contains(&m) {
                modes.push(m);
            }
        }
    }
    if modes.len() == 1 && (w, h) != (1920, 1080) {
        modes.push((1920, 1080, hz.min(60)));
    }
    modes
}

/// Zusätzliche Auflösung für „Duplizieren“: Windows zeigt beim Spiegeln auf beiden
/// Bildschirmen dieselbe Auflösung. Bietet der Tablet-Monitor nur das Seitenverhältnis des
/// Tablets an, bekommt der PC-Bildschirm schwarze Balken. Mit der Auflösung des
/// Hauptbildschirms (`pc`) wählt Windows diese – den Rand hat dann das Tablet.
/// Nur bei anderem Seitenverhältnis als das Tablet; immer mit 60 Hz (kann jeder Bildschirm).
pub fn mirror_mode(w: u32, h: u32, hz: u32, pc: Option<(u32, u32)>) -> Option<(u32, u32, u32)> {
    let (pw, ph) = pc?;
    let m = (pw, ph, 60);
    let same_aspect = pw as u64 * h as u64 == ph as u64 * w as u64;
    (!same_aspect && mode_ok(pw, ph, 60) && !offered_modes(w, h, hz).contains(&m)).then_some(m)
}

/// Gespiegelt: Steht der gemeinsame Ausgang auf einer Auflösung im Seitenverhältnis des
/// Tablets (bis 0.6.28 hat Tableston das selbst eingestellt, Windows merkt es sich), hat der
/// PC-Bildschirm schwarze Balken → zurück auf seine eigene Auflösung `pc`. Eine anders
/// gewählte Auflösung bleibt.
pub fn mirror_fix(current: (u32, u32), w: u32, h: u32, hz: u32, pc: Option<(u32, u32)>) -> Option<(u32, u32)> {
    let pc = pc?;
    let tablet_mode = offered_modes(w, h, hz)
        .iter()
        .any(|&(mw, mh, _)| (mw, mh) == current);
    (tablet_mode && pc != current && mirror_mode(w, h, hz, Some(pc)).is_some()).then_some(pc)
}

/// Setzt eine Option im Abschnitt `<options>` (dort liest der Treiber `CustomEdid`).
/// Fehlt sie, kommt sie an den Anfang von `<options>`; fehlt auch das, wird es angelegt.
fn set_option(xml: &str, tag: &str, value: &str) -> String {
    let open = format!("<{tag}>");
    if xml.contains(&open) {
        return replace_section(xml, tag, value);
    }
    let line = format!("\n    <{tag}>{value}</{tag}>");
    if let Some(p) = xml.find("<options>") {
        let at = p + "<options>".len();
        return format!("{}{}{}", &xml[..at], line, &xml[at..]);
    }
    replace_section(xml, "options", &format!("{line}\n  "))
}

/// Trägt genau einen Monitor mit den Auflösungen aus `offered_modes` ein. `own_edid`:
/// eigene Monitor-Beschreibung mit der echten Tablet-Größe laden (`user_edid.bin`).
/// `pc`: Auflösung des Hauptbildschirms (siehe `mirror_mode`).
pub fn patch_settings(
    xml: &str,
    w: u32,
    h: u32,
    hz: u32,
    own_edid: bool,
    pc: Option<(u32, u32)>,
) -> String {
    let mut x = replace_section(xml, "monitors", "\n    <count>1</count>\n  ");

    let mut modes = offered_modes(w, h, hz);
    modes.extend(mirror_mode(w, h, hz, pc));
    let mut res = String::from("\n");
    for (w, h, r) in &modes {
        res.push_str(&format!(
            "    <resolution>\n      <width>{w}</width>\n      <height>{h}</height>\n      <refresh_rate>{r}</refresh_rate>\n    </resolution>\n"
        ));
    }
    res.push_str("  ");
    x = replace_section(&x, "resolutions", &res);

    let mut rates = vec![60, hz];
    rates.dedup();
    let mut g = String::from("\n");
    for r in rates {
        g.push_str(&format!("    <g_refresh_rate>{r}</g_refresh_rate>\n"));
    }
    g.push_str("  ");
    x = replace_section(&x, "global", &g);
    set_option(&x, "CustomEdid", if own_edid { "true" } else { "false" })
}

/// Fester Ort der Treiber-Einstellungen. Wird nur vom Tableston-Hilfsdienst geschrieben;
/// der Ordner ist per Setup nur für Administratoren beschreibbar.
pub const SETTINGS_PATH: &str = r"C:\VirtualDisplayDriver\vdd_settings.xml";
/// Eigene Monitor-Beschreibung (siehe edid.rs); der Treiber lädt sie bei `CustomEdid`.
pub const EDID_PATH: &str = r"C:\VirtualDisplayDriver\user_edid.bin";

/// Grenzen für Werte, die vom Tablet kommen.
pub const MIN_SIDE: u32 = 320;
pub const MAX_SIDE: u32 = 7680;
pub const MIN_HZ: u32 = 24;
pub const MAX_HZ: u32 = 240;

pub fn mode_ok(w: u32, h: u32, hz: u32) -> bool {
    (MIN_SIDE..=MAX_SIDE).contains(&w)
        && (MIN_SIDE..=MAX_SIDE).contains(&h)
        && (MIN_HZ..=MAX_HZ).contains(&hz)
}

fn is_reparse(p: &std::path::Path) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        std::fs::symlink_metadata(p)
            .map(|m| m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0)
            .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        std::fs::symlink_metadata(p)
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
    }
}

/// Auflösung, die Windows bei `light` empfiehlt: die nächstkleinere der angebotenen
/// (rund 80 %), das Tablet rechnet hoch.
pub fn light_mode(w: u32, h: u32, hz: u32) -> (u32, u32) {
    offered_modes(w, h, hz)
        .get(1)
        .map_or((w, h), |&(mw, mh, _)| (mw, mh))
}

/// Schreibt die Einstellungen (und mit `size` die Monitor-Beschreibung); liefert true,
/// wenn sich etwas geändert hat. `light`: kleinere Auflösung empfehlen (kein
/// Hardware-Encoder – der Prozessor rechnet jedes Bild).
pub fn ensure_settings(
    w: u32,
    h: u32,
    hz: u32,
    size: Option<crate::edid::SizeMm>,
    light: bool,
    pc: Option<(u32, u32)>,
) -> Result<bool> {
    if !mode_ok(w, h, hz) {
        bail!("bad mode {w}x{h}@{hz}");
    }
    if size.is_some_and(|s| !crate::edid::size_ok(s)) {
        bail!("bad size");
    }
    let path = std::path::Path::new(SETTINGS_PATH);
    let edid_path = std::path::Path::new(EDID_PATH);
    // Verknüpfungen nie folgen: sonst ließe sich eine fremde Datei überschreiben
    if path.parent().is_some_and(is_reparse) || is_reparse(path) || is_reparse(edid_path) {
        bail!("{SETTINGS_PATH}: a link instead of a file, refused");
    }
    // erst die Beschreibung, dann die Einstellung, die sie einschaltet
    let mut edid_changed = false;
    if let Some(s) = size {
        let pref = if light { light_mode(w, h, hz) } else { (w, h) };
        let bytes = crate::edid::build(w, h, s, pref);
        if std::fs::read(edid_path).ok().as_deref() != Some(&bytes[..]) {
            std::fs::write(edid_path, bytes)
                .with_context(|| format!("{EDID_PATH} not writable"))?;
            edid_changed = true;
        }
    }
    let old = std::fs::read_to_string(path).with_context(|| {
        format!(
            "{SETTINGS_PATH} {}",
            crate::i18n::tr(
                "nicht gefunden – Virtual Display Driver fehlt – Tableston-Setup erneut ausführen",
                "not found – Virtual Display Driver missing – run the Tableston setup again"
            )
        )
    })?;
    let new = patch_settings(&old, w, h, hz, size.is_some(), pc);
    if new == old {
        return Ok(edid_changed);
    }
    let backup = path.with_extension("xml.before-tableston");
    if !backup.exists() {
        let _ = std::fs::write(&backup, &old);
    }
    std::fs::write(path, new).with_context(|| format!("{SETTINGS_PATH} not writable"))?;
    Ok(true)
}

/// Hardware-ID des Virtual Display Driver. Nur dieses Gerät wird je geschaltet –
/// andere virtuelle Monitore wie Parsec haben eine andere ID und bleiben unberührt.
pub const HWID: &str = r"Root\MttVDD";

fn set_state(enable: bool) -> Result<()> {
    use std::mem::{size_of, zeroed};
    use windows_sys::core::GUID;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiCallClassInstaller, SetupDiSetClassInstallParamsW, DICS_DISABLE, DICS_ENABLE,
        DICS_FLAG_GLOBAL, DIF_PROPERTYCHANGE, SP_CLASSINSTALL_HEADER, SP_PROPCHANGE_PARAMS,
    };
    const GUID_DEVCLASS_DISPLAY: GUID = GUID::from_u128(0x4d36e968_e325_11ce_bfc1_08002be10318);
    let same = |a: &GUID, b: &GUID| {
        a.data1 == b.data1 && a.data2 == b.data2 && a.data3 == b.data3 && a.data4 == b.data4
    };
    let (mut ok, mut failed) = (0, 0);
    let found = crate::driver::for_each_device(HWID, |devs, info| unsafe {
        if !same(&info.ClassGuid, &GUID_DEVCLASS_DISPLAY) {
            return;
        }
        let mut p: SP_PROPCHANGE_PARAMS = zeroed();
        p.ClassInstallHeader.cbSize = size_of::<SP_CLASSINSTALL_HEADER>() as u32;
        p.ClassInstallHeader.InstallFunction = DIF_PROPERTYCHANGE;
        p.StateChange = if enable { DICS_ENABLE } else { DICS_DISABLE };
        p.Scope = DICS_FLAG_GLOBAL;
        p.HwProfile = 0;
        if SetupDiSetClassInstallParamsW(
            devs,
            info,
            &p.ClassInstallHeader,
            size_of::<SP_PROPCHANGE_PARAMS>() as u32,
        ) != 0
            && SetupDiCallClassInstaller(DIF_PROPERTYCHANGE, devs, info) != 0
        {
            ok += 1;
        } else {
            failed += 1;
        }
    });
    if found == 0 || ok + failed == 0 {
        bail!(
            "{}",
            crate::i18n::tr(
                "Virtual Display Driver nicht im Geräte-Manager gefunden – Tableston-Setup erneut ausführen",
                "Virtual Display Driver not found in Device Manager – run the Tableston setup again"
            )
        );
    }
    if ok == 0 {
        bail!(
            "Virtual Display Driver {}: {}",
            if enable { "switch on" } else { "switch off" },
            std::io::Error::last_os_error()
        );
    }
    Ok(())
}

pub fn enable() -> Result<()> {
    set_state(true)
}

pub fn disable() -> Result<()> {
    set_state(false)
}

/// Aus- und wieder einschalten, damit der Treiber die XML neu einliest.
pub fn restart() -> Result<()> {
    let _ = disable();
    std::thread::sleep(std::time::Duration::from_millis(700));
    enable()
}

/// Monitor mit diesem Modus einschalten (Einstellungen schreiben, Treiber ggf. neu laden).
pub fn turn_on(
    w: u32,
    h: u32,
    hz: u32,
    size: Option<crate::edid::SizeMm>,
    light: bool,
    pc: Option<(u32, u32)>,
) -> Result<bool> {
    let changed = ensure_settings(w, h, hz, size, light, pc)?;
    if changed {
        restart()?;
    } else {
        enable()?;
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pc_resolution_for_mirroring() {
        // 16:9-PC, 5:3-Tablet: zusätzlich anbieten, mit 60 Hz
        assert_eq!(mirror_mode(2000, 1200, 60, Some((2560, 1440))), Some((2560, 1440, 60)));
        assert_eq!(mirror_mode(2560, 1600, 120, Some((1920, 1080))), Some((1920, 1080, 60)));
        // gleiches Seitenverhältnis: nicht nötig
        assert_eq!(mirror_mode(2000, 1200, 60, Some((1000, 600))), None);
        assert_eq!(mirror_mode(2560, 1600, 60, Some((1920, 1200))), None);
        // unbekannt oder unsinnig: nichts
        assert_eq!(mirror_mode(2000, 1200, 60, None), None);
        assert_eq!(mirror_mode(2000, 1200, 60, Some((100, 50))), None);
        // landet in der Liste des Treibers, hinter den Tablet-Auflösungen
        let x = patch_settings(SAMPLE, 2000, 1200, 60, false, Some((2560, 1440)));
        assert!(x.contains("<width>2560</width>\n      <height>1440</height>\n      <refresh_rate>60</refresh_rate>"));
        assert!(x.find("<width>2000</width>").unwrap() < x.find("<width>2560</width>").unwrap());
        let y = patch_settings(SAMPLE, 2000, 1200, 60, false, None);
        assert!(!y.contains("<width>2560</width>"));
    }

    #[test]
    fn fixes_mirror_resolution_set_by_old_version() {
        let pc = Some((2560, 1440));
        // gemeinsamer Ausgang auf Tablet-Auflösung: zurück auf die des PCs
        assert_eq!(mirror_fix((2000, 1200), 2000, 1200, 60, pc), Some((2560, 1440)));
        assert_eq!(mirror_fix((1600, 960), 2000, 1200, 60, pc), Some((2560, 1440)));
        // schon richtig oder bewusst anders gewählt: nichts tun
        assert_eq!(mirror_fix((2560, 1440), 2000, 1200, 60, pc), None);
        assert_eq!(mirror_fix((1920, 1080), 2000, 1200, 60, pc), None);
        // PC-Auflösung unbekannt oder im Seitenverhältnis des Tablets: nichts tun
        assert_eq!(mirror_fix((2000, 1200), 2000, 1200, 60, None), None);
        assert_eq!(mirror_fix((2000, 1200), 2000, 1200, 60, Some((1920, 1152))), None);
    }

    #[test]
    fn lighter_mode() {
        assert_eq!(light_mode(2000, 1200, 60), (1600, 960));
        let (w, h) = light_mode(2560, 1600, 120);
        assert!(w < 2560 && h < 1600 && w * 1600 == h * 2560);
    }

    const SAMPLE: &str = "<?xml version='1.0' encoding='utf-8'?>
<vdd_settings>
  <monitors>
    <count>3</count>
  </monitors>
  <gpu>
    <friendlyname>default</friendlyname>
  </gpu>
  <global>
    <g_refresh_rate>60</g_refresh_rate>
    <g_refresh_rate>90</g_refresh_rate>
  </global>
  <resolutions>
    <resolution>
      <width>800</width>
      <height>600</height>
      <refresh_rate>30</refresh_rate>
    </resolution>
  </resolutions>
</vdd_settings>
";

    #[test]
    fn patches_existing() {
        let x = patch_settings(SAMPLE, 2560, 1600, 120, false, None);
        assert!(x.contains("<count>1</count>"));
        assert!(!x.contains("<count>3</count>"));
        assert!(x.contains("<width>2560</width>"));
        assert!(x.contains("<refresh_rate>120</refresh_rate>"));
        assert!(!x.contains("<width>800</width>"));
        assert!(x.contains("<g_refresh_rate>120</g_refresh_rate>"));
        assert!(!x.contains("<g_refresh_rate>90</g_refresh_rate>"));
        assert!(x.contains("<friendlyname>default</friendlyname>"));
        // idempotent
        assert_eq!(patch_settings(&x, 2560, 1600, 120, false, None), x);
    }

    #[test]
    fn modes_keep_aspect() {
        assert_eq!(
            offered_modes(2000, 1200, 60),
            vec![
                (2000, 1200, 60),
                (1600, 960, 60),
                (1280, 768, 60),
                (1000, 600, 60)
            ]
        );
        assert_eq!(
            offered_modes(2560, 1600, 120),
            vec![
                (2560, 1600, 120),
                (2048, 1280, 120),
                (1664, 1040, 120),
                (1280, 800, 120)
            ]
        );
        // jedes Angebot im Seitenverhältnis des Tablets und gerade
        for (w, h) in [
            (2000, 1200),
            (2560, 1600),
            (2340, 1080),
            (1920, 1200),
            (2800, 1752),
        ] {
            for (mw, mh, _) in offered_modes(w, h, 60) {
                // a few pixels off are allowed where the exact sizes lie far apart
                let (a, b) = (mw as u64 * h as u64, mh as u64 * w as u64);
                assert!(a.abs_diff(b) * 200 <= b, "{w}x{h} → {mw}x{mh}");
                assert!(mw % 2 == 0 && mh % 2 == 0 && mh >= 480);
            }
        }
        // ohne passende kleinere Größe: 1080p als Rückfall wie bisher
        assert_eq!(
            offered_modes(1366, 768, 60),
            vec![(1366, 768, 60), (1920, 1080, 60)]
        );
    }

    #[test]
    fn modes_of_odd_screens() {
        // phones with 20:9; the first smaller one is what a decoder up to 1920 can take
        assert_eq!(offered_modes(2408, 1080, 60), vec![(2408, 1080, 60), (1920, 864, 60), (1528, 688, 60), (1204, 540, 60)]);
    }

    #[test]
    fn own_edid_switch() {
        let real = "<vdd_settings>\n  <options>\n\t\t<CustomEdid>false</CustomEdid> <!-- Kommentar -->\n\t\t<HardwareCursor>true</HardwareCursor>\n  </options>\n</vdd_settings>\n";
        let on = patch_settings(real, 2000, 1200, 60, true, None);
        assert!(on.contains("<CustomEdid>true</CustomEdid> <!-- Kommentar -->"));
        assert!(on.contains("<HardwareCursor>true</HardwareCursor>"));
        assert_eq!(patch_settings(&on, 2000, 1200, 60, true, None), on);
        let off = patch_settings(&on, 2000, 1200, 60, false, None);
        assert!(off.contains("<CustomEdid>false</CustomEdid>"));
        // ohne Eintrag: kommt in <options>, ohne <options>: wird angelegt
        let x = patch_settings("<vdd_settings>\n  <options>\n  </options>\n</vdd_settings>\n", 2000, 1200, 60, true, None);
        let o = x.find("<options>").unwrap();
        assert!(x[o..].find("<CustomEdid>true</CustomEdid>").unwrap() < x[o..].find("</options>").unwrap());
        let y = patch_settings("<vdd_settings>\n</vdd_settings>\n", 2000, 1200, 60, true, None);
        assert!(y.contains("<options>") && y.contains("<CustomEdid>true</CustomEdid>"));
        assert_eq!(y.matches("<CustomEdid>").count(), 1);
    }

    #[test]
    fn bounds() {
        assert!(mode_ok(2000, 1200, 60));
        assert!(!mode_ok(2000, 1200, 1000));
        assert!(!mode_ok(100_000, 1200, 60));
        assert!(!mode_ok(0, 0, 60));
    }

    #[test]
    fn inserts_missing_sections() {
        let x = patch_settings("<vdd_settings>\n</vdd_settings>\n", 1920, 1200, 60, false, None);
        assert!(x.contains("<resolutions>"));
        assert!(x.contains("<monitors>"));
        assert_eq!(x.matches("<g_refresh_rate>").count(), 1);
        assert!(x.trim_end().ends_with("</vdd_settings>"));
    }
}
