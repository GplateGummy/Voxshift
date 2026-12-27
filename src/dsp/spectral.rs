//! Effects that work on the spectrum: pitch, formant, robot, whisper, vocoder, noise removal.

use super::analysis::PitchTracker;
use super::filters::{Biquad, Kind};
use super::*;
use realfft::num_complex::Complex32;
use realfft::{ComplexToReal, RealFftPlanner, RealToComplex};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

/// Cuts sound into overlapping windows, hands each spectrum to a closure and
/// glues the results back together.
struct Stft {
    n: usize,
    hop: usize,
    win: Vec<f32>,
    fwd: Arc<dyn RealToComplex<f32>>,
    inv: Arc<dyn ComplexToReal<f32>>,
    input: Vec<f32>,
    acc: Vec<f32>,
    ready: Vec<f32>,
    fill: usize,
    t: Vec<f32>,
    spec: Vec<Complex32>,
    s1: Vec<Complex32>,
    s2: Vec<Complex32>,
}
impl Stft {
    fn new(n: usize, overlap: usize) -> Self {
        let mut pl = RealFftPlanner::<f32>::new();
        let (fwd, inv) = (pl.plan_fft_forward(n), pl.plan_fft_inverse(n));
        let hop = n / overlap;
        let win = (0..n).map(|i| 0.5 - 0.5 * (TAU * i as f32 / n as f32).cos()).collect();
        Stft {
            n, hop, win,
            input: vec![0.0; n],
            acc: vec![0.0; n],
            ready: vec![0.0; hop],
            fill: 0,
            t: vec![0.0; n],
            spec: fwd.make_output_vec(),
            s1: fwd.make_scratch_vec(),
            s2: inv.make_scratch_vec(),
            fwd, inv,
        }
    }
    fn latency(&self) -> usize { self.n }
    fn run(&mut self, x: &mut [f32], mut f: impl FnMut(&mut [Complex32])) {
        let (n, hop) = (self.n, self.hop);
        // Hann twice, summed over all overlaps, plus the unscaled inverse FFT.
        let norm = 1.0 / (0.375 * (n / hop) as f32 * n as f32);
        for v in x.iter_mut() {
            self.input[n - hop + self.fill] = *v;
            *v = self.ready[self.fill];
            self.fill += 1;
            if self.fill == hop {
                self.fill = 0;
                for i in 0..n { self.t[i] = self.input[i] * self.win[i]; }
                let _ = self.fwd.process_with_scratch(&mut self.t, &mut self.spec, &mut self.s1);
                f(&mut self.spec);
                self.spec[0].im = 0.0;
                self.spec[n / 2].im = 0.0;
                let _ = self.inv.process_with_scratch(&mut self.spec, &mut self.t, &mut self.s2);
                for i in 0..n { self.acc[i] += self.t[i] * self.win[i] * norm; }
                self.ready.copy_from_slice(&self.acc[..hop]);
                self.acc.copy_within(hop.., 0);
                self.acc[n - hop..].fill(0.0);
                self.input.copy_within(hop.., 0);
            }
        }
    }
}

/// Finds the smooth outline of a spectrum (the shape your mouth gives it).
struct Envelope {
    fwd: Arc<dyn RealToComplex<f32>>,
    inv: Arc<dyn ComplexToReal<f32>>,
    c: Vec<Complex32>,
    t: Vec<f32>,
    log: Vec<f32>,
    pub env: Vec<f32>,
    keep: usize,
}
impl Envelope {
    fn new(n: usize) -> Self {
        let mut pl = RealFftPlanner::<f32>::new();
        let (fwd, inv) = (pl.plan_fft_forward(n), pl.plan_fft_inverse(n));
        Envelope { c: fwd.make_output_vec(), t: vec![0.0; n], log: vec![0.0; n / 2 + 1], env: vec![0.0; n / 2 + 1], keep: 90.min(n / 4), fwd, inv }
    }
    fn run(&mut self, mag: &[f32]) {
        let n = self.t.len();
        let top = mag.iter().cloned().fold(1e-6f32, f32::max);
        for (l, m) in self.log.iter_mut().zip(mag) { *l = (m + top * 1e-4 + 1e-9).ln(); }
        self.env.fill(f32::NEG_INFINITY);
        // Repeating the smoothing with peaks kept makes it sit on top of the harmonics.
        for _ in 0..3 {
            for i in 0..self.log.len() { self.c[i] = Complex32::new(self.log[i].max(self.env[i]), 0.0); }
            let _ = self.inv.process(&mut self.c, &mut self.t);
            for q in 0..n {
                let d = q.min(n - q);
                self.t[q] *= if d >= self.keep { 0.0 } else { (0.5 + 0.5 * (PI * d as f32 / self.keep as f32).cos()) / n as f32 };
            }
            let _ = self.fwd.process(&mut self.t, &mut self.c);
            for i in 0..self.env.len() { self.env[i] = self.c[i].re; }
        }
    }
}

/// Moves pitch and voice character separately.
struct Shifter {
    st: Stft,
    env: Envelope,
    mag: Vec<f32>,
    phase: Vec<f32>,
    next: Vec<f32>,
    out: Vec<Complex32>,
    peaks: Vec<usize>,
    before: Vec<f32>,
    /// 0 = a clear tone, 1 = a hiss such as "s" or "f".
    hiss: f32,
}
impl Shifter {
    fn new() -> Self {
        let n = pitch_window();
        let b = n / 2 + 1;
        Shifter {
            st: Stft::new(n, 8),
            env: Envelope::new(n),
            mag: vec![0.0; b],
            phase: vec![0.0; b],
            next: vec![0.0; b],
            out: vec![Complex32::default(); b],
            peaks: vec![],
            before: vec![0.0; b],
            hiss: 0.0,
        }
    }
    /// `ratio` scales pitch, `formant` scales the voice's outline.
    fn run(&mut self, x: &mut [f32], ratio: f32, formant: f32) {
        let Shifter { st, env, mag, phase, next, out, peaks, before, hiss } = self;
        let (n, hop) = (st.n, st.hop);
        let use_env = (ratio / formant - 1.0).abs() > 0.003;
        if (ratio - 1.0).abs() < 1e-4 && !use_env {
            st.run(x, |_| {});
            return;
        }
        st.run(x, |spec| {
            let b = spec.len();
            for (m, s) in mag.iter_mut().zip(spec.iter()) { *m = s.norm(); }
            // Consonants: "s" and "f" have no pitch. Moving them makes speech lisp, so
            // they stay almost where they are.
            let (mut low, mut high, mut rise, mut sum) = (1e-9f32, 1e-9f32, 0.0f32, 1e-9f32);
            let split = (2200.0 / SR * n as f32) as usize;
            for k in 1..b {
                let e = mag[k] * mag[k];
                if k < split { low += e } else { high += e }
                rise += (mag[k] - before[k]).max(0.0);
                sum += mag[k];
            }
            before.copy_from_slice(mag);
            let h = ((high / (low + high) - 0.55) / 0.3).clamp(0.0, 1.0);
            *hiss += (h - *hiss) * 0.5;
            let ratio = ratio.powf(1.0 - 0.92 * *hiss);
            let formant = formant.powf(1.0 - 0.6 * *hiss);
            // Hard starts ("t", "k", clicks): line all waves up again so they stay sharp.
            let fresh = rise > sum * 0.62;
            if use_env { env.run(mag); }
            let top = mag.iter().cloned().fold(0.0f32, f32::max);
            peaks.clear();
            for k in 2..b - 2 {
                let m = mag[k];
                if m > top * 1e-5 && m > mag[k - 1] && m >= mag[k + 1] && m > mag[k - 2] && m >= mag[k + 2] { peaks.push(k); }
            }
            out.fill(Complex32::default());
            next.fill(0.0);
            let mut from = 0;
            for (i, &k) in peaks.iter().enumerate() {
                let to = match peaks.get(i + 1) {
                    Some(&nx) => (k..nx).min_by(|&a, &c| mag[a].total_cmp(&mag[c])).unwrap() + 1,
                    None => b,
                };
                let (l, c, r) = (mag[k - 1].max(1e-12).ln(), mag[k].max(1e-12).ln(), mag[k + 1].max(1e-12).ln());
                let exact = k as f32 + (0.5 * (l - r) / (l - 2.0 * c + r).min(-1e-6)).clamp(-0.5, 0.5);
                let move_by = exact * (ratio - 1.0);
                let whole = move_by.round();
                // Each harmonic keeps its own running phase, so it stays a clean tone.
                let ph = if fresh { 0.0 } else { (phase[k] + TAU * move_by * hop as f32 / n as f32).rem_euclid(TAU) };
                next[from..to].fill(ph);
                let turn = Complex32::from_polar(1.0, ph + PI * (move_by - whole));
                let s = whole as isize;
                for j in from..to {
                    let t = j as isize + s;
                    if t < 1 || t as usize >= b - 1 { continue; }
                    let t = t as usize;
                    let g = if use_env {
                        let src = t as f32 / formant;
                        let i0 = src as usize;
                        if i0 + 1 >= b { 0.0 } else {
                            let e = env.env[i0] + (env.env[i0 + 1] - env.env[i0]) * (src - i0 as f32);
                            (e - env.env[j]).clamp(-7.0, 3.5).exp()
                        }
                    } else { 1.0 };
                    out[t] += spec[j] * turn * g;
                }
                from = to;
            }
            std::mem::swap(phase, next);
            spec.copy_from_slice(out);
        });
    }
}

/// [Semitones, Formant] "Pitch": formant follows unless KeepVoice is on
pub struct Pitch { s: [Shifter; 2] }
impl Pitch { pub fn new() -> Self { Pitch { s: [Shifter::new(), Shifter::new()] } } }
impl Fx for Pitch {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let r = semis(p[0]);
        let f = if p[1] > 0.5 { 1.0 } else { r };
        for (c, s) in buf.ch.iter_mut().zip(&mut self.s) { s.run(c, r, f); }
    }
    fn latency(&self) -> usize { self.s[0].st.latency() }
}
/// [Semitones]
pub struct Formant { s: [Shifter; 2] }
impl Formant { pub fn new() -> Self { Formant { s: [Shifter::new(), Shifter::new()] } } }
impl Fx for Formant {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for (c, s) in buf.ch.iter_mut().zip(&mut self.s) { s.run(c, 1.0, semis(p[0])); }
    }
    fn latency(&self) -> usize { self.s[0].st.latency() }
}
/// [Pitch, Formant]
pub struct VoiceShift { s: [Shifter; 2] }
impl VoiceShift { pub fn new() -> Self { VoiceShift { s: [Shifter::new(), Shifter::new()] } } }
impl Fx for VoiceShift {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for (c, s) in buf.ch.iter_mut().zip(&mut self.s) { s.run(c, semis(p[0]), semis(p[1])); }
    }
    fn latency(&self) -> usize { self.s[0].st.latency() }
}

/// [Second, Third, Mix] adds two extra singers
pub struct Harmony { a: Shifter, b: Shifter, dry: Line }
impl Harmony { pub fn new() -> Self { Harmony { a: Shifter::new(), b: Shifter::new(), dry: Line::new(5000) } } }
impl Fx for Harmony {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        buf.to_mono();
        let mut a = buf.ch[0].clone();
        let mut b = a.clone();
        self.a.run(&mut a, semis(p[0]), 1.0);
        let second = p[1].abs() > 0.01;
        if second { self.b.run(&mut b, semis(p[1]), 1.0); }
        let lat = self.a.st.latency();
        for (i, x) in buf.ch[0].iter_mut().enumerate() {
            self.dry.push(*x);
            let w = a[i] + if second { b[i] } else { 0.0 };
            *x = self.dry.at(lat) * 0.8 + w * 0.8 * p[2];
        }
    }
    fn latency(&self) -> usize { self.a.st.latency() }
}

/// Shared by Monotone and AutoTune: follow the pitch, then pull it to a target.
struct Tuner { s: Shifter, t: PitchTracker, r: f32 }
impl Tuner {
    fn new() -> Self { Tuner { s: Shifter::new(), t: PitchTracker::new(), r: 1.0 } }
    fn run(&mut self, buf: &mut Buf, speed: f32, formant: f32, target: impl Fn(f32) -> f32) {
        buf.to_mono();
        let hop = self.s.st.hop;
        for c in buf.ch[0].chunks_mut(hop) {
            self.t.push(c);
            let want = self.t.get().map_or(self.r, |hz| (target(hz) / hz).clamp(0.2, 5.0));
            self.r += (want - self.r) * speed;
            self.s.run(c, self.r, formant);
        }
    }
}
/// [Note Hz, Formant, Strength]
pub struct Monotone { t: Tuner }
impl Monotone { pub fn new() -> Self { Monotone { t: Tuner::new() } } }
impl Fx for Monotone {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        self.t.run(buf, 0.6, semis(p[1]), |hz| hz * (p[0] / hz).powf(p[2]));
    }
    fn latency(&self) -> usize { self.t.s.st.latency() }
}
pub const KEYS: &[&str] = &["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
pub const SCALES: &[&str] = &["Chromatic", "Major", "Minor", "Pentatonic", "Blues"];
const NOTES: [&[i32]; 5] = [
    &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11], &[0, 2, 4, 5, 7, 9, 11], &[0, 2, 3, 5, 7, 8, 10],
    &[0, 2, 4, 7, 9], &[0, 3, 5, 6, 7, 10],
];
pub fn snap(hz: f32, key: i32, scale: usize) -> f32 {
    let n = 69.0 + 12.0 * (hz / 440.0).log2();
    let ok = |m: i32| NOTES[scale.min(4)].contains(&(m - key).rem_euclid(12));
    let c = n.round() as i32;
    let m = (c - 4..=c + 4).filter(|&m| ok(m)).min_by(|a, b| (*a as f32 - n).abs().total_cmp(&(*b as f32 - n).abs())).unwrap_or(c);
    440.0 * 2f32.powf((m as f32 - 69.0) / 12.0)
}
/// [Key, Scale, Speed, Shift]
pub struct AutoTune { t: Tuner }
impl AutoTune { pub fn new() -> Self { AutoTune { t: Tuner::new() } } }
impl Fx for AutoTune {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        self.t.run(buf, 0.03 + 0.97 * p[2] * p[2], 1.0, |hz| snap(hz, p[0] as i32, p[1] as usize) * semis(p[3]));
    }
    fn latency(&self) -> usize { self.t.s.st.latency() }
}

/// [Pitch, Mix] every window becomes one pulse, spaced at a fixed pitch
pub struct Robot { s: [RobotCh; 2], n: usize }
struct RobotCh { hist: Line, acc: Vec<f32>, r: usize, wait: f32, lm: LevelMatch }
impl Robot {
    pub fn new() -> Self {
        let n = 1024;
        let mk = || RobotCh { hist: Line::new(n), acc: vec![0.0; n], r: 0, wait: 0.0, lm: Default::default() };
        Robot { s: [mk(), mk()], n }
    }
}
impl Fx for Robot {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let n = self.n;
        thread_local! { static FFT: std::cell::RefCell<Option<(Arc<dyn RealToComplex<f32>>, Arc<dyn ComplexToReal<f32>>)>> = const { std::cell::RefCell::new(None) }; }
        let (fwd, inv) = FFT.with(|f| {
            f.borrow_mut().get_or_insert_with(|| {
                let mut p = RealFftPlanner::<f32>::new();
                (p.plan_fft_forward(n), p.plan_fft_inverse(n))
            }).clone()
        });
        let mut spec = fwd.make_output_vec();
        let mut t = vec![0.0f32; n];
        for (c, s) in buf.ch.iter_mut().zip(&mut self.s) {
            let pw = power(c);
            let mut wet = vec![0.0; c.len()];
            for (i, x) in c.iter().enumerate() {
                s.hist.push(*x);
                s.wait -= 1.0;
                if s.wait <= 0.0 {
                    s.wait += SR / p[0].max(20.0);
                    for k in 0..n { t[k] = s.hist.at(n - 1 - k) * (0.5 - 0.5 * (TAU * k as f32 / n as f32).cos()); }
                    let _ = fwd.process(&mut t, &mut spec);
                    for (k, z) in spec.iter_mut().enumerate() {
                        *z = Complex32::new(z.norm() * if k % 2 == 0 { 1.0 } else { -1.0 }, 0.0);
                    }
                    let _ = inv.process(&mut spec, &mut t);
                    for k in 0..n { s.acc[(s.r + k) & (n - 1)] += t[k] / n as f32 * (0.5 - 0.5 * (TAU * k as f32 / n as f32).cos()); }
                }
                wet[i] = std::mem::take(&mut s.acc[s.r]);
                s.r = (s.r + 1) & (n - 1);
            }
            s.lm.run(pw, &mut wet);
            for (i, x) in c.iter_mut().enumerate() { *x = mix(*x, wet[i], p[1]); }
        }
    }
    fn latency(&self) -> usize { self.n }
}

/// [Amount] throws away the voice's buzz and keeps only the breath
pub struct Whisper { s: [Stft; 2], r: Rng, lm: [LevelMatch; 2] }
impl Whisper { pub fn new() -> Self { Whisper { s: [Stft::new(768, 4), Stft::new(768, 4)], r: Rng(31_337), lm: Default::default() } } }
impl Fx for Whisper {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        for (i, c) in buf.ch.iter_mut().enumerate() {
            let pw = power(c);
            let r = &mut self.r;
            self.s[i].run(c, |spec| {
                for z in spec.iter_mut() {
                    let a = z.arg() + r.bi() * PI * p[0];
                    *z = Complex32::from_polar(z.norm(), a);
                }
            });
            self.lm[i].run(pw * 0.6, c);
        }
    }
    fn latency(&self) -> usize { self.s[0].latency() }
}

/// [Amount] smears the sound into a ghostly wash
pub struct Smear { s: [Stft; 2], m: [Vec<f32>; 2], r: Rng }
impl Smear { pub fn new() -> Self { Smear { s: [Stft::new(2048, 4), Stft::new(2048, 4)], m: [vec![0.0; 1025], vec![0.0; 1025]], r: Rng(271_828) } } }
impl Fx for Smear {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let keep = 0.55 + 0.43 * p[0];
        for (i, c) in buf.ch.iter_mut().enumerate() {
            let (m, r) = (&mut self.m[i], &mut self.r);
            self.s[i].run(c, |spec| {
                for (z, m) in spec.iter_mut().zip(m.iter_mut()) {
                    *m = z.norm().max(*m * keep);
                    *z = Complex32::from_polar(*m, z.arg() + r.bi() * PI * p[0]);
                }
            });
        }
    }
    fn latency(&self) -> usize { self.s[0].latency() }
    fn tail(&self, p: &[f32]) -> f32 { 0.2 + p[0] * 3.0 }
}

/// [Amount] learns the constant background noise and turns it down
pub struct Denoise { s: [Stft; 2], floor: [Vec<f32>; 2], sm: [Vec<f32>; 2], g: [Vec<f32>; 2] }
impl Denoise {
    pub fn new() -> Self {
        let v = |x: f32| [vec![x; 513], vec![x; 513]];
        Denoise { s: [Stft::new(1024, 4), Stft::new(1024, 4)], floor: v(1.0), sm: v(0.0), g: v(1.0) }
    }
}
impl Fx for Denoise {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let least = db(-6.0 - 30.0 * p[0]);
        for (i, c) in buf.ch.iter_mut().enumerate() {
            let (fl, sm, g) = (&mut self.floor[i], &mut self.sm[i], &mut self.g[i]);
            self.s[i].run(c, |spec| {
                for (k, z) in spec.iter_mut().enumerate() {
                    let m = z.norm();
                    sm[k] = sm[k] * 0.8 + m * 0.2;
                    // The floor drops fast to quiet moments and creeps up slowly.
                    fl[k] = if sm[k] < fl[k] { fl[k] * 0.7 + sm[k] * 0.3 } else { fl[k] * 1.0015 + 1e-9 };
                    let snr = m / (fl[k] * (1.4 + p[0] * 1.6)).max(1e-9);
                    let want = (1.0 - 1.0 / (snr * snr).max(1.0001)).max(0.0).sqrt().max(least);
                    g[k] += (want - g[k]) * if want > g[k] { 0.6 } else { 0.25 };
                    *z *= g[k];
                }
            });
        }
    }
    fn latency(&self) -> usize { self.s[0].latency() }
}

pub const CHORDS: &[&str] = &["Single", "Octave", "Power", "Major", "Minor", "Sus4", "Diminished"];
const CHORD: [&[f32]; 7] = [&[0.0], &[-12.0, 0.0], &[0.0, 7.0, 12.0], &[0.0, 4.0, 7.0], &[0.0, 3.0, 7.0], &[0.0, 5.0, 7.0], &[0.0, 3.0, 6.0]];
const BANDS: usize = 24;
/// [Pitch, Chord, Wave, Noise, Follow, Mix] your mouth shapes a synth
pub struct Vocoder {
    m: [[Biquad; 2]; BANDS], c: [[Biquad; 2]; BANDS], env: [f32; BANDS],
    ph: [f32; 4], n: Rng, lm: LevelMatch, t: PitchTracker, hz: f32, hi: Biquad,
}
impl Vocoder {
    pub fn new() -> Self {
        let mut m = [[Biquad::default(); 2]; BANDS];
        for (i, f) in m.iter_mut().enumerate() {
            let hz = 110.0 * (8500.0f32 / 110.0).powf(i as f32 / (BANDS - 1) as f32);
            f.iter_mut().for_each(|b| b.set(Kind::BandPass, hz, 5.5, 0.0));
        }
        let mut hi = Biquad::default();
        hi.set(Kind::HighPass, 5000.0, 0.7, 0.0);
        Vocoder { m, c: m, env: [0.0; BANDS], ph: [0.0, 0.31, 0.57, 0.83], n: Rng(5551), lm: Default::default(), t: PitchTracker::new(), hz: 0.0, hi }
    }
}
impl Fx for Vocoder {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        buf.to_mono();
        let c = &mut buf.ch[0];
        let pw = power(c);
        if p[4] > 0.5 { self.t.push(c); }
        let base = if p[4] > 0.5 { self.t.get().map_or(p[0], |h| snap(h, 0, 0)) } else { p[0] };
        if self.hz == 0.0 { self.hz = base; }
        let notes = CHORD[(p[1] as usize).min(6)];
        let (at, re) = (coef(4.0), coef(28.0));
        let mut wet = vec![0.0; c.len()];
        for (i, x) in c.iter().enumerate() {
            self.hz += (base - self.hz) * 0.002;
            let mut car = 0.0;
            for (k, s) in notes.iter().enumerate() { car += wave(p[2] as usize, step(&mut self.ph[k], self.hz * semis(*s))); }
            let hiss = self.n.bi();
            car = car / notes.len() as f32 + hiss * p[3] * 0.6;
            let mut y = 0.0;
            for b in 0..BANDS {
                let a = { let q = self.m[b][0].run(*x); self.m[b][1].run(q) }.abs();
                self.env[b] = a + (self.env[b] - a) * if a > self.env[b] { at } else { re };
                // The top bands carry "s" and "t", which need noise to be heard.
                let src = if b > 19 { car * 0.4 + hiss * 0.6 } else { car };
                y += { let q = self.c[b][0].run(src); self.c[b][1].run(q) } * self.env[b];
            }
            wet[i] = y * 10.0;
        }
        self.lm.run(pw, &mut wet);
        for (x, w) in c.iter_mut().zip(&wet) { *x = mix(*x, w + self.hi.run(*x) * 0.25 * p[5], p[5]); }
    }
}

/// [Pitch Hz, Formant, Strength] learns how high you speak, then moves you to a target.
/// Works the same for low and high voices, and keeps your natural melody.
pub struct MatchPitch { s: Shifter, t: PitchTracker, avg: f32, n: f32, r: f32 }
impl MatchPitch { pub fn new() -> Self { MatchPitch { s: Shifter::new(), t: PitchTracker::new(), avg: 0.0, n: 0.0, r: 1.0 } } }
impl Fx for MatchPitch {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        buf.to_mono();
        for c in buf.ch[0].chunks_mut(self.s.st.hop) {
            self.t.push(c);
            if let Some(hz) = self.t.get().filter(|h| (65.0..600.0).contains(h)) {
                // Learns quickly at first, then only follows slow changes.
                self.n = (self.n + 1.0).min(1200.0);
                let l = hz.log2();
                self.avg += (l - self.avg) / self.n;
            }
            if self.n > 3.0 {
                let want = (p[0].log2() - self.avg) * p[2];
                self.r += (want.clamp(-2.0, 2.0).exp2() - self.r) * 0.06;
            }
            self.s.run(c, self.r, semis(p[1]));
        }
    }
    fn latency(&self) -> usize { self.s.st.latency() }
}

/// [Key, Scale, Second, Third, Mix] extra singers that stay in key
pub struct ScaleHarmony { a: Shifter, b: Shifter, t: PitchTracker, r: [f32; 2], dry: Line }
impl ScaleHarmony { pub fn new() -> Self { ScaleHarmony { a: Shifter::new(), b: Shifter::new(), t: PitchTracker::new(), r: [1.0; 2], dry: Line::new(5000) } } }
fn scale_step(hz: f32, key: i32, scale: usize, steps: i32) -> f32 {
    let list = NOTES[scale.min(4)];
    let n = (69.0 + 12.0 * (snap(hz, key, scale) / 440.0).log2()).round() as i32 - key;
    let at = list.iter().position(|x| *x == n.rem_euclid(12)).unwrap_or(0) as i32 + steps;
    let len = list.len() as i32;
    let m = n.div_euclid(12) * 12 + at.div_euclid(len) * 12 + list[at.rem_euclid(len) as usize] + key;
    440.0 * 2f32.powf((m as f32 - 69.0) / 12.0)
}
impl Fx for ScaleHarmony {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        buf.to_mono();
        let hop = self.a.st.hop;
        let lat = self.a.st.latency();
        for c in buf.ch[0].chunks_mut(hop) {
            self.t.push(c);
            if let Some(hz) = self.t.get() {
                for (k, r) in self.r.iter_mut().enumerate() {
                    let steps = p[2 + k].round() as i32;
                    let want = (scale_step(hz, p[0] as i32, p[1] as usize, steps) / hz).clamp(0.2, 5.0);
                    *r += (want - *r) * 0.35;
                }
            }
            let (mut a, mut b) = (c.to_vec(), c.to_vec());
            self.a.run(&mut a, self.r[0], 1.0);
            let third = p[3].round() != 0.0;
            if third { self.b.run(&mut b, self.r[1], 1.0); }
            for (i, x) in c.iter_mut().enumerate() {
                self.dry.push(*x);
                *x = self.dry.at(lat) * 0.8 + (a[i] + if third { b[i] } else { 0.0 }) * 0.75 * p[4];
            }
        }
    }
    fn latency(&self) -> usize { self.a.st.latency() }
}

/// [People, Spread, Width] a group of different people saying the same thing
pub struct Ensemble { s: Vec<Shifter>, l: Vec<Line>, ph: f32 }
impl Ensemble { pub fn new() -> Self { Ensemble { s: vec![], l: vec![], ph: 0.0 } } }
impl Fx for Ensemble {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let n = (p[0] as usize).clamp(2, 8);
        while self.s.len() < n { self.s.push(Shifter::new()); self.l.push(Line::new(6000)); }
        let x = buf.mono_copy();
        buf.ch.iter_mut().for_each(|c| c.fill(0.0));
        let g = 1.15 / (n as f32).sqrt();
        let sway = step(&mut self.ph, 0.21 * x.len() as f32);
        for k in 0..n {
            // Everyone gets their own pitch, size, timing and place.
            let u = [0.0, -0.9, 0.8, -0.35, 0.45, -1.0, 1.0, 0.15][k];
            let v = [0.0, 0.7, -0.6, -1.0, 0.9, -0.3, 0.4, 1.0][k];
            let mut y = x.clone();
            let wob = 0.12 * ((sway + k as f32 * 0.37) * TAU).sin();
            self.s[k].run(&mut y, semis((u + wob) * p[1]), semis(v * p[1] * 0.9));
            let late = 40.0 + 260.0 * k as f32 * (0.3 + 0.7 * p[1] / 3.0).min(1.5);
            let side = v * p[2];
            for (i, s) in y.iter().enumerate() {
                self.l[k].push(*s);
                let o = self.l[k].read(late + 60.0 * wob) * g;
                buf.ch[0][i] += o * (1.0 - side.max(0.0));
                buf.ch[1][i] += o * (1.0 + side.min(0.0));
            }
        }
    }
    fn latency(&self) -> usize { pitch_window() }
}

/// [Quality, Mix] the watery sound of a very small MP3 or a bad call
pub struct LowBitrate { s: [Stft; 2], r: Rng, on: [Vec<f32>; 2], dry: [Line; 2] }
impl LowBitrate { pub fn new() -> Self { LowBitrate { s: [Stft::new(1024, 4), Stft::new(1024, 4)], r: Rng(128), on: [vec![0.0; 40], vec![0.0; 40]], dry: [Line::new(2000), Line::new(2000)] } } }
impl Fx for LowBitrate {
    fn run(&mut self, buf: &mut Buf, p: &[f32]) {
        let q = p[0];
        for (i, c) in buf.ch.iter_mut().enumerate() {
            let dry = c.clone();
            let (r, on) = (&mut self.r, &mut self.on[i]);
            self.s[i].run(c, |spec| {
                let b = spec.len();
                let top = ((3200.0 + 13_000.0 * q) / SR * 2.0 * b as f32) as usize;
                let edge = |k: usize| ((k as f32 / 32.0).powf(1.8) * b as f32) as usize;
                let loud = spec.iter().map(|z| z.norm_sqr()).fold(0.0, f32::max);
                for k in 0..32 {
                    let (a, z) = (edge(k), edge(k + 1).max(edge(k) + 1).min(b));
                    if a >= b { break; }
                    let e = spec[a..z].iter().map(|z| z.norm_sqr()).fold(0.0, f32::max);
                    // Each band is kept or thrown away as a whole, which makes the "swirl".
                    let keep = a < top && e > loud * (0.02 * (1.0 - q).powi(2)) * (0.5 + r.next());
                    on[k] = if keep { 1.0 } else { on[k] * 0.25 };
                    let step = (e.sqrt() * (0.55 * (1.0 - q) + 0.03)).max(1e-9);
                    for x in &mut spec[a..z] { let m = x.norm(); let m2 = (m / step).round() * step; *x *= if m > 1e-12 { m2 / m * on[k] } else { 0.0 }; }
                }
            });
            for (k, x) in c.iter_mut().enumerate() { self.dry[i].push(dry[k]); *x = mix(self.dry[i].at(1024), *x, p[1]); }
        }
    }
    fn latency(&self) -> usize { self.s[0].latency() }
}
