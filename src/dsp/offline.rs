//! Edits that need the whole file at once. These only work in Sounds and in the speech sliders.

use super::*;
use std::f32::consts::PI;

fn sinc_resample(x: &[f32], ratio: f64, out_len: usize) -> Vec<f32> {
    // `ratio` = how many input samples each output sample moves forward.
    let cut = (1.0 / ratio).min(1.0) as f32;
    let half = (12.0 / cut).ceil().min(64.0) as isize;
    let mut out = Vec::with_capacity(out_len);
    const T: usize = 512;
    // Table of the windowed sinc so long files stay quick.
    let table: Vec<f32> = (0..=(half as usize * T))
        .map(|i| {
            let d = i as f32 / T as f32;
            let a = PI * d * cut;
            let s = if a.abs() < 1e-5 { 1.0 } else { a.sin() / a };
            let w = 0.5 + 0.5 * (PI * d / half as f32).cos();
            s * w * cut
        })
        .collect();
    for i in 0..out_len {
        let pos = i as f64 * ratio;
        let c = pos.floor() as isize;
        let f = (pos - c as f64) as f32;
        let mut y = 0.0;
        for k in (1 - half)..=half {
            let j = c + k;
            if j >= 0 && (j as usize) < x.len() {
                let d = ((k as f32 - f).abs() * T as f32) as usize;
                y += x[j as usize] * table.get(d).copied().unwrap_or(0.0);
            }
        }
        out.push(y);
    }
    out
}

/// Converts audio recorded at another sample rate to 48 kHz.
pub fn to_48k(ch: Vec<Vec<f32>>, rate: u32) -> Buf {
    if rate == SR_U || rate == 0 {
        return Buf { ch };
    }
    let r = rate as f64 / SR as f64;
    Buf { ch: ch.iter().map(|c| sinc_resample(c, r, (c.len() as f64 / r) as usize)).collect() }
}

/// Like a record player: faster also means higher.
pub fn speed(b: &mut Buf, factor: f32) {
    let f = factor.clamp(0.1, 8.0) as f64;
    if (f - 1.0).abs() < 1e-4 { return; }
    for c in &mut b.ch { *c = sinc_resample(c, f, (c.len() as f64 / f) as usize); }
}

/// Changes length without changing pitch, by overlapping small pieces that line up.
pub fn stretch(b: &mut Buf, factor: f32) {
    let f = factor.clamp(0.1, 8.0);
    let len = b.len();
    if (f - 1.0).abs() < 1e-3 || len < 4096 { return; }
    let (win, hop, seek) = (2048usize, 1024usize, 480isize);
    let m = b.mono_copy();
    let out_len = (len as f32 * f) as usize;
    let mut out = Buf::silence(b.channels(), out_len + win);
    let (mut o, mut last) = (0usize, 0isize);
    while o < out_len {
        let ideal = (o as f32 / f) as isize;
        let mut best = ideal;
        if o > 0 {
            // Look near the ideal spot for the piece that continues the last one best.
            let want = last + hop as isize;
            let mut top = f32::MIN;
            let score = |s: isize, st: usize| -> f32 {
                if s < 0 || s as usize + hop >= len || want as usize + hop >= len { return f32::MIN / 2.0; }
                let (a, c) = (&m[s as usize..], &m[want as usize..]);
                let (mut d, mut e) = (0.0, 1e-9);
                for i in (0..hop).step_by(st) { d += a[i] * c[i]; e += a[i] * a[i]; }
                d / e.sqrt()
            };
            for s in ((ideal - seek)..=(ideal + seek)).step_by(8) {
                let v = score(s, 8);
                if v > top { top = v; best = s; }
            }
            let c = best;
            top = f32::MIN;
            for s in (c - 8)..=(c + 8) {
                let v = score(s, 4);
                if v > top { top = v; best = s; }
            }
        }
        best = best.clamp(0, len as isize - 1);
        for (oc, ic) in out.ch.iter_mut().zip(&b.ch) {
            for i in 0..win {
                let j = best as usize + i;
                if j >= len || o + i >= oc.len() { break; }
                let w = if o == 0 && i < hop { 1.0 } else { 0.5 - 0.5 * (2.0 * PI * i as f32 / win as f32).cos() };
                oc[o + i] += ic[j] * w;
            }
        }
        last = best;
        o += hop;
    }
    out.ch.iter_mut().for_each(|c| c.truncate(out_len));
    *b = out;
}

pub fn reverse(b: &mut Buf) { b.ch.iter_mut().for_each(|c| c.reverse()); }

pub fn trim(b: &mut Buf, from: f32, to: f32) {
    let n = b.len();
    let a = ((from.max(0.0) * SR) as usize).min(n);
    let z = if to <= 0.0 { n } else { ((to * SR) as usize).clamp(a, n) };
    b.ch.iter_mut().for_each(|c| { c.truncate(z); c.drain(..a); });
}

pub fn trim_silence(b: &mut Buf, threshold_db: f32) {
    let t = db(threshold_db);
    let loud = |i: &usize| b.ch.iter().any(|c| c[*i].abs() > t);
    let n = b.len();
    let (a, z) = match ((0..n).find(loud), (0..n).rev().find(loud)) {
        (Some(a), Some(z)) => (a.saturating_sub(240), (z + 2400).min(n)),
        _ => return,
    };
    b.ch.iter_mut().for_each(|c| { c.truncate(z); c.drain(..a); });
}

pub fn fade(b: &mut Buf, sec: f32, out: bool) {
    let n = b.len();
    let f = ((sec * SR) as usize).min(n);
    for c in &mut b.ch {
        for i in 0..f {
            let g = i as f32 / f as f32;
            let k = if out { n - 1 - i } else { i };
            c[k] *= g * g * (3.0 - 2.0 * g);
        }
    }
}

pub fn normalize(b: &mut Buf, peak_db: f32) {
    let p = b.peak();
    if p > 1e-5 { b.scale(db(peak_db) / p); }
}

pub fn pad(b: &mut Buf, before: f32, after: f32) {
    let (x, y) = ((before.max(0.0) * SR) as usize, (after.max(0.0) * SR) as usize);
    for c in &mut b.ch {
        c.splice(0..0, std::iter::repeat(0.0).take(x));
        c.extend(std::iter::repeat(0.0).take(y));
    }
}

pub fn repeat(b: &mut Buf, times: usize, max_len: usize) {
    for c in &mut b.ch {
        let one = c.clone();
        for _ in 1..times {
            if c.len() + one.len() > max_len { break; }
            c.extend_from_slice(&one);
        }
    }
}

pub fn join(a: &mut Buf, b: &Buf) {
    if b.channels() > a.channels() { a.to_stereo(); }
    for i in 0..a.channels() { a.ch[i].extend_from_slice(b.side(i)); }
}
