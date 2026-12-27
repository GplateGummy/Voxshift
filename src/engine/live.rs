//! What a sound on the board goes through while it plays: speed and pitch.
//! Nothing is worked out beforehand, so the sliders are heard at once and long
//! songs start right away.

use crate::dsp::{self, registry, Buf, Fx, Line, SR};
use crate::sound_opts::SoundOpts;
use std::f32::consts::PI;
use std::sync::Arc;

const HOP: usize = 1024;
const SEEK: isize = 480;
/// Old and new sound overlap this long after a cut was moved.
const FADE: usize = 480;

/// Reads a sound at any speed. The pitch stays.
pub struct Reader {
    audio: Arc<Buf>,
    /// Next sample of the file. Always moves on by exactly the wanted speed.
    pos: f64,
    round: u32,
    gap: usize,
    done: bool,
    /// The end of the last piece, which overlaps with the next one.
    tail: Option<[Vec<f32>; 2]>,
    last: isize,
    /// Ready samples and where reading goes on in them.
    q: [Vec<f32>; 2],
    at: usize,
    old: Option<(Buf, usize)>,
}
impl Reader {
    pub fn new(audio: Arc<Buf>) -> Reader {
        Reader { audio, pos: 0.0, round: 0, gap: 0, done: false, tail: None, last: 0, q: [vec![], vec![]], at: 0, old: None }
    }
    fn len(&self) -> usize { self.audio.len() }
    fn waiting(&self) -> usize { self.q[0].len().saturating_sub(self.at) }
    /// Everything was read.
    pub fn over(&self) -> bool { self.done && self.waiting() == 0 }
    /// How far it is, from 0 to 1.
    pub fn progress(&self, o: &SoundOpts) -> f32 {
        let n = self.len().max(1) as f64;
        if self.gap > 0 { return 1.0; }
        let p = if self.done { n } else { self.pos } - self.waiting() as f64 * o.speed as f64;
        ((if p < 0.0 && self.round > 0 { p + n } else { p }).max(0.0) / n).min(1.0) as f32
    }
    /// Goes on with other audio at another place, without a click.
    pub fn swap(&mut self, audio: Arc<Buf>, progress: f32, o: &SoundOpts) {
        if self.over() { return; }
        let old = self.read(FADE, o);
        let new = Reader::new(audio.clone());
        *self = Reader { round: self.round, pos: (progress.clamp(0.0, 1.0) as f64 * audio.len() as f64).min(audio.len().saturating_sub(1) as f64), old: Some((old, 0)), ..new };
    }

    fn last_round(&self, o: &SoundOpts) -> bool { !o.looped || (o.loops > 0 && self.round + 1 >= o.loops) }
    /// The start and end fades, by the time you hear.
    fn fade(&self, p: f64, o: &SoundOpts) -> f32 {
        let k = 1.0 / (o.speed * SR);
        let mut g = 1.0;
        if o.fade_in > 0.0 && self.round == 0 { g *= (p as f32 * k / o.fade_in).min(1.0); }
        if o.fade_out > 0.0 && self.last_round(o) { g *= ((self.len() as f64 - p).max(0.0) as f32 * k / o.fade_out).min(1.0); }
        g
    }
    fn end_round(&mut self, o: &SoundOpts) {
        if self.last_round(o) { self.done = true; return; }
        self.round += 1;
        self.pos = 0.0;
        self.tail = None;
        self.gap = (o.gap * SR) as usize;
    }
    fn sample(&self, c: usize, i: isize) -> f32 { if i < 0 { 0.0 } else { self.audio.side(c).get(i as usize).copied().unwrap_or(0.0) } }
    fn mid(&self, i: isize) -> f32 { if self.audio.channels() < 2 { self.sample(0, i) } else { (self.sample(0, i) + self.sample(1, i)) * 0.5 } }

    /// Adds some more samples to the queue.
    fn fill(&mut self, o: &SoundOpts) {
        if self.gap > 0 {
            let n = self.gap.min(HOP);
            for q in &mut self.q { q.resize(q.len() + n, 0.0); }
            self.gap -= n;
            return;
        }
        let len = self.len();
        if self.pos >= len as f64 { return self.end_round(o); }
        let ch = self.audio.channels();
        if self.tail.is_none() && (o.speed - 1.0).abs() < 1e-3 {
            let p = self.pos as usize;
            let n = (len - p).min(HOP / 2);
            for i in p..p + n {
                let g = self.fade(i as f64, o);
                for c in 0..2 { let v = self.sample(c.min(ch - 1), i as isize) * g; self.q[c].push(v); }
            }
            self.pos = (p + n) as f64;
            if p + n >= len { self.end_round(o); }
            return;
        }
        // Lay overlapping pieces behind each other. Each one is taken from where it
        // continues the last one best, close to where the clock says.
        let ideal = self.pos as isize;
        let mut best = ideal;
        if self.tail.is_some() {
            let want = self.last + HOP as isize;
            let score = |s: isize, by: usize| { let (mut d, mut e) = (0.0f32, 1e-9f32); for i in (0..HOP as isize).step_by(by) { let a = self.mid(s + i); d += a * self.mid(want + i); e += a * a; } d / e.sqrt() };
            let look = |mid: isize, side: isize, by: usize, st: usize| {
                let (mut top, mut best) = (score(mid, st) + 1e-6, mid);
                for s in (mid - side..=mid + side).step_by(by) { let v = score(s, st); if v > top { top = v; best = s; } }
                best
            };
            best = look(look(ideal, SEEK, 8, 8), 8, 1, 4);
        }
        let speed = o.speed as f64;
        let n = (((len as f64 - self.pos) / speed).ceil() as usize).clamp(1, HOP);
        let old = self.tail.take();
        let mut tail = [vec![0.0; HOP], vec![0.0; HOP]];
        for i in 0..HOP {
            let up = 0.5 - 0.5 * (PI * i as f32 / HOP as f32).cos();
            let g = self.fade(self.pos + i as f64 * speed, o);
            for c in 0..2 {
                let k = c.min(ch - 1);
                let x = self.sample(k, best + i as isize);
                let v = match &old { Some(t) => t[c][i] + x * up, None => x };
                if i < n { self.q[c].push(v * g); }
                tail[c][i] = self.sample(k, best + (HOP + i) as isize) * (1.0 - up);
            }
        }
        self.last = best;
        self.pos += HOP as f64 * speed;
        self.tail = Some(tail);
        if self.pos >= len as f64 { self.end_round(o); }
    }

    /// The next `n` samples.
    pub fn read(&mut self, n: usize, o: &SoundOpts) -> Buf {
        while !self.done && self.waiting() < n { self.fill(o); }
        let mut b = Buf::silence(self.audio.channels().max(1), n);
        for (c, o) in b.ch.iter_mut().enumerate() { let q = &self.q[c][self.at..]; let k = q.len().min(n); o[..k].copy_from_slice(&q[..k]); }
        self.at = (self.at + n).min(self.q[0].len());
        for q in &mut self.q { q.drain(..self.at); }
        self.at = 0;
        if let Some((old, k)) = &mut self.old {
            for i in 0..n.min(FADE - *k) {
                let t = (*k + i) as f32 / FADE as f32;
                for (c, o) in b.ch.iter_mut().enumerate() { o[i] = o[i] * t + old.side(c)[*k + i] * (1.0 - t); }
            }
            *k += n;
            if *k >= FADE { self.old = None; }
        }
        b
    }
}

/// Moves the pitch while a sound plays.
pub struct Pitch { fx: Box<dyn Fx>, semis: f32, /// How much of it is heard. Moves slowly, so nothing clicks.
    now: f32, late: [Line; 2] }
fn moved(o: &SoundOpts) -> bool { o.pitch.abs() > 0.004 }
impl Pitch {
    pub fn new(o: &SoundOpts) -> Pitch {
        let fx = (registry::find("Pitch").unwrap().make)();
        let n = fx.latency() + 1;
        Pitch { fx, semis: o.pitch, now: if moved(o) { 1.0 } else { 0.0 }, late: [Line::new(n), Line::new(n)] }
    }
    pub fn run(&mut self, b: &mut Buf, o: &SoundOpts) {
        let want = if moved(o) { 1.0 } else { 0.0 };
        if want == 0.0 && self.now == 0.0 { return; }
        if want == 1.0 { self.semis = o.pitch; }
        let dry = b.clone();
        self.fx.run(b, &[self.semis, 0.0]);
        b.sanitize();
        let lat = self.fx.latency();
        // About 40 ms from nothing to full.
        let step = 1.0 / (0.04 * SR);
        let mut a = self.now;
        for i in 0..b.len() {
            a = if a < want { (a + step).min(want) } else { (a - step).max(want) };
            for (c, o) in b.ch.iter_mut().enumerate() {
                // Both have to arrive at the same time.
                self.late[c].push(dry.ch[c][i]);
                o[i] = dsp::mix(self.late[c].at(if want == 0.0 { ((lat as f32) * a) as usize } else { lat }), o[i], a);
            }
        }
        self.now = a;
    }
    /// Samples that still come after the file is over.
    pub fn tail(&self) -> usize { if self.now > 0.0 { self.fx.latency() } else { 0 } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::analysis::detect_pitch;
    fn tone(hz: f32, sec: f32) -> Arc<Buf> { Arc::new(Buf::mono((0..(sec * SR) as usize).map(|i| (i as f32 * hz * std::f32::consts::TAU / SR).sin() * 0.5).collect())) }
    fn o(speed: f32) -> SoundOpts { SoundOpts { speed, ..Default::default() } }
    fn all(r: &mut Reader, o: &SoundOpts) -> Vec<f32> { let mut v = vec![]; while !r.over() { v.extend(&r.read(480, o).ch[0]); assert!(v.len() < 3_000_000); } v }
    fn jump(v: &[f32]) -> f32 { v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max) }

    #[test]
    fn normal_speed_is_the_file_itself() {
        let t = tone(300.0, 0.5);
        assert_eq!(all(&mut Reader::new(t.clone()), &o(1.0))[..t.len()], t.ch[0][..]);
    }
    #[test]
    fn speed_does_what_it_says() {
        let t = tone(300.0, 2.0);
        for s in [0.25, 0.5, 0.8, 1.5, 2.0, 4.0] {
            let v = all(&mut Reader::new(t.clone()), &o(s));
            let sec = v.iter().rposition(|x| x.abs() > 0.01).unwrap() as f32 / SR;
            assert!((sec - 2.0 / s).abs() < 0.03, "{s}: {sec} s");
            let hz = detect_pitch(&v[4800..24_000.min(v.len() - 2000)]).unwrap();
            assert!((hz / 300.0 - 1.0).abs() < 0.01, "{s}: {hz} Hz");
            assert!(jump(&v[..v.len() - 1000]) < 0.5 * 300.0 * 6.3 / SR * 1.3, "{s} clicks: {}", jump(&v));
        }
    }
    #[test]
    fn speed_can_be_moved_while_it_plays() {
        let mut r = Reader::new(tone(300.0, 4.0));
        let mut v = vec![];
        for s in [1.0, 2.0, 0.5, 1.0] {
            let before = r.progress(&o(s));
            for _ in 0..50 { v.extend(&r.read(480, &o(s)).ch[0]); }
            // Half a second later it has moved on by just that much.
            let went = (r.progress(&o(s)) - before) * 4.0;
            assert!((went - 0.5 * s).abs() < 0.04, "{s}: {went}");
        }
        assert!(jump(&v) < 0.035, "{}", jump(&v));
    }
    #[test]
    fn loops_gaps_fades_and_cuts() {
        let t = tone(300.0, 0.5);
        let l = SoundOpts { looped: true, loops: 3, gap: 0.25, speed: 2.0, ..Default::default() };
        let v = all(&mut Reader::new(t.clone()), &l);
        assert!((v.iter().rposition(|x| x.abs() > 0.01).unwrap() as f32 / SR - 1.25).abs() < 0.02);
        let loud = |a: f32, b: f32| v[(a * SR) as usize..(b * SR) as usize].iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(loud(0.02, 0.24) > 0.4 && loud(0.26, 0.49) == 0.0 && loud(0.52, 0.74) > 0.4);
        // Fades are as long as they say, at any speed.
        let v = all(&mut Reader::new(tone(300.0, 2.0)), &SoundOpts { speed: 2.0, fade_in: 0.5, fade_out: 0.5, ..Default::default() });
        let at = |s: f32| v[(s * SR) as usize..(s * SR) as usize + 400].iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!((at(0.25) - 0.25).abs() < 0.03 && (at(0.75) - 0.25).abs() < 0.03 && at(0.5) > 0.47, "{} {} {}", at(0.25), at(0.5), at(0.75));
        // Another cut takes over without a click.
        let mut r = Reader::new(tone(300.0, 2.0));
        let mut v = r.read(20_000, &o(1.0)).ch.remove(0);
        r.swap(tone(300.0, 1.0), 0.7, &o(1.0));
        v.extend(&r.read(9600, &o(1.0)).ch[0]);
        assert!(jump(&v) < 0.045, "{}", jump(&v));
        assert!((r.progress(&o(1.0)) - 0.9).abs() < 0.01);
    }
    #[test]
    fn pitch_can_be_moved_while_it_plays() {
        let t = tone(200.0, 4.0);
        let mut c = Pitch::new(&o(1.0));
        let (mut v, mut k) = (vec![], 0);
        for semis in [0.0, 12.0, -12.0, 0.0] {
            let s = SoundOpts { pitch: semis, ..Default::default() };
            for _ in 0..90 { let mut b = Buf::mono(t.ch[0][k * 480..(k + 1) * 480].to_vec()); c.run(&mut b, &s); v.extend(&b.ch[0]); k += 1; }
            let hz = detect_pitch(&v[v.len() - 20_000..]).unwrap();
            assert!((hz / (200.0 * dsp::semis(semis)) - 1.0).abs() < 0.02, "{semis}: {hz}");
        }
        assert!(jump(&v) < 0.06, "{}", jump(&v));
        assert_eq!(&v[v.len() - 480..], &t.ch[0][(k - 1) * 480..k * 480], "without pitch it is the plain sound again");
    }
}
