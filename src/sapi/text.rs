//! Prepares written text: tags, special signs, addresses, and where sentences end.

use super::data::Text;

const ESCAPE: u8 = 0x1B;
const NAME_LIMIT: usize = 99;
const TOKEN_SIZE: usize = 0x50;
const ADDRESS_ON: &[u8] = b"\x1b[addr] ";
const ADDRESS_OFF: &[u8] = b"\x1b[\\addr] ";

fn at(t: &[u8], i: usize) -> u8 { t.get(i).copied().unwrap_or(0) }
/// How Windows compares names with code page 1252.
fn key(name: &[u8]) -> Vec<u8> { name.iter().flat_map(|c| match c { 0xAD => vec![], 0xDF => b"ss".to_vec(), c => vec![c.to_ascii_lowercase()] }).collect() }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Character, Word, Mark, Pause, Pitch, Reset, Speed, Volume, TransplantOffset, TransplantEnd, Transplant }
/// A tag that was found in the text. The text only keeps its number.
#[derive(Clone, Debug)]
pub struct Control { pub kind: Kind, pub value: Vec<u8> }
pub struct Prepared { pub one_character: bool, pub controls: Vec<Control>, pub text: Vec<u8> }

pub fn prepare(t: &Text, text: &str, o: &super::Options) -> Prepared {
    let ansi: Vec<u8> = text.encode_utf16().take_while(|u| *u != 0).map(|u| t.best_fit.get(&u).copied().unwrap_or(b'?')).collect();
    let one_character = ansi.len() == 1;
    let mut s = Scanner { t, controls: vec![], out: vec![], formatted: vec![] };
    s.scan(&ansi, o);
    let joined = join_lines(&s.out);
    let rewritten = Special { t, one_character, memory: vec![] }.rewrite(&joined);
    Prepared { one_character, controls: s.controls, text: split_sentences(t, rewritten.as_deref().unwrap_or(&joined)) }
}
/// A pitch change starts a new part. Gives each part with its pitch.
pub fn segments(text: &[u8]) -> Vec<(Option<Vec<u8>>, Vec<u8>)> {
    let mut out = vec![];
    let mut pitch = None;
    let mut start = 0;
    while let Some(i) = text[start..].windows(2).position(|w| w == b"\x1bI").map(|i| i + start) {
        out.push((pitch, text[start..i].to_vec()));
        let end = text[i + 2..].iter().position(|c| *c == b' ').map_or(text.len(), |e| e + i + 2);
        pitch = Some(text[i + 2..end].to_vec());
        start = (end + 1).min(text.len());
    }
    out.push((pitch, text[start..].to_vec()));
    out
}

// ---------------------------------------------------------------- tags

#[derive(Clone, Copy, PartialEq, Debug)]
enum Token { Chr, Ctx, Emp, Mrk, Pau, Pit, Prt, Rst, Spd, Vol, Btp, Equals, Comma, Quoted, Unknown, Number(u32), Backslash, End, Sign }
struct Cursor<'a> { t: &'a [u8], at: usize }
impl Cursor<'_> {
    fn peek(&self, n: usize) -> u8 { at(self.t, self.at + n) }
    fn next(&mut self) -> Token { self.next_quoted(TOKEN_SIZE).0 }
    fn next_quoted(&mut self, size: usize) -> (Token, Vec<u8>) {
        let c = self.peek(0);
        if c.is_ascii_digit() {
            let mut v = 0u32;
            while self.peek(0).is_ascii_digit() { v = v.wrapping_mul(10).wrapping_add((self.peek(0) - b'0') as u32); self.at += 1; }
            return (Token::Number(v), vec![]);
        }
        let sign = match c { b',' => Token::Comma, b'=' => Token::Equals, b'\\' => Token::Backslash, b':' | b';' | b'<' => Token::Sign, _ => Token::End };
        if sign != Token::End { self.at += 1; return (sign, vec![]); }
        match c { b'"' => self.quoted(size), b'{' => (self.braced(size), vec![]), _ => (self.word(size), vec![]) }
    }
    fn word(&mut self, size: usize) -> Token {
        let mut w = vec![];
        for _ in 0..size {
            let c = self.peek(0);
            if c == 0 { return Token::End; }
            if matches!(c, b',' | b':' | b';' | b'=' | b'\\') {
                return match key(&w).as_slice() {
                    b"chr" => Token::Chr, b"ctx" => Token::Ctx, b"emp" => Token::Emp, b"mrk" => Token::Mrk, b"pau" => Token::Pau, b"pit" => Token::Pit, b"prt" => Token::Prt, b"rst" => Token::Rst,
                    b"spd" => Token::Spd, b"vol" => Token::Vol, b"btp" | b"tp" => Token::Btp, _ => Token::Unknown,
                };
            }
            w.push(c);
            self.at += 1;
        }
        Token::End
    }
    fn quoted(&mut self, size: usize) -> (Token, Vec<u8>) {
        let mut v = vec![b'"'];
        self.at += 1;
        for _ in 1..size {
            let c = self.peek(0);
            if c == 0 { break; }
            if c == b'"' { self.at += 1; v.push(c); return (Token::Quoted, v); }
            if c == b'\\' { if self.peek(1) != b'\\' { break; } self.at += 1; }
            v.push(self.peek(0));
            self.at += 1;
        }
        (Token::End, vec![])
    }
    fn braced(&mut self, size: usize) -> Token {
        for _ in 1..size {
            let c = self.peek(0);
            if c == 0 || c == b'\\' { return Token::End; }
            if c == b'}' { return Token::Unknown; }
            self.at += 1;
        }
        Token::End
    }
    fn skip_past_end(&mut self) { while self.peek(0) != b'\\' && self.peek(0) != 0 { self.at += 1; } if self.peek(0) != 0 { self.at += 1; } }
}

/// Reads "=123", "=0x7B" or "=0173".
fn scan_integer(t: &[u8], from: usize) -> Option<i32> {
    if at(t, from) != b'=' { return None; }
    let mut i = from + 1;
    while matches!(at(t, i), b' ' | b'\t'..=b'\r') { i += 1; }
    let negative = at(t, i) == b'-';
    if matches!(at(t, i), b'+' | b'-') { i += 1; }
    let (mut base, mut digits) = (10, 0);
    if at(t, i) == b'0' {
        i += 1;
        if matches!(at(t, i), b'x' | b'X') { i += 1; base = 16; } else { base = 8; digits = 1; }
    }
    let mut v = 0u32;
    while let Some(d) = (at(t, i) as char).to_digit(base) { v = v.wrapping_mul(base).wrapping_add(d); digits += 1; i += 1; }
    (digits > 0).then_some(if negative { v.wrapping_neg() } else { v } as i32)
}

struct Scanner<'a> { t: &'a Text, controls: Vec<Control>, out: Vec<u8>, formatted: Vec<u8> }
impl Scanner<'_> {
    fn write(&mut self, s: &[u8]) { self.formatted = s.to_vec(); self.out.extend(s); }
    fn control(&mut self, kind: Kind, value: &[u8]) {
        self.controls.push(Control { kind, value: value.to_vec() });
        let n = self.controls.len() - 1;
        self.write(format!("\x1bN{n} ").as_bytes());
    }
    fn number(&mut self, kind: Kind, v: u32) { self.control(kind, v.to_string().as_bytes()); }

    fn scan(&mut self, ansi: &[u8], o: &super::Options) {
        let mut text: Vec<u8> = ansi.iter().map(|c| if *c == ESCAPE { b' ' } else { *c }).collect();
        let end = text.len();
        // Spaces outside of tags become 0, so that a tag can't run on over them.
        let mut inside = false;
        for c in &mut text { if *c == b'\\' { if o.tags { inside = !inside; } } else if matches!(*c, b' ' | b'\t' | b'\n') && !inside { *c = 0; } }
        text.push(0);
        self.out.extend(if o.careful { b"\x1bAP " } else { b"\x1bAF " });
        let mut address = o.address;
        if address { self.write(ADDRESS_ON); }
        let mut quoted_limit = TOKEN_SIZE;
        let mut in_word = false;
        let mut pending: Option<i64> = None;
        let mut p = 0;
        while p < end {
            if text[p] == 0 { text[p] = if p > 0 && text[p - 1] == b'\r' { b'\n' } else { b' ' }; }
            if pending.is_some_and(|e| e <= p as i64) { self.number(Kind::TransplantEnd, 0); pending = None; }
            let c = text[p];
            if c != b'\\' || !o.tags {
                match c { b' ' | b'\n' => in_word = false, b'\t' | b'\r' => {} _ if !in_word => { in_word = true; self.number(Kind::Word, 2 * p as u32); } _ => {} }
                self.out.push(c);
                p += 1;
                continue;
            }
            in_word = false;
            let mut k = Cursor { t: &text, at: p + 1 };
            let tag = k.next();
            let mut skip = true;
            match tag {
                Token::Ctx | Token::Prt => {
                    if k.next() == Token::Equals {
                        let (second, value) = k.next_quoted(quoted_limit);
                        if second == Token::Quoted && k.next() == Token::Backslash {
                            skip = false;
                            if tag == Token::Ctx { address = self.context(&value, address); } else { self.part_of_speech(&value); }
                        }
                    }
                }
                Token::Chr => {
                    self.control(Kind::Character, b"\"Normal\"");
                    if k.next() == Token::Equals {
                        loop {
                            let (kind, value) = k.next_quoted(quoted_limit);
                            if kind != Token::Quoted { break; }
                            self.control(Kind::Character, &value);
                            match k.next() { Token::Backslash => { skip = false; break; } Token::Comma => {} _ => break }
                        }
                    }
                }
                Token::Emp => self.out.extend(b"\x1b\" "),
                Token::Mrk | Token::Pau | Token::Pit | Token::Spd | Token::Vol => {
                    if k.next() == Token::Equals {
                        if let Token::Number(v) = k.next_quoted(4).0 {
                            if k.next() == Token::Backslash {
                                skip = false;
                                let kind = match tag { Token::Mrk => Kind::Mark, Token::Pau => Kind::Pause, Token::Pit => Kind::Pitch, Token::Spd => Kind::Speed, _ => Kind::Volume };
                                if kind == Kind::Pause { self.write(format!("\x1bH{v} ").as_bytes()); }
                                if kind == Kind::Pitch { self.write(format!("\x1bI{v} ").as_bytes()); }
                                self.number(kind, v);
                            }
                        }
                    }
                }
                Token::Rst => {
                    if address { self.write(ADDRESS_OFF); }
                    address = false;
                    self.out.extend(b"\x1bI0 ");
                    self.number(Kind::Reset, 0);
                }
                Token::Btp => {
                    skip = false;
                    if pending.take().is_some() { self.number(Kind::TransplantEnd, 0); }
                    let closing = text[k.at..].iter().position(|c| *c == 0 || *c == b'\\').map(|i| k.at + i).filter(|i| text[*i] == b'\\');
                    match (closing, scan_integer(&text, k.at)) {
                        (None, _) => k.at = end,
                        (Some(c), None) => k.at = c + 1,
                        (Some(c), Some(amount)) => {
                            self.number(Kind::TransplantOffset, (k.at as i32 * -2) as u32);
                            quoted_limit = quoted_limit.max(c + 1 - k.at);
                            self.control(Kind::Transplant, &text[k.at..c]);
                            pending = Some(c as i64 + 1 + amount as i64);
                            k.at = c + 1;
                        }
                    }
                }
                Token::Backslash => { skip = false; in_word = true; self.number(Kind::Word, 2 * k.at as u32); self.out.push(b'\\'); }
                _ => {}
            }
            if skip { k.skip_past_end(); }
            p = k.at;
        }
        if address { self.out.extend(ADDRESS_OFF); }
    }
    fn context(&mut self, name: &[u8], address: bool) -> bool {
        let Some((_, v)) = self.t.contexts.iter().find(|(n, _)| key(n) == key(name)) else { return address };
        let wanted = *v == 2;
        if wanted && !address { self.write(ADDRESS_ON); }
        if !wanted && address { self.write(ADDRESS_OFF); }
        wanted
    }
    fn part_of_speech(&mut self, value: &[u8]) {
        if let Some((_, e)) = self.t.parts_of_speech.iter().find(|(v, _)| key(v) == key(value)) { self.formatted = e.clone(); }
        self.out.extend(&self.formatted);
    }
}

/// One line break is only a space. Two are the end of a paragraph.
fn join_lines(tagged: &[u8]) -> Vec<u8> {
    let mut t = [tagged, &[0, 0]].concat();
    let mut i = 0;
    while t[i] != 0 {
        if t[i] == b'\n' { t[i] = b'\r'; if t[i + 1] == b'\r' { t[i + 1] = b'\n'; i += 1; } } else if t[i] == b'\r' && t[i + 1] == b'\n' { i += 1; }
        i += 1;
    }
    let mut seen = false;
    let mut pending: Option<usize> = None;
    i = 0;
    while t[i] != 0 {
        match t[i] {
            b'\t' | b' ' => {}
            b'\n' => t[i] = b' ',
            b'\r' => if seen { t[i] = b' '; pending = None; } else { seen = true; pending = Some(i); },
            ESCAPE => { while !matches!(t[i], b' ' | b'\t' | b'\r' | b'\n' | 0x1A | 0) { i += 1; } if t[i] == 0 { i -= 1; } }
            _ => { if let Some(p) = pending.take() { t[p] = b' '; } seen = false; }
        }
        i += 1;
    }
    t.truncate(t.iter().position(|c| *c == 0).unwrap_or(t.len()));
    t
}

// ---------------------------------------------------------------- special signs

const RECORD: usize = 201;
const WORDS: usize = 101;

/// The text before, inside and behind the signs around a word.
fn split_punctuation(t: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let first = t.iter().position(|c| c.is_ascii_alphanumeric()).filter(|i| *i <= NAME_LIMIT)?;
    let last = t.iter().rposition(|c| c.is_ascii_alphanumeric())?;
    if t.len() - 1 - last > NAME_LIMIT { return None; }
    Some((&t[..first], &t[first..=last], &t[last + 1..]))
}
/// Says smileys, web addresses and single signs in words. The original keeps the
/// pieces in records of 201 bytes, and long pieces run on into the next one.
struct Special<'a> { t: &'a Text, one_character: bool, memory: Vec<u8> }
impl Special<'_> {
    fn write(&mut self, offset: usize, data: &[u8]) {
        if offset >= self.memory.len() { return; }
        let n = (data.len() + 1).min(self.memory.len() - offset);
        let room = &mut self.memory[offset..offset + n];
        for (i, r) in room.iter_mut().enumerate() { *r = at(data, i); }
    }
    fn string(&self, offset: usize) -> &[u8] {
        let d = self.memory.get(offset..).unwrap_or(&[]);
        &d[..d.iter().position(|c| *c == 0).unwrap_or(d.len())]
    }
    fn name(&self, c: u8) -> &[u8] { &self.t.character_names[c as usize] }
    fn rewrite(mut self, joined: &[u8]) -> Option<Vec<u8>> {
        let count = joined.len() >> 1;
        if count == 0 { return None; }
        self.memory = vec![0; count * RECORD];
        let t = [joined, &[0]].concat();
        let (mut p, mut record) = (0, 0);
        while t[p] != 0 {
            while t[p] == b' ' { p += 1; }
            if t[p] != ESCAPE { return None; }
            let mut escapes = vec![];
            while t[p] == ESCAPE {
                let mut end = p;
                while t[end] != b' ' { if t[end] == 0 { return None; } end += 1; }
                escapes.extend(&t[p..end]);
                p = end;
                loop { escapes.push(b' '); p += 1; if t[p] != b' ' { break; } }
                if escapes.len() > 100 { return None; }
            }
            self.write(record * RECORD, &escapes);
            let mut words = vec![];
            while t[p] != ESCAPE && t[p] != 0 { words.push(t[p]); if words.len() > NAME_LIMIT { return None; } p += 1; }
            self.write(record * RECORD + WORDS, &words);
            if t[p] == 0 { break; }
            record += 1;
        }
        let mut changed = false;
        for r in 0..=record { if self.record(r * RECORD) { if let Some(b) = self.memory.get_mut(r * RECORD + 100) { *b = 0; } changed = true; } }
        changed.then(|| (0..=record).flat_map(|r| [self.string(r * RECORD), self.string(r * RECORD + WORDS)].concat()).collect())
    }
    fn record(&mut self, offset: usize) -> bool {
        let t = self.string(offset + WORDS).to_vec();
        if t.is_empty() { return false; }
        let new = if self.one_character { Some([b" ", self.name(t[0]), b" "].concat()) } else {
            emoticon(&t).or_else(|| self.clean(&t)).or_else(|| self.address(&t)).or_else(|| thousands(&t)).or_else(|| plus_signs(&t))
        };
        if let Some(n) = &new { self.write(offset + WORDS, n); }
        new.is_some()
    }
    fn tilde(&self, t: &[u8]) -> Option<Vec<u8>> {
        let start = t.iter().position(|c| *c != b' ')?;
        let word = if at(t, start + 1).is_ascii_digit() { if 13 + 5 + t.len() > NAME_LIMIT { return None; } b"approximately" } else { self.name(t[start]) };
        if word.is_empty() { return None; }
        let rest = t.iter().position(|c| *c != b'~' && *c != b' ').unwrap_or(t.len());
        Some([b" ", word, b" ", &t[rest..]].concat())
    }
    fn clean(&self, t: &[u8]) -> Option<Vec<u8>> {
        let start = t.iter().position(|c| *c != b' ')?;
        let mut last = t.len() - 1;
        while start < last && (t[last] == b' ' || t[last] == b'\r') { last -= 1; }
        if last - start == 2 && t[start] == b'"' && t[start + 2] == b'"' && ((t[start + 1] > 0x20 && t[start + 1] < 0x41) || t[start + 1] > 0x7D) {
            let n = self.name(t[start + 1]);
            return (n.len() + 2 <= NAME_LIMIT).then(|| [n, b" "].concat());
        }
        if t[start] == b'~' { return self.tilde(t); }
        if t[start..].contains(&b'*') {
            if t.len() > 0x62 { return None; }
            let (lead, core, trail) = split_punctuation(t)?;
            if lead.iter().any(|c| *c != b'*' && *c != b' ') || core.iter().any(|c| !c.is_ascii_alphabetic() && *c != b'\'') { return None; }
            return Some([lead, b" ", core, b" ", trail].concat());
        }
        let mut out = vec![];
        let mut changed = false;
        for &c in &t[start..] {
            if (c < 0x80 && c != b'\\' && c != b'_') || matches!(c, 0xA0 | 0x91..=0x94 | 0xAB | 0xBB) {
                let mut n = match c { 0xA0 => b' ', 0x91 | 0x92 => b'\'', 0x93 | 0x94 => b'"', c => c };
                if !(0x20..=0x7F).contains(&n) && !matches!(n, b'\n' | b'\r' | ESCAPE) { n = b' '; }
                changed |= n != c;
                out.push(n);
                if out.len() > 100 { return None; }
            } else {
                let f = self.t.accent_folding[c as usize];
                if c > 0x7F && f != 0 { out.push(f); } else { out.push(b' '); out.extend(self.name(c)); out.push(b' '); if out.len() > NAME_LIMIT { return None; } }
                changed = true;
            }
        }
        (changed && out.len() <= 100).then_some(out)
    }
    fn address(&self, t: &[u8]) -> Option<Vec<u8>> {
        if t.len() >= NAME_LIMIT { return None; }
        let (lead, core, mut trail) = split_punctuation(t)?;
        let (mut dots, mut last_dot, mut special, mut letters) = (0, None, false, false);
        for (i, c) in core.iter().enumerate() {
            if *c == b'.' { dots += 1; last_dot = Some(i); } else if !c.is_ascii_alphanumeric() { special = true; }
            if c.is_ascii_alphabetic() { letters = true; }
            if *c == b' ' { dots = 0; break; }
        }
        if let Some(d) = last_dot.filter(|_| dots == 1 && (!special || !letters)) {
            let rest = &core[d + 1..];
            let count = rest.iter().take_while(|c| c.is_ascii_alphabetic()).count();
            if count < rest.len() { dots = 0; }
            if count == 3 { special = true; } else { letters = false; }
        }
        if dots == 0 || (dots == 1 && (!special || !letters)) { return None; }
        let mut out = vec![b' '];
        out.extend(if lead == b"<" { b"left angle bracket " } else { lead });
        let say = |part: &[u8], separator: u8| {
            let p: &[u8] = if part.len() == 1 && !part[0].is_ascii_digit() { self.name(part[0]) } else if part == b"edu" { b"ee dee yuu" } else { part };
            let s: &[u8] = match separator { b'.' => b" dot ", b'-' => b" dash ", b':' => b" colon ", b'/' => b" slash ", b'@' => b" at ", _ => b"" };
            [p, s].concat()
        };
        let mut part = vec![];
        for (i, &c) in core.iter().enumerate() {
            if c == b'.' && matches!(at(core, i + 1), b' ' | b'\n' | b'\r') { out.extend(say(&part, 0)); out.push(b','); part.clear(); }
            else if matches!(c, b'.' | b'-' | b'/' | b':' | b'<' | b'>' | b'@') { out.extend(say(&part, c)); if out.len() >= WORDS { return None; } part.clear(); }
            else if c != b' ' { part.push(c); }
        }
        out.extend(say(&part, 0));
        if trail.first() == Some(&b'>') { if trail.len() == 1 { trail = b"right angle bracket"; } else { out.extend(b"right angle bracket "); trail = &trail[1..]; } }
        out.extend(trail);
        Some(out)
    }
}
fn emoticon(t: &[u8]) -> Option<Vec<u8>> {
    let (mut eyes, mut mouth) = (0, 0);
    let (mut before, mut after) = (vec![], vec![]);
    for &c in t {
        if eyes == 0 { if c == b':' || c == b';' { eyes = c; continue; } before.push(c); }
        else if mouth != 0 { after.push(c); }
        else if c == b'(' || c == b')' { mouth = c; }
        else if c != b'-' { before.push(c); eyes = 0; }
        if before.len() > 33 || after.len() > 33 { return None; }
    }
    if mouth == 0 { return None; }
    before.extend(b" (");
    if eyes == b';' { before.extend(b"winking "); }
    before.extend(if mouth == b')' { b"smiley face ".as_slice() } else { b"frowning face " });
    before.push(b')');
    before.extend(after);
    Some(before)
}
/// "3500" is said like "3,500", but not when it could be a year.
fn thousands(t: &[u8]) -> Option<Vec<u8>> {
    if t.len() >= NAME_LIMIT { return None; }
    let (lead, core, trail) = split_punctuation(t)?;
    let digits = &core[..core.iter().position(|c| matches!(c, b' ' | b'\n' | b'\r')).unwrap_or(core.len())];
    if digits.len() != 4 || !digits.iter().all(u8::is_ascii_digit) { return None; }
    let v = digits.iter().fold(0, |v, d| v * 10 + (d - b'0') as i32);
    if v > 1491 && v < 2100 { return None; }
    Some([lead, &digits[..1], b",", &digits[1..], b" ", trail].concat())
}
fn plus_signs(t: &[u8]) -> Option<Vec<u8>> {
    if t.len() >= NAME_LIMIT { return None; }
    let (lead, core, trail) = split_punctuation(t)?;
    if core.iter().any(|c| !c.is_ascii_alphanumeric() && !matches!(c, b'+' | b'\n' | b'\r')) { return None; }
    let spaced: Vec<u8> = core.iter().flat_map(|c| if *c == b'+' { b" + ".to_vec() } else { vec![*c] }).collect();
    (spaced.len() <= NAME_LIMIT).then(|| [lead, &spaced, trail].concat())
}

// ---------------------------------------------------------------- sentences

#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
enum T { None, Gap, Word, Abbreviation, Title, Ellipsis, SpacedEllipsis, GroupBegin, GroupEnd, End, Quote, OtherSign, Other, ParagraphEnd, EndOfText, Smiley }
#[derive(Clone, Copy, PartialEq, Debug)]
struct Tok { kind: T, start: usize, length: usize }
const CONSONANT: u8 = 1;
const VOWEL: u8 = 2;
const DIGIT: u8 = 3;
const PERIOD: u8 = 6;
const SPACE: u8 = 7;
const APOSTROPHE: u8 = 8;
const OPEN_GUILLEMET: u8 = 12;
const SHUT_GUILLEMET: u8 = 13;

fn split_sentences(t: &Text, text: &[u8]) -> Vec<u8> {
    let mut out = vec![];
    let mut p = 0;
    while p < text.len() {
        let n = match (Breaker { t, text: &text[p..], at: 0, next: 0, pending: None }).sentence() { 0 => text.len() - p, n => n };
        out.extend(text[p..p + n].iter().map(|c| if matches!(c, b'\r' | b'\n') { b' ' } else { *c }));
        out.extend(b" \r\n");
        p += n;
    }
    out
}

#[derive(Clone, Copy)]
struct Brackets { overflow: bool, top: i32, starts: [usize; 51] }
impl Brackets {
    fn update(&mut self, c: u8, start: usize) {
        if self.overflow { return; }
        let kind = match c { b'(' | b')' => 0, b'[' | b']' => 2, b'{' | b'}' => 1, _ => return };
        if matches!(c, b')' | b']' | b'}') { if self.top >= 0 { self.top -= 1; } return; }
        self.top += 1;
        if self.top > 50 { self.overflow = true; return; }
        if self.top == 50 { self.starts[0] = kind; }
        self.starts[self.top as usize] = start;
    }
    fn top(&self) -> Option<usize> { (!self.overflow && self.top >= 0).then(|| self.starts[self.top as usize]) }
}
#[derive(Clone, Copy, Default)]
struct Quotes { double: i32, single: i32, guillemet: i32 }
impl Quotes {
    fn normalise(&mut self) { self.double = self.double.max(0); self.guillemet = self.guillemet.max(0); self.single = self.single.max(0); }
    fn open(&self) -> bool { self.double > 0 || self.guillemet > 0 }
}

struct Breaker<'a> { t: &'a Text, text: &'a [u8], at: usize, next: usize, pending: Option<Tok> }
impl Breaker<'_> {
    fn raw(&self, i: usize) -> u8 { at(self.text, i) }
    fn class(&self, c: u8) -> u8 { self.t.sentence_classes[c as usize] }
    fn class_at(&self, i: usize) -> u8 { if i < self.text.len() { self.class(self.text[i]) } else { 0 } }
    fn token(&mut self) -> Tok { if let Some(t) = self.pending { return t; } let t = self.scan(); self.pending = Some(t); t }
    fn accept(&mut self) { self.at = self.next; self.pending = None; }

    fn smiley(&self, start: usize) -> usize {
        let mut i = start;
        if matches!(self.raw(i), b'>' | b'}') { i += 1; }
        if b":;8%".contains(&self.raw(i)) && b"-^".contains(&self.raw(i + 1)) && b")(>IOo0".contains(&self.raw(i + 2)) { i - start + 3 } else { 0 }
    }
    fn scan(&mut self) -> Tok {
        let start = self.at;
        self.next = start;
        if start == self.text.len() { return Tok { kind: T::EndOfText, start, length: 0 }; }
        let class = self.class_at(start);
        if class == 17 { self.next = start + 1; return Tok { kind: T::ParagraphEnd, start, length: 1 }; }
        let n = self.smiley(start);
        if n != 0 { self.next = start + n; return Tok { kind: T::Smiley, start, length: n }; }
        match class {
            SPACE => {
                let mut p = start + 1;
                let mut escape = 0;
                while p < self.text.len() {
                    if self.class_at(p) != SPACE {
                        if self.text[p] != ESCAPE { break; }
                        escape = 1;
                        loop { escape += 1; p += 1; if self.class(self.raw(p)) == SPACE || p >= self.text.len() { break; } }
                    }
                    p += 1;
                }
                self.next = p;
                Tok { kind: T::Gap, start, length: (p - start).wrapping_sub(escape) }
            }
            PERIOD => self.periods(start),
            CONSONANT | VOWEL | DIGIT => self.word(start),
            c => {
                self.next = start + 1;
                let kind = match c { 15 => T::Ellipsis, 4 | 5 => T::End, 10 => T::GroupBegin, 11 => T::GroupEnd, 8 | 9 | 12 | 13 => T::Quote, 14 => T::OtherSign, _ => T::Other };
                Tok { kind, start, length: 1 }
            }
        }
    }
    fn periods(&mut self, start: usize) -> Tok {
        let mut accepted = start + 1;
        let mut p = start + 1;
        let mut state = 1;
        while state > 0 {
            let class = self.class_at(p);
            match state {
                1 => match class { PERIOD => { state = 2; p += 1; } SPACE => { p += 1; state = 3; } _ => state = -1 },
                2 => if p - start > 2 { accepted = p; state = -1; } else if class != PERIOD { state = -1; } else { p += 1; },
                3 => if class != PERIOD { state = -1; } else { state = 4; p += 1; },
                _ => {
                    match (p - start) >> 1 { 2 | 4 => accepted = p, 6 => { accepted = p; break; } _ => {} }
                    if class == SPACE { p += 1; state = 3; } else { state = -1; }
                }
            }
        }
        self.next = accepted;
        let length = accepted - start;
        Tok { kind: match length { 1 => T::End, 3 => T::Ellipsis, _ => T::SpacedEllipsis }, start, length }
    }
    fn word(&mut self, start: usize) -> Tok {
        let mut p = start;
        let mut state = 0;
        while state >= 0 {
            let class = self.class_at(p);
            let c = self.raw(p);
            let hyphen = class == 21 && c == b'-';
            let apostrophe = class == APOSTROPHE && c == b'\'';
            let consonant = class == CONSONANT || class == DIGIT || hyphen;
            let vowel = class == VOWEL || class == 16;
            // What comes next, and whether this sign belongs to the word.
            let (next, take) = match state {
                0 => match class { CONSONANT => (10, true), VOWEL => (11, true), _ => (60, true) },
                10 | 11 => if consonant { (10, true) } else if vowel { (11, true) } else if class == PERIOD { (20, true) } else if apostrophe { (40, true) } else { (-4, false) },
                20 => if class == CONSONANT || class == DIGIT { (30, true) } else if class == VOWEL { (31, true) } else if apostrophe { (40, true) } else { (50, false) },
                30 | 31 => if consonant { (30, true) } else if vowel { (31, true) } else if class == PERIOD { (20, true) } else { (-4, false) },
                40 | 41 => if consonant { (40, true) } else if vowel { (41, true) } else if self.raw(p - 1) == b'\'' && p >= 2 && self.raw(p - 2) == b'.' { p -= 1; (50, false) } else { (-4, false) },
                50 => {
                    let w = &self.text[start..p];
                    if self.is_title(w, false) { (-3, false) } else if self.is_abbreviation(w) { (-2, false) } else if self.is_title(w, true) { (-3, false) } else { p -= 1; (-1, false) }
                }
                60 => if class == DIGIT { (60, true) } else if class == PERIOD || (class == 14 && (c == b':' || c == b',')) || hyphen { (61, true) } else { (66, false) },
                61 => if class == DIGIT { (60, true) } else { p -= 1; (66, false) },
                _ => if class == CONSONANT { (11, true) } else if class == VOWEL { (10, true) } else if class == APOSTROPHE { if c != b'\'' { (-1, false) } else { (40, true) } } else { (-4, false) },
            };
            if take { p += 1; }
            state = next;
        }
        if state == -4 && self.text[p..].starts_with(b"(s)") { p += 3; }
        self.next = p;
        Tok { kind: match state { -3 => T::Title, -2 => T::Abbreviation, _ => T::Word }, start, length: p - start }
    }

    fn lower(&self, w: &[u8]) -> Vec<u8> { w.iter().map(|c| self.t.to_lower[*c as usize]).collect() }
    fn upper(&self, c: u8) -> bool { self.t.upper[c as usize] }
    fn str(&self, t: Tok) -> &[u8] { &self.text[t.start..(t.start + t.length).min(self.text.len())] }
    fn first(&self, t: Tok) -> u8 { self.raw(t.start) }
    fn is(&self, words: &[&str], t: Tok) -> bool { let w = self.lower(self.str(t)); words.iter().any(|x| x.as_bytes() == w) }
    fn is_title(&self, w: &[u8], capital: bool) -> bool {
        if !capital || w.is_empty() { return self.t.titles.contains(w); }
        let mut w = w.to_vec();
        w[0] = self.t.to_upper[w[0] as usize];
        self.t.titles.contains(&w)
    }
    fn is_abbreviation(&self, w: &[u8]) -> bool {
        let part = match w.iter().rposition(|c| *c == b'-') { Some(i) if i > 0 => &w[i + 1..], _ => w };
        if self.t.abbreviations.contains(part) { return true; }
        if part.is_empty() || !self.upper(part[0]) { return false; }
        if self.t.abbreviations.contains(&self.lower(part)) { return true; }
        if part.len() > 2 && !part.iter().any(|c| b"AEIOUYaeiouy".contains(c)) && part.iter().any(|c| self.t.lower[*c as usize]) { return true; }
        part.len() > 3 && part.len() % 2 == 0 && part.chunks(2).all(|c| self.t.alphabetic[c[0] as usize] && c[1] == b'.')
    }
    fn is_ordinary(&self, t: Tok) -> bool {
        let w = self.str(t);
        t.kind == T::Word && t.length >= 2 && !w[0].is_ascii_digit() && !w[1..].contains(&b'.') && w.iter().any(|c| !b"IVXivx".contains(c))
    }
    fn is_initials(&self, t: Tok) -> bool { t.kind == T::Word && t.length >= 3 && t.length % 2 == 1 && self.str(t).iter().enumerate().all(|(i, c)| if i % 2 == 0 { self.upper(*c) } else { *c == b'.' }) }
    fn starts_with_digit(&self, t: Tok) -> bool { t.kind == T::Word && self.first(t).is_ascii_digit() }
    fn alphanumeric(&self, c: u8) -> bool { self.t.alphanumeric[c as usize] }

    fn count(&self, q: &mut Quotes, t: Tok, opening: bool, apostrophe: bool) {
        let first = self.first(t);
        match self.class(first) { OPEN_GUILLEMET => { q.guillemet += 1; return; } SHUT_GUILLEMET => { q.guillemet -= 1; return; } _ => {} }
        let c = if t.kind == T::Quote { first } else { self.raw((t.start + t.length).wrapping_sub(1)) };
        let step = if opening { 1 } else { -1 };
        if c == b'"' { q.double += step; } else if c == b'\'' && !apostrophe { q.single += step; }
    }

    /// The length of the sentence at the start of the text.
    fn sentence(&mut self) -> usize {
        let none = Tok { kind: T::None, start: 0, length: 0 };
        let mut brackets = Brackets { overflow: false, top: -1, starts: [0; 51] };
        let mut quotes = Quotes::default();
        let (mut current, mut previous, mut previous2) = (none, none, none);
        let mut kind = T::None;
        let mut saved = None;
        let (mut words, mut label_end, mut quote_end) = (0, 0, 0);
        let (mut bracket_sentence, mut at_break) = (false, false);
        macro_rules! accept { () => {{ self.accept(); previous2 = previous; previous = current; }}; }
        macro_rules! bracket { () => { brackets.update(self.first(current), current.start) }; }
        let mut state = 0;
        while state != 23 {
            let previous_kind = previous.kind;
            let t = self.token();
            if t != current { current = t; kind = t.kind; if matches!(kind, T::Word | T::Abbreviation | T::Title) { words += 1; } }
            let first = self.first(current);
            let gap = kind == T::Gap;
            let wordy = matches!(kind, T::Word | T::Abbreviation | T::Title);
            let over = matches!(kind, T::ParagraphEnd | T::EndOfText);
            state = match state {
                0 => if gap { accept!(); 0 } else if kind == T::GroupBegin { bracket!(); accept!(); 1 } else if kind == T::Quote { self.count(&mut quotes, current, true, false); accept!(); 0 } else { 2 },
                1 => if gap { accept!(); 1 } else if matches!(kind, T::GroupBegin | T::GroupEnd) { bracket!(); accept!(); 1 } else { 2 },
                2 => if gap { accept!(); 2 } else if kind == T::Word && !self.is_ordinary(current) {
                    saved = Some((self.at, self.next, self.pending, words, current, previous, previous2, brackets, quotes));
                    accept!();
                    3
                } else { 7 },
                3 => if gap { accept!(); 6 } else if kind == T::GroupEnd { bracket!(); accept!(); 4 } else if kind == T::End && first == b'.' { accept!(); 4 } else { 5 },
                4 => if gap { label_end = current.start; words = 0; accept!(); 7 } else if kind == T::GroupEnd { bracket!(); accept!(); 4 } else if kind == T::End && first == b'.' { accept!(); 4 } else { 5 },
                5 => {
                    if let Some(s) = saved { (self.at, self.next, self.pending, words, current, previous, previous2, brackets, quotes) = s; }
                    kind = T::Word;
                    7
                }
                6 => if kind == T::GroupEnd { bracket!(); accept!(); 4 } else { 5 },
                7 => match kind {
                    T::Gap => { accept!(); 18 }
                    T::Word | T::Abbreviation | T::Title => {
                        bracket_sentence = false;
                        let end = current.start + current.length;
                        if self.raw(end - 1) == b'\'' {
                            let possessive = current.length > 1 && matches!(self.raw(end - 2), b's' | b'S');
                            self.count(&mut quotes, current, false, possessive);
                            quotes.normalise();
                        }
                        match kind {
                            T::Word => { accept!(); if current.length == 1 { if first.is_ascii_digit() { 7 } else { 11 } } else if current.length % 2 == 1 { 8 } else { 7 } }
                            T::Abbreviation => { accept!(); if words == 1 && self.is(&["ps.", "p.s."], current) { 7 } else { 12 } }
                            _ => {
                                let mut next = 7;
                                if self.is(&["dr.", "st."], current) && previous2.kind != T::None && self.upper(self.first(previous2)) { current.kind = T::Abbreviation; next = 12; }
                                accept!();
                                next
                            }
                        }
                    }
                    T::Ellipsis | T::SpacedEllipsis | T::Smiley => { accept!(); 17 }
                    T::GroupBegin => { bracket!(); accept!(); 7 }
                    T::GroupEnd => {
                        let mut next = 7;
                        if let Some(top) = brackets.top().filter(|t| label_end <= *t) {
                            bracket_sentence = (0..top - label_end).all(|i| self.class(self.raw(i)) == SPACE);
                            if bracket_sentence { next = 22; }
                        }
                        bracket!();
                        accept!();
                        next
                    }
                    T::End => { accept!(); 14 }
                    T::Quote => { accept!(); 10 }
                    T::ParagraphEnd | T::EndOfText => 23,
                    _ => { accept!(); 7 }
                },
                8 => if kind == T::End && first == b'.' && self.is_initials(previous) { accept!(); 9 } else { 7 },
                9 => if over { 23 } else { 7 },
                10 => {
                    if matches!(previous2.kind, T::None | T::Gap | T::GroupBegin) {
                        self.count(&mut quotes, previous, true, false);
                        quote_end = current.start;
                    } else {
                        let opening = previous.start == quote_end;
                        let apostrophe = !opening && previous.length != 0 && self.first(previous) == b'\'' && current.length != 0 && self.alphanumeric(first);
                        if opening { quote_end = current.start; }
                        self.count(&mut quotes, previous, opening, apostrophe);
                    }
                    quotes.normalise();
                    7
                }
                11 => if kind == T::End && first == b'.' { accept!(); 12 } else { 7 },
                12 => match kind {
                    T::GroupEnd => if previous2.kind != T::GroupBegin { 19 } else { 7 },
                    T::Gap => if current.length < 2 { accept!(); 13 } else { 19 },
                    T::End | T::Smiley => 19,
                    T::Quote => if first == b'"' || self.class(first) == SHUT_GUILLEMET { 19 } else { 7 },
                    T::ParagraphEnd | T::EndOfText => 23,
                    _ => 7,
                },
                13 => if wordy {
                    if self.is(&["no.", "fig.", "figs."], previous2) {
                        if !self.starts_with_digit(current) && !self.t.number_words.contains(&self.lower(self.str(current))) { 23 } else { 7 }
                    } else if self.upper(first) && matches!(previous2.kind, T::Abbreviation | T::End) {
                        let end = current.start + current.length;
                        let starter = self.t.starters.contains(self.str(current)) && end < self.text.len() && self.text[end] != b'.';
                        if self.is(&["in.", "etc."], previous2) || starter { 23 } else { 7 }
                    } else { 7 }
                } else if matches!(kind, T::GroupEnd | T::End) { 19 } else { 7 },
                14 => match kind {
                    T::Gap | T::End | T::Smiley => 19,
                    T::GroupEnd => {
                        bracket_sentence = true;
                        if brackets.top().is_some_and(|top| (0..top).any(|i| self.alphanumeric(self.raw(i)))) { accept!(); bracket_sentence = false; }
                        19
                    }
                    T::Quote => { if first == b'\'' { self.count(&mut quotes, current, false, false); quotes.normalise(); accept!(); } 19 }
                    _ => 7,
                },
                15 => if wordy { if self.upper(first) { 23 } else { 7 } } else if matches!(kind, T::GroupBegin | T::GroupEnd | T::End) { 19 } else if kind == T::Quote { 23 } else { 7 },
                17 => if gap { accept!(); 15 } else { 7 },
                18 => { if matches!(kind, T::Ellipsis | T::SpacedEllipsis) { accept!(); } 7 }
                19..=21 => {
                    let state = if state != 19 { state } else if quotes.open() { 21 } else { 20 };
                    match kind {
                        T::GroupEnd => {
                            let top = brackets.top();
                            bracket!();
                            if top.is_none_or(|t| t == 0) { bracket_sentence = true; }
                            accept!();
                            state
                        }
                        T::Gap => {
                            let open = brackets.top().is_some();
                            let narrow = !bracket_sentence && current.length == 1;
                            let mut next = state;
                            if narrow && previous_kind == T::Quote { next = 22; } else if state == 20 {
                                next = 23;
                                if narrow && (matches!(previous_kind, T::Quote | T::GroupEnd) || open) { next = 22; }
                                else if previous2.kind == T::Word && previous_kind == T::End && previous.length == 1 && self.first(previous) == b'.' { at_break = self.is(&["at"], previous2); if at_break { next = 22; } }
                            }
                            accept!();
                            next
                        }
                        T::End | T::Smiley => { accept!(); state }
                        T::Quote => {
                            self.count(&mut quotes, current, false, false);
                            quotes.normalise();
                            accept!();
                            if first == b'"' { if state == 20 { 21 } else { 19 } } else { state }
                        }
                        T::OtherSign => 7,
                        _ => 23,
                    }
                }
                _ => {
                    let next = match kind {
                        T::Gap => { accept!(); 22 }
                        T::Word | T::Abbreviation | T::Title => if (!at_break && self.upper(first)) || (at_break && !self.is(&["no."], current)) { 23 } else { 7 },
                        T::GroupBegin => 23,
                        T::GroupEnd => 19,
                        T::Quote if previous_kind == T::Gap => 23,
                        _ => 7,
                    };
                    at_break = false;
                    next
                }
            };
        }
        let mut t = self.token();
        if t.kind == T::ParagraphEnd { self.accept(); t = self.token(); }
        t.start
    }
}
