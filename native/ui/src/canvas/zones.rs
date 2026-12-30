//! The zones as the canvas shows them (core/src/zones.rs keeps them): which chunk is in which, and what a stroke over
//! the canvas covers.

use std::collections::HashMap;

pub use routedock_core::zones::{Chunk, Chunks, LAST, chunks, runs};
use serde_json::Value;

use super::{
    chunk::CHUNK,
    geom::{P, Rect},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub id: String,
    pub name: String,
    pub color: Option<u32>,
    /// the colour as the core keeps it (one beyond sRGB is more than `color`)
    pub kept: String,
    pub chunks: Chunks,
}

impl Zone {
    pub fn paint(&mut self, color: &str) {
        (self.color, self.kept) = (super::real::hex(color), color.into());
    }

    /// the world box around it
    pub fn rect(&self) -> Option<Rect> {
        self.chunks.iter().map(|&c| rect(c)).reduce(|a, b| a.union(&b))
    }

    /// Where its name goes: the left end of its top row, and how many chunks go on from there.
    pub fn head(&self) -> Option<(Chunk, i32)> {
        let &(x, y) = self.chunks.iter().min_by_key(|c| (c.1, c.0))?;
        let len = (x..).take_while(|x| self.chunks.contains(&(*x, y))).count();
        Some(((x, y), len as i32))
    }
}

pub fn rect((x, y): Chunk) -> Rect {
    Rect::new((x as f32 - 0.5) * CHUNK, (y as f32 - 0.5) * CHUNK, CHUNK, CHUNK)
}

/// the chunk the world point `p` is in
pub fn of(p: P) -> Chunk {
    let one = |v: f32| ((v / CHUNK).round() as i32).clamp(-LAST, LAST);
    (one(p.0), one(p.1))
}

/// The chunks on the way from `a` to `b`, each touching the next by a side.
pub fn way(a: Chunk, b: Chunk) -> Chunks {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let (nx, ny) = (dx.abs(), dy.abs());
    let (mut x, mut y, mut i, mut j) = (a.0, a.1, 0, 0);
    let mut out = Chunks::from([a]);
    while i < nx || j < ny {
        // (the side that is crossed first)
        if j >= ny || i < nx && (2 * i + 1) * ny < (2 * j + 1) * nx {
            x += dx.signum();
            i += 1;
        } else {
            y += dy.signum();
            j += 1;
        }
        out.insert((x, y));
    }
    out
}

/// The chunks of the box between `a` and `b`.
pub fn between(a: Chunk, b: Chunk) -> Chunks {
    let (xs, ys) = (a.0.min(b.0)..=a.0.max(b.0), a.1.min(b.1)..=a.1.max(b.1));
    ys.flat_map(|y| xs.clone().map(move |x| (x, y))).collect()
}

#[derive(Clone, Debug, Default)]
pub struct Zones {
    pub list: Vec<Zone>,
    /// chunk -> which of `list`
    map: HashMap<Chunk, usize>,
}

impl Zones {
    pub fn from_json(canvas: &Value) -> Self {
        let one = |z: &Value| {
            Some(Zone {
                id: z["id"].as_str()?.into(),
                name: z["name"].as_str().unwrap_or("").into(),
                color: super::real::hex(z["color"].as_str().unwrap_or("")),
                kept: z["color"].as_str().unwrap_or("").into(),
                chunks: chunks(&z["chunks"]),
            })
        };
        Self::of(canvas["zones"].as_array().into_iter().flatten().filter_map(one).collect())
    }

    fn of(mut list: Vec<Zone>) -> Self {
        list.retain(|z| !z.chunks.is_empty());
        let map = list.iter().enumerate().flat_map(|(i, z)| z.chunks.iter().map(move |&c| (c, i))).collect();
        Self { list, map }
    }

    pub fn at(&self, c: Chunk) -> Option<usize> {
        self.map.get(&c).copied()
    }

    pub fn get(&self, id: &str) -> Option<&Zone> {
        self.list.iter().find(|z| z.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Zone> {
        self.list.iter_mut().find(|z| z.id == id)
    }

    /// With `chunks` in zone `new` (added if it is not there) and in no other; `erase`: not in it any more.
    pub fn painted(&self, new: &Zone, chunks: &Chunks, erase: bool) -> Self {
        let mut list = self.list.clone();
        if !erase && self.get(&new.id).is_none() {
            list.push(Zone { chunks: Chunks::new(), ..new.clone() });
        }
        for z in &mut list {
            match (z.id == new.id, erase) {
                (true, false) => z.chunks.extend(chunks),
                (false, true) => {}
                _ => z.chunks.retain(|c| !chunks.contains(c)),
            }
        }
        Self::of(list)
    }

    pub fn without(&self, id: &str) -> Self {
        Self::of(self.list.iter().filter(|z| z.id != id).cloned().collect())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_stroke_leaves_no_gaps() {
        assert_eq!(way((0, 0), (0, 0)), [(0, 0)].into());
        for to in [(7, 3), (-4, 9), (5, -5), (-6, 0), (0, 4)] {
            let w = way((0, 0), to);
            assert!(w.contains(&to) && w.len() as i32 == to.0.abs() + to.1.abs() + 1, "{to:?}: {w:?}");
            assert!(w.iter().all(|c| w.len() == 1
                || [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| w.contains(&(c.0 + d.0, c.1 + d.1)))));
        }
        assert_eq!(between((1, 1), (-1, 0)).len(), 6);
    }

    #[test]
    fn a_chunk_is_in_one_zone() {
        let c = json!({"zones": [{"id": "a", "name": "A", "color": "#57ab5a", "chunks": [[0, 0, 3]]}]});
        let z = Zones::from_json(&c);
        assert_eq!((z.at(of((CHUNK * 2.4, 0.0))), z.at(of((CHUNK * 2.6, 0.0)))), (Some(0), None));
        let b = Zone { id: "b".into(), name: "B".into(), color: None, kept: String::new(), chunks: Chunks::new() };
        let two = z.painted(&b, &[(1, 0), (1, 1)].into(), false);
        assert_eq!((two.at((0, 0)), two.at((1, 0)), two.list.len()), (Some(0), Some(1), 2));
        assert_eq!((two.list[0].head(), two.list[1].head()), (Some(((0, 0), 1)), Some(((1, 0), 1))));
        assert_eq!(two.list[1].rect(), Some(Rect::new(0.5 * CHUNK, -0.5 * CHUNK, CHUNK, 2.0 * CHUNK)));
        let gone = two.painted(&b, &[(1, 0), (1, 1), (0, 0)].into(), true);
        assert_eq!((gone.list.len(), gone.at((0, 0)), gone.at((1, 0))), (1, Some(0), None));
        assert!(gone.without("a").list.is_empty());
    }
}
