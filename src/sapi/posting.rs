//! Collects the records of a sentence. Also reads the `\Btp=` tag, which gives
//! every sound with its own length and pitch ("prosody transplant").
//!
//! The original keeps 100 bytes for each record and some odd tags read what an
//! earlier record left there, so this keeps the same bytes.

use super::data::Text;
use super::units::{parse_tag, Kind, Record, RecordPoint};
use std::collections::HashMap;

const SIZE: usize = 100;
const DURATION: usize = 0x10;
const COUNT: usize = 0x14;
const POSITIONS: usize = 0x18;
const PITCHES: usize = 0x2C;
const AMPLITUDES: usize = 0x40;
const MAX_POINTS: i32 = 5;

/// The tag is broken. What was read of it is thrown away.
struct Fault;
type Res<T> = Result<T, Fault>;

pub struct Batch<'a> { names: &'a Names, data: Vec<u8>, capacity: usize, written: usize, pending: i32, offset: Option<i32>, relative_durations: bool, relative_pitch: bool, begin_pitch: i32, end_pitch: i32 }

/// Phone names by their spelling in the International Phonetic Alphabet.
pub struct Names { names: HashMap<Vec<u16>, Vec<u8>>, longest: usize }
impl Names {
    pub fn new(t: &Text) -> Names {
        let mut names = HashMap::new();
        for (ipa, name) in &t.phone_set { names.entry(ipa.clone()).or_insert_with(|| name.clone()); }
        Names { longest: t.phone_set.iter().map(|p| p.0.len()).max().unwrap_or(0), names }
    }
    fn convert(&self, codes: &[u16]) -> Option<Vec<u8>> {
        let codes = &codes[..codes.iter().position(|c| *c == 0).unwrap_or(codes.len())];
        let (mut out, mut p) = (vec![], 0);
        let (mut fits, mut written) = (true, 0);
        while p < codes.len() {
            let n = (1..=self.longest.min(codes.len() - p)).rev().find(|n| self.names.contains_key(&codes[p..p + n]))?;
            let m = &self.names[&codes[p..p + n]];
            fits = fits && written < 0x13 && m.len() < 0x13 - written;
            if fits { out.extend(m); }
            written += m.len();
            p += n;
        }
        Some(out)
    }
}

impl<'a> Batch<'a> {
    pub fn new(names: &'a Names, capacity: usize) -> Self { Batch { names, data: vec![0; capacity * SIZE], capacity, written: 0, pending: 0, offset: None, relative_durations: false, relative_pitch: false, begin_pitch: 0, end_pitch: 0 } }

    fn grow(&mut self, capacity: usize) { if capacity > self.capacity { self.capacity = capacity; if self.data.len() < capacity * SIZE { self.data.resize(capacity * SIZE, 0); } } }
    fn slot(&mut self) -> usize { if self.written >= self.capacity { self.grow(self.written + 1); } self.written }
    fn place(&self, record: i64, field: usize, n: usize) -> Res<usize> { let at = record * SIZE as i64 + field as i64; if record < 0 || at as usize + n > self.data.len() { Err(Fault) } else { Ok(at as usize) } }
    fn bytes(&self, record: usize, field: usize) -> Res<[u8; 4]> { let p = self.place(record as i64, field, 4)?; Ok(self.data[p..p + 4].try_into().unwrap()) }
    fn float(&self, r: usize, f: usize) -> Res<f32> { Ok(f32::from_le_bytes(self.bytes(r, f)?)) }
    fn int(&self, r: usize, f: usize) -> Res<i32> { Ok(i32::from_le_bytes(self.bytes(r, f)?)) }
    fn set(&mut self, r: usize, f: usize, v: [u8; 4]) -> Res<()> { let p = self.place(r as i64, f, 4)?; self.data[p..p + 4].copy_from_slice(&v); Ok(()) }
    fn set_float(&mut self, r: usize, f: usize, v: f32) -> Res<()> { self.set(r, f, v.to_le_bytes()) }
    fn set_int(&mut self, r: usize, f: usize, v: i32) -> Res<()> { self.set(r, f, v.to_le_bytes()) }
    fn set_string(&mut self, r: usize, s: &[u8]) {
        let start = r * SIZE;
        let end = start + s.len() + 1;
        if end > self.data.len() { self.grow(end.div_ceil(SIZE)); }
        self.data[start..end - 1].copy_from_slice(s);
        self.data[end - 1] = 0;
    }

    pub fn add(&mut self, r: Record) {
        match r {
            Record::Phone { name, duration, points } => {
                let s = self.slot();
                self.data[s * SIZE..(s + 1) * SIZE].fill(0);
                self.set_string(s, name.as_bytes());
                let _ = self.set_float(s, DURATION, duration);
                let _ = self.set_int(s, COUNT, points.len() as i32);
                for (i, p) in points.iter().enumerate() {
                    let _ = self.set_float(s, POSITIONS + 4 * i, p.position);
                    let _ = self.set_float(s, PITCHES + 4 * i, p.pitch);
                    let _ = self.set_float(s, AMPLITUDES + 4 * i, p.amplitude);
                }
                self.written += 1;
            }
            Record::Boundary => { let s = self.slot(); self.data[s * SIZE..(s + 1) * SIZE].fill(0); self.set_string(s, b"#"); self.written += 1; }
            Record::Control(_) => {}
        }
    }
    pub fn tag(&mut self, s: &[u8]) { let r = self.slot(); self.set_string(r, s); self.written += 1; }
    pub fn pause(&mut self, value: &[u8]) {
        self.tag(b"#");
        self.tag(&[b"\\Pau=", value, b"\\"].concat());
        self.tag(b"#");
    }
    /// Leave out a record: the transplant gives its own.
    pub fn drop(&mut self) { self.pending -= 1; }
    pub fn set_offset(&mut self, v: i32) { self.offset = Some(v); }
    pub fn end_transplant(&mut self) {
        if self.pending > 0 {
            let n = self.pending as usize;
            self.grow(self.capacity + n);
            let end = ((self.written + n) * SIZE).min(self.data.len());
            self.data[self.written * SIZE..end].fill(0);
        }
    }
    pub fn records(&self) -> (Vec<Record>, Kind) {
        let kind = |c: u8| match c { b'#' => Kind::Boundary, b'\\' => Kind::Control, _ => Kind::Phone };
        let records = (0..self.written).map(|r| {
            let d = &self.data[r * SIZE..];
            let name = &d[..d.iter().position(|c| *c == 0).unwrap_or(d.len())];
            match kind(d[0]) {
                Kind::Boundary => Record::Boundary,
                Kind::Control => Record::Control(parse_tag(name)),
                Kind::Phone => {
                    let n = self.int(r, COUNT).unwrap_or(-1);
                    if !(0..=MAX_POINTS).contains(&n) { return Record::Phone { name: "SIL".into(), duration: 0.0, points: vec![] }; }
                    let f = |field: usize| self.float(r, field).unwrap_or(0.0);
                    Record::Phone { name: String::from_utf8_lossy(name).into(), duration: f(DURATION), points: (0..n as usize).map(|i| RecordPoint { position: f(POSITIONS + 4 * i), pitch: f(PITCHES + 4 * i), amplitude: f(AMPLITUDES + 4 * i) }).collect() }
                }
            }
        }).collect();
        (records, if self.written < self.capacity { kind(self.data[self.written * SIZE]) } else { Kind::Phone })
    }

    fn advance(&mut self, phone: bool) {
        self.written += 1;
        if phone { self.pending += 1; }
        if self.written >= self.capacity { self.grow(self.written + 5); let s = self.written * SIZE; self.data[s..s + 5 * SIZE].fill(0); }
    }
    fn pitch(&self, v: f64, pitch: i32) -> f32 { if self.relative_pitch { (2f64.powf(v * (1.0 / 48.0)) * pitch as f64) as f32 } else { v as f32 } }

    pub fn transplant(&mut self, value: &[u8], pitch: i32) -> bool {
        let t = Chars([&value.to_ascii_uppercase()[..], &[0]].concat());
        if t.0[0] != b'=' { return false; }
        let Ok(Some(p)) = t.find(0, b'<') else { return false };
        let before = (self.written, self.pending);
        if !matches!(self.attributes(&t, p).and_then(|p| self.phones(&t, p, pitch)), Ok(true)) { (self.written, self.pending) = before; return false; }
        if self.end_pitch != 0 { let _ = self.apply_end_pitch(pitch); }
        true
    }
    fn attributes(&mut self, t: &Chars, mut p: usize) -> Res<usize> {
        loop {
            let start = p + 1;
            let n = t.until(start, b",>")?;
            let a = &t.0[start..start + n];
            if a == b"RD" { self.relative_durations = true; }
            if a == b"RP" { self.relative_pitch = true; }
            if n > 3 && a.starts_with(b"BP=") { self.begin_pitch = t.atoi(start + 3)?; }
            if n > 3 && a.starts_with(b"EP=") { self.end_pitch = t.atoi(start + 3)?; }
            p = start + n;
            if t.at(p)? == b'>' { return Ok(p + 1 + t.span(p + 1, b" \t\n\r")?); }
        }
    }
    fn phones(&mut self, t: &Chars, mut p: usize, pitch: i32) -> Res<bool> {
        loop {
            let codes = t.codes(p)?;
            if codes.is_empty() { return Err(Fault); }
            let Some(name) = self.names.convert(&codes) else { return Ok(false) };
            let r = self.slot();
            self.set_string(r, &name[..name.len().min(14)]);
            let mut failed = false;
            match name.first() {
                Some(b'#') => {
                    let o = self.offset.ok_or(Fault)?;
                    let at = if o < 0 { 2 * p as i32 - o } else { o + p as i32 };
                    self.set_string(r, format!("\\Wrd={at}\\").as_bytes());
                    self.advance(false);
                }
                Some(b'-') => {}
                _ => { (p, failed) = self.phone(t, p, r, pitch)?; self.advance(true); }
            }
            let next = t.find(p, b';')?;
            if failed { return Ok(false); }
            let Some(n) = next else { return Ok(true) };
            p = n + 1 + t.span(n + 1, b" \r\t\n")?;
            if t.at(p)? == 0 { return Ok(true); }
        }
    }
    /// Reads "duration (position, Ppitch, Vvolume)...". The second value is true when it is wrong.
    fn phone(&mut self, t: &Chars, mut p: usize, r: usize, pitch: i32) -> Res<(usize, bool)> {
        p += t.until(p, b",;")?;
        if t.at(p)? != b',' { return if t.at(p)? == b';' { Ok((p, false)) } else { Err(Fault) }; }
        p += 1 + t.span(p + 1, b" \r\t\n")?;
        if t.at(p)? != b'(' {
            let n = t.atoi(p)? as f64;
            self.set_float(r, DURATION, if self.relative_durations { (5.0 - n * -0.01f32 as f64) as f32 } else { -n as f32 })?;
            p += t.until(p, b"; \t\r\n")?;
            p += t.span(p, b" \t\r\n")?;
        }
        self.set_int(r, COUNT, 0)?;
        if self.begin_pitch != 0 {
            self.set_float(r, POSITIONS, 0.0)?;
            self.set_float(r, PITCHES, self.pitch(self.begin_pitch as f64, pitch))?;
            self.begin_pitch = 0;
            self.set_int(r, COUNT, 1)?;
        }
        while t.at(p)? == b'(' {
            if self.int(r, COUNT)? >= MAX_POINTS { self.set_int(r, COUNT, MAX_POINTS - 1)?; }
            let point = self.int(r, COUNT)? as usize;
            let field = POSITIONS + 4 * point;
            let v = (t.atof(p + 1)? * 0.01f32 as f64) as f32;
            let v = if v > 1.0 { 1.0 } else if v >= 0.0 { v } else { 0.0 };
            self.set_float(r, field, v)?;
            if point != 0 && v < self.float(r, field - 4)? { return Ok((p, true)); }
            p = t.find(p, b',')?.ok_or(Fault)?;
            loop {
                p += 1;
                p += t.span(p, b" \t\r\n")?;
                let letter = t.at(p)?;
                p += 1;
                let v = t.atof(p)?;
                match letter { b'P' => self.set_float(r, PITCHES + 4 * point, self.pitch(v, pitch))?, b'V' => self.set_float(r, AMPLITUDES + 4 * point, (v * 0.01f32 as f64) as f32)?, _ => {} }
                p += t.until(p, b",)")?;
                if t.at(p)? != b',' { break; }
            }
            self.set_int(r, COUNT, point as i32 + 1)?;
            p += t.until(p, b"(;")?;
        }
        Ok((p, false))
    }
    fn apply_end_pitch(&mut self, pitch: i32) -> Res<()> {
        let mut r = self.written as i64 - 1;
        while self.data[self.place(r, 0, 1)?] == b'\\' { r -= 1; }
        let r = r as usize;
        let n = self.int(r, COUNT)?;
        if self.float(r, POSITIONS + 4 * n.max(0) as usize)? != 1.0 { self.set_int(r, COUNT, n + 1)?; }
        if self.int(r, COUNT)? >= MAX_POINTS { self.set_int(r, COUNT, MAX_POINTS - 1)?; }
        self.set_float(r, POSITIONS + 4 * self.int(r, COUNT)?.max(0) as usize, 1.0)?;
        let slot = if self.written < self.capacity { self.int(self.written, COUNT)?.max(0) as usize } else { 0 };
        self.set_float(r, PITCHES + 4 * slot, self.pitch(self.end_pitch as f64, pitch))
    }
}

/// Text that ends with a 0. Reading past it is a fault.
struct Chars(Vec<u8>);
impl Chars {
    fn at(&self, i: usize) -> Res<u8> { self.0.get(i).copied().ok_or(Fault) }
    fn span(&self, i: usize, accepted: &[u8]) -> Res<usize> { let mut n = 0; loop { let c = self.at(i + n)?; if c == 0 || !accepted.contains(&c) { return Ok(n); } n += 1; } }
    fn until(&self, i: usize, stops: &[u8]) -> Res<usize> { let mut n = 0; loop { let c = self.at(i + n)?; if c == 0 || stops.contains(&c) { return Ok(n); } n += 1; } }
    fn find(&self, mut i: usize, c: u8) -> Res<Option<usize>> { loop { let x = self.at(i)?; if x == c { return Ok(Some(i)); } if x == 0 { return Ok(None); } i += 1; } }
    fn skip(&self, i: usize) -> Res<usize> { Ok(i + self.span(i, b" \t\n\x0b\x0c\r")?) }
    fn atoi(&self, i: usize) -> Res<i32> {
        let mut i = self.skip(i)?;
        let negative = self.at(i)? == b'-';
        if matches!(self.at(i)?, b'+' | b'-') { i += 1; }
        let mut v = 0u32;
        while self.at(i)?.is_ascii_digit() { v = v.wrapping_mul(10).wrapping_add((self.0[i] - b'0') as u32); i += 1; }
        Ok(if negative { v.wrapping_neg() } else { v } as i32)
    }
    fn atof(&self, i: usize) -> Res<f64> {
        let start = self.skip(i)?;
        let mut i = start;
        if matches!(self.at(i)?, b'+' | b'-') { i += 1; }
        let mut digits = 0;
        while self.at(i)?.is_ascii_digit() { i += 1; digits += 1; }
        if self.at(i)? == b'.' { i += 1; while self.at(i)?.is_ascii_digit() { i += 1; digits += 1; } }
        if digits == 0 { return Ok(0.0); }
        let mut n = String::from_utf8_lossy(&self.0[start..i]).to_string();
        if matches!(self.at(i)?, b'E' | b'D') {
            let sign = i + 1;
            let first = if matches!(self.at(sign)?, b'+' | b'-') { sign + 1 } else { sign };
            let mut e = first;
            while self.at(e)?.is_ascii_digit() { e += 1; }
            if e > first { n.push('e'); n.push_str(&String::from_utf8_lossy(&self.0[sign..e])); }
        }
        Ok(n.parse().unwrap_or(0.0))
    }
    /// Up to three hexadecimal numbers.
    fn codes(&self, mut i: usize) -> Res<Vec<u16>> {
        let mut out = vec![];
        while out.len() < 3 {
            i = self.skip(i)?;
            if self.at(i)? == 0 { break; }
            let negative = self.at(i)? == b'-';
            let mut s = if matches!(self.at(i)?, b'+' | b'-') { i + 1 } else { i };
            let mut digits = 0;
            if self.at(s)? == b'0' && self.at(s + 1)? == b'X' { s += 2; digits = 1; }
            let mut v = 0u32;
            while let Some(d) = (self.at(s)? as char).to_digit(16) { v = v.wrapping_mul(16).wrapping_add(d); s += 1; digits += 1; }
            if digits == 0 { break; }
            out.push(if negative { v.wrapping_neg() } else { v } as u16);
            i = s;
        }
        Ok(out)
    }
}
