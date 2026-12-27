//! Every setting that a speech engine itself has. The app shows them next to the
//! text box. What Voxshift adds afterwards is in `speech_fx`.

use std::collections::BTreeMap;

pub type Values = BTreeMap<String, f32>;

#[derive(Clone, Debug, PartialEq)]
pub enum Ctl { Slide { min: f32, max: f32, step: f32, unit: &'static str }, Switch, Pick(Vec<(i32, String)>) }
#[derive(Clone, Debug, PartialEq)]
pub struct Setting { pub id: &'static str, pub name: &'static str, pub help: &'static str, pub home: f32, pub ctl: Ctl }

fn slide(id: &'static str, name: &'static str, (min, max): (f32, f32), home: f32, step: f32, unit: &'static str, help: &'static str) -> Setting { Setting { id, name, help, home, ctl: Ctl::Slide { min, max, step, unit } } }
fn switch(id: &'static str, name: &'static str, on: bool, help: &'static str) -> Setting { Setting { id, name, help, home: on as u8 as f32, ctl: Ctl::Switch } }
fn pick(id: &'static str, name: &'static str, l: Vec<(i32, String)>, help: &'static str) -> Setting { Setting { id, name, help, home: l.first().map_or(0, |x| x.0) as f32, ctl: Ctl::Pick(l) } }

/// The settings of a voice, by the id that is saved for it.
pub fn of(speaker: &str) -> Vec<Setting> {
    if let Some(id) = speaker.strip_prefix("piper:") {
        let people = super::piper::VoiceCfg::load(&crate::piper_store::path_of(id)).map(|c| c.speakers()).unwrap_or_default();
        let mut l = vec![];
        if people.len() > 1 { l.push(pick("person", "Person", people, "This voice holds several people")); }
        l.extend([
            slide("speed", "Talking speed", (0.3, 3.0), 1.0, 0.05, "x", "How fast Piper talks"),
            slide("lively", "Lively", (0.0, 2.0), 1.0, 0.05, "", "How much the melody changes. 0 is flat"),
            slide("rhythm", "Rhythm", (0.0, 2.0), 1.0, 0.05, "", "How much the length of sounds varies"),
            slide("pause", "Pause", (0.0, 3.0), 0.2, 0.05, "s", "Silence after each sentence"),
            slide("take", "Take", (0.0, 50.0), 0.0, 1.0, "", "0 sounds a little different every time. Any other number always sounds the same"),
        ]);
        return l;
    }
    if let Some(n) = speaker.strip_prefix("sapi:") {
        let Some(v) = crate::sapi_store::installed().into_iter().find(|v| v.name == n) else { return vec![] };
        let r = |(a, b): (i32, i32)| (a as f32, b as f32);
        return vec![
            slide("speed", "Talking speed", r(v.speeds()), v.speed as f32, 1.0, "", "Words a minute"),
            slide("pitch", "Voice pitch", r(v.pitches()), v.pitch as f32, 1.0, "Hz", "How high the voice is"),
            slide("volume", "Voice volume", (0.0, 100.0), 100.0, 1.0, "%", "How loud the voice speaks"),
            pick("style", "Style", ["Its own", "Whisper", "One note"].iter().enumerate().map(|(i, n)| (i as i32, n.to_string())).collect(), "How the voice starts. Tags in the text can change it"),
            switch("careful", "Speak carefully", true, "Off runs words together, like fast everyday speech"),
            switch("address", "As an address", false, "Reads numbers like in an address, for example 90210 as a ZIP code"),
            switch("tags", "Use tags", true, "Tags such as \\Pau=500\\ change the voice inside the text. Off reads them out"),
        ];
    }
    if speaker.starts_with("win:") {
        return vec![
            slide("speed", "Talking speed", (0.5, 6.0), 1.0, 0.05, "x", "How fast the voice talks"),
            slide("pitch", "Voice pitch", (0.0, 2.0), 1.0, 0.05, "", "1 is normal. Some Windows voices ignore this"),
            slide("volume", "Voice volume", (0.0, 100.0), 100.0, 1.0, "%", "How loud the voice speaks"),
            switch("short_end", "Short ending", false, "Less silence after the last word"),
            switch("short_pauses", "Short pauses", false, "Less silence at commas and full stops"),
        ];
    }
    let b = super::vox(speaker);
    vec![
        slide("speed", "Talking speed", (0.4, 3.0), 1.0, 0.05, "x", "How fast the voice talks"),
        slide("pitch", "Voice pitch", (50.0, 450.0), b.pitch, 1.0, "Hz", "How high the voice is"),
        slide("size", "Mouth size", (0.7, 1.6), 2.3 - b.size, 0.01, "", "Left is a child, right is a giant"),
        slide("melody", "Melody", (0.0, 3.0), b.melody, 0.05, "", "How much the pitch moves. 0 is a robot"),
        slide("pause", "Pauses", (0.0, 4.0), 1.0, 0.1, "x", "Silence at commas and full stops"),
        slide("air", "Air", (0.0, 1.0), 0.0, 0.05, "", "How much breath is in the voice"),
        slide("rough", "Rough", (0.0, 10.0), 1.0, 0.1, "", "How unsteady the vocal cords are"),
        slide("sharp", "Sharp S", (0.0, 3.0), 1.0, 0.1, "", "How loud S, T and K are"),
    ]
}

pub fn get(v: &Values, id: &str, home: f32) -> f32 { v.get(id).copied().filter(|x| x.is_finite()).unwrap_or(home) }
pub fn on(v: &Values, id: &str, home: bool) -> bool { get(v, id, home as u8 as f32) > 0.5 }

impl Setting {
    pub fn decimals(&self) -> usize { match self.ctl { Ctl::Slide { step, .. } => if step >= 1.0 { 0 } else if step >= 0.1 { 1 } else { 2 }, _ => 0 } }
}
/// What was changed, for the list of messages: "Talking speed 200, Whisper".
pub fn about(speaker: &str, v: &Values) -> Vec<String> {
    if v.is_empty() { return vec![]; }
    of(speaker).iter().filter_map(|s| {
        let x = *v.get(s.id)?;
        if (x - s.home).abs() < 1e-3 { return None; }
        Some(match &s.ctl {
            Ctl::Slide { unit, .. } => { let n = format!("{x:.*}", s.decimals()); format!("{} {n}{}{unit}", s.name, if unit.len() > 1 { " " } else { "" }) }
            Ctl::Switch => format!("{} {}", s.name, if x > 0.5 { "on" } else { "off" }),
            Ctl::Pick(l) => l.iter().find(|p| p.0 == x as i32)?.1.clone(),
        })
    }).collect()
}
