//! Moves audio between devices and the engine. Every device has its own clock
//! and sample rate, so the reader speeds up or slows down by a tiny amount to
//! stay in step, which can't be heard.

use crate::dsp::filters::{Biquad, Kind};
use crate::dsp::SR;
use rtrb::{Consumer, Producer, RingBuffer};

pub struct Puller {
    c: Consumer<f32>,
    ch: usize,
    /// Samples to move forward per sample read, before correction.
    base: f64,
    frac: f64,
    h: [[f32; 2]; 4],
    /// How many frames we like to have waiting.
    target: f64,
    avg: f64,
    primed: bool,
    lp: Option<[[Biquad; 2]; 2]>,
    fade: f32,
    pub gaps: u32,
}

/// `from` and `to` are the sample rates of the writing and reading side.
pub fn pipe(ch: usize, from: f32, to: f32, target: usize) -> (Producer<f32>, Puller) {
    let (p, c) = RingBuffer::new((from as usize) * ch);
    let lowest = from.min(to);
    let lp = (lowest < 44_000.0 || from.max(to) > 50_000.0).then(|| {
        let mut f = [[Biquad::default(); 2]; 2];
        // Filter at whichever side is being read.
        let hz = (lowest * 0.44).min(20_000.0) * SR / to;
        f.iter_mut().flatten().for_each(|b| b.set(Kind::LowPass, hz, 0.7, 0.0));
        f
    });
    (p, Puller { c, ch, base: from as f64 / to as f64, frac: 0.0, h: [[0.0; 2]; 4], target: target as f64, avg: target as f64, primed: false, lp, fade: 0.0, gaps: 0 })
}

impl Puller {
    pub fn waiting(&self) -> usize { self.c.slots() / self.ch }

    /// Reads `n` frames. Missing audio becomes silence.
    pub fn read(&mut self, n: usize, mut put: impl FnMut(usize, [f32; 2])) {
        let want = n as f64 * self.base;
        let fill = self.waiting() as f64;
        let goal = self.target + want;
        if !self.primed {
            if fill < goal {
                for i in 0..n { put(i, [0.0; 2]); }
                return;
            }
            self.primed = true;
            self.fade = 0.0;
            self.avg = fill;
        }
        if fill > goal * 2.0 + 0.12 * SR as f64 {
            // Far behind (the PC was asleep, for example): jump forward.
            let skip = (fill - goal) as usize * self.ch;
            if let Ok(c) = self.c.read_chunk(skip) { c.commit_all(); }
            self.avg = goal;
        }
        self.avg += (fill - self.avg) * 0.02;
        let fix = ((self.avg - goal) / goal.max(1.0) * 0.004).clamp(-0.004, 0.004);
        let step = self.base * (1.0 + fix);
        for i in 0..n {
            self.frac += step;
            while self.frac >= 1.0 {
                self.frac -= 1.0;
                let mut f = [0.0f32; 2];
                let mut ok = self.c.slots() >= self.ch;
                if ok {
                    for x in f.iter_mut().take(self.ch) { *x = self.c.pop().unwrap_or(0.0); }
                    if self.ch == 1 { f[1] = f[0]; }
                } else if self.primed {
                    // Ran dry. Wait a little longer next time.
                    self.primed = false;
                    self.gaps += 1;
                    self.target = (self.target * 1.25 + 24.0).min(0.08 * SR as f64);
                    ok = true;
                }
                let _ = ok;
                self.h.rotate_left(1);
                self.h[3] = f;
            }
            let t = self.frac as f32;
            let mut o = [0.0; 2];
            for (k, o) in o.iter_mut().enumerate() {
                let (a, b, c, d) = (self.h[0][k], self.h[1][k], self.h[2][k], self.h[3][k]);
                let (m0, m1) = ((c - a) * 0.5, (d - b) * 0.5);
                let (t2, t3) = (t * t, t * t * t);
                *o = b * (2.0 * t3 - 3.0 * t2 + 1.0) + m0 * (t3 - 2.0 * t2 + t) + c * (3.0 * t2 - 2.0 * t3) + m1 * (t3 - t2);
                if let Some(f) = &mut self.lp { let y = f[k][0].run(*o); *o = f[k][1].run(y); }
            }
            self.fade = (self.fade + 0.004).min(1.0);
            put(i, [o[0] * self.fade, o[1] * self.fade]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::analysis::detect_pitch;

    /// Two devices with clocks that disagree must not drift, click or run dry.
    #[test]
    fn clocks_that_disagree_stay_in_step() {
        for (from, to, off) in [(48_000.0f32, 48_000.0f32, 1.0f64), (44_100.0, 48_000.0, 1.002), (48_000.0, 44_100.0, 0.998), (16_000.0, 48_000.0, 1.001), (96_000.0, 48_000.0, 0.999), (48_000.0, 192_000.0, 1.001)] {
            let (mut p, mut r) = pipe(1, from, to, (from * 0.012) as usize);
            let (nin, nout) = ((from / 100.0) as usize, (to / 100.0) as usize);
            let (mut ph, mut debt, mut out) = (0.0f32, 0.0f64, vec![]);
            for _ in 0..3000 {
                debt += nin as f64 * off;
                while debt >= nin as f64 {
                    debt -= nin as f64;
                    for _ in 0..nin { ph = (ph + 440.0 / from) % 1.0; let _ = p.push((ph * std::f32::consts::TAU).sin() * 0.5); }
                }
                r.read(nout, |_, f| out.push(f[0]));
            }
            let tail = &out[out.len() - (to as usize)..];
            let jump = tail.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0f32, f32::max);
            let natural = 0.5 * std::f32::consts::TAU * 440.0 / to;
            println!("{from} -> {to} x{off}: gaps {}, waiting {}, biggest step {jump:.4} (natural {natural:.4})", r.gaps, r.waiting());
            assert!(r.gaps <= 3 && jump < natural * 1.6);
            assert!((r.waiting() as f32) < from * 0.1);
            if to == 48_000.0 { assert!((detect_pitch(tail).unwrap() - 440.0).abs() < 4.0); }
        }
    }
}
