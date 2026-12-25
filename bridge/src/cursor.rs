//! Keeps the mouse pointer off the tablet while it is used with fingers or the pen.
//!
//! Windows moves the pointer to every touch and hides it. The slightest movement of the real
//! mouse shows it again: it then sits on the tablet and jumps after each touch. So: remember
//! where the mouse was before the touch, and when the pointer shows up at the touched spot,
//! put it back there. A pointer that Windows hides properly is left alone (moving it would
//! close menus that opened under the finger), and so is one that is really being moved.
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

const T_INPUT: u8 = 0x08;
/// this long after the last contact a gesture (double tap included) is over
const QUIET: Duration = Duration::from_millis(300);
/// movement below this is a jolt of the desk, not the hand on the mouse
const JOLT: i32 = 12;

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
struct CursorInfo {
    size: u32,
    flags: u32,
    cursor: isize,
    pos: Point,
}

#[link(name = "user32")]
extern "system" {
    fn GetCursorInfo(i: *mut CursorInfo) -> i32;
    fn SetCursorPos(x: i32, y: i32) -> i32;
    fn MonitorFromPoint(p: Point, flags: u32) -> isize;
    fn GetSystemMetrics(i: i32) -> i32;
    fn SetProcessDpiAwarenessContext(v: isize) -> i32;
}

struct State {
    /// where the mouse was before the tablet was touched
    home: Option<Point>,
    /// something touches the tablet (or the pen is near)
    active: bool,
    since: Instant,
    /// the pointer lies where the last touch left it
    parked: Option<Point>,
    waiting: bool,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn state() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Pointer position and whether it is drawn.
fn pointer() -> Option<(Point, bool)> {
    let mut i = CursorInfo { size: std::mem::size_of::<CursorInfo>() as u32, flags: 0, cursor: 0, pos: Point::default() };
    // SAFETY: `i` is a CURSORINFO with its size filled in
    (unsafe { GetCursorInfo(&mut i) } != 0).then_some((i.pos, i.flags == 1))
}

fn monitor(p: Point) -> isize {
    // SAFETY: no pointers involved; 2 = nearest monitor
    unsafe { MonitorFromPoint(p, 2) }
}

/// Real pixels on every monitor, whatever its scaling.
pub fn init() {
    // SAFETY: plain call; -4 = per monitor aware V2
    unsafe { SetProcessDpiAwarenessContext(-4) };
}

/// A message from the tablet, seen before Windows gets it.
fn input(active: bool) {
    let mut g = state();
    let s = g.get_or_insert(State { home: None, active: false, since: Instant::now(), parked: None, waiting: false });
    // a new gesture: the pointer is where the mouse left it, unless it still lies at the last touch
    if active && !s.active && !s.waiting && s.parked.is_none() {
        s.home = pointer().map(|p| p.0);
    }
    s.active = active;
    s.since = Instant::now();
    s.waiting = true;
}

/// Called a few times a second.
pub fn tick() {
    let mut g = state();
    let Some(s) = g.as_mut() else { return };
    if s.active || s.since.elapsed() < QUIET {
        return;
    }
    if !s.waiting && s.parked.is_none() {
        return;
    }
    let Some((pos, visible)) = pointer() else { return };
    if s.waiting {
        s.waiting = false;
        // programs with touch support of their own leave the pointer where it was
        s.parked = (s.home != Some(pos)).then_some(pos);
    }
    let Some(spot) = s.parked else { return };
    if (pos.x - spot.x).abs() > JOLT || (pos.y - spot.y).abs() > JOLT {
        s.parked = None; // the mouse is in use
        return;
    }
    if !visible {
        return;
    }
    s.parked = None;
    let Some(home) = s.home else { return };
    let to = target(home, monitor(home), monitor(pos), monitor(Point::default()), middle());
    // SAFETY: plain call
    unsafe { SetCursorPos(to.x, to.y) };
}

/// Middle of the primary monitor; its corner is always 0,0.
fn middle() -> Point {
    // SAFETY: plain calls; 0 and 1 are its width and height
    unsafe { Point { x: GetSystemMetrics(0) / 2, y: GetSystemMetrics(1) / 2 } }
}

/// Back where the mouse was. Was that on the tablet too, then to the PC's own screen; with
/// mirrored screens there is only one, and the old place is right.
fn target(home: Point, home_on: isize, tablet: isize, primary: isize, middle: Point) -> Point {
    if home_on == tablet && tablet != primary {
        middle
    } else {
        home
    }
}

/// Reads along in the stream from the tablet and picks out the input messages:
/// `[type][length u32][payload]`, payload 1 = pen (flags), 2 = fingers.
#[derive(Default)]
pub struct Tap {
    head: Vec<u8>,
    left: usize,
    body: Option<Vec<u8>>,
}

impl Tap {
    pub fn see(&mut self, data: &[u8]) {
        self.scan(data, &mut input);
    }

    fn scan(&mut self, mut data: &[u8], found: &mut dyn FnMut(bool)) {
        while !data.is_empty() {
            if self.left == 0 {
                self.head.push(data[0]);
                data = &data[1..];
                if self.head.len() == 5 {
                    self.left = u32::from_be_bytes([self.head[1], self.head[2], self.head[3], self.head[4]]) as usize;
                    self.body = (self.head[0] == T_INPUT && self.left <= 128).then(Vec::new);
                    self.head.clear();
                }
                continue;
            }
            let n = self.left.min(data.len());
            if let Some(b) = &mut self.body {
                b.extend_from_slice(&data[..n]);
            }
            self.left -= n;
            data = &data[n..];
            if self.left == 0 {
                if let Some(active) = self.body.take().and_then(|b| touching(&b)) {
                    found(active);
                }
            }
        }
    }
}

fn touching(b: &[u8]) -> Option<bool> {
    match (b.first()?, b.get(1)?) {
        (1, flags) => Some(flags & 3 != 0),
        (2, n) => Some(b[2..].chunks_exact(6).take(*n as usize).any(|f| f[1] & 1 != 0)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(t: u8, body: &[u8]) -> Vec<u8> {
        let mut v = vec![t];
        v.extend((body.len() as u32).to_be_bytes());
        v.extend(body);
        v
    }

    #[test]
    fn finds_input_however_the_stream_is_cut() {
        let mut s = frame(0x0A, &[0; 8]); // pong
        s.extend(frame(T_INPUT, &[2, 1, 0, 1, 0, 0, 0, 0])); // finger down
        s.extend(frame(0x14, &[8; 300])); // camera data that looks like input
        s.extend(frame(0x0A, &[])); // empty payload
        s.extend(frame(T_INPUT, &[2, 1, 0, 0, 0, 0, 0, 0])); // finger up
        s.extend(frame(T_INPUT, &[1, 1, 0, 0, 0, 0, 0, 0, 0, 0])); // pen near
        s.extend(frame(T_INPUT, &[1, 0, 0, 0, 0, 0, 0, 0, 0, 0])); // pen gone
        for size in [1, 2, 3, 7, 64, s.len()] {
            let (mut tap, mut seen) = (Tap::default(), Vec::new());
            for part in s.chunks(size) {
                tap.scan(part, &mut |a| seen.push(a));
            }
            assert_eq!(seen, [true, false, true, false], "parts of {size}");
        }
    }

    #[test]
    fn goes_back_to_the_pc() {
        let (home, mid) = (Point { x: 5, y: 6 }, Point { x: 960, y: 540 });
        assert_eq!(target(home, 1, 2, 1, mid), home); // mouse was on the PC
        assert_eq!(target(home, 2, 2, 1, mid), mid); // mouse was on the tablet
        assert_eq!(target(home, 1, 1, 1, mid), home); // mirrored
    }
}
