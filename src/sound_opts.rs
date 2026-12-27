//! Per-sound settings. They are saved as tags in the comment above each sound,
//! like `@loop yes`, so they stay with the project.

use crate::script::meta::{Key, Tags};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Again { Default, Restart, Overlap, Stop, Pause }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Output { Everyone, OnlyMe, OnlyOthers }
#[derive(Clone, Debug, PartialEq)]
pub enum Voices { None, Mix, List(Vec<Key>) }

#[derive(Clone, Debug, PartialEq)]
pub struct SoundOpts {
    pub volume: f32,
    pub pan: f32,
    /// Faster or slower without changing pitch.
    pub speed: f32,
    pub pitch: f32,
    /// Seconds. `end` 0 means the end of the file.
    pub start: f32,
    pub end: f32,
    pub fade_in: f32,
    pub fade_out: f32,
    pub reverse: bool,
    pub looped: bool,
    /// 0 = until stopped.
    pub loops: u32,
    pub gap: f32,
    pub again: Again,
    /// Only plays while the hotkey is held down.
    pub hold: bool,
    pub output: Output,
    /// Stops all other sounds when it starts.
    pub solo: bool,
    pub mute_mic: bool,
    /// 0..1, how much your voice gets quieter meanwhile.
    pub duck: f32,
    pub voices: Voices,
}
impl Default for SoundOpts {
    fn default() -> Self {
        SoundOpts { volume: 1.0, pan: 0.0, speed: 1.0, pitch: 0.0, start: 0.0, end: 0.0, fade_in: 0.0, fade_out: 0.0, reverse: false, looped: false, loops: 0, gap: 0.0, again: Again::Default, hold: false, output: Output::Everyone, solo: false, mute_mic: false, duck: 0.0, voices: Voices::None }
    }
}

fn num(t: &Tags, k: &str) -> Option<f32> {
    let s = t.get(k)?.to_ascii_lowercase();
    let s = s.trim().trim_end_matches("sec").trim_end_matches(['s', 'x']).trim();
    let (s, d) = s.strip_suffix('%').map_or((s, 1.0), |s| (s.trim(), 100.0));
    s.parse::<f32>().ok().filter(|v| v.is_finite()).map(|v| v / d)
}
fn yes(t: &Tags, k: &str) -> bool { t.get(k).is_some_and(|v| !matches!(v.to_ascii_lowercase().as_str(), "no" | "false" | "off" | "0")) }
/// Reads `8, 25, "Name"`.
pub fn read_keys(s: &str) -> Vec<Key> {
    s.split(',').map(|x| x.trim().trim_matches('"')).filter(|x| !x.is_empty()).map(|x| x.parse().map(Key::Num).unwrap_or_else(|_| Key::Str(x.into()))).collect()
}
pub fn write_keys(k: &[Key]) -> String { k.iter().map(|k| match k { Key::Num(n) => n.to_string(), Key::Str(s) => format!("\"{s}\"") }).collect::<Vec<_>>().join(", ") }

impl SoundOpts {
    /// What decides which part of the file is played.
    pub fn cut(&self) -> (f32, f32, bool) { (self.start, self.end, self.reverse) }
    pub fn read(t: &Tags) -> SoundOpts {
        let d = SoundOpts::default();
        SoundOpts {
            volume: num(t, "volume").map_or(1.0, |v| if v > 4.0 { v / 100.0 } else { v }).clamp(0.0, 2.0),
            pan: num(t, "pan").unwrap_or(0.0).clamp(-1.0, 1.0),
            speed: num(t, "speed").unwrap_or(1.0).clamp(0.25, 4.0),
            pitch: num(t, "pitch").unwrap_or(0.0).clamp(-24.0, 24.0),
            start: num(t, "start").unwrap_or(0.0).max(0.0),
            end: num(t, "end").unwrap_or(0.0).max(0.0),
            fade_in: num(t, "fadein").unwrap_or(0.0).clamp(0.0, 30.0),
            fade_out: num(t, "fadeout").unwrap_or(0.0).clamp(0.0, 30.0),
            reverse: yes(t, "reverse"),
            looped: yes(t, "loop"),
            loops: num(t, "loops").unwrap_or(0.0).clamp(0.0, 9999.0) as u32,
            gap: num(t, "gap").unwrap_or(0.0).clamp(0.0, 600.0),
            again: match t.get("again").unwrap_or("").to_ascii_lowercase().as_str() { "restart" => Again::Restart, "overlap" => Again::Overlap, "stop" => Again::Stop, "pause" => Again::Pause, _ => d.again },
            hold: yes(t, "hold"),
            output: match t.get("output").unwrap_or("").to_ascii_lowercase().as_str() { "me" => Output::OnlyMe, "others" => Output::OnlyOthers, _ => d.output },
            solo: yes(t, "solo"),
            mute_mic: yes(t, "mutemic"),
            duck: num(t, "duck").unwrap_or(0.0).clamp(0.0, 1.0),
            voices: match t.get("voices") { None => Voices::None, Some(v) if v.eq_ignore_ascii_case("mix") => Voices::Mix, Some(v) => { let k = read_keys(v); if k.is_empty() { Voices::None } else { Voices::List(k) } } },
        }
    }
    /// Only writes what differs from normal, so files stay short.
    pub fn write(&self, t: &mut Tags) {
        let d = SoundOpts::default();
        let n = |v: f32| { let s = format!("{v:.3}"); s.trim_end_matches('0').trim_end_matches('.').to_string() };
        let mut put = |k: &str, on: bool, v: String| t.set(k, if on { &v } else { "" });
        let b = |x: bool| if x { "yes" } else { "" }.to_string();
        put("volume", (self.volume - 1.0).abs() > 0.004, format!("{:.0}%", self.volume * 100.0));
        put("pan", self.pan.abs() > 0.004, n(self.pan));
        put("speed", (self.speed - 1.0).abs() > 0.004, n(self.speed));
        put("pitch", self.pitch.abs() > 0.004, n(self.pitch));
        put("start", self.start > 0.001, n(self.start));
        put("end", self.end > 0.001, n(self.end));
        put("fadein", self.fade_in > 0.001, n(self.fade_in));
        put("fadeout", self.fade_out > 0.001, n(self.fade_out));
        put("reverse", self.reverse, b(true));
        put("loop", self.looped, b(true));
        put("loops", self.loops > 0, self.loops.to_string());
        put("gap", self.gap > 0.001, n(self.gap));
        put("again", self.again != d.again, match self.again { Again::Restart => "restart", Again::Overlap => "overlap", Again::Stop => "stop", Again::Pause => "pause", Again::Default => "" }.into());
        put("hold", self.hold, b(true));
        put("output", self.output != d.output, if self.output == Output::OnlyMe { "me" } else { "others" }.into());
        put("solo", self.solo, b(true));
        put("mutemic", self.mute_mic, b(true));
        put("duck", self.duck > 0.004, format!("{:.0}%", self.duck * 100.0));
        put("voices", self.voices != Voices::None, match &self.voices { Voices::Mix => "mix".into(), Voices::List(k) => write_keys(k), Voices::None => String::new() });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_round_trip() {
        let mut t = Tags::default();
        t.set("name", "X");
        SoundOpts::default().write(&mut t);
        assert_eq!(t.0.len(), 1, "normal settings add nothing");
        let o = SoundOpts { volume: 0.8, pan: -0.5, speed: 1.25, pitch: -3.0, start: 0.5, end: 2.75, fade_in: 0.1, fade_out: 1.5, reverse: true, looped: true, loops: 3, gap: 0.25, again: Again::Pause, hold: true, output: Output::OnlyOthers, solo: true, mute_mic: true, duck: 0.6, voices: Voices::List(vec![Key::Num(8), Key::Str("Mine".into())]) };
        o.write(&mut t);
        assert_eq!(SoundOpts::read(&t), o);
        let mut t = Tags::default();
        for (k, v) in [("volume", "80"), ("speed", "2x"), ("start", "1.5s"), ("loop", "no"), ("voices", "mix"), ("pan", "banana")] { t.set(k, v); }
        let r = SoundOpts::read(&t);
        assert_eq!((r.volume, r.speed, r.start, r.looped, r.voices, r.pan), (0.8, 2.0, 1.5, false, Voices::Mix, 0.0));
    }
}
