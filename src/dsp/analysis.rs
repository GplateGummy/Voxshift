use super::*;

/// Finds the pitch of a voice, using autocorrelation on a 12 kHz copy.
pub struct PitchTracker {
    lp: super::filters::Biquad,
    dec: usize,
    ring: Vec<f32>,
    since: usize,
    pub hz: f32,
    pub sure: f32,
}
const DSR: f32 = SR / 4.0;
const WIN: usize = 420;
const MAXLAG: usize = 172;
impl PitchTracker {
    pub fn new() -> Self {
        let mut lp = super::filters::Biquad::default();
        lp.set(super::filters::Kind::LowPass, 1800.0, 0.6, 0.0);
        PitchTracker { lp, dec: 0, ring: vec![0.0; WIN + MAXLAG], since: 0, hz: 0.0, sure: 0.0 }
    }
    pub fn push(&mut self, xs: &[f32]) {
        for &x in xs {
            let y = self.lp.run(x);
            self.dec += 1;
            if self.dec == 4 {
                self.dec = 0;
                self.ring.rotate_left(1);
                *self.ring.last_mut().unwrap() = y;
                self.since += 1;
                if self.since >= 96 {
                    self.since = 0;
                    self.detect();
                }
            }
        }
    }
    fn detect(&mut self) {
        let r = &self.ring;
        let e0: f32 = r[MAXLAG..].iter().map(|x| x * x).sum();
        if e0 / (WIN as f32) < 1e-6 {
            self.sure = 0.0;
            return;
        }
        let mut c = [0.0f32; MAXLAG + 1];
        for lag in 12..=MAXLAG {
            let (a, b) = (&r[MAXLAG..], &r[MAXLAG - lag..MAXLAG - lag + WIN]);
            let (mut s, mut e) = (0.0, 0.0);
            for (x, y) in a.iter().zip(b) {
                s += x * y;
                e += y * y;
            }
            c[lag] = s / (e0 * e).sqrt().max(1e-9);
        }
        let best = c[12..].iter().cloned().fold(0.0f32, f32::max);
        self.sure = best;
        if best < 0.55 {
            return;
        }
        // Take the first strong peak, so we don't land an octave too low.
        let mut lag = 0;
        for l in 13..MAXLAG {
            if c[l] > best * 0.88 && c[l] >= c[l - 1] && c[l] >= c[l + 1] {
                lag = l;
                break;
            }
        }
        if lag == 0 {
            return;
        }
        let (a, b, d) = (c[lag - 1], c[lag], c[lag + 1]);
        let off = 0.5 * (a - d) / (a - 2.0 * b + d).min(-1e-6);
        self.hz = DSR / (lag as f32 + off.clamp(-0.5, 0.5));
    }
    /// The pitch in Hz, or `None` for silence and unvoiced sounds.
    pub fn get(&self) -> Option<f32> {
        (self.sure > 0.6 && self.hz > 0.0).then_some(self.hz)
    }
}

/// One-off pitch reading for a whole buffer.
pub fn detect_pitch(x: &[f32]) -> Option<f32> {
    let mut t = PitchTracker::new();
    let mut found = vec![];
    for c in x.chunks(384) {
        t.push(c);
        if let Some(h) = t.get() { found.push(h); }
    }
    if found.is_empty() { return None; }
    found.sort_by(|a, b| a.total_cmp(b));
    Some(found[found.len() / 2])
}

/// Loudness of `bands` slices of the spectrum, low to high, evenly spaced to the ear.
pub fn spectrum(x: &[f32], bands: usize) -> Vec<f32> {
    let n = 2048;
    let mut planner = realfft::RealFftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    let mut t = vec![0.0; n];
    let from = x.len().saturating_sub(n);
    for (i, v) in x[from..].iter().enumerate() {
        t[i] = v * (0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / n as f32).cos());
    }
    let mut s = fft.make_output_vec();
    let _ = fft.process(&mut t, &mut s);
    let edge = |i: usize| 40.0 * (16_000.0f32 / 40.0).powf(i as f32 / bands as f32) / SR * n as f32;
    (0..bands)
        .map(|b| {
            let (a, z) = (edge(b), edge(b + 1));
            let (a, z) = (a as usize, (z.ceil() as usize).max(a as usize + 1).min(s.len()));
            let e: f32 = s[a.min(z - 1)..z].iter().map(|c| c.norm_sqr()).fold(0.0, f32::max);
            e.sqrt() * 4.0 / n as f32
        })
        .collect()
}
