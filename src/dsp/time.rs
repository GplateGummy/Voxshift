use super::filters::{Biquad, Kind};
use super::*;

const MAX: usize = (SR * 2.05) as usize;
fn tail_for(time: f32, fb: f32) -> f32 {
    if fb <= 0.01 { time } else { time * (1.0 + (0.001f32.ln() / fb.min(0.97).ln())) }
}

/// [Time, Feedback, Mix, Tone]
pub struct Echo { l: [Line; 2], f: [Biquad; 2], d: f32 }
impl Echo { pub fn new() -> Self { Echo { l: [Line::new(MAX), Line::new(MAX)], f: Default::default(), d: 0.0 } } }
impl Fx for Echo {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let want = p[0] * SR;
        if self.d == 0.0 { self.d = want; }
        self.f.iter_mut().for_each(|b| b.set(Kind::LowPass, 600.0 * 25f32.powf(p[3]), 0.7, 0.0));
        for i in 0..buf.len() {
            self.d += (want - self.d) * 0.0004;
            for (k, c) in buf.ch.iter_mut().enumerate() {
                let y = self.f[k].run(self.l[k].read(self.d));
                self.l[k].push(c[i] + y * p[1]);
                c[i] += y * p[2];
            }
        }
    }
    fn tail(&self, p: &[f32]) -> f32 { tail_for(p[0], p[1]) }
}

/// [Time] plain delay
pub struct Delay { l: [Line; 2] }
impl Delay { pub fn new() -> Self { Delay { l: [Line::new(MAX), Line::new(MAX)] } } }
impl Fx for Delay {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for (c, l) in buf.ch.iter_mut().zip(&mut self.l) {
            for x in c.iter_mut() { l.push(*x); *x = l.read(p[0] * SR); }
        }
    }
    fn tail(&self, p: &[f32]) -> f32 { p[0] }
}

/// [Time, Feedback, Mix] always stereo
pub struct PingPong { l: [Line; 2] }
impl PingPong { pub fn new() -> Self { PingPong { l: [Line::new(MAX), Line::new(MAX)] } } }
impl Fx for PingPong {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let d = p[0] * SR;
        for i in 0..buf.len() {
            let (a, b) = (self.l[0].read(d), self.l[1].read(d));
            let x = (buf.ch[0][i] + buf.ch[1][i]) * 0.5;
            self.l[0].push(x + b * p[1]);
            self.l[1].push(a * p[1].max(0.3));
            buf.ch[0][i] += a * p[2];
            buf.ch[1][i] += b * p[2];
        }
    }
    fn tail(&self, p: &[f32]) -> f32 { tail_for(p[0], p[1]) + p[0] }
}

/// [Size, Damping, Mix, PreDelay, Width] always stereo
pub struct Reverb { pre: Line, comb: [Vec<Cmb>; 2], ap: [Vec<Line>; 2] }
struct Cmb { l: Line, n: usize, z: f32 }
const COMBS: [usize; 8] = [1215, 1293, 1390, 1476, 1548, 1623, 1695, 1760];
const APS: [usize; 4] = [605, 480, 371, 245];
impl Reverb {
    pub fn new() -> Self {
        let c = |o: usize| COMBS.iter().map(|&n| Cmb { l: Line::new(6000), n: n + o, z: 0.0 }).collect();
        let a = || APS.iter().map(|_| Line::new(700)).collect();
        Reverb { pre: Line::new(12_000), comb: [c(0), c(25)], ap: [a(), a()] }
    }
}
impl Fx for Reverb {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        // Bigger rooms get longer loops as well as slower fading.
        let stretch = 1.0 + p[0] * 1.6;
        let fb = 0.70 + 0.275 * p[0].powf(0.7);
        let damp = p[1] * 0.75;
        for i in 0..buf.len() {
            let x = (buf.ch[0][i] + buf.ch[1][i]) * 0.5;
            self.pre.push(x);
            let x = self.pre.read(p[3] * 0.001 * SR) * 0.03;
            let mut o = [0.0; 2];
            for s in 0..2 {
                for c in &mut self.comb[s] {
                    let y = c.l.at((c.n as f32 * stretch) as usize);
                    c.z = y + (c.z - y) * damp;
                    c.l.push(x + c.z * fb);
                    o[s] += y;
                }
                for (l, n) in self.ap[s].iter_mut().zip(APS) {
                    let y = l.at(n + s * 23);
                    let v = o[s] + y * 0.5;
                    l.push(v);
                    o[s] = y - v * 0.5;
                }
            }
            let (m, d) = ((o[0] + o[1]) * 0.5, (o[0] - o[1]) * 0.5 * p[4]);
            let wet = [m + d, m - d];
            for s in 0..2 {
                buf.ch[s][i] = buf.ch[s][i] * (1.0 - p[2] * 0.7) + wet[s] * p[2] * 2.6;
            }
        }
    }
    fn tail(&self, p: &[f32]) -> f32 { 0.6 + p[0] * 5.0 }
}

/// [Length, Repeats] records a slice, then repeats it
pub struct Stutter { rec: [Vec<f32>; 2], pos: usize, round: usize }
impl Stutter { pub fn new() -> Self { Stutter { rec: [vec![0.0; 48_001], vec![0.0; 48_001]], pos: 0, round: 0 } } }
fn edge(pos: usize, len: usize) -> f32 {
    let f = 96.0f32.min(len as f32 / 4.0).max(1.0);
    (pos as f32 / f).min((len - pos) as f32 / f).min(1.0)
}
impl Fx for Stutter {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let len = ((p[0] * SR) as usize).clamp(64, 48_000);
        for i in 0..buf.len() {
            if self.pos >= len {
                self.pos = 0;
                self.round = (self.round + 1) % (p[1] as usize + 1);
            }
            for (c, r) in buf.ch.iter_mut().zip(&mut self.rec) {
                if self.round == 0 { r[self.pos] = c[i]; } else { c[i] = r[self.pos]; }
                c[i] *= edge(self.pos, len);
            }
            self.pos += 1;
        }
    }
}

/// [Length, Mix] plays small pieces in reverse
pub struct Backwards { l: [Line; 2], pos: usize }
impl Backwards { pub fn new() -> Self { Backwards { l: [Line::new(100_000), Line::new(100_000)], pos: 0 } } }
impl Fx for Backwards {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let len = ((p[0] * SR) as usize).clamp(256, 48_000);
        for i in 0..buf.len() {
            if self.pos >= len { self.pos = 0; }
            // Two readers half a piece apart hide the seams.
            let q = (self.pos + len / 2) % len;
            let w = |x: usize| { let s = (std::f32::consts::PI * x as f32 / len as f32).sin(); s * s };
            for (c, l) in buf.ch.iter_mut().zip(&mut self.l) {
                l.push(c[i]);
                let y = l.at(self.pos * 2) * w(self.pos) + l.at(q * 2) * w(q);
                c[i] = mix(c[i], y, p[1]);
            }
            self.pos += 1;
        }
    }
    fn tail(&self, p: &[f32]) -> f32 { p[0] }
}

/// [Chance, Length] jumps to a random recent moment and loops it
pub struct Glitch { l: [Line; 2], left: usize, len: usize, back: usize, pos: usize, r: Rng }
impl Glitch {
    pub fn new() -> Self {
        Glitch { l: [Line::new(60_000), Line::new(60_000)], left: 0, len: 2400, back: 0, pos: 0, r: Rng(0x9E37_79B9) }
    }
}
impl Fx for Glitch {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let slot = ((p[1] * SR) as usize).clamp(240, 24_000);
        for i in 0..buf.len() {
            if self.pos >= self.len {
                self.pos = 0;
                if self.left > 0 { self.left -= 1; }
                if self.left == 0 {
                    self.len = slot;
                    if self.r.next() < p[0] {
                        self.left = 1 + (self.r.next() * 4.0) as usize;
                        self.len = (slot / (1 << (self.r.next() * 3.0) as usize)).max(120);
                        self.back = self.len + (self.r.next() * 9000.0) as usize;
                    }
                }
            }
            for (c, l) in buf.ch.iter_mut().zip(&mut self.l) {
                l.push(c[i]);
                if self.left > 0 {
                    // Reading at a fixed distance that grows each loop repeats the same slice.
                    c[i] = l.at(self.back.min(50_000)) * edge(self.pos, self.len);
                }
            }
            if self.left > 0 && self.pos + 1 == self.len { self.back += self.len; }
            self.pos += 1;
        }
    }
}
