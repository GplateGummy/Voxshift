//! Reads one sentence at a time out of the prepared text.

use super::data::{Dictionaries, Prosody};
use super::rules::{Event, State, CELLS};
use super::words::from_arpabet;
use std::collections::HashMap;

const ESCAPE: u8 = 0x1B;
const END_OF_TEXT: u8 = 0x1A;
const MARKER: u8 = 0x11;
const LAST: usize = CELLS - 1;
const SOURCE_LIMIT: usize = 0x500;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Outcome { Error, NothingLeft, Sentence, Other }
pub struct Read { pub outcome: Outcome, pub consumed: usize, pub overflowed: bool, pub state: Box<State> }
/// The text ended in the middle of something.
struct Stop(Outcome);

pub struct Reader {
    /// Words with a pronunciation of their own.
    lexicon: HashMap<Vec<u8>, Vec<u8>>,
    duration_style: i32,
    words_since_candidate: i32,
    word_start: Option<usize>,
    word_index: usize,
    state: Box<State>,
    data: Vec<u8>,
    cursor: usize,
    out: usize,
    content: i32,
    word_length: i32,
    text_start: usize,
    raw: bool,
    address: bool,
    weight: i16,
    /// Where the sentence could end, if it gets too long.
    candidate: bool,
    limit1: bool,
    limit2: bool,
    weight_break: bool,
    weight_cut: bool,
    clause_seen: bool,
    overflowed: bool,
}

fn space_like(c: u8) -> bool { matches!(c, b'\r' | b'\n' | b' ' | b'\t') }
fn weight_of(c: u8) -> i16 { if c.is_ascii_digit() || b"()[]><$%~+-/\\{}*_".contains(&c) { 16 } else { 2 } }
fn scan_unsigned(text: &[u8]) -> u32 {
    let t = text.trim_ascii_start();
    let (negative, t) = match t.first() { Some(b'+') => (false, &t[1..]), Some(b'-') => (true, &t[1..]), _ => (false, t) };
    let v = t.iter().take_while(|c| c.is_ascii_digit()).fold(0u32, |v, c| v.wrapping_mul(10).wrapping_add((c - b'0') as u32));
    if negative { v.wrapping_neg() } else { v }
}

impl Reader {
    pub fn new(d: &Dictionaries, p: &Prosody) -> Reader {
        let mut lexicon = HashMap::new();
        for (word, sounds) in &d.exceptions { if let Some(phones) = from_arpabet(p, sounds) { lexicon.entry(word.to_ascii_uppercase()).or_insert(phones); } }
        Reader { lexicon, duration_style: 0, words_since_candidate: 0, word_start: None, word_index: 0, state: State::new(), data: vec![], cursor: 0, out: 0, content: 0, word_length: 0, text_start: 0, raw: false, address: false, weight: 0, candidate: false, limit1: false, limit2: false, weight_break: false, weight_cut: false, clause_seen: false, overflowed: false }
    }

    pub fn read(&mut self, text: &[u8], start: usize) -> Read {
        self.state = State::new();
        self.overflowed = false;
        self.data = [text, &[END_OF_TEXT]].concat();
        let (outcome, consumed) = if self.data.len() == start { (Outcome::Error, 0) } else {
            self.address = false;
            (self.cursor, self.text_start) = (start, start);
            (self.out, self.content, self.word_length) = (0, 0, 0);
            self.raw = false;
            self.sentence().unwrap_or_else(|s| (s.0, self.data.len() - start))
        };
        let mut state = std::mem::replace(&mut self.state, State::new());
        state.duration_style = self.duration_style;
        Read { outcome, consumed, overflowed: self.overflowed, state }
    }
    fn sentence(&mut self) -> Result<(Outcome, usize), Stop> {
        loop {
            let (weight, natural) = self.scan()?;
            let consumed = self.cursor - self.text_start;
            if weight < 0 { return Ok((match weight { -1 => Outcome::Error, -3 => Outcome::NothingLeft, _ => Outcome::Other }, consumed)); }
            if self.content == 0 { continue; }
            self.state.start = 1;
            self.event(Event::Sentence, 0);
            self.state.end = self.out.min(LAST) as i32;
            if !natural && self.address { self.emit(b" \x11[\\addr]"); self.put(self.out, 0); }
            return Ok((Outcome::Sentence, consumed));
        }
    }

    fn get(&mut self, i: usize) -> u8 { if i + 1 > LAST { self.overflowed = true; 0 } else { self.state.tiers[0][i + 1] } }
    fn put(&mut self, i: usize, c: u8) { if i + 1 > LAST { self.overflowed = true; } else { self.state.tiers[0][i + 1] = c; } }
    fn emit(&mut self, s: &[u8]) { for c in s { self.put(self.out, *c); self.out += 1; } }
    fn event(&mut self, e: Event, anchor: usize) {
        if e == Event::Sentence { self.state.events.insert(0, e); } else { self.state.events.push(e); }
        if anchor + 1 <= LAST { let a = &mut self.state.anchors[anchor + 1]; *a = a.wrapping_add(1); } else { self.overflowed = true; }
    }
    fn advance(&mut self) -> Result<u8, Stop> {
        if self.cursor == self.data.len() - 1 { return Err(Stop(Outcome::Error)); }
        self.cursor += 1;
        Ok(self.data[self.cursor])
    }
    fn back(&mut self) { if self.text_start < self.cursor { self.cursor -= 1; } }
    fn token(&mut self) -> Result<Vec<u8>, Stop> {
        let mut t = vec![];
        while t.len() < 0x40 { let c = self.advance()?; if space_like(c) { break; } t.push(c); }
        Ok(t)
    }

    fn bracket(&mut self) -> Result<(), Stop> {
        self.emit(b" ");
        let marker = self.out;
        self.emit(&[MARKER]);
        let saved = self.weight;
        let at = self.out;
        self.emit(b"[");
        while self.out < 0x432 {
            let c = self.advance()?;
            self.emit(&[c]);
            if c == b']' { break; }
            self.weight = self.weight.wrapping_add(1);
        }
        self.put(self.out, 0);
        let is = |r: &mut Reader, s: &[u8]| (0..s.len()).all(|i| r.get(at + i) == s[i]);
        if is(self, b"[addr]\0") {
            if !self.address { self.address = true; self.emit(b" "); } else { self.out = marker - 1; self.weight = saved; }
        }
        if is(self, b"[\\addr]\0") {
            if !self.address { self.out = marker - 1; self.weight = saved; } else { self.address = false; self.emit(b" "); }
        }
        self.put(self.out, b' ');
        Ok(())
    }

    fn character(&mut self) -> Result<u8, Stop> {
        loop {
            let c = self.data[self.cursor];
            if c == END_OF_TEXT {
                self.raw = false;
                self.address = false;
                return if self.weight != 0 { Ok(END_OF_TEXT) } else { Err(Stop(Outcome::NothingLeft)) };
            }
            if c != ESCAPE { return Ok(if !space_like(c) && !(0x0E..=0xAF).contains(&c) { b' ' } else { c }); }
            if self.word_length != 0 { self.end_word(self.word_index); }
            let command = self.advance()?;
            match command {
                b'"' | b'#' | b'\'' | b'+' | b'@' => {
                    self.emit(&[MARKER, command]);
                    if self.content == 0 { self.content = 2; }
                    if command == b'@' { self.content += 1; let kind = self.advance()?; self.emit(&[kind, b' ']); }
                }
                b'/' => self.toggle_raw(),
                b'[' if self.raw => self.toggle_raw(),
                b'[' => self.bracket()?,
                b'H' | b'h' => { self.token()?; self.event(Event::Pause, self.out); continue; }
                b'P' | b'p' => { let c = self.advance()?; self.emit(&[b' ', MARKER, b'P', c]); if self.content == 0 { self.content = 4; } }
                b'A' | b'a' => {
                    if self.weight != 0 { self.back(); return Ok(END_OF_TEXT); }
                    match self.advance()? { b'F' | b'f' => self.duration_style = 0, b'P' | b'p' => self.duration_style = 1, _ => {} }
                }
                b'N' | b'n' => {
                    let mut t = self.token()?;
                    for s in b"[,]" { if let Some(c) = t.iter_mut().find(|c| *c == s) { *c = b' '; } }
                    self.event(Event::Marker(scan_unsigned(&t) as i32), self.out);
                }
                _ => { self.advance()?; return Ok(b' '); }
            }
            // A pause goes on right behind its number, the others behind the next letter.
            self.advance()?;
        }
    }
    fn toggle_raw(&mut self) { self.emit(&[b' ', MARKER, b'/']); if self.content == 0 { self.content = 2; } self.raw = !self.raw; }

    /// Reads up to the end of a sentence. Gives its weight, and whether it ended by itself.
    fn scan(&mut self) -> Result<(i16, bool), Stop> {
        let mut newline_waiting = false;
        self.weight = 0;
        self.candidate = false;
        self.reset_limits();
        loop {
            let mut c = self.character()?;
            if c == END_OF_TEXT { break; }
            let newline = c == b'\r' || c == b'\n';
            if newline_waiting {
                if newline { return Ok((self.weight, true)); }
                if c != b' ' && c != b'\t' { newline_waiting = false; }
            }
            if newline && self.weight != 0 { return Ok((self.weight, true)); }
            let mut skip = false;
            if !self.raw {
                if self.content == 0 { if space_like(c) { skip = true; } else { self.content = 1; } } else { self.content += 1; }
                if !skip {
                    if self.word_length == 0 {
                        if !space_like(c) { self.word_start = Some(self.cursor); self.word_index = self.out; self.word_length = 1; }
                    } else if space_like(c) {
                        self.words_since_candidate += 1;
                        if !self.end_word(self.word_index) {
                            if self.weight != 0 { return Ok((self.weight, true)); }
                            self.reset_limits();
                        } else if newline && self.candidate && self.words_since_candidate == 0 { return Ok((self.weight, true)); }
                    } else { self.word_length += 1; }
                    if space_like(c) { c = b' '; }
                    self.weight = self.weight.wrapping_add(weight_of(c));
                }
            } else if matches!(c, b'\r' | b'\n' | b'\t') { skip = true; } else {
                self.content += 1;
                self.weight = self.weight.wrapping_add(1);
                if self.weight > 0x428 && !c.is_ascii_digit() && !b"[](),".contains(&c) { return Ok((self.weight, false)); }
            }
            if !skip {
                self.emit(&[c]);
                if !self.raw {
                    match self.length_break(c) {
                        1 => return Ok(if self.weight != 0 { (self.weight, true) } else { (0, true) }),
                        2..=4 => return Ok((self.weight.max(0), self.weight <= 0)),
                        _ => {}
                    }
                }
            }
            self.advance()?;
        }
        if self.word_length != 0 { self.end_word(self.word_index); }
        Ok((self.weight, true))
    }

    fn end_word(&mut self, start: usize) -> bool {
        let mut end = self.out;
        let first = self.get(start);
        for i in start..end { let c = self.get(i); self.weight = self.weight.wrapping_sub(weight_of(c)); }
        // A row of the same sign, like "-----", isn't said.
        let mut run = start + 1;
        while run < end && self.get(run) == first { run += 1; }
        if !first.is_ascii_alphanumeric() {
            if start + if first == b'.' { 10 } else { 3 } <= run { self.out = start; self.word_length = 0; return false; }
        } else if start + 10 <= run { self.out = start; return false; }
        self.put(end, 0);
        let mut stripped = 0;
        let last = self.get(end - 1);
        if b".?!:;,".contains(&last) { stripped = last; self.put(end - 1, 0); }
        let word = |r: &mut Reader| { let mut w = vec![]; let mut i = start; while r.get(i) != 0 && !r.overflowed { w.push(r.get(i)); i += 1; } w };
        let copy = |r: &mut Reader, new: &[u8]| { for (i, c) in new.iter().enumerate() { r.put(start + i, *c); } r.put(start + new.len(), 0); start + new.len() };
        let w = word(self);
        if let Some(new) = self.replace(&w) {
            end = copy(self, &new);
            if stripped != 0 { end += 1; self.put(end - 1, stripped); }
        } else {
            if stripped == b'.' {
                self.put(end - 1, b'.');
                stripped = 0;
                let w = word(self);
                if let Some(new) = self.replace(&w) { end = copy(self, &new); }
            }
            if stripped != 0 { self.put(end - 1, stripped); }
        }
        let ends = |c: u8| b".?!:;".contains(&c);
        let last = self.get(end - 1);
        let before = if end - start > 1 { self.get(end - 2) } else { 0 };
        if (ends(last) && !(end - start > 1 && before.is_ascii_uppercase())) || (end - start > 1 && last == b'"' && ends(before)) { self.words_since_candidate = 0; self.candidate = true; }
        if !(ends(last) && end - start == 1) { self.event(Event::Word, start); }
        for i in start..end { let c = self.get(i); self.weight = self.weight.wrapping_add(weight_of(c)); }
        self.out = end;
        self.word_length = 0;
        true
    }
    fn replace(&self, word: &[u8]) -> Option<Vec<u8>> {
        let core = |c: &u8| c.is_ascii_alphabetic() || matches!(c, b'-' | b'\'' | b'.');
        let first = word.iter().position(core)?;
        let end = word[first..].iter().position(|c| !core(c)).map_or(word.len(), |n| first + n);
        if word[end..].iter().any(core) { return None; }
        let phones = self.lexicon.get(&word[first..end].to_ascii_uppercase())?;
        Some([&word[..first], b" \x10 ", phones, b" \x10 ", &word[end..]].concat())
    }

    fn reset_limits(&mut self) { self.weight_break = false; self.weight_cut = false; self.limit2 = false; self.limit1 = false; self.clause_seen = false; }
    /// Very long sentences are cut, best behind a comma.
    fn length_break(&mut self, c: u8) -> i32 {
        if c == 0 { self.reset_limits(); return 0; }
        if self.raw { return 0; }
        let consumed = self.cursor - self.text_start;
        if !self.limit1 { self.limit1 = SOURCE_LIMIT <= consumed; }
        else if matches!(c, b',' | b';' | b':') { self.clause_seen = true; }
        else {
            if matches!(c, b' ' | b'\t' | b'\n') && self.clause_seen { return 1; }
            self.clause_seen = false;
        }
        if !self.limit2 { self.limit2 = SOURCE_LIMIT <= consumed; } else if space_like(c) { return 2; }
        if !self.weight_break {
            self.weight_break = self.weight > 0x490;
            if self.weight_break { self.limit1 = true; self.limit2 = true; }
        } else if b",.!?;:".contains(&c) { return 3; }
        if !self.weight_cut { self.weight_cut = self.weight > 0x4A0; }
        else {
            if let Some(w) = self.word_start.filter(|_| self.word_index != 0) {
                while w < self.cursor { let before = self.cursor; self.back(); if self.cursor == before { break; } }
                self.out = self.word_index;
                return 4;
            }
            self.weight = 0;
            self.out = 0;
            self.reset_limits();
        }
        0
    }
}
