//! Somebody's pointer over a line that is late, uneven, and slower than any screen. What is sent is no list of places
//! but the curve the hand drew: the few knots (when, where, how fast) a cubic Hermite curve needs to stay within
//! `tol` of it. It is played a little later than it was drawn, by the time that passed and not by the frame, so every
//! screen shows the same at any frame rate. Pure, like the board; times are seconds.

use std::collections::VecDeque;

use super::geom::P;

/// While the hand moves, what it did is sent this often.
pub const BATCH: f64 = 0.1;
/// Once it has not moved for this long it rests, and where it ended is sent at once.
pub const REST: f64 = 0.04;
/// Places nearer to each other than this say nothing about the speed.
const FINE: f64 = 0.004;
/// The speed at a place is measured over this much time before and after it.
const AROUND: f64 = 0.016;
/// Played this much later than the slowest of the last messages needs.
const SPARE: f64 = 0.02;
const JITTER_MOST: f64 = 0.25;
/// Nothing new came in time: it runs on, slowing down with this time constant.
const RUN_ON: f64 = 0.08;
/// How fast it gets back to the curve after that (a critically damped spring).
const BACK: f64 = 0.05;
/// The player's clock is set right this much faster or slower than the time, so that nobody sees it.
const PACE: f64 = 0.15;
/// Off by more than this it is set at once.
const LOST: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knot {
    pub t: f64,
    pub at: P,
    /// per second
    pub v: P,
}

fn far(a: P, b: P) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

/// Where the curve from `a` to `b` is at `t`, and how fast.
fn between(a: &Knot, b: &Knot, t: f64) -> (P, P) {
    let h = b.t - a.t;
    let u = ((t - a.t) / h).clamp(0.0, 1.0);
    let (u2, u3) = (u * u, u * u * u);
    let of = |a0: f32, va: f32, b0: f32, vb: f32| {
        let (a0, va, b0, vb) = (f64::from(a0), f64::from(va) * h, f64::from(b0), f64::from(vb) * h);
        let at = (2. * u3 - 3. * u2 + 1.) * a0 + (u3 - 2. * u2 + u) * va + (3. * u2 - 2. * u3) * b0 + (u3 - u2) * vb;
        let v = (6. * u2 - 6. * u) * (a0 - b0) + (3. * u2 - 4. * u + 1.) * va + (3. * u2 - 2. * u) * vb;
        (at as f32, (v / h) as f32)
    };
    let (x, y) = (of(a.at.0, a.v.0, b.at.0, b.v.0), of(a.at.1, a.v.1, b.at.1, b.v.1));
    ((x.0, y.0), (x.1, y.1))
}

/// The hand's own side.
#[derive(Default)]
pub struct Recorder {
    /// the last place told, then those after it
    seen: Vec<(f64, P)>,
    last: Option<Knot>,
}

impl Recorder {
    /// The pointer is at `at`.
    pub fn add(&mut self, t: f64, at: P) {
        let Some(&(before, there)) = self.seen.last() else { return self.seen.push((t, at)) };
        if there == at || t <= before {
            return;
        }
        if t - before > REST {
            // (it rested until just now)
            self.seen.push((t - FINE * 2., there));
        } else if t - before < FINE && self.seen.len() > 1 {
            self.seen.pop();
        }
        self.seen.push((t, at));
    }

    /// Whether there is anything to tell.
    pub fn waits(&self) -> bool {
        self.seen.len() > 1 || self.last.is_none() && !self.seen.is_empty()
    }

    /// Whether it was told as moving: that it rests is still to tell.
    pub fn moves(&self) -> bool {
        self.last.is_some_and(|k| k.v != (0.0, 0.0))
    }

    /// The knots since the last time. `still`: the hand rests now.
    pub fn take(&mut self, still: bool, tol: f32) -> Vec<Knot> {
        let end = self.seen.len().saturating_sub(1);
        if end == 0 && self.last.is_some() {
            // (the same knot again, at rest)
            let Some(k) = self.last.as_mut().filter(|k| still && k.v != (0.0, 0.0)) else { return vec![] };
            k.v = (0.0, 0.0);
            return vec![*k];
        }
        let Some(&(t, at)) = self.seen.first() else { return vec![] };
        let first = self.last.unwrap_or(Knot { t, at, v: (0.0, 0.0) });
        let mut out = if self.last.is_none() { vec![first] } else { vec![] };
        let (mut i, mut from) = (0, first);
        while i < end {
            let mut j = i + 1;
            let mut to = self.knot(j, still);
            while j < end && !self.rested(j) {
                let next = self.knot(j + 1, still);
                if !self.seen[i + 1..=j].iter().all(|(t, p)| far(between(&from, &next, *t).0, *p) <= tol) {
                    break;
                }
                (j, to) = (j + 1, next);
            }
            out.push(to);
            (i, from) = (j, to);
        }
        self.seen.drain(..end);
        self.last = Some(from);
        out
    }

    fn rested(&self, i: usize) -> bool {
        i > 0 && self.seen[i].1 == self.seen[i - 1].1
    }

    fn knot(&self, i: usize, still: bool) -> Knot {
        let (t, at) = self.seen[i];
        if still && i + 1 == self.seen.len() || self.rested(i) {
            return Knot { t, at, v: (0.0, 0.0) };
        }
        let (mut a, mut b) = (i - 1, i);
        while a > 0 && t - self.seen[a - 1].0 <= AROUND && !self.rested(a) {
            a -= 1;
        }
        while b + 1 < self.seen.len() && self.seen[b + 1].0 - t <= AROUND && !self.rested(b + 1) {
            b += 1;
        }
        let ((ta, pa), (tb, pb)) = (self.seen[a], self.seen[b]);
        let over = (tb - ta) as f32;
        Knot { t, at, v: ((pb.0 - pa.0) / over, (pb.1 - pa.1) / over) }
    }
}

/// The side that sees it. `now` is this side's time, a knot's `t` the other's.
#[derive(Default, Debug)]
pub struct Player {
    knots: VecDeque<Knot>,
    /// what of the curve is shown, in the other's time
    clock: f64,
    now: f64,
    /// this time less the other's, for a message that took no longer than it must
    apart: Option<f64>,
    /// how much longer the slowest of the last ones took
    jitter: f64,
    /// from the curve to where it is shown, and how fast that goes
    off: P,
    off_v: P,
}

impl Player {
    fn due(&self) -> f64 {
        self.now - self.apart.unwrap_or(0.0) - BATCH - SPARE - self.jitter.min(JITTER_MOST)
    }

    /// A message sent at `sent` with `knots`, in order.
    pub fn hear(&mut self, now: f64, sent: f64, knots: &[Knot]) {
        self.step(now);
        let took = now - sent;
        match self.apart {
            // (a second later than ever: the other's clock stood still, as while it slept)
            Some(least) if (0.0..1.0).contains(&(took - least)) => {
                self.jitter = (took - least).max(self.jitter * 0.97);
                // (two clocks do not run the same)
                self.apart = Some(least + (took - least) * 0.01);
            }
            _ => self.apart = Some(took),
        }
        let Some(first) = knots.first() else { return };
        let rests = self.knots.back().is_none_or(|k| k.v == (0.0, 0.0) && k.t <= self.clock);
        let was = (!self.knots.is_empty()).then(|| self.shown());
        for k in knots {
            match self.knots.back_mut() {
                Some(last) if last.t == k.t => *last = *k,
                Some(last) if last.t > k.t => {}
                _ => self.knots.push_back(*k),
            }
        }
        if rests {
            // (it starts from the beginning, also when that came late)
            self.clock = self.due().min(first.t);
        }
        if let Some(was) = was {
            self.stay(was);
        }
    }

    /// Goes on to `now`, however long that took.
    pub fn step(&mut self, now: f64) {
        let dt = (now - self.now).max(0.0);
        self.now = self.now.max(now);
        self.clock += dt;
        let late = self.due() - self.clock;
        if late.abs() > LOST && !self.knots.is_empty() {
            let was = self.shown();
            self.clock += late;
            self.stay(was);
        } else {
            self.clock += (late * (1.0 - (-dt / 0.4).exp())).clamp(-PACE * dt, PACE * dt);
        }
        let k = 1.0 / BACK;
        let fade = (-k * dt).exp();
        let settle = |x: &mut f32, v: &mut f32| {
            let (x0, w) = (f64::from(*x), f64::from(*v) + k * f64::from(*x));
            *x = ((x0 + w * dt) * fade) as f32;
            *v = ((f64::from(*v) - k * w * dt) * fade) as f32;
        };
        settle(&mut self.off.0, &mut self.off_v.0);
        settle(&mut self.off.1, &mut self.off_v.1);
        while self.knots.len() > 1 && self.knots[1].t <= self.clock {
            self.knots.pop_front();
        }
    }

    /// The curve changed: it is shown going on from where, and as fast as, it `was`.
    fn stay(&mut self, was: (P, P)) {
        let (at, v) = self.curve();
        self.off = (was.0.0 - at.0, was.0.1 - at.1);
        self.off_v = (was.1.0 - v.0, was.1.1 - v.1);
    }

    fn curve(&self) -> (P, P) {
        let Some(first) = self.knots.front() else { return Default::default() };
        if self.clock <= first.t {
            return (first.at, (0.0, 0.0));
        }
        if let Some(i) = (1..self.knots.len()).find(|&i| self.clock < self.knots[i].t) {
            return between(&self.knots[i - 1], &self.knots[i], self.clock);
        }
        let last = &self.knots[self.knots.len() - 1];
        let slower = (-(self.clock - last.t) / RUN_ON).exp();
        let on = (RUN_ON * (1.0 - slower)) as f32;
        let slower = slower as f32;
        ((last.at.0 + last.v.0 * on, last.at.1 + last.v.1 * on), (last.v.0 * slower, last.v.1 * slower))
    }

    fn shown(&self) -> (P, P) {
        let (at, v) = self.curve();
        ((at.0 + self.off.0, at.1 + self.off.1), (v.0 + self.off_v.0, v.1 + self.off_v.1))
    }

    pub fn at(&self) -> Option<P> {
        (!self.knots.is_empty()).then(|| self.shown().0)
    }

    /// The last place known, whether shown yet or not.
    pub fn end(&self) -> Option<P> {
        self.knots.back().map(|k| k.at)
    }

    /// How long until all that came was shown.
    pub fn left(&self) -> f64 {
        self.knots.back().map_or(0.0, |k| (k.t - self.clock).max(0.0))
    }

    /// Whether it moves on by itself. `small`: what nobody sees.
    pub fn moves(&self, small: f32) -> bool {
        let runs = |k: &Knot| k.v != (0.0, 0.0) && self.clock - k.t < RUN_ON * 6.0;
        self.left() > 0.0 || self.knots.back().is_some_and(runs) || far(self.off, (0.0, 0.0)) > small
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hand: two strokes on curves, with a rest between them, and where it is at `t`.
    fn hand(t: f64) -> P {
        let ease = |u: f64| {
            let u = u.clamp(0.0, 1.0);
            u * u * u * (10.0 - 15.0 * u + 6.0 * u * u)
        };
        let (a, b) = (ease((t - 0.1) / 0.6), ease((t - 1.2) / 0.4));
        let bow = |e: f64| (std::f64::consts::PI * e).sin();
        ((900.0 * a - 500.0 * b) as f32, (300.0 * a + 120.0 * bow(a) + 200.0 * b - 60.0 * bow(b)) as f32)
    }

    /// What is sent of it: (when, knots), told as the window does.
    fn sent() -> Vec<(f64, Vec<Knot>)> {
        let (mut r, mut out) = (Recorder::default(), vec![]);
        let (mut since, mut moved, mut was) = (None, 0.0, None);
        for ms in (0..2500).step_by(2) {
            let t = f64::from(ms) / 1000.0;
            let at = hand(t);
            // (a mouse of 125 Hz, in whole pixels)
            let at = (at.0.round(), at.1.round());
            if ms % 8 == 0 && was != Some(at) {
                r.add(t, at);
                (was, moved) = (Some(at), t);
                since = since.or(Some(t));
            }
            let still = t - moved >= REST;
            if still && (r.waits() || r.moves()) || since.is_some_and(|s| t - s >= BATCH) {
                let knots = r.take(still, 1.0);
                if !knots.is_empty() {
                    out.push((t, knots));
                }
                since = None;
            }
        }
        out
    }

    /// Played at `fps`, each message `late(i)` on the way: (time, place) of every frame.
    fn played(fps: f64, late: impl Fn(usize) -> f64) -> Vec<(f64, P)> {
        // (this side's clock is another one)
        const OTHER: f64 = 5000.0;
        let (mut p, mut out) = (Player::default(), vec![]);
        let mut arrive = 0f64;
        let mut line: VecDeque<_> = sent()
            .into_iter()
            .enumerate()
            .map(|(i, (t, k))| {
                arrive = arrive.max(t + late(i));
                (arrive, t, k)
            })
            .collect();
        for f in 0..(3.0 * fps) as usize {
            let now = f as f64 / fps;
            while line.front().is_some_and(|m| m.0 <= now) {
                let (at, t, k) = line.pop_front().unwrap();
                p.hear(OTHER + at, t, &k);
            }
            p.step(OTHER + now);
            out.push((now, p.at().unwrap_or_default()));
        }
        assert!(!p.moves(0.01), "it comes to rest");
        out
    }

    #[test]
    fn a_curve_says_it_in_few_messages() {
        let sent = sent();
        let knots: usize = sent.iter().map(|m| m.1.len()).sum();
        assert!(sent.len() <= 15 && knots <= 26, "{} messages, {knots} knots", sent.len());
        let all: Vec<Knot> = sent.into_iter().flat_map(|m| m.1).collect();
        for ms in 0..1700 {
            let t = f64::from(ms) / 1000.0;
            let Some(i) = (1..all.len()).find(|&i| all[i - 1].t <= t && t < all[i].t) else { continue };
            let off = far(between(&all[i - 1], &all[i], t).0, hand(t));
            assert!(off < 6.0, "{off} away at {t}");
        }
        assert_eq!(all.last().unwrap().at, (400.0, 500.0));
        assert_eq!(all.last().unwrap().v, (0.0, 0.0));
    }

    #[test]
    fn every_frame_rate_shows_the_same() {
        let late = |i: usize| 0.02 + [0.0, 0.03, 0.01, 0.05][i % 4];
        let fine = played(960.0, late);
        for fps in [24.0, 30.0, 60.0, 144.0, 180.0] {
            for (t, at) in played(fps, late) {
                let same = fine[((t * 960.0).round() as usize).min(fine.len() - 1)].1;
                assert!(far(same, at) < 3.0, "{fps} fps at {t}: {at:?}, not {same:?}");
            }
        }
    }

    #[test]
    fn it_moves_as_smoothly_as_the_hand() {
        let steps = |path: &[(f64, P)]| -> Vec<f32> { path.windows(2).map(|w| far(w[0].1, w[1].1) * 60.0).collect() };
        let jerks = |path: &[(f64, P)]| -> f32 { steps(path).windows(2).map(|w| (w[1] - w[0]).abs()).sum() };
        let itself: Vec<_> = (0..180).map(|f| (f64::from(f) / 60.0, hand(f64::from(f) / 60.0))).collect();
        for late in [[0.001; 4], [0.02, 0.05, 0.02, 0.03], [0.02, 0.02, 0.16, 0.02]] {
            let path = played(60.0, |i| late[i % 4]);
            let (a, b) = (jerks(&itself), jerks(&path));
            assert!(b < a * 2.0, "{late:?}: {b}, the hand {a}");
            // never a jump: the hand itself does up to 2900 a second
            let most = steps(&path).into_iter().fold(0.0, f32::max);
            assert!(most < 5000.0, "{late:?}: {most}");
            assert_eq!(path.last().unwrap().1, (400.0, 500.0));
        }
    }

    #[test]
    fn a_clock_that_stood_still_does_not_hold_it_up() {
        let k = |t: f64, x: f32| Knot { t, at: (x, 0.0), v: (0.0, 0.0) };
        let mut p = Player::default();
        p.hear(10.0, 1.0, &[k(1.0, 0.0)]);
        // (an hour later here, a second there)
        p.hear(3610.0, 2.0, &[k(1.9, 0.0), k(2.0, 50.0)]);
        p.step(3610.5);
        assert_eq!(p.at().unwrap().0, 50.0);
    }
}
