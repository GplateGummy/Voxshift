//! From phones to frames: picks the recording for each phone, fills in the
//! melody between its points, and stretches everything to the speaking speed.

use super::data::{self, Voice};
use super::synth::{truncate, Frame, Point};
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Phone, Boundary, Control }
#[derive(Clone, Debug)]
pub struct RecordPoint { pub position: f32, pub pitch: f32, pub amplitude: f32 }
#[derive(Clone, Debug)]
pub enum Record { Phone { name: String, duration: f32, points: Vec<RecordPoint> }, Boundary, Control(Control) }
impl Record { pub fn kind(&self) -> Kind { match self { Record::Phone { .. } => Kind::Phone, Record::Boundary => Kind::Boundary, Record::Control(_) => Kind::Control } } }
#[derive(Clone, Debug, PartialEq)]
pub enum Control { Pause(u32), Character(Vec<u8>), Reset, Speed(u32), Volume(u32), /// Word positions, bookmarks and tags that say nothing about the sound.
    Other }
#[derive(Debug)]
pub enum Item { Frame(Frame), Control(Control) }

const MAX_POINTS: usize = 5;
const PITCH: usize = 0;
const AMPLITUDE: usize = 1;
const THOUSANDTH: f32 = 0.001;

pub struct Mapper<'a> {
    voice: &'a Voice,
    phones: HashMap<&'a str, usize>,
    base_speed: i32,
    threshold: i32,
    speed: i32,
    slow: bool,
    scale: f32,
    offset: f32,
    volume: u16,
    pitch_carry: i32,
    amplitude_carry: f32,
}

#[derive(Clone, Copy)]
struct Phone { record: usize, phone: usize, senone: usize, alternative: usize }

struct Work { duration: f32, count: usize, slots: [f32; 3 * MAX_POINTS] }
fn value(pass: usize, point: usize) -> usize { MAX_POINTS * (pass + 1) + point }
impl Work { fn clear(&mut self, p: usize) { self.slots[p] = 0.0; self.slots[value(PITCH, p)] = 0.0; self.slots[value(AMPLITUDE, p)] = 0.0; } }
fn same(a: f64, b: f64) -> bool { a == b || a.is_nan() || b.is_nan() }
fn unset(v: f32) -> bool { same(v as f64, 0.0) }

impl<'a> Mapper<'a> {
    pub fn new(voice: &'a Voice, base_speed: i32) -> Self {
        let mut m = Mapper {
            voice,
            phones: voice.phones.iter().enumerate().filter(|(i, _)| voice.has_tree(*i)).map(|(i, n)| (n.as_str(), i)).collect(),
            base_speed, threshold: truncate(base_speed as f64 * (2.0f64 / 3.0) as f32 as f64), speed: base_speed, slow: false, scale: 1.0, offset: 0.0, volume: 0xFFFF, pitch_carry: -1, amplitude_carry: -1.0,
        };
        m.update_scale();
        m
    }
    pub fn maximum_speed(&self) -> u32 { truncate(self.base_speed as f64 * 3.0) as u32 }
    pub fn set_speed(&mut self, v: u32) {
        self.speed = match v { 0xFFFF_FFFF => self.maximum_speed() as i32, 0 => 30, v if v < 30 || v > self.maximum_speed() => return, v => v as i32 };
        self.update_scale();
    }
    pub fn set_volume(&mut self, v: u32) { self.volume = v as u16; }
    fn update_scale(&mut self) {
        self.slow = self.speed <= self.threshold;
        if self.slow {
            self.scale = ((self.threshold - self.speed) as f64 / (self.threshold as f64 - 20.0) + 1.5) as f32;
            self.offset = ((1.0 / self.speed as f64 - self.scale as f64 / self.base_speed as f64) * 55.0) as f32;
        } else {
            self.scale = (self.base_speed as f64 / self.speed as f64) as f32;
            self.offset = 0.0;
        }
    }
    fn number(&self, name: &str) -> usize {
        let name = match name { "DX" => "T", "AW0" => "AW1", "AY0" => "AY1", "EY0" => "EY1", "OY0" => "OY1", n => n };
        self.phones.get(name).copied().unwrap_or(self.voice.silence)
    }

    /// Turns the records of one sentence into frames and controls, in order.
    pub fn map(&mut self, records: &[Record], following: Kind) -> Vec<Item> {
        let mut phones: Vec<Phone> = records.iter().enumerate().filter_map(|(i, r)| match r { Record::Phone { name, .. } => Some(Phone { record: i, phone: self.number(name), senone: 0, alternative: 0 }), _ => None }).collect();
        for n in 0..phones.len() { self.find_senone(records, &mut phones, n, following); }
        self.choose_alternatives(records, &mut phones, following);
        self.pitch_carry = -1;
        self.amplitude_carry = -1.0;
        let mut items = vec![];
        let (mut i, mut first) = (0, 0);
        while i < records.len() {
            match &records[i] {
                Record::Control(c) => { items.extend(self.control(c)); i += 1; }
                Record::Boundary => i += 1,
                Record::Phone { .. } => {
                    let count = records[i..].iter().take_while(|r| r.kind() == Kind::Phone).count();
                    let next = phones.get(first + count).map_or(self.voice.silence, |p| p.phone);
                    self.word(records, &phones[first..first + count], next, &mut items);
                    first += count;
                    i += count;
                }
            }
        }
        items
    }
    /// What a tag does. Speed and volume count from here on.
    pub fn control(&mut self, c: &Control) -> Vec<Item> {
        match c {
            Control::Pause(ms) => return vec![Item::Frame(Frame { unit: 0, duration: (*ms as f64 * THOUSANDTH as f64) as f32, points: vec![] })],
            Control::Character(n) => return vec![Item::Control(Control::Character(n.clone()))],
            Control::Reset => { self.set_volume(0xFFFF); self.speed = self.base_speed; self.update_scale(); return vec![Item::Control(Control::Reset)]; }
            Control::Speed(v) => self.set_speed(*v),
            Control::Volume(v) => self.set_volume(*v),
            Control::Other => {}
        }
        vec![]
    }

    fn find_senone(&self, records: &[Record], phones: &mut [Phone], n: usize, following: Kind) {
        let s = self.voice.silence;
        if phones[n].phone == s { phones[n].senone = 0; return; }
        let left = if n > 0 { phones[n - 1].phone } else { s };
        let right = phones.get(n + 1).map_or(s, |p| p.phone);
        let r = phones[n].record;
        let starts = r > 0 && records[r - 1].kind() != Kind::Phone;
        let ends = records.get(r + 1).map_or(following, |x| x.kind()) != Kind::Phone;
        let position = match (starts, ends) { (true, true) => data::SINGLE_PHONE_WORD, (true, false) => data::WORD_INITIAL, (false, true) => data::WORD_FINAL, _ => data::INSIDE_WORD };
        phones[n].senone = self.voice.senone(phones[n].phone, left, right, position);
    }
    /// Some sequences of phones have a recording of their own.
    fn choose_alternatives(&self, records: &[Record], phones: &mut [Phone], following: Kind) {
        let mut matches = vec![];
        let mut claims = vec![0; phones.len()];
        for start in 0..phones.len() {
            for a in &self.voice.alternatives {
                if phones.len() - start < a.key.len() || a.key.iter().zip(&phones[start..]).any(|(k, p)| *k != p.phone) { continue; }
                matches.push((a, start));
                let (first, length) = a.span();
                for c in &mut claims[start + first..start + first + length] { if *c == 0 { *c = matches.len(); } }
            }
        }
        let mut replaced = vec![];
        for (n, (a, start)) in matches.iter().enumerate() {
            let (first, length) = a.span();
            let begin = start + first;
            if claims[begin..begin + length].iter().any(|c| *c != n + 1) { continue; }
            let mut others = a.replacement_phones.iter().flatten();
            for (offset, code) in a.codes.iter().enumerate() {
                let p = &mut phones[begin + offset];
                p.alternative = (code & 0x1FFF) as usize;
                if code & 0xC000 == 0xC000 { if let Some(o) = others.next() { p.phone = *o; } replaced.push(begin + offset); }
            }
        }
        for at in replaced { for n in at.saturating_sub(1)..=(at + 1).min(phones.len() - 1) { self.find_senone(records, phones, n, following); } }
    }

    fn word(&mut self, records: &[Record], phones: &[Phone], next: usize, items: &mut Vec<Item>) {
        let v = self.voice;
        let mut work: Vec<Work> = phones.iter().map(|s| {
            let Record::Phone { duration, points, .. } = &records[s.record] else { unreachable!() };
            let mut e = Work { duration: 0.0, count: points.len().min(MAX_POINTS), slots: [0.0; 3 * MAX_POINTS] };
            for (i, p) in points.iter().take(MAX_POINTS).enumerate() { e.slots[i] = p.position; e.slots[value(PITCH, i)] = p.pitch; e.slots[value(AMPLITUDE, i)] = p.amplitude; }
            let a = &mut e.slots[value(AMPLITUDE, 0)..value(AMPLITUDE, e.count)];
            if s.phone == v.silence {
                a.fill(1.0);
                e.duration = self.silence_duration(*duration);
            } else {
                let root = (v.senones.gain(s.senone) as f64).sqrt();
                for x in a { if *x == 0.0 { *x = root as f32; } else if *x > 0.0 { *x = (root * *x as f64) as f32; } }
                e.duration = self.phone_duration(*duration, v.senones.mean_duration(s.senone));
            }
            e
        }).collect();
        let quiet_end = phones[phones.len() - 1].phone == v.silence;
        self.interpolate(&mut work, PITCH, quiet_end);
        self.interpolate(&mut work, AMPLITUDE, quiet_end);
        let factor = (self.volume as f64 * (1.0f64 / 65535.0) as f32 as f64) as f32;
        for (s, e) in phones.iter().zip(&work) {
            let unit = if s.alternative > v.trees.senone_count { s.alternative } else { s.senone };
            let points = (0..e.count).map(|p| Point { time: e.slots[p], pitch: truncate(e.slots[value(PITCH, p)] as f64) as i16, amplitude: (e.slots[value(AMPLITUDE, p)] as f64 * factor as f64) as f32 }).collect();
            items.push(Item::Frame(Frame { unit, duration: e.duration, points }));
        }
        if self.slow && next != v.silence { items.push(Item::Frame(Frame { unit: 0, duration: self.offset, points: vec![] })); }
    }
    fn phone_duration(&self, code: f32, mean: f32) -> f32 {
        let c = if code == 0.0 || code.is_nan() { 1.0 } else { code };
        let t = THOUSANDTH as f64;
        if c > 5.0 { ((c as f64 - 5.0) * mean as f64 * t) as f32 }
        else if c > 0.0 { ((self.scale as f64 * mean as f64 * c as f64) as f32 as f64 * t) as f32 }
        else { (c as f64 * -THOUSANDTH as f64) as f32 }
    }
    fn silence_duration(&self, code: f32) -> f32 {
        let c = if code == 0.0 || code.is_nan() { 1.0 } else { code };
        let (scale, offset) = (self.scale as f64, self.offset as f64);
        if c > 5.0 { ((c as f64 - 5.0) * scale + offset) as f32 } else if c > 0.0 { (scale * c as f64 + offset) as f32 } else { (-scale * c as f64 * 0.001) as f32 }
    }

    fn carrying(&self, pass: usize) -> bool { if pass == PITCH { self.pitch_carry != -1 } else { !same(self.amplitude_carry as f64, -1.0) } }
    fn carry(&self, pass: usize) -> f64 { if pass == PITCH { self.pitch_carry as f64 } else { self.amplitude_carry as f64 } }
    fn set_carry(&mut self, pass: usize, v: f32) { if pass == PITCH { self.pitch_carry = truncate(v as f64); } else { self.amplitude_carry = v; } }

    /// Fills the points without a value with straight lines between the others.
    fn interpolate(&mut self, work: &mut [Work], pass: usize, quiet_end: bool) {
        let count = work.len();
        let last = count - 1;
        let mut start_time = 0.0f32;
        let (mut point, mut phone, mut start_point) = (0, 0, 0);
        let mut time = 0.0f64;
        loop {
            if phone >= last && (phone != last || (point >= work[last].count && work[last].count > 1)) { break; }
            let mut found = false;
            let segment_start = time as f32;
            let mut index = phone;
            while index < count {
                let r = &work[index];
                while point < r.count && unset(r.slots[value(pass, point)]) { point += 1; }
                found = point < r.count;
                if found { break; }
                if index + 1 != count { point = 0; }
                time += r.duration as f64;
                index += 1;
            }
            let (end_time, end_value, end_phone, mut end_point);
            if found {
                let r = &work[index];
                end_time = if !unset(r.slots[point]) { (r.duration as f64 * r.slots[point] as f64 + time) as f32 }
                    else if index == 0 { time as f32 }
                    else if work[index - 1].count == 0 { (work[index - 1].duration as f64 + time) as f32 }
                    else { let p = &work[index - 1]; (p.slots[p.count - 1] as f64 * p.duration as f64 + time) as f32 };
                let v = r.slots[value(pass, point)];
                end_value = v as f64;
                if !self.carrying(pass) { self.set_carry(pass, v); }
                (end_phone, end_point) = (index, point);
            } else {
                end_time = time as f32;
                if !self.carrying(pass) { self.set_carry(pass, 110.0); }
                end_value = self.carry(pass) as f32 as f64;
                (end_phone, end_point) = (last, work[last].count);
            }
            time = segment_start as f64;
            let mut stored_time = segment_start;
            let mut last_written = -1.0f32;
            for current in phone..=end_phone {
                let r = &mut work[current];
                if pass == PITCH {
                    if r.count == 0 {
                        r.count = 1;
                        r.clear(0);
                        if current == end_phone { end_point += 1; }
                    } else if !unset(r.slots[0]) {
                        r.count = r.count.min(MAX_POINTS - 1);
                        for s in (1..=r.count).rev() { r.slots[s] = r.slots[s - 1]; r.slots[value(PITCH, s)] = r.slots[value(PITCH, s - 1)]; r.slots[value(AMPLITUDE, s)] = r.slots[value(AMPLITUDE, s - 1)]; }
                        r.clear(0);
                        r.count += 1;
                        if current == end_phone { end_point += 1; }
                        time = stored_time as f64;
                    }
                    if !same(r.slots[r.count - 1] as f64, 1.0) {
                        r.count = r.count.min(MAX_POINTS - 1);
                        r.clear(r.count);
                        r.slots[r.count] = 1.0;
                        r.count += 1;
                    }
                }
                let limit = if current == end_phone { end_point } else { r.count };
                let mut reached = start_point;
                if start_point < limit {
                    let base = self.carry(pass);
                    for s in start_point..limit {
                        if !unset(r.slots[value(pass, s)]) { continue; }
                        let moment = r.duration as f64 * r.slots[s] as f64 + time;
                        let rise = (moment - start_time as f64) * (end_value - base);
                        r.slots[value(pass, s)] = (rise / (end_time as f64 - start_time as f64) + base) as f32;
                        last_written = r.slots[value(pass, s)];
                    }
                    reached = limit;
                }
                start_point = 0;
                if reached == r.count { time += r.duration as f64; stored_time = time as f32; }
            }
            if !same(last_written as f64, -1.0) { self.set_carry(pass, last_written); }
            (point, index) = (end_point, end_phone);
            while index < count {
                let r = &work[index];
                if r.count == 0 || !unset(r.slots[0]) { break; }
                while point < r.count && !unset(r.slots[value(pass, point)]) {
                    self.set_carry(pass, r.slots[value(pass, point)]);
                    start_time = (r.duration as f64 * r.slots[point] as f64 + time) as f32;
                    point += 1;
                }
                if point < r.count || !same(r.slots[point - 1] as f64, 1.0) { break; }
                index += 1;
                if index != count { point = 0; }
                time += r.duration as f64;
            }
            (phone, start_point) = (index, point);
        }
        if quiet_end { if pass == PITCH { self.pitch_carry = -1; } else { self.amplitude_carry = -1.0; } }
    }
}

/// Reads a tag like `\Pau=500\`.
pub fn parse_tag(text: &[u8]) -> Control {
    let Some(body) = text.strip_prefix(b"\\") else { return Control::Other };
    let end = body.iter().position(|c| b",:;=\\<".contains(c)).unwrap_or(body.len());
    let (name, rest) = (body[..end].to_ascii_lowercase(), &body[end..]);
    match name.as_slice() {
        b"wrd" | b"mrk" | b"pau" | b"spd" | b"vol" => {
            if rest.len() < 2 || rest[0] != b'=' || !rest[1].is_ascii_digit() { return Control::Other; }
            let n = rest[1..].iter().take_while(|c| c.is_ascii_digit()).count();
            let v = rest[1..=n].iter().fold(0u32, |v, c| v.wrapping_mul(10).wrapping_add((c - b'0') as u32));
            if rest.get(n + 1) != Some(&b'\\') { return Control::Other; }
            match name.as_slice() { b"pau" => Control::Pause(v), b"spd" => Control::Speed(v), b"vol" => Control::Volume(v), _ => Control::Other }
        }
        b"chr" => {
            let Some(q) = rest.strip_prefix(b"=\"") else { return Control::Other };
            let Some(close) = q.iter().position(|c| *c == b'"') else { return Control::Other };
            if q.get(close + 1) != Some(&b'\\') { return Control::Other; }
            Control::Character(rest[1..close + 3].to_vec())
        }
        b"rst" if rest.contains(&b'\\') => Control::Reset,
        _ => Control::Other,
    }
}
