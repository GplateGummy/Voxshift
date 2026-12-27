//! Works out how a sentence is said: pronunciation, word kinds, phrases, stress.

use super::data::{Dictionaries, Prosody, Rules};
use super::prosody::assign_stress;
use super::rules::{Abort, Machine, Part, State, CELLS, EMPTY};

const SEPARATOR: u8 = 0x1D;
const POINT_OPEN: u8 = 0x1E;
const POINT_CLOSE: u8 = 0x1F;
const PHRASE_BREAK: u8 = 0x19;
const LAST: i32 = CELLS as i32 - 1;

pub struct Analyser<'a> { prosody: &'a Prosody, accents: Machine<'a>, phrasing: Machine<'a>, words: Machine<'a> }

impl<'a> Analyser<'a> {
    pub fn new(rules: &'a Rules, dictionaries: &'a Dictionaries, prosody: &'a Prosody) -> Result<Self, String> {
        let machine = |name: &str, part| rules.modules.get(name).map(|m| Machine::new(m, part, dictionaries)).ok_or_else(|| format!("The SAPI4 voice data has no rules {name}."));
        Ok(Analyser { prosody, accents: machine("A", Part::Accents)?, phrasing: machine("B", Part::Phrasing)?, words: machine("C", Part::Words)? })
    }
    /// From letters to sounds.
    pub fn transcribe(&mut self, st: &mut State) {
        clear_annotations(st);
        let (start, mut end) = (st.start, st.end);
        for c in start..=end { let v = st.t(1, c); st.set(2, c, v); for t in 3..=5 { st.set(t, c, b' '); } }
        self.words.begin(true);
        let _ = self.words.apply_group(st, 50, start, &mut end);
        if !self.words.failed {
            self.phrasing.begin(true);
            for g in [16, 6, 3] { let _ = self.phrasing.apply_group(st, g, start, &mut end); }
        }
        st.end = end;
        clear_annotations(st);
        st.transcribed = st.tiers[0][1..=end as usize].to_vec();
    }
    /// Stress, accents and connected speech. False when the sentence is too long for it.
    pub fn analyse(&mut self, st: &mut State) -> bool { self.try_analyse(st).unwrap_or(false) }
    fn try_analyse(&mut self, st: &mut State) -> Result<bool, Abort> {
        let m = &mut self.accents;
        m.begin(false);
        let (start, mut end) = (st.start, st.end);
        st.multiple_words = m.call(st, 5, start, &mut end)?;
        m.call(st, 10, start, &mut end)?;
        let several = st.multiple_words;
        assign_stress(self.prosody, st, start, end, several);
        m.call(st, 16, start, &mut end)?;
        st.end = end;
        Ok(!m.overflowed)
    }
}
fn clear_annotations(st: &mut State) { st.durations = [0; CELLS]; st.point_index = [0; CELLS]; st.points.clear(); }

// ---------------------------------------------------------------- accents

pub fn accents(m: &mut Machine, st: &mut State, number: usize, start: i32, end: &mut i32) -> Result<bool, Abort> {
    match number {
        // Spread the word kind over the whole word.
        3 => {
            let (mut tag, mut last) = (EMPTY, start);
            for c in start..=*end { if st.t(3, c) != EMPTY { tag = st.t(3, c); last = c; } else { st.set(3, c, tag); } }
            for c in start..last { st.set(3, c, tag); }
        }
        4 => for c in start..=*end { st.set(5, c, EMPTY); },
        11 => {
            annotation(st, start, *end);
            *end = start - 1;
        }
        12 => for c in start..*end {
            if matches!(st.t(1, c), b'"' | b'\'' | b'`' | b'G') && st.t(4, c) != EMPTY {
                let mut step = 1;
                while c + step < LAST && st.t(1, c + step) == EMPTY { step += 1; }
                let v = st.t(4, c);
                st.set(4, c + step, v);
            }
        },
        _ => { let g = if st.duration_style != 0 { 15 } else { 14 }; return m.call(st, g, start, end); }
    }
    Ok(true)
}

/// Lengths and pitches that the rules wrote behind a sound, between brackets.
fn annotation(st: &mut State, start: i32, end: i32) {
    let phone = start - 1;
    let mut inside = false;
    let mut segment = start + 1;
    if st.t(1, segment) == b']' { return; }
    while segment < end {
        let mut c = segment;
        while c < LAST {
            let code = st.t(1, c);
            if ((code == SEPARATOR || code == b']' || code == POINT_OPEN) && !inside) || c > end { break; }
            if code == POINT_OPEN { inside = true; }
            c += 1;
            if st.t(1, c) == POINT_CLOSE { inside = false; }
        }
        if c > segment {
            let code = st.t(1, segment);
            if code == POINT_OPEN || code == b'i' { pitch(st, phone, segment, c - 1); } else { duration(st, phone, segment, c - 1); }
        }
        if st.t(1, c) == POINT_OPEN { c -= 1; }
        c += 1;
        let current = st.t(1, c);
        if current == POINT_OPEN { inside = true; }
        segment = c;
        if current == b']' { break; }
    }
}
fn duration(st: &mut State, phone: i32, first: i32, last: i32) {
    let mut c = first;
    let (mut fixed, mut negative) = (true, false);
    if !st.t(1, c).is_ascii_digit() { fixed = false; negative = st.t(1, c) == b'-'; c += 1; }
    let mut sum = 0i32;
    for p in c..=last { sum = (st.t(1, p) as i32 - 48).wrapping_add(sum.wrapping_mul(10)); }
    let mut v = if negative { -(sum as i64) } else { sum as i64 }.clamp(-2700, 2700);
    if fixed { v += 3000; }
    if phone >= 1 { st.durations[phone as usize - 1] = v as i16; }
}
fn sign_of(c: u8) -> i32 { if c.is_ascii_digit() { 1 } else if c == b'-' { 3 } else { 2 } }
fn pitch(st: &mut State, phone: i32, first: i32, last: i32) {
    let mut c = first;
    if st.t(1, c) == b'i' { c += 1; }
    let mark = st.t(1, c);
    if mark != POINT_OPEN { st.set(5, phone, mark); return; }
    let mut p = c + 1;
    let mut sign = sign_of(st.t(1, c + 1));
    if sign > 1 { p = c + 2; }
    let mut code = st.t(1, p);
    let mut time = 0i32;
    let mut digit;
    loop {
        digit = p;
        time = (code as i32 - 48).wrapping_add(time.wrapping_mul(10));
        code = st.t(1, digit + 1);
        if code == SEPARATOR { break; }
        p = digit + 1;
        if digit + 1 >= last || p >= LAST { break; }
    }
    if sign == 3 { time = time.wrapping_neg(); }
    p = digit + 2;
    sign = sign_of(st.t(1, p));
    if sign > 1 { p = digit + 3; }
    code = st.t(1, p);
    let mut v = 0i32;
    loop {
        p += 1;
        v = (code as i32 - 48).wrapping_add(v.wrapping_mul(10));
        code = st.t(1, p);
        if code == POINT_CLOSE || p >= last || p >= LAST { break; }
    }
    if sign == 3 { v = v.wrapping_neg(); }
    if st.points.len() < 0x280 {
        st.points.push((time, v.max(1) as i16));
        if phone >= 1 { st.point_index[phone as usize - 1] = st.points.len() as i16; }
    }
}

// ---------------------------------------------------------------- phrases

fn clause_end(c: u8) -> bool { matches!(c, b',' | b'.' | b';' | b'?' | b'!' | b':' | b'#' | PHRASE_BREAK) }
fn phrase_end(c: u8) -> bool { clause_end(c) || c == b'(' || c == b')' }

/// These procedures count the cells from 0 instead of from 1.
struct Rows<'s>(&'s mut State);
impl Rows<'_> {
    fn at(&self, tier: usize, i: i32) -> u8 { self.0.t(tier, i + 1) }
    fn set(&mut self, tier: usize, i: i32, v: u8) { self.0.set(tier, i + 1, v); }
    fn words(&self, first: i32, stop: i32) -> i16 { (first..stop).map(|i| match self.at(1, i) { b' ' => 1, 0x11 => -1, _ => 0 }).sum::<i32>() as i16 }
    fn copy_4_to_1(&mut self, start: i32, end: i32) { for i in start - 1..end { let v = self.at(4, i); self.set(1, i, v); } }
}

pub fn phrasing(m: &mut Machine, st: &mut State, number: usize, start: i32, end: &mut i32) -> Result<bool, Abort> {
    match number {
        4 => subject_breaks(Rows(st), start, *end),
        5 => phrase_breaks(Rows(st), start, *end),
        7 => Rows(st).copy_4_to_1(start, *end),
        _ => return part_of_speech(m, st, start, end),
    }
    Ok(true)
}

/// A short break between a long subject and its verb.
fn subject_breaks(mut r: Rows, start: i32, end: i32) {
    for i in start - 1..end {
        if r.at(4, i) != b'V' || r.at(3, i) == b'S' { continue; }
        let mut left = i - 1;
        loop {
            let c = r.at(4, left);
            if (c != b' ' && c != EMPTY) || left <= start - 1 || matches!(r.at(3, left), b'P' | b'S') || clause_end(r.at(1, left)) { break; }
            left -= 1;
        }
        let before = r.words(left, i);
        let mut right = i + 1;
        while right < end && !clause_end(r.at(1, right)) { right += 1; }
        let after = r.words(i, right);
        let mut verb = i;
        if r.at(1, i - 1) == EMPTY { while verb > start { verb -= 1; if r.at(1, verb - 1) != EMPTY { break; } } }
        if r.at(1, verb - 1) == b' ' && r.at(4, left) == b'N' && before >= 3 && after >= 3 { r.set(1, verb - 1, PHRASE_BREAK); }
    }
}
/// Breaks before prepositions, when there are enough words around them.
fn phrase_breaks(mut r: Rows, start: i32, end: i32) {
    for i in start..end - 1 { if r.at(1, i) == b'?' && r.at(1, i + 1) != b' ' { r.set(1, i, b'%'); } }
    let mut i = start;
    while i < end {
        if r.at(1, i) != b'B' || r.at(4, i - 1) != b'P' { i += 1; continue; }
        let mut verb = false;
        let mut left = i - 2;
        while left > start - 1 && !phrase_end(r.at(1, left)) { left -= 1; }
        let chunk = if r.at(1, left + 1) == b' ' { left + 2 } else { left };
        let before = r.words(chunk, i);
        let mut right = left + 1;
        while right < end && !phrase_end(r.at(1, right)) { right += 1; }
        let after = r.words(i, right);
        let mut words = 0;
        let mut back = i - 1;
        while back >= chunk && words < 3 {
            if r.at(1, back) == b' ' { words += 1; }
            if matches!(r.at(3, back), b'V' | b'v' | b'R' | b'r' | b'x' | b'X' | b'M') { verb = true; }
            back -= 1;
        }
        if r.at(1, i - 2) == b' ' && !verb && before >= 2 && after >= 3 {
            r.set(1, i - 2, PHRASE_BREAK);
            let mut p = i + 1;
            words = 0;
            loop {
                if r.at(1, p) == b' ' { words += 1; }
                p += 1;
                if words >= 3 || p >= LAST { break; }
            }
            i = p - 1;
        }
        i += 1;
    }
    for i in start..end - 1 { if r.at(1, i) == b'%' { r.set(1, i, b'?'); } }
    for i in (start + 1..=end - 2).rev() {
        if r.at(4, i) != b'N' || i - 2 <= start { continue; }
        let limit = start - 1;
        let word_end = |c: u8| c == b' ' || c == PHRASE_BREAK;
        let mut p = i;
        if i > limit { while !word_end(r.at(1, p)) { p -= 1; if p <= limit { break; } } }
        loop { p -= 1; if p <= limit || word_end(r.at(1, p)) { break; } }
        p += 1;
        if r.at(1, p) == b'G' { p += 1; }
        if r.at(3, p) == b'X' && r.at(4, p) == b'V' { r.set(4, i, EMPTY); r.set(4, i - 1, EMPTY); }
    }
}
/// `\Prt="N"\` before a word chooses how it is said, like "record".
fn part_of_speech(m: &mut Machine, st: &mut State, start: i32, end: &mut i32) -> Result<bool, Abort> {
    let stop = *end;
    let mut r = Rows(st);
    let mut i = start - 1;
    while i < stop && r.at(3, i) != 0x11 { i += 1; }
    while i < stop && r.at(3, i) != b'@' { i += 1; }
    loop { i += 1; if !(i < stop && r.at(3, i) == EMPTY) { break; } }
    let tag = r.at(3, i);
    i += 2;
    let mut target = i;
    while target < stop && matches!(r.at(3, target), b' ' | EMPTY) { target += 1; }
    if target >= stop { target = i; }
    if tag == b'@' {
        if r.at(3, target) == b'H' {
            let mut limit = target;
            while !matches!(r.at(4, limit), b'&' | b' ') { limit += 1; }
            while r.at(4, limit) == EMPTY { limit += 1; }
            if limit > target { r.copy_4_to_1(target, limit); }
        }
        return Ok(true);
    }
    fn write(r: &mut Rows, target: i32, tag: u8, end: i32) -> Result<bool, Abort> {
        r.set(3, target, tag);
        for p in target + 1..end { r.set(3, p, EMPTY); }
        Ok(true)
    }
    if r.at(3, target) != b'H' { return write(&mut r, target, tag, *end); }
    let mut digit = target;
    loop { digit += 1; if !(digit < stop && r.at(3, digit) == EMPTY) { break; } }
    let resolve = match r.at(3, digit) {
        b'0' => {
            if tag == b'1' { r.set(3, target, EMPTY); r.set(3, digit, EMPTY); return Ok(true); }
            let mut s = digit + 1;
            while s < stop && r.at(3, s) != tag && !(r.at(3, s) == b'v' && tag == b'V') { s += 1; }
            if s != stop {
                r.set(3, target - 1, tag);
                for p in target..*end { r.set(3, p, EMPTY); }
                return write(&mut r, target, tag, *end);
            }
            m.call(r.0, 9, target, end)?;
            if tag == b'2' { return Ok(true); }
            return write(&mut r, target, tag, *end);
        }
        b'1' | b'2' | b'3' | b'8' => tag == b'N',
        b'4' => tag == b'J' || tag == b'N',
        b'5' | b'6' => tag == b'J',
        b'7' => tag == b'R',
        _ => false,
    };
    if resolve { m.call(r.0, 9, target, end)?; return Ok(true); }
    write(&mut r, target, tag, *end)
}
