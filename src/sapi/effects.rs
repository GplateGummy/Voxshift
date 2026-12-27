//! What makes the variants of a voice: whisper, a filter, a room, one flat note.

use super::data::{Effect, Mode, Modes, ReverbPreset};
use super::synth::{truncate, Random};

pub struct Effects<'a> { mode: &'a Mode, modes: &'a Modes, rate: u32, pub whisper: bool, filter: Option<PostFilter<'a>>, reverb: Option<Reverb>, reverb_on: bool, random: Random }

impl<'a> Effects<'a> {
    pub fn new(modes: &'a Modes, mode: &'a Mode, rate: u32) -> Self {
        let mut e = Effects { mode, modes, rate, whisper: false, filter: None, reverb: None, reverb_on: false, random: Random::new() };
        e.switch(mode);
        e
    }
    pub fn apply(&mut self, s: &mut [f32], silence: bool) {
        if let Some(f) = self.filter.as_mut().filter(|_| !silence) { f.apply(s); }
        if self.reverb_on { if let Some(r) = &mut self.reverb { r.process(s); } }
    }
    pub fn end_frame(&mut self) { if self.reverb_on { if let Some(r) = &mut self.reverb { r.random = self.random.next() as f32 * (1.0 / 4096.0); } } }
    /// `\Chr="Whisper"\` and friends.
    pub fn character(&mut self, name: &[u8]) {
        if name.eq_ignore_ascii_case(b"\"normal\"") { return self.reset(); }
        let tag = [b"\\Chr=".as_slice(), name, b"\\"].concat();
        let modes = self.modes;
        if let Some(m) = modes.modes.iter().find(|m| m.voice == self.mode.voice && m.variant > 0 && m.character_tag.as_deref().unwrap_or("").as_bytes().eq_ignore_ascii_case(&tag)) { self.switch(m); }
    }
    pub fn reset(&mut self) {
        self.whisper = false;
        self.filter = None;
        self.reverb_on = false;
        self.switch(self.mode);
    }
    fn switch(&mut self, m: &'a Mode) {
        for e in m.effects.iter().flatten() {
            match e {
                Effect::Whisper => self.whisper = true,
                Effect::PostFilter { coefficients } => self.filter = Some(PostFilter { coefficients, history: vec![0.0; coefficients.len()] }),
                Effect::Reverb { preset } => { if self.reverb.is_none() { self.reverb = Some(Reverb::new(&self.modes.reverb_presets[preset - 1], self.rate)); } self.reverb_on = true; }
                Effect::Monotone => {}
            }
        }
    }
}

struct PostFilter<'a> { coefficients: &'a [f32], history: Vec<f32> }
impl PostFilter<'_> {
    fn apply(&mut self, samples: &mut [f32]) {
        let (c, h) = (self.coefficients, &mut self.history);
        for s in samples {
            h[0] = *s;
            let mut sum = c[0] as f64 * *s as f64;
            for k in (1..c.len()).rev() { sum = c[k] as f64 * h[k] as f64 + sum; h[k] = h[k - 1]; }
            *s = sum as f32;
        }
    }
}

struct Line { gain: f32, buffer: Vec<f32>, at: usize }
struct Reverb { input_gain: f32, dry_gain: f32, modulation: f32, lines: Vec<Line>, random: f32 }
impl Reverb {
    fn new(p: &ReverbPreset, rate: u32) -> Reverb {
        let per_ms = (rate as f64 * 0.001f32 as f64) as f32;
        let lines = p.lines.iter().map(|l| Line { gain: l.gain, buffer: vec![0.0; truncate(l.delay as f64 * per_ms as f64).max(2) as usize], at: 0 }).collect();
        Reverb { input_gain: p.input_gain, dry_gain: p.dry_gain, modulation: p.length_modulation, lines, random: 0.0 }
    }
    fn process(&mut self, s: &mut [f32]) {
        let scale = (1.0 - self.modulation as f64 * self.random as f64) as f32;
        let mut wet: Vec<f32> = s.iter().map(|x| if self.input_gain > 0.0 { (self.input_gain as f64 * *x as f64) as f32 } else { 0.0 }).collect();
        for l in &mut self.lines {
            let end = truncate(l.buffer.len() as f64 * scale as f64).max(0) as usize;
            let gain = l.gain as f64;
            for d in &mut wet {
                let delayed = l.buffer[l.at] as f64;
                let v = delayed * gain + *d as f64;
                let mut stored = v as f32;
                if v > 0.0 { if !(stored as f64 >= 0.001) { stored = 0.0; } } else if stored as f64 > -0.001 { stored = 0.0; }
                l.buffer[l.at] = stored;
                *d = (delayed - stored as f64 * gain) as f32;
                l.at += 1;
                if l.at >= end { l.at = 0; }
            }
        }
        if !(self.dry_gain > 0.0) { return; }
        for (s, w) in s.iter_mut().zip(&wet) {
            let v = self.dry_gain as f64 * *s as f64 + *w as f64;
            *s = if !(v >= -32768.0) { -32768.0 } else if v > 32767.0 { 32767.0 } else { v as f32 };
        }
    }
}

/// The RoboSoft voices speak on one note. This is decided while the melody is made.
pub struct Monotone { own: bool, pub on: bool }
impl Monotone {
    pub fn new(m: &Mode) -> Monotone { let own = m.effects.iter().flatten().any(|e| *e == Effect::Monotone); Monotone { own, on: own } }
    pub fn character(&mut self, name: &[u8]) { if name.eq_ignore_ascii_case(b"\"normal\"") { self.reset(); } else if name.eq_ignore_ascii_case(b"\"monotone\"") { self.on = true; } }
    pub fn reset(&mut self) { self.on = self.own; }
}
