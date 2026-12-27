//! Where a widget stands on the panel: on a page of its own or as a block between those of PhoneBox.
//! A page is a grid of 12 x 6; one with `upright` has a second arrangement of 6 x 12 for a tablet
//! that is held upright.
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};

/// Smaller ones can be made in the editor of the panel, but nothing useful fits.
const MIN: (i64, i64) = (3, 2);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    x: i64,
    y: i64,
    w: i64,
    h: i64,
}

impl Rect {
    fn of(v: &Value) -> Option<Self> {
        let n = |k: &str| v[k].as_i64();
        Some(Self { x: n("x")?, y: n("y")?, w: n("w")?, h: n("h")? }).filter(|r| r.x >= 0 && r.y >= 0 && r.w > 0 && r.h > 0)
    }

    fn put(self, v: &mut Value) {
        for (k, n) in [("x", self.x), ("y", self.y), ("w", self.w), ("h", self.h)] {
            v[k] = n.into();
        }
    }

    fn meets(self, o: Self) -> bool {
        self.x < o.x + o.w && o.x < self.x + self.w && self.y < o.y + o.h && o.y < self.y + self.h
    }

    /// Two halves, the first one stays. `cell`: width and height of a cell on the screen.
    fn halves(self, cell: (i64, i64)) -> Option<(Self, Self)> {
        let beside = (self.w / 2 >= MIN.0).then(|| {
            let w = self.w / 2;
            (Self { w: self.w - w, ..self }, Self { x: self.x + self.w - w, w, ..self })
        });
        let below = (self.h / 2 >= MIN.1).then(|| {
            let h = self.h / 2;
            (Self { h: self.h - h, ..self }, Self { y: self.y + self.h - h, h, ..self })
        });
        if self.w * cell.0 > self.h * cell.1 { beside.or(below) } else { below.or(beside) }
    }

    /// Both together, if that is a rectangle again.
    fn with(self, o: Self) -> Option<Self> {
        if self.x == o.x && self.w == o.w && (self.y + self.h == o.y || o.y + o.h == self.y) {
            return Some(Self { y: self.y.min(o.y), h: self.h + o.h, ..self });
        }
        if self.y == o.y && self.h == o.h && (self.x + self.w == o.x || o.x + o.w == self.x) {
            return Some(Self { x: self.x.min(o.x), w: self.w + o.w, ..self });
        }
        None
    }
}

/// The two arrangements: size of the grid, size of a cell, where the place of a block is written.
const LYING: ((i64, i64), (i64, i64)) = ((12, 6), (95, 118));
const UPRIGHT: ((i64, i64), (i64, i64)) = ((6, 12), (118, 95));

/// The largest free place, wide ones first.
fn free(taken: &[Rect], (cols, rows): (i64, i64)) -> Option<Rect> {
    let mut best: Option<Rect> = None;
    for y in 0..rows {
        for x in 0..cols {
            for h in MIN.1..=rows - y {
                for w in (MIN.0..=cols - x).rev() {
                    let r = Rect { x, y, w, h };
                    if best.is_none_or(|b| w * h > b.w * b.h) && !taken.iter().any(|t| t.meets(r)) {
                        best = Some(r);
                    }
                }
            }
        }
    }
    best
}

fn blocks(page: &Value) -> &[Value] {
    page["widgets"].as_array().map_or(&[], Vec::as_slice)
}

/// Puts `block` on the page: into the free place, or into half of the block `beside`.
pub fn add(page: &mut Value, mut block: Value, beside: Option<&str>) -> Result<()> {
    let upright = page["upright"] == true;
    match beside {
        None => {
            let taken = |f: fn(&Value) -> &Value| blocks(page).iter().filter_map(|w| Rect::of(f(w))).collect::<Vec<_>>();
            free(&taken(|w| w), LYING.0).context(crate::widget::say("На этой странице нет свободного места", "There is no room on this page"))?.put(&mut block);
            if upright {
                // no room there: PhoneBox finds a place itself
                if let Some(r) = free(&taken(|w| &w["upright"]), UPRIGHT.0) {
                    block["upright"] = json!({});
                    r.put(&mut block["upright"]);
                }
            }
        }
        Some(id) => {
            let all = page["widgets"].as_array_mut().context("page without blocks")?;
            let other = all.iter_mut().find(|w| w["id"] == id).context("no such block")?;
            let small = crate::widget::say("Этот блок слишком мал, чтобы делить его пополам", "This block is too small to share");
            let (stays, new) = Rect::of(other).and_then(|r| r.halves(LYING.1)).context(small)?;
            stays.put(other);
            new.put(&mut block);
            if let Some((stays, new)) = Rect::of(&other["upright"]).filter(|_| upright).and_then(|r| r.halves(UPRIGHT.1)) {
                stays.put(&mut other["upright"]);
                block["upright"] = json!({});
                new.put(&mut block["upright"]);
            }
        }
    }
    page["widgets"].as_array_mut().context("page without blocks")?.push(block);
    Ok(())
}

/// Takes the block off the page; a neighbour that fits gets its place.
pub fn take(page: &mut Value, id: &str) -> Result<Value> {
    let all = page["widgets"].as_array_mut().context("page without blocks")?;
    let at = all.iter().position(|w| w["id"] == id).context("no such block")?;
    let gone = all.remove(at);
    let (lying, upright) = (Rect::of(&gone), Rect::of(&gone["upright"]));
    // the last one first: a block that was divided stands before the one that came. In both
    // arrangements or in none, or one of them would have a hole that the other has not.
    let grown = all.iter_mut().rev().find_map(|w| {
        let a = Rect::of(w)?.with(lying?)?;
        let b = match upright {
            Some(u) => Some(Rect::of(&w["upright"])?.with(u)?),
            None => None,
        };
        Some((w, a, b))
    });
    if let Some((w, a, b)) = grown {
        a.put(w);
        if let Some(b) = b {
            b.put(&mut w["upright"]);
        }
    }
    Ok(gone)
}

/// The pages for the map in the window.
pub fn map(cfg: &Value) -> Result<Value> {
    let Some(pages) = cfg["pages"].as_array() else { bail!("config.json: pages") };
    Ok(pages.iter().filter(|p| p["id"] != crate::discord::HELPER).map(|p| {
        let blocks: Vec<Value> = blocks(p).iter().filter_map(|w| {
            let r = Rect::of(w)?;
            Some(json!({ "id": w["id"], "type": w["type"], "x": r.x, "y": r.y, "w": r.w, "h": r.h, "divides": r.halves(LYING.1).is_some() }))
        }).collect();
        let taken: Vec<Rect> = self::blocks(p).iter().filter_map(Rect::of).collect();
        json!({ "id": p["id"], "title": p["title"], "enabled": p["enabled"] != false, "room": free(&taken, LYING.0).is_some(), "blocks": blocks })
    }).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> Value {
        json!({ "id": "home", "upright": true, "widgets": [
            { "id": "clock", "x": 0, "y": 0, "w": 5, "h": 3, "upright": { "x": 0, "y": 0, "w": 6, "h": 2 } },
            { "id": "media", "x": 0, "y": 3, "w": 5, "h": 3, "upright": { "x": 0, "y": 9, "w": 6, "h": 3 } },
            { "id": "ai", "x": 5, "y": 0, "w": 7, "h": 6, "upright": { "x": 0, "y": 2, "w": 6, "h": 7 } },
        ] })
    }

    fn rects(p: &Value, upright: bool) -> Vec<Rect> {
        blocks(p).iter().filter_map(|w| Rect::of(if upright { &w["upright"] } else { w })).collect()
    }

    #[test]
    fn shares_a_block_and_gives_it_back() {
        let mut p = page();
        add(&mut p, json!({ "id": "new" }), Some("ai")).unwrap();
        for up in [false, true] {
            let all = rects(&p, up);
            assert_eq!((all.len(), all.iter().map(|r| r.w * r.h).sum::<i64>()), (4, 72), "nothing lost, {all:?}");
            assert!(all.iter().enumerate().all(|(i, a)| all[i + 1..].iter().all(|b| !a.meets(*b))), "{all:?}");
        }
        assert_eq!(take(&mut p, "new").unwrap()["id"], "new");
        assert_eq!(p, page());
        // 5 x 3 cannot be divided into halves of 3 x 2
        assert!(add(&mut p, json!({ "id": "new" }), Some("clock")).is_err());
        assert!(add(&mut p, json!({ "id": "new" }), Some("nobody")).is_err());
        assert_eq!(p, page(), "a refusal changes nothing");
    }

    #[test]
    fn finds_the_free_place() {
        let mut p = page();
        assert!(add(&mut p, json!({ "id": "new" }), None).is_err());
        take(&mut p, "ai").unwrap();
        add(&mut p, json!({ "id": "new" }), None).unwrap();
        let new = &blocks(&p)[2];
        assert_eq!(Rect::of(new), Some(Rect { x: 5, y: 0, w: 7, h: 6 }));
        assert_eq!(Rect::of(&new["upright"]), Some(Rect { x: 0, y: 2, w: 6, h: 7 }));
        let mut empty = json!({ "widgets": [] });
        add(&mut empty, json!({ "id": "new" }), None).unwrap();
        assert_eq!(blocks(&empty)[0], json!({ "id": "new", "x": 0, "y": 0, "w": 12, "h": 6 }));
    }

    #[test]
    fn strange_pages_do_no_harm() {
        let cfg = json!({ "pages": [{ "id": "a" }, { "id": "b", "widgets": [{ "id": "x" }, { "id": "y", "x": -1, "y": 0, "w": 3, "h": 3 }] }] });
        assert_eq!(map(&cfg).unwrap()[1]["blocks"], json!([]));
        assert!(map(&json!({})).is_err());
    }
}
