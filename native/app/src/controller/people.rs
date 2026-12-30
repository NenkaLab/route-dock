//! Who has the canvas open, where their pointers are and what they are at (what they selected, what they drag before
//! it is let go): every window and browser on it is told of the others. A place is in the board's own units, so it means the same at any zoom.

use super::*;
use routedock_core::webaccount::Right;

pub(super) const COMMANDS: [&str; 2] = ["person_hold", "person_out"];
/// (a view at the border shows some of what is past it; what draws a pointer does not have to cope with more)
const FAR: f64 = 2.0 * routedock_core::graph::BORDER;
/// (a tenth of a second of moving is a few)
const KNOTS: usize = 64;
/// blocks, links or points in one `doing`
const MANY: usize = 5000;
/// characters in one chat message (ui/src/pages/canvas/chat.rs has the same)
const SAID: usize = 200;
/// messages one may send in `FLOOD` (the window keeps to one less, so what it sends is not dropped here)
const OFTEN: usize = 6;
const FLOOD: Duration = Duration::from_secs(5);

struct Person {
    /// the lowest number nobody else has: which of the colours is theirs, for everybody alike
    color: usize,
    /// the last place, as it is told to somebody who comes later; None: not on the canvas
    last: Option<Value>,
    touch: bool,
    /// `doing`, as the others have it
    doing: Value,
}

#[derive(Default)]
pub(super) struct People {
    here: std::collections::BTreeMap<u64, Person>,
    /// whose changes this PC does not take for now (`Controller::holder`)
    held: std::collections::HashSet<String>,
    /// when each sent its last messages: kept apart from `here`, or leaving and coming back would start it over
    said: HashMap<u64, Vec<Instant>>,
}

/// A chat message on one line, without what could reorder or hide the text around it.
fn said(text: &str) -> String {
    let hides = |c: &char| matches!(c, '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}');
    let line: String =
        text.chars().take(SAID * 4).filter(|c| !hides(c)).map(|c| if c.is_control() { ' ' } else { c }).collect();
    line.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(SAID).collect()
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

/// What somebody is at, as sent on: `keys`, `links` ([from, output, to, input]) and `box` ([x, y, x, y]) are selected;
/// of what is not saved yet (only if `edits`), `at` ([block, x, y]), `lines` (a link and its `points`), `notes`
/// ([note, x, y]) and `text` ([note, what is typed]). What is empty is left out.
fn doing(v: &Value, edits: bool) -> Value {
    let name = |v: &Value| v.as_str().filter(|s| s.len() <= 200).map(|s| json!(s));
    let place = |v: &Value| v.as_f64().filter(|n| n.abs() <= FAR).map(|n| json!(n));
    let list = |v: &Value, one: &dyn Fn(&Value) -> Option<Value>| -> Vec<Value> {
        v.as_array().into_iter().flatten().take(MANY).filter_map(one).collect()
    };
    let link =
        |f: &Value, o: &Value, t: &Value, i: &Value| Some([name(f)?, json!(o.as_u64()?), name(t)?, json!(i.as_u64()?)]);
    let placed = |v: &Value| Some(json!([name(&v[0])?, place(&v[1])?, place(&v[2])?]));
    let line = |v: &Value| {
        let [from, out, to, input] = link(&v["from"], &v["out"], &v["to"], &v["in"])?;
        let points = list(&v["points"], &|p| Some(json!([place(&p[0])?, place(&p[1])?])));
        Some(json!({"from": from, "out": out, "to": to, "in": input, "points": points}))
    };
    let mut all = vec![
        ("keys", list(&v["keys"], &name)),
        ("links", list(&v["links"], &|l| link(&l[0], &l[1], &l[2], &l[3]).map(|l| json!(l)))),
        ("box", Some(list(&v["box"], &place)).filter(|b| b.len() == 4).unwrap_or_default()),
    ];
    if edits {
        let text = v["text"][1].as_str().map(|s| s.chars().take(4000).collect::<String>());
        all.extend([
            ("at", list(&v["at"], &placed)),
            ("lines", list(&v["lines"], &line)),
            ("notes", list(&v["notes"], &placed)),
            ("text", name(&v["text"][0]).zip(text).map(|(id, s)| vec![id, json!(s)]).unwrap_or_default()),
        ]);
    }
    all.into_iter().filter(|(_, l)| !l.is_empty()).map(|(k, l)| (k.to_string(), json!(l))).collect::<Map<_, _>>().into()
}

impl Controller {
    /// What somebody on the canvas is at now (`doing`).
    pub(super) fn doing(&mut self, n: u64, v: &Value) {
        let edits = !self.is_web(n) || self.web_may(n, Right::Edit) && !self.is_held(n) && !self.web_temp(n);
        let now = doing(v, edits);
        let Some(p) = self.people.here.get_mut(&n).filter(|p| p.doing != now) else { return };
        p.doing = now.clone();
        // (what was let go is in the canvas: that first, or it would go back for a moment)
        if self.canvas_due.is_some() {
            self.send_canvas();
        }
        self.tell_doing(n, &now);
    }

    /// A chat message: to everybody on the canvas now, its sender too. Nothing keeps it, so who comes later does not
    /// get it.
    pub(super) fn chat(&mut self, n: u64, v: &Value) {
        let text = said(v["text"].as_str().unwrap_or(""));
        let Some(color) = self.people.here.get(&n).map(|p| p.color).filter(|_| !text.is_empty()) else { return };
        let last = self.people.said.entry(n).or_default();
        last.retain(|t| t.elapsed() < FLOOD);
        if last.len() >= OFTEN {
            return;
        }
        last.push(Instant::now());
        let msg = json!({"ev": "chat", "id": n, "name": self.web_name(n), "pc": !self.is_web(n), "color": color,
            "text": text});
        for id in self.people.here.keys() {
            if let Some(c) = self.clients.get_mut(id) {
                let _ = c.answer(&msg, false);
            }
        }
    }

    fn tell_doing(&mut self, n: u64, now: &Value) {
        let msg = json!({"ev": "doing", "id": n, "doing": now});
        for id in self.people.here.keys().filter(|id| **id != n) {
            if let Some(c) = self.clients.get_mut(id) {
                let _ = c.answer(&msg, false);
            }
        }
    }

    /// {canvas: it is open there, t and k: how it moved (no k: the pointer is not on it), touch}
    pub(super) fn pointer(&mut self, n: u64, v: &Value) {
        if v["canvas"] != json!(true) {
            return self.person_gone(n);
        }
        if !self.people.here.contains_key(&n) {
            let taken = |c: &usize| self.people.here.values().any(|p| p.color == *c);
            let color = (0..).find(|c| !taken(c)).unwrap_or(0);
            self.people.here.insert(n, Person { color, last: None, touch: false, doing: json!({}) });
            self.people_told();
            for (id, p) in self.people.here.iter().filter(|(id, _)| **id != n) {
                let at = p
                    .last
                    .as_ref()
                    .map(|last| json!({"ev": "pointer", "id": id, "t": last["t"], "k": last["k"], "touch": p.touch}));
                let doing = (p.doing != json!({})).then(|| json!({"ev": "doing", "id": id, "doing": p.doing}));
                for msg in at.into_iter().chain(doing) {
                    if let Some(c) = self.clients.get_mut(&n) {
                        let _ = c.answer(&msg, false);
                    }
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
        self.people.said.retain(|n, _| self.clients.contains_key(n));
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
        // (what they were dragging goes back)
        for n in theirs.into_iter().filter(|_| on) {
            let Some(p) = self.people.here.get_mut(&n) else { continue };
            p.doing = doing(&p.doing, false);
            let now = p.doing.clone();
            self.tell_doing(n, &now);
        }
    }

    pub(super) fn is_held(&self, n: u64) -> bool {
        self.holder(n).is_some_and(|who| self.people.held.contains(&who))
    }
}

/// What is left to somebody who is held: to look.
pub(super) fn only_looks(cmd: &str, right: Option<Right>) -> bool {
    matches!(right, Some(Right::See | Right::Log)) || matches!(cmd, "connections" | "edit_close")
}
