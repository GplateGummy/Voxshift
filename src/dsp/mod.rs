//! All audio processing. Everything here runs at 48 kHz on `Buf`s of 1 or 2 channels.
//!
//! Every effect is listed once, in `registry.rs`. That single list feeds the
//! Luau `Engine` table, the help panel in Studio and the generated type file.

pub mod analysis;
pub mod creative;
pub mod distortion;
pub mod dynamics;
pub mod extra;
pub mod filters;
pub mod modulation;
pub mod noise;
pub mod offline;
pub mod registry;
pub mod spectral;
pub mod time;

use std::sync::atomic::{AtomicUsize, Ordering};

pub const SR: f32 = 48_000.0;
pub const SR_U: u32 = 48_000;
/// Files are pushed through the live effects in chunks of this many samples.
pub const FILE_CHUNK: usize = 480;

/// Window size used by pitch effects. Bigger sounds cleaner but adds delay.
static PITCH_WINDOW: AtomicUsize = AtomicUsize::new(1536);
pub fn set_pitch_window(n: usize) {
    PITCH_WINDOW.store(n.clamp(512, 4096) & !7, Ordering::Relaxed);
}
pub fn pitch_window() -> usize {
    PITCH_WINDOW.load(Ordering::Relaxed)
}

/// A piece of audio: one `Vec` per channel, all the same length.
#[derive(Clone, Debug, Default)]
pub struct Buf {
    pub ch: Vec<Vec<f32>>,
}

impl Buf {
    pub fn silence(channels: usize, len: usize) -> Self {
        Buf { ch: vec![vec![0.0; len]; channels] }
    }
    pub fn mono(v: Vec<f32>) -> Self {
        Buf { ch: vec![v] }
    }
    pub fn len(&self) -> usize {
        self.ch.first().map_or(0, |c| c.len())
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn channels(&self) -> usize {
        self.ch.len()
    }
    pub fn seconds(&self) -> f32 {
        self.len() as f32 / SR
    }
    pub fn to_stereo(&mut self) {
        if self.ch.len() == 1 {
            let c = self.ch[0].clone();
            self.ch.push(c);
        }
    }
    pub fn to_mono(&mut self) {
        if self.ch.len() == 2 {
            let r = self.ch.pop().unwrap();
            for (l, r) in self.ch[0].iter_mut().zip(r) {
                *l = (*l + r) * 0.5;
            }
        }
    }
    pub fn mono_copy(&self) -> Vec<f32> {
        match self.ch.len() {
            0 => vec![],
            1 => self.ch[0].clone(),
            _ => self.ch[0].iter().zip(&self.ch[1]).map(|(a, b)| (a + b) * 0.5).collect(),
        }
    }
    /// Channel for reading; mono audio gives the same channel on both sides.
    pub fn side(&self, i: usize) -> &[f32] {
        &self.ch[i.min(self.ch.len() - 1)]
    }
    pub fn scale(&mut self, g: f32) {
        self.each(|x| x * g);
    }
    pub fn each(&mut self, mut f: impl FnMut(f32) -> f32) {
        for c in &mut self.ch {
            for x in c.iter_mut() {
                *x = f(*x);
            }
        }
    }
    pub fn peak(&self) -> f32 {
        self.ch.iter().flatten().fold(0.0f32, |m, x| m.max(x.abs()))
    }
    pub fn rms(&self) -> f32 {
        let n = self.len() * self.channels();
        if n == 0 {
            return 0.0;
        }
        (self.ch.iter().flatten().map(|x| (x * x) as f64).sum::<f64>() / n as f64).sqrt() as f32
    }
    /// Adds `other` on top, growing (and going stereo) if needed.
    pub fn add(&mut self, other: &Buf, gain: f32) {
        if other.is_empty() {
            return;
        }
        if other.channels() > self.channels() {
            self.to_stereo();
        }
        if other.len() > self.len() {
            let n = other.len();
            self.ch.iter_mut().for_each(|c| c.resize(n, 0.0));
        }
        for i in 0..self.channels() {
            for (a, b) in self.ch[i].iter_mut().zip(other.side(i)) {
                *a += b * gain;
            }
        }
    }
    /// Removes broken numbers, so one bad effect can never blast noise.
    pub fn sanitize(&mut self) {
        self.each(|x| if x.is_finite() { x.clamp(-8.0, 8.0) } else { 0.0 });
    }
}

/// One running effect. It remembers what it needs between audio blocks.
pub trait Fx: Send {
    /// `p` holds the settings in the same order as the effect's parameter list.
    fn run(&mut self, buf: &mut Buf, p: &[f32]);
    /// How late the output is, in samples.
    fn latency(&self) -> usize {
        0
    }
    /// Seconds of extra sound after the input ends (echoes, reverb).
    fn tail(&self, _p: &[f32]) -> f32 {
        0.0
    }
}

pub fn db(x: f32) -> f32 {
    10f32.powf(x / 20.0)
}
pub fn to_db(x: f32) -> f32 {
    20.0 * x.max(1e-7).log10()
}
pub fn semis(x: f32) -> f32 {
    2f32.powf(x / 12.0)
}
/// Smoothing factor for a one-pole follower with the given time in milliseconds.
pub fn coef(ms: f32) -> f32 {
    (-1.0 / (ms.max(0.01) * 0.001 * SR)).exp()
}
pub fn mix(dry: f32, wet: f32, m: f32) -> f32 {
    dry + (wet - dry) * m
}

/// Small, fast random numbers for noise.
#[derive(Clone)]
pub struct Rng(pub u32);
impl Rng {
    pub fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32
    }
    pub fn bi(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }
}

/// Wave shapes shared by every effect with a `Wave` setting.
pub const WAVES: &[&str] = &["Sine", "Triangle", "Saw", "Square"];
pub fn wave(kind: usize, phase: f32) -> f32 {
    match kind {
        0 => (phase * std::f32::consts::TAU).sin(),
        1 => 1.0 - 4.0 * (phase - 0.5).abs(),
        2 => 2.0 * phase - 1.0,
        _ => {
            if phase < 0.5 {
                1.0
            } else {
                -1.0
            }
        }
    }
}

/// Steps a 0..1 phase forward and returns the value before the step.
pub fn step(phase: &mut f32, hz: f32) -> f32 {
    let p = *phase;
    *phase = (p + hz / SR).rem_euclid(1.0);
    p
}

/// A delay line that can be read between samples.
#[derive(Clone)]
pub struct Line {
    buf: Vec<f32>,
    w: usize,
}
impl Line {
    pub fn new(max: usize) -> Self {
        Line { buf: vec![0.0; (max + 4).next_power_of_two()], w: 0 }
    }
    pub fn push(&mut self, x: f32) {
        self.w = (self.w + 1) & (self.buf.len() - 1);
        self.buf[self.w] = if x.abs() < 1e-20 { 0.0 } else { x };
    }
    /// 0 is the newest sample.
    pub fn at(&self, d: usize) -> f32 {
        self.buf[self.w.wrapping_sub(d) & (self.buf.len() - 1)]
    }
    pub fn read(&self, d: f32) -> f32 {
        let d = d.clamp(0.0, (self.buf.len() - 3) as f32);
        let i = d as usize;
        let f = d - i as f32;
        self.at(i) * (1.0 - f) + self.at(i + 1) * f
    }
}

/// Keeps the loudness of a processed signal close to the original.
#[derive(Clone, Default)]
pub struct LevelMatch {
    a: f32,
    b: f32,
    g: f32,
}
impl LevelMatch {
    pub fn run(&mut self, dry_power: f32, wet: &mut [f32]) {
        let wp = wet.iter().map(|x| x * x).sum::<f32>() / wet.len().max(1) as f32;
        self.a = self.a * 0.8 + dry_power * 0.2;
        self.b = self.b * 0.8 + wp * 0.2;
        let target = if self.b > 1e-10 { (self.a / self.b).sqrt().min(8.0) } else { 0.0 };
        let n = wet.len().max(1) as f32;
        let (g0, dg) = (self.g, (target - self.g) / n);
        for (i, x) in wet.iter_mut().enumerate() {
            *x *= g0 + dg * i as f32;
        }
        self.g = target;
    }
}
pub fn power(x: &[f32]) -> f32 {
    x.iter().map(|x| x * x).sum::<f32>() / x.len().max(1) as f32
}

/// Runs a live effect over a whole audio file, including its tail.
pub fn run_on_file(fx: &mut dyn Fx, buf: &mut Buf, p: &[f32]) {
    if buf.is_empty() {
        return;
    }
    let lat = fx.latency();
    let tail = (fx.tail(p).clamp(0.0, 12.0) * SR) as usize;
    let total = buf.len() + tail;
    let mut out: Vec<Vec<f32>> = Vec::new();
    let mut pos = 0;
    while pos < total + lat {
        let mut chunk = Buf::silence(buf.channels(), FILE_CHUNK);
        for (d, s) in chunk.ch.iter_mut().zip(&buf.ch) {
            if pos < s.len() {
                let n = FILE_CHUNK.min(s.len() - pos);
                d[..n].copy_from_slice(&s[pos..pos + n]);
            }
        }
        fx.run(&mut chunk, p);
        if out.is_empty() {
            out = vec![Vec::with_capacity(total + lat + FILE_CHUNK); chunk.channels()];
        }
        for (o, c) in out.iter_mut().zip(&chunk.ch) {
            o.extend_from_slice(c);
        }
        pos += FILE_CHUNK;
    }
    for o in &mut out {
        o.drain(..lat.min(o.len()));
        o.truncate(total);
    }
    buf.ch = out;
    buf.sanitize();
    if tail > 0 {
        // Drop the silent end of the tail.
        let keep = buf.len() - tail;
        let last = (keep..buf.len()).rev().find(|&i| buf.ch.iter().any(|c| c[i].abs() > 2e-4)).unwrap_or(keep);
        buf.ch.iter_mut().for_each(|c| c.truncate((last + 1).max(1)));
    }
}
