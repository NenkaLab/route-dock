//! Where something is on the canvas, as it is shown and typed: a chunk (whole numbers, 0 / 0 in the middle) and the
//! place in it, in cells of the grid from its middle. The board itself keeps plain world units: links and groups go
//! from chunk to chunk.

use super::{
    board::GRID,
    geom::{P, Rect},
};

/// a chunk's side, in world units
pub const CHUNK: f32 = 16.0 * GRID;
/// the last chunk each way
const LAST: i32 = 5000;
/// Where the canvas ends each way. An f32 is still good to an eighth of a unit there.
pub const BORDER: f32 = (LAST as f32 + 0.5) * CHUNK;

/// All of the canvas.
pub fn all() -> Rect {
    Rect::new(-BORDER, -BORDER, 2.0 * BORDER, 2.0 * BORDER)
}

pub fn inside(p: P) -> P {
    (p.0.clamp(-BORDER, BORDER), p.1.clamp(-BORDER, BORDER))
}

/// How much of `by` the box `r` can move without leaving the canvas.
pub fn held(r: &Rect, by: P) -> P {
    let one = |from: f32, len: f32, by: f32| {
        let (back, on) = (-BORDER - from, BORDER - from - len);
        // (one that is out already may come back)
        by.clamp(back.min(0.0), on.max(0.0))
    };
    (one(r.x, r.w, by.0), one(r.y, r.h, by.1))
}

fn split(v: f32) -> (i32, f64) {
    let (v, side) = (f64::from(v), f64::from(CHUNK));
    let i = (v / side).round().clamp(-f64::from(LAST), f64::from(LAST));
    (i as i32, (v - i * side) / f64::from(GRID))
}

/// "3 / -2 [4.5 / -7.0]"
pub fn name(p: P) -> String {
    let ((i, x), (j, y)) = (split(p.0), split(p.1));
    // (no "-0.0")
    let cell = |v: f64| (v * 10.0).round() / 10.0 + 0.0;
    format!("{i} / {j} [{:.1} / {:.1}]", cell(x), cell(y))
}

/// The place typed as `name` writes it, or as its two or four numbers alone; without the last two, the chunk's middle.
pub fn typed(text: &str) -> Option<P> {
    let text = text.replace('−', "-");
    let parts = text.split(|c: char| c.is_whitespace() || "/[](),".contains(c)).filter(|s| !s.is_empty());
    let parts: Vec<&str> = parts.collect();
    let chunk = |s: &str| s.parse::<i32>().ok().map(|i| f64::from(i) * f64::from(CHUNK));
    let cell = |s: &str| s.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| v * f64::from(GRID));
    let (x, y) = match parts[..] {
        [i, j] => (chunk(i)?, chunk(j)?),
        [i, j, x, y] => (chunk(i)? + cell(x)?, chunk(j)? + cell(y)?),
        _ => return None,
    };
    Some(inside((x as f32, y as f32)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_is_a_chunk_and_the_cells_from_its_middle() {
        assert_eq!(name((0.0, -0.0)), "0 / 0 [0.0 / 0.0]");
        assert_eq!(name((3.0 * CHUNK + 4.5 * GRID, -2.0 * CHUNK - 7.0 * GRID)), "3 / -2 [4.5 / -7.0]");
        // (a chunk ends half of its side from its middle)
        assert_eq!(name((8.5 * GRID, -8.5 * GRID)), "1 / -1 [-7.5 / 7.5]");
        assert_eq!(name((-0.01, 0.01)), "0 / 0 [0.0 / 0.0]");
        assert_eq!(name((BORDER, -BORDER)), "5000 / -5000 [8.0 / -8.0]");
    }

    #[test]
    fn what_is_shown_can_be_typed() {
        let p = (3.0 * CHUNK + 4.5 * GRID, -2.0 * CHUNK - 7.0 * GRID);
        for text in [name(p).as_str(), "3 -2 4.5 -7", "3, −2, 4.5, −7", "(3/-2)[4.5/-7]"] {
            assert_eq!(typed(text), Some(p), "{text}");
        }
        assert_eq!(typed(" 3 -2 "), Some((3.0 * CHUNK, -2.0 * CHUNK)));
        assert_eq!(typed("99999 -99999"), Some((BORDER, -BORDER)));
        for text in ["", "3", "3 2 1", "1.5 2", "a b", "1 2 nan 0", "1 2 inf 0", "1 2 3 4 5"] {
            assert_eq!(typed(text), None, "{text}");
        }
    }

    #[test]
    fn nothing_leaves_the_canvas() {
        let r = Rect::new(BORDER - 110.0, 0.0, 100.0, 50.0);
        assert_eq!(held(&r, (40.0, 40.0)), (10.0, 40.0));
        assert_eq!(held(&r, (-40.0, 0.0)), (-40.0, 0.0));
        // one that is out moves back in only
        let out = Rect::new(BORDER + 100.0, 0.0, 100.0, 50.0);
        assert_eq!((held(&out, (5.0, 0.0)), held(&out, (-5.0, 0.0))), ((0.0, 0.0), (-5.0, 0.0)));
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn the_core_ends_it_there_too() {
        assert_eq!(routedock_core::graph::BORDER, f64::from(BORDER));
    }
}
