//! The voice data of the SAPI4 engine: recorded speech, rules, dictionaries.
//!
//! The files are checked with checksums when they are installed
//! (`crate::sapi_store`), so this only reads them.

use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

pub const RULE_EDGE: u8 = 0x0E;

type Res<T> = Result<T, String>;

pub struct Pack { root: PathBuf }
#[derive(Deserialize)]
struct Manifest { format: String, #[serde(rename = "formatVersion")] version: u32 }

impl Pack {
    pub fn open(root: &Path) -> Res<Pack> {
        let p = Pack { root: root.into() };
        let m: Manifest = p.json("manifest.json")?;
        if m.format != "opensapi4-microsoft" || m.version != 1 { return Err("This is not SAPI4 voice data that Voxshift knows.".into()); }
        Ok(p)
    }
    fn bytes(&self, name: &str) -> Res<Vec<u8>> { std::fs::read(self.root.join(name)).map_err(|e| format!("Can't read the SAPI4 voice data ({name}): {e}")) }
    fn json<T: for<'a> Deserialize<'a>>(&self, name: &str) -> Res<T> { serde_json::from_slice(&self.bytes(name)?).map_err(|e| format!("The SAPI4 voice data is damaged ({name}): {e}")) }
}

/// Reads numbers from a binary file.
struct Reader { data: Vec<u8>, at: usize }
impl Reader {
    fn new(data: Vec<u8>, magic: &[u8]) -> Res<Reader> {
        let mut r = Reader { data, at: 0 };
        if r.take(magic.len())? != magic || r.u32()? != 1 { return Err("The SAPI4 voice data is damaged.".into()); }
        Ok(r)
    }
    fn take(&mut self, n: usize) -> Res<&[u8]> {
        let b = self.data.get(self.at..self.at.saturating_add(n)).ok_or("The SAPI4 voice data ends too early.")?;
        self.at += n;
        Ok(b)
    }
    fn all<const N: usize, T>(&mut self, n: usize, f: impl Fn([u8; N]) -> T) -> Res<Vec<T>> { Ok(self.take(n * N)?.chunks_exact(N).map(|c| f(c.try_into().unwrap())).collect()) }
    fn u32(&mut self) -> Res<u32> { Ok(self.all(1, u32::from_le_bytes)?[0]) }
    fn count(&mut self) -> Res<usize> { Ok(self.u32()? as usize) }
    fn u16s(&mut self, n: usize) -> Res<Vec<u16>> { self.all(n, u16::from_le_bytes) }
    fn u32s(&mut self, n: usize) -> Res<Vec<u32>> { self.all(n, u32::from_le_bytes) }
    fn i32s(&mut self, n: usize) -> Res<Vec<i32>> { self.all(n, i32::from_le_bytes) }
    fn u64s(&mut self, n: usize) -> Res<Vec<u64>> { self.all(n, u64::from_le_bytes) }
    fn f32s(&mut self, n: usize) -> Res<Vec<f32>> { self.all(n, f32::from_le_bytes) }
    fn f64s(&mut self, n: usize) -> Res<Vec<f64>> { self.all(n, f64::from_le_bytes) }
}

/// The files hold bytes as characters U+0000 to U+00FF.
fn bytes(s: &str) -> Vec<u8> { s.chars().map(|c| c as u32 as u8).collect() }

// ---------------------------------------------------------------- voices

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlternativeUnit { pub key: Vec<usize>, pub flags: u32, pub codes: Vec<u16>, pub replacement_phones: Option<Vec<usize>> }
impl AlternativeUnit {
    /// Where in the key the replaced phones start, and how many there are.
    pub fn span(&self) -> (usize, usize) {
        let first = if self.flags & 1 != 0 { 0 } else { 1 };
        let end = if self.flags & 2 != 0 { self.key.len() } else { self.key.len() - 1 };
        (first, end - first)
    }
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct VoiceFile { phones: Vec<String>, silence_phone: usize, sample_rate: u32, trees: String, senones: String, inventory: String, alternative_units: Option<Vec<AlternativeUnit>> }

pub struct Voice {
    pub phones: Vec<String>,
    pub silence: usize,
    pub rate: u32,
    pub trees: Trees,
    pub senones: Senones,
    pub inventory: Inventory,
    pub alternatives: Vec<AlternativeUnit>,
    /// Noises and pauses count as silence when they stand next to a phone.
    context: Vec<usize>,
}
impl Voice {
    pub fn load(p: &Pack, name: &str) -> Res<Voice> {
        let f: VoiceFile = p.json(&format!("voices/{name}/voice.json"))?;
        let context = f.phones.iter().enumerate().map(|(i, n)| if n.starts_with('+') || n.get(..3).is_some_and(|x| x.eq_ignore_ascii_case("SIL")) { f.silence_phone } else { i }).collect();
        Ok(Voice { trees: Trees::read(p.bytes(&f.trees)?)?, senones: Senones::read(p.bytes(&f.senones)?)?, inventory: Inventory::read(p.bytes(&f.inventory)?)?, phones: f.phones, silence: f.silence_phone, rate: f.sample_rate, alternatives: f.alternative_units.unwrap_or_default(), context })
    }
    pub fn has_tree(&self, phone: usize) -> bool { self.trees.roots[phone] != -1 }
    pub fn senone(&self, phone: usize, left: usize, right: usize, position: u32) -> usize { self.trees.lookup(phone, self.context[left], self.context[right], position) }
}

pub struct Senones { pub mean_durations: Vec<f32>, pub gains: Vec<f32> }
impl Senones {
    fn read(d: Vec<u8>) -> Res<Senones> {
        let mut r = Reader::new(d, b"WSEN")?;
        let n = r.count()?;
        let v = r.f32s(2 * n)?;
        Ok(Senones { mean_durations: v.iter().step_by(2).copied().collect(), gains: v.iter().skip(1).step_by(2).copied().collect() })
    }
    pub fn mean_duration(&self, senone: usize) -> f32 { self.mean_durations[senone - 1] }
    pub fn gain(&self, senone: usize) -> f32 { self.gains[senone - 1] }
}

struct Question { left: u64, right: u64 }
#[derive(Clone, Copy)]
struct Node { yes: i32, no: i32, leaf: i32, first: usize, count: usize }
/// Decision trees: which recording fits a phone between its neighbours.
pub struct Trees { pub senone_count: usize, pub roots: Vec<i32>, first_senones: Vec<u32>, questions: Vec<Question>, nodes: Vec<Node>, lists: Vec<u16> }
pub const WORD_INITIAL: u32 = 1;
pub const WORD_FINAL: u32 = 2;
pub const SINGLE_PHONE_WORD: u32 = 4;
pub const INSIDE_WORD: u32 = 8;
impl Trees {
    fn read(d: Vec<u8>) -> Res<Trees> {
        let mut r = Reader::new(d, b"WTRE")?;
        let (phones, senone_count, questions, nodes, list) = (r.count()?, r.count()?, r.count()?, r.count()?, r.count()?);
        let roots = r.i32s(phones)?;
        let first_senones = r.u32s(phones)?;
        r.u32s(phones)?;
        let questions = r.u64s(2 * questions)?.chunks_exact(2).map(|c| Question { left: c[0], right: c[1] }).collect();
        let nodes = r.i32s(5 * nodes)?.chunks_exact(5).map(|c| Node { yes: c[0], no: c[1], leaf: c[2], first: c[3] as usize, count: c[4] as usize }).collect();
        Ok(Trees { senone_count, roots, first_senones, questions, nodes, lists: r.u16s(list)? })
    }
    pub fn lookup(&self, phone: usize, left: usize, right: usize, position: u32) -> usize {
        let mut n = self.nodes[self.roots[phone] as usize];
        let (l, r) = (1u64 << (left + 4), 1u64 << (right + 4));
        while n.yes != -1 {
            let yes = self.lists[n.first..n.first + n.count].iter().any(|q| { let q = &self.questions[*q as usize]; q.left & position as u64 != 0 && q.left & l != 0 && q.right & r != 0 });
            n = self.nodes[if yes { n.yes } else { n.no } as usize];
        }
        self.first_senones[phone] as usize + n.leaf as usize
    }
}

pub struct Codebook { pub columns: usize, pub values: Vec<f32>, pub cosines: Vec<f64> }
impl Codebook {
    pub fn row(&self, i: u8) -> &[f32] { let s = i as usize * self.columns; &self.values[s..s + self.columns] }
}
/// The recorded speech, stored as small numbers that point into codebooks.
pub struct Inventory { pub order: usize, pub size: usize, pub exponent: usize, pub lines: Vec<Codebook>, pub first: Vec<Codebook>, pub delta: Vec<Codebook>, offsets: Vec<u32>, records: Vec<u8> }
pub struct UnitRecord { pub periods: Vec<i32>, pub line_indices: Vec<u8>, pub gains: Vec<f32>, pub spectrum_indices: Vec<u8> }
impl Inventory {
    fn read(d: Vec<u8>) -> Res<Inventory> {
        let mut r = Reader::new(d, b"WINV")?;
        let h = r.i32s(7)?;
        let mut group = |n: i32| -> Res<Vec<Codebook>> {
            (0..n).map(|_| { let (rows, columns) = (r.count()?, r.count()?); Ok(Codebook { columns, values: r.f32s(rows * columns)?, cosines: vec![] }) }).collect()
        };
        let (mut lines, first, delta) = (group(h[2])?, group(h[3])?, group(h[4])?);
        for c in &mut lines { c.cosines = r.f64s(c.values.len())?; }
        let n = r.count()?;
        let offsets = r.u32s(n + 1)?;
        let rest = r.data.len() - r.at;
        let records = r.take(rest)?.to_vec();
        Ok(Inventory { order: h[1] as usize, size: h[5] as usize, exponent: h[6] as usize, lines, first, delta, offsets, records })
    }
    pub fn unit_count(&self) -> usize { self.offsets.len() - 1 }
    pub fn record(&self, unit: usize) -> Option<UnitRecord> {
        if unit == 0 || unit >= self.unit_count() { return None; }
        let d = &self.records[self.offsets[unit] as usize..self.offsets[unit + 1] as usize];
        let frames = i32::from_le_bytes(d.get(..4)?.try_into().ok()?) as usize;
        let mut at = 4;
        let mut periods = Vec::with_capacity(frames);
        for _ in 0..frames {
            let e = *d.get(at)?;
            let mut v = e as i8 as i32;
            // 127 and -128 mean that the number goes on in the next byte.
            if e == 0x7F || e == 0x80 { while *d.get(at)? == e { v += *d.get(at + 1)? as i8 as i32; at += 1; } }
            at += 1;
            periods.push(v);
        }
        let line_indices = d.get(at..at + frames * self.lines.len())?.to_vec();
        at += line_indices.len();
        let gains = d.get(at..at + 4 * frames)?.chunks_exact(4).map(|c| f32::from_le_bytes(c.try_into().unwrap())).collect();
        at += 4 * frames;
        Some(UnitRecord { periods, line_indices, gains, spectrum_indices: d[at..].to_vec() })
    }
}

// ---------------------------------------------------------------- modes

#[derive(Deserialize, Clone, PartialEq, Debug)]
#[serde(tag = "effect", rename_all = "camelCase")]
pub enum Effect { Whisper, PostFilter { coefficients: Vec<f32> }, Reverb { preset: usize }, Monotone }
#[derive(Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Mode {
    pub name: String,
    #[serde(default)]
    pub mode_id: Option<String>,
    pub voice: String,
    #[serde(default)]
    pub variant: usize,
    pub gender: String,
    pub speed: i32,
    pub pitch: i32,
    #[serde(default)]
    pub character_tag: Option<String>,
    pub effects: Option<Vec<Effect>>,
}
impl Mode { pub fn hidden(&self) -> bool { self.mode_id.as_deref().unwrap_or("").is_empty() } }
#[derive(Deserialize)]
pub struct ReverbLine { pub delay: f32, pub gain: f32 }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReverbPreset { pub input_gain: f32, pub dry_gain: f32, pub length_modulation: f32, pub lines: Vec<ReverbLine> }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Modes { pub modes: Vec<Mode>, pub reverb_presets: Vec<ReverbPreset> }
impl Modes { pub fn load(p: &Pack) -> Res<Modes> { p.json("modes.json") } }

// ---------------------------------------------------------------- dictionaries

#[derive(Clone, Copy)]
pub struct DictionaryField { pub tier: usize, pub separator: u8 }
pub struct Dictionary { pub fields: Vec<DictionaryField>, pub words: HashMap<Vec<u8>, Vec<u8>> }
pub struct Dictionaries { pub dictionaries: HashMap<usize, Dictionary>, pub exceptions: Vec<(Vec<u8>, Vec<u8>)> }
#[derive(Deserialize)]
struct FieldFile { tier: usize, #[serde(default)] separator: String }
#[derive(Deserialize)]
struct DictionaryFile { procedure: usize, fields: Vec<FieldFile>, words: HashMap<String, String> }
#[derive(Deserialize)]
struct ExceptionFile { word: String, pronunciation: String }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct DictionariesFile { dictionaries: Vec<DictionaryFile>, built_in_exceptions: Vec<ExceptionFile> }
impl Dictionaries {
    pub fn load(p: &Pack) -> Res<Dictionaries> {
        let f: DictionariesFile = p.json("dictionaries.json")?;
        Ok(Dictionaries {
            dictionaries: f.dictionaries.into_iter().map(|d| (d.procedure, Dictionary {
                fields: d.fields.iter().map(|x| DictionaryField { tier: x.tier, separator: bytes(&x.separator).first().copied().unwrap_or(0) }).collect(),
                words: d.words.iter().map(|(w, e)| (bytes(w), bytes(e))).collect(),
            })).collect(),
            exceptions: f.built_in_exceptions.iter().map(|e| (bytes(&e.word), bytes(&e.pronunciation))).collect(),
        })
    }
}

// ---------------------------------------------------------------- prosody

const PAIR_FLAG: u16 = 0x2000;
const DASH_FLAG: u16 = 0x4000;
const ACROSS_DASH_LIMIT: usize = 0xA6;
const ACROSS_DASH_OFFSET: usize = 0x561;
#[derive(Deserialize, Clone, Copy)]
#[serde(rename_all = "camelCase")]
pub struct Tone { pub mark: u8, pub level: i16, pub second_offset: i16, pub duration: u16, #[serde(default)] pub from_phone_end: bool, pub time_offset: i16, pub baseline_step: i16 }
#[derive(Deserialize, Clone, Copy)]
pub struct Declination { pub floor: u16, pub slope: u16 }
#[derive(Deserialize)]
struct UnitString { phones: Vec<u8>, unit: usize }
#[derive(Deserialize)]
struct UnitList { list: usize, lengths: Vec<Vec<UnitString>> }
#[derive(Deserialize, Clone)]
pub struct PhoneName { pub code: u8, pub name: String, #[serde(default)] pub vowel: bool }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProsodyFile {
    phone_classes: Vec<u8>, phone_features: Vec<u8>, inherent_durations: Vec<i16>, minimum_durations: Vec<u8>, following_factors: Vec<u8>, after_approximant_factors: Vec<u8>,
    unit_classes: Vec<u8>, unit_pairs: Vec<Vec<u16>>, unit_lists: Vec<UnitList>, unit_frames: Vec<Vec<u8>>, tones: Vec<Tone>, declination: Vec<Declination>, phone_names: Vec<PhoneName>,
}
pub struct Prosody {
    pub phone_classes: Vec<u8>,
    pub phone_features: Vec<u8>,
    pub inherent_durations: Vec<i16>,
    pub minimum_durations: Vec<u8>,
    pub following_factors: Vec<u8>,
    pub after_approximant_factors: Vec<u8>,
    unit_classes: Vec<u8>,
    unit_pairs: Vec<Vec<u16>>,
    pub unit_lists: HashMap<usize, Vec<HashMap<Vec<u8>, usize>>>,
    pub unit_frames: Vec<Vec<u8>>,
    pub tones: Vec<Tone>,
    pub declination: Vec<Declination>,
    /// By phone code.
    pub phone_names: Vec<Option<PhoneName>>,
    /// The phone codes in the order of the file.
    pub phone_codes: Vec<u8>,
    default_unit: usize,
}
impl Prosody {
    pub fn load(p: &Pack) -> Res<Prosody> {
        let f: ProsodyFile = p.json("prosody.json")?;
        let phone_codes = f.phone_names.iter().map(|n| n.code).collect();
        let mut names = vec![None; 256];
        for n in f.phone_names { let c = n.code as usize; names[c] = Some(n); }
        let default_unit = (f.unit_pairs[f.unit_classes[b'#' as usize] as usize][f.unit_classes[b't' as usize] as usize] & 0x1FFF) as usize;
        Ok(Prosody {
            phone_classes: f.phone_classes, phone_features: f.phone_features, inherent_durations: f.inherent_durations, minimum_durations: f.minimum_durations, following_factors: f.following_factors, after_approximant_factors: f.after_approximant_factors,
            unit_classes: f.unit_classes, unit_pairs: f.unit_pairs, unit_frames: f.unit_frames, tones: f.tones, declination: f.declination, phone_names: names, phone_codes, default_unit,
            unit_lists: f.unit_lists.into_iter().map(|l| (l.list, l.lengths.into_iter().map(|x| x.into_iter().map(|u| (u.phones, u.unit)).collect()).collect())).collect(),
        })
    }
    /// The unit list for two neighbouring phones, and the unit to use if nothing longer fits.
    pub fn unit_pair(&self, left: u8, right: u8, across_dash: bool) -> (usize, usize) {
        let v = self.unit_pairs[self.unit_classes[left as usize] as usize][self.unit_classes[right as usize] as usize];
        let mut list = (v & 0x1FFF) as usize;
        let mut fallback = list;
        if across_dash {
            if list > 0 && list <= ACROSS_DASH_LIMIT { list += ACROSS_DASH_OFFSET; }
            fallback = if v & DASH_FLAG != 0 { (v & 0x1FFF) as usize } else { list };
        } else if v & PAIR_FLAG != 0 && fallback > 0 && fallback <= ACROSS_DASH_LIMIT { fallback += ACROSS_DASH_OFFSET; }
        if fallback == 0 { fallback = self.default_unit; }
        (list, fallback)
    }
}

// ---------------------------------------------------------------- rules

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Procedure { Native, Group, GroupTrue, GroupFalse }
pub struct Rule { pub code: Vec<u8>, pub minimum_left: usize, pub minimum_right: usize, pub output_length: usize, pub skip_on_success: usize, pub block_count: usize, pub required1: u8, pub required2: u8 }
impl Rule { pub fn mode(&self) -> u8 { self.code[0] } }
pub struct Series { pub members: [bool; 256], pub indexes: [u8; 256] }
#[derive(Deserialize, Clone, Copy)]
pub struct Variable { #[serde(default)] pub class: usize, #[serde(default)] pub series: usize }
pub struct Module {
    pub groups: HashMap<usize, (usize, usize)>,
    pub rules: Vec<Rule>,
    pub classes: Vec<[bool; 256]>,
    pub series: Vec<Series>,
    pub series_maps: Vec<Vec<u8>>,
    pub variables: Vec<Variable>,
    pub procedures: HashMap<usize, Procedure>,
}
impl Module { pub fn rule(&self, n: usize) -> &Rule { &self.rules[n - 1] } }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuleFile { code: String, #[serde(default)] minimum_left: usize, #[serde(default)] minimum_right: usize, #[serde(default)] output_length: usize, #[serde(default)] skip_on_success: usize, #[serde(default)] block_count: usize, #[serde(default)] required1: u8, #[serde(default)] required2: u8 }
#[derive(Deserialize)]
struct GroupFile { group: usize, first: usize, last: usize }
#[derive(Deserialize)]
struct ProcedureFile { number: usize, kind: String }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct ModuleFile { name: String, groups: Option<Vec<GroupFile>>, rules: Vec<RuleFile>, classes: Option<Vec<Vec<u8>>>, series: Option<Vec<Vec<(u8, u8)>>>, series_maps: Option<Vec<Vec<u8>>>, variables: Option<Vec<Variable>>, procedures: Option<Vec<ProcedureFile>> }
#[derive(Deserialize)]
struct RulesFile { modules: Vec<ModuleFile> }
pub struct Rules { pub modules: HashMap<String, Module> }
impl Rules {
    pub fn load(p: &Pack) -> Res<Rules> {
        let f: RulesFile = p.json("rules.json")?;
        let hex = |s: &str| (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap_or(0xFF)).collect();
        Ok(Rules { modules: f.modules.into_iter().map(|m| (m.name, Module {
            groups: m.groups.unwrap_or_default().iter().map(|g| (g.group, (g.first, g.last))).collect(),
            rules: m.rules.iter().map(|r| Rule { code: hex(&r.code), minimum_left: r.minimum_left, minimum_right: r.minimum_right, output_length: r.output_length, skip_on_success: r.skip_on_success, block_count: r.block_count, required1: r.required1, required2: r.required2 }).collect(),
            classes: m.classes.unwrap_or_default().iter().map(|c| { let mut s = [false; 256]; for x in c { s[*x as usize] = true; } s }).collect(),
            series: m.series.unwrap_or_default().iter().map(|c| { let mut s = Series { members: [false; 256], indexes: [0; 256] }; for (x, i) in c { s.members[*x as usize] = true; s.indexes[*x as usize] = *i; } s }).collect(),
            series_maps: m.series_maps.unwrap_or_default(),
            variables: m.variables.unwrap_or_default(),
            procedures: m.procedures.unwrap_or_default().iter().map(|x| (x.number, match x.kind.as_str() { "group" => Procedure::Group, "groupTrue" => Procedure::GroupTrue, "groupFalse" => Procedure::GroupFalse, _ => Procedure::Native })).collect(),
        })).collect() })
    }
}

/// Finds the end or the next alternative of a group inside a rule.
/// Gives whether it was found, and the position.
pub fn find_marker(code: &[u8], mut position: usize, marker: u8, number: u8) -> (bool, usize) {
    let at = |i: usize| code.get(i).copied().unwrap_or(0xFF);
    let (mut current, mut following) = (at(position), at(position + 1));
    let mut after = position + 1;
    while position < code.len() {
        let mut nested = false;
        if current == marker {
            if following == number { return (true, position); }
            nested = following == 1;
        }
        if !nested && marker == 0xF5 && current == 0xF5 && following != 0 { nested = true; }
        if nested { position = find_marker(code, after, marker, 0).1 + 2; }
        let next = position + 1;
        current = at(next);
        if current == marker && at(position + 2) == 0 { return (false, next); }
        after = position + 2;
        following = at(after);
        position = next;
    }
    (false, code.len())
}

// ---------------------------------------------------------------- text

pub struct Text {
    pub sentence_classes: Vec<u8>,
    pub character_names: Vec<Vec<u8>>,
    pub accent_folding: [u8; 256],
    pub titles: HashSet<Vec<u8>>,
    pub abbreviations: HashSet<Vec<u8>>,
    pub starters: HashSet<Vec<u8>>,
    pub number_words: HashSet<Vec<u8>>,
    pub contexts: Vec<(Vec<u8>, i32)>,
    pub parts_of_speech: Vec<(Vec<u8>, Vec<u8>)>,
    /// Phones by how they are written in the International Phonetic Alphabet.
    pub phone_set: Vec<(Vec<u16>, Vec<u8>)>,
    pub best_fit: HashMap<u16, u8>,
    pub upper: [bool; 256],
    pub lower: [bool; 256],
    pub alphabetic: [bool; 256],
    pub alphanumeric: [bool; 256],
    pub to_lower: Vec<u8>,
    pub to_upper: Vec<u8>,
}
#[derive(Deserialize)]
struct ContextFile { name: String, value: i32 }
#[derive(Deserialize)]
struct PartFile { value: String, escape: String }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct TextFile {
    sentence_classes: Vec<u8>, character_names: Vec<String>, accent_folding: String, titles: Vec<String>, abbreviations: Vec<String>, starters: Vec<String>, number_words: Vec<String>,
    contexts: Vec<ContextFile>, parts_of_speech: Vec<PartFile>, phone_set: Vec<(Vec<u16>, String)>, best_fit: Vec<(u16, String)>, upper: String, lower: String, alphabetic: String, alphanumeric: String, to_lower: String, to_upper: String,
}
impl Text {
    pub fn load(p: &Pack) -> Res<Text> {
        let f: TextFile = p.json("text.json")?;
        let set = |l: &[String]| l.iter().map(|w| bytes(w)).collect::<HashSet<_>>();
        let flags = |s: &str| { let mut t = [false; 256]; for b in bytes(s) { t[b as usize] = true; } t };
        let mut accent_folding = [0; 256];
        accent_folding[0x80..].copy_from_slice(&bytes(&f.accent_folding));
        Ok(Text {
            accent_folding,
            character_names: f.character_names.iter().map(|n| bytes(n)).collect(),
            titles: set(&f.titles), abbreviations: set(&f.abbreviations), starters: set(&f.starters), number_words: set(&f.number_words),
            contexts: f.contexts.iter().map(|c| (bytes(&c.name), c.value)).collect(),
            parts_of_speech: f.parts_of_speech.iter().map(|c| (bytes(&c.value), bytes(&c.escape))).collect(),
            phone_set: f.phone_set.iter().map(|(ipa, name)| (ipa.clone(), bytes(name))).collect(),
            best_fit: f.best_fit.iter().map(|(c, v)| (*c, bytes(v)[0])).collect(),
            upper: flags(&f.upper), lower: flags(&f.lower), alphabetic: flags(&f.alphabetic), alphanumeric: flags(&f.alphanumeric),
            to_lower: bytes(&f.to_lower), to_upper: bytes(&f.to_upper), sentence_classes: f.sentence_classes,
        })
    }
}
