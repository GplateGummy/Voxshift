//! Piper voices, run by Rust code only. A voice is two files: `name.onnx` (the
//! trained network) and `name.onnx.json` (its settings). Everything happens on
//! this PC; no text is ever sent anywhere.

use crate::dsp::{offline, Buf};
use espeak_ng::EspeakNg;
use parking_lot::Mutex;
use rten::{Model, NodeId, ValueOrView};
use rten_tensor::prelude::*;
use rten_tensor::NdTensor;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use unicode_normalization::UnicodeNormalization;

#[derive(Deserialize, Clone, Debug)]
struct AudioCfg { sample_rate: u32 }
#[derive(Deserialize, Clone, Debug, Default)]
struct EspeakCfg { #[serde(default)] voice: String }
#[derive(Deserialize, Clone, Copy, Debug)]
#[serde(default)]
struct InferenceCfg { noise_scale: f32, length_scale: f32, noise_w: f32 }
impl Default for InferenceCfg { fn default() -> Self { InferenceCfg { noise_scale: 0.667, length_scale: 1.0, noise_w: 0.8 } } }

/// The `.onnx.json` file next to a voice.
#[derive(Deserialize, Clone, Debug)]
pub struct VoiceCfg {
    audio: AudioCfg,
    #[serde(default)]
    espeak: EspeakCfg,
    #[serde(default)]
    inference: InferenceCfg,
    #[serde(default)]
    phoneme_type: Option<String>,
    #[serde(default)]
    phoneme_map: BTreeMap<String, Vec<String>>,
    phoneme_id_map: BTreeMap<String, Vec<i32>>,
    #[serde(default)]
    num_speakers: u32,
    #[serde(default)]
    speaker_id_map: BTreeMap<String, i32>,
}
impl VoiceCfg {
    pub fn load(onnx: &Path) -> Result<VoiceCfg, String> {
        let p = json_of(onnx);
        let t = std::fs::read_to_string(&p).map_err(|_| format!("A Piper voice needs two files. {} is missing.", p.file_name().unwrap_or_default().to_string_lossy()))?;
        serde_json::from_str(&t).map_err(|e| format!("{} is not a Piper voice file: {e}", p.display()))
    }
    /// Speakers inside this voice, by number. Empty for a single speaker.
    pub fn speakers(&self) -> Vec<(i32, String)> {
        if self.num_speakers < 2 { return vec![]; }
        let mut v: Vec<(i32, String)> = self.speaker_id_map.iter().map(|(n, i)| (*i, n.clone())).collect();
        if v.is_empty() { v = (0..self.num_speakers as i32).map(|i| (i, format!("Speaker {i}"))).collect(); }
        v.sort();
        v
    }
    pub fn language(&self) -> &str { &self.espeak.voice }
}
/// `voice.onnx` has its settings in `voice.onnx.json`.
pub fn json_of(onnx: &Path) -> PathBuf {
    let mut p = onnx.as_os_str().to_owned();
    p.push(".json");
    p.into()
}

/// How a voice should speak.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub speaker: i32,
    /// 1.0 is normal, 2.0 twice as fast.
    pub speed: f32,
    /// 0 = flat, 1 = as trained, 2 = very lively.
    pub liveliness: f32,
    /// How much the length of sounds varies.
    pub rhythm: f32,
    /// The same number gives the same speech every time.
    pub seed: Option<u64>,
    /// Seconds of silence between sentences.
    pub pause: f32,
}
impl Default for Style { fn default() -> Self { Style { speaker: 0, speed: 1.0, liveliness: 1.0, rhythm: 1.0, pause: 0.2, seed: None } } }

pub struct Voice {
    cfg: VoiceCfg,
    model: Model,
    ids: [NodeId; 3],
    sid: Option<NodeId>,
    out: NodeId,
    talk: Option<EspeakNg>,
}

/// Splits text at the end of sentences, keeping things like "3.5" and "e.g." whole.
pub fn sentences(text: &str) -> Vec<String> {
    let c: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut cur = String::new();
    for i in 0..c.len() {
        cur.push(c[i]);
        let next = c.get(i + 1).copied();
        let stop = match c[i] {
            '\n' | '。' | '！' | '？' | '।' | '؟' => true,
            '.' | '!' | '?' | '…' => next.is_none_or(|n| n.is_whitespace()) && !(c[i] == '.' && short(&cur)),
            _ => false,
        };
        if stop && cur.chars().any(char::is_alphanumeric) { out.push(std::mem::take(&mut cur).trim().to_string()); }
    }
    if cur.chars().any(char::is_alphanumeric) { out.push(cur.trim().to_string()); }
    out
}
fn short(s: &str) -> bool {
    let w = s.trim_end_matches('.').rsplit(char::is_whitespace).next().unwrap_or("").to_lowercase();
    ["mr", "mrs", "ms", "dr", "st", "vs", "e.g", "i.e", "etc", "prof", "jr", "sr", "no"].contains(&w.as_str())
}

/// Splits a sentence at commas and similar, with the mark that ended each part.
fn clauses(s: &str) -> Vec<(String, char)> {
    let c: Vec<char> = s.chars().collect();
    let mut out = vec![];
    let mut cur = String::new();
    for i in 0..c.len() {
        let next_space = c.get(i + 1).is_none_or(|n| n.is_whitespace() || !n.is_alphanumeric());
        let mark = match c[i] {
            ',' | ';' | ':' if next_space => Some(c[i]),
            '、' | '，' | '،' => Some(','),
            '；' | '؛' => Some(';'),
            '：' => Some(':'),
            '—' | '–' => Some(','),
            '.' | '…' | '。' | '।' if next_space && i + 1 >= c.len() || c[i] == '。' => Some('.'),
            '!' | '！' if next_space => Some('!'),
            '?' | '？' | '؟' if next_space => Some('?'),
            _ => None,
        };
        match mark {
            Some(m) => {
                if cur.chars().any(char::is_alphanumeric) { out.push((std::mem::take(&mut cur), m)); } else if let Some(l) = out.last_mut() { l.1 = m; }
                cur.clear();
            }
            None => cur.push(c[i]),
        }
    }
    if cur.chars().any(char::is_alphanumeric) { out.push((cur, '.')); }
    out
}

/// eSpeak marks foreign words like "(en)word(de)". Piper was not trained on those marks.
fn no_language_marks(s: &str) -> String {
    let mut o = String::new();
    let mut skip = false;
    for c in s.chars() {
        match c { '(' => skip = true, ')' if skip => skip = false, c if !skip => o.push(c), _ => {} }
    }
    o
}

impl Voice {
    pub fn load(onnx: &Path) -> Result<Voice, String> {
        let cfg = VoiceCfg::load(onnx)?;
        let model = Model::load_file(onnx).map_err(|e| format!("Can't open the voice {}: {e}", onnx.file_name().unwrap_or_default().to_string_lossy()))?;
        let id = |n: &str| model.node_id(n).map_err(|_| "This .onnx file is not a Piper voice.".to_string());
        let ids = [id("input")?, id("input_lengths")?, id("scales")?];
        let sid = model.find_node("sid");
        let out = *model.output_ids().first().ok_or("This .onnx file is not a Piper voice.")?;
        let spells = cfg.phoneme_type.as_deref() == Some("text");
        let talk = if spells { None } else {
            let lang = if cfg.espeak.voice.is_empty() { "en-us" } else { &cfg.espeak.voice };
            Some(EspeakNg::with_data_dir(lang, espeak_ng::vfs::bundled_data_dir()).map_err(|e| format!("The language \"{lang}\" is not supported: {e}"))?)
        };
        Ok(Voice { cfg, model, ids, sid, out, talk })
    }

    /// Speech sounds for one sentence, as Piper expects them.
    pub fn phonemes(&self, sentence: &str) -> Result<String, String> {
        let Some(talk) = &self.talk else { return Ok(sentence.to_lowercase().nfd().collect()) };
        let mut s = String::new();
        for (part, mark) in clauses(sentence) {
            let p = talk.text_to_phonemes(&part).map_err(|e| e.to_string())?;
            let p = no_language_marks(&p.replace(['\n', '\r'], " ").replace(['\u{200d}', '\u{361}'], ""));
            if !s.is_empty() { s.push(' '); }
            s += p.trim();
            s.push(mark);
        }
        Ok(s.nfd().collect())
    }

    fn numbers(&self, phonemes: &str) -> Vec<i32> {
        let m = &self.cfg.phoneme_id_map;
        let get = |k: &str| m.get(k).cloned().unwrap_or_default();
        let pad = get("_");
        let mut ids = get("^");
        ids.extend(&pad);
        for c in phonemes.chars() {
            let key = c.to_string();
            let mapped = self.cfg.phoneme_map.get(&key).cloned().unwrap_or_else(|| vec![key]);
            for k in mapped {
                // Sounds the voice never learned are left out.
                if let Some(v) = m.get(&k) { ids.extend(v); ids.extend(&pad); }
            }
        }
        ids.extend(get("$"));
        ids
    }

    fn sentence(&self, text: &str, st: &Style) -> Result<Vec<f32>, String> {
        let ids = self.numbers(&self.phonemes(text)?);
        if ids.len() < 5 { return Ok(vec![]); }
        let n = ids.len();
        let c = self.cfg.inference;
        let scales = vec![c.noise_scale * st.liveliness, c.length_scale / st.speed.clamp(0.3, 4.0), c.noise_w * st.rhythm];
        let mut inputs: Vec<(NodeId, ValueOrView)> = vec![
            (self.ids[0], NdTensor::from_data([1, n], ids).into()),
            (self.ids[1], NdTensor::from_data([1], vec![n as i32]).into()),
            (self.ids[2], NdTensor::from_data([3], scales).into()),
        ];
        if let Some(s) = self.sid {
            let max = (self.cfg.num_speakers as i32 - 1).max(0);
            inputs.push((s, NdTensor::from_data([1], vec![st.speaker.clamp(0, max)]).into()));
        }
        let [out] = self.model.run_n(inputs, [self.out], None).map_err(|e| format!("The voice could not speak: {e}"))?;
        let t: rten_tensor::Tensor<f32> = out.try_into().map_err(|_| "The voice gave no sound.".to_string())?;
        Ok(t.to_vec())
    }

    pub fn speak(&self, text: &str, st: &Style) -> Result<Buf, String> {
        let rate = self.cfg.audio.sample_rate;
        let mut all: Vec<f32> = vec![0.0; rate as usize / 50];
        for (i, s) in sentences(text).into_iter().enumerate() {
            // The model draws its random numbers on the thread it runs on. Going there
            // first and setting the seed makes the result repeatable.
            let mut x = rten::thread_pool().run(|| {
                if let Some(n) = st.seed { fastrand::seed(n.wrapping_add(i as u64)); }
                self.sentence(&s, st)
            })?;
            let peak = x.iter().fold(0.01f32, |m, v| m.max(v.abs()));
            // Bring quiet voices up, but never boost silence into noise.
            let g = (0.75 / peak).min(6.0);
            x.iter_mut().for_each(|v| *v *= g);
            all.extend(x);
            all.extend(std::iter::repeat(0.0).take((st.pause.clamp(0.0, 3.0) * rate as f32) as usize));
        }
        if all.len() < rate as usize / 10 { return Err("There is nothing this voice can say in that text.".into()); }
        Ok(offline::to_48k(vec![all], rate))
    }
}

/// The voice used last stays loaded, so the next sentence starts quickly.
static LAST: Mutex<Option<(PathBuf, Arc<Voice>)>> = Mutex::new(None);
pub fn get(onnx: &Path) -> Result<Arc<Voice>, String> {
    if let Some((p, v)) = &*LAST.lock() { if p == onnx { return Ok(v.clone()); } }
    let v = Arc::new(Voice::load(onnx)?);
    *LAST.lock() = Some((onnx.to_path_buf(), v.clone()));
    Ok(v)
}
/// Frees the loaded voice, so its file can be deleted.
pub fn forget() { *LAST.lock() = None; }
