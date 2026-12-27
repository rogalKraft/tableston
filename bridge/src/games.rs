//! What the block "Games" shows: the game that runs, how long, how many frames, and the time played.
//! PhoneBox only draws it and waits for somebody to send "game" and "gamestats" to /api/push.
//!
//! A game is a program from the folder of a game of Steam, Epic, GOG or the Xbox app that has been
//! in front at least once (so Wallpaper Engine is none). Nothing is watched or kept unless the block
//! stands on a page. The frames come from RivaTuner Statistics Server, as for iCUE widgets (facts.rs).
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Registry::{RegCloseKey, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ};
use windows_sys::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

const DAY: u64 = 24 * 3600 * 1000;
const KEEP: usize = 3000;
/// Shorter than this it was only looked at
const SHORT: u64 = 60;
/// Of Steam, but no games: its runtime, Wallpaper Engine, SteamVR
const NO_GAMES: [&str; 3] = ["228980", "431960", "250820"];

#[derive(Clone, Debug, PartialEq, Default)]
struct Game {
    name: String,
    store: &'static str,
    appid: Option<String>,
    /// lower case, ends with a backslash
    folder: String,
}

impl Game {
    fn picture(&self) -> String {
        self.appid.as_ref().map(|a| format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{a}/library_600x900.jpg")).unwrap_or_default()
    }
}

/// One finished session as it is kept in games.json
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
struct Session {
    n: String,
    /// ms since 1970
    start: u64,
    sec: u64,
    #[serde(default)]
    avg: Option<f64>,
    #[serde(default)]
    img: String,
}

struct Now {
    game: Game,
    pid: u32,
    exe: String,
    start: u64,
    hist: Vec<u32>,
    sum: u64,
    count: u64,
    max: u32,
    min: u32,
    /// processor time used and when that was
    cpu: Option<(u64, Instant)>,
}

pub async fn run() {
    loop {
        // blocking work: processes, registry, files
        let done = tokio::task::spawn_blocking(|| tokio::runtime::Handle::current().block_on(watch())).await;
        if let Ok(Err(e)) = done {
            crate::link::log(&format!("games: {e:#}"));
        }
        tokio::time::sleep(Duration::from_secs(30)).await;
    }
}

/// Is there such a block? The file is large, so it is only read after a change.
#[derive(Default)]
struct Wanted {
    at: Option<SystemTime>,
    yes: bool,
}

impl Wanted {
    fn look(&mut self) -> bool {
        let at = std::fs::metadata(crate::widget::config()).and_then(|m| m.modified()).ok();
        if at != self.at {
            self.at = at;
            self.yes = crate::widget::panel_config().is_ok_and(|c| {
                c["pages"].as_array().into_iter().flatten().any(|p| p["enabled"] != false && p["widgets"].as_array().into_iter().flatten().any(is_games))
            });
        }
        self.yes
    }
}

/// The block itself, or one inside of a stack
fn is_games(w: &Value) -> bool {
    match w {
        Value::Object(m) => m.get("type").is_some_and(|t| t == "games") || m.values().any(is_games),
        Value::Array(a) => a.iter().any(is_games),
        _ => false,
    }
}

async fn watch() -> Result<()> {
    let mut wanted = Wanted::default();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let (mut library, mut library_at): (Vec<Game>, Option<Instant>) = (Vec::new(), None);
    let mut now: Option<Now> = None;
    let mut all = load();
    let mut told: Option<Instant> = None;
    let mut stats_told: Option<Instant> = None;
    for n in 0u64.. {
        tick.tick().await;
        if n % 10 == 0 && !wanted.look() {
            if let Some(s) = now.take() {
                finish(&mut all, s)?;
            }
            told = None;
            tokio::time::sleep(Duration::from_secs(5)).await;
            continue;
        }
        if !wanted.yes {
            continue;
        }
        if library_at.is_none_or(|t| t.elapsed() > Duration::from_secs(120)) {
            library = installed();
            library_at = Some(Instant::now());
        }
        let mut changed = false;
        let front = crate::facts::foreground();
        let path = crate::facts::program(front).unwrap_or_default();
        let game = of(&library, &path);
        if let (Some(g), true) = (game, now.as_ref().is_none_or(|n| Some(&n.game) != game)) {
            if let Some(s) = now.take() {
                finish(&mut all, s)?;
            }
            now = Some(Now { game: g.clone(), pid: front, exe: file_name(&path), start: ms(), hist: vec![], sum: 0, count: 0, max: 0, min: u32::MAX, cpu: None });
            changed = true;
        }
        if let (Some(n), Some(_)) = (now.as_mut(), game) {
            n.pid = front; // a launcher first, then the game itself
            n.exe = file_name(&path);
        }
        // in the background it may have ended
        if n % 5 == 0 && now.as_ref().is_some_and(|s| Some(&s.game) != game && !processes().iter().any(|p| of(&library, p) == Some(&s.game))) {
            if let Some(s) = now.take() {
                finish(&mut all, s)?;
                changed = true;
            }
        }
        if !changed && now.is_none() && told.is_some_and(|t| t.elapsed() < Duration::from_secs(60)) {
            continue;
        }
        let body = describe(now.as_mut(), game.is_some(), &all);
        let sent = push("game", &body).await;
        told = sent.is_ok().then(Instant::now);
        if sent.is_ok() && (changed || stats_told.is_none_or(|t| t.elapsed() > Duration::from_secs(30))) {
            let _ = push("gamestats", &stats(&all, now.as_ref(), ms())).await; // the next time
            stats_told = Some(Instant::now());
        }
    }
    Ok(())
}

async fn push(name: &str, v: &Value) -> Result<()> {
    let (status, _) = crate::host::panel("POST", &format!("/api/push/{name}"), "Content-Type: application/json\r\n", v.to_string().as_bytes()).await?;
    anyhow::ensure!(status == 200, "panel: {status}");
    Ok(())
}

fn ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn describe(now: Option<&mut Now>, front: bool, all: &[Session]) -> Value {
    let t = ms();
    let today = today(all, t);
    let last = all.last().map(|s| json!({ "n": s.n, "start": s.start, "sec": s.sec, "avg": s.avg, "img": s.img }));
    let Some(n) = now else {
        let err = if crate::facts::measures() { "" } else { crate::widget::say("запустите MSI Afterburner или RivaTuner", "start MSI Afterburner or RivaTuner") };
        return json!({ "t": t, "on": false, "today": today, "last": last, "err": err });
    };
    if let Some(f) = crate::facts::fps(n.pid) {
        n.hist.push(f);
        if n.hist.len() > 120 {
            n.hist.remove(0);
        }
        (n.sum, n.count) = (n.sum + u64::from(f), n.count + 1);
        (n.max, n.min) = (n.max.max(f), n.min.min(f));
    }
    let fps = n.hist.last().copied().filter(|_| crate::facts::fps(n.pid).is_some());
    let sec = (t - n.start.min(t)) / 1000;
    let (cpu, ram) = load_of(n.pid, &mut n.cpu);
    let some = |v: u32| (n.count > 0).then_some(v);
    json!({
        "t": t, "on": true, "front": front, "sec": sec, "today": today + sec,
        "g": { "id": n.game.appid.clone().unwrap_or_else(|| n.game.folder.clone()), "n": n.game.name, "exe": n.exe, "store": n.game.store, "appid": n.game.appid, "img": n.game.picture(), "start": n.start },
        "fps": fps, "ft": fps.filter(|f| *f > 0).map(|f| 1000.0 / f64::from(f)), "avg": average(n), "max": some(n.max), "min": some(n.min), "hist": n.hist,
        "cpu": cpu, "ram": ram, "last": last,
    })
}

fn average(n: &Now) -> Option<f64> {
    (n.count > 0).then(|| n.sum as f64 / n.count as f64)
}

fn finish(all: &mut Vec<Session>, n: Now) -> Result<()> {
    let sec = (ms() - n.start.min(ms())) / 1000;
    if sec < SHORT {
        return Ok(());
    }
    all.push(Session { n: n.game.name.clone(), start: n.start, sec, avg: average(&n), img: n.game.picture() });
    if all.len() > KEEP {
        all.remove(0);
    }
    let file = crate::dir().join("games.json");
    let new = file.with_extension("json.tmp");
    std::fs::write(&new, serde_json::to_string(all)?)?;
    std::fs::rename(new, file)?;
    Ok(())
}

fn load() -> Vec<Session> {
    std::fs::read_to_string(crate::dir().join("games.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Seconds played since midnight here.
fn today(all: &[Session], now: u64) -> u64 {
    let midnight = now - (now + crate::facts::offset_ms()) % DAY;
    all.iter().map(|s| (s.start + s.sec * 1000).saturating_sub(s.start.max(midnight)) / 1000).sum()
}

/// The week and all time: the five games played most with their sessions, and the rest.
fn stats(all: &[Session], now: Option<&Now>, t: u64) -> Value {
    let period = |since: u64, tell: bool| {
        let mut by: BTreeMap<&str, Vec<&Session>> = BTreeMap::new();
        for s in all.iter().filter(|s| s.start >= since) {
            by.entry(&s.n).or_default().push(s);
        }
        let mut games: Vec<(u64, Value)> = by
            .into_iter()
            .map(|(n, ss)| {
                let sec: u64 = ss.iter().map(|s| s.sec).sum();
                let measured: Vec<_> = ss.iter().filter_map(|s| s.avg.map(|a| (a, s.sec))).collect();
                let weight: u64 = measured.iter().map(|m| m.1).sum();
                let avg = (weight > 0).then(|| measured.iter().map(|(a, s)| a * *s as f64).sum::<f64>() / weight as f64);
                let shown: Vec<Value> = ss.iter().skip(ss.len().saturating_sub(20)).map(|s| json!([s.start, s.sec, s.avg])).collect();
                let last = ss[ss.len() - 1];
                (sec, json!({ "n": n, "sec": sec, "avg": avg, "last": last.start, "img": last.img, "ss": shown, "ssMore": ss.len().saturating_sub(20) }))
            })
            .collect();
        games.sort_by_key(|g| std::cmp::Reverse(g.0));
        let rest = games.split_off(games.len().min(5));
        json!({
            "since": if tell { all.first().map(|s| s.start) } else { None },
            "games": games.into_iter().map(|g| g.1).collect::<Vec<_>>(),
            "others": { "count": rest.len(), "sec": rest.iter().map(|g| g.0).sum::<u64>() },
        })
    };
    json!({
        "week": period(t.saturating_sub(7 * DAY), false), "total": period(0, true),
        "cur": now.map(|n| json!({ "n": n.game.name, "sec": (t - n.start.min(t)) / 1000 })),
    })
}

// --- Which games are there ----------------------------------------------------------------

fn file_name(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or("").to_string()
}

fn of<'a>(library: &'a [Game], path: &str) -> Option<&'a Game> {
    let path = path.to_lowercase();
    library.iter().find(|g| path.starts_with(&g.folder))
}

fn folder(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase() + "\\"
}

fn installed() -> Vec<Game> {
    let mut all = steam();
    all.extend(epic(&PathBuf::from(std::env::var_os("ProgramData").unwrap_or_default()).join(r"Epic\EpicGamesLauncher\Data\Manifests")));
    all.extend(gog());
    all.extend(xbox());
    all
}

fn steam() -> Vec<Game> {
    let Some(root) = text(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath") else { return vec![] };
    let list = std::fs::read_to_string(Path::new(&root).join("steamapps").join("libraryfolders.vdf")).unwrap_or_default();
    let mut places: Vec<PathBuf> = values(&list, "path").into_iter().map(PathBuf::from).collect();
    places.push(root.into());
    places.iter().flat_map(|p| steam_library(&p.join("steamapps"))).collect()
}

fn steam_library(apps: &Path) -> Vec<Game> {
    let files = std::fs::read_dir(apps).into_iter().flatten().flatten().map(|e| e.path());
    files
        .filter(|p| p.extension().is_some_and(|e| e == "acf"))
        .filter_map(|p| {
            let t = std::fs::read_to_string(p).ok()?;
            let one = |k: &str| values(&t, k).into_iter().next();
            let id = one("appid")?;
            (!NO_GAMES.contains(&id.as_str())).then_some(())?;
            Some(Game { name: one("name")?, store: "Steam", appid: Some(id), folder: folder(&apps.join("common").join(one("installdir")?)) })
        })
        .collect()
}

/// All values of a name in the format of Valve: "name"   "value", a backslash is doubled.
fn values(text: &str, name: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| {
            let mut parts = l.trim().splitn(3, '"').skip(1);
            let (k, rest) = (parts.next()?, parts.next()?);
            let v = rest.trim().strip_prefix('"')?.strip_suffix('"')?;
            k.eq_ignore_ascii_case(name).then(|| v.replace(r"\\", r"\").replace("\\\"", "\""))
        })
        .collect()
}

fn epic(manifests: &Path) -> Vec<Game> {
    let files = std::fs::read_dir(manifests).into_iter().flatten().flatten().map(|e| e.path());
    files
        .filter(|p| p.extension().is_some_and(|e| e == "item"))
        .filter_map(|p| {
            let v: Value = serde_json::from_str(std::fs::read_to_string(p).ok()?.trim_start_matches('\u{feff}')).ok()?;
            let at = v["InstallLocation"].as_str().filter(|s| s.len() > 3)?;
            Some(Game { name: v["DisplayName"].as_str()?.into(), store: "Epic", appid: None, folder: folder(Path::new(at)) })
        })
        .collect()
}

fn gog() -> Vec<Game> {
    const ROOT: &str = r"SOFTWARE\WOW6432Node\GOG.com\Games";
    keys(HKEY_LOCAL_MACHINE, ROOT)
        .into_iter()
        .filter_map(|k| {
            let k = format!(r"{ROOT}\{k}");
            let at = text(HKEY_LOCAL_MACHINE, &k, "path").filter(|s| s.len() > 3)?;
            Some(Game { name: text(HKEY_LOCAL_MACHINE, &k, "gameName")?, store: "GOG", appid: None, folder: folder(Path::new(&at)) })
        })
        .collect()
}

/// The Xbox app has one folder on each drive.
fn xbox() -> Vec<Game> {
    ('C'..='Z')
        .flat_map(|d| std::fs::read_dir(format!(r"{d}:\XboxGames")).into_iter().flatten().flatten())
        .filter(|e| e.path().join("Content").is_dir())
        .map(|e| Game { name: e.file_name().to_string_lossy().into_owned(), store: "Xbox", appid: None, folder: folder(&e.path()) })
        .collect()
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// A text from the registry
pub fn text(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: strings end with zero; buffer and size (in bytes) belong together
    let r = unsafe { RegGetValueW(root, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut size) };
    (r == 0).then(|| String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
}

fn keys(root: HKEY, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    // SAFETY: the key is closed; every name fits (255 characters at most)
    unsafe {
        let mut h: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(root, wide(key).as_ptr(), 0, KEY_READ, &mut h) != 0 {
            return out;
        }
        for i in 0..2000 {
            let mut name = [0u16; 256];
            let mut n = name.len() as u32;
            if RegEnumKeyExW(h, i, name.as_mut_ptr(), &mut n, std::ptr::null(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut()) != 0 {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..n as usize]));
        }
        RegCloseKey(h);
    }
    out
}

/// The programs that run, as far as Windows shows them to us.
fn processes() -> Vec<String> {
    let mut ids = Vec::new();
    // SAFETY: the size of the entry is set as Windows wants it; the handle is closed
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return vec![];
        }
        let mut e: PROCESSENTRY32W = std::mem::zeroed();
        e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(h, &mut e);
        while more != 0 {
            ids.push(e.th32ProcessID);
            more = Process32NextW(h, &mut e);
        }
        CloseHandle(h);
    }
    ids.into_iter().filter_map(crate::facts::program).collect()
}

/// Share of the processor in percent and memory in GB of a program.
fn load_of(pid: u32, before: &mut Option<(u64, Instant)>) -> (Option<f64>, Option<f64>) {
    let zero = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    let (mut a, mut b, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: plain structures for the answers; the handle is closed
    let (times, memory) = unsafe {
        let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return (None, None);
        }
        let t = GetProcessTimes(h, &mut a, &mut b, &mut kernel, &mut user) != 0;
        let k = K32GetProcessMemoryInfo(h, &mut m, std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32) != 0;
        CloseHandle(h);
        (t, k.then_some(m.WorkingSetSize))
    };
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    let used = ticks(kernel) + ticks(user); // 100 ns
    let old = before.replace((used, Instant::now()));
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    let cpu = old.filter(|(u, at)| times && used >= *u && at.elapsed().as_millis() > 200).map(|(u, at)| {
        let share = (used - u) as f64 / 1e7 / at.elapsed().as_secs_f64() / cores * 100.0;
        (share * 10.0).round() / 10.0
    });
    (cpu, memory.map(|m| (m as f64 / f64::from(1 << 30) * 10.0).round() / 10.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_of_steam_is_read() {
        let dir = std::env::temp_dir().join(format!("tableston-steam-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("appmanifest_10.acf"), "\"AppState\"\n{\n\t\"appid\"\t\t\"10\"\n\t\"name\"\t\t\"The \\\"Game\\\"\"\n\t\"installdir\"\t\t\"Game Dir\"\n}").unwrap();
        std::fs::write(dir.join("appmanifest_431960.acf"), "\"appid\" \"431960\"\n\"name\" \"Wallpaper Engine\"\n\"installdir\" \"wallpaper_engine\"").unwrap();
        let all = steam_library(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((all.len(), all[0].name.as_str()), (1, "The \"Game\""));
        let exe = format!(r"{}\Common\game dir\bin\x.exe", dir.display());
        assert_eq!(of(&all, &exe), Some(&all[0]));
        assert_eq!(of(&all, &exe.replace("game dir", "game dir 2")), None);
        assert_eq!(values("\"0\"\n{\n\"path\"\t\t\"D:\\\\Steam Library\"\n\"label\" \"\"\n}", "path"), [r"D:\Steam Library"]);
    }

    #[test]
    fn time_is_added_up() {
        let s = |n: &str, start, sec, avg| Session { n: n.into(), start, sec, avg, img: String::new() };
        let t = 100 * DAY;
        let all = [s("A", t - 30 * DAY, 100, Some(60.0)), s("A", t - DAY, 300, Some(100.0)), s("B", t - 2 * DAY, 50, None)];
        let v = stats(&all, None, t);
        assert_eq!((v["week"]["games"][0]["n"].as_str(), v["week"]["games"][0]["sec"].as_u64()), (Some("A"), Some(300)));
        assert_eq!((v["total"]["games"][0]["sec"].as_u64(), v["total"]["games"][0]["avg"].as_f64()), (Some(400), Some(90.0)));
        assert!(v["week"]["games"][1]["avg"].is_null() && v["cur"].is_null() && v["week"]["since"].is_null());
        assert_eq!(v["total"]["since"], t - 30 * DAY);
        // a session that began yesterday counts from midnight only
        let midnight = t - crate::facts::offset_ms() % DAY;
        assert_eq!(today(&[s("A", midnight - 10_000, 30, None)], midnight + 40_000), 20);
    }

    #[test]
    fn the_block_is_found_on_pages_and_in_stacks() {
        assert!(is_games(&json!({ "type": "games" })) && is_games(&json!({ "type": "stack", "options": { "items": [{ "type": "clock" }, { "type": "games" }] } })));
        assert!(!is_games(&json!({ "type": "clock" })));
    }

    /// `cargo test --bin tableston-bridge the_games_of -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_games_of_this_pc() {
        let all = installed();
        let mut by: HashMap<&str, usize> = HashMap::new();
        all.iter().for_each(|g| *by.entry(g.store).or_default() += 1);
        println!("{by:?}, {} programs run, of them from a library: {:?}", processes().len(), processes().iter().filter_map(|p| of(&all, p)).map(|g| &g.name).collect::<Vec<_>>());
        println!("us: {:?}", load_of(std::process::id(), &mut None));
    }

    /// Sends a made-up game to another panel (TABLESTON_PANEL).
    #[tokio::test]
    #[ignore]
    async fn a_game_for_the_panel() -> Result<()> {
        let game = Game { name: "Example Game".into(), store: "Steam", appid: None, folder: r"c:\x\".into() };
        let mut n = Now { game, pid: std::process::id(), exe: "x.exe".into(), start: ms() - 754_000, hist: (0..90).map(|i| 90 + i % 17).collect(), sum: 9800, count: 100, max: 106, min: 90, cpu: None };
        let s = |n: &str, ago: u64, sec| Session { n: n.into(), start: ms() - ago, sec, avg: Some(75.0), img: String::new() };
        let all = [s("Old Game", 20 * DAY, 9000), s("Other Game", 2 * DAY, 5400), s("Example Game", DAY, 3600)];
        let mut body = describe(Some(&mut n), true, &all);
        body["fps"] = 97.into();
        push("game", &body).await.context("game")?;
        push("gamestats", &stats(&all, Some(&n), ms())).await.context("stats")
    }
}
