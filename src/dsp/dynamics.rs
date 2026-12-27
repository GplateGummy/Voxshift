use super::filters::{Biquad, Kind};
use super::*;

/// Follows the loudest channel, so stereo sounds keep their balance.
fn linked(buf: &Buf, i: usize) -> f32 {
    buf.ch.iter().fold(0.0f32, |m, c| m.max(c[i].abs()))
}
fn apply(buf: &mut Buf, i: usize, g: f32) {
    buf.ch.iter_mut().for_each(|c| c[i] *= g);
}

/// [Db]
pub struct Gain { g: f32 }
impl Gain { pub fn new() -> Self { Gain { g: f32::NAN } } }
fn ramp(buf: &mut Buf, from: &mut f32, to: f32) {
    if from.is_nan() { *from = to; }
    let n = buf.len().max(1) as f32;
    let (g0, d) = (*from, (to - *from) / n);
    for c in &mut buf.ch {
        for (i, x) in c.iter_mut().enumerate() {
            *x *= g0 + d * (i + 1) as f32;
        }
    }
    *from = to;
}
impl Fx for Gain {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) { ramp(buf, &mut self.g, db(p[0])); }
}
/// [Amount] 1 = unchanged
pub struct Volume { g: f32 }
impl Volume { pub fn new() -> Self { Volume { g: f32::NAN } } }
impl Fx for Volume {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) { ramp(buf, &mut self.g, p[0]); }
}

/// [Ceiling dB, Release ms]
pub struct Limiter { g: f32 }
impl Limiter { pub fn new() -> Self { Limiter { g: 1.0 } } }
impl Fx for Limiter {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let (top, rel) = (db(p[0]), coef(p[1]));
        for i in 0..buf.len() {
            let need = (top / linked(buf, i).max(1e-9)).min(1.0);
            self.g = if need < self.g { need } else { need + (self.g - need) * rel };
            apply(buf, i, self.g);
        }
    }
}

/// [Threshold, Ratio, Attack, Release, Makeup]
#[derive(Default)]
pub struct Compressor { env: f32 }
impl Fx for Compressor {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let (at, re, mk) = (coef(p[2]), coef(p[3]), db(p[4]));
        for i in 0..buf.len() {
            let over = (to_db(linked(buf, i)) - p[0]).max(0.0) * (1.0 - 1.0 / p[1].max(1.0));
            let k = if over > self.env { at } else { re };
            self.env = over + (self.env - over) * k;
            apply(buf, i, db(-self.env) * mk);
        }
    }
}

/// [Threshold, Attack, Hold, Release]
#[derive(Default)]
pub struct Gate { env: f32, hold: f32, g: f32 }
impl Fx for Gate {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let (open, close) = (db(p[0]), db(p[0] - 4.0));
        let (at, re, fall) = (coef(p[1]), coef(p[3]), coef(15.0));
        for i in 0..buf.len() {
            let a = linked(buf, i);
            self.env = a.max(self.env * fall);
            if self.env > open || (self.hold > 0.0 && self.env > close) {
                self.hold = p[2] * 0.001 * SR;
            } else {
                self.hold = (self.hold - 1.0).max(0.0);
            }
            let t = if self.hold > 0.0 { 1.0 } else { 0.0 };
            self.g = t + (self.g - t) * if t > self.g { at } else { re };
            apply(buf, i, self.g);
        }
    }
}

/// [Threshold, Ratio] makes quiet parts quieter
#[derive(Default)]
pub struct Expander { env: f32, g: f32 }
impl Fx for Expander {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let (fall, sm) = (coef(30.0), coef(6.0));
        for i in 0..buf.len() {
            self.env = linked(buf, i).max(self.env * fall);
            let under = (p[0] - to_db(self.env)).max(0.0) * (p[1] - 1.0).max(0.0);
            let t = db(-under.min(80.0));
            self.g = t + (self.g - t) * sm;
            apply(buf, i, self.g);
        }
    }
}

/// [Target dB, Speed 0..1]
pub struct AutoGain { env: f32, g: f32 }
impl AutoGain { pub fn new() -> Self { AutoGain { env: 0.0, g: 1.0 } } }
impl Fx for AutoGain {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let r = buf.rms();
        let sec = buf.len() as f32 / SR;
        if r > 0.004 {
            self.env += (r - self.env) * (sec * 6.0).min(1.0);
            let want = (db(p[0]) / self.env.max(1e-4)).clamp(0.1, 10.0);
            let g = self.g + (want - self.g) * (sec * (0.5 + 8.0 * p[1])).min(1.0);
            ramp(buf, &mut self.g, g);
        } else {
            let g = self.g;
            ramp(buf, &mut self.g, g);
        }
    }
}

/// [Threshold, Frequency] softens sharp "s" sounds
#[derive(Default)]
pub struct DeEsser { f: [Biquad; 2], env: f32 }
impl Fx for DeEsser {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let (at, re) = (coef(1.0), coef(60.0));
        self.f.iter_mut().for_each(|b| b.set(Kind::HighPass, p[1], 0.7, 0.0));
        for i in 0..buf.len() {
            let mut hi = [0.0; 2];
            for (c, b) in buf.ch.iter().enumerate() { hi[c] = self.f[c].run(b[i]); }
            let a = hi[0].abs().max(hi[1].abs());
            self.env = a + (self.env - a) * if a > self.env { at } else { re };
            let cut = (to_db(self.env) - p[0]).max(0.0) * 0.8;
            let g = 1.0 - db(-cut);
            for (c, b) in buf.ch.iter_mut().enumerate() { b[i] -= hi[c] * g; }
        }
    }
}
