//! Canvas notes and the minimap, apart from drawing: the notes the core keeps with the board ({id, x, y, text}, world
//! px) and how the minimap maps the board onto its little box and back.

use serde_json::Value;

use super::geom::{P, Rect};

/// A note's width, and its height before its text makes it taller (world px).
pub const NOTE_W: f32 = 220.0;
pub const NOTE_H: f32 = 76.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: String,
    pub x: f32,
    pub y: f32,
    pub text: String,
}

/// The notes in the core's canvas message.
pub fn from_json(canvas: &Value) -> Vec<Note> {
    canvas["notes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|n| {
            let id = n["id"].as_str().filter(|s| !s.is_empty())?;
            let f = |k: &str| n[k].as_f64().unwrap_or(0.0) as f32;
            Some(Note { id: id.into(), x: f("x"), y: f("y"), text: n["text"].as_str().unwrap_or("").into() })
        })
        .collect()
}

/// The minimap's size on screen and how much room it leaves around the board (world px).
pub const MAP_W: f32 = 200.0;
pub const MAP_H: f32 = 140.0;
const ROOM: f32 = 200.0;
/// what is left free around the map: its corners are round, and what is drawn is cut off square
pub const MAP_EDGE: f32 = 4.0;
/// A board too large for this scale (a block is about 10 px wide at it) does not show whole.
const LEAST: f32 = 0.04;
/// how many times as wide and high as the view the map is then, at least
const AROUND: f32 = 3.0;

/// The board as the minimap shows it, whole or around the view: the world box it covers and the scale onto its
/// `MAP_W`×`MAP_H` box (centred in it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Map {
    world: Rect,
    scale: f32,
    off: P,
}

impl Map {
    /// The map of `items` (blocks, notes, zones) and the part of the board in view; None with nothing on the board.
    pub fn new(items: &[Rect], visible: Rect) -> Option<Map> {
        let first = *items.first()?;
        let world = items.iter().fold(first, |a, r| a.union(r)).inflate(ROOM).union(&visible);
        let (w, h) = (MAP_W - 2.0 * MAP_EDGE, MAP_H - 2.0 * MAP_EDGE);
        let fit = |by_w: f32, by_h: f32| (w / by_w).min(h / by_h);
        let near = fit(visible.w * AROUND, visible.h * AROUND).min(LEAST);
        let scale = fit(world.w, world.h).max(near);
        // (around the view, but not past the board's end)
        let part = |from: f32, long: f32, seen: f32, room: f32| {
            let shown = (room / scale).min(long);
            // (not `clamp`: rounding may put the end a little before the beginning, and that panics)
            ((seen - shown / 2.0).min(from + long - shown).max(from), shown)
        };
        let (x, wide) = part(world.x, world.w, visible.x + visible.w / 2.0, w);
        let (y, high) = part(world.y, world.h, visible.y + visible.h / 2.0, h);
        let world = Rect::new(x, y, wide, high);
        let off = ((MAP_W - world.w * scale) / 2.0, (MAP_H - world.h * scale) / 2.0);
        Some(Map { world, scale, off })
    }

    /// a world box -> the map's box (px from the map's corner)
    pub fn to_map(self, r: &Rect) -> Rect {
        Rect::new(
            (r.x - self.world.x) * self.scale + self.off.0,
            (r.y - self.world.y) * self.scale + self.off.1,
            r.w * self.scale,
            r.h * self.scale,
        )
    }

    /// a point on the map (px from its corner) -> the world point under it
    pub fn to_world(self, p: P) -> P {
        ((p.0 - self.off.0) / self.scale + self.world.x, (p.1 - self.off.1) / self.scale + self.world.y)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn notes_without_an_id_are_left_out() {
        let c = json!({"notes": [{"id": "a", "x": 10, "y": -5.5, "text": "hi\nthere"}, {"x": 1}, {"id": ""}]});
        let n = from_json(&c);
        assert_eq!(n, vec![Note { id: "a".into(), x: 10.0, y: -5.5, text: "hi\nthere".into() }]);
        assert!(from_json(&json!({})).is_empty());
    }

    #[test]
    fn the_map_fits_the_board_and_reads_back() {
        let items = [Rect::new(0.0, 0.0, 400.0, 100.0), Rect::new(600.0, 200.0, 200.0, 100.0)];
        let m = Map::new(&items, Rect::new(0.0, 0.0, 100.0, 100.0)).unwrap();
        // the board with room: -200..1000 × -200..500 (1200 × 700), centred up and down
        let all = m.to_map(&Rect::new(-200.0, -200.0, 1200.0, 700.0));
        assert!(
            (all.w - MAP_W + 2.0 * MAP_EDGE).abs() < 0.01
                && all.h <= MAP_H
                && (all.y * 2.0 + all.h - MAP_H).abs() < 0.01
        );
        let w = m.to_world((all.x + all.w / 2.0, all.y + all.h / 2.0));
        assert!((w.0 - 400.0).abs() < 0.01 && (w.1 - 150.0).abs() < 0.01);
        // (what is in view stays on the map even far away)
        let far = Map::new(&items, Rect::new(5000.0, 0.0, 100.0, 100.0)).unwrap();
        assert!(far.to_map(&Rect::new(5000.0, 0.0, 100.0, 100.0)).x + 0.01 >= 0.0);
        assert!(Map::new(&[], Rect::new(0.0, 0.0, 1.0, 1.0)).is_none());
    }

    #[test]
    fn of_a_large_board_the_map_shows_what_is_around_the_view() {
        let ends = [Rect::new(0.0, 0.0, 240.0, 100.0), Rect::new(1e6, 1e6, 240.0, 100.0)];
        let on = |m: &Map, r: &Rect| {
            let r = m.to_map(r);
            r.x > -0.1 && r.y > -0.1 && r.x + r.w < MAP_W + 0.1 && r.y + r.h < MAP_H + 0.1
        };
        // in the middle of nowhere: the view in the middle, a third of the map or less
        let view = Rect::new(5e5, 5e5, 2000.0, 1000.0);
        let m = Map::new(&ends, view).unwrap();
        let v = m.to_map(&view);
        assert!((v.x + v.w / 2.0 - MAP_W / 2.0).abs() < 0.5 && (v.y + v.h / 2.0 - MAP_H / 2.0).abs() < 0.5);
        assert!(v.w > 50.0 && v.w <= MAP_W / AROUND && !on(&m, &ends[0]) && !on(&m, &ends[1]));
        // at an end: no farther than the board goes
        let view = Rect::new(-100.0, -100.0, 2000.0, 1000.0);
        let m = Map::new(&ends, view).unwrap();
        assert!(on(&m, &ends[0]) && (m.to_map(&Rect::new(-ROOM, -ROOM, 1.0, 1.0)).x - MAP_EDGE).abs() < 0.01);
        // a board that shows well whole does, however near the view is; and it is one with the larger ones
        let whole = |w: f32, view: Rect| {
            let items = [ends[0], Rect::new(w, 0.0, 240.0, 100.0)];
            let m = Map::new(&items, view).unwrap();
            (on(&m, &items[0]) && on(&m, &items[1]), m.scale)
        };
        let close = Rect::new(0.0, 0.0, 200.0, 100.0);
        assert!(whole(4000.0, close).0 && !whole(6000.0, close).0);
        assert!((whole(4155.0, close).1 - whole(4165.0, close).1).abs() < 1e-3);
        // (any size and place: rounding does not matter)
        for i in 0..20_000 {
            let n = |k: u32| (i * k % 9973) as f32 * 1.37;
            let far = Rect::new(n(31) - 5000.0, n(17) - 4000.0, 240.0, 100.0);
            let view = Rect::new(n(7) - 6000.0, n(13) - 6000.0, n(3) + 10.0, n(5) + 10.0);
            assert!(Map::new(&[ends[0], far], view).unwrap().scale > 0.0);
        }
        // seen from afar: more than that
        assert!(whole(6000.0, Rect::new(0.0, 0.0, 3000.0, 1500.0)).0);
    }
}
