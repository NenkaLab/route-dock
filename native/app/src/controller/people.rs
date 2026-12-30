//! Who has the canvas open, and where their pointers are: every window and browser on it is told of the others. A
//! place is in the board's own units, so it means the same at any zoom.

use super::*;
use routedock_core::webaccount::Right;

pub(super) const COMMANDS: [&str; 2] = ["person_hold", "person_out"];
/// (a view at the border shows some of what is past it; what draws a pointer does not have to cope with more)
const FAR: f64 = 2.0 * routedock_core::graph::BORDER;
/// (a tenth of a second of moving is a few)
const KNOTS: usize = 64;

struct Person {
    /// the lowest number nobody else has: which of the colours is theirs, for everybody alike
    color: usize,
    /// the last place, as it is told to somebody who comes later; None: not on the canvas
    last: Option<Value>,
    touch: bool,
}

#[derive(Default)]
pub(super) struct People {
    here: std::collections::BTreeMap<u64, Person>,
    /// whose changes this PC does not take for now (`Controller::holder`)
    held: std::collections::HashSet<String>,
}

/// How a pointer moved (ui/src/canvas/glide.rs): `t`, when it was sent, in ms by the sender's own clock, and
/// `k`, [ms before that, x, y, speed x, speed y] each.
fn way(v: &Value) -> Option<(u64, Vec<[f64; 5]>)> {
    let t = v["t"].as_u64().filter(|t| *t < 1 << 48)?;
    let knots = v["k"].as_array().filter(|k| (1..=KNOTS).contains(&k.len()))?;
    let one = |k: &Value| -> Option<[f64; 5]> {
        let k = k.as_array().filter(|k| k.len() == 5)?;
        let k = [k[0].as_f64()?, k[1].as_f64()?, k[2].as_f64()?, k[3].as_f64()?, k[4].as_f64()?];
        let ok = (0.0..=t as f64).contains(&k[0]) && k[1..3].iter().all(|n| n.abs() <= FAR);
        (ok && k[3..].iter().all(|n| n.abs() <= FAR * 100.0)).then_some(k)
    };
    Some((t, knots.iter().map(one).collect::<Option<_>>()?))
}

impl Controller {
    /// {canvas: it is open there, t and k: how it moved (no k: the pointer is not on it), touch}
    pub(super) fn pointer(&mut self, n: u64, v: &Value) {
        if v["canvas"] != json!(true) {
            return self.person_gone(n);
        }
        if !self.people.here.contains_key(&n) {
            let taken = |c: &usize| self.people.here.values().any(|p| p.color == *c);
            let color = (0..).find(|c| !taken(c)).unwrap_or(0);
            self.people.here.insert(n, Person { color, last: None, touch: false });
            self.people_told();
            for (id, p) in self.people.here.iter().filter(|(id, _)| **id != n) {
                let Some(last) = &p.last else { continue };
                let msg = json!({"ev": "pointer", "id": id, "t": last["t"], "k": last["k"], "touch": p.touch});
                if let Some(c) = self.clients.get_mut(&n) {
                    let _ = c.answer(&msg, false);
                }
            }
        }
        let (way, touch) = (way(v), v["touch"] == json!(true));
        let Some(p) = self.people.here.get_mut(&n) else { return };
        if way.is_none() && p.last.is_none() {
            return;
        }
        let rests = |(t, k): &(u64, Vec<[f64; 5]>)| k.last().map(|k| json!({"t": t, "k": [[k[0], k[1], k[2], 0, 0]]}));
        (p.last, p.touch) = (way.as_ref().and_then(rests), touch);
        let (t, k) = way.unzip();
        let msg = json!({"ev": "pointer", "id": n, "t": t, "k": k, "touch": touch});
        for id in self.people.here.keys().filter(|id| **id != n) {
            if let Some(c) = self.clients.get_mut(id) {
                let _ = c.answer(&msg, false);
            }
        }
    }

    pub(super) fn person_gone(&mut self, n: u64) {
        if self.people.here.remove(&n).is_some() {
            self.people_told();
        }
    }

    /// Those whose window closed or locked meanwhile are not here any more.
    pub(super) fn people_tick(&mut self) {
        let locked = self.ui_locked();
        let here = |n: &u64| self.clients.get(n).is_some_and(|c| c.ready && (c.is_web() || !locked));
        let gone: Vec<u64> = self.people.here.keys().filter(|n| !here(n)).copied().collect();
        gone.into_iter().for_each(|n| self.person_gone(n));
    }

    /// Each is told of all, which one it is itself, and whether it may do something about the others.
    fn people_told(&mut self) {
        let list: Vec<Value> = (self.people.here.iter())
            .map(|(n, p)| {
                json!({"id": n, "color": p.color, "name": self.web_name(*n), "pc": !self.is_web(*n),
                    "held": self.is_held(*n)})
            })
            .collect();
        for n in self.people.here.keys() {
            if let Some(c) = self.clients.get_mut(n) {
                let msg = json!({"ev": "people", "me": n, "may": !c.is_web(), "list": list});
                let _ = c.answer(&msg, false);
            }
        }
    }

    /// What this PC's window does about somebody: their changes held off, or signed out.
    pub(super) fn person_set(&mut self, n: u64, v: &Value) {
        let Some(id) = v["id"].as_u64().filter(|id| self.is_web(*id) && !self.is_web(n)) else { return };
        if v["cmd"] == "person_out" {
            return self.web_put_out(id);
        }
        let Some(who) = self.holder(id) else { return };
        let on = v["on"] == json!(true);
        if on == self.people.held.contains(&who) {
            return;
        }
        if on {
            self.people.held.insert(who.clone());
        } else {
            self.people.held.remove(&who);
        }
        let theirs: Vec<u64> =
            self.clients.keys().filter(|n| self.holder(**n).as_ref() == Some(&who)).copied().collect();
        self.web_hold_told(&theirs, on);
        self.people_told();
    }

    pub(super) fn is_held(&self, n: u64) -> bool {
        self.holder(n).is_some_and(|who| self.people.held.contains(&who))
    }
}

/// What is left to somebody who is held: to look.
pub(super) fn only_looks(cmd: &str, right: Option<Right>) -> bool {
    matches!(right, Some(Right::See | Right::Log)) || matches!(cmd, "connections" | "edit_close")
}
