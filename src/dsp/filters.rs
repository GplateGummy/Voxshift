use super::*;
use std::f32::consts::{PI, SQRT_2, TAU};

#[derive(Clone, Copy, Default, Debug)]
pub struct Biquad {
    b0: f32, b1: f32, b2: f32, a1: f32, a2: f32,
    z1: f32, z2: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind { LowPass, HighPass, BandPass, Notch, AllPass, Peak, LowShelf, HighShelf }

impl Biquad {
    /// Changes the shape but keeps the memory, so settings can move smoothly.
    pub fn set(&mut self, kind: Kind, hz: f32, q: f32, gain_db: f32) {
        let w = TAU * hz.clamp(10.0, SR * 0.49) / SR;
        let (s, c) = w.sin_cos();
        let alpha = s / (2.0 * q.max(0.05));
        let a = 10f32.powf(gain_db / 40.0);
        let (b0, b1, b2, a0, a1, a2) = match kind {
            Kind::LowPass => ((1.0 - c) / 2.0, 1.0 - c, (1.0 - c) / 2.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha),
            Kind::HighPass => ((1.0 + c) / 2.0, -(1.0 + c), (1.0 + c) / 2.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha),
            Kind::BandPass => (alpha, 0.0, -alpha, 1.0 + alpha, -2.0 * c, 1.0 - alpha),
            Kind::Notch => (1.0, -2.0 * c, 1.0, 1.0 + alpha, -2.0 * c, 1.0 - alpha),
            Kind::AllPass => (1.0 - alpha, -2.0 * c, 1.0 + alpha, 1.0 + alpha, -2.0 * c, 1.0 - alpha),
            Kind::Peak => (1.0 + alpha * a, -2.0 * c, 1.0 - alpha * a, 1.0 + alpha / a, -2.0 * c, 1.0 - alpha / a),
            Kind::LowShelf => {
                let t = 2.0 * a.sqrt() * (s / 2.0 * SQRT_2);
                (a * ((a + 1.0) - (a - 1.0) * c + t), 2.0 * a * ((a - 1.0) - (a + 1.0) * c),
                 a * ((a + 1.0) - (a - 1.0) * c - t), (a + 1.0) + (a - 1.0) * c + t,
                 -2.0 * ((a - 1.0) + (a + 1.0) * c), (a + 1.0) + (a - 1.0) * c - t)
            }
            Kind::HighShelf => {
                let t = 2.0 * a.sqrt() * (s / 2.0 * SQRT_2);
                (a * ((a + 1.0) + (a - 1.0) * c + t), -2.0 * a * ((a - 1.0) + (a + 1.0) * c),
                 a * ((a + 1.0) + (a - 1.0) * c - t), (a + 1.0) - (a - 1.0) * c + t,
                 2.0 * ((a - 1.0) - (a + 1.0) * c), (a + 1.0) - (a - 1.0) * c - t)
            }
        };
        self.b0 = b0 / a0; self.b1 = b1 / a0; self.b2 = b2 / a0;
        self.a1 = a1 / a0; self.a2 = a2 / a0;
    }
    #[inline]
    pub fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2 + 1e-24;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
    /// How loud this filter lets one frequency through.
    pub fn response(&self, hz: f32) -> f32 {
        let w = TAU * hz / SR;
        let (c1, s1, c2, s2) = (w.cos(), w.sin(), (2.0 * w).cos(), (2.0 * w).sin());
        let n = (self.b0 + self.b1 * c1 + self.b2 * c2).hypot(self.b1 * s1 + self.b2 * s2);
        n / (1.0 + self.a1 * c1 + self.a2 * c2).hypot(self.a1 * s1 + self.a2 * s2)
    }
}

/// LowPass / HighPass / BandPass / Notch / AllPass: [Cutoff, Q, Steepness]
/// Peak: [Frequency, Gain, Q]  Shelves: [Frequency, Gain]
pub struct Simple { kind: Kind, f: [[Biquad; 4]; 2], last: [f32; 3] }
impl Simple {
    pub fn new(kind: Kind) -> Self {
        Simple { kind, f: Default::default(), last: [f32::NAN; 3] }
    }
}
impl Fx for Simple {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let p = [p[0], p.get(1).copied().unwrap_or(0.7), p.get(2).copied().unwrap_or(1.0)];
        let gainy = matches!(self.kind, Kind::Peak | Kind::LowShelf | Kind::HighShelf);
        let stages = if gainy { 1 } else { (p[2] as usize).clamp(1, 4) };
        if p != self.last {
            let (q, g) = match self.kind {
                Kind::Peak => (p[2], p[1]),
                Kind::LowShelf | Kind::HighShelf => (0.7, p[1]),
                _ => (p[1], 0.0),
            };
            for c in &mut self.f {
                for b in c.iter_mut() {
                    b.set(self.kind, p[0], q, g);
                }
            }
            self.last = p;
        }
        for (c, f) in buf.ch.iter_mut().zip(&mut self.f) {
            for x in c.iter_mut() {
                for b in &mut f[..stages] {
                    *x = b.run(*x);
                }
            }
        }
    }
}

/// [Low, LowMid, Mid, HighMid, High] in dB
#[derive(Default)]
pub struct Equalizer { f: [[Biquad; 5]; 2], last: [f32; 5], ready: bool }
impl Fx for Equalizer {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        if !self.ready || self.last != p[..5] {
            for f in &mut self.f {
                f[0].set(Kind::LowShelf, 110.0, 0.7, p[0]);
                f[1].set(Kind::Peak, 350.0, 0.9, p[1]);
                f[2].set(Kind::Peak, 1100.0, 0.9, p[2]);
                f[3].set(Kind::Peak, 3300.0, 0.9, p[3]);
                f[4].set(Kind::HighShelf, 8000.0, 0.7, p[4]);
            }
            self.last.copy_from_slice(&p[..5]);
            self.ready = true;
        }
        for (c, f) in buf.ch.iter_mut().zip(&mut self.f) {
            for x in c.iter_mut() {
                *x = f.iter_mut().fold(*x, |x, b| b.run(x));
            }
        }
    }
}

/// [Amount] positive = brighter, negative = darker
#[derive(Default)]
pub struct Tilt { f: [[Biquad; 2]; 2] }
impl Fx for Tilt {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for (c, f) in buf.ch.iter_mut().zip(&mut self.f) {
            f[0].set(Kind::LowShelf, 700.0, 0.7, -p[0]);
            f[1].set(Kind::HighShelf, 700.0, 0.7, p[0]);
            for x in c.iter_mut() {
                let y = f[0].run(*x);
                *x = f[1].run(y);
            }
        }
    }
}

/// [Amount] 0 = clear, 1 = behind a thick wall
#[derive(Default)]
pub struct Muffle { f: [[Biquad; 2]; 2] }
impl Fx for Muffle {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let hz = 12_000.0 * (0.02f32).powf(p[0]);
        for (c, f) in buf.ch.iter_mut().zip(&mut self.f) {
            f.iter_mut().for_each(|b| b.set(Kind::LowPass, hz, 0.6, 0.0));
            for x in c.iter_mut() {
                let y = f[0].run(*x);
                *x = f[1].run(y);
            }
        }
    }
}

/// [Frequency, Feedback, Mix]
pub struct Comb { l: [Line; 2] }
impl Comb {
    pub fn new() -> Self {
        Comb { l: [Line::new(4800), Line::new(4800)] }
    }
}
impl Fx for Comb {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let d = (SR / p[0] - 1.0).max(0.0);
        for (c, l) in buf.ch.iter_mut().zip(&mut self.l) {
            for x in c.iter_mut() {
                let y = *x + l.read(d) * p[1];
                l.push(y);
                *x = mix(*x, y * (1.0 - p[1].abs() * 0.6), p[2]);
            }
        }
    }
}

pub const VOWELS: &[&str] = &["A", "E", "I", "O", "U"];
const FORMANTS: [[f32; 3]; 5] = [
    [800.0, 1200.0, 2600.0], [480.0, 1900.0, 2550.0], [300.0, 2250.0, 3000.0],
    [500.0, 900.0, 2500.0], [330.0, 800.0, 2300.0],
];
/// [Vowel, Sharpness, Mix]
#[derive(Default)]
pub struct Vowel { f: [[Biquad; 3]; 2] }
impl Fx for Vowel {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let hz = FORMANTS[(p[0] as usize).min(4)];
        for (c, f) in buf.ch.iter_mut().zip(&mut self.f) {
            for (b, hz) in f.iter_mut().zip(hz) {
                b.set(Kind::BandPass, hz, p[1], 0.0);
            }
            for x in c.iter_mut() {
                let y = f[0].run(*x) * 2.2 + f[1].run(*x) * 1.8 + f[2].run(*x) * 1.2;
                *x = mix(*x, y, p[2]);
            }
        }
    }
}

/// [Sensitivity, Low, High, Q]
#[derive(Default)]
pub struct AutoWah { env: [f32; 2], s: [[f32; 2]; 2] }
impl Fx for AutoWah {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let (up, down) = (coef(8.0), coef(120.0));
        for (i, c) in buf.ch.iter_mut().enumerate() {
            for x in c.iter_mut() {
                let a = x.abs();
                let k = if a > self.env[i] { up } else { down };
                self.env[i] = a + (self.env[i] - a) * k;
                let t = (self.env[i] * p[0] * 4.0).min(1.0);
                let f = 2.0 * (PI * (p[1] * (p[2] / p[1]).powf(t)).min(7000.0) / SR).sin();
                let s = &mut self.s[i];
                s[0] += f * s[1];
                let hp = *x - s[0] - s[1] / p[3].max(0.5);
                s[1] += f * hp;
                *x = s[1] * 1.4;
            }
        }
    }
}

/// Removes a constant offset.
#[derive(Default)]
pub struct DcBlock { s: [(f32, f32); 2] }
impl Fx for DcBlock {
    fn run(&mut self, buf: &mut Buf, _p: &[f32]) {
        for (c, s) in buf.ch.iter_mut().zip(&mut self.s) {
            for x in c.iter_mut() {
                let y = *x - s.0 + 0.9975 * s.1;
                *s = (*x, y);
                *x = y;
            }
        }
    }
}
