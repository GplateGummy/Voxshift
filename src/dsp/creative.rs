//! Bigger effects made of several parts: rooms, throats, speakers, codecs and space.

use super::analysis::PitchTracker;
use super::filters::{Biquad, Kind};
use super::*;
use std::f32::consts::{PI, TAU};

fn bq(kind: Kind, hz: f32, q: f32, g: f32) -> Biquad { let mut b = Biquad::default(); b.set(kind, hz, q, g); b }

/// Two crossfading taps that change pitch cheaply. Used inside feedback loops.
struct Grain { l: Line, ph: f32 }
impl Grain {
    fn new() -> Self { Grain { l: Line::new(8000), ph: 0.0 } }
    fn run(&mut self, x: f32, ratio: f32) -> f32 {
        const W: f32 = 2600.0;
        self.l.push(x);
        self.ph = (self.ph + (1.0 - ratio) / W).rem_euclid(1.0);
        let q = (self.ph + 0.5) % 1.0;
        let w = |p: f32| (PI * p).sin().powi(2);
        self.l.read(self.ph * W + 4.0) * w(self.ph) + self.l.read(q * W + 4.0) * w(q)
    }
}

/// [Size, Shift, Amount, Mix] a reverb whose echoes climb in pitch
pub struct Shimmer { rv: super::time::Reverb, g: [Grain; 2], fb: [Vec<f32>; 2], lp: [Biquad; 2] }
impl Shimmer { pub fn new() -> Self { Shimmer { rv: super::time::Reverb::new(), g: [Grain::new(), Grain::new()], fb: [vec![], vec![]], lp: [bq(Kind::LowPass, 5200.0, 0.6, 0.0); 2] } } }
impl Fx for Shimmer {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let n = buf.len();
        let mut wet = buf.clone();
        for c in 0..2 {
            self.fb[c].resize(n, 0.0);
            for i in 0..n { wet.ch[c][i] += self.fb[c][i] * p[2] * 0.85; }
        }
        self.rv.run(&mut wet, &[p[0], 0.25, 1.0, 20.0, 1.0]);
        let r = semis(p[1]);
        for c in 0..2 {
            for i in 0..n {
                // The reverb keeps 30% of its input; take that out so only the tail loops.
                let tail = wet.ch[c][i] - (buf.ch[c][i] + self.fb[c][i] * p[2] * 0.85) * 0.3;
                self.fb[c][i] = self.lp[c].run(self.g[c].run(tail, r)).clamp(-1.0, 1.0);
                buf.ch[c][i] = buf.ch[c][i] * (1.0 - p[3] * 0.6) + tail * p[3];
            }
        }
    }
    fn tail(&self, p: &[f32]) -> f32 { 2.0 + p[0] * 6.0 }
}

/// [Tension, Decay, Mix] the boingy reverb inside old guitar amps
pub struct Spring { ap: [[f32; 40]; 2], l: [Line; 2], z: [f32; 2] }
impl Spring { pub fn new() -> Self { Spring { ap: [[0.0; 40]; 2], l: [Line::new(4096), Line::new(4096)], z: [0.0; 2] } } }
impl Fx for Spring {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let a = -0.72 + 0.35 * p[0];
        for i in 0..buf.len() {
            for (s, c) in buf.ch.iter_mut().enumerate() {
                let d = self.l[s].at(1720 + s * 131);
                self.z[s] += (d - self.z[s]) * 0.35;
                // Many small allpasses in a row smear high and low apart, like a real spring.
                let mut y = c[i] * 0.5 + self.z[s] * p[1];
                for z in &mut self.ap[s] { let o = a * y + *z; *z = y - a * o + 1e-24; y = o; }
                self.l[s].push(y);
                c[i] = c[i] * (1.0 - p[2] * 0.4) + y * p[2] * 1.3;
            }
        }
    }
    fn tail(&self, p: &[f32]) -> f32 { 0.4 + 3.0 * p[1] }
}

/// [Size m, Distance m, Hardness] reflections off six walls, then a short tail
pub struct Room { l: Line, lp: [Biquad; 2], rv: super::time::Reverb }
impl Room { pub fn new() -> Self { Room { l: Line::new(24_000), lp: [Biquad::default(); 2], rv: super::time::Reverb::new() } } }
impl Fx for Room {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let (w, d, hard) = (p[0], p[1].min(p[0] * 0.9), 0.35 + 0.6 * p[2]);
        // (extra path in metres, loudness, side) for walls, floor, ceiling and two double bounces.
        let near = d.max(0.3);
        let mut taps = [(0usize, 0.0f32, 0.0f32); 10];
        for (k, (far, bounces, side)) in [(w * 0.9, 1, -0.8), (w * 1.13, 1, 0.8), (w * 1.41, 1, -0.3), (w * 1.7, 1, 0.35), (2.6, 1, 0.0), (3.4, 1, 0.1), (w * 2.05, 2, 0.6), (w * 2.4, 2, -0.6), (w * 2.93, 2, 0.2), (w * 3.5, 3, -0.2)].into_iter().enumerate() {
            let path = near + far;
            taps[k] = (((path - near) / 343.0 * SR) as usize, hard.powi(bounces) * near.max(1.0) / path, side);
        }
        self.lp.iter_mut().for_each(|b| b.set(Kind::LowPass, 2500.0 + 9000.0 * p[2], 0.6, 0.0));
        let direct = (1.0 / near).clamp(0.25, 1.0);
        let dry = buf.clone();
        for i in 0..buf.len() {
            self.l.push((dry.ch[0][i] + dry.ch[1][i]) * 0.5);
            let mut o = [0.0; 2];
            for (t, g, s) in taps { let v = self.l.at(t.min(23_000)) * g; o[0] += v * (1.0 - s.max(0.0)); o[1] += v * (1.0 + s.min(0.0)); }
            for c in 0..2 { buf.ch[c][i] = self.lp[c].run(o[c]) * 0.55; }
        }
        let refl = buf.clone();
        self.rv.run(buf, &[(w / 40.0).clamp(0.05, 0.9), 1.0 - p[2] * 0.8, 1.0, 5.0, 0.9]);
        for c in 0..2 { for i in 0..buf.len() { buf.ch[c][i] = dry.ch[c][i] * direct + refl.ch[c][i] + (buf.ch[c][i] - refl.ch[c][i] * 0.3) * 0.5 * p[2]; } }
    }
    fn tail(&self, p: &[f32]) -> f32 { 0.5 + p[0] / 12.0 }
}

/// [Detune cents, Delay ms, Width] two extra takes, left and right
pub struct Doubler { g: [Grain; 2], l: Line, ph: f32 }
impl Doubler { pub fn new() -> Self { Doubler { g: [Grain::new(), Grain::new()], l: Line::new(4000), ph: 0.0 } } }
impl Fx for Doubler {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            let x = (buf.ch[0][i] + buf.ch[1][i]) * 0.5;
            self.l.push(x);
            let drift = 1.0 + 0.3 * (step(&mut self.ph, 0.37) * TAU).sin();
            let d = p[1] * 0.001 * SR;
            let a = self.g[0].run(self.l.read(d), semis(p[0] * drift / 100.0));
            let b = self.g[1].run(self.l.read(d * 1.37), semis(-p[0] * drift / 100.0));
            buf.ch[0][i] = buf.ch[0][i] * 0.75 + a * 0.6 + b * 0.6 * (1.0 - p[2]);
            buf.ch[1][i] = buf.ch[1][i] * 0.75 + b * 0.6 + a * 0.6 * (1.0 - p[2]);
        }
    }
}

/// [Amount, Tone Hz] a real sub one octave down, made by counting waves
#[derive(Default)]
pub struct SubOctave { lp: [Biquad; 2], out: [Biquad; 2], env: f32, sign: f32, last: f32, flip: f32 }
impl Fx for SubOctave {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        if self.flip == 0.0 { self.flip = 1.0; self.lp = [bq(Kind::LowPass, 260.0, 0.8, 0.0); 2]; }
        self.out.iter_mut().for_each(|b| b.set(Kind::LowPass, p[1], 0.8, 0.0));
        let fall = coef(30.0);
        for i in 0..buf.len() {
            let x = buf.ch.iter().map(|c| c[i]).sum::<f32>() / buf.ch.len() as f32;
            let y = { let a = self.lp[0].run(x); self.lp[1].run(a) };
            self.env = y.abs().max(self.env * fall);
            let s = if y > self.env * 0.15 { 1.0 } else if y < -self.env * 0.15 { -1.0 } else { self.sign };
            if s > 0.0 && self.sign <= 0.0 { self.flip = -self.flip; }
            self.sign = s;
            self.last += (self.flip - self.last) * 0.02;
            let sub = { let a = self.out[0].run(self.last * self.env * 1.6); self.out[1].run(a) };
            buf.ch.iter_mut().for_each(|c| c[i] += sub * p[0]);
        }
    }
}

/// [Amount] fuzzy octave up
#[derive(Default)]
pub struct OctaveUp { hp: [Biquad; 2], lp: [Biquad; 2] }
impl Fx for OctaveUp {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for (k, c) in buf.ch.iter_mut().enumerate() {
            self.hp[k].set(Kind::HighPass, 180.0, 0.7, 0.0);
            self.lp[k].set(Kind::LowPass, 6500.0, 0.7, 0.0);
            for x in c.iter_mut() { let y = self.lp[k].run(self.hp[k].run(x.abs() * 1.8)); *x = mix(*x, y, p[0]); }
        }
    }
}

/// [Amount, Roughness] the vocal cords beat at half speed, like a real growl
pub struct Growl { t: PitchTracker, hz: f32, ph: f32, r: Rng, j: f32, lp: [Biquad; 2] }
impl Growl { pub fn new() -> Self { Growl { t: PitchTracker::new(), hz: 110.0, ph: 0.0, r: Rng(777), j: 0.0, lp: [bq(Kind::LowShelf, 220.0, 0.7, 4.0); 2] } } }
impl Fx for Growl {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        self.t.push(&buf.mono_copy());
        let want = self.t.get().unwrap_or(self.hz);
        for i in 0..buf.len() {
            self.hz += (want - self.hz) * 0.0008;
            self.j += (self.r.bi() - self.j) * 0.004;
            let hz = self.hz * 0.5 * (1.0 + self.j * p[1] * 3.0);
            let a = step(&mut self.ph, hz) * TAU;
            // Half and third harmonics of the voice with a bit of chaos.
            let m = 0.5 + 0.5 * (a.sin() * 0.75 + (a * 0.5 + self.j * 9.0 * p[1]).sin() * 0.25);
            let g = 1.0 - p[0] * m * 0.9;
            for (c, f) in buf.ch.iter_mut().zip(&mut self.lp) {
                let y = c[i] * g * (1.0 + p[0] * 0.7);
                c[i] = mix(c[i], f.run((y * (1.0 + 2.5 * p[0])).tanh() / (1.0 + p[0])), (p[0] * 1.6).min(1.0));
            }
        }
    }
}

/// [Amount, Rate] creaky, tired voice made of single pulses
pub struct Fry { ph: f32, hz: f32, r: Rng, g: f32 }
impl Fry { pub fn new() -> Self { Fry { ph: 0.0, hz: 40.0, r: Rng(1313), g: 1.0 } } }
impl Fx for Fry {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            let was = step(&mut self.ph, self.hz);
            if self.ph < was { self.hz = p[1] * (0.65 + 0.7 * self.r.next()); }
            let t = (1.0 - p[0]) + p[0] * 1.5 * (-self.ph * 5.0).exp();
            self.g += (t - self.g) * 0.03;
            buf.ch.iter_mut().for_each(|c| c[i] *= self.g);
        }
    }
}

/// [Amount, Tone] adds air that follows the shape of your voice
pub struct Breath { f: [[Biquad; 2]; 6], env: [f32; 6], n: Rng, hz: f32 }
impl Breath { pub fn new() -> Self { Breath { f: [[Biquad::default(); 2]; 6], env: [0.0; 6], n: Rng(90_210), hz: 0.0 } } }
impl Fx for Breath {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        if self.hz != p[1] {
            self.hz = p[1];
            for (i, f) in self.f.iter_mut().enumerate() { let hz = p[1] * 0.5 * 1.6f32.powi(i as i32); f.iter_mut().for_each(|b| b.set(Kind::BandPass, hz.min(15_000.0), 1.8, 0.0)); }
        }
        let (at, re) = (coef(5.0), coef(45.0));
        for i in 0..buf.len() {
            let x = buf.ch.iter().map(|c| c[i]).sum::<f32>() / buf.ch.len() as f32;
            let n = self.n.bi();
            let mut y = 0.0;
            for (f, e) in self.f.iter_mut().zip(&mut self.env) {
                let a = f[0].run(x).abs();
                *e = a + (*e - a) * if a > *e { at } else { re };
                y += f[1].run(n) * *e;
            }
            buf.ch.iter_mut().for_each(|c| c[i] = c[i] * (1.0 - p[0] * 0.35) + y * p[0] * 5.0);
        }
    }
}

fn mu(x: f32) -> f32 {
    // 8-bit mu-law, the format phone networks use.
    let y = x.clamp(-1.0, 1.0).signum() * (1.0 + 255.0 * x.abs().min(1.0)).ln() / 256f32.ln();
    let q = (y * 127.0).round() / 127.0;
    q.signum() * (256f32.powf(q.abs()) - 1.0) / 255.0
}
pub const LINES: &[&str] = &["Landline", "Mobile", "Satellite"];
/// [Line, Noise] real phone band, real phone format
pub struct PhoneLine { hp: [[Biquad; 2]; 2], lp: [[Biquad; 3]; 2], post: [[Biquad; 2]; 2], ph: f32, h: [f32; 2], n: super::noise::Colored, kind: f32, hold: usize, r: Rng }
impl PhoneLine { pub fn new() -> Self { PhoneLine { hp: Default::default(), lp: Default::default(), post: Default::default(), ph: 0.0, h: [0.0; 2], n: super::noise::Colored::new(808), kind: -1.0, hold: 0, r: Rng(515) } } }
impl Fx for PhoneLine {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        if self.kind != p[0] {
            self.kind = p[0];
            let (lo, hi, peak) = [(300.0, 3300.0, 1600.0), (220.0, 3500.0, 2300.0), (420.0, 2700.0, 1300.0)][(p[0] as usize).min(2)];
            for c in 0..2 {
                self.hp[c].iter_mut().for_each(|b| b.set(Kind::HighPass, lo, 0.75, 0.0));
                self.lp[c].iter_mut().for_each(|b| b.set(Kind::LowPass, hi, 0.75, 0.0));
                self.post[c][0].set(Kind::LowPass, hi, 0.75, 0.0);
                self.post[c][1].set(Kind::Peak, peak, 1.1, 5.0);
            }
        }
        for i in 0..buf.len() {
            self.ph += 8000.0 / SR;
            let take = self.ph >= 1.0;
            if take { self.ph -= 1.0; }
            // Mobile networks drop whole 20 ms packets.
            if self.hold > 0 { self.hold -= 1; } else if p[0] > 0.5 && self.r.next() < 0.000_012 * p[0] { self.hold = 960; }
            let n = self.n.next(1) * p[1] * 0.03;
            for (k, c) in buf.ch.iter_mut().enumerate() {
                let mut x = c[i] * 1.5 + n;
                for b in &mut self.hp[k] { x = b.run(x); }
                for b in &mut self.lp[k] { x = b.run(x); }
                if take { self.h[k] = if self.hold > 0 { self.h[k] * 0.98 } else { mu(x) }; }
                let y = self.post[k][0].run(self.h[k]);
                c[i] = self.post[k][1].run(y) * 0.8;
            }
        }
    }
}

pub const BOXES: &[&str] = &["Radio", "Megaphone", "Laptop", "Toy", "Guitar amp", "Car", "Intercom"];
type Shape = (f32, f32, f32, [(f32, f32, f32); 4]);
const SHAPES: [Shape; 7] = [
    // low cut, high cut, drive, then (Hz, dB, Q) bumps measured from typical small speakers
    (180.0, 4200.0, 0.35, [(420.0, 6.0, 1.6), (900.0, -4.0, 1.2), (1900.0, 7.0, 1.8), (3100.0, 4.0, 2.4)]),
    (480.0, 5200.0, 0.8, [(780.0, 9.0, 2.6), (1500.0, 12.0, 2.8), (2600.0, 8.0, 3.2), (4100.0, -6.0, 1.5)]),
    (260.0, 13000.0, 0.1, [(620.0, 5.0, 2.0), (1300.0, -3.0, 1.0), (3400.0, 6.0, 2.2), (7800.0, 5.0, 2.0)]),
    (600.0, 6000.0, 0.55, [(1100.0, 11.0, 4.5), (2300.0, 9.0, 5.0), (3900.0, 8.0, 5.0), (700.0, 4.0, 3.0)]),
    (85.0, 5000.0, 0.45, [(120.0, 5.0, 1.4), (420.0, -5.0, 0.9), (2600.0, 7.0, 1.5), (3900.0, 4.0, 2.0)]),
    (60.0, 9000.0, 0.15, [(95.0, 8.0, 1.6), (260.0, 3.0, 1.0), (1100.0, -4.0, 0.8), (3000.0, 2.0, 1.2)]),
    (380.0, 3600.0, 0.5, [(650.0, 5.0, 2.2), (1250.0, 8.0, 3.0), (2200.0, 6.0, 2.6), (3000.0, 3.0, 2.0)]),
];
/// [Speaker, Drive, Mix] plays the sound through a small speaker
pub struct Speaker { f: [[Biquad; 8]; 2], kind: f32 }
impl Speaker { pub fn new() -> Self { Speaker { f: Default::default(), kind: -1.0 } } }
impl Fx for Speaker {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let s = SHAPES[(p[0] as usize).min(6)];
        if self.kind != p[0] {
            self.kind = p[0];
            for f in &mut self.f {
                f[0].set(Kind::HighPass, s.0, 0.8, 0.0);
                f[1].set(Kind::HighPass, s.0, 0.6, 0.0);
                for (k, (hz, g, q)) in s.3.iter().enumerate() { f[2 + k].set(Kind::Peak, *hz, *q, *g); }
                f[6].set(Kind::LowPass, s.1, 0.8, 0.0);
                f[7].set(Kind::LowPass, s.1, 0.6, 0.0);
            }
        }
        let d = 1.0 + 9.0 * (s.2 * p[1] * 2.0);
        for (c, f) in buf.ch.iter_mut().zip(&mut self.f) {
            for x in c.iter_mut() {
                let low = f[0].run(*x);
                let mut y = f[1].run(low);
                // Paper cones push out further than they pull in.
                let v = y * d;
                y = (v + 0.12 * v * v).tanh() / d.powf(0.75);
                for b in &mut f[2..8] { y = b.run(y); }
                *x = mix(*x, y * 0.7, p[2]);
            }
        }
    }
}

/// [Speed, Drive, Mix] a spinning organ speaker
pub struct Rotary { x: Biquad, y: Biquad, h: Line, d: Line, a: f32, b: f32, fast: f32 }
impl Rotary { pub fn new() -> Self { Rotary { x: bq(Kind::LowPass, 800.0, 0.7, 0.0), y: bq(Kind::HighPass, 800.0, 0.7, 0.0), h: Line::new(600), d: Line::new(600), a: 0.0, b: 0.0, fast: 0.0 } } }
impl Fx for Rotary {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            // Heavy rotors take a second to change speed.
            self.fast += (p[0] - self.fast) * 0.000_03;
            let x = (buf.ch[0][i] + buf.ch[1][i]) * 0.5;
            let x = (x * (1.0 + 4.0 * p[1])).tanh() / (1.0 + 2.0 * p[1]);
            self.h.push(self.y.run(x));
            self.d.push(self.x.run(x));
            let a = step(&mut self.a, 0.8 + 6.0 * self.fast) * TAU;
            let b = step(&mut self.b, 0.7 + 5.1 * self.fast) * TAU;
            for c in 0..2 {
                let s = c as f32 * PI * 0.5;
                let horn = self.h.read(40.0 + 26.0 * (a + s).sin()) * (0.7 + 0.35 * (a + s + 0.6).cos());
                let drum = self.d.read(40.0 + 9.0 * (b + s).sin()) * (0.85 + 0.15 * (b + s).cos());
                buf.ch[c][i] = mix(buf.ch[c][i], (horn + drum) * 1.2, p[2]);
            }
        }
    }
}

/// [Meters, Room] quieter, duller and more echo, as in real life
pub struct Distance { lp: [[Biquad; 2]; 2], rv: super::time::Reverb, m: f32 }
impl Distance { pub fn new() -> Self { Distance { lp: Default::default(), rv: super::time::Reverb::new(), m: -1.0 } } }
impl Fx for Distance {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        if self.m != p[0] {
            self.m = p[0];
            let hz = (18_000.0 / (1.0 + p[0] * 0.09)).max(700.0);
            self.lp.iter_mut().flatten().for_each(|b| b.set(Kind::LowPass, hz, 0.6, 0.0));
        }
        let far = (p[0] / 60.0).min(1.0).sqrt() * p[1];
        self.rv.run(buf, &[0.35 + 0.5 * far, 0.55, far, 8.0 + p[0].min(100.0), 1.0]);
        let g = 1.0 / (1.0 + p[0] * 0.12);
        for (c, f) in buf.ch.iter_mut().zip(&mut self.lp) { for x in c.iter_mut() { let y = f[0].run(*x); *x = f[1].run(y) * g.max(0.12); } }
    }
    fn tail(&self, p: &[f32]) -> f32 { 0.5 + 3.0 * p[1] }
}

pub const PATTERNS: &[&str] = &["x-x-x-x-", "x-xx-xx-", "xxx-xxx-", "x--x--x-", "xx-x-xx-", "xxxxxxx-"];
/// [Rate, Pattern, Depth, Smooth] chops the sound to a rhythm
#[derive(Default)]
pub struct Slicer { ph: f32, g: f32 }
impl Fx for Slicer {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let pat = PATTERNS[(p[1] as usize).min(PATTERNS.len() - 1)].as_bytes();
        let k = coef(0.5 + p[3] * 30.0);
        for i in 0..buf.len() {
            let on = pat[(step(&mut self.ph, p[0] / 8.0) * 8.0) as usize % 8] == b'x';
            let t = if on { 1.0 } else { 1.0 - p[2] };
            self.g = t + (self.g - t) * k;
            buf.ch.iter_mut().for_each(|c| c[i] *= self.g);
        }
    }
}

pub const SWEEPS: &[&str] = &["LowPass", "HighPass", "BandPass"];
/// [Rate, Low, High, Q, Type]
#[derive(Default)]
pub struct FilterSweep { ph: f32, s: [[f32; 2]; 2] }
impl Fx for FilterSweep {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            let m = 0.5 - 0.5 * (step(&mut self.ph, p[0]) * TAU).cos();
            let f = 2.0 * (PI * (p[1] * (p[2] / p[1]).powf(m)).clamp(20.0, 7500.0) / SR).sin();
            for (c, s) in buf.ch.iter_mut().zip(&mut self.s) {
                s[0] += f * s[1];
                let hp = c[i] - s[0] - s[1] / p[3].max(0.5);
                s[1] += f * hp;
                c[i] = [s[0], hp, s[1]][(p[4] as usize).min(2)];
            }
        }
    }
}

/// [Rate, Sharpness, Mix] slides through A E I O U, like a talk box
#[derive(Default)]
pub struct TalkBox { ph: f32, f: [[Biquad; 3]; 2] }
impl Fx for TalkBox {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        const V: [[f32; 3]; 5] = [[800.0, 1200.0, 2600.0], [480.0, 1900.0, 2550.0], [300.0, 2250.0, 3000.0], [500.0, 900.0, 2500.0], [330.0, 800.0, 2300.0]];
        let n = buf.len();
        for from in (0..n).step_by(48) {
            let to = (from + 48).min(n);
            let x = self.ph * 5.0;
            self.ph = (self.ph + p[0] / 5.0 * (to - from) as f32 / SR) % 1.0;
            let (a, t) = (x as usize % 5, x.fract());
            let t = t * t * (3.0 - 2.0 * t);
            for (c, f) in buf.ch.iter_mut().zip(&mut self.f) {
                for k in 0..3 { f[k].set(Kind::BandPass, V[a][k] + (V[(a + 1) % 5][k] - V[a][k]) * t, p[1], 0.0); }
                for v in &mut c[from..to] {
                    let y = f[0].run(*v) * 2.2 + f[1].run(*v) * 1.8 + f[2].run(*v) * 1.2;
                    *v = mix(*v, y, p[2]);
                }
            }
        }
    }
}

/// [Size, Density, Pitch, Mix] many tiny copies floating around
pub struct Cloud { l: Line, g: Vec<(f32, f32, f32, f32, f32)>, r: Rng, wait: f32 }
impl Cloud { pub fn new() -> Self { Cloud { l: Line::new(100_000), g: Vec::with_capacity(48), r: Rng(60_606), wait: 0.0 } } }
impl Fx for Cloud {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            self.l.push((buf.ch[0][i] + buf.ch[1][i]) * 0.5);
            self.wait -= 1.0;
            if self.wait <= 0.0 && self.g.len() < 40 {
                self.wait = SR / (4.0 + 90.0 * p[1]) * (0.5 + self.r.next());
                let speed = semis(p[2] * self.r.bi());
                let len = (p[0] * SR * (0.6 + 0.8 * self.r.next())).max(400.0);
                // (delay, age, length, speed, side)
                self.g.push((len * (speed - 1.0).max(0.0) + 200.0 + self.r.next() * 24_000.0, 0.0, len, speed, self.r.bi()));
            }
            let mut o = [0.0; 2];
            for g in &mut self.g {
                let v = self.l.read(g.0) * (PI * g.1 / g.2).sin().powi(2);
                o[0] += v * (1.0 - g.4.max(0.0));
                o[1] += v * (1.0 + g.4.min(0.0));
                g.0 = (g.0 + 1.0 - g.3).max(2.0);
                g.1 += 1.0;
            }
            self.g.retain(|g| g.1 < g.2);
            let k = 1.6 / (1.0 + 90.0 * p[1] * p[0]).sqrt();
            for c in 0..2 { buf.ch[c][i] = mix(buf.ch[c][i], o[c] * k, p[3]); }
        }
    }
    fn tail(&self, p: &[f32]) -> f32 { 0.6 + p[0] }
}

/// [Amount, Low, Mid, High] evens out bass, middle and treble on their own
pub struct Multiband { f: [[[Biquad; 2]; 4]; 2], env: [f32; 3] }
impl Multiband {
    pub fn new() -> Self {
        let pair = |k, hz| [bq(k, hz, 0.7071, 0.0); 2];
        let one = [pair(Kind::LowPass, 220.0), pair(Kind::HighPass, 220.0), pair(Kind::LowPass, 2800.0), pair(Kind::HighPass, 2800.0)];
        Multiband { f: [one, one], env: [0.0; 3] }
    }
}
impl Fx for Multiband {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let at = [coef(12.0), coef(6.0), coef(2.0)];
        let re = [coef(160.0), coef(110.0), coef(70.0)];
        for i in 0..buf.len() {
            let mut b = [[0.0; 3]; 2];
            for (c, ch) in buf.ch.iter().enumerate() {
                let f = &mut self.f[c];
                let two = |f: &mut [Biquad; 2], x: f32| { let y = f[0].run(x); f[1].run(y) };
                let hi = two(&mut f[1], ch[i]);
                b[c] = [two(&mut f[0], ch[i]), two(&mut f[2], hi), two(&mut f[3], hi)];
            }
            let mut g = [0.0; 3];
            for k in 0..3 {
                let a = b[0][k].abs().max(b[1][k].abs());
                self.env[k] = a + (self.env[k] - a) * if a > self.env[k] { at[k] } else { re[k] };
                let over = (to_db(self.env[k]) + 32.0).clamp(-24.0, 40.0);
                g[k] = db(-over * 0.62 * p[0] + 5.0 * p[0] + p[1 + k]);
            }
            for (c, ch) in buf.ch.iter_mut().enumerate() { ch[i] = b[c][0] * g[0] + b[c][1] * g[1] + b[c][2] * g[2]; }
        }
    }
}

/// [Attack, Sustain] sharper or softer starts, longer or shorter ends
#[derive(Default)]
pub struct Transient { fast: f32, slow: f32, hold: f32 }
impl Fx for Transient {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let (fu, su, fd, hd) = (coef(1.0), coef(25.0), coef(60.0), coef(400.0));
        for i in 0..buf.len() {
            let a = buf.ch.iter().fold(0.0f32, |m, c| m.max(c[i].abs()));
            self.fast = a + (self.fast - a) * if a > self.fast { fu } else { fd };
            self.slow = a + (self.slow - a) * if a > self.slow { su } else { fd };
            self.hold = a + (self.hold - a) * if a > self.hold { fu } else { hd };
            let hit = (to_db(self.fast) - to_db(self.slow)).clamp(0.0, 18.0);
            let rest = (to_db(self.hold) - to_db(self.fast)).clamp(0.0, 18.0);
            let g = db(hit * p[0] + rest * p[1]).min(6.0);
            buf.ch.iter_mut().for_each(|c| c[i] *= g);
        }
    }
}

/// [Amount] a studio chain for speech: cleans, evens out and brightens
pub struct Clarity { f: [[Biquad; 4]; 2], mb: Multiband, ds: super::dynamics::DeEsser }
impl Clarity { pub fn new() -> Self { Clarity { f: [[bq(Kind::HighPass, 85.0, 0.7, 0.0), Biquad::default(), Biquad::default(), Biquad::default()]; 2], mb: Multiband::new(), ds: Default::default() } } }
impl Fx for Clarity {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for (c, f) in buf.ch.iter_mut().zip(&mut self.f) {
            f[1].set(Kind::Peak, 310.0, 1.0, -4.0 * p[0]);
            f[2].set(Kind::Peak, 3600.0, 0.8, 4.5 * p[0]);
            f[3].set(Kind::HighShelf, 9000.0, 0.7, 4.0 * p[0]);
            for x in c.iter_mut() { *x = f.iter_mut().fold(*x, |x, b| b.run(x)); }
        }
        self.mb.run(buf, &[0.6 * p[0], 0.0, 0.0, 0.0]);
        self.ds.run(buf, &[-34.0, 6200.0]);
    }
}

/// [Drive, Offset] folds loud waves back like a synth
pub struct Wavefold;
impl Fx for Wavefold {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let g = 1.0 + p[0] * 14.0;
        let o = (p[1] * PI * 0.5).sin();
        buf.each(|x| ((x * g + p[1]) * PI * 0.5).sin() * 0.6 - o * 0.6);
    }
}

/// [Chance, Strength] flips bits, like a damaged file
pub struct Corrupt { r: Rng, left: usize, mask: i32, dc: super::filters::DcBlock }
impl Corrupt { pub fn new() -> Self { Corrupt { r: Rng(24_601), left: 0, mask: 0, dc: Default::default() } } }
impl Fx for Corrupt {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            if self.left == 0 {
                self.left = 240 + (self.r.next() * 2400.0) as usize;
                self.mask = if self.r.next() < p[0] { 1 << (6.0 + self.r.next() * (1.0 + p[1] * 7.0)) as i32 } else { 0 };
            }
            self.left -= 1;
            if self.mask != 0 { for c in &mut buf.ch { c[i] = (((c[i].clamp(-1.0, 1.0) * 32767.0) as i32) ^ self.mask) as f32 / 32768.0; } }
        }
        self.dc.run(buf, &[]);
    }
}

/// [Amount, Size] bubbles that rise while you talk
pub struct Bubbles { b: Vec<(f32, f32, f32, f32)>, r: Rng, env: f32 }
impl Bubbles { pub fn new() -> Self { Bubbles { b: Vec::with_capacity(16), r: Rng(3003), env: 0.0 } } }
impl Fx for Bubbles {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let fall = coef(140.0);
        for i in 0..buf.len() {
            let a = buf.ch.iter().fold(0.0f32, |m, c| m.max(c[i].abs()));
            self.env = a.max(self.env * fall);
            if self.b.len() < 12 && self.r.next() < p[0] * (self.env * 6.0).min(1.0) * 0.0006 {
                self.b.push((0.0, 0.0, 320.0 + 1100.0 * self.r.next() * (1.4 - p[1]), 0.25 + 0.75 * self.r.next()));
            }
            let mut y = 0.0;
            for b in &mut self.b {
                // A bubble's pitch rises as it nears the surface.
                step(&mut b.0, b.2 * (1.0 + b.1 * 9.0));
                y += (b.0 * TAU).sin() * (-b.1 * (24.0 + 20.0 * (1.0 - p[1]))).exp() * b.3 * (b.1 * 900.0).min(1.0);
                b.1 += 1.0 / SR;
            }
            self.b.retain(|b| b.1 < 0.2);
            buf.ch.iter_mut().for_each(|c| c[i] += y * 0.22 * p[0].min(1.0));
        }
    }
}

/// [Amount, Gusts] wind blowing into the mic
pub struct Wind { n: [super::noise::Colored; 2], f: [Biquad; 2], a: f32, b: f32, r: Rng, g: f32, goal: f32 }
impl Wind { pub fn new() -> Self { Wind { n: [super::noise::Colored::new(11), super::noise::Colored::new(29)], f: Default::default(), a: 0.0, b: 0.3, r: Rng(5150), g: 0.3, goal: 0.5 } } }
impl Fx for Wind {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        if self.r.next() < 0.012 { self.goal = 0.15 + self.r.next().powi(2) * (0.4 + p[1]); }
        for i in 0..buf.len() {
            self.g += (self.goal - self.g) * 0.000_05;
            if i % 48 == 0 { for f in &mut self.f { f.set(Kind::BandPass, 160.0 + 900.0 * self.g, 0.8, 0.0); } }
            let sway = 0.8 + 0.2 * (step(&mut self.a, 0.31) * TAU).sin() * (step(&mut self.b, 0.13) * TAU).sin();
            for (k, c) in buf.ch.iter_mut().enumerate() { c[i] += self.f[k].run(self.n[k].next(2)) * self.g * sway * p[0] * 3.0; }
        }
    }
}

/// [Drift, Static] a far-away radio station that keeps fading
pub struct Shortwave { fs: super::modulation::FreqShift, bp: [[Biquad; 2]; 2], n: super::noise::Colored, a: f32, b: f32, w: f32, r: Rng }
impl Shortwave { pub fn new() -> Self { Shortwave { fs: Default::default(), bp: [[bq(Kind::HighPass, 350.0, 0.8, 0.0), bq(Kind::LowPass, 2700.0, 0.8, 0.0)]; 2], n: super::noise::Colored::new(404), a: 0.0, b: 0.5, w: 0.0, r: Rng(1920) } } }
impl Fx for Shortwave {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        self.w = self.w * 0.98 + self.r.bi() * 0.02;
        self.fs.run(buf, &[p[0] * (45.0 * (self.a * TAU).sin() + 500.0 * self.w), 1.0]);
        for i in 0..buf.len() {
            let fade = 0.62 + 0.38 * (step(&mut self.a, 0.09) * TAU).sin() * (step(&mut self.b, 0.23) * TAU).cos();
            let n = self.n.next(0) * p[1] * 0.12 * (1.4 - fade);
            for (c, f) in buf.ch.iter_mut().zip(&mut self.bp) { let y = f[0].run(c[i] * fade + n); c[i] = (f[1].run(y) * 2.2).tanh() * 0.7; }
        }
    }
}

/// Head model: time, loudness and tone differences between the ears.
struct Head { l: Line, f: [Biquad; 2], back: [Biquad; 2], a: f32 }
impl Head {
    fn new() -> Self { Head { l: Line::new(400), f: Default::default(), back: Default::default(), a: f32::NAN } }
    fn aim(&mut self, deg: f32) {
        if (deg - self.a).abs() < 0.2 { return; }
        self.a = deg;
        let s = deg.to_radians().sin();
        let behind = (-deg.to_radians().cos()).max(0.0);
        for (e, side) in [-1.0, 1.0].into_iter().enumerate() {
            let near = s * side;
            self.f[e].set(Kind::HighShelf, 1800.0, 0.7, if near < 0.0 { 13.0 * near } else { 2.0 * near });
            self.back[e].set(Kind::HighShelf, 4500.0, 0.7, -7.0 * behind);
        }
    }
    fn run(&mut self, x: f32) -> [f32; 2] {
        self.l.push(x);
        let s = self.a.to_radians().sin();
        let d = 31.0 * s;
        let mut o = [self.l.read(32.0 + d) * (1.0 - 0.35 * s.max(0.0)), self.l.read(32.0 - d) * (1.0 + 0.35 * s.min(0.0))];
        for e in 0..2 { let y = self.f[e].run(o[e]); o[e] = self.back[e].run(y); }
        o
    }
}
/// [Angle, Distance] puts the sound somewhere around your head
pub struct Place { h: Head }
impl Place { pub fn new() -> Self { Place { h: Head::new() } } }
impl Fx for Place {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        self.h.aim(p[0]);
        let g = 1.0 / p[1].max(0.3).sqrt();
        for i in 0..buf.len() { let o = self.h.run((buf.ch[0][i] + buf.ch[1][i]) * 0.5 * g.min(1.5)); buf.ch[0][i] = o[0]; buf.ch[1][i] = o[1]; }
    }
}
/// [Rate, Distance] circles around your head
pub struct Orbit { h: Head, ph: f32 }
impl Orbit { pub fn new() -> Self { Orbit { h: Head::new(), ph: 0.0 } } }
impl Fx for Orbit {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let g = 1.0 / p[1].max(0.3).sqrt();
        for i in 0..buf.len() {
            step(&mut self.ph, p[0]);
            if i % 32 == 0 { let d = self.ph * 360.0; self.h.aim(if d > 180.0 { d - 360.0 } else { d }); }
            let o = self.h.run((buf.ch[0][i] + buf.ch[1][i]) * 0.5 * g.min(1.5));
            buf.ch[0][i] = o[0];
            buf.ch[1][i] = o[1];
        }
    }
}

/// [Rate, Mix] a sweep that seems to rise forever
#[derive(Default)]
pub struct Barber { fs: super::modulation::FreqShift, l: Vec<f32> }
impl Fx for Barber {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let mut w = buf.clone();
        self.l.resize(w.channels() * 2, 0.0);
        self.fs.run(&mut w, &[p[0], 1.0]);
        for (c, x) in buf.ch.iter_mut().zip(&w.ch) { for (a, b) in c.iter_mut().zip(x) { *a = *a * (1.0 - p[1] * 0.4) + b * p[1] * 0.8; } }
    }
}
