//! App settings, saved as JSON in the user's settings folder.

use crate::script::meta::Key;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Which device to use.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Pick {
    /// Let Voxshift choose.
    Auto,
    Off,
    Named(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Replay { Restart, Overlap, Stop }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ThemeName { Dark, Black, Aqua, Grape, Forest, Cocoa, Light }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Side { Left, Right }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Fill { Full, Soft, Outline }
/// How stop or confirm buttons look.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ButtonLook { pub color: [u8; 3], pub fill: Fill }
impl ButtonLook {
    pub const STOP: ButtonLook = ButtonLook { color: [0xE5, 0x3E, 0x3E], fill: Fill::Full };
    pub const CONFIRM: ButtonLook = ButtonLook { color: [0x3D, 0xBE, 0x6C], fill: Fill::Full };
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub project: Option<PathBuf>,
    pub recent: Vec<PathBuf>,

    pub mic: Pick,
    pub headphones: Pick,
    pub virtual_mic: Pick,
    /// Samples per block: 256, 480 or 960.
    pub block: usize,
    /// Pitch effect window: 1024, 1536 or 2048.
    pub pitch_window: usize,

    pub mic_on: bool,
    pub mic_gain_db: f32,
    pub gate_on: bool,
    pub gate_db: f32,
    pub denoise: f32,
    pub voices_on: bool,
    pub hear_myself: bool,
    pub selected: Vec<Key>,

    pub sound_volume: f32,
    pub speech_volume: f32,
    pub headphone_volume: f32,
    pub virtual_mic_volume: f32,
    /// Volumes from before the mute buttons were pressed.
    pub headphone_last: f32,
    pub virtual_mic_last: f32,
    pub replay: Replay,
    pub one_at_a_time: bool,
    pub pad_size: f32,
    /// The sound group that was open last. `None` shows all groups.
    pub open_group: Option<String>,
    /// Folded categories, as "group/category".
    pub closed_categories: Vec<String>,

    pub speaker: String,
    /// Where the "How it sounds" sliders stand, by their id in `speech_fx`.
    pub speech_values: std::collections::BTreeMap<String, f32>,
    /// Voices from the Voice Changer that are put on speech.
    pub speech_voices: Vec<Key>,
    pub mix_on_speech: bool,
    pub mix_on_sounds: bool,
    /// The own settings of each speech voice, by its id. Only what was changed.
    pub engine_values: std::collections::BTreeMap<String, std::collections::BTreeMap<String, f32>>,
    pub clear_after_speaking: bool,

    pub hotkeys_on: bool,
    pub hk_mute: String,
    pub hk_voices: String,
    pub hk_hear: String,
    pub hk_stop: String,

    pub theme: ThemeName,
    pub stop_button: ButtonLook,
    pub confirm_button: ButtonLook,
    pub sidebar: Side,
    pub scale: f32,
    pub code_size: f32,
    /// Look for a new version when Voxshift starts, and ask.
    pub ask_updates: bool,
    /// On a Mac: ask for BlackHole when Voxshift opens and there is no virtual cable.
    pub ask_cable: bool,
    pub reduce_motion: bool,
}
impl Default for Config {
    fn default() -> Self {
        Config {
            project: None,
            recent: vec![],
            mic: Pick::Auto,
            headphones: Pick::Auto,
            virtual_mic: Pick::Auto,
            block: 480,
            pitch_window: 1536,
            mic_on: true,
            mic_gain_db: 0.0,
            gate_on: true,
            gate_db: -52.0,
            denoise: 0.0,
            voices_on: true,
            hear_myself: false,
            selected: vec![],
            sound_volume: 0.8,
            speech_volume: 1.0,
            headphone_volume: 0.9,
            virtual_mic_volume: 1.0,
            headphone_last: 0.9,
            virtual_mic_last: 1.0,
            replay: Replay::Restart,
            one_at_a_time: false,
            pad_size: 160.0,
            open_group: None,
            closed_categories: vec![],
            speaker: "vox:mid".into(),
            speech_values: Default::default(),
            speech_voices: vec![],
            mix_on_speech: false,
            mix_on_sounds: false,
            engine_values: Default::default(),
            clear_after_speaking: true,
            hotkeys_on: true,
            hk_mute: String::new(),
            hk_voices: String::new(),
            hk_hear: String::new(),
            hk_stop: String::new(),
            theme: ThemeName::Dark,
            stop_button: ButtonLook::STOP,
            confirm_button: ButtonLook::CONFIRM,
            sidebar: Side::Left,
            scale: 1.0,
            code_size: 13.5,
            ask_updates: true,
            ask_cable: true,
            reduce_motion: false,
        }
    }
}

pub fn dir() -> PathBuf {
    if let Some(d) = std::env::var_os("VOXSHIFT_CONFIG") { return d.into(); }
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"));
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config"));
    base.unwrap_or_else(|| ".".into()).join("Voxshift")
}

impl Config {
    pub fn load() -> Config {
        let mut c: Config = std::fs::read_to_string(dir().join("config.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        // Before 0.4 the speech sliders were numbered.
        for (old, new) in [("1", "speed"), ("2", "pitch"), ("3", "echo"), ("4", "room")] { if let Some(v) = c.speech_values.remove(old) { c.speech_values.entry(new.into()).or_insert(v); } }
        c.speech_values.retain(|k, _| crate::speech_fx::find(k).is_some());
        c
    }
    pub fn save(&self) {
        let d = dir();
        let _ = std::fs::create_dir_all(&d);
        let tmp = d.join("config.json.tmp");
        if std::fs::write(&tmp, serde_json::to_string_pretty(self).unwrap_or_default()).is_ok() {
            let _ = std::fs::rename(&tmp, d.join("config.json"));
        }
    }
}
