use super::*;

pub const COLORS: &[&str] = &["White", "Pink", "Brown"];
#[derive(Clone)]
pub struct Colored { r: Rng, p: [f32; 3], b: f32 }
impl Colored {
    pub fn new(seed: u32) -> Self { Colored { r: Rng(seed | 1), p: [0.0; 3], b: 0.0 } }
    pub fn next(&mut self, color: usize) -> f32 {
        let w = self.r.bi();
        match color {
            0 => w * 0.6,
            1 => {
                self.p[0] = 0.997_65 * self.p[0] + w * 0.099_046;
                self.p[1] = 0.963 * self.p[1] + w * 0.296_516_4;
                self.p[2] = 0.57 * self.p[2] + w * 1.052_691_3;
                (self.p[0] + self.p[1] + self.p[2] + w * 0.1848) * 0.25
            }
            _ => {
                self.b = (self.b + 0.02 * w) / 1.02;
                self.b * 3.5
            }
        }
    }
}

/// [Amount, Color, Follow] Follow = only hiss while there is sound
pub struct AddNoise { n: Colored, env: f32 }
impl AddNoise { pub fn new() -> Self { AddNoise { n: Colored::new(77_777), env: 0.0 } } }
impl Fx for AddNoise {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let fall = coef(60.0);
        for i in 0..buf.len() {
            let a = buf.ch.iter().fold(0.0f32, |m, c| m.max(c[i].abs()));
            self.env = a.max(self.env * fall);
            let g = if p[2] > 0.5 { (self.env * 4.0).min(1.0) } else { 1.0 };
            let n = self.n.next(p[1] as usize) * p[0] * g;
            buf.ch.iter_mut().for_each(|c| c[i] += n);
        }
    }
}

/// [Amount, Density] vinyl pops
pub struct Crackle { r: Rng, v: f32, s: f32 }
impl Crackle { pub fn new() -> Self { Crackle { r: Rng(123_457), v: 0.0, s: 0.0 } } }
impl Fx for Crackle {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            if self.r.next() < p[1] * 0.0012 { self.v = self.r.bi().powi(3); }
            self.v *= 0.94;
            self.s += (self.v - self.s) * 0.5;
            let n = (self.s * 1.5 + self.r.bi() * 0.006) * p[0];
            buf.ch.iter_mut().for_each(|c| c[i] += n);
        }
    }
}

/// [Frequency, Amount] mains buzz
#[derive(Default)]
pub struct Hum { ph: f32 }
impl Fx for Hum {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            let a = step(&mut self.ph, p[0]) * std::f32::consts::TAU;
            let n = (a.sin() + 0.5 * (a * 2.0).sin() + 0.3 * (a * 3.0).sin()) * 0.4 * p[1];
            buf.ch.iter_mut().for_each(|c| c[i] += n);
        }
    }
}

/// [Chance, Length] the signal cuts out at random
pub struct Dropouts { r: Rng, left: usize, off: bool, g: f32 }
impl Dropouts { pub fn new() -> Self { Dropouts { r: Rng(99_991), left: 0, off: false, g: 1.0 } } }
impl Fx for Dropouts {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let k = coef(1.0);
        for i in 0..buf.len() {
            if self.left == 0 {
                self.off = self.r.next() < p[0];
                self.left = (p[1] * SR * (0.4 + 1.2 * self.r.next())) as usize + 48;
            }
            self.left -= 1;
            let t = if self.off { 0.0 } else { 1.0 };
            self.g = t + (self.g - t) * k;
            buf.ch.iter_mut().for_each(|c| c[i] *= self.g);
        }
    }
}

/// [Wow, Flutter] a tape player with a bad motor
pub struct Tape { a: f32, b: f32, l: [Line; 2], w: f32, r: Rng }
impl Tape { pub fn new() -> Self { Tape { a: 0.0, b: 0.0, l: [Line::new(4000), Line::new(4000)], w: 0.0, r: Rng(4242) } } }
impl Fx for Tape {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        use std::f32::consts::TAU;
        for i in 0..buf.len() {
            self.w += (self.r.bi() - self.w) * 0.0002;
            let slow = (step(&mut self.a, 0.6) * TAU).sin() + self.w * 20.0;
            let fast = (step(&mut self.b, 7.3) * TAU).sin();
            let d = 700.0 + 380.0 * p[0] * slow.clamp(-1.5, 1.5) + 26.0 * p[1] * fast;
            for (c, l) in buf.ch.iter_mut().zip(&mut self.l) {
                l.push(c[i]);
                c[i] = l.read(d);
            }
        }
    }
}
