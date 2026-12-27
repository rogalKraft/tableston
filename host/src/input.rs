//! Touch und S Pen vom Tablet als echte Windows-Eingabe.
//!
//! Windows bietet dafür synthetische Zeigergeräte (ab Windows 10 1809): Für Apps sieht
//! das genauso aus wie ein Stift- bzw. Touch-Bildschirm – mit Druckstufen, Neigung,
//! Schweben (Hover) und Seitentaste. Programme mit „Windows Ink“ bzw. Zeiger-
//! Eingabe (Affinity, Krita, Photoshop, OneNote, Browser, …) bekommen den Druck.
//!
//! Nachricht INPUT (Tablet → PC), Koordinaten 0..65535 über die ganze Tablet-Fläche:
//!   Stift:  [1][flags][x u16][y u16][druck u16 (0..1024)][neigung_x i8][neigung_y i8]
//!           flags: 1 = in Reichweite, 2 = berührt, 4 = Seitentaste, 8 = Radierer
//!   Touch:  [2][anzahl] + je Finger [id][flags][x u16][y u16]
//!           flags: 1 = berührt (0 = gerade losgelassen), 2 = abgebrochen
//!   Maus:   [3][tasten][x u16][y u16][rad i16][rad quer i16] – am Tablet angeschlossen
//!           tasten: 1 = links, 2 = rechts, 4 = Mitte, 8 = zurück, 16 = vor; Rad: 120 = eine Raste
//!   Taste:  [4][1 = gedrückt, 0 = losgelassen][virtueller Tastencode]

use crate::display::{Placement, VirtualDisplay};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::Thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{ERROR_NOT_READY, POINT};
use windows_sys::Win32::UI::Controls::{
    CreateSyntheticPointerDevice, DestroySyntheticPointerDevice, HSYNTHETICPOINTERDEVICE,
    POINTER_FEEDBACK_DEFAULT, POINTER_TYPE_INFO,
};
use windows_sys::Win32::UI::Input::Pointer::{
    InjectSyntheticPointerInput, POINTER_FLAG_CANCELED, POINTER_FLAG_DOWN, POINTER_FLAG_INCONTACT,
    POINTER_FLAG_INRANGE, POINTER_FLAG_UP, POINTER_FLAG_UPDATE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    PEN_FLAG_BARREL, PEN_FLAG_ERASER, PEN_FLAG_INVERTED, PEN_MASK_PRESSURE, PEN_MASK_TILT_X,
    PEN_MASK_TILT_Y, PT_PEN, PT_TOUCH, TOUCH_FLAG_NONE, TOUCH_MASK_NONE,
};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_KEYBOARD, INPUT_MOUSE, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL,
    MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP,
};

pub const MAX_TOUCH: usize = 10;
/// Nach dem Stift so lange keine neuen Finger annehmen (Handballen beim Zeichnen).
const PALM_GUARD: Duration = Duration::from_millis(500);
/// A finger or pen that rests sends nothing. Windows wants to hear of it again and again, or
/// it cancels the contact.
const REPEAT: Duration = Duration::from_millis(50);
/// The tablet reports a resting finger ten times a second (InputForwarder.kt). Silent for this
/// long: its end got lost, so let go instead of holding it down for ever.
const SILENCE: Duration = Duration::from_millis(1500);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Pen {
    pub in_range: bool,
    pub contact: bool,
    pub barrel: bool,
    pub eraser: bool,
    pub x: u16,
    pub y: u16,
    pub pressure: u16,
    pub tilt_x: i8,
    pub tilt_y: i8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Touch {
    pub id: u8,
    pub down: bool,
    pub canceled: bool,
    pub x: u16,
    pub y: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mouse {
    pub buttons: u8,
    pub x: u16,
    pub y: u16,
    pub wheel: i16,
    pub hwheel: i16,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Pen(Pen),
    Touch(Vec<Touch>),
    Mouse(Mouse),
    Key { vk: u16, down: bool },
}

/// Tasten der Maus: Bit, gedrückt, losgelassen, Zusatzwert (X1/X2)
const BUTTONS: [(u8, u32, u32, i32); 5] = [
    (1, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
    (2, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
    (4, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
    (8, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 1),
    (16, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, 2),
];

/// Was sich an den Maustasten geändert hat: (Flag, Zusatzwert).
fn button_steps(prev: u8, cur: u8) -> Vec<(u32, i32)> {
    BUTTONS
        .iter()
        .filter(|(bit, ..)| (prev ^ cur) & bit != 0)
        .map(|&(bit, down, up, data)| (if cur & bit != 0 { down } else { up }, data))
        .collect()
}

/// Tasten, die das Tablet drücken darf (HardKeys.kt).
fn known_key(vk: u8) -> bool {
    matches!(vk, 8 | 9 | 13 | 19 | 20 | 27 | 32..=40 | 44..=46 | 48..=57 | 65..=93 | 96..=107 | 109..=123 | 144 | 145 | 160..=165 | 186..=192 | 219..=222)
}

/// Tasten, die sich ihren Scancode mit dem Ziffernblock teilen.
fn extended(vk: u16) -> bool {
    matches!(vk, 33..=40 | 44..=46 | 91..=93 | 111 | 144 | 163 | 165)
}

fn mouse_input(flags: u32, dx: i32, dy: i32, data: i32) -> INPUT {
    let mut i: INPUT = unsafe { std::mem::zeroed() };
    i.r#type = INPUT_MOUSE;
    i.Anonymous.mi.dwFlags = flags;
    i.Anonymous.mi.dx = dx;
    i.Anonymous.mi.dy = dy;
    i.Anonymous.mi.mouseData = data as _;
    i
}

fn key_input(vk: u16, down: bool) -> INPUT {
    let mut i: INPUT = unsafe { std::mem::zeroed() };
    i.r#type = INPUT_KEYBOARD;
    i.Anonymous.ki.wVk = vk;
    i.Anonymous.ki.wScan = unsafe { MapVirtualKeyW(vk as u32, 0) } as u16;
    i.Anonymous.ki.dwFlags =
        if down { 0 } else { KEYEVENTF_KEYUP } | if extended(vk) { KEYEVENTF_EXTENDEDKEY } else { 0 };
    i
}

/// Pixel im gesamten Desktop → 0..65535, wie SendInput es erwartet (Mitte des Pixels).
fn absolute(v: i32, len: i32) -> i32 {
    let len = len.max(1) as i64;
    ((v as i64 * 65536 + 32768) / len).clamp(0, 65535) as i32
}

/// Hat der PC einen Mauszeiger? Ohne angeschlossene Maus zeigt Windows keinen – dann behält
/// das Tablet seinen eigenen.
pub fn has_cursor() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_MOUSEPRESENT};
    unsafe { GetSystemMetrics(SM_MOUSEPRESENT) != 0 }
}

/// Druckkurve des S Pen (0–1024): „weich“ = wenig Kraft für kräftige Striche, „hart“ =
/// feinere Abstufung bei leichtem Druck. Linear (Standard) bleibt unverändert. Anfang und
/// Ende bleiben gleich, ein berührender Stift behält immer etwas Druck.
pub fn pressure_curve(p: u16, curve: PenPressure) -> u16 {
    let exp = match curve {
        PenPressure::Soft => 0.6,
        PenPressure::Hard => 1.6,
        PenPressure::Linear => return p,
    };
    if p == 0 {
        return 0;
    }
    let x = (p.min(1024) as f32 / 1024.0).powf(exp);
    ((x * 1024.0).round() as u16).clamp(1, 1024)
}

/// Was die Seitentaste des S Pen macht (Menü „Seitentaste des Stifts“).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonMode {
    /// Wie unter Windows üblich: Taste halten und tippen = Rechtsklick. Zusätzlich gibt ein
    /// Klick, während der Stift nur schwebt, einen Rechtsklick an dieser Stelle.
    #[default]
    RightClick,
    /// Solange die Taste gedrückt ist, ist der Stift ein Radierer (wie das Radierer-Ende
    /// am Surface Pen).
    Eraser,
}

crate::text_choice!(ButtonMode {
    RightClick = "right_click",
    Eraser = "eraser",
});

/// Druckkurve des S Pen (Menü „Druckempfindlichkeit“, `pen_pressure` in tableston.toml).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PenPressure {
    /// weich – wenig Kraft nötig
    Soft,
    #[default]
    Linear,
    /// hart – feiner bei leichtem Druck
    Hard,
}
crate::text_choice!(PenPressure {
    Soft = "soft",
    Linear = "linear",
    Hard = "hard",
});

/// Was ein Stift-Ereignis nach der Seitentaste bewirkt.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Shaped {
    /// das, was Windows als Stift sieht
    pub pen: Pen,
    /// vorher einen Rechtsklick (Tippen mit Seitentaste) an der alten Stelle
    pub right_tap: bool,
    /// Radierer an/aus beim Schweben: Windows erwartet dafür, dass der Stift kurz die
    /// Reichweite verlässt (wie beim Umdrehen eines echten Stifts)
    pub reenter: bool,
}

/// Merkt sich den Zustand der Seitentaste über die Ereignisse hinweg.
#[derive(Default)]
pub struct PenButton {
    mode: ButtonMode,
    pressed: bool,
    /// während des Drückens berührt: kein Klick in der Luft
    touched: bool,
}

impl PenButton {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_mode(&mut self, m: ButtonMode) {
        if m != self.mode {
            self.mode = m;
            self.pressed = false;
            self.touched = false;
        }
    }

    /// `prev`: was Windows zuletzt gesehen hat, `cur`: was das Tablet gerade meldet.
    pub fn shape(&mut self, prev: &Pen, cur: Pen) -> Shaped {
        let pressed = cur.barrel && cur.in_range;
        let press = pressed && !self.pressed;
        let release = !pressed && self.pressed;
        if press {
            self.touched = cur.contact;
        } else if pressed && cur.contact {
            self.touched = true;
        }
        self.pressed = pressed;
        let mut out = Shaped {
            pen: cur,
            ..Default::default()
        };
        match self.mode {
            ButtonMode::RightClick => {
                out.right_tap = release && !self.touched && cur.in_range && !cur.contact;
            }
            ButtonMode::Eraser => {
                out.pen.barrel = false;
                let want = cur.eraser || cur.barrel;
                if prev.contact {
                    // nie mitten im Strich (oder beim Abheben) umschalten
                    out.pen.eraser = prev.eraser;
                } else {
                    out.pen.eraser = want;
                    out.reenter = prev.in_range && !prev.contact && prev.eraser != want;
                }
            }
        }
        out
    }
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_be_bytes([b[i], b[i + 1]])
}

/// Liest eine INPUT-Nachricht; unbekanntes oder Kaputtes wird verworfen.
pub fn parse(b: &[u8]) -> Option<Event> {
    match *b.first()? {
        1 if b.len() == 10 => {
            let f = b[1];
            Some(Event::Pen(Pen {
                in_range: f & 1 != 0 || f & 2 != 0,
                contact: f & 2 != 0,
                barrel: f & 4 != 0,
                eraser: f & 8 != 0,
                x: u16_at(b, 2),
                y: u16_at(b, 4),
                pressure: u16_at(b, 6).min(1024),
                tilt_x: (b[8] as i8).clamp(-90, 90),
                tilt_y: (b[9] as i8).clamp(-90, 90),
            }))
        }
        2 if b.len() >= 2 => {
            let n = b[1] as usize;
            if n > MAX_TOUCH || b.len() != 2 + n * 6 {
                return None;
            }
            let mut v = Vec::with_capacity(n);
            for i in 0..n {
                let o = 2 + i * 6;
                if b[o] as usize >= MAX_TOUCH {
                    return None;
                }
                v.push(Touch {
                    id: b[o],
                    down: b[o + 1] & 1 != 0,
                    canceled: b[o + 1] & 2 != 0,
                    x: u16_at(b, o + 2),
                    y: u16_at(b, o + 4),
                });
            }
            Some(Event::Touch(v))
        }
        3 if b.len() == 10 => Some(Event::Mouse(Mouse {
            buttons: b[1] & 31,
            x: u16_at(b, 2),
            y: u16_at(b, 4),
            wheel: u16_at(b, 6) as i16,
            hwheel: u16_at(b, 8) as i16,
        })),
        4 if b.len() == 3 && known_key(b[2]) => Some(Event::Key {
            vk: b[2] as u16,
            down: b[1] != 0,
        }),
        _ => None,
    }
}

/// Zeiger-Flags für den Übergang des Stifts von `prev` nach `cur` (kann zwei Schritte
/// ergeben, z. B. Abheben und gleichzeitig die Reichweite verlassen).
pub fn pen_steps(prev: &Pen, cur: &Pen) -> Vec<u32> {
    let r = POINTER_FLAG_INRANGE;
    let c = POINTER_FLAG_INCONTACT;
    let mut v = Vec::new();
    match (prev.contact, cur.contact) {
        (false, true) => {
            if !prev.in_range {
                v.push(r | POINTER_FLAG_UPDATE); // erst „schwebt“, dann „berührt“
            }
            v.push(r | c | POINTER_FLAG_DOWN);
        }
        (true, true) => v.push(r | c | POINTER_FLAG_UPDATE),
        (true, false) => {
            v.push(r | POINTER_FLAG_UP);
            if !cur.in_range {
                v.push(POINTER_FLAG_UPDATE);
            }
        }
        (false, false) => {
            if cur.in_range {
                v.push(r | POINTER_FLAG_UPDATE);
            } else if prev.in_range {
                v.push(POINTER_FLAG_UPDATE); // Reichweite verlassen
            }
        }
    }
    v
}

/// Bildschirm-Lage (Hauptbildschirm = 0,0) → Lage relativ zum Desktop-Ursprung.
pub fn to_virtual(p: Placement, ox: i32, oy: i32) -> Placement {
    Placement {
        x: p.x - ox,
        y: p.y - oy,
        ..p
    }
}

/// Tablet-Koordinate (0..65535) → Bildschirm-Pixel des Tablet-Monitors.
pub fn map(x: u16, y: u16, a: &Placement) -> POINT {
    let span = |v: u16, len: u32| (v as i64 * (len.max(1) as i64 - 1) / 65535) as i32;
    POINT {
        x: a.x + span(x, a.width),
        y: a.y + span(y, a.height),
    }
}

fn pixel(x: u16, y: u16, a: &Placement) -> (i32, i32) {
    let p = map(x, y, a);
    (p.x, p.y)
}

/// Was Windows selbst an Touch-/Stift-Hardware meldet (für die Touch-Option: Erkennt
/// Windows durch unsere synthetischen Geräte einen Touch-Bildschirm?).
fn windows_view() -> String {
    use windows_sys::Win32::UI::Controls::POINTER_DEVICE_INFO;
    use windows_sys::Win32::UI::Input::Pointer::GetPointerDevices;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_DIGITIZER, SM_MAXIMUMTOUCHES,
    };
    let (bits, max) = unsafe { (GetSystemMetrics(SM_DIGITIZER), GetSystemMetrics(SM_MAXIMUMTOUCHES)) };
    let mut n = 0u32;
    let mut devices = Vec::new();
    if unsafe { GetPointerDevices(&mut n, std::ptr::null_mut()) } != 0 && n > 0 {
        let mut v: Vec<POINTER_DEVICE_INFO> = vec![unsafe { std::mem::zeroed() }; n as usize];
        if unsafe { GetPointerDevices(&mut n, v.as_mut_ptr()) } != 0 {
            v.truncate(n as usize);
            for d in &v {
                let len = d.productString.iter().position(|&c| c == 0).unwrap_or(0);
                let name = String::from_utf16_lossy(&d.productString[..len]);
                devices.push(format!(
                    "{} \"{}\" ({} contacts)",
                    device_type(d.pointerDeviceType),
                    name.trim(),
                    d.maxActiveContacts
                ));
            }
        }
    }
    let list = if devices.is_empty() { "none".to_string() } else { devices.join(", ") };
    format!("digitizer: {}, at most {max} fingers; pointer devices: {list}", digitizer_text(bits))
}

fn digitizer_text(bits: i32) -> String {
    const NAMES: [(i32, &str); 6] = [
        (0x01, "touch built in"),
        (0x02, "touch external"),
        (0x04, "pen built in"),
        (0x08, "pen external"),
        (0x40, "several fingers"),
        (0x80, "ready"),
    ];
    let parts: Vec<&str> = NAMES.iter().filter(|(b, _)| bits & b != 0).map(|(_, n)| *n).collect();
    if parts.is_empty() {
        "none".to_string()
    } else {
        parts.join(" + ")
    }
}

fn device_type(t: i32) -> &'static str {
    match t {
        1 => "pen (built in)",
        2 => "pen (external)",
        3 => "touch",
        4 => "touchpad",
        _ => "device",
    }
}

/// Liegt das Bild der Gegenstelle in der linken oberen Ecke (FFmpeg gfxcapture,
/// resize_mode=scale_aspect, setzt den Bildbereich nicht mittig) oder mittig?
const PICTURE_CENTERED: bool = false;

/// Hat die Windows-Auflösung ein anderes Seitenverhältnis als das Tablet (z. B. beim
/// Spiegeln eines 16:9-Bildschirms), zeigt das Tablet das Bild mit schwarzem Rand. Dann
/// gehört nur ein Teil der Tablet-Fläche zum Bild: Tablet-Koordinate (0..65535) auf
/// diesen Bildbereich umrechnen. Berührungen im Rand landen am nächsten Bildrand.
/// `tablet` und `monitor` sind Größen in Pixeln (Seitenverhältnis zählt).
pub fn fit_to_picture(x: u16, y: u16, tablet: (u32, u32), monitor: (u32, u32), centered: bool) -> (u16, u16) {
    let (tw, th) = (tablet.0 as f64, tablet.1 as f64);
    let (mw, mh) = (monitor.0 as f64, monitor.1 as f64);
    if tw <= 0.0 || th <= 0.0 || mw <= 0.0 || mh <= 0.0 {
        return (x, y);
    }
    // Anteil der Tablet-Fläche, den das Bild einnimmt (eine Seite ist immer 1)
    let scale = (tw / mw).min(th / mh);
    let (fw, fh) = (mw * scale / tw, mh * scale / th);
    // weniger als ein halbes Prozent Unterschied: Rundung (durch 8 teilbare Größen)
    if fw > 0.995 && fh > 0.995 {
        return (x, y);
    }
    let fit = |v: u16, f: f64| {
        let start = if centered { (1.0 - f) / 2.0 } else { 0.0 };
        let rel = (v as f64 / 65535.0 - start) / f;
        (rel.clamp(0.0, 1.0) * 65535.0).round() as u16
    };
    (fit(x, fw), fit(y, fh))
}

/// Takes INPUT messages and hands them to Windows (here or in admin.rs).
pub struct Receiver {
    vd: VirtualDisplay,
    tablet: (u32, u32),
    injector: Arc<Mutex<Slot>>,
    /// repeats what rests on the tablet; sleeps while nothing does
    repeater: Thread,
}

#[derive(Default)]
struct Slot {
    injector: Option<Injector>,
    over: bool,
}

// SAFETY: the device handles belong to the process, not to a thread, and are only used
// under the lock of the slot
unsafe impl Send for Slot {}

fn lock(m: &Mutex<Slot>) -> MutexGuard<'_, Slot> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Receiver {
    pub fn new(vd: VirtualDisplay, tablet: (u32, u32)) -> Self {
        let injector = Arc::new(Mutex::new(Slot::default()));
        let shared = injector.clone();
        let repeater = std::thread::spawn(move || loop {
            let mut slot = lock(&shared);
            if slot.over {
                return;
            }
            let resting = slot.injector.as_mut().is_some_and(Injector::repeat);
            drop(slot);
            if resting {
                std::thread::park_timeout(REPEAT / 2);
            } else {
                std::thread::park();
            }
        });
        Receiver { vd, tablet, injector, repeater: repeater.thread().clone() }
    }

    pub fn take(&mut self, p: &[u8], pressure: PenPressure, button: ButtonMode) {
        let Some(mut ev) = parse(p) else { return };
        if let Event::Pen(pen) = &mut ev {
            pen.pressure = pressure_curve(pen.pressure, pressure);
        }
        let mut slot = lock(&self.injector);
        let inj = slot.injector.get_or_insert_with(|| Injector::new(self.vd.clone(), self.tablet));
        inj.set_button_mode(button);
        let before = inj.resting();
        inj.handle(ev);
        if !before && inj.resting() {
            self.repeater.unpark();
        }
    }

    /// Alles loslassen, was gerade gedrückt ist.
    pub fn let_go(&mut self) {
        lock(&self.injector).injector = None;
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        *lock(&self.injector) = Slot { injector: None, over: true };
        self.repeater.unpark();
    }
}

/// A finger as Windows knows it: where it was last reported, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Contact {
    id: u8,
    at: (i32, i32),
}

type Frame = Vec<(Contact, u32)>;

const FINGER_DOWN: u32 = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT | POINTER_FLAG_DOWN;
const FINGER_RESTS: u32 = POINTER_FLAG_INRANGE | POINTER_FLAG_INCONTACT | POINTER_FLAG_UPDATE;
const FINGER_GONE: u32 = POINTER_FLAG_UP | POINTER_FLAG_CANCELED;

/// What Windows has to be told when `set` follows `known`, and the fingers it knows then.
///
/// A finger must be lifted exactly where it was last reported: otherwise Windows refuses the
/// message (error 87) and cancels all fingers. The tablet may have left out the last
/// movement, so it is made up for in a message of its own.
fn touch_frames(known: &[Contact], set: &[(Touch, (i32, i32))], guard: bool) -> (Vec<Frame>, Vec<Contact>) {
    let new = |id: u8| set.iter().find(|(t, _)| t.id == id);
    let late = known.iter().any(|k| new(k.id).is_some_and(|(t, at)| !t.down && !t.canceled && *at != k.at));
    let moved = |k: &Contact| match new(k.id) {
        Some((t, at)) if !t.canceled => Contact { id: k.id, at: *at },
        _ => *k,
    };
    let mut frames = Vec::new();
    if late {
        frames.push(known.iter().map(|k| (moved(k), FINGER_RESTS)).collect());
    }
    let (mut frame, mut next) = (Vec::new(), Vec::new());
    for k in known {
        let c = moved(k);
        match new(k.id) {
            Some((t, _)) if t.canceled => frame.push((c, FINGER_GONE)),
            Some((t, _)) if t.down => {
                frame.push((c, FINGER_RESTS));
                next.push(c);
            }
            Some(_) => frame.push((c, POINTER_FLAG_UP)),
            None => frame.push((c, FINGER_GONE)), // the tablet does not report it any more
        }
    }
    for (t, at) in set {
        // no new fingers while drawing (palm)
        if t.down && !t.canceled && !guard && !known.iter().any(|k| k.id == t.id) {
            let c = Contact { id: t.id, at: *at };
            frame.push((c, FINGER_DOWN));
            next.push(c);
        }
    }
    if !frame.is_empty() {
        frames.push(frame);
    }
    (frames, next)
}

/// Taste der Bildschirmtastatur, Format und Regeln wie in bridge/src/keys.rs:
/// `<Umschalttasten oder -> <Tastencode> <Zeichen oder 0>`.
fn read_key(line: &str) -> Option<(Vec<u16>, u16, Option<char>)> {
    let mut it = line.split(' ');
    let (mods, vk, code) = (it.next()?, it.next()?.parse::<u8>().ok()?, it.next()?.parse::<u32>().ok()?);
    if it.next().is_some() || !known_key(vk) {
        return None;
    }
    let mut held = Vec::new();
    for m in mods.chars().filter(|m| *m != '-') {
        held.push(match m {
            'c' => 17,
            'a' => 18,
            'w' => 91,
            's' => 16,
            _ => return None,
        });
    }
    let c = match code {
        0 => None,
        n => Some(char::from_u32(n).filter(|c| !c.is_control())?),
    };
    Some((held, vk as u16, c))
}

pub fn type_key(line: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::KEYEVENTF_UNICODE;
    let (mods, vk, c) = read_key(line).ok_or("strange key")?;
    let mut v = Vec::new();
    if let Some(c) = c {
        for unit in c.encode_utf16(&mut [0; 2]) {
            for up in [0, KEYEVENTF_KEYUP] {
                let mut i = key_input(0, true);
                i.Anonymous.ki.wScan = *unit;
                i.Anonymous.ki.dwFlags = KEYEVENTF_UNICODE | up;
                v.push(i);
            }
        }
    } else {
        v.extend(mods.iter().map(|m| key_input(*m, true)));
        v.extend([key_input(vk, true), key_input(vk, false)]);
        v.extend(mods.iter().rev().map(|m| key_input(*m, false)));
    }
    let n = unsafe { SendInput(v.len() as u32, v.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    if n == v.len() as u32 {
        Ok(())
    } else {
        Err(format!("key: {}", std::io::Error::last_os_error()))
    }
}

pub struct Injector {
    vd: VirtualDisplay,
    /// Größe des Tablet-Displays (für den Bildbereich, siehe `fit_to_picture`)
    tablet: (u32, u32),
    pen_dev: HSYNTHETICPOINTERDEVICE,
    touch_dev: HSYNTHETICPOINTERDEVICE,
    area: Option<Placement>,
    /// Zeitpunkt der letzten Abfrage (None = noch nie)
    area_at: Option<Instant>,
    pen: Pen,
    /// where the pen was last reported, in pixels
    pen_at: (i32, i32),
    button: PenButton,
    pen_seen: Option<Instant>,
    touches: Vec<Contact>,
    /// last message about a finger or the pen
    told: Instant,
    /// last news of the tablet about them
    heard: Instant,
    /// gedrückte Maustasten und Tasten (beim Trennen loslassen)
    buttons: u8,
    keys: Vec<u16>,
    errors: u32,
}

impl Injector {
    pub fn new(vd: VirtualDisplay, tablet: (u32, u32)) -> Self {
        let (pen_dev, touch_dev) = unsafe {
            (
                CreateSyntheticPointerDevice(PT_PEN, 1, POINTER_FEEDBACK_DEFAULT),
                CreateSyntheticPointerDevice(PT_TOUCH, MAX_TOUCH as u32, POINTER_FEEDBACK_DEFAULT),
            )
        };
        if pen_dev.is_null() || touch_dev.is_null() {
            crate::log!(
                "Touch/pen: Windows input device cannot be created ({})",
                std::io::Error::last_os_error()
            );
        } else {
            crate::log!("Touch/pen: input from the tablet is active");
            crate::log!("Touch/pen: Windows sees {}", windows_view());
        }
        Self::with(vd, tablet, pen_dev, touch_dev)
    }

    fn with(vd: VirtualDisplay, tablet: (u32, u32), pen_dev: HSYNTHETICPOINTERDEVICE, touch_dev: HSYNTHETICPOINTERDEVICE) -> Self {
        Injector {
            vd,
            tablet,
            pen_dev,
            touch_dev,
            area: None,
            area_at: None,
            pen: Pen::default(),
            pen_at: (0, 0),
            button: PenButton::new(),
            pen_seen: None,
            touches: Vec::new(),
            told: Instant::now(),
            heard: Instant::now(),
            buttons: 0,
            keys: Vec::new(),
            errors: 0,
        }
    }

    /// Lage des Tablet-Monitors in den Koordinaten der Eingabe-Schnittstelle; wird
    /// regelmäßig neu gelesen, falls du ihn verschiebst.
    ///
    /// Windows erwartet die Position hier relativ zur linken oberen Ecke des GESAMTEN
    /// Desktops (nicht des Hauptbildschirms). Liegt das Tablet links vom Hauptmonitor
    /// (x negativ), landeten Eingaben sonst außerhalb und wurden still verworfen.
    fn area(&mut self) -> Option<Placement> {
        if self
            .area_at
            .is_none_or(|t| t.elapsed() > Duration::from_millis(750))
        {
            let (ox, oy) = crate::display::virtual_origin();
            let next = crate::display::current_placement(&self.vd).map(|p| to_virtual(p, ox, oy));
            if next.is_none() && self.area.is_some() {
                crate::log!("Touch/pen: place of the tablet monitor unknown");
            }
            if next != self.area {
                if let Some(a) = next {
                    crate::log!(
                        "Touch/pen: tablet area {}x{} at {},{} (desktop origin {ox},{oy})",
                        a.width,
                        a.height,
                        a.x,
                        a.y
                    );
                    let (w, h) = (a.width, a.height);
                    if fit_to_picture(65535, 65535, self.tablet, (w, h), PICTURE_CENTERED) != (65535, 65535)
                        || fit_to_picture(0, 0, self.tablet, (w, h), PICTURE_CENTERED) != (0, 0)
                    {
                        crate::log!(
                            "Touch/pen: Windows resolution {w}x{h} does not match the shape of the tablet ({}x{}); picture with bars, input is converted to the picture",
                            self.tablet.0,
                            self.tablet.1
                        );
                    }
                }
            }
            self.area = next;
            self.area_at = Some(Instant::now());
        }
        self.area
    }

    pub fn handle(&mut self, mut ev: Event) {
        // Bild mit Rand (anderes Seitenverhältnis in Windows): auf den Bildbereich umrechnen
        if let Some(a) = self.area() {
            let fit = |x: &mut u16, y: &mut u16| {
                (*x, *y) = fit_to_picture(*x, *y, self.tablet, (a.width, a.height), PICTURE_CENTERED);
            };
            match &mut ev {
                Event::Pen(p) => fit(&mut p.x, &mut p.y),
                Event::Touch(v) => v.iter_mut().for_each(|t| fit(&mut t.x, &mut t.y)),
                Event::Mouse(m) => fit(&mut m.x, &mut m.y),
                Event::Key { .. } => {}
            }
        }
        if matches!(ev, Event::Pen(_) | Event::Touch(_)) {
            self.heard = Instant::now();
        }
        match ev {
            Event::Pen(p) => self.pen(p),
            Event::Touch(t) => self.touch(t),
            Event::Mouse(m) => self.mouse(m),
            Event::Key { vk, down } => self.key(vk, down),
        }
    }

    fn send(&mut self, inputs: &[INPUT]) {
        if inputs.is_empty() {
            return;
        }
        let n = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
        if n != inputs.len() as u32 {
            self.errors += 1;
            if self.errors <= 3 {
                crate::log!("Mouse/keyboard handed to Windows: {}", std::io::Error::last_os_error());
            }
        }
    }

    fn mouse(&mut self, m: Mouse) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN};
        let Some(a) = self.area() else { return };
        let at = map(m.x, m.y, &a);
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN)) };
        let mut v = vec![mouse_input(
            MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
            absolute(at.x, w),
            absolute(at.y, h),
            0,
        )];
        v.extend(button_steps(self.buttons, m.buttons).into_iter().map(|(f, d)| mouse_input(f, 0, 0, d)));
        if m.wheel != 0 {
            v.push(mouse_input(MOUSEEVENTF_WHEEL, 0, 0, m.wheel as i32));
        }
        if m.hwheel != 0 {
            v.push(mouse_input(MOUSEEVENTF_HWHEEL, 0, 0, m.hwheel as i32));
        }
        self.buttons = m.buttons;
        self.send(&v);
    }

    fn key(&mut self, vk: u16, down: bool) {
        self.keys.retain(|k| *k != vk);
        if down {
            self.keys.push(vk);
        }
        self.send(&[key_input(vk, down)]);
    }

    /// false = refused; Windows has then cancelled every contact of the device.
    fn inject(&mut self, dev: HSYNTHETICPOINTERDEVICE, info: &[POINTER_TYPE_INFO]) -> bool {
        if dev.is_null() || info.is_empty() {
            return true;
        }
        self.told = Instant::now();
        let mut tries = 0;
        let error = loop {
            if unsafe { InjectSyntheticPointerInput(dev, info.as_ptr(), info.len() as u32) } != 0 {
                return true;
            }
            let e = std::io::Error::last_os_error();
            // two messages within 0.1 ms: nothing is lost, the same one again
            if e.raw_os_error() != Some(ERROR_NOT_READY as i32) || tries == 5 {
                break e;
            }
            tries += 1;
            std::thread::sleep(Duration::from_micros(200));
        };
        self.errors += 1;
        if self.errors <= 10 {
            let what: Vec<String> = info
                .iter()
                .map(|i| {
                    // SAFETY: both kinds begin with the same POINTER_INFO
                    let p = unsafe { &i.Anonymous.touchInfo.pointerInfo };
                    format!("{}:{:x} at {},{}", p.pointerId, p.pointerFlags, p.ptPixelLocation.x, p.ptPixelLocation.y)
                })
                .collect();
            crate::log!("Touch/pen handed to Windows: {error} [{}]", what.join("; "));
        }
        false
    }

    /// Something touches the tablet, or the pen is near.
    fn resting(&self) -> bool {
        !self.touches.is_empty() || self.pen.in_range
    }

    /// Tells Windows again what rests on the tablet; false = nothing does.
    fn repeat(&mut self) -> bool {
        if self.resting() && self.heard.elapsed() > SILENCE {
            crate::log!("Touch/pen: no news of what rests on the tablet, let go");
            self.pen_away();
            self.cancel_touches();
        }
        if self.resting() && self.told.elapsed() >= REPEAT {
            if !self.touches.is_empty() {
                let frame = self.touches.iter().map(|c| (*c, FINGER_RESTS)).collect();
                self.fingers(frame);
            }
            if self.pen.in_range {
                let contact = if self.pen.contact { POINTER_FLAG_INCONTACT } else { 0 };
                let i = Self::pen_info(POINTER_FLAG_INRANGE | contact | POINTER_FLAG_UPDATE, &self.pen, self.pen_at);
                if !self.inject(self.pen_dev, &[i]) {
                    self.pen = Pen::default();
                }
            }
        }
        self.resting()
    }

    pub fn set_button_mode(&mut self, m: ButtonMode) {
        self.button.set_mode(m);
    }

    fn pen_info(flags: u32, cur: &Pen, (x, y): (i32, i32)) -> POINTER_TYPE_INFO {
        let mut pen_flags = 0;
        if cur.barrel {
            pen_flags |= PEN_FLAG_BARREL;
        }
        if cur.eraser {
            pen_flags |= PEN_FLAG_INVERTED;
            if flags & POINTER_FLAG_INCONTACT != 0 {
                pen_flags |= PEN_FLAG_ERASER;
            }
        }
        let mut pi: POINTER_TYPE_INFO = unsafe { std::mem::zeroed() };
        pi.r#type = PT_PEN;
        let p = unsafe { &mut pi.Anonymous.penInfo };
        p.pointerInfo.pointerType = PT_PEN;
        p.pointerInfo.pointerId = 0;
        p.pointerInfo.pointerFlags = flags;
        p.pointerInfo.ptPixelLocation = POINT { x, y };
        p.pointerInfo.historyCount = 1;
        p.penFlags = pen_flags;
        p.penMask = PEN_MASK_PRESSURE | PEN_MASK_TILT_X | PEN_MASK_TILT_Y;
        p.pressure = if flags & POINTER_FLAG_INCONTACT != 0 {
            (cur.pressure as u32).max(1)
        } else {
            0
        };
        p.tiltX = cur.tilt_x as i32;
        p.tiltY = cur.tilt_y as i32;
        pi
    }

    fn pen(&mut self, raw: Pen) {
        let Some(a) = self.area() else { return };
        // Stift kommt: liegende Finger (meist der Handballen) abbrechen
        if raw.in_range && !self.touches.is_empty() {
            self.cancel_touches();
        }
        if raw.in_range || raw.contact {
            self.pen_seen = Some(Instant::now());
        }
        let mut prev = self.pen;
        let shaped = self.button.shape(&prev, raw);
        let cur = shaped.pen;
        let mut infos = Vec::new();
        if shaped.right_tap {
            // Klick in der Luft: an der Stelle mit gedrückter Seitentaste kurz tippen –
            // genau das, was Windows sonst als Rechtsklick vom Stift kennt
            let at = self.pen_at;
            let tap = Pen {
                barrel: true,
                pressure: 512,
                ..prev
            };
            let r = POINTER_FLAG_INRANGE;
            infos.push(Self::pen_info(
                r | POINTER_FLAG_INCONTACT | POINTER_FLAG_DOWN,
                &tap,
                at,
            ));
            infos.push(Self::pen_info(r | POINTER_FLAG_UP, &tap, at));
        }
        if shaped.reenter {
            infos.push(Self::pen_info(POINTER_FLAG_UPDATE, &prev, self.pen_at));
            prev.in_range = false;
        }
        let pt = pixel(cur.x, cur.y, &a);
        // lifted somewhere else than last reported: see touch_frames
        if prev.contact && !cur.contact && pt != self.pen_at {
            infos.push(Self::pen_info(FINGER_RESTS, &prev, pt));
        }
        for flags in pen_steps(&prev, &cur) {
            infos.push(Self::pen_info(flags, &cur, pt));
        }
        // jeder Schritt einzeln (ein Stift = ein Zeiger pro Aufruf)
        let dev = self.pen_dev;
        let taken = infos.iter().all(|i| self.inject(dev, std::slice::from_ref(i)));
        // refused: Windows knows no pen now, the next message starts anew
        self.pen = if taken { cur } else { Pen::default() };
        self.pen_at = pt;
    }

    fn palm_guard(&self) -> bool {
        self.pen.in_range || self.pen_seen.is_some_and(|t| t.elapsed() < PALM_GUARD)
    }

    fn touch_info(c: &Contact, flags: u32) -> POINTER_TYPE_INFO {
        let mut pi: POINTER_TYPE_INFO = unsafe { std::mem::zeroed() };
        pi.r#type = PT_TOUCH;
        let ti = unsafe { &mut pi.Anonymous.touchInfo };
        ti.pointerInfo.pointerType = PT_TOUCH;
        ti.pointerInfo.pointerId = c.id as u32;
        ti.pointerInfo.pointerFlags = flags;
        ti.pointerInfo.ptPixelLocation = POINT { x: c.at.0, y: c.at.1 };
        ti.pointerInfo.historyCount = 1;
        ti.touchFlags = TOUCH_FLAG_NONE;
        ti.touchMask = TOUCH_MASK_NONE;
        pi
    }

    /// Refused: Windows knows no finger now, those still down are put down anew.
    fn fingers(&mut self, frame: Frame) -> bool {
        let infos: Vec<_> = frame.iter().map(|(c, flags)| Self::touch_info(c, *flags)).collect();
        let taken = self.inject(self.touch_dev, &infos);
        if !taken {
            self.touches.clear();
        }
        taken
    }

    fn touch(&mut self, set: Vec<Touch>) {
        let Some(a) = self.area() else { return };
        let set: Vec<_> = set.into_iter().map(|t| (t, pixel(t.x, t.y, &a))).collect();
        let (frames, next) = touch_frames(&self.touches, &set, self.palm_guard());
        if frames.into_iter().all(|f| self.fingers(f)) {
            self.touches = next;
        }
    }

    fn pen_away(&mut self) {
        if self.pen.in_range || self.pen.contact {
            let gone = Pen {
                in_range: false,
                contact: false,
                ..self.pen
            };
            self.pen(gone);
        }
    }

    fn cancel_touches(&mut self) {
        let frame = self.touches.iter().map(|c| (*c, FINGER_GONE)).collect();
        self.fingers(frame);
        self.touches.clear();
    }
}

impl Drop for Injector {
    fn drop(&mut self) {
        // Verbindung weg: nichts „gedrückt“ hängen lassen
        self.pen_away();
        self.cancel_touches();
        let mut up: Vec<INPUT> = button_steps(self.buttons, 0).into_iter().map(|(f, d)| mouse_input(f, 0, 0, d)).collect();
        up.extend(self.keys.iter().map(|k| key_input(*k, false)));
        self.send(&up);
        unsafe {
            if !self.pen_dev.is_null() {
                DestroySyntheticPointerDevice(self.pen_dev);
            }
            if !self.touch_dev.is_null() {
                DestroySyntheticPointerDevice(self.touch_dev);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hover(barrel: bool) -> Pen {
        Pen {
            in_range: true,
            barrel,
            x: 100,
            y: 200,
            ..Default::default()
        }
    }

    fn touching(barrel: bool) -> Pen {
        Pen {
            contact: true,
            pressure: 300,
            ..hover(barrel)
        }
    }

    #[test]
    fn side_button_right_click_in_the_air() {
        let mut b = PenButton::new();
        let mut seen = Pen::default();
        let mut feed = |b: &mut PenButton, p: Pen| {
            let s = b.shape(&seen, p);
            seen = s.pen;
            s
        };
        assert!(!feed(&mut b, hover(false)).right_tap);
        let s = feed(&mut b, hover(true));
        assert!(!s.right_tap && s.pen.barrel, "Taste geht weiter an Windows");
        assert!(feed(&mut b, hover(false)).right_tap, "Klick in der Luft");
        // halten und tippen: Windows macht den Rechtsklick selbst, kein zweiter
        feed(&mut b, hover(true));
        feed(&mut b, touching(true));
        feed(&mut b, hover(true));
        assert!(!feed(&mut b, hover(false)).right_tap);
        // Stift mit gedrückter Taste aus der Reichweite gezogen: nichts
        feed(&mut b, hover(true));
        assert!(!feed(&mut b, Pen::default()).right_tap);
    }

    #[test]
    fn side_button_as_eraser() {
        let mut b = PenButton::new();
        b.set_mode(ButtonMode::Eraser);
        let mut seen = Pen::default();
        let mut feed = |b: &mut PenButton, p: Pen| {
            let s = b.shape(&seen, p);
            seen = s.pen;
            s
        };
        let s = feed(&mut b, hover(false));
        assert!(!s.pen.eraser && !s.reenter);
        let s = feed(&mut b, hover(true));
        assert!(
            s.pen.eraser && !s.pen.barrel && s.reenter,
            "beim Schweben umschalten"
        );
        let s = feed(&mut b, touching(true));
        assert!(s.pen.eraser && !s.reenter);
        // Taste mitten im Strich losgelassen: Strich bleibt Radierer, auch beim Abheben
        let s = feed(&mut b, touching(false));
        assert!(s.pen.eraser && !s.reenter);
        let s = feed(&mut b, hover(false));
        assert!(s.pen.eraser && !s.reenter);
        let s = feed(&mut b, hover(false));
        assert!(!s.pen.eraser && s.reenter, "danach beim Schweben zurück");
        // Taste mitten im Strich gedrückt: Strich bleibt Stift
        feed(&mut b, touching(false));
        let s = feed(&mut b, touching(true));
        assert!(!s.pen.eraser && !s.pen.barrel);
    }

    #[test]
    fn parses_pen_and_touch() {
        let pen = [1, 3, 0x80, 0, 0x40, 0, 0x02, 0x00, 10, 0xF6];
        assert_eq!(
            parse(&pen),
            Some(Event::Pen(Pen {
                in_range: true,
                contact: true,
                barrel: false,
                eraser: false,
                x: 0x8000,
                y: 0x4000,
                pressure: 512,
                tilt_x: 10,
                tilt_y: -10,
            }))
        );
        let touch = [2, 1, 3, 1, 0, 10, 0, 20];
        assert_eq!(
            parse(&touch),
            Some(Event::Touch(vec![Touch {
                id: 3,
                down: true,
                canceled: false,
                x: 10,
                y: 20
            }]))
        );
        // genau so erzeugt von der Android-App (InputForwarder.penBytes, auf dem JVM geprüft)
        let from_app = [1, 3, 127, 255, 63, 255, 2, 0, 28, 0];
        match parse(&from_app) {
            Some(Event::Pen(p)) => {
                assert!(p.contact && p.in_range);
                assert_eq!(
                    (p.x, p.y, p.pressure, p.tilt_x, p.tilt_y),
                    (32767, 16383, 512, 28, 0)
                );
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(parse(&[2, 11]), None);
        assert_eq!(parse(&[2, 1, 12, 1, 0, 0, 0, 0]), None); // id zu groß
        assert_eq!(parse(&[1, 0, 0]), None);
        assert_eq!(parse(&[9]), None);
        assert_eq!(parse(&[]), None);
    }

    #[test]
    fn parses_mouse_and_keys() {
        // genau so erzeugt von der Android-App (InputTest.mouseAndKeys)
        assert_eq!(
            parse(&[3, 3, 127, 255, 0, 0, 255, 136, 0, 60]),
            Some(Event::Mouse(Mouse { buttons: 3, x: 32767, y: 0, wheel: -120, hwheel: 60 }))
        );
        assert_eq!(parse(&[4, 1, 65]), Some(Event::Key { vk: 65, down: true }));
        assert_eq!(parse(&[4, 0, 162]), Some(Event::Key { vk: 162, down: false }));
        assert_eq!(parse(&[4, 1, 255]), None);
        assert_eq!(parse(&[4, 1]), None);
        assert_eq!(parse(&[3, 1, 0]), None);
    }

    #[test]
    fn keys_of_the_screen_keyboard() {
        assert_eq!(read_key("- 65 1092"), Some((vec![], 65, Some('ф'))));
        assert_eq!(read_key("cs 67 0"), Some((vec![17, 16], 67, None)));
        for bad in ["", "- 65", "- 255 0", "- 300 0", "x 65 0", "- 65 10", "- 65 0 1", "- 65 55296"] {
            assert_eq!(read_key(bad), None, "{bad}");
        }
    }

    #[test]
    fn mouse_buttons_and_position() {
        assert_eq!(button_steps(0, 1), vec![(MOUSEEVENTF_LEFTDOWN, 0)]);
        assert_eq!(button_steps(3, 1), vec![(MOUSEEVENTF_RIGHTUP, 0)]);
        assert_eq!(button_steps(8, 16), vec![(MOUSEEVENTF_XUP, 1), (MOUSEEVENTF_XDOWN, 2)]);
        assert!(button_steps(5, 5).is_empty());
        // Windows rechnet v * Breite / 65536 zurück: jedes Pixel muss sich selbst treffen
        for len in [1024, 1920, 2560, 4480, 6400] {
            for px in [0, 1, len / 3, len / 2, len - 1] {
                assert_eq!(absolute(px, len) as i64 * len as i64 / 65536, px as i64, "{px}/{len}");
            }
        }
    }

    #[test]
    fn fingers_are_lifted_where_they_were() {
        let finger = |id, down, at| (Touch { id, down, canceled: false, x: 0, y: 0 }, at);
        let at = |id, at| Contact { id, at };
        // put down
        let (f, known) = touch_frames(&[], &[finger(0, true, (5, 5))], false);
        assert_eq!((f, &known[..]), (vec![vec![(at(0, (5, 5)), FINGER_DOWN)]], &[at(0, (5, 5))][..]));
        // lifted at the same spot: one message
        let (f, next) = touch_frames(&known, &[finger(0, false, (5, 5))], false);
        assert_eq!((f, next.len()), (vec![vec![(at(0, (5, 5)), POINTER_FLAG_UP)]], 0));
        // the last movement got lost: first there, then lifted
        let two = [at(0, (5, 5)), at(1, (9, 9))];
        let (f, next) = touch_frames(&two, &[finger(0, false, (7, 5)), finger(1, true, (9, 8))], false);
        assert_eq!(f, vec![
            vec![(at(0, (7, 5)), FINGER_RESTS), (at(1, (9, 8)), FINGER_RESTS)],
            vec![(at(0, (7, 5)), POINTER_FLAG_UP), (at(1, (9, 8)), FINGER_RESTS)],
        ]);
        assert_eq!(next, [at(1, (9, 8))]);
        // not reported any more, or cancelled: at the spot Windows knows
        let mut gone = finger(1, false, (1, 1));
        gone.0.canceled = true;
        let (f, next) = touch_frames(&two, &[gone], false);
        assert_eq!((f, next.len()), (vec![vec![(two[0], FINGER_GONE), (two[1], FINGER_GONE)]], 0));
        // palm while drawing, and lifting an unknown finger: nothing
        assert_eq!(touch_frames(&[], &[finger(0, true, (5, 5))], true), (vec![], vec![]));
        assert_eq!(touch_frames(&[], &[finger(0, false, (5, 5))], false), (vec![], vec![]));
    }

    #[test]
    fn silence_ends_a_touch() {
        // no devices: nothing reaches Windows
        let vd = VirtualDisplay { device_name: String::new(), description: String::new(), attached: false, mirrored: false };
        let mut i = Injector::with(vd, (100, 100), std::ptr::null_mut(), std::ptr::null_mut());
        i.touches = vec![Contact { id: 0, at: (5, 5) }];
        assert!(i.repeat(), "just heard of it");
        i.heard = Instant::now() - SILENCE - REPEAT;
        assert!(!i.repeat() && i.touches.is_empty());
    }

    #[test]
    fn pen_sequence() {
        let away = Pen::default();
        let hover = Pen {
            in_range: true,
            ..away
        };
        let down = Pen {
            contact: true,
            ..hover
        };
        let r = POINTER_FLAG_INRANGE;
        let c = POINTER_FLAG_INCONTACT;
        assert_eq!(pen_steps(&away, &hover), vec![r | POINTER_FLAG_UPDATE]);
        assert_eq!(pen_steps(&hover, &down), vec![r | c | POINTER_FLAG_DOWN]);
        assert_eq!(pen_steps(&down, &down), vec![r | c | POINTER_FLAG_UPDATE]);
        assert_eq!(pen_steps(&down, &hover), vec![r | POINTER_FLAG_UP]);
        assert_eq!(pen_steps(&hover, &away), vec![POINTER_FLAG_UPDATE]);
        assert_eq!(pen_steps(&away, &away), Vec::<u32>::new());
        // direkt aufgesetzt bzw. direkt weggezogen
        assert_eq!(
            pen_steps(&away, &down),
            vec![r | POINTER_FLAG_UPDATE, r | c | POINTER_FLAG_DOWN]
        );
        assert_eq!(
            pen_steps(&down, &away),
            vec![r | POINTER_FLAG_UP, POINTER_FLAG_UPDATE]
        );
    }

    #[test]
    fn left_monitor_becomes_positive() {
        // Tablet links vom Hauptmonitor: Desktop beginnt bei x = -2000
        let tablet = Placement {
            x: -2000,
            y: 240,
            width: 2000,
            height: 1200,
        };
        let v = to_virtual(tablet, -2000, 0);
        assert_eq!((v.x, v.y), (0, 240));
        let p = map(65535, 0, &v);
        assert_eq!((p.x, p.y), (1999, 240));
    }

    #[test]
    fn maps_to_monitor() {
        let a = Placement {
            x: -2000,
            y: 120,
            width: 2000,
            height: 1200,
        };
        let p = map(0, 0, &a);
        assert_eq!((p.x, p.y), (-2000, 120));
        let p = map(65535, 65535, &a);
        assert_eq!((p.x, p.y), (-1, 1319));
    }

    #[test]
    fn picture_with_border() {
        let tab = (2560, 1600);
        // gleiches Seitenverhältnis (auch kleinere Windows-Auflösung): unverändert
        assert_eq!(fit_to_picture(1234, 4321, tab, (2560, 1600), false), (1234, 4321));
        assert_eq!(fit_to_picture(1234, 4321, tab, (2048, 1280), false), (1234, 4321));
        // durch 8 teilbare Größen weichen minimal ab – zählt nicht als Rand
        assert_eq!(fit_to_picture(1234, 4321, (2000, 1200), (1600, 962), false), (1234, 4321));
        // gespiegelter 16:9-Bildschirm: Bild 2560x1440 oben, unten 160 px Rand
        let m = (1920, 1080);
        assert_eq!(fit_to_picture(0, 0, tab, m, false), (0, 0));
        assert_eq!(fit_to_picture(65535, 0, tab, m, false), (65535, 0));
        // Unterkante des Bildes (1440/1600 der Höhe) = unterste Bildzeile
        let bottom = (65535.0 * 1440.0 / 1600.0) as u16;
        assert!(fit_to_picture(0, bottom, tab, m, false).1 >= 65534);
        // im Rand: am Bildrand festhalten
        assert_eq!(fit_to_picture(0, 65535, tab, m, false).1, 65535);
        // Mitte des Bildes
        let mid = (65535.0 * 720.0 / 1600.0) as u16;
        assert!((fit_to_picture(0, mid, tab, m, false).1 as i32 - 32767).abs() < 40);
        // mittig ausgerichtet: oben und unten je 80 px Rand
        let top = (65535.0 * 80.0 / 1600.0) as u16;
        assert_eq!(fit_to_picture(0, top, tab, m, true).1, 0);
        assert_eq!(fit_to_picture(0, 0, tab, m, true).1, 0);
        // Hochformat in Windows, Tablet quer: Bild links, rechts Rand
        let (x, y) = fit_to_picture(65535, 65535, tab, (1600, 2560), false);
        assert_eq!((x, y), (65535, 65535));
        let edge = (65535.0 * 1000.0 / 2560.0) as u16; // 1600*1600/2560 = 1000 px breit
        assert!(fit_to_picture(edge, 0, tab, (1600, 2560), false).0 >= 65530);
    }

    #[test]
    fn digitizer_bits_readable() {
        assert_eq!(digitizer_text(0), "none");
        assert_eq!(digitizer_text(0xC1), "touch built in + several fingers + ready");
        assert_eq!(digitizer_text(0x0A), "touch external + pen external");
    }

    #[test]
    fn pressure_curves() {
        for c in [PenPressure::Linear, PenPressure::Soft, PenPressure::Hard] {
            assert_eq!(pressure_curve(0, c), 0);
            assert_eq!(pressure_curve(1024, c), 1024);
            assert!(pressure_curve(1, c) >= 1);
        }
        assert_eq!(pressure_curve(512, PenPressure::Linear), 512);
        assert!(pressure_curve(256, PenPressure::Soft) > 256);
        assert!(pressure_curve(256, PenPressure::Hard) < 256);
        // stetig steigend
        let mut last = 0;
        for p in 0..=1024 {
            let v = pressure_curve(p, PenPressure::Hard);
            assert!(v >= last);
            last = v;
        }
    }
}
