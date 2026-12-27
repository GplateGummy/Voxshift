use super::filters::{Biquad, Kind};
use super::*;

/// [Bits, Rate, Mix]
#[derive(Default)]
pub struct Bitcrush { hold: [f32; 2], ph: f32 }
impl Fx for Bitcrush {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let q = 2f32.powf(p[0] - 1.0);
        let inc = (p[1] / SR).min(1.0);
        for i in 0..buf.len() {
            self.ph += inc;
            let take = self.ph >= 1.0;
            if take { self.ph -= 1.0; }
            for (c, b) in buf.ch.iter_mut().enumerate() {
                if take { self.hold[c] = (b[i] * q).round() / q; }
                b[i] = mix(b[i], self.hold[c], p[2]);
            }
        }
    }
}

/// [Drive, Tone, Mix]
#[derive(Default)]
pub struct Distortion { f: [Biquad; 2], pre: [Biquad; 2] }
impl Fx for Distortion {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let g = db(p[0] * 42.0);
        let out = 0.9 / (1.0 + p[0] * 1.6);
        let hz = 900.0 * 14f32.powf(p[1]);
        for (c, ch) in buf.ch.iter_mut().enumerate() {
            self.f[c].set(Kind::LowPass, hz, 0.7, 0.0);
            self.pre[c].set(Kind::HighPass, 90.0, 0.7, 0.0);
            for x in ch.iter_mut() {
                let y = (self.pre[c].run(*x) * g).tanh();
                *x = mix(*x, self.f[c].run(y) * out, p[2]);
            }
        }
    }
}

/// [Drive]
#[derive(Default)]
pub struct Overdrive { f: [Biquad; 2] }
impl Fx for Overdrive {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let g = 1.0 + p[0] * 14.0;
        for (c, ch) in buf.ch.iter_mut().enumerate() {
            self.f[c].set(Kind::LowPass, 7500.0, 0.7, 0.0);
            for x in ch.iter_mut() {
                let v = *x * g;
                let y = if v >= 0.0 { 1.0 - (-v).exp() } else { -1.0 + (v * 0.8).exp() };
                *x = self.f[c].run(y) * (0.9 - 0.3 * p[0]);
            }
        }
    }
}

/// [Drive, Bias]
#[derive(Default)]
pub struct Fuzz { dc: super::filters::DcBlock }
impl Fx for Fuzz {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let g = 4.0 + p[0] * 120.0;
        let b = p[1] * 0.6;
        buf.each(|x| ((x * g + b).clamp(-1.0, 1.0) - b) * 0.45);
        self.dc.run(buf, &[]);
    }
}

/// [Threshold, Drive]
pub struct Foldback;
impl Fx for Foldback {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let t = p[0].max(0.01);
        buf.each(|x| {
            // A triangle fold: whatever goes past the threshold bends back.
            let v = (x * p[1] / t + 1.0).rem_euclid(4.0);
            let y = if v < 2.0 { v - 1.0 } else { 3.0 - v };
            y * t.max(0.25)
        });
    }
}

/// [Amount]
#[derive(Default)]
pub struct Warmth { f: [Biquad; 2], dc: super::filters::DcBlock }
impl Fx for Warmth {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let g = 1.0 + p[0] * 4.0;
        for (c, ch) in buf.ch.iter_mut().enumerate() {
            self.f[c].set(Kind::HighShelf, 6000.0, 0.7, -6.0 * p[0]);
            for x in ch.iter_mut() {
                let v = *x * g;
                *x = self.f[c].run((v + 0.18 * p[0] * v * v).tanh() / g.sqrt());
            }
        }
        self.dc.run(buf, &[]);
    }
}

/// [Level]
pub struct HardClip;
impl Fx for HardClip {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) { buf.each(|x| x.clamp(-p[0], p[0])); }
}
/// [Level]
pub struct SoftClip;
impl Fx for SoftClip {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let l = p[0].max(0.01);
        buf.each(|x| (x / l).tanh() * l);
    }
}
/// [Amount]
#[derive(Default)]
pub struct Rectify { dc: super::filters::DcBlock }
impl Fx for Rectify {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        buf.each(|x| mix(x, x.abs(), p[0]));
        self.dc.run(buf, &[]);
    }
}
/// [Amount, Frequency] adds new harmonics on top
#[derive(Default)]
pub struct Exciter { f: [Biquad; 2] }
impl Fx for Exciter {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for (c, ch) in buf.ch.iter_mut().enumerate() {
            self.f[c].set(Kind::HighPass, p[1], 0.7, 0.0);
            for x in ch.iter_mut() {
                let h = self.f[c].run(*x);
                *x += (h * 6.0).tanh() * 0.35 * p[0];
            }
        }
    }
}
