//! Plays the Beats tab on the live thread, exact to the sample.

use crate::beats::{self, track_at, Axis, Beat, Kind, Snap, STEPS, BEND};
use crate::dsp::{Buf, SR};
use crossbeam_channel::Sender;
use std::sync::Arc;

pub enum BeatCmd {
    /// The whole board, with the cut audio of every sub-sound in the same order.
    Board(Box<Beat>, Vec<Arc<Buf>>),
    /// Moves the point on a pad.
    Pad(u32, f32, f32),
    Run(bool),
    /// Plays a hit once, on the next beat.
    Tap(u32),
    /// Starts or stops a loop, on the next beat.
    Loop(u32, bool),
    /// Plays a loop for as long as its pad is held, at once.
    Hold(u32, bool),
    /// Sends everything that is heard here to a recorder.
    Record(Option<Sender<Buf>>),
}

/// What the app shows.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct BeatNow { pub running: bool, /// 0 to 16, with the part of the step that is over.
    pub step: f32, 
    pub subs: Vec<Lit> }
#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Lit { pub id: u32, pub sounding: bool, /// A loop that goes on, even while it is silenced.
    pub on: bool, /// Waits for the beat.
    pub waiting: bool, /// The track that plays now.
    pub track: Option<usize> }
impl BeatNow { pub fn of(&self, id: u32) -> Lit { self.subs.iter().find(|l| l.id == id).copied().unwrap_or_default() } }

/// A loop's own filter, wobble and echo.
#[derive(Clone)]
struct Shape { low: [f32; 2], band: [f32; 2], x: f32, y: f32, lfo: f32, echo: [Vec<f32>; 2], at: usize, axis: Axis }
impl Shape { fn new(axis: Axis) -> Shape { Shape { low: [0.0; 2], band: [0.0; 2], x: f32::NAN, y: 0.0, lfo: 0.0, echo: [vec![], vec![]], at: 0, axis } } }

struct Track {
    id: u32,
    kind: Kind,
    audio: Arc<Buf>,
    volume: f32,
    /// Off is silent, but everything goes on underneath.
    enabled: bool,
    gate: f32,
    rows: Vec<beats::Track>,
    row: Option<usize>,
    repeat: bool,
    pitch: f32,
    x: f32,
    y: f32,
    notes: bool,
    sync: bool,
    axis: Axis,
    /// Hits that sound now: position and fade-out.
    hits: Vec<(usize, f32, bool, Arc<Buf>)>,
    /// Waits for the next beat: a hit, or a loop that starts or stops.
    waiting: Option<bool>,
    on: bool,
    held: bool,
    pos: f64,
    level: f32,
    shape: Shape,
    lit: u32,
}
impl Track {
    fn hit(&mut self) {
        // A new hit cuts the one before it, like on a real drum.
        for h in &mut self.hits { h.2 = true; }
        if self.hits.len() < 6 && !self.audio.is_empty() { self.hits.push((0, 1.0, false, self.audio.clone())); }
        self.lit = 2;
    }
}

pub struct Player {
    beat: Beat,
    tracks: Vec<Track>,
    running: bool,
    /// Bars since the start. Every sound picks its track by it.
    bar: u64,
    /// The step that sounds now, and the samples left until the next one.
    step: usize,
    left: f64,
    volume: f32,
    rec: Option<Sender<Buf>>,
}

impl Player {
    pub fn new() -> Player { Player { beat: Beat::default(), tracks: vec![], running: false, bar: u64::MAX, step: STEPS - 1, left: 0.0, volume: 0.0, rec: None } }
    pub fn only_me(&self) -> bool { self.beat.only_me }
    fn step_len(&self) -> f64 { SR as f64 * 60.0 / self.beat.bpm.clamp(40.0, 240.0) as f64 / 4.0 }

    pub fn command(&mut self, c: BeatCmd) {
        match c {
            BeatCmd::Board(b, audio) => {
                // Changing the speed must not jump to another place in the bar.
                let old = self.step_len();
                self.beat = *b;
                self.left *= self.step_len() / old;
                let mut had = std::mem::take(&mut self.tracks);
                for (s, a) in self.beat.subs.iter().zip(audio) {
                    let i = had.iter().position(|t| t.id == s.id && t.kind == s.kind);
                    let mut t = match i { Some(i) => had.swap_remove(i), None => Track { id: s.id, kind: s.kind, audio: a.clone(), volume: s.volume, enabled: s.enabled, gate: if s.enabled { 1.0 } else { 0.0 }, rows: vec![], row: None, repeat: false, pitch: 0.0, x: s.x, y: s.y, notes: true, sync: false, axis: s.axis, hits: vec![], waiting: None, on: false, held: false, pos: 0.0, level: 0.0, shape: Shape::new(s.axis), lit: 0 } };
                    if t.axis != s.axis { t.shape = Shape::new(s.axis); }
                    if t.audio.len() != a.len() { t.pos = 0.0; }
                    (t.enabled, t.rows) = (s.enabled, s.tracks.clone());
                    // A track that was switched off hands over at once, at the same place in the bar.
                    if !t.row.is_some_and(|i| t.rows.get(i).is_some_and(|r| r.on)) { t.row = track_at(&t.rows, self.bar); }
                    (t.audio, t.volume, t.repeat, t.pitch, t.x, t.y, t.notes, t.sync, t.axis) = (a, s.volume, s.repeat, s.pitch, s.x, s.y, s.notes, s.sync, s.axis);
                    self.tracks.push(t);
                }
            }
            BeatCmd::Pad(id, x, y) => if let Some(t) = self.find(id) { (t.x, t.y) = (x, y); },
            BeatCmd::Run(on) => {
                if on && !self.running { self.step = STEPS - 1; self.left = 0.0; self.bar = u64::MAX; }
                self.running = on;
                if !on { for t in &mut self.tracks { t.waiting = None; } }
            }
            BeatCmd::Tap(id) => { let now = self.now(); if let Some(t) = self.find(id) { if now { t.hit(); } else { t.waiting = Some(true); } } }
            BeatCmd::Loop(id, on) => { let now = self.now(); if let Some(t) = self.find(id) { if now { t.waiting = None; if on && !t.on { t.pos = 0.0; } t.on = on; } else { t.waiting = Some(on); } } }
            BeatCmd::Hold(id, on) => if let Some(t) = self.find(id) { if on && !t.on && !t.held { t.pos = 0.0; } t.held = on; },
            BeatCmd::Record(r) => self.rec = r,
        }
    }
    fn find(&mut self, id: u32) -> Option<&mut Track> { self.tracks.iter_mut().find(|t| t.id == id) }
    /// Should a tap sound right away? Yes without a beat, and when it was only a bit late.
    fn now(&self) -> bool {
        if !self.running || self.beat.snap == Snap::Off { return true; }
        let grid = self.step_len() * self.beat.snap.steps() as f64;
        (self.step % self.beat.snap.steps()) as f64 * self.step_len() + self.step_len() - self.left < (SR as f64 * 0.07).min(grid * 0.3)
    }

    pub fn silence(&mut self) {
        self.running = false;
        for t in &mut self.tracks { t.waiting = None; t.on = false; t.held = false; for h in &mut t.hits { h.2 = true; } }
    }

    /// The next block, or nothing while everything is quiet.
    pub fn block(&mut self, n: usize) -> Option<Buf> {
        let busy = self.running || self.rec.is_some() || self.tracks.iter().any(|t| !t.hits.is_empty() || t.on || t.held || t.level > 1e-4 || !t.shape.echo[0].is_empty());
        if !busy { return None; }
        let mut out = Buf::silence(2, n);
        let len = self.step_len();
        let mut from = 0;
        while from < n {
            // Up to the next step, so everything starts on the exact sample.
            let edge = self.left.ceil().max(0.0) as usize;
            let to = if self.running && edge < n - from { from + edge } else { n };
            self.sound(&mut out, from, to);
            if self.running {
                self.left -= (to - from) as f64;
                if to < n {
                    self.step = (self.step + 1) % STEPS;
                    self.left += len;
                    self.play_step(self.step);
                }
            }
            from = to;
        }
        let (g0, d) = (self.volume, (self.beat.volume - self.volume) / n as f32);
        for c in &mut out.ch { for (i, x) in c.iter_mut().enumerate() { *x *= g0 + d * i as f32; } }
        self.volume = self.beat.volume;
        if let Some(r) = &self.rec { if r.send(out.clone()).is_err() { self.rec = None; } }
        Some(out)
    }

    fn play_step(&mut self, step: usize) {
        let snap = self.beat.snap.steps().max(1);
        if step == 0 { self.bar = self.bar.wrapping_add(1); }
        for t in &mut self.tracks {
            if step == 0 { t.row = track_at(&t.rows, self.bar); }
            let steps = t.row.and_then(|i| t.rows.get(i)).map_or(0, |r| r.steps);
            let mut play = t.kind == Kind::Hit && t.repeat && steps >> step & 1 == 1;
            if step % snap == 0 {
                if let Some(on) = t.waiting.take() {
                    if t.kind == Kind::Hit { play = true; } else { if on && !t.on { t.pos = 0.0; } t.on = on; }
                }
            }
            if play { t.hit(); }
            if step == 0 && t.sync && t.on { t.pos = 0.0; }
        }
    }

    fn sound(&mut self, out: &mut Buf, from: usize, to: usize) {
        if from >= to { return; }
        let beat = self.step_len() * 4.0;
        for t in &mut self.tracks {
            let vol = t.volume;
            let (gate, want) = (t.gate, if t.enabled { 1.0 } else { 0.0 });
            // About 5 ms, so switching never clicks.
            let fade = |i: usize| want + (gate - want) * (1.0 - 1.0 / 60.0f32).powi((i - from) as i32);
            for (pos, g, ending, a) in &mut t.hits {
                for i in from..to {
                    let vol = if gate == want { vol * want } else { vol * fade(i) };
                    if *pos >= a.len() || *g <= 0.0 { break; }
                    for c in 0..2 { out.ch[c][i] += a.side(c)[*pos] * *g * vol; }
                    *pos += 1;
                    if *ending { *g -= 1.0 / 240.0; }
                }
            }
            t.hits.retain(|h| h.0 < h.3.len() && h.1 > 0.0);
            if t.kind == Kind::Loop { t.loops(out, from, to, beat); }
            t.gate = if (gate - want).abs() < 1e-4 { want } else { fade(to) };
        }
    }

    pub fn now_playing(&mut self) -> BeatNow {
        let step = if self.running { self.step as f32 + (1.0 - self.left / self.step_len()).clamp(0.0, 0.999) as f32 } else { 0.0 };
        BeatNow { running: self.running, step, subs: self.tracks.iter_mut().map(|t| { let lit = t.lit > 0; t.lit = t.lit.saturating_sub(1); let sounding = t.enabled && (lit || !t.hits.is_empty() || t.on || t.held); Lit { id: t.id, sounding, on: t.on || t.held, waiting: t.waiting.is_some(), track: t.row } }).collect() }
    }
}

impl Track {
    fn loops(&mut self, out: &mut Buf, from: usize, to: usize, beat: f64) {
        let len = self.audio.len();
        let want = if (self.on || self.held) && len > 0 { 1.0 } else { 0.0 };
        let s = &mut self.shape;
        if want == 0.0 && self.level < 1e-4 && s.echo[0].is_empty() { self.level = 0.0; return; }
        let bend = self.x.clamp(-1.0, 1.0) * BEND;
        let bend = if self.notes { bend.round() } else { bend };
        if s.x.is_nan() { s.x = bend; s.y = self.y; }
        if s.axis == Axis::Echo && s.echo[0].is_empty() { let n = (beat * 0.75) as usize; s.echo = [vec![0.0; n.max(1)], vec![0.0; n.max(1)]]; s.at = 0; }
        let mut loud = 0.0f32;
        let (mut gate, open) = (self.gate, if self.enabled { 1.0 } else { 0.0 });
        for i in from..to {
            self.level += (want - self.level) * 0.004;
            // The point glides, so moving it never clicks.
            s.x += (bend - s.x) * 0.0025;
            s.y += (self.y - s.y) * 0.0015;
            let up = (s.y + 1.0) * 0.5;
            let mut semis = self.pitch + s.x;
            if s.axis == Axis::Wobble {
                s.lfo = (s.lfo + 5.5 / SR).fract();
                semis += (s.lfo * std::f32::consts::TAU).sin() * up * up * 3.0;
            }
            let rate = 2f64.powf(semis as f64 / 12.0);
            let mut v = [0.0f32; 2];
            if len > 1 && self.level > 1e-5 {
                self.pos %= len as f64;
                let p = self.pos as usize;
                let f = (self.pos - p as f64) as f32;
                for (c, v) in v.iter_mut().enumerate() {
                    let a = self.audio.side(c);
                    let g = |k: usize| a[k % len];
                    let (y0, y1, y2, y3) = (g(p + len - 1), g(p), g(p + 1), g(p + 2));
                    // Smooth curve through four samples.
                    *v = y1 + 0.5 * f * (y2 - y0 + f * (2.0 * y0 - 5.0 * y1 + 4.0 * y2 - y3 + f * (3.0 * (y1 - y2) + y3 - y0)));
                    *v *= self.level * self.volume;
                }
                self.pos += rate;
            }
            match s.axis {
                Axis::Tone => {
                    // Down is dull, up is thin, the middle changes nothing.
                    let dull = s.y < 0.0;
                    let t = s.y.abs().min(1.0);
                    let hz = if dull { 16_000.0 * (0.012f32).powf(t) } else { 30.0 * (130.0f32).powf(t) };
                    let g = (std::f32::consts::PI * hz / SR).tan();
                    let a = 1.0 / (1.0 + g * (g + 0.9));
                    let mix = (t * 12.0).min(1.0);
                    for c in 0..2 {
                        let d = v[c] - s.low[c];
                        let band = a * s.band[c] + g * a * d;
                        let low = s.low[c] + g * band;
                        s.band[c] = 2.0 * band - s.band[c];
                        s.low[c] = 2.0 * low - s.low[c];
                        let w = if dull { low } else { v[c] - 0.9 * band - low };
                        v[c] += (w - v[c]) * mix;
                    }
                }
                Axis::Volume => { let g = up * up * 4.0; let g = g.min(1.0 + (up - 0.5).max(0.0)); for x in &mut v { *x *= g; } }
                Axis::Wobble => {}
                Axis::Echo => {
                    let n = s.echo[0].len();
                    let (send, back) = (up.min(1.0), 0.25 + up * 0.45);
                    let old = [s.echo[0][s.at], s.echo[1][s.at]];
                    for c in 0..2 { s.echo[c][s.at] = v[c] * send + old[1 - c] * back; v[c] += old[c] * 0.8; loud = loud.max(old[c].abs()); }
                    s.at = (s.at + 1) % n;
                }
            }
            for c in 0..2 { if !v[c].is_finite() { v[c] = 0.0; s.low = [0.0; 2]; s.band = [0.0; 2]; } out.ch[c][i] += v[c] * gate; }
            gate += (open - gate) / 60.0;
        }
        // Forget the echo when it has died away.
        if want == 0.0 && self.level < 1e-4 && s.axis == Axis::Echo && loud < 3e-4 && s.echo.iter().all(|e| e.iter().all(|x| x.abs() < 1e-3)) { s.echo = [vec![], vec![]]; }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::beats::Sub;
    fn click() -> Arc<Buf> { let mut b = Buf::silence(1, 400); b.ch[0][0] = 1.0; Arc::new(b) }
    fn tone(hz: f32, n: usize) -> Arc<Buf> { Arc::new(Buf::mono((0..n).map(|i| (i as f32 * hz * std::f32::consts::TAU / SR).sin() * 0.5).collect())) }
    fn play(p: &mut Player, blocks: usize) -> Vec<f32> { let mut o = vec![]; for _ in 0..blocks { match p.block(480) { Some(b) => o.extend(&b.ch[0]), None => o.extend([0.0; 480]) } } o }
    fn board(subs: Vec<Sub>, bpm: f32) -> Box<Beat> { Box::new(Beat { bpm, volume: 1.0, subs, ..Default::default() }) }
    fn row(l: &[u16]) -> Vec<beats::Track> { l.iter().map(|s| beats::Track { steps: *s, ..Default::default() }).collect() }
    fn starts(x: &[f32]) -> Vec<usize> { x.iter().enumerate().filter(|(_, v)| **v > 0.5).map(|x| x.0).collect() }

    #[test]
    fn hits_land_on_the_exact_sample() {
        let mut p = Player::new();
        let s = Sub { id: 1, tracks: row(&[0x1111]), ..Default::default() };
        p.command(BeatCmd::Board(board(vec![s.clone()], 125.0), vec![click()]));
        p.volume = 1.0;
        assert!(p.block(480).is_none(), "silent and free when stopped");
        p.command(BeatCmd::Run(true));
        let got = starts(&play(&mut p, 1000));
        // 125 beats a minute are 23040 samples apart, over many bars.
        assert_eq!(got.len(), 21, "{got:?}");
        for (i, g) in got.iter().enumerate() { assert!((*g as i64 - i as i64 * 23_040).abs() <= 1, "{i}: {g}"); }
        // Odd speeds must not drift.
        p.command(BeatCmd::Run(false));
        play(&mut p, 5);
        p.command(BeatCmd::Board(board(vec![s], 97.3), vec![click()]));
        p.command(BeatCmd::Run(true));
        let got = starts(&play(&mut p, 6000));
        let beat = 48_000.0 * 60.0 / 97.3f32 as f64;
        for (i, g) in got.iter().enumerate() { assert!((*g as f64 - i as f64 * beat).abs() < 3.0, "{i}: {g}"); }
    }

    #[test]
    fn tracks_switch_and_stay_in_time() {
        // 120 beats a minute: a step is 6000 samples, a bar 96000 or 200 blocks.
        let mut p = Player::new();
        let mk = |a: bool, b: bool, on: bool| { let mut t = row(&[0x1111, 0x4444]); t[0].on = a; t[1].on = b; t[0].bars = 2; board(vec![Sub { id: 1, tracks: t, enabled: on, ..Default::default() }, Sub { id: 2, tracks: row(&[1]), ..Default::default() }], 120.0) };
        let quiet = Arc::new(Buf::silence(1, 10));
        let set = |p: &mut Player, a, b, on| p.command(BeatCmd::Board(mk(a, b, on), vec![click(), quiet.clone()]));
        // Which steps of the bar are heard.
        let steps = |x: &[f32]| starts(x).iter().map(|s| { assert!(s % 6000 < 2 || s % 6000 > 5998, "{s}"); (s + 1) / 6000 % 16 }).collect::<Vec<_>>();
        let (a, b) = (vec![0, 4, 8, 12], vec![2, 6, 10, 14]);
        p.volume = 1.0;
        set(&mut p, true, true, true);
        p.command(BeatCmd::Run(true));
        for want in [&a, &a, &b, &a, &a, &b] { assert_eq!(&steps(&play(&mut p, 200)), want); }
        // Half a bar of A, then A goes off: B takes over at the same place.
        let mut x = play(&mut p, 105);
        set(&mut p, false, true, true);
        x.extend(play(&mut p, 95));
        assert_eq!(steps(&x), [0, 4, 8, 10, 14]);
        assert_eq!(p.now_playing().subs[0].track, Some(1));
        assert_eq!(steps(&play(&mut p, 200)), b);
        // Everything off is silent, and it comes back in the middle of a bar.
        set(&mut p, false, false, true);
        assert!(starts(&play(&mut p, 300)).is_empty());
        set(&mut p, true, false, true);
        assert_eq!(steps(&play(&mut p, 100)), [0, 4], "blocks 100 to 200 are steps 8 to 16");
        // The square on the left silences the sound, and nothing moves.
        assert_eq!(steps(&play(&mut p, 100)), [0, 4]);
        set(&mut p, true, false, false);
        play(&mut p, 1);
        assert!(play(&mut p, 199).iter().all(|v| v.abs() < 0.02));
        set(&mut p, true, false, true);
        assert_eq!(steps(&play(&mut p, 100)), [4]);
    }

    #[test]
    fn a_loop_that_is_off_comes_back_in_time() {
        let run = |off: bool| {
            let mut p = Player::new();
            let mk = |on| board(vec![Sub { id: 1, kind: Kind::Loop, enabled: on, ..Default::default() }], 120.0);
            let t = tone(100.0, 48_000);
            p.command(BeatCmd::Board(mk(true), vec![t.clone()]));
            p.volume = 1.0;
            p.command(BeatCmd::Loop(1, true));
            play(&mut p, 20);
            if off { p.command(BeatCmd::Board(mk(false), vec![t.clone()])); }
            let quiet = play(&mut p, 33);
            if off { assert!(quiet[1000..].iter().all(|v| v.abs() < 1e-3)); p.command(BeatCmd::Board(mk(true), vec![t])); }
            play(&mut p, 5);
            play(&mut p, 5)
        };
        for (a, b) in run(false).iter().zip(run(true)) { assert!((a - b).abs() < 1e-3); }
    }

    #[test]
    fn taps_wait_for_the_beat() {
        let mut p = Player::new();
        p.command(BeatCmd::Board(board(vec![Sub { id: 7, ..Default::default() }], 125.0), vec![click()]));
        p.volume = 1.0;
        p.command(BeatCmd::Tap(7));
        assert_eq!(starts(&play(&mut p, 3)), [0], "at once without a beat");
        p.command(BeatCmd::Run(true));
        play(&mut p, 20);
        p.command(BeatCmd::Tap(7));
        assert!(p.now_playing().subs[0].waiting, "waiting");
        assert!((starts(&play(&mut p, 60))[0] as i64 - (23_040 - 9600)).abs() <= 1);
        assert!(starts(&play(&mut p, 100)).is_empty(), "only once");
        p.beat.snap = Snap::Off;
        p.command(BeatCmd::Tap(7));
        assert_eq!(starts(&play(&mut p, 1)), [0]);
    }

    #[test]
    fn loops_go_round_and_bend() {
        let mut p = Player::new();
        let hz = |x: &[f32]| x.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 * SR / x.len() as f32;
        let mk = |s: Sub| board(vec![Sub { id: 1, kind: Kind::Loop, ..s }], 120.0);
        p.command(BeatCmd::Board(mk(Sub::default()), vec![tone(400.0, 4800)]));
        p.volume = 1.0;
        p.command(BeatCmd::Loop(1, true));
        play(&mut p, 30);
        assert!((hz(&play(&mut p, 100)) - 400.0).abs() < 8.0, "goes on after its end");
        p.command(BeatCmd::Pad(1, 1.0, 0.0));
        play(&mut p, 30);
        assert!((hz(&play(&mut p, 100)) - 800.0).abs() < 12.0, "an octave up");
        for axis in [Axis::Tone, Axis::Volume, Axis::Wobble, Axis::Echo] {
            for y in [-1.0, 0.0, 1.0] {
                p.command(BeatCmd::Board(mk(Sub { axis, y, ..Default::default() }), vec![tone(400.0, 4800)]));
                play(&mut p, 60);
                let x = play(&mut p, 60);
                let top = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
                assert!(top.is_finite() && top < 2.0, "{axis:?} {y}: {top}");
                if y == 0.0 { assert!(top > 0.3, "{axis:?} in the middle is heard: {top}"); }
                if axis == Axis::Tone && y != 0.0 { assert!(top < 0.35, "{y} filters: {top}"); }
            }
        }
        p.command(BeatCmd::Loop(1, false));
        play(&mut p, 1500);
        assert!(p.block(480).is_none(), "really stops");
        p.command(BeatCmd::Hold(1, true));
        assert!(play(&mut p, 20).iter().any(|v| *v > 0.1));
        p.silence();
        play(&mut p, 1500);
        assert!(p.block(480).is_none());
    }

    #[test]
    fn recording_gets_every_sample() {
        let (tx, rx) = crossbeam_channel::unbounded();
        let mut p = Player::new();
        p.command(BeatCmd::Board(board(vec![Sub { id: 1, tracks: row(&[1]), ..Default::default() }], 120.0), vec![click()]));
        p.volume = 1.0;
        p.command(BeatCmd::Record(Some(tx)));
        p.command(BeatCmd::Run(true));
        let heard = play(&mut p, 50);
        p.command(BeatCmd::Record(None));
        let got: Vec<f32> = rx.iter().flat_map(|b| b.ch[0].clone()).collect();
        assert_eq!(got, heard);
    }
}
