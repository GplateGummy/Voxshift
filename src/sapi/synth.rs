//! From frames to sound: decodes the recorded units, moves their pitch and
//! length, and runs them through the voice's filter.
//!
//! The rounding steps (`as f32`) are part of the sound. The original engine
//! rounds at exactly these places.

use super::data::Inventory;
use super::effects::Effects;

/// The random numbers of the Microsoft C library.
#[derive(Clone)]
pub struct Random(u32);
impl Random {
    pub fn new() -> Random { Random(1) }
    pub fn next(&mut self) -> i32 { self.0 = self.0.wrapping_mul(214013).wrapping_add(2531011); (self.0 >> 16) as i32 & 0x7FFF }
}
pub fn truncate(v: f64) -> i32 { if v.is_nan() || v.abs() >= 9223372036854775808.0 { 0 } else { v as i64 as i32 } }

/// Tables that every synthesizer of a voice shares.
pub struct Tables { rate: f32, sine: Vec<f32>, fade: Vec<f32>, noise: Vec<i8> }
impl Tables {
    pub fn new(size: usize, rate: u32) -> Tables {
        let step = std::f64::consts::PI / size as f64;
        let mut sine = vec![0.0f32; 2 * size];
        for i in 1..size / 2 {
            let v = (i as f64 * step).sin() as f32;
            sine[i] = v;
            sine[size - i] = v;
            sine[size + i] = -v;
            sine[2 * size - i] = -v;
        }
        sine[size / 2] = 1.0;
        sine[size * 3 / 2] = -1.0;
        let fade = (0..size).map(|i| (((i as f64 * step).cos() + 1.0) * 0.5) as f32).collect();
        let mut random = Random::new();
        let mut kept: Option<f32> = None;
        let noise = (0..rate).map(|_| {
            let v = kept.take().unwrap_or_else(|| {
                let a = random.next() as f64 * 3.0517578125e-05;
                let b = random.next() as f64 * 3.0517578125e-05;
                let radius = ((1.0 - a).ln() * -2.0).sqrt();
                let angle = b * (2.0 * std::f64::consts::PI);
                kept = Some((angle.sin() * radius) as f32);
                (angle.cos() * radius) as f32
            });
            let s = v as f64 * 50.0;
            truncate(if s > 0.0 { s + 0.5 } else { s - 0.5 }) as i8
        }).collect();
        Tables { rate: rate as f32, sine, fade, noise }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Point { pub time: f32, pub pitch: i16, pub amplitude: f32 }
#[derive(Clone, Debug)]
pub struct Frame { pub unit: usize, pub duration: f32, pub points: Vec<Point> }

struct Decoded { periods: Vec<i32>, lengths: Vec<usize>, starts: Vec<usize>, coefficients: Vec<Vec<f32>>, excitation: Vec<f32> }
struct Period { frame: usize, reversed: bool, length: usize }

pub struct Synthesizer<'a> {
    inventory: &'a Inventory,
    tables: &'a Tables,
    memory: Vec<f32>,
    noise_at: usize,
    pub effects: Effects<'a>,
}

/// Seconds.
const LONGEST: usize = 3600;
const SILENCE_PIECE: usize = 1 << 14;

impl<'a> Synthesizer<'a> {
    pub fn new(inventory: &'a Inventory, tables: &'a Tables, effects: Effects<'a>) -> Self { Synthesizer { memory: vec![0.0; inventory.order + 1], inventory, tables, noise_at: 0, effects } }

    pub fn speak(&mut self, f: &Frame, out: &mut Vec<i16>) -> Result<(), String> {
        if f.unit != 0 {
            let s = self.unit(f)?;
            self.effects.end_frame();
            encode(&s, out);
            return Ok(());
        }
        let v = f.duration as f64 * self.tables.rate as f64;
        let mut left = if v > 0.0 && v < 4611686018427387904.0 { v as i64 as usize } else { 0 };
        // A tag can ask for 49 days of silence.
        if out.len() + left > self.tables.rate as usize * LONGEST { return Err("This text takes more than an hour to say.".into()); }
        self.memory.fill(0.0);
        while left > 0 {
            let mut s = vec![0.0; left.min(SILENCE_PIECE)];
            self.effects.apply(&mut s, true);
            encode(&s, out);
            left -= s.len();
        }
        self.effects.end_frame();
        Ok(())
    }

    fn unit(&mut self, f: &Frame) -> Result<Vec<f32>, String> {
        if f.points.len() < 2 { return Err(format!("unit {} has {} points", f.unit, f.points.len())); }
        // The original makes room for the samples and starts over with twice as
        // much when that isn't enough. Starting over moves the noise along.
        let mut room = truncate((self.tables.rate as f64 * f.duration as f64 * 1.5).ceil() * 4.0) as u32;
        loop {
            if let Some(s) = self.try_unit(f, (room >> 2) as usize)? { return Ok(s); }
            if room == 0 { return Err(format!("unit {} has no length", f.unit)); }
            room <<= 1;
        }
    }
    fn try_unit(&mut self, f: &Frame, room: usize) -> Result<Option<Vec<f32>>, String> {
        let rate = self.tables.rate as f64;
        let duration = f.duration as f64;
        let unit = self.decode(f.unit)?;
        let positions: Vec<f64> = f.points.iter().map(|p| (p.time as f64 * duration * rate) as f32 as f64).collect();
        let pitches: Vec<f64> = f.points.iter().map(|p| p.pitch as f64).collect();
        let amplitudes: Vec<f64> = f.points.iter().map(|p| p.amplitude as f64).collect();
        let scale = (rate * duration / unit.excitation.len() as f64) as f32 as f64;
        let plan = plan_periods(&unit.periods, scale, rate, &positions, &pitches);
        let count: usize = plan.iter().map(|p| p.length).sum();
        if count > room { return Ok(None); }
        let mut samples = vec![0.0f32; count];
        let mut at = 0;
        for p in &plan {
            let amplitude = value_at(at as f64, &positions, &amplitudes) as f32;
            let s = unit.starts[p.frame];
            copy_period(&unit.excitation[s..s + unit.lengths[p.frame]], &mut samples[at..at + p.length], amplitude, p.reversed, &self.tables.fade);
            at += p.length;
        }
        at = 0;
        for p in &plan {
            all_pole(&unit.coefficients[p.frame], &mut self.memory, &mut samples[at..at + p.length]);
            at += p.length;
        }
        self.effects.apply(&mut samples, false);
        Ok(Some(samples))
    }

    /// The filter of one frame, made from its line spectral frequencies.
    fn predictor(&self, indices: &[u8]) -> Vec<f32> {
        let order = self.inventory.order;
        let mut v: Vec<(f32, f64)> = Vec::with_capacity(order);
        for (book, row) in self.inventory.lines.iter().zip(indices) {
            let s = *row as usize * book.columns;
            for c in 0..book.columns { v.push((book.values[s + c], book.cosines[s + c])); }
        }
        if (1..order).any(|i| !(v[i].0 > v[i - 1].0)) { v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal)); }
        let half = order / 2;
        let (mut p1, mut p2, mut q1, mut q2) = (vec![0.0f64; half], vec![0.0f64; half], vec![0.0f64; half], vec![0.0f64; half]);
        let mut out = vec![0.0f32; order + 1];
        out[0] = 1.0;
        let mut previous = 0.0;
        for step in 0..=order {
            let impulse = if step == 0 { 1.0 } else { 0.0 };
            let (mut p, mut q) = (previous + impulse, impulse - previous);
            previous = impulse;
            for s in 0..half {
                let op = v[2 * s].1 * p1[s] + p2[s] + p;
                let oq = v[2 * s + 1].1 * q1[s] + q2[s] + q;
                p2[s] = p1[s];
                p1[s] = p;
                q2[s] = q1[s];
                q1[s] = q;
                p = op;
                q = oq;
            }
            if step > 0 { out[step] = ((p + q) * 0.5) as f32; }
        }
        out
    }

    fn decode(&mut self, unit: usize) -> Result<Decoded, String> {
        let inv = self.inventory;
        let r = inv.record(unit).ok_or_else(|| format!("unit {unit} is not in the voice"))?;
        let (size, lines) = (inv.size, inv.lines.len());
        let mut d = Decoded { periods: r.periods.clone(), lengths: vec![], starts: vec![], coefficients: vec![], excitation: vec![] };
        let mut total = 0;
        for (i, p) in r.periods.iter().enumerate() {
            let l = p.unsigned_abs() as usize;
            d.lengths.push(l);
            d.starts.push(total);
            total += l;
            d.coefficients.push(self.predictor(&r.line_indices[i * lines..(i + 1) * lines]));
        }
        d.excitation = vec![0.0; total];
        let whisper = self.effects.whisper;
        let mut spectrum = vec![0.0f32; size];
        let mut work = vec![0.0f32; size];
        let mut indices = &r.spectrum_indices[..];
        let noise_gain = 0.02f32 as f64;
        for (i, &period) in r.periods.iter().enumerate() {
            let length = d.lengths[i];
            let out = &mut d.excitation[d.starts[i]..d.starts[i] + length];
            let gain = r.gains[i] as f64;
            if period <= 0 || whisper {
                let factor = gain * noise_gain;
                if length + self.noise_at >= self.tables.noise.len() { self.noise_at = 0; }
                for (k, o) in out.iter_mut().enumerate() { *o = (self.tables.noise[self.noise_at + k] as f64 * factor) as f32; }
                self.noise_at += length;
            } else {
                let delta = !inv.delta.is_empty() && i != 0 && d.periods[i - 1] >= 0;
                let books = if delta { &inv.delta } else { spectrum.fill(0.0); &inv.first };
                let mut start = 1;
                for (b, book) in books.iter().enumerate() {
                    let half = book.columns / 2;
                    let v = book.row(indices[b]);
                    let im = size - start - half + 1;
                    for k in 0..half {
                        if delta {
                            spectrum[start + k] = (v[k] as f64 + spectrum[start + k] as f64) as f32;
                            spectrum[im + k] = (spectrum[im + k] as f64 + v[half + k] as f64) as f32;
                        } else {
                            spectrum[start + k] = v[k];
                            spectrum[im + k] = v[half + k];
                        }
                    }
                    start += half;
                }
                indices = &indices[books.len()..];
                work.copy_from_slice(&spectrum);
                inverse_transform(&mut work, size, inv.exponent, &self.tables.sine);
                for w in &mut work { *w = (gain * *w as f64) as f32; }
                // The pulse is longer than one period: its end wraps around.
                let count = (size / 2).min(length);
                out[..count].copy_from_slice(&work[..count]);
                out[count..].fill(0.0);
                let tail = length - count;
                for k in 0..count { out[tail + k] = (work[size - count + k] as f64 + out[tail + k] as f64) as f32; }
            }
            if period > 0 && whisper { d.periods[i] = -period; }
        }
        Ok(d)
    }
}

fn encode(s: &[f32], out: &mut Vec<i16>) { out.extend(s.iter().map(|v| (if *v > 32767.0 { 32767.0 } else if !(*v >= -32768.0) { -32768.0 } else { *v } as f64).round_ties_even() as i16)); }

fn value_at(position: f64, positions: &[f64], values: &[f64]) -> f64 {
    let mut s = 1;
    while s < positions.len() - 1 && position > positions[s] { s += 1; }
    let (first, origin) = (values[s - 1], positions[s - 1]);
    (values[s] - first) * (position - origin) / (positions[s] - origin) + first
}

fn plan_periods(periods: &[i32], scale: f64, rate: f64, positions: &[f64], pitches: &[f64]) -> Vec<Period> {
    let mut plan = vec![];
    let mut sum = 0.0f64;
    let mut source_time = 0.0f32;
    let (mut frame, mut out_at, mut copies, mut reversed) = (0, 0usize, 0, false);
    while frame < periods.len() {
        let period = periods[frame] as f64;
        let unvoiced = !(period >= 0.0);
        let (source, mut length);
        if unvoiced {
            source = truncate(-period + 0.5);
            length = source;
        } else {
            let pitch = value_at(out_at as f64, positions, pitches);
            source = truncate(period + 0.5);
            length = truncate(rate / pitch);
            if length > 2 * source { length = 2 * source; }
            if source > 2 * length { length = source / 2; }
        }
        let half = length as f64 * -0.5 / scale;
        let stored = half as f32 as f64;
        let end = (source as f64 + source_time as f64) as f32;
        let skipped = sum - half > end as f64;
        if !skipped {
            reversed = unvoiced && copies % 2 == 1;
            sum = length as f64 / scale + sum;
            plan.push(Period { frame, reversed, length: length.max(0) as usize });
            out_at += length.max(0) as usize;
            copies += 1;
        }
        if sum - stored > end as f64 || copies >= 3 || reversed || skipped {
            frame += 1;
            copies = 0;
            source_time = end;
        }
    }
    plan
}

fn copy_period(source: &[f32], out: &mut [f32], amplitude: f32, reversed: bool, fade: &[f32]) {
    let n = out.len();
    if reversed { for i in 0..n { out[i] = source[n - 1 - i]; } }
    else if source.len() == n { out.copy_from_slice(source); }
    else if n > 0 {
        out.fill(0.0);
        let count = source.len().min(n);
        out[0] = source[0];
        let step = fade.len() as f64 / count as f64;
        let mut at = 0.5;
        for i in 1..count {
            at += step;
            let w = fade[truncate(at) as usize] as f64;
            out[i] = (source[i] as f64 * w + out[i] as f64) as f32;
            out[n - i] = (w * source[source.len() - i] as f64 + out[n - i] as f64) as f32;
        }
    }
    if amplitude != 1.0 && !amplitude.is_nan() { for o in out { *o = (amplitude as f64 * *o as f64) as f32; } }
}

fn all_pole(c: &[f32], memory: &mut [f32], samples: &mut [f32]) {
    for s in samples {
        memory[0] = *s;
        for k in (1..c.len()).rev() {
            memory[0] = (memory[0] as f64 - c[k] as f64 * memory[k] as f64) as f32;
            memory[k] = memory[k - 1];
        }
        *s = memory[0];
    }
}

/// The inverse of a real Fourier transform, in the order of steps the original uses.
fn inverse_transform(x: &mut [f32], size: usize, exponent: usize, sine: &[f32]) {
    let root = 0.70710677f32 as f64;
    let half = size / 2;
    if exponent > 1 {
        let (mut span, mut stride) = (2 * size, 1);
        for _ in 0..exponent - 1 {
            let mut step = span;
            span /= 2;
            let quarter = span / 4;
            let eighth = quarter / 2;
            stride *= 2;
            let mut start = 0;
            loop {
                let mut i1 = start;
                while i1 < size {
                    let (i2, i3, i4) = (i1 + quarter, i1 + 2 * quarter, i1 + 3 * quarter);
                    let (x1, x3) = (x[i1] as f64, x[i3] as f64);
                    let t1 = x1 - x3;
                    x[i1] = (x3 + x1) as f32;
                    x[i2] = (x[i2] as f64 + x[i2] as f64) as f32;
                    let x4 = x[i4] as f64;
                    x[i3] = (t1 - (x4 + x4)) as f32;
                    x[i4] = (t1 - x4 * -2.0) as f32;
                    if quarter != 1 {
                        let (j1, j2, j3, j4) = (i1 + eighth, i2 + eighth, i3 + eighth, i4 + eighth);
                        let (y1, y2, y3, y4) = (x[j1] as f64, x[j2] as f64, x[j3] as f64, x[j4] as f64);
                        let t2 = (y4 + y3) * root;
                        let u1 = (y2 - y1) * root;
                        x[j1] = (y1 + y2) as f32;
                        x[j2] = (y4 - y3) as f32;
                        x[j3] = ((t2 + u1) * -2.0) as f32;
                        x[j4] = ((u1 - t2 as f32 as f64) * 2.0) as f32;
                    }
                    i1 += step;
                }
                start = 2 * step - span;
                step *= 4;
                if start >= size - 1 { break; }
            }
            for j in 1..eighth {
                let a = j * stride;
                let (cc1, ss1, cc3, ss3) = (sine[a + half] as f64, sine[a] as f64, sine[3 * a + half] as f64, sine[3 * a] as f64);
                let (mut start, mut step) = (0, 2 * span);
                loop {
                    let mut i = start;
                    while i < size {
                        let i1 = i + j;
                        let (i2, i3, i4) = (i1 + quarter, i1 + 2 * quarter, i1 + 3 * quarter);
                        let i5 = i + quarter - j;
                        let (i6, i7, i8) = (i5 + quarter, i5 + 2 * quarter, i5 + 3 * quarter);
                        let (x1, x6) = (x[i1] as f64, x[i6] as f64);
                        let t1 = x1 - x6;
                        x[i1] = (x1 + x6) as f32;
                        let (x2, x5) = (x[i2] as f64, x[i5] as f64);
                        let t2 = x5 - x2;
                        x[i5] = (x2 + x5) as f32;
                        let (x3, x8) = (x[i3] as f64, x[i8] as f64);
                        let t3 = x3 + x8;
                        x[i6] = (x8 - x3) as f32;
                        let (x4, x7) = (x[i4] as f64, x[i7] as f64);
                        let t4 = x4 + x7;
                        x[i2] = (x4 - x7) as f32;
                        let f = |v: f64| v as f32 as f64;
                        let u4 = f(t2 - t3);
                        let (t1f, t2f, t4f) = (f(t1), f(t2), f(t4));
                        let t5 = f(t1f - t4f);
                        let u1 = f(t4f + t1f);
                        let u2 = f(t3 + t2f);
                        x[i3] = (cc1 * t5 + ss1 * u4) as f32;
                        x[i7] = (ss1 * t5 - cc1 * u4) as f32;
                        x[i4] = (cc3 * u1 - ss3 * u2) as f32;
                        x[i8] = (ss3 * u1 + cc3 * u2) as f32;
                        i += step;
                    }
                    start = 2 * step - span;
                    step *= 4;
                    if start >= size - 1 { break; }
                }
            }
        }
    }
    if size > 1 {
        let (mut start, mut step) = (0, 4);
        loop {
            let mut i = start;
            while i < size {
                let (a, b) = (x[i] as f64, x[i + 1] as f64);
                x[i] = (b + a) as f32;
                x[i + 1] = (a - b) as f32;
                i += step;
            }
            start = 2 * step - 2;
            step *= 4;
            if start >= size - 1 { break; }
        }
    }
    let mut j = 0;
    for i in 0..size - 1 {
        if i < j { x.swap(i, j); }
        let mut k = half;
        while k <= j { j -= k; k /= 2; }
        j += k;
    }
    for v in &mut x[..size] { *v = (*v as f64 / size as f64) as f32; }
}
