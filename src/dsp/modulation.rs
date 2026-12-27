use super::*;
use std::f32::consts::TAU;

/// [Frequency, Mix, Wave]
#[derive(Default)]
pub struct RingMod { ph: f32 }
impl Fx for RingMod {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            let m = wave(p[2] as usize, step(&mut self.ph, p[0]));
            for c in &mut buf.ch { c[i] = mix(c[i], c[i] * m, p[1]); }
        }
    }
}

/// [Rate, Depth, Wave]
#[derive(Default)]
pub struct Tremolo { ph: f32, s: f32 }
impl Fx for Tremolo {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let k = coef(1.5);
        for i in 0..buf.len() {
            let m = 1.0 - p[1] * (0.5 + 0.5 * wave(p[2] as usize, step(&mut self.ph, p[0])));
            self.s = m + (self.s - m) * k;
            for c in &mut buf.ch { c[i] *= self.s; }
        }
    }
}

/// [Rate, Depth]
pub struct Vibrato { ph: f32, l: [Line; 2] }
impl Vibrato { pub fn new() -> Self { Vibrato { ph: 0.0, l: [Line::new(4000), Line::new(4000)] } } }
impl Fx for Vibrato {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        // Depth is in semitones; turn it into how far the delay must swing.
        let amp = ((semis(p[1]) - 1.0) * SR / (TAU * p[0].max(0.1))).min(1800.0);
        for i in 0..buf.len() {
            let d = amp * (1.0 + (step(&mut self.ph, p[0]) * TAU).sin());
            for (c, l) in buf.ch.iter_mut().zip(&mut self.l) {
                l.push(c[i]);
                c[i] = l.read(d);
            }
        }
    }
}

/// [Rate, Depth, Mix, Voices] always stereo
pub struct Chorus { ph: f32, l: [Line; 2] }
impl Chorus { pub fn new() -> Self { Chorus { ph: 0.0, l: [Line::new(4000), Line::new(4000)] } } }
impl Fx for Chorus {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let n = (p[3] as usize).clamp(1, 6);
        for i in 0..buf.len() {
            let ph = step(&mut self.ph, p[0]);
            for (s, (c, l)) in buf.ch.iter_mut().zip(&mut self.l).enumerate() {
                l.push(c[i]);
                let mut y = 0.0;
                for v in 0..n {
                    let q = ph * (1.0 + v as f32 * 0.13) + v as f32 / n as f32 + s as f32 * 0.25;
                    y += l.read(480.0 + 190.0 * v as f32 + 330.0 * p[1] * (1.0 + (q * TAU).sin()));
                }
                c[i] = mix(c[i], y / (n as f32).sqrt(), p[2]);
            }
        }
    }
}

/// [Rate, Depth, Feedback, Mix]
pub struct Flanger { ph: f32, l: [Line; 2] }
impl Flanger { pub fn new() -> Self { Flanger { ph: 0.0, l: [Line::new(1000), Line::new(1000)] } } }
impl Fx for Flanger {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            let ph = step(&mut self.ph, p[0]);
            for (s, (c, l)) in buf.ch.iter_mut().zip(&mut self.l).enumerate() {
                let y = l.read(24.0 + 200.0 * p[1] * (1.0 + ((ph + s as f32 * 0.2) * TAU).sin()));
                l.push(c[i] + y * p[2]);
                c[i] = mix(c[i], (c[i] + y) * 0.7, p[3]);
            }
        }
    }
}

/// [Rate, Depth, Feedback, Stages, Mix]
#[derive(Default)]
pub struct Phaser { ph: f32, z: [[f32; 12]; 2], fb: [f32; 2] }
impl Fx for Phaser {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let n = (p[3] as usize).clamp(2, 12);
        for i in 0..buf.len() {
            let ph = step(&mut self.ph, p[0]);
            for (s, c) in buf.ch.iter_mut().enumerate() {
                let m = 0.5 + 0.5 * ((ph + s as f32 * 0.15) * TAU).sin();
                let hz = 250.0 * 12f32.powf(m * p[1]);
                let t = (std::f32::consts::PI * hz / SR).tan();
                let a = (t - 1.0) / (t + 1.0);
                let mut y = c[i] + self.fb[s] * p[2];
                for z in &mut self.z[s][..n] {
                    let o = a * y + *z;
                    *z = y - a * o + 1e-24;
                    y = o;
                }
                self.fb[s] = y;
                c[i] = mix(c[i], (c[i] + y) * 0.6, p[4]);
            }
        }
    }
}

/// [Hz, Mix] moves every frequency by the same amount, which breaks harmony
#[derive(Default)]
pub struct FreqShift { ph: f32, h: [Hilbert; 2] }
#[derive(Default)]
struct Hilbert { a: [[f32; 4]; 4], b: [[f32; 4]; 4], d: f32 }
impl Hilbert {
    fn run(&mut self, x: f32) -> (f32, f32) {
        // Two chains of allpass filters whose outputs are 90 degrees apart.
        const A: [f32; 4] = [0.692_387_8, 0.936_065_4, 0.988_229_5, 0.998_748_8];
        const B: [f32; 4] = [0.402_192_1, 0.856_171_1, 0.972_291, 0.995_288_5];
        fn chain(s: &mut [[f32; 4]; 4], k: &[f32; 4], mut x: f32) -> f32 {
            for (z, k) in s.iter_mut().zip(k) {
                let y = k * k * (x + z[3]) - z[1];
                *z = [x, z[0], y, z[2]];
                x = y + 1e-24;
            }
            x
        }
        let re = chain(&mut self.a, &A, x);
        let im = chain(&mut self.b, &B, x);
        let r = self.d;
        self.d = re;
        (r, im)
    }
}
impl Fx for FreqShift {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            let (s, c) = (step(&mut self.ph, p[0]) * TAU).sin_cos();
            for (ch, h) in buf.ch.iter_mut().zip(&mut self.h) {
                let (re, im) = h.run(ch[i]);
                ch[i] = mix(ch[i], re * c + im * s, p[1]);
            }
        }
    }
}

/// [Position] -1 left, 1 right
pub struct Pan;
impl Fx for Pan {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let a = (p[0] + 1.0) * std::f32::consts::FRAC_PI_4;
        let g = [a.cos() * std::f32::consts::SQRT_2, a.sin() * std::f32::consts::SQRT_2];
        for (c, g) in buf.ch.iter_mut().zip(g) { c.iter_mut().for_each(|x| *x *= g.min(1.2)); }
    }
}
/// [Rate, Depth]
#[derive(Default)]
pub struct AutoPan { ph: f32 }
impl Fx for AutoPan {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            let m = (step(&mut self.ph, p[0]) * TAU).sin() * p[1];
            buf.ch[0][i] *= (1.0 - m).min(1.0);
            buf.ch[1][i] *= (1.0 + m).min(1.0);
        }
    }
}
/// [Amount] 0 = mono, 1 = unchanged, 2 = extra wide
pub struct Widen { l: Line }
impl Widen { pub fn new() -> Self { Widen { l: Line::new(1000) } } }
impl Fx for Widen {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for i in 0..buf.len() {
            let (l, r) = (buf.ch[0][i], buf.ch[1][i]);
            let (m, mut s) = ((l + r) * 0.5, (l - r) * 0.5 * p[0]);
            // Mono input has no sides, so make some from a short delay.
            self.l.push(m);
            s += self.l.at(560) * 0.35 * (p[0] - 1.0).max(0.0);
            buf.ch[0][i] = m + s;
            buf.ch[1][i] = m - s;
        }
    }
}
pub struct Mono;
impl Fx for Mono {
    fn run(&mut self, buf: &mut Buf, _p: &[f32]) { buf.to_mono(); }
}
pub struct SwapSides;
impl Fx for SwapSides {
    fn run(&mut self, buf: &mut Buf, _p: &[f32]) { buf.ch.reverse(); }
}
pub struct Invert;
impl Fx for Invert {
    fn run(&mut self, buf: &mut Buf, _p: &[f32]) { buf.each(|x| -x); }
}
