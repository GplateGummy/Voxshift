//! The melody and the rhythm of a sentence.

use super::data::{self, Prosody};
use super::rules::{Event as Mark, State, EDGE};
use super::units::{Control, Record, RecordPoint};

const LINK: u8 = 0x19;

// ---------------------------------------------------------------- stress

pub fn assign_stress(p: &Prosody, st: &mut State, start: i32, end: i32, several: bool) {
    let mut pending = b' ';
    for c in start..=end {
        let code = st.t(1, c);
        let class = p.phone_classes[code as usize];
        if class > 0x60 { match code { b' ' | b'-' => pending = b' ', b'"' => pending = b'Z', b'\'' => pending = b'P', b'`' => pending = b'S', _ => {} } }
        let v = if p.phone_features[st.t(3, c) as usize] < 0x80 || !several { pending }
            else if pending == b'P' && polysyllabic(&st.tiers[0], start, end, c) { b'S' }
            else if pending == b'Z' { b'Z' } else { b'F' };
        st.set(3, c, v);
        if class == b'V' { pending = b' '; }
    }
}
fn polysyllabic(t: &[u8], start: i32, end: i32, cell: i32) -> bool {
    let stop = |p: i32| t[p as usize] == b'#' || t[p as usize] == b' ';
    if cell < end { let mut p = cell; while !stop(p) { p += 1; if t[p as usize] == b'-' { return true; } if p >= end { break; } } }
    if start < cell { let mut p = cell; while !stop(p) { p -= 1; if t[p as usize] == b'-' { return true; } if p <= start { break; } } }
    false
}

// ---------------------------------------------------------------- one sentence

#[derive(Clone, Copy, PartialEq)]
enum EventKind { Phone, Marker(i32), Other }
/// A sentence with its lengths and its melody, written as text the way the original does it.
pub struct Analysis { events: Vec<(EventKind, i32)>, text: Vec<u8> }

struct Work<'a> {
    p: &'a Prosody,
    start: i32,
    end: i32,
    t: [Vec<u8>; 5],
    durations: Vec<i16>,
    marks: Vec<u8>,
    frames: Vec<i16>,
    closures: Vec<u8>,
    several: bool,
    final_scale: i32,
    scale: i32,
}

pub fn analyse(p: &Prosody, st: &State) -> Option<Analysis> {
    let end = st.end;
    let n = end as usize;
    let copy = |t: usize| { let mut v = vec![0u8; n + 3]; v[1..=n].copy_from_slice(&st.tiers[t][1..=n]); v[n + 1] = v[n]; v[n + 2] = EDGE; v };
    let mut durations = vec![0; n + 3];
    durations[1..=n].copy_from_slice(&st.durations[1..=n]);
    let careful = st.duration_style == 1;
    let mut w = Work { p, start: st.start, end, t: [copy(0), copy(1), copy(2), copy(3), copy(4)], durations, marks: vec![0; n + 3], frames: vec![0; n + 3], closures: vec![0; n + 3], several: st.multiple_words, final_scale: if careful { 120 } else { 100 }, scale: if careful { 107 } else { 100 } };
    w.mark_positions();
    for c in w.start..=end {
        let v = w.durations[c as usize] as i32;
        w.durations[c as usize] = if v > 3000 { v - 3000 } else { w.duration(c, v) + v } as i16;
    }
    if (w.start..=end).all(|c| matches!(w.c(c), b'#' | b'~' | b' ')) { return None; }
    for c in w.start..=end { if w.c(c) == b' ' { w.t[0][c as usize] = b'-'; } }
    if w.c(end) == b'-' { w.end -= 1; }
    w.assign_units();
    w.fit_durations();
    let events = w.event_times(st);
    let targets = w.intonation(st);
    Some(Analysis { events, text: w.text(&targets) })
}

impl Work<'_> {
    fn c(&self, cell: i32) -> u8 { self.t[0][cell as usize] }
    fn class(&self, code: u8) -> u8 { self.p.phone_classes[code as usize] }
    fn feature(&self, code: u8) -> u8 { self.p.phone_features[code as usize] }
    fn vowel_like(&self, code: u8) -> bool { self.class(code) == b'V' || code == b'L' || code == 0xA4 }
    fn consonant(&self, code: u8) -> bool { self.class(code) <= b'Q' }
    fn mark(&self, cell: i32) -> u8 { if cell < 0 { 0 } else { self.marks[cell as usize] } }

    /// Where each sound stands in its word and phrase.
    fn mark_positions(&mut self) {
        self.marks[1..].fill(b' ');
        let mut current = b' ';
        let mut dash = -1;
        for c in (self.start..=self.end).rev() {
            let code = self.c(c);
            let mut initial = |w: &mut Self| { if dash != -1 && c < dash { for m in c + 1..=dash { w.marks[m as usize] = b'I'; } } dash = -1; };
            if self.class(code) != b's' { self.marks[c as usize] = current; }
            else if code == b' ' {
                let looked = if matches!(self.t[3][c as usize + 1], b'~' | b' ') { c + 2 } else { c + 1 };
                current = if self.t[3][looked as usize] == b'~' { b'F' } else { b'P' };
                initial(self);
            }
            else if code == b'#' { current = b'#'; initial(self); }
            else if code == b'-' { current = b' '; dash = c; }
            else { self.marks[c as usize] = current; }
        }
    }

    fn duration(&mut self, cell: i32, value: i32) -> i32 {
        let i = cell as usize;
        let code = self.c(cell);
        if code == b'#' { return if cell == self.start || cell == self.end { 15 } else { match self.t[3][i] { b'.' => 400, b',' => 200, _ => 150 } }; }
        if code == b'?' { return if self.c(cell - 1) == b'#' { 15 } else { 70 }; }
        if self.feature(code) == 8 { return value; }
        let (mut inherent, mut minimum) = (self.p.inherent_durations[code as usize] as i32, self.p.minimum_durations[code as usize] as i32);
        if matches!(code, b'i' | b'U' | b'I') && self.c(cell + 1) == b'r' { (inherent, minimum) = (180, 100); }
        let mark = self.mark(cell);
        let vowel = self.vowel_like(code);
        let own = self.class(code);
        let mut scale = 100;
        if mark == b'#' {
            if vowel { scale = 180; } else if cell - 1 > 1 {
                let mut p = cell - 1;
                while self.mark(p) == b'#' && self.consonant(self.c(p)) { p -= 1; }
                if self.mark(p) == b'#' && self.class(self.c(p)) == b'V' { scale = 180; }
            }
        }
        if mark == b'#' || mark == b'P' { if own == b'L' && self.class(self.c(cell - 1)) == b'V' { scale = scale * 7 / 5; } } else if vowel { scale = scale * 3 / 5; }
        if vowel && !matches!(mark, b'F' | b'#' | b'P') { scale = scale * 17 / 20; }
        let mut stretch = scale;
        if vowel && polysyllabic(&self.t[0], self.start, self.end, cell) { stretch = scale * 4 / 5; }
        if self.consonant(code) && mark != b'I' { stretch = stretch * 17 / 20; }
        let stress = self.t[2][i];
        if matches!(stress, b' ' | b'F' | b'S') {
            if stress != b'S' { minimum /= 2; }
            stretch = self.stress_factor(cell) * stretch / 100;
        }
        if own == b'V' || self.feature(code) & 1 != 0 {
            let mut f = self.following_factor(cell + 1);
            if f != 0 { if own == b'V' && mark != b'#' && mark != b'P' { f = f * 3 / 10 + 70; } stretch = f * stretch / 100; }
        }
        let f = self.cluster_factor(cell);
        if f != 100 { stretch = f * stretch / 100; }
        let short = |v: i32| v as i16 as i32;
        let mut d = short((inherent - minimum) * stretch / 100 + minimum).max(minimum);
        let next = self.c(cell + 1);
        let last = next == b'#' || next == LINK;
        if self.consonant(code) && self.t[1][i] == b'+' { d = short(d * 18 / 10); }
        if self.feature(code) == 0x10 && last { d = short(d * if code == b'z' { 16 } else { 15 } / 10); }
        let floor = match code { b'b' => 155, b'd' => 165, b'g' => 130, b'k' | b'p' => 180, b't' => 140, _ => 0 };
        if floor > 0 && (own == b'P' || own == b'Q') && last { d = d.max(floor); }
        if self.t[1][i] == b'*' { d = short(d * 13 / 10); }
        if !self.several {
            d = short(d * 11 / 10);
            if self.c(cell - 1) == b'#' { if code == b'm' { d = 75; } else if code == b'l' && next != b'A' { d = 130; } }
            return d;
        }
        match stress {
            b' ' | b'F' => if mark == b'#' && code == b'$' { d = short(d * 75 / 100); },
            b'P' | b'Z' => d = short(d * if b"1FHcfl".contains(&self.t[4][i]) { 90 } else { 85 } / 100),
            b'S' => d = short(d * 95 / 100),
            _ => {}
        }
        if mark == b'P' || mark == b'#' { d = short(d * self.final_scale / 100); }
        d = short(d * self.scale / 100);
        if self.c(cell) == LINK { self.t[0][i] = b'#'; d = 0; }
        d
    }
    fn stress_factor(&self, cell: i32) -> i32 {
        let code = self.c(cell);
        if self.feature(code) & 1 != 0 && code != b'h' && self.class(self.c(cell + 1)) == b'V' { 40 } else if self.vowel_like(code) && self.mark(cell) == b' ' { 50 } else { 70 }
    }
    fn skip_breaks(&self, mut cell: i32) -> i32 { while matches!(self.c(cell), b'-' | b'~') { cell += 1; } cell }
    fn following_factor(&self, cell: i32) -> i32 {
        let cell = self.skip_breaks(cell);
        let code = self.c(cell);
        if self.feature(code) & 1 != 0 { self.p.after_approximant_factors[self.c(self.skip_breaks(cell + 1)) as usize] as i32 } else { self.p.following_factors[code as usize] as i32 }
    }
    fn cluster_factor(&self, cell: i32) -> i32 {
        let own = self.class(self.c(cell));
        let last = |c: i32| matches!(self.mark(c), b'#' | b'P');
        let mut factor = 100;
        let mut p = self.skip_breaks(cell + 1);
        let mut code = self.c(p);
        let mut boundary = code == b'#' || (code == b' ' && last(cell));
        while self.feature(code) == 8 { p += 1; code = self.c(p); }
        if own == b'V' && self.class(code) == b'V' { factor = 120; } else if own <= b'Q' && self.class(code) <= b'Q' && !boundary { factor = 70; }
        p = cell - 1;
        while matches!(self.c(p), b'~' | b'-') && p > 2 { p -= 1; }
        code = self.c(p);
        boundary = code == b'#' || (matches!(code, b' ' | b'=') && last(p - 1));
        while self.feature(code) == 8 { p -= 1; code = self.c(p); }
        let previous = self.class(code);
        if previous == b'V' && own == b'V' { return 70; }
        if previous <= b'Q' && own <= b'Q' && !boundary { return if factor == 100 { 70 } else { 50 }; }
        factor
    }

    fn find_unit(&self, at: i32) -> (usize, i32) {
        let dash = self.c(at + 1) == b'-';
        let (next, right) = if dash { (at + 3, self.c(at + 2)) } else { (at + 2, self.c(at + 1)) };
        let (list, unit) = self.p.unit_pair(self.c(at), right, dash);
        if let Some(lengths) = self.p.unit_lists.get(&list).filter(|_| list > 0) {
            for n in (1..=lengths.len()).rev() {
                if self.end - next + 1 < n as i32 { continue; }
                if let Some(u) = lengths[n - 1].get(&self.t[0][next as usize..next as usize + n]) { return (*u, next + n as i32 - 1); }
            }
        }
        (unit, next - 1)
    }
    fn assign_units(&mut self) {
        let mut at = self.start;
        while at < self.end {
            let (unit, last) = self.find_unit(at);
            let p = self.p;
            let mut phones = p.unit_frames[unit - 1].iter();
            for c in at..=last {
                let code = self.c(c);
                if code == b'-' { continue; }
                let n = *phones.next().unwrap_or(&0);
                self.frames[c as usize] += n as i16;
                self.closures[c as usize] = if matches!(code, b'?' | b'b' | b'd' | b'g' | b'k' | b'p' | b't') { n } else { 0 };
            }
            at = last;
        }
    }
    fn fit_durations(&mut self) {
        let mut warps = 0;
        for c in self.start..=self.end {
            let i = c as usize;
            let frames = self.frames[i] as i32;
            if frames == 0 { continue; }
            if self.durations[i] <= 0 { self.durations[i] = 1; }
            let (mut onset, mut offset, mut middle) = (0, 0, frames);
            if self.c(c) != b'#' {
                if self.closures[i] as i32 > frames >> 1 { self.closures[i] = (frames >> 1) as u8; }
                let closure = self.closures[i] as i32;
                onset = ((frames - closure) >> 2) as i16 as i32;
                if onset == 0 { onset = 1; }
                offset = if closure == 0 { onset } else { closure };
                middle = (frames - onset - offset) as i16 as i32;
            }
            let rest = (self.durations[i] as i32 * 10) as i16 as i32 - (onset + offset) * 40;
            if middle > 0 && ((rest / middle) as i16) < 0 { self.durations[i] = (((onset + offset) * 40 + 5) / 10) as i16; }
            if warps < 0xEFC { warps += (onset > 0) as i32 + (middle > 0) as i32 + (offset > 0) as i32; } else { self.durations[i] = (frames * 40 / 10) as i16; }
        }
    }

    fn event_times(&self, st: &State) -> Vec<(EventKind, i32)> {
        let n = self.end as usize + 2;
        let mut anchors = vec![0u8; n];
        for (c, a) in anchors.iter_mut().enumerate().skip(1) { if c <= st.end as usize { *a = st.anchors[c]; } }
        let s = self.start as usize;
        if st.events.first() == Some(&Mark::Sentence) && anchors[s] == 0 {
            let mut c = s;
            while c <= self.end as usize && anchors[c] == 0 { c += 1; }
            anchors[s] = 1;
            anchors[c] = anchors[c].wrapping_sub(1);
        }
        let mut out = vec![];
        let mut queue = st.events.iter();
        let mut time = 0;
        for c in s..=self.end as usize {
            for _ in 0..anchors[c] { let Some(e) = queue.next() else { break }; out.push((match e { Mark::Marker(v) => EventKind::Marker(*v), _ => EventKind::Other }, time)); }
            if self.t[0][c] != b'-' { out.push((EventKind::Phone, time)); }
            time += self.durations[c] as i32;
        }
        out
    }

    fn intonation(&self, st: &State) -> Vec<(i16, i16)> {
        let mut points: Vec<(i32, i16)> = st.points.clone();
        let mut running = 0u16;
        let mut number = 0;
        for c in self.start as usize..=self.end as usize {
            let index = st.point_index[c] as usize;
            if index != 0 {
                while number < index { if let Some(p) = points.get_mut(number) { p.0 += running as i16 as i32; } number += 1; }
                number = index;
            }
            running = running.wrapping_add(self.durations[c] as u16);
        }
        let mut m = Melody { targets: vec![Target { flag: 0, value: 0, time: 0 }, Target { flag: b'0', value: 0, time: 0 }], baseline: 0, total: 0 };
        let mut kind = 4;
        for c in self.start as usize..=self.end as usize {
            let mark = self.t[4][c];
            for r in tones(mark) { m.add(&self.p.tones[*r], self.durations[c]); }
            match mark { b'S' => kind = 0, b'q' => kind = 2, b'W' => kind = 3, _ => {} }
            m.total = m.total.wrapping_add(self.durations[c] as u16);
        }
        for (time, value) in points {
            let mut at = 1;
            while at < m.targets.len() && time >= m.targets[at].time as i32 { at += 1; }
            m.targets.insert(at, Target { flag: b'*', value, time: time as u16 });
        }
        while m.total as i32 - m.last().time as i32 > 3100 { let t = m.last().time as i32 + 3000; m.copy_last(t); }
        if m.total > m.last().time { let t = m.total as i32; m.copy_last(t); }
        self.decline(&m, kind)
    }
    /// The voice sinks slowly during a sentence.
    fn decline(&self, m: &Melody, kind: usize) -> Vec<(i16, i16)> {
        let partial = (self.start + 1..self.end).fold(0u16, |s, c| s.wrapping_add(self.durations[c as usize] as u16));
        let mut length = (self.durations[self.start as usize] as u16).wrapping_add(partial) as i16 as i32;
        let mut divisor = 1;
        while length > 512 { length /= 2; divisor *= 2; }
        let quotient = (partial as i32 / divisor) as u16 as i32;
        let per_thousand = (1000 / divisor) as u16 as i32;
        let d = self.p.declination[kind];
        let (floor, mut rate) = (d.floor as i32, d.slope as i32);
        let ceiling = (100 - floor) as u16 as i32 * per_thousand;
        if quotient * rate > ceiling { rate = ceiling / quotient; }
        let baseline = m.baseline as i32;
        if baseline > 0 && baseline > rate as u16 as i32 * quotient / per_thousand && quotient != 0 { rate = baseline * per_thousand / quotient + 1; }
        let t = &m.targets[1..];
        let mut out: Vec<(i16, i16)> = (0..t.len()).map(|i| {
            let mut v = t[i].value as i32;
            if t[i].flag != b'*' {
                let at = t[i].time as i32 / divisor;
                v += floor - baseline;
                if length > at as u16 as i32 { v += ((length - at) as u16 as u32).wrapping_mul(rate as u16 as u32) as i32 / per_thousand; }
            }
            let next = t.get(i + 1).map_or(m.total, |x| x.time);
            let step = next.wrapping_mul(10).wrapping_sub(t[i].time.wrapping_mul(10)) as i16;
            (v as i16, if step == 0 { 1 } else { step })
        }).collect();
        if let Some(l) = out.last_mut() { l.1 = 0; }
        out
    }
    fn text(&self, targets: &[(i16, i16)]) -> Vec<u8> {
        let s = self.start as usize;
        let mut t = vec![0x1B, b'/', self.t[0][s], b'['];
        t.extend(self.durations[s].to_string().bytes());
        let mut sum = 0i32;
        for (value, time) in targets { t.extend(format!("({},{})", sum as u16, value).bytes()); sum += *time as u16 as i32 / 10; }
        t.push(b']');
        for c in s + 1..=self.end as usize {
            t.push(self.t[0][c]);
            if self.t[0][c] != b'-' { t.extend(format!("[{}]", self.durations[c]).bytes()); }
        }
        t.extend(b"\x1b/\x1bE ");
        t
    }
}

/// The tone shapes that a melody mark stands for.
fn tones(mark: u8) -> &'static [usize] {
    match mark {
        b'1' => &[0], b'2' => &[4], b'3' => &[2], b'4' => &[3], b'5' => &[1], b'7' => &[10, 5], b'8' => &[5], b'9' => &[6], b'A' => &[13], b'B' => &[17], b'F' => &[18],
        b'H' => &[4, 15], b'I' => &[3, 15], b'L' => &[30], b'O' => &[29], b'P' => &[0, 9], b'T' => &[24], b'U' => &[26], b'X' => &[31], b'Y' => &[22], b'Z' => &[32],
        b']' => &[21], b'a' => &[10], b'b' => &[16], b'c' => &[8], b'f' => &[0, 18], b'h' => &[1, 9], b'j' => &[7], b'l' => &[11], b'p' => &[2, 14], b't' => &[23],
        b'u' => &[25], b'x' => &[27], b'z' => &[28], b'(' => &[19], b')' => &[20], _ => &[],
    }
}
#[derive(Clone, Copy)]
struct Target { flag: u8, value: i16, time: u16 }
struct Melody { targets: Vec<Target>, baseline: i16, total: u16 }
impl Melody {
    fn last(&self) -> Target { self.targets[self.targets.len() - 1] }
    fn copy_last(&mut self, time: i32) { let l = self.last(); self.targets.push(Target { flag: if l.flag == b'*' { b'*' } else { b'0' }, value: l.value, time: time as u16 }); }
    fn add(&mut self, tone: &data::Tone, duration: i16) {
        let n = self.targets.len() - 1;
        if n >= 620 { return; }
        let mut last = self.targets[n].time as i32;
        let mut time = tone.time_offset as i32 + self.total as i32;
        if tone.from_phone_end { time += duration as i32; }
        let mut shift = 0;
        if time < 0 { shift = -time; time = 0; } else if last > time as u16 as i32 {
            shift = (last - time as u16 as i32) / 2;
            if (tone.duration as i32) < shift as u16 as i32 { return; }
            time += shift;
            if n >= 2 && (time as u16) < self.targets[n - 1].time { return; }
            self.targets[n].time = time as u16;
        }
        last = self.targets[n].time as i32;
        if time as u16 as i32 > last {
            let slope = (self.targets[n].value as i32 - self.baseline as i32 - tone.level as i32) / (time - last) as i16 as i32;
            let mut anchor = last;
            while anchor as u16 as i32 + 2500 < time as u16 as i32 {
                anchor += 2400;
                let t = anchor as u16;
                let value = (self.last().value as i32 - (t as i32 - last) as u16 as i32 * slope) as i16;
                self.targets.push(Target { flag: b'0', value, time: t });
            }
            self.targets.push(Target { flag: tone.mark, value: (self.baseline as i32 + tone.level as i32) as i16, time: time as u16 });
        } else { let n = self.targets.len() - 1; self.targets[n].flag = tone.mark; }
        self.baseline = (self.baseline as i32 + tone.baseline_step as i32) as i16;
        self.targets.push(Target { flag: b' ', value: (tone.second_offset as i32 + tone.level as i32 + self.baseline as i32) as i16, time: (tone.duration as i32 - shift as u16 as i32 + time) as u16 });
    }
}

// ---------------------------------------------------------------- units

/// A sound, a word boundary, silence, or the place of a tag.
#[derive(Clone, Debug)]
pub enum Unit { Phone { name: String, duration: f32, pitch: f32 }, Boundary, Silence(f32), Tag(i32) }
impl Unit {
    fn first(&self) -> u8 { match self { Unit::Phone { name, .. } => name.as_bytes()[0], Unit::Boundary => b'#', Unit::Silence(_) => b'S', Unit::Tag(_) => b'\\' } }
    pub fn record(self, flat: Option<i32>) -> Record {
        match self {
            Unit::Phone { name, duration, pitch } => Record::Phone { name, duration, points: vec![RecordPoint { position: 1.0, pitch: flat.map_or(pitch, |p| p as f32), amplitude: 0.0 }] },
            Unit::Silence(d) => Record::Phone { name: "SIL".into(), duration: d, points: vec![] },
            Unit::Boundary => Record::Boundary,
            Unit::Tag(_) => Record::Control(Control::Other),
        }
    }
}

/// How many steps a pitch is above 50 Hz. 48 steps are an octave.
pub fn pitch_steps(hertz: i32) -> i32 {
    match hertz.max(1) {
        25 => -47, 100 => 47, 200 => 95, 800 => 191, 12800 => 383,
        h if h >= 50 => (48.0 * (h as f64 / 50.0).log2()).floor() as i32,
        h => -((48.0 * (50.0 / h as f64).log2()).floor() as i32),
    }
}

struct Parsed { phones: Vec<u8>, durations: Vec<i32>, pitch: Vec<f32> }
fn number(t: &[u8], mut at: usize) -> Option<(i32, usize)> {
    while t.get(at).is_some_and(|c| b" \t\n\r\x0b\x0c".contains(c)) { at += 1; }
    let negative = t.get(at) == Some(&b'-');
    if matches!(t.get(at), Some(b'+' | b'-')) { at += 1; }
    let first = at;
    let mut v = 0i32;
    while let Some(c) = t.get(at).filter(|c| c.is_ascii_digit()) { v = v.wrapping_mul(10).wrapping_add((*c - b'0') as i32); at += 1; }
    (at > first).then_some((if negative { -v } else { v }, at))
}
fn parse(t: &[u8]) -> Parsed {
    let mut points = vec![];
    let (mut time, mut value) = (0, 0);
    for i in 0..t.iter().position(|c| *c == b']').unwrap_or(t.len()) {
        if t[i] != b'(' { continue; }
        if let Some((n, next)) = number(t, i + 1) { time = n; if t.get(next) == Some(&b',') { if let Some((n, _)) = number(t, next + 1) { value = n; } } }
        points.push((time, value));
    }
    points.push((0x7FFF_FFFF, 0));
    let mut p = Parsed { phones: vec![], durations: vec![], pitch: vec![] };
    let mut ends = vec![];
    let mut total = 0;
    for i in 0..t.iter().position(|c| *c <= 0x14).unwrap_or(t.len()) {
        if t[i] != b'[' || i == 0 { continue; }
        let d = number(t, i + 1).map_or(0, |n| n.0);
        total += d;
        p.phones.push(t[i - 1]);
        p.durations.push(d);
        ends.push(total);
    }
    let mut i = 0;
    for end in ends {
        while i + 2 < points.len() && points[i + 1].0 < end { i += 1; }
        let (a, b) = (points[i], points[(i + 1).min(points.len() - 1)]);
        let span = (b.0 as f64 - a.0 as f64) as f32;
        let f = (end as f64 - a.0 as f64) / span as f64;
        p.pitch.push(((1.0 - f) * a.1 as f64 + b.1 as f64 * f) as f32);
    }
    p
}

const FAR: i32 = 1_900_000_000;
struct Builder<'a> { p: &'a Prosody, a: Parsed, starts: Vec<i32>, tags: Vec<(i32, i32)>, steps: i32, one_character: bool }

pub fn build_units(p: &Prosody, a: &Analysis, transcribed: &[u8], steps: i32, one_character: bool) -> Vec<Unit> {
    let mut b = Builder { p, a: parse(&a.text), starts: vec![], tags: vec![], steps, one_character };
    for (kind, time) in &a.events { match kind { EventKind::Marker(v) => b.tags.push((time * 10, *v)), EventKind::Phone => b.starts.push(time * 10), EventKind::Other => {} } }
    b.tags.push((2_000_000_000, -1));
    let mut t = transcribed.to_vec();
    // The first round only corrects some sounds; the second one keeps the result.
    b.build(&mut t);
    b.build(&mut t)
}
impl Builder<'_> {
    fn phone(&self, i: usize) -> u8 { self.a.phones.get(i).copied().unwrap_or(0) }
    fn hertz(&self, i: usize) -> f64 {
        let Some(last) = self.a.pitch.len().checked_sub(1) else { return 110.0 };
        2f64.powf((self.a.pitch[i.min(last)] as f64 - (95 - self.steps) as f64) * 0.020833333333333332) * 50.0
    }
    fn build(&self, t: &mut [u8]) -> Vec<Unit> {
        let mut u: Vec<Unit> = vec![];
        let (mut boundary, mut after_r, mut stressed) = (false, false, false);
        let (mut current, mut following) = (110.0f64, 110.0f64);
        let (mut last, mut placed, mut i) = (0, 0, 0);
        let sound = |name: String, pitch: f64| Unit::Phone { name, duration: 1.0, pitch: pitch as f32 };
        while i < t.len() && t[i] != 0 {
            let mut code = t[i];
            let real = self.phone(last);
            if real == b'#' || (real == b'?' && self.a.durations[last] != 70) {
                if !boundary { u.push(Unit::Boundary); }
                u.push(Unit::Silence((self.a.durations[last] as f64 * 0.001f32 as f64) as f32));
                u.push(Unit::Boundary);
                boundary = true;
                last += 1;
                continue;
            }
            if real == b'?' { last += 1; continue; }
            if code == real {
                current = self.hertz(last);
                if self.phone(last + 1) != 0 { following = self.hertz(last + 1); }
                last += 1;
            } else if code == b'R' {
                current = self.hertz(last);
                last += 1;
            } else if code == b't' && real == b'd' {
                code = b'R';
                t[i] = code;
                current = self.hertz(last);
                last += 1;
            } else if (code == 0x91 && real == b'$') || (code == b'$' && real == b'i') {
                code = real;
                t[i] = code;
                current = self.hertz(last);
                last += 1;
            }
            let next = t.get(i + 1).copied().unwrap_or(0);
            if b"#.,;():!".contains(&code) {
                if !boundary { u.push(Unit::Boundary); }
                if b",;:)".contains(&code) { lengthen(&mut u, 1.2); }
            } else if matches!(code, 0x16 | b' ' | b'?') {
                if !boundary { u.push(Unit::Boundary); boundary = true; }
            } else if b"~`%-\x0e\x10M\x9d\x11\x19G".contains(&code) {
            } else if code == b'"' || code == b'\'' {
                stressed = true;
            } else if (code == b't' && next == b'S') || (code == b'd' && next == b'Z') {
                current = following;
                u.push(sound(if code == b'd' { "JH" } else { "CH" }.into(), following));
                last += 1;
                boundary = false;
                i += 1;
            } else if code == b'$' && next == b'r' {
                current = following;
                u.push(sound(if stressed { "ER1" } else { "ER0" }.into(), following));
                (boundary, after_r, stressed) = (false, true, false);
            } else {
                let Some(e) = self.p.phone_names[code as usize].as_ref().filter(|e| !e.name.is_empty()) else { i += 1; continue };
                let b = e.name.as_bytes();
                if !(after_r && b[0] == b'R') && b[0] != b' ' && b[0] != b'#' {
                    let mut name = e.name.clone();
                    if e.vowel {
                        if code == b'$' { stressed = false; }
                        name.push(if stressed { '1' } else { '0' });
                        stressed = false;
                    }
                    u.push(sound(name, current));
                    boundary = false;
                }
                after_r = b.len() > 1 && b[1] == b'R';
            }
            if boundary { while self.starts.get(last).copied().unwrap_or(FAR) >= self.tags[placed].0 { u.push(Unit::Tag(self.tags[placed].1)); placed += 1; } }
            i += 1;
        }
        if !boundary { u.push(Unit::Boundary); }
        if !self.one_character { u.push(Unit::Silence(0.36)); }
        u.push(Unit::Boundary);
        lengthen(&mut u, 1.3);
        u
    }
}
/// The last sounds of a phrase are longer.
fn lengthen(u: &mut [Unit], value: f32) {
    let mut marked = false;
    for i in (0..u.len().saturating_sub(1)).rev() {
        if b"AEIOU".contains(&u[i + 1].first()) { return; }
        if marked && matches!(u[i], Unit::Boundary) { return; }
        if let Unit::Phone { duration, .. } = &mut u[i] { *duration = value; marked = true; }
    }
}
