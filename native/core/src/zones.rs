//! Named areas of the canvas (display only: nothing runs otherwise for them). In the graph: "zones" (none: no key),
//! [{id, name, color, chunks}], `chunks` as `runs` writes them. A chunk is in one zone at most, so they never overlap.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::{
    graph::{Obj, valid_color},
    i18n::tr,
};

/// (across, down), 0 / 0 in the middle
pub type Chunk = (i32, i32);
pub type Chunks = BTreeSet<Chunk>;

/// the last chunk each way
pub const LAST: i32 = 5000;
/// all the zones of a board together
const MOST: usize = 20_000;
const MANY: usize = 200;

/// Chunks next to each other in a row as one: [across, down, how many].
pub fn runs(chunks: &Chunks) -> Value {
    let mut rows: Vec<Chunk> = chunks.iter().map(|c| (c.1, c.0)).collect();
    rows.sort_unstable();
    let mut out: Vec<[i32; 3]> = vec![];
    for (y, x) in rows {
        match out.last_mut() {
            Some(r) if r[1] == y && r[0] + r[2] == x => r[2] += 1,
            _ => out.push([x, y, 1]),
        }
    }
    json!(out)
}

/// What `runs` wrote. None: more than a board may have.
fn read(v: &Value) -> Option<Chunks> {
    let mut out = Chunks::new();
    for r in v.as_array().into_iter().flatten() {
        let n = |i: usize| r[i].as_i64();
        let (Some(x), Some(y), Some(len)) = (n(0), n(1), n(2)) else { continue };
        let last = i64::from(LAST);
        if y.abs() > last {
            continue;
        }
        for x in x.max(-last)..=x.saturating_add(len).saturating_sub(1).min(last) {
            out.insert((x as i32, y as i32));
            if out.len() > MOST {
                return None;
            }
        }
    }
    Some(out)
}

pub fn chunks(v: &Value) -> Chunks {
    read(v).unwrap_or_default()
}

fn name(v: &Value) -> String {
    let name: String = v.as_str().unwrap_or("").chars().filter(|c| !c.is_control()).collect();
    let name: String = name.trim().chars().take(60).collect();
    if name.is_empty() { tr("Zone") } else { name }
}

fn id(v: &Value) -> Option<&str> {
    v.as_str().filter(|s| !s.is_empty() && s.len() <= 64)
}

/// The zones as kept: each with an id and chunks of its own.
pub fn clean(v: &Value) -> Vec<Value> {
    let (mut taken, mut ids) = (Chunks::new(), BTreeSet::new());
    let mut out = vec![];
    for z in v.as_array().into_iter().flatten().take(MANY) {
        let Some(id) = id(&z["id"]) else { continue };
        let own: Chunks = chunks(&z["chunks"]).difference(&taken).copied().collect();
        if own.is_empty() || taken.len() + own.len() > MOST || !ids.insert(id) {
            continue;
        }
        out.push(
            json!({"id": id, "name": name(&z["name"]), "color": valid_color(Some(&z["color"])), "chunks": runs(&own)}),
        );
        taken.extend(own);
    }
    out
}

/// {op: "paint" (chunks; name and color for one that is not there yet) | "erase" (chunks) | "name" (name) | "color"
/// (color) | "delete", id}. Whether that changed anything; an error is for the user.
pub fn edit(g: &mut Obj, v: &Value) -> Result<bool, String> {
    let before = g.get("zones").cloned().unwrap_or(json!([]));
    let Some(id) = id(&v["id"]) else { return Ok(false) };
    let mut zones = before.as_array().cloned().unwrap_or_default();
    let at = zones.iter().position(|z| z["id"] == json!(id));
    let too_large = || tr("The zones of this canvas are too large");
    match (v["op"].as_str().unwrap_or(""), at) {
        ("paint", at) => {
            let new = read(&v["chunks"]).ok_or_else(too_large)?;
            let at = at.unwrap_or_else(|| {
                zones.push(json!({"id": id, "name": name(&v["name"]), "color": valid_color(Some(&v["color"]))}));
                zones.len() - 1
            });
            let mut all = 0;
            for (i, z) in zones.iter_mut().enumerate() {
                let was = chunks(&z["chunks"]);
                let now: Chunks = if i == at { &was | &new } else { &was - &new };
                all += now.len();
                z["chunks"] = runs(&now);
            }
            if all > MOST || zones.len() > MANY {
                return Err(too_large());
            }
        }
        ("erase", Some(at)) => {
            let gone = read(&v["chunks"]).ok_or_else(too_large)?;
            zones[at]["chunks"] = runs(&(&chunks(&zones[at]["chunks"]) - &gone));
        }
        ("name", Some(at)) if v["name"].as_str().is_some_and(|n| !n.trim().is_empty()) => {
            zones[at]["name"] = json!(name(&v["name"]))
        }
        ("color", Some(at)) => zones[at]["color"] = json!(valid_color(Some(&v["color"]))),
        ("delete", Some(at)) => {
            zones.remove(at);
        }
        _ => return Ok(false),
    }
    zones.retain(|z| z["chunks"].as_array().is_some_and(|c| !c.is_empty()));
    let zones = Value::Array(zones);
    let changed = zones != before;
    if zones == json!([]) {
        g.remove("zones");
    } else {
        g.insert("zones".into(), zones);
    }
    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(g: &mut Obj, id: &str, runs: Value) -> Result<bool, String> {
        edit(g, &json!({"op": "paint", "id": id, "name": id, "color": "#57AB5A", "chunks": runs}))
    }

    #[test]
    fn chunks_are_kept_in_runs() {
        let c = Chunks::from([(0, 0), (1, 0), (2, 0), (4, 0), (-1, 1), (0, 1)]);
        assert_eq!(runs(&c), json!([[0, 0, 3], [4, 0, 1], [-1, 1, 2]]));
        assert_eq!(chunks(&runs(&c)), c);
        // what lies past the border is cut off
        assert_eq!(chunks(&json!([[LAST, LAST, 5], [0, LAST + 1, 1], ["a", 0, 1], [0, 0, -3]])), [(LAST, LAST)].into());
        assert!(read(&json!([[i64::MIN, 0, i64::MAX], [-LAST, 1, i64::MAX]])).is_some());
        let much: Vec<_> = (0..100).map(|y| [-LAST, y, 5000]).collect();
        assert!(read(&json!(much)).is_none());
    }

    #[test]
    fn painting_takes_chunks_from_the_others() {
        let mut g = Obj::new();
        assert_eq!(paint(&mut g, "a", json!([[0, 0, 4]])), Ok(true));
        assert_eq!(paint(&mut g, "a", json!([[0, 0, 4]])), Ok(false));
        assert_eq!(paint(&mut g, "b", json!([[2, 0, 4]])), Ok(true));
        assert_eq!(g["zones"][0], json!({"id": "a", "name": "a", "color": "#57ab5a", "chunks": [[0, 0, 2]]}));
        assert_eq!(g["zones"][1]["chunks"], json!([[2, 0, 4]]));
        // one with nothing left is gone
        assert_eq!(paint(&mut g, "b", json!([[0, 0, 2]])), Ok(true));
        assert_eq!(g["zones"].as_array().unwrap().len(), 1);
        let much: Vec<_> = (1..=4).map(|y| [-LAST, y, 5000]).collect();
        let before = g.clone();
        assert!(paint(&mut g, "c", json!(much)).is_err() && g == before);
        assert_eq!(edit(&mut g, &json!({"op": "erase", "id": "b", "chunks": [[1, 0, 9]]})), Ok(true));
        assert_eq!(g["zones"][0]["chunks"], json!([[0, 0, 1]]));
        assert_eq!(edit(&mut g, &json!({"op": "erase", "id": "b", "chunks": [[0, 0, 1]]})), Ok(true));
        assert!(!g.contains_key("zones"));
    }

    #[test]
    fn a_zone_is_named_coloured_and_deleted() {
        let mut g = Obj::new();
        paint(&mut g, "a", json!([[0, 0, 1]])).unwrap();
        let mut op = |v: Value| edit(&mut g, &v).unwrap();
        assert!(
            op(json!({"op": "name", "id": "a", "name": "  Servers\n "}))
                && !op(json!({"op": "name", "id": "a", "name": " "}))
        );
        assert!(op(json!({"op": "color", "id": "a", "color": "red"})) && !op(json!({"op": "color", "id": "x"})));
        assert!(!op(json!({"op": "none", "id": "a"})) && !op(json!({"op": "paint", "id": "", "chunks": [[0, 0, 1]]})));
        assert_eq!((&g["zones"][0]["name"], &g["zones"][0]["color"]), (&json!("Servers"), &json!("")));
        assert_eq!(edit(&mut g, &json!({"op": "delete", "id": "a"})), Ok(true));
        assert!(!g.contains_key("zones"));
    }

    #[test]
    fn a_file_with_overlapping_zones_is_put_right() {
        let z = |id: &str, runs: Value| json!({"id": id, "name": "", "color": 5, "chunks": runs});
        let all = clean(&json!([
            z("a", json!([[0, 0, 2]])),
            z("a", json!([[9, 9, 1]])),
            z("b", json!([[1, 0, 2]])),
            z("c", json!([[0, 0, 1]])),
            z("", json!([[5, 5, 1]])),
            7
        ]));
        assert_eq!(all.len(), 2);
        assert_eq!(
            (&all[1]["id"], &all[1]["chunks"], &all[1]["color"]),
            (&json!("b"), &json!([[2, 0, 1]]), &json!(""))
        );
        assert_eq!(clean(&json!(all)), all);
    }
}
