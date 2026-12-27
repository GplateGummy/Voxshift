//! Beats: short pieces of soundboard sounds, called sub-sounds, that play in time.
//! They are saved in `beats.json` inside the project.
//!
//! A sub-sound is one of two kinds:
//! - Hit: plays once, like a kick. It can repeat on the 16 steps of a bar.
//! - Loop: plays round and round, and a pad bends its pitch and one more thing.

use crate::dsp::Buf;
use serde::{Deserialize, Serialize};
use std::path::Path;

pub const FILE: &str = "beats.json";
pub const STEPS: usize = 16;
pub const MOST_TRACKS: usize = 8;
/// How far the pad bends the pitch to each side, in semitones.
pub const BEND: f32 = 12.0;

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind { Hit, Loop }
/// What the pad changes from bottom to top. Left to right is always the pitch.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis { Tone, Volume, Wobble, Echo }
/// When something you tap starts.
#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Snap { Off, Quarter, Half, Beat, Bar }
impl Snap { pub fn steps(self) -> usize { match self { Snap::Off => 0, Snap::Quarter => 1, Snap::Half => 2, Snap::Beat => 4, Snap::Bar => 16 } } }

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sub {
    pub id: u32,
    pub name: String,
    pub kind: Kind,
    /// The audio file, inside the project folder.
    pub file: String,
    /// Seconds in that file. `end` 0 is the end of the file.
    pub start: f32,
    pub end: f32,
    pub volume: f32,
    /// Semitones.
    pub pitch: f32,
    pub reverse: bool,
    /// Off makes it silent. Its place in the beat goes on, so it comes back in time.
    pub enabled: bool,
    /// The bars a hit plays, one after the other: track A, B, C and so on.
    pub tracks: Vec<Track>,
    /// Files from 0.4.0 had only one track.
    #[serde(rename = "steps", skip_serializing)]
    pub old_steps: u16,
    /// Hits only repeat while this is on.
    pub repeat: bool,
    /// Where the point on the pad is, -1 to 1.
    pub x: f32,
    pub y: f32,
    pub axis: Axis,
    /// Only stops at whole notes.
    pub notes: bool,
    /// The loop starts over with every bar, so it stays in time.
    pub sync: bool,
}
impl Default for Sub {
    fn default() -> Self { Sub { id: 0, name: String::new(), kind: Kind::Hit, file: String::new(), start: 0.0, end: 0.0, volume: 1.0, pitch: 0.0, reverse: false, enabled: true, tracks: vec![Track::default()], old_steps: 0, repeat: true, x: 0.0, y: 0.0, axis: Axis::Tone, notes: true, sync: false } }
}
/// One bar of a hit.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Track {
    /// The steps on which the hit plays, lowest bit first.
    pub steps: u16,
    /// Tracks that are off are skipped.
    pub on: bool,
    /// How many bars in a row it plays before the next track.
    pub bars: u32,
}
impl Default for Track { fn default() -> Self { Track { steps: 0, on: true, bars: 1 } } }
/// Which track plays in a bar. It only depends on the bar that all sounds share,
/// so they can never drift apart. Nothing plays if every track is off.
pub fn track_at(l: &[Track], bar: u64) -> Option<usize> {
    let n = |t: &Track| if t.on { t.bars.max(1) as u64 } else { 0 };
    let all: u64 = l.iter().map(n).sum();
    if all == 0 { return None; }
    let mut at = bar % all;
    l.iter().position(|t| if at < n(t) { true } else { at -= n(t); false })
}

impl Sub {
    /// Has squares that make it repeat.
    pub fn has_steps(&self) -> bool { self.tracks.iter().any(|t| t.steps != 0) }
    /// The pitch the pad stands for, in semitones.
    pub fn bend(&self) -> f32 { let s = self.x.clamp(-1.0, 1.0) * BEND; if self.notes { s.round() } else { s } }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Beat {
    pub bpm: f32,
    pub volume: f32,
    /// Nobody else hears it.
    pub only_me: bool,
    pub snap: Snap,
    pub subs: Vec<Sub>,
}
impl Default for Beat { fn default() -> Self { Beat { bpm: 100.0, volume: 0.9, only_me: true, snap: Snap::Beat, subs: vec![] } } }

impl Beat {
    pub fn load(dir: &Path) -> Result<Beat, String> {
        let f = dir.join(FILE);
        if !f.is_file() { return Ok(Beat::default()); }
        let t = std::fs::read_to_string(&f).map_err(|e| format!("Can't read {FILE}: {e}"))?;
        let mut b: Beat = serde_json::from_str(t.trim_start_matches('\u{feff}')).map_err(|e| format!("{FILE} has a mistake: {e}"))?;
        b.bpm = b.bpm.clamp(40.0, 240.0);
        // Files are only ever read from inside the project.
        b.subs.retain(|s| !s.file.is_empty() && !Path::new(&s.file).is_absolute() && !s.file.split(['/', '\\']).any(|p| p == ".."));
        for s in &mut b.subs {
            s.tracks.truncate(MOST_TRACKS);
            if s.tracks.is_empty() { s.tracks.push(Track::default()); }
            if s.old_steps != 0 && !s.has_steps() { s.tracks[0].steps = s.old_steps; }
            s.old_steps = 0;
            for t in &mut s.tracks { t.bars = t.bars.clamp(1, 16); }
        }
        for i in 0..b.subs.len() { if b.subs[i].id == 0 || b.subs[..i].iter().any(|s| s.id == b.subs[i].id) { b.subs[i].id = b.next_id(); } }
        Ok(b)
    }
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let f = dir.join(FILE);
        let tmp = dir.join("beats.json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap() + "\n").and_then(|_| std::fs::rename(&tmp, &f)).map_err(|e| format!("Can't save {FILE}: {e}"))
    }
    pub fn next_id(&self) -> u32 { self.subs.iter().map(|s| s.id).max().unwrap_or(0) + 1 }
}

/// Ready-made rhythms for a hit: (name, steps).
pub const RHYTHMS: &[(&str, u16)] = &[
    ("Every beat", 0b0001_0001_0001_0001),
    ("Beats 1 and 3", 0b0000_0001_0000_0001),
    ("Beats 2 and 4", 0b0001_0000_0001_0000),
    ("Between the beats", 0b0100_0100_0100_0100),
    ("Twice a beat", 0b0101_0101_0101_0101),
    ("Four times a beat", 0xFFFF),
    ("Once a bar", 1),
];

/// Cuts a sub-sound out of its file. Hits are pitched here; loops while they play.
pub fn cut(b: &Buf, s: &Sub) -> Buf {
    use crate::dsp::{offline, SR};
    let len = b.len();
    let a = ((s.start.max(0.0) * SR) as usize).min(len);
    let z = if s.end <= 0.0 { len } else { ((s.end * SR) as usize).clamp(a, len) };
    let mut o = Buf { ch: b.ch.iter().map(|c| c[a..z].to_vec()).collect() };
    if o.is_empty() { return o; }
    if s.reverse { offline::reverse(&mut o); }
    if s.kind == Kind::Hit && s.pitch.abs() > 0.01 { offline::speed(&mut o, 2f32.powf(s.pitch / 12.0)); }
    let n = o.len();
    match s.kind {
        // A cut in the middle of a wave clicks, so both ends get a very short fade.
        Kind::Hit => { let (i, f) = (24.min(n / 4), 240.min(n / 4)); for c in &mut o.ch { for k in 0..i { c[k] *= k as f32 / i as f32; } for k in 0..f { c[n - 1 - k] *= k as f32 / f as f32; } } }
        // The end of a loop melts into its start.
        Kind::Loop => { let f = 960.min(n / 4); if f > 8 { for c in &mut o.ch { for k in 0..f { let t = k as f32 / f as f32; c[k] = c[k] * t.sqrt() + c[n - f + k] * (1.0 - t).sqrt(); } c.truncate(n - f); } } }
    }
    o
}

/// Finds where hits start, in seconds. `amount` 0 finds only the loudest, 1 nearly everything.
pub fn find_hits(b: &Buf, amount: f32) -> Vec<f32> {
    const HOP: usize = 240;
    let x = b.mono_copy();
    if x.len() < HOP * 8 { return vec![0.0]; }
    // Energy per 5 ms, with extra weight on the treble, where drums start.
    let mut last = 0.0;
    let e: Vec<f32> = x.chunks(HOP).map(|c| {
        let mut s = 0.0;
        for v in c { let d = v - last; last = *v; s += v * v * 0.25 + d * d * 4.0; }
        (s / c.len() as f32 + 1e-9).ln()
    }).collect();
    let top = e.iter().copied().fold(f32::MIN, f32::max);
    let rise: Vec<f32> = (0..e.len()).map(|i| { let p = (i.saturating_sub(4)..i).map(|k| e[k]).fold(f32::MAX, f32::min); if i == 0 { 0.0 } else { (e[i] - p).max(0.0) } }).collect();
    let need = 3.2 - 2.6 * amount.clamp(0.0, 1.0);
    let floor = top - 3.0 - 5.0 * amount.clamp(0.0, 1.0);
    let mut out: Vec<f32> = vec![];
    let mut wait = 0;
    for i in 0..e.len() {
        if wait > 0 { wait -= 1; continue; }
        // The strongest rise within the next 15 ms, and loud enough to matter.
        let peak = (i..(i + 5).min(e.len())).map(|k| e[k]).fold(f32::MIN, f32::max);
        if rise[i] >= need && peak > floor && (i..(i + 3).min(rise.len())).all(|k| rise[k] <= rise[i] * 1.6) {
            out.push((i.saturating_sub(1) * HOP) as f32 / crate::dsp::SR);
            wait = 11;
        }
    }
    let first = e.iter().position(|v| *v > floor).unwrap_or(0) * HOP;
    if out.first().is_none_or(|f| *f > first as f32 / crate::dsp::SR + 0.03) { out.insert(0, (first.saturating_sub(HOP)) as f32 / crate::dsp::SR); }
    out
}

/// The parts between cuts: (start, end).
pub fn parts(cuts: &[f32], len: f32) -> Vec<(f32, f32)> {
    let mut c: Vec<f32> = cuts.iter().copied().filter(|c| *c >= 0.0 && *c < len).collect();
    c.sort_by(f32::total_cmp);
    c.dedup_by(|a, b| (*a - *b).abs() < 0.01);
    (0..c.len()).map(|i| (c[i], c.get(i + 1).copied().unwrap_or(len))).filter(|p| p.1 - p.0 > 0.01).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dsp::SR;
    /// Decaying clicks and tones at known times.
    fn drums(at: &[f32]) -> Buf {
        let mut x = vec![0.0f32; (SR * 2.2) as usize];
        for (n, t) in at.iter().enumerate() {
            let a = (t * SR) as usize;
            for i in 0..12_000.min(x.len() - a) { let s = i as f32 / SR; x[a + i] += (-s * 14.0).exp() * ((s * 6.28 * if n % 2 == 0 { 70.0 } else { 210.0 }).sin() * 0.6 + if i < 300 { (i as f32 * 1.9).sin() * 0.3 } else { 0.0 }); }
        }
        Buf::mono(x)
    }
    #[test]
    fn hits_are_found_where_they_are() {
        let at = [0.1, 0.5, 0.75, 1.1, 1.6];
        let got = find_hits(&drums(&at), 0.5);
        assert_eq!(got.len(), at.len(), "{got:?}");
        for (a, g) in at.iter().zip(&got) { assert!((a - g).abs() < 0.02, "{a} {g}"); }
        assert_eq!(parts(&[0.5, 0.0, 0.5, 9.0], 2.0), [(0.0, 0.5), (0.5, 2.0)]);
        assert_eq!(find_hits(&Buf::silence(1, 100), 0.5), [0.0]);
        assert!(find_hits(&Buf::silence(1, 48_000), 1.0).len() <= 1);
    }
    #[test]
    fn tracks_take_turns() {
        let t = |on, bars| Track { steps: 1, on, bars };
        let order = |l: &[Track]| (0..8).map(|b| track_at(l, b).map_or('-', |i| (b'A' + i as u8) as char)).collect::<String>();
        assert_eq!(order(&[t(true, 1)]), "AAAAAAAA");
        assert_eq!(order(&[t(true, 1), t(true, 1)]), "ABABABAB");
        assert_eq!(order(&[t(true, 2), t(true, 1)]), "AABAABAA");
        assert_eq!(order(&[t(true, 2), t(true, 1), t(true, 1)]), "AABCAABC");
        assert_eq!(order(&[t(true, 2), t(false, 1), t(true, 1)]), "AACAACAA");
        assert_eq!(order(&[t(false, 2), t(false, 1)]), "--------");
        // A beat from 0.4.0.
        let d = std::env::temp_dir().join("vox-beats-old");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join(FILE), r#"{"subs":[{"id":1,"file":"audio/x.wav","steps":17,"repeat":true}]}"#).unwrap();
        let b = Beat::load(&d).unwrap();
        assert_eq!(b.subs[0].tracks, [Track { steps: 17, on: true, bars: 1 }]);
        assert!(b.subs[0].enabled);
        b.save(&d).unwrap();
        assert_eq!(Beat::load(&d).unwrap(), b);
    }
    #[test]
    fn pieces_are_cut_and_saved() {
        let b = drums(&[0.0]);
        let s = Sub { id: 1, name: "Kick ".into(), file: "audio/x.wav".into(), start: 0.5, end: 1.0, ..Default::default() };
        assert_eq!(cut(&b, &s).len(), 24_000);
        assert!((cut(&b, &Sub { pitch: 12.0, ..s.clone() }).len() as i32 - 12_000).abs() < 4);
        assert!(cut(&b, &Sub { start: 99.0, ..s.clone() }).is_empty());
        let d = std::env::temp_dir().join("vox-beats");
        std::fs::create_dir_all(&d).unwrap();
        let _ = std::fs::remove_file(d.join(FILE));
        assert_eq!(Beat::load(&d).unwrap(), Beat::default());
        let mut t = Beat { subs: vec![s.clone(), s.clone(), Sub { file: "../../secret.wav".into(), ..s.clone() }], ..Default::default() };
        t.save(&d).unwrap();
        let l = Beat::load(&d).unwrap();
        assert_eq!(l.subs.iter().map(|s| s.id).collect::<Vec<_>>(), [1, 2]);
        t.bpm = 128.0; t.subs.pop(); t.subs[1].id = 2;
        t.save(&d).unwrap();
        assert_eq!(Beat::load(&d).unwrap(), t);
    }
}
