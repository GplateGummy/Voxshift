//! Microsoft SAPI4: the old Windows voices Sam, Mike and Mary, and their variants.
//!
//! This is the whole speech engine in Rust. It follows OpenSAPI4 by phyce
//! (MIT licence), who worked the engine out and wrote it in Go. The recorded
//! voices belong to Microsoft. They aren't part of Voxshift: see `sapi_store`.
//!
//! The way of a text: `text` (tags, signs, sentences) → `reader` (one sentence) →
//! `analyser` with `rules` and `words` (sounds) → `prosody` (melody) → `posting`
//! and `units` (which recording, how long, how high) → `synth` and `effects`.

mod analyser;
mod data;
mod effects;
mod posting;
mod prosody;
mod reader;
mod rules;
mod synth;
mod text;
mod units;
mod words;

use analyser::Analyser;
use data::{Dictionaries, Mode, Modes, Pack, Prosody, Rules, Text, Voice};
use effects::{Effects, Monotone};
use posting::{Batch, Names};
use prosody::Unit;
use reader::{Outcome, Read, Reader};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use synth::{Synthesizer, Tables};
use text::Kind;
use units::{Item, Mapper};

/// How a voice starts. Tags in the text can change it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Start { Own, Whisper, Monotone }
#[derive(Clone, Debug)]
pub struct Options {
    /// Words a minute and Hz. `None` is the voice's own.
    pub speed: Option<i32>,
    pub pitch: Option<i32>,
    /// 0 to 1.
    pub volume: f32,
    pub style: Start,
    /// Off runs words together.
    pub careful: bool,
    /// Reads short forms like in an address.
    pub address: bool,
    /// Off reads tags out instead of following them.
    pub tags: bool,
}
impl Default for Options { fn default() -> Self { Options { speed: None, pitch: None, volume: 1.0, style: Start::Own, careful: true, address: false, tags: true } } }

struct Loaded { voice: Voice, tables: Tables }
/// All the voice data, ready to speak.
pub struct Engine { pack: Pack, modes: Modes, prosody: Prosody, rules: Rules, dictionaries: Dictionaries, text: Text, names: Names, voices: Mutex<HashMap<String, Arc<Loaded>>> }

/// A voice of the list, with its own speed (words a minute) and pitch (Hz).
#[derive(Clone, Debug, PartialEq)]
pub struct Info { pub name: String, pub female: bool, pub speed: i32, pub pitch: i32 }
impl Info {
    pub fn speeds(&self) -> (i32, i32) { (30, self.speed * 3) }
    pub fn pitches(&self) -> (i32, i32) { (self.pitch / 2, self.pitch * 2) }
}
impl From<&Mode> for Info { fn from(m: &Mode) -> Info { Info { name: m.name.clone(), female: m.gender == "female", speed: m.speed, pitch: m.pitch } } }

/// The voices in a folder, without loading everything.
pub fn voices(folder: &Path) -> Result<Vec<Info>, String> { Ok(list(&Modes::load(&Pack::open(folder)?)?)) }
fn list(m: &Modes) -> Vec<Info> { m.modes.iter().filter(|m| !m.hidden()).map(Info::from).collect() }

impl Engine {
    pub fn load(folder: &Path) -> Result<Engine, String> {
        let pack = Pack::open(folder)?;
        let text = Text::load(&pack)?;
        Ok(Engine { modes: Modes::load(&pack)?, prosody: Prosody::load(&pack)?, rules: Rules::load(&pack)?, dictionaries: Dictionaries::load(&pack)?, names: Names::new(&text), text, voices: Mutex::default(), pack })
    }
    pub fn voices(&self) -> Vec<Info> { list(&self.modes) }

    /// Speaks a text. Gives the sound and its sample rate.
    pub fn speak(&self, voice: &str, text: &str, o: &Options) -> Result<(Vec<i16>, u32), String> {
        let mode = self.modes.modes.iter().find(|m| !m.hidden() && m.name == voice).ok_or_else(|| format!("There is no SAPI4 voice called {voice}."))?;
        let loaded = {
            let mut voices = self.voices.lock().unwrap_or_else(|e| e.into_inner());
            match voices.get(&mode.voice) {
                Some(v) => v.clone(),
                None => {
                    let voice = Voice::load(&self.pack, &mode.voice)?;
                    let tables = Tables::new(voice.inventory.size, voice.rate);
                    let v = Arc::new(Loaded { voice, tables });
                    voices.insert(mode.voice.clone(), v.clone());
                    v
                }
            }
        };
        let rate = loaded.voice.rate;
        let info = Info::from(mode);
        let mut s = Speech {
            e: self,
            base_pitch: mode.pitch,
            pitch: o.pitch.map_or(mode.pitch, |p| p.clamp(info.pitches().0, info.pitches().1)),
            reader: Reader::new(&self.dictionaries, &self.prosody),
            analyser: Analyser::new(&self.rules, &self.dictionaries, &self.prosody)?,
            mapper: Mapper::new(&loaded.voice, mode.speed),
            synth: Synthesizer::new(&loaded.voice.inventory, &loaded.tables, Effects::new(&self.modes, mode, rate)),
            monotone: Monotone::new(mode),
            controls: vec![], one_character: false, tags: 0, first_tag: 0, transplanting: false, out: vec![],
        };
        if let Some(v) = o.speed { s.mapper.set_speed(v.clamp(info.speeds().0, info.speeds().1) as u32); }
        s.mapper.set_volume((o.volume.clamp(0.0, 1.0) * 65535.0).round() as u32);
        match o.style { Start::Own => {} Start::Whisper => s.synth.effects.character(b"\"whisper\""), Start::Monotone => s.monotone.character(b"\"monotone\"") }
        s.text(text, o)?;
        Ok((s.out, rate))
    }
}

/// The state while one text is spoken.
struct Speech<'a> {
    e: &'a Engine,
    base_pitch: i32,
    pitch: i32,
    reader: Reader,
    analyser: Analyser<'a>,
    mapper: Mapper<'a>,
    synth: Synthesizer<'a>,
    monotone: Monotone,
    controls: Vec<text::Control>,
    one_character: bool,
    /// How many tags stand in the sentence, and the number of the first.
    tags: usize,
    first_tag: i32,
    transplanting: bool,
    out: Vec<i16>,
}

fn atoi(s: &[u8]) -> i32 { s.iter().take_while(|c| c.is_ascii_digit()).fold(0u32, |v, c| v.wrapping_mul(10).wrapping_add((c - b'0') as u32)) as i32 }
/// The command behind an escape sign, what belongs to it, and where it ends.
fn escape_argument(t: &[u8], at: usize) -> (u8, &[u8], usize) {
    let command = t.get(at + 1).copied().unwrap_or(0);
    if command == 0 || command == b' ' { return (command, &[], at + 1); }
    let end = t[at + 2..].iter().position(|c| *c == b' ' || *c == 0).map_or(t.len(), |n| at + 2 + n);
    // The space belongs to the argument, but no number reads it.
    (command, &t[at + 2..end], end)
}

impl Speech<'_> {
    fn text(&mut self, text: &str, o: &Options) -> Result<(), String> {
        let p = text::prepare(&self.e.text, text, o);
        self.controls = p.controls;
        self.one_character = p.one_character;
        for (pitch, part) in text::segments(&p.text) {
            match pitch { None => {} Some(v) if v == b"0" => self.pitch = self.base_pitch, Some(v) => self.set_pitch(atoi(&v) as u16) }
            let mut at = 0;
            loop {
                let read = self.reader.read(&part, at);
                if at > 0 && at >= part.len() { break; }
                if !self.check(&read, &part, at)? { break; }
                at += read.consumed;
                self.sentence(read)?;
            }
        }
        Ok(())
    }
    fn set_pitch(&mut self, hertz: u16) {
        let (low, high) = (self.base_pitch / 2, self.base_pitch * 2);
        match hertz { 0 => self.pitch = low, 0xFFFF => self.pitch = high, h if (low..=high).contains(&(h as i32)) => self.pitch = h as i32, _ => {} }
    }

    /// Counts the tags of a sentence. If it has no words, the tags act right away.
    fn check(&mut self, read: &Read, t: &[u8], start: usize) -> Result<bool, String> {
        let end = (start + read.consumed).min(t.len());
        self.tags = 0;
        let mut words = false;
        let mut i = start;
        while i < end {
            match t[i] {
                b' ' | b'\r' => i += 1,
                0x1B => {
                    let (c, a, next) = escape_argument(t, i);
                    if c == b'N' { if self.tags == 0 { self.first_tag = atoi(a); } self.tags += 1; }
                    i = next;
                }
                _ => { words = true; while i < t.len() && t[i] != b' ' && t[i] != 0x1B { i += 1; } }
            }
        }
        if words && read.outcome != Outcome::NothingLeft { return Ok(true); }
        i = start;
        while i < t.len() {
            if t[i] != 0x1B { i += 1; continue; }
            let (c, a, next) = escape_argument(t, i);
            if c == b'N' { self.lone_tag(atoi(a))?; }
            i = next;
        }
        Ok(false)
    }
    fn lone_tag(&mut self, number: i32) -> Result<(), String> {
        let Some(c) = usize::try_from(number).ok().and_then(|n| self.controls.get(n)).cloned() else { return Ok(()) };
        match c.kind { Kind::Character => self.monotone.character(&c.value), Kind::Reset => self.monotone.reset(), _ => {} }
        if let Some(tag) = tag_text(&c) { let items = self.mapper.control(&units::parse_tag(&tag)); self.play(items)?; }
        Ok(())
    }

    fn sentence(&mut self, mut read: Read) -> Result<(), String> {
        if read.outcome != Outcome::Sentence || read.overflowed { return Ok(()); }
        self.analyser.transcribe(&mut read.state);
        if !self.analyser.analyse(&mut read.state) { return Ok(()); }
        let Some(a) = prosody::analyse(&self.e.prosody, &read.state) else { return Ok(()) };
        let units = prosody::build_units(&self.e.prosody, &a, &read.state.transcribed, prosody::pitch_steps(self.pitch), self.one_character);
        let mut b = Batch::new(&self.e.names, units.len() + 2 * self.tags);
        let mut placed = 0;
        let mut tag = if self.tags > 0 { self.first_tag - 1 } else { -1 };
        for u in units {
            if let Unit::Tag(n) = u { tag = n; placed += 1; self.tag(&mut b, tag); }
            else if self.transplanting { b.drop(); }
            else { b.add(u.record(self.monotone.on.then_some(self.pitch))); }
        }
        while placed < self.tags { tag += 1; placed += 1; self.tag(&mut b, tag); }
        let (records, following) = b.records();
        let items = self.mapper.map(&records, following);
        self.play(items)
    }
    fn tag(&mut self, b: &mut Batch, number: i32) {
        let Some(c) = usize::try_from(number).ok().and_then(|n| self.controls.get(n)) else { return };
        match c.kind {
            Kind::TransplantOffset => b.set_offset(atoi(&c.value)),
            Kind::TransplantEnd => { b.end_transplant(); self.transplanting = false; }
            Kind::Transplant => { if b.transplant(&c.value, self.pitch) { self.transplanting = true; } }
            _ if self.transplanting => b.drop(),
            Kind::Pause => b.pause(&c.value),
            k => {
                if k == Kind::Reset { self.monotone.reset(); }
                if k == Kind::Character { self.monotone.character(&c.value); }
                if let Some(t) = tag_text(c) { b.tag(&t); }
            }
        }
    }
    fn play(&mut self, items: Vec<Item>) -> Result<(), String> {
        for i in items {
            match i {
                Item::Frame(f) => self.synth.speak(&f, &mut self.out)?,
                Item::Control(units::Control::Character(n)) => self.synth.effects.character(&n),
                Item::Control(_) => self.synth.effects.reset(),
            }
        }
        Ok(())
    }
}
fn tag_text(c: &text::Control) -> Option<Vec<u8>> {
    let name: &[u8] = match c.kind { Kind::Character => b"\\Chr=", Kind::Word => b"\\Wrd=", Kind::Mark => b"\\Mrk=", Kind::Pause => b"\\Pau=", Kind::Speed => b"\\Spd=", Kind::Volume => b"\\Vol=", Kind::Reset => return Some(b"\\Rst\\".to_vec()), _ => return None };
    Some([name, &c.value, b"\\"].concat())
}
