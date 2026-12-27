//! Bass, loudness and party effects.

use super::filters::{Biquad, Kind};
use super::*;
use std::f32::consts::{PI, TAU};

/// Splits off everything below a frequency. What is left over plus this is exactly the input.
#[derive(Clone, Copy, Default)]
struct Low { a: Biquad, b: Biquad }
impl Low {
    fn set(&mut self, hz: f32) { self.a.set(Kind::LowPass, hz, 0.54, 0.0); self.b.set(Kind::LowPass, hz, 1.31, 0.0); }
    fn run(&mut self, x: f32) -> f32 { self.b.run(self.a.run(x)) }
}

/// [Amount, Frequency, Harmonics] bass that also works on small speakers
#[derive(Default)]
pub struct BassBoost { low: [Low; 2], hp: [Biquad; 2] }
impl Fx for BassBoost {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let g = db(p[0] * 20.0);
        for (c, ch) in buf.ch.iter_mut().enumerate() {
            self.low[c].set(p[1] * 1.25);
            self.hp[c].set(Kind::HighPass, p[1] * 1.6, 0.7, 0.0);
            for x in ch.iter_mut() {
                let lo = self.low[c].run(*x);
                // Rounds off instead of crackling when it gets too much.
                let big = (lo * g / 1.4).tanh() * 1.4;
                // Overtones make the ear hear bass that a small speaker can't play.
                let over = self.hp[c].run((lo * g * 1.6).tanh()) * p[2] * 0.55;
                *x += (big - lo + over) * (p[0] * 5.0).min(1.0);
            }
        }
    }
}

/// [Amount] bass so heavy that the car boot rattles
pub struct Rattle { low: [Low; 2], res: [[Biquad; 3]; 2], rng: Rng, env: [f32; 2] }
impl Rattle { pub fn new() -> Self { Rattle { low: Default::default(), res: Default::default(), rng: Rng(0x51ab_33f1), env: [0.0; 2] } } }
impl Fx for Rattle {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let g = db(p[0] * 12.0);
        for (c, ch) in buf.ch.iter_mut().enumerate() {
            self.low[c].set(120.0);
            for (r, hz) in self.res[c].iter_mut().zip([230.0, 610.0, 1450.0]) { r.set(Kind::BandPass, hz, 5.0, 0.0); }
            for x in ch.iter_mut() {
                let lo = self.low[c].run(*x);
                self.env[c] += (lo.abs() - self.env[c]) * 0.002;
                // The metal only touches at the top of each bass wave.
                let hit = (lo.abs() - self.env[c] * 1.1).max(0.0) * 9.0;
                let n = self.rng.bi() * hit.min(1.0);
                let r: f32 = self.res[c].iter_mut().map(|b| b.run(n)).sum();
                *x += ((lo * g / 1.3).tanh() * 1.3 - lo) * (p[0] * 5.0).min(1.0) + r * p[0] * 1.6;
            }
        }
    }
}

/// [Amount] as loud as it goes without crackling
#[derive(Default)]
pub struct Maximizer { env: f32, slow: f32 }
impl Fx for Maximizer {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let g = db(p[0] * 26.0);
        let (fast, slow) = (coef(45.0), coef(400.0));
        for i in 0..buf.len() {
            let v = buf.ch.iter().fold(0.0f32, |m, c| m.max(c[i].abs())) * g;
            self.env = v.max(v + (self.env - v) * fast);
            // The slow part keeps the volume steady, the fast part catches peaks.
            self.slow = if v > self.slow { v + (self.slow - v) * coef(8.0) } else { v + (self.slow - v) * slow };
            let e = self.env.max(self.slow * 0.8);
            let k = g * if e > 0.9 { 0.9 / e } else { 1.0 };
            for c in &mut buf.ch { c[i] *= k; }
        }
    }
}

/// [Bpm, Depth] the volume dips on every beat, like in dance music
#[derive(Default)]
pub struct Pump { ph: f32 }
impl Fx for Pump {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            let t = step(&mut self.ph, p[0] / 60.0);
            // Down in 8 ms, then a slow rise.
            let down = (t / (0.008 * p[0] / 60.0)).min(1.0);
            let up = (t / 0.62).min(1.0);
            let g = 1.0 - p[1] * down * (1.0 - up * up * (3.0 - 2.0 * up));
            for c in &mut buf.ch { c[i] *= g; }
        }
    }
}

/// [Amount] takes out what is the same on both sides, which is usually the singer
#[derive(Default)]
pub struct VocalCut { low: Low, high: Low }
impl Fx for VocalCut {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        if buf.channels() < 2 { return; }
        self.low.set(170.0);
        self.high.set(8500.0);
        let (l, r) = buf.ch.split_at_mut(1);
        for (l, r) in l[0].iter_mut().zip(r[0].iter_mut()) {
            let m = (*l + *r) * 0.5;
            // Bass and drums are in the middle too, so those stay.
            let words = self.high.run(m) - self.low.run(m);
            *l -= words * p[0];
            *r -= words * p[0];
        }
    }
}

pub const TUNES: &[&str] = &["Octaves", "Power", "Major", "Minor", "Dream"];
const TUNE: [[f32; 4]; 5] = [[0.0, 12.0, 24.0, 36.0], [0.0, 7.0, 12.0, 19.0], [0.0, 4.0, 7.0, 12.0], [0.0, 3.0, 7.0, 12.0], [0.0, 7.0, 14.0, 16.0]];
/// [Pitch, Chord, Ring, Mix] strings that ring along with the sound
pub struct Strings { l: Vec<Line>, z: [f32; 8] }
impl Strings { pub fn new() -> Self { Strings { l: vec![Line::new(2048); 8], z: [0.0; 8] } } }
impl Fx for Strings {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let tune = TUNE[(p[1] as usize).min(4)];
        for (c, ch) in buf.ch.iter_mut().enumerate() {
            for x in ch.iter_mut() {
                let mut wet = 0.0;
                for k in 0..4 {
                    let i = c * 4 + k;
                    let d = SR / (p[0] * semis(tune[k])) * (1.0 + 0.0015 * c as f32);
                    let y = self.l[i].read(d.min(2040.0) - 1.0);
                    // A little less treble on each round, like a real string.
                    self.z[i] += (y - self.z[i]) * 0.62;
                    self.l[i].push(*x * (1.0 - p[2]) * 2.2 + self.z[i] * p[2]);
                    wet += self.z[i];
                }
                *x = mix(*x, wet * 0.8, p[3]);
            }
        }
    }
    fn tail(&self, p: &[f32]) -> f32 { (p[2] * 3.0).min(3.0) }
}

/// [Rate, Depth] a hand that pushes the record back and forth
pub struct Scratch { l: [Line; 2], ph: f32, depth: f32, rng: Rng }
impl Scratch { pub fn new() -> Self { Scratch { l: [Line::new(32_768), Line::new(32_768)], ph: 0.0, depth: 0.5, rng: Rng(0x1f3d_9c27) } } }
impl Fx for Scratch {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            // Every push is a bit different. Some are left out.
            if step(&mut self.ph, p[0]) + p[0] / SR >= 1.0 { let r = self.rng.next(); self.depth = if r < 0.3 { 0.0 } else { r }; }
            let d = (0.5 - 0.5 * (TAU * self.ph).cos()) * self.depth * p[1] * 0.42 / p[0].max(0.5) * SR;
            for (c, ch) in buf.ch.iter_mut().enumerate() { self.l[c].push(ch[i]); ch[i] = self.l[c].read(d.min(32_000.0)); }
        }
    }
}

/// [Time, Bounce, Mix] echoes that come faster and faster, like a ball that is let go
pub struct Bounce { l: [Line; 2] }
impl Bounce { pub fn new() -> Self { Bounce { l: [Line::new(SR as usize * 5), Line::new(SR as usize * 5)] } } }
impl Fx for Bounce {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let mut taps = [(0usize, 0.0f32); 14];
        let (mut t, mut at, mut g) = (p[0], 0.0, 1.0);
        for x in &mut taps { at += t; g *= 0.5 + p[1] * 0.42; *x = (((at * SR) as usize).min(SR as usize * 5 - 1), g); t *= p[1]; }
        for (c, ch) in buf.ch.iter_mut().enumerate() {
            for x in ch.iter_mut() {
                self.l[c].push(*x);
                let wet: f32 = taps.iter().map(|(d, g)| self.l[c].at(*d) * g).sum();
                *x += wet * p[2];
            }
        }
    }
    fn tail(&self, p: &[f32]) -> f32 { (p[0] / (1.0 - p[1]).max(0.1)).min(5.0) }
}

/// [Size, Mix] shouting into a canyon: late, dark echoes from different walls
pub struct Canyon { l: [Line; 2], z: [f32; 6] }
impl Canyon { pub fn new() -> Self { Canyon { l: [Line::new(SR as usize * 3), Line::new(SR as usize * 3)], z: [0.0; 6] } } }
impl Fx for Canyon {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let walls = [(0.41, 0.55, 0), (0.67, 0.42, 1), (0.98, 0.34, 0)];
        for i in 0..buf.len() {
            let mut wet = [0.0f32; 2];
            for (k, (t, g, side)) in walls.iter().enumerate() {
                for c in 0..2 {
                    let d = (t * (0.4 + p[0] * 1.6) * (1.0 + 0.07 * c as f32) * SR).min(SR * 2.9);
                    let y = self.l[c].read(d);
                    // Each metre of air swallows treble.
                    self.z[k * 2 + c] += (y - self.z[k * 2 + c]) * (0.30 - 0.07 * k as f32);
                    wet[c] += self.z[k * 2 + c] * g * if c == *side { 1.0 } else { 0.45 };
                }
            }
            for c in 0..2 {
                let x = buf.side(c)[i];
                self.l[c].push(x + wet[1 - c] * 0.5);
            }
            for (c, ch) in buf.ch.iter_mut().enumerate() { ch[i] = ch[i] * (1.0 - p[1] * 0.3) + wet[c] * p[1] * 1.5; }
        }
    }
    fn tail(&self, p: &[f32]) -> f32 { 2.0 + p[0] * 4.0 }
}

/// [Seconds, Every] the power goes out: the sound slows down to nothing and comes back
pub struct PowerCut { l: [Line; 2], ph: f32, d: f32 }
impl PowerCut { pub fn new() -> Self { PowerCut { l: [Line::new(SR as usize * 2), Line::new(SR as usize * 2)], ph: 0.0, d: 0.0 } } }
impl Fx for PowerCut {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            let t = step(&mut self.ph, 1.0 / p[1].max(p[0] * 1.2)) * p[1].max(p[0] * 1.2);
            // The last part of each round is the power cut.
            let u = ((t - (p[1].max(p[0] * 1.2) - p[0])) / p[0]).clamp(0.0, 1.0);
            let speed = 1.0 - u;
            self.d = if u > 0.0 { (self.d + 1.0 - speed).min(SR * 1.9) } else { 0.0 };
            let g = (speed * 5.0).min(1.0) * (t / 0.01).min(1.0);
            for (c, ch) in buf.ch.iter_mut().enumerate() { self.l[c].push(ch[i]); ch[i] = self.l[c].read(self.d) * (PI * 0.5 * g).sin(); }
        }
    }
}
