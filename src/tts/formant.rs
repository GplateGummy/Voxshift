//! A small formant speech synth: a buzz (vocal cords) and hiss (breath) go
//! through moving filters (the mouth). No recordings and no AI.

use super::g2p::{text_to_sounds, Token};
use crate::dsp::{Buf, Rng, SR};
use std::f32::consts::{PI, TAU};

/// How one speech sound is made.
#[derive(Clone, Copy)]
struct Snd {
    f: [f32; 3],
    /// Where the mouth moves to, for sounds such as "ow" and "ay".
    to: Option<[f32; 3]>,
    voice: f32,
    hiss: f32,
    hiss_hz: f32,
    hiss_bw: f32,
    ms: f32,
    /// Stops close the mouth, then burst.
    stop: bool,
    nasal: bool,
    vowel: bool,
}
const Z: Snd = Snd { f: [500.0, 1500.0, 2500.0], to: None, voice: 0.0, hiss: 0.0, hiss_hz: 4000.0, hiss_bw: 2000.0, ms: 80.0, stop: false, nasal: false, vowel: false };
const fn v(f1: f32, f2: f32, f3: f32, ms: f32) -> Snd { Snd { f: [f1, f2, f3], voice: 1.0, ms, vowel: true, ..Z } }
const fn d(a: [f32; 3], b: [f32; 3], ms: f32) -> Snd { Snd { f: a, to: Some(b), voice: 1.0, ms, vowel: true, ..Z } }
const fn fr(f: [f32; 3], voice: f32, hiss: f32, hz: f32, bw: f32, ms: f32) -> Snd { Snd { f, voice, hiss, hiss_hz: hz, hiss_bw: bw, ms, ..Z } }
const fn st(f: [f32; 3], voice: f32, hiss: f32, hz: f32, bw: f32, ms: f32) -> Snd { Snd { stop: true, ..fr(f, voice, hiss, hz, bw, ms) } }
const fn so(f1: f32, f2: f32, f3: f32, ms: f32, nasal: bool) -> Snd { Snd { f: [f1, f2, f3], voice: 0.62, ms, nasal, ..Z } }

fn sound(p: &str) -> Snd {
    match p {
        "IY" => v(280.0, 2250.0, 2950.0, 130.0), "IH" => v(400.0, 1950.0, 2550.0, 90.0),
        "EH" => v(560.0, 1800.0, 2500.0, 105.0), "AE" => v(690.0, 1680.0, 2430.0, 145.0),
        "AA" => v(740.0, 1120.0, 2480.0, 150.0), "AO" => v(580.0, 880.0, 2450.0, 150.0),
        "AH" => v(630.0, 1220.0, 2430.0, 100.0), "AX" => v(500.0, 1420.0, 2450.0, 62.0),
        "UH" => v(450.0, 1080.0, 2300.0, 95.0), "UW" => v(310.0, 920.0, 2250.0, 135.0),
        "ER" => v(490.0, 1330.0, 1680.0, 130.0),
        "EY" => d([500.0, 1850.0, 2550.0], [310.0, 2220.0, 2850.0], 155.0), "OW" => d([540.0, 1000.0, 2400.0], [350.0, 850.0, 2300.0], 160.0),
        "AY" => d([740.0, 1220.0, 2500.0], [350.0, 2050.0, 2650.0], 185.0), "AW" => d([740.0, 1250.0, 2500.0], [400.0, 900.0, 2350.0], 185.0),
        "OY" => d([520.0, 850.0, 2400.0], [350.0, 2000.0, 2550.0], 200.0),
        "W" => so(300.0, 640.0, 2200.0, 65.0, false), "Y" => so(270.0, 2250.0, 3000.0, 60.0, false),
        "R" => so(340.0, 1100.0, 1450.0, 70.0, false), "L" => so(360.0, 1150.0, 2750.0, 68.0, false),
        "M" => so(260.0, 950.0, 2200.0, 75.0, true), "N" => so(260.0, 1600.0, 2600.0, 70.0, true), "NX" => so(260.0, 2100.0, 2700.0, 85.0, true),
        "S" => fr([350.0, 1600.0, 2600.0], 0.0, 0.42, 6800.0, 2600.0, 105.0), "Z" => fr([300.0, 1600.0, 2600.0], 0.42, 0.24, 6500.0, 2600.0, 80.0),
        "SH" => fr([350.0, 1700.0, 2500.0], 0.0, 0.46, 3300.0, 1700.0, 110.0), "ZH" => fr([300.0, 1700.0, 2500.0], 0.42, 0.24, 3200.0, 1700.0, 80.0),
        "F" => fr([340.0, 1050.0, 2200.0], 0.0, 0.13, 6000.0, 7000.0, 95.0), "V" => fr([300.0, 1050.0, 2200.0], 0.5, 0.05, 6000.0, 7000.0, 65.0),
        "TH" => fr([350.0, 1400.0, 2600.0], 0.0, 0.12, 5600.0, 6000.0, 90.0), "DH" => fr([300.0, 1400.0, 2600.0], 0.52, 0.04, 5600.0, 6000.0, 50.0),
        "HH" => fr([520.0, 1500.0, 2500.0], 0.0, 0.0, 1500.0, 3000.0, 62.0),
        "P" => st([300.0, 850.0, 2200.0], 0.0, 0.22, 1000.0, 1800.0, 92.0), "B" => st([250.0, 850.0, 2200.0], 1.0, 0.12, 900.0, 1500.0, 72.0),
        "T" => st([330.0, 1750.0, 2650.0], 0.0, 0.42, 4800.0, 2800.0, 88.0), "D" => st([260.0, 1750.0, 2650.0], 1.0, 0.24, 4200.0, 2600.0, 66.0),
        "K" => st([320.0, 1850.0, 2350.0], 0.0, 0.38, 2100.0, 1200.0, 98.0), "G" => st([260.0, 1850.0, 2350.0], 1.0, 0.22, 2000.0, 1200.0, 76.0),
        "CH" => st([320.0, 1750.0, 2550.0], 0.0, 0.46, 3300.0, 1800.0, 130.0), "JH" => st([260.0, 1750.0, 2550.0], 1.0, 0.3, 3100.0, 1800.0, 95.0),
        _ => Z,
    }
}

#[derive(Default, Clone, Copy)]
struct Reso { a: f32, b: f32, c: f32, y1: f32, y2: f32 }
impl Reso {
    fn set(&mut self, hz: f32, bw: f32) {
        let r = (-PI * bw / SR).exp();
        self.c = -r * r;
        self.b = 2.0 * r * (TAU * hz.min(SR * 0.45) / SR).cos();
        self.a = 1.0 - self.b - self.c;
    }
    fn run(&mut self, x: f32) -> f32 {
        let y = self.a * x + self.b * self.y1 + self.c * self.y2;
        self.y2 = self.y1;
        self.y1 = y + 1e-24;
        y
    }
}

pub struct Speaker {
    pub pitch: f32,
    /// Size of the mouth: 1.0 adult male, 1.2 adult female, 1.4 child.
    pub size: f32,
    pub speed: f32,
    pub melody: f32,
    /// Times the normal silence at commas and full stops.
    pub pause: f32,
    /// Extra breath, 0 to 1.
    pub air: f32,
    /// How unsteady the vocal cords are. 1 is normal.
    pub rough: f32,
    /// Loudness of S, T and K. 1 is normal.
    pub sharp: f32,
}
impl Default for Speaker { fn default() -> Self { Speaker { pitch: 118.0, size: 1.0, speed: 1.0, melody: 1.0, pause: 1.0, air: 0.0, rough: 1.0, sharp: 1.0 } } }

/// One control point every 5 ms.
#[derive(Clone, Copy)]
struct Frame { f: [f32; 3], voice: f32, asp: f32, hiss: f32, hz: f32, bw: f32, pitch: f32, nasal: f32 }

pub fn speak(text: &str, s: &Speaker) -> Buf {
    const STEP: f32 = 0.005;
    let toks = text_to_sounds(text);
    let mut frames: Vec<Frame> = vec![];
    let quiet = Frame { f: Z.f, voice: 0.0, asp: 0.0, hiss: 0.0, hz: 4000.0, bw: 2000.0, pitch: 1.0, nasal: 0.0 };
    frames.extend([quiet; 6]);
    // Split into phrases so the melody can fall towards each stop.
    let mut i = 0;
    while i < toks.len() {
        let end = toks[i..].iter().position(|t| matches!(t, Token::Pause(..))).map_or(toks.len(), |k| i + k);
        let (stop, question) = match toks.get(end) { Some(Token::Pause(a, q)) => (*a, *q), _ => (0.1, false) };
        let words: Vec<&Vec<&str>> = toks[i..end].iter().filter_map(|t| if let Token::Word(w) = t { Some(w) } else { None }).collect();
        let total: usize = words.iter().map(|w| w.len()).sum::<usize>().max(1);
        let mut done = 0;
        for (wi, w) in words.iter().enumerate() {
            let short = w.len() <= 2 && words.len() > 1;
            let stress = w.iter().position(|p| sound(p).vowel && *p != "AX");
            for (pi, p) in w.iter().enumerate() {
                let q = sound(p);
                let last_word = wi + 1 == words.len();
                let mut ms = q.ms;
                if q.vowel { ms *= if short { 0.8 } else if Some(pi) == stress { 1.15 } else { 0.88 }; }
                if last_word && pi + 2 >= w.len() { ms *= 1.3; }
                if pi > 0 && !q.vowel && !sound(w[pi - 1]).vowel { ms *= 0.75; }
                let n = ((ms * 0.001 / s.speed / STEP) as usize).max(4);
                let at = done as f32 / total as f32;
                let mut tone = 1.1 - 0.2 * at;
                if Some(pi) == stress && !short { tone += 0.13; }
                if question && at > 0.6 { tone += (at - 0.6) * 1.3; } else if last_word { tone -= 0.05; }
                let next_vowel = w.get(pi + 1).map(|p| sound(p)).filter(|x| x.vowel);
                for k in 0..n {
                    let t = (k as f32 + 0.5) / n as f32;
                    let mut f = Frame { f: q.f, voice: q.voice, asp: 0.0, hiss: q.hiss, hz: q.hiss_hz, bw: q.hiss_bw, pitch: 1.0 + (tone - 1.0) * s.melody, nasal: q.nasal as u8 as f32 };
                    if let Some(to) = q.to {
                        let m = ((t - 0.25) / 0.6).clamp(0.0, 1.0);
                        for j in 0..3 { f.f[j] += (to[j] - f.f[j]) * m; }
                    }
                    if *p == "HH" {
                        f.asp = 0.5;
                        if let Some(nv) = next_vowel { f.f = nv.f; }
                    }
                    if q.stop {
                        // Affricates (ch, j) hiss for longer than plain stops.
                        let open = if *p == "CH" || *p == "JH" { 0.42 } else { 0.62 };
                        if t < open {
                            f.hiss = 0.0;
                            f.voice = q.voice * 0.16;
                        } else {
                            let e = 1.0 - (t - open) / (1.0 - open);
                            f.hiss *= if *p == "CH" || *p == "JH" { 1.0 } else { 0.4 + 0.8 * e };
                            f.voice = q.voice * 0.4;
                            if q.voice == 0.0 && next_vowel.is_some() { f.asp = 0.28 * (1.0 - e * 0.5); }
                        }
                    }
                    frames.push(f);
                }
                done += 1;
            }
        }
        let gap = (stop * s.pause / s.speed / STEP) as usize;
        let hold = frames.last().copied().unwrap_or(quiet);
        for _ in 0..gap { frames.push(Frame { voice: 0.0, asp: 0.0, hiss: 0.0, ..hold }); }
        i = end + 1;
    }
    frames.extend([quiet; 8]);

    // Glide between sounds. The mouth moves slower than the voice switches on.
    let smooth = |get: &dyn Fn(&Frame) -> f32, r: usize| -> Vec<f32> {
        let x: Vec<f32> = frames.iter().map(get).collect();
        (0..x.len()).map(|i| {
            let (a, b) = (i.saturating_sub(r), (i + r).min(x.len() - 1));
            x[a..=b].iter().sum::<f32>() / (b - a + 1) as f32
        }).collect()
    };
    let f: Vec<Vec<f32>> = (0..3).map(|j| smooth(&|f| f.f[j], 4)).collect();
    let (voice, asp, hiss) = (smooth(&|f| f.voice, 1), smooth(&|f| f.asp + f.voice * s.air * 0.9, 1), smooth(&|f| f.hiss * s.sharp, 1));
    let (pitch, nasal) = (smooth(&|f| f.pitch, 7), smooth(&|f| f.nasal, 2));

    let hiss_gain = 0.03;
    let per = (STEP * SR) as usize;
    let mut out = Vec::with_capacity(frames.len() * per);
    let mut res = [Reso::default(); 5];
    let mut nas = Reso::default();
    let mut hr = [Reso::default(); 2];
    let mut r = Rng(9_876_543);
    let (mut ph, mut lp, mut prev, mut jit) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for i in 0..frames.len() {
        let j = (i + 1).min(frames.len() - 1);
        for (k, q) in res.iter_mut().enumerate() {
            let (hz, bw) = match k {
                0 => (f[0][i], 70.0 + 60.0 * nasal[i] + 90.0 * asp[i]),
                1 => (f[1][i], 95.0 + 90.0 * nasal[i]),
                2 => (f[2][i], 140.0),
                3 => (3450.0, 240.0),
                _ => (4300.0, 330.0),
            };
            q.set(hz * s.size, bw);
        }
        nas.set(260.0 * s.size, 90.0);
        hr.iter_mut().for_each(|h| h.set(frames[i].hz, frames[i].bw));
        jit += (r.bi() * 0.012 * s.rough - jit) * 0.4;
        for n in 0..per {
            let t = n as f32 / per as f32;
            let l = |x: &Vec<f32>| x[i] + (x[j] - x[i]) * t;
            ph += s.pitch * l(&pitch) * (1.0 + jit) / SR;
            if ph >= 1.0 { ph -= 1.0; }
            // Rosenberg pulse: opens slowly, snaps shut.
            let g = if ph < 0.42 { 0.5 - 0.5 * (PI * ph / 0.42).cos() } else if ph < 0.58 { (PI * (ph - 0.42) / 0.32).cos() } else { 0.0 };
            let edge = (g - prev) * (SR / s.pitch / 90.0).min(8.0);
            prev = g;
            let w = r.bi();
            lp += (w - lp) * 0.5;
            let src = edge * l(&voice) + lp * (l(&asp) * 0.5 + 0.02 * l(&voice) * g);
            let nz = l(&nasal);
            let mut y = src + (nas.run(src) - src) * nz * 0.5;
            for q in &mut res { y = q.run(y); }
            let hs = { let a = hr[0].run(w); w * 0.02 + a * 14.0_f32.min(3000.0 / frames[i].bw * 6.0) };
            out.push(y + hs * l(&hiss) * hiss_gain);
        }
    }
    let mut b = Buf::mono(out);
    crate::dsp::offline::normalize(&mut b, -4.0);
    b
}
