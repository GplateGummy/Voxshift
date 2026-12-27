//! The rule machine. Most of what the engine knows about English is written as
//! rules in a small code of its own: "this letter, between these, becomes that
//! sound". This runs that code over the text.

use super::data::{self, Dictionaries, Module, Procedure};
use super::{analyser, words};

pub const CELLS: usize = 0x582;
pub const EDGE: u8 = data::RULE_EDGE;
pub const EMPTY: u8 = 0x7E;
const TAIL_START: i32 = 0x501;
const STOP_CELL: i32 = 0x500;
const END: u8 = 0xFF;

/// The text while it is being worked on, in five rows: sounds, spelling, word
/// kinds and so on. Row numbers count from 1, like in the rules.
#[derive(Clone)]
pub struct State {
    pub tiers: [[u8; CELLS]; 5],
    pub anchors: [u8; CELLS],
    pub start: i32,
    pub end: i32,
    /// 0 is fast, 1 is careful.
    pub duration_style: i32,
    pub events: Vec<Event>,
    pub durations: [i16; CELLS],
    pub point_index: [i16; CELLS],
    pub points: Vec<(i32, i16)>,
    pub multiple_words: bool,
    pub transcribed: Vec<u8>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Event { Sentence, Word, Pause, Marker(i32) }
impl State {
    pub fn new() -> Box<State> {
        let mut s = Box::new(State { tiers: [[0; CELLS]; 5], anchors: [0; CELLS], start: 0, end: 0, duration_style: 0, events: vec![], durations: [0; CELLS], point_index: [0; CELLS], points: vec![], multiple_words: false, transcribed: vec![] });
        for t in &mut s.tiers { t[1..TAIL_START as usize].fill(b' '); }
        s
    }
    pub fn t(&self, tier: usize, cell: i32) -> u8 { self.tiers[tier - 1][cell as usize] }
    pub fn set(&mut self, tier: usize, cell: i32, v: u8) { self.tiers[tier - 1][cell as usize] = v; }
    fn move_cell(&mut self, from: i32, to: i32) { for t in &mut self.tiers { t[to as usize] = t[from as usize]; } }
}

/// The rules want more room than there is.
#[derive(Debug)]
pub struct Abort;
type Res = Result<bool, Abort>;

#[derive(Clone, Copy, PartialEq)]
pub enum Part { /// Stress and melody.
    Accents, /// Phrases and word kinds.
    Phrasing, /// Pronunciation.
    Words }

#[derive(Clone, Copy, Default)]
struct Entry { kind: u8, count: u8, pc: usize, tier: usize, skip: i32, position: i32 }
struct Frame { rule: usize, position: i32, end: i32, histogram: [i32; 256], advance: i32, keep_largest: bool, fired: bool, input: usize, output: usize }

pub struct Machine<'a> {
    module: &'a Module,
    pub part: Part,
    pub dictionaries: &'a Dictionaries,
    pub homograph_found: bool,
    pub verb_found: bool,
    pub failed: bool,
    pub overflowed: bool,
    tail_top: i32,
    code: &'a [u8],
    pc: usize,
    input_tier: usize,
    output_tier: usize,
    saved_focus_tier: usize,
    saved_context_tier: usize,
    saved_test_tier: usize,
    skip: i32,
    focus_length: i32,
    context: i32,
    direction: i32,
    current: u8,
    series_register: u8,
    variables: [u8; 33],
    dirty: bool,
    repeat_fresh: bool,
    depth: usize,
    stack: [Entry; 24],
}

fn is_count_test(op: u8) -> bool { matches!(op, 0xF2 | 0xF3 | 0xF9..=0xFC) }
fn maximum_count(v: u8) -> i32 { if v == 0xDC { 2200 } else { v as i32 } }

impl<'a> Machine<'a> {
    pub fn new(module: &'a Module, part: Part, dictionaries: &'a Dictionaries) -> Self {
        Machine {
            module, part, dictionaries, homograph_found: false, verb_found: false, failed: false, overflowed: false, tail_top: TAIL_START, code: &[], pc: 0, input_tier: 0, output_tier: 0,
            saved_focus_tier: 1, saved_context_tier: 1, saved_test_tier: 1, skip: 0, focus_length: 0, context: 0, direction: 1, current: 0, series_register: 0, variables: [0; 33], dirty: false, repeat_fresh: true, depth: 0, stack: [Entry::default(); 24],
        }
    }
    pub fn begin(&mut self, with_tail: bool) {
        self.failed = false;
        self.overflowed = false;
        if with_tail { self.tail_top = TAIL_START; }
    }
    fn careful(&self) -> bool { self.part == Part::Accents }

    pub fn call(&mut self, st: &mut State, number: usize, start: i32, end: &mut i32) -> Res {
        let result = match self.module.procedures.get(&number) {
            Some(Procedure::Group) => self.apply_group(st, number, start, end)?,
            Some(Procedure::GroupTrue) => { self.apply_group(st, number, start, end)?; true }
            Some(Procedure::GroupFalse) => { self.apply_group(st, number, start, end)?; false }
            Some(Procedure::Native) => match self.part {
                Part::Accents => analyser::accents(self, st, number, start, end)?,
                Part::Phrasing => analyser::phrasing(self, st, number, start, end)?,
                Part::Words => words::native(self, st, number, start, end)?,
            },
            None => false,
        };
        if self.careful() && self.tail_top <= *end { self.overflowed = true; return Err(Abort); }
        Ok(result)
    }
    fn fail(&mut self) { if self.careful() { self.overflowed = true; } else { self.failed = true; } }

    pub fn apply_group(&mut self, st: &mut State, group: usize, start: i32, end: &mut i32) -> Res {
        if start < 0 || *end + 2 >= CELLS as i32 || *end < start - 1 { self.fail(); return Ok(false); }
        let first = start + 1;
        // Make room for an edge on both sides.
        for c in (start..=*end).rev() { st.move_cell(c, c + 1); st.anchors[c as usize + 1] = st.anchors[c as usize]; }
        for t in &mut st.tiers { t[*end as usize + 2] = EDGE; t[start as usize] = EDGE; }
        st.anchors[*end as usize + 2] = 0;
        st.anchors[start as usize] = 0;
        *end += 1;
        let mut f = Frame { rule: 0, position: 0, end: *end, histogram: [0; 256], advance: 0, keep_largest: false, fired: false, input: 1, output: 1 };
        self.output_tier = 1;
        self.input_tier = 1;
        self.dirty = false;
        self.series_register = 0;
        self.variables = [0; 33];
        for c in first..=f.end { f.histogram[st.t(1, c) as usize] += 1; }
        f.histogram[EDGE as usize] = 2;
        let (rule_first, rule_last) = self.module.groups.get(&group).copied().unwrap_or((1, 0));
        f.rule = rule_first - 1;
        while f.rule < rule_last {
            if self.failed { break; }
            f.rule += 1;
            self.run_rule(st, &mut f, first)?;
        }
        let stopped = self.failed && f.rule < rule_last;
        *end = f.end - 1;
        for c in first..=f.end { st.move_cell(c, c - 1); st.anchors[c as usize - 1] = st.anchors[c as usize]; }
        Ok(!stopped && f.fired)
    }

    fn run_rule(&mut self, st: &mut State, f: &mut Frame, first: i32) -> Result<(), Abort> {
        let module = self.module;
        let number = f.rule;
        let rule = module.rule(number);
        let mut mode = rule.mode();
        if mode > 100 { mode -= 100; }
        if mode == 99 {
            f.input = rule.code[1] as usize;
            f.output = rule.code[2] as usize;
            self.input_tier = f.input;
            self.output_tier = f.output;
            return Ok(());
        }
        if !(1..=16).contains(&mode) || (mode <= 8 && (f.histogram[rule.required1 as usize] == 0 || f.histogram[rule.required2 as usize] == 0)) { return Ok(()); }
        let (left, right) = (first + rule.minimum_left as i32, rule.minimum_right as i32);
        // The first four modes look for one letter; the others try every place.
        let literal = (mode <= 4).then(|| rule.code[1]);
        let (pc, skip) = if literal.is_some() { (2, 1) } else { (1, 0) };
        match mode {
            1 | 3 | 5 | 7 => {
                let once = mode == 3 || mode == 7;
                f.position = left;
                while f.position <= f.end - right {
                    if literal.is_some_and(|l| st.t(self.input_tier, f.position) != l) { f.position += 1; continue; }
                    f.advance = 0;
                    (self.code, self.pc, self.skip) = (&rule.code, pc, skip);
                    let fired = self.try_rule(st, number, f.position + skip, f)?;
                    if once {
                        if fired { f.rule += module.rule(f.rule).skip_on_success; return Ok(()); }
                        f.position += 1;
                    } else { f.position += f.advance + 1; }
                }
            }
            2 | 4 | 6 | 8 => {
                let once = mode == 4 || mode == 8;
                f.position = f.end - right + 1;
                while left <= f.position {
                    if literal.is_none_or(|l| st.t(self.input_tier, f.position) == l) {
                        (self.code, self.pc, self.skip) = (&rule.code, pc, skip);
                        if self.try_rule(st, number, f.position + skip, f)? && once { f.rule += module.rule(f.rule).skip_on_success; return Ok(()); }
                    }
                    f.position -= 1;
                }
            }
            13 => {
                f.keep_largest = true;
                f.position = left;
                while f.position <= f.end - right {
                    let mut fired = false;
                    f.advance = -2;
                    let mut member = 0;
                    while member <= module.rule(f.rule).block_count && !fired {
                        let target = f.rule + member;
                        let r = module.rule(target);
                        if f.histogram[r.required1 as usize] != 0 {
                            (self.code, self.pc, self.skip) = (&r.code, 1, 0);
                            fired = self.try_rule(st, target, f.position, f)?;
                        }
                        member += 1;
                    }
                    f.position += if fired { f.advance + 1 } else { 1 };
                }
                f.rule += module.rule(f.rule).block_count;
                f.keep_largest = false;
            }
            14 | 16 => {
                f.position = f.end - right + 1;
                let mut any = false;
                while left <= f.position {
                    if mode == 16 && any { break; }
                    let mut fired = false;
                    let mut position = f.position;
                    let mut member = 0;
                    while member <= module.rule(f.rule).block_count && !fired {
                        let target = f.rule + member;
                        let r = module.rule(target);
                        if f.histogram[r.required1 as usize] != 0 {
                            (self.code, self.pc, self.skip) = (&r.code, 1, 0);
                            fired = self.try_rule(st, target, f.position, f)?;
                            position = f.position;
                            any |= fired;
                        }
                        member += 1;
                    }
                    f.position = position - 1;
                }
                f.rule += if mode == 16 && any { module.rule(f.rule).skip_on_success } else { module.rule(f.rule).block_count };
            }
            _ => {}
        }
        Ok(())
    }

    fn try_rule(&mut self, st: &mut State, number: usize, position: i32, f: &mut Frame) -> Res {
        if self.careful() && self.tail_top - f.end < 2 { self.overflowed = true; f.fired = false; return Ok(false); }
        if self.failed { return Ok(false); }
        let mut result = false;
        let matched = self.match_focus(st, position, f.end);
        if matched != 0 {
            self.focus_length = matched - f.position;
            self.direction = -1;
            self.context = f.position - 1;
            if self.match_context(st) {
                self.direction = 1;
                self.context = matched;
                if self.match_context(st) && self.apply_action(st, number, f)? { f.fired = true; result = true; }
            }
        }
        if self.dirty { self.dirty = false; self.variables = [0; 33]; }
        self.input_tier = f.input;
        Ok(result)
    }

    // ------------------------------------------------------------ matching

    fn at(&self, i: usize) -> u8 { self.code[i] }
    fn in_class(&self, class: usize, symbol: u8) -> bool { self.module.classes[class - 1][symbol as usize] }
    fn in_series(&self, series: usize, symbol: u8) -> bool { self.module.series[series - 1].members[symbol as usize] }
    fn simple_test(&self, op: u8, operand: u8, symbol: u8) -> bool {
        match op {
            0xF2 => operand != symbol,
            0xF3 => operand == symbol,
            0xF9 => !self.in_series(operand as usize, symbol),
            0xFA => self.in_series(operand as usize, symbol),
            0xFB => !self.in_class(operand as usize, symbol),
            _ => self.in_class(operand as usize, symbol),
        }
    }
    fn variable_accepts(&self, variable: u8, symbol: u8) -> bool {
        let v = self.module.variables[variable as usize - 1];
        if v.class != 0 { self.in_class(v.class, symbol) } else { self.in_series(v.series, symbol) }
    }
    /// A variable takes the first symbol that fits and then stands for it.
    fn variable_matches(&mut self, variable: u8, symbol: u8) -> bool {
        let v = self.variables[variable as usize];
        if v != 0 { return v == symbol; }
        if !self.variable_accepts(variable, symbol) { return false; }
        self.dirty = true;
        self.variables[variable as usize] = symbol;
        true
    }
    fn is_not_variable(&self, variable: u8, symbol: u8) -> bool { let v = self.variables[variable as usize]; !(v != 0 && v == symbol) }

    /// Matches the part that a rule replaces. Gives where it ends, or 0.
    fn match_focus(&mut self, st: &State, mut position: i32, end: i32) -> i32 {
        let skip_empty = |tier: usize, mut p: i32| { while st.t(tier, p) == EMPTY { p += 1; } p };
        let mut skipping = self.skip != 0;
        let mut count = 0;
        loop {
            let op = self.at(self.pc);
            let tier = self.input_tier;
            let single = matches!(op, 0xEA | 0xED | 0xF4 | 0xF7 | 0xF8 | 0xFD) || is_count_test(op) || !matches!(op, 0xEB | 0xEC | 0xEE..=0xF1 | END);
            if single && op != 0xED && op != 0xF4 && skipping { position = skip_empty(tier, position); }
            if single && op != 0xED && op != 0xF4 { self.current = st.t(tier, position); }
            match op {
                0xEA => { if !self.is_not_variable(self.at(self.pc + 1), self.current) { return 0; } }
                0xEB => { position = end + 1; self.skip = 1; skipping = true; self.pc += 1; continue; }
                0xEC => { position = skip_empty(tier, position); self.current = st.t(tier, position); self.skip = 1; skipping = true; self.pc += 1; continue; }
                0xED => {
                    let mut last = position - 1;
                    if skipping { position = skip_empty(tier, position); }
                    self.current = st.t(tier, position);
                    let maximum = maximum_count(self.at(self.pc + 2));
                    let (test, operand) = (self.at(self.pc + 3), self.at(self.pc + 4));
                    if is_count_test(test) {
                        count = 0;
                        while count < maximum {
                            self.current = st.t(tier, position);
                            if self.current == EDGE || !self.simple_test(test, operand, self.current) { break; }
                            last = position;
                            position = skip_empty(tier, position + 1);
                            count += 1;
                        }
                    }
                    if count < self.at(self.pc + 1) as i32 { return 0; }
                    self.skip = 1;
                    skipping = true;
                    self.pc += 6;
                    position = last + 1;
                    continue;
                }
                0xEE | 0xF0 => { self.input_tier = self.saved_focus_tier; self.skip = 0; skipping = false; self.pc += 2; continue; }
                0xEF | 0xF1 => { self.saved_focus_tier = self.input_tier; self.input_tier = self.at(self.pc + 1) as usize; self.skip = 0; skipping = false; self.pc += 2; continue; }
                op if is_count_test(op) => { if self.current == EDGE || !self.simple_test(op, self.at(self.pc + 1), self.current) { return 0; } }
                0xF4 => {
                    let start = self.pc;
                    let mut last = position - 1;
                    if skipping { position = skip_empty(tier, position); }
                    self.current = st.t(tier, position);
                    let maximum = maximum_count(self.at(self.pc + 2));
                    count = 0;
                    if maximum != 0 {
                        loop {
                            self.pc = start + 3;
                            if st.t(self.input_tier, position) == EDGE || !self.match_test_list(st, 0xF4, position) { break; }
                            last = position;
                            position = skip_empty(self.input_tier, position + 1);
                            count += 1;
                            self.current = st.t(self.input_tier, position);
                            if count >= maximum { break; }
                        }
                    }
                    if count < self.at(start + 1) as i32 { return 0; }
                    while self.at(self.pc) != 0xF4 { self.pc += 1; }
                    self.skip = 1;
                    skipping = true;
                    position = last + 1;
                    self.pc += 1;
                    continue;
                }
                0xF7 => {
                    self.pc += 1;
                    if self.current == EDGE || !self.match_test_list(st, 0xF7, position) { return 0; }
                    position += 1;
                    self.skip = 1;
                    skipping = true;
                    self.pc += 1;
                    continue;
                }
                0xF8 => {
                    self.pc += 1;
                    let series = self.at(self.pc) as usize;
                    if !self.in_series(series, self.current) { return 0; }
                    self.series_register = self.module.series[series - 1].indexes[self.current as usize];
                    position += 1;
                    self.skip = 1;
                    skipping = true;
                    self.pc += 1;
                    continue;
                }
                0xFD => { if !self.variable_matches(self.at(self.pc + 1), self.current) { return 0; } }
                END => return position,
                _ => {
                    if self.current != op { return 0; }
                    position += 1;
                    self.skip = 1;
                    skipping = true;
                    self.pc += 1;
                    continue;
                }
            }
            skipping = true;
            position += 1;
            self.skip = 1;
            self.pc += 2;
        }
    }

    /// Several tests on one cell, also on its other rows.
    fn match_test_list(&mut self, st: &State, terminator: u8, position: i32) -> bool {
        let mut pc = self.pc;
        let mut symbol = self.current;
        let mut saved = self.saved_test_tier;
        let mut tier = self.input_tier;
        loop {
            let op = self.at(pc);
            if op == terminator { return true; }
            match op {
                0xEA => { if !self.is_not_variable(self.at(pc + 1), symbol) { return false; } }
                0xEE | 0xF0 => { symbol = st.t(saved, position); tier = saved; self.input_tier = saved; self.current = symbol; }
                0xEF | 0xF1 => {
                    let next = self.at(pc + 1) as usize;
                    symbol = st.t(next, position);
                    saved = tier;
                    self.saved_test_tier = tier;
                    tier = next;
                    self.input_tier = next;
                    self.current = symbol;
                }
                op if is_count_test(op) => { if !self.simple_test(op, self.at(pc + 1), symbol) { return false; } }
                0xFD => { if !self.variable_matches(self.at(pc + 1), symbol) { return false; } }
                _ => {}
            }
            pc += 2;
            self.pc = pc;
        }
    }

    fn skip_from(&self, st: &State, tier: usize, mut p: i32, step: i32) -> i32 { while st.t(tier, p) == EMPTY { p += step; } p }
    fn skip_context(&mut self, st: &State, tier: usize) { if self.skip != 0 { self.context = self.skip_from(st, tier, self.context, self.skip); } }
    fn find_marker(&mut self, marker: u8, number: u8) -> bool {
        let (found, at) = data::find_marker(self.code, self.pc, marker, number);
        self.pc = at;
        found
    }

    /// Matches one element of what must stand beside the focus.
    fn context_element(&mut self, st: &State) -> bool {
        let start = self.pc;
        let tier = self.input_tier;
        let d = self.direction;
        let op = self.at(self.pc);
        let matched;
        match op {
            0xEA => { self.skip_context(st, tier); self.pc += 1; self.current = st.t(tier, self.context); matched = self.is_not_variable(self.at(self.pc), self.current); }
            0xEC => {
                let p = self.skip_from(st, tier, self.context, d);
                self.context = p - d;
                self.skip = d;
                self.current = st.t(tier, p);
                return true;
            }
            0xED => {
                let mut last = self.context - d;
                self.skip_context(st, tier);
                self.current = st.t(tier, self.context);
                let maximum = maximum_count(self.at(self.pc + 2));
                let (test, operand) = (self.at(self.pc + 3), self.at(self.pc + 4));
                let mut count = 0;
                if is_count_test(test) {
                    while count < maximum {
                        self.current = st.t(tier, self.context);
                        if self.current == EDGE || !self.simple_test(test, operand, self.current) { break; }
                        let p = self.skip_from(st, tier, self.context + d, d);
                        count += 1;
                        last = self.context;
                        self.context = p;
                    }
                }
                matched = self.at(self.pc + 1) as i32 <= count;
                self.pc += 5;
                self.context = last;
                self.skip = d;
                return matched;
            }
            0xEE | 0xF0 => { self.input_tier = self.saved_context_tier; self.pc += 1; self.context -= d; self.skip = 0; return true; }
            0xEF | 0xF1 => { self.saved_context_tier = self.input_tier; self.input_tier = self.at(self.pc + 1) as usize; self.pc += 1; self.context -= d; self.skip = 0; return true; }
            0xF2 | 0xF3 => {
                self.skip_context(st, tier);
                self.pc += 1;
                self.current = st.t(tier, self.context);
                matched = self.current != EDGE && self.simple_test(op, self.at(self.pc), self.current);
            }
            0xF4 => {
                let mut last = self.context - d;
                self.skip_context(st, tier);
                self.current = st.t(tier, self.context);
                let maximum = maximum_count(self.at(self.pc + 2));
                let mut count = 0;
                if maximum != 0 {
                    let mut p = self.context;
                    loop {
                        self.pc = start + 3;
                        if st.t(self.input_tier, p) == EDGE || !self.match_test_list(st, 0xF4, p) { break; }
                        last = self.context;
                        p = self.skip_from(st, self.input_tier, self.context + d, d);
                        self.context = p;
                        count += 1;
                        self.current = st.t(self.input_tier, p);
                        if count >= maximum { break; }
                    }
                }
                self.context = last;
                matched = self.at(start + 1) as i32 <= count;
                while self.at(self.pc) != 0xF4 { self.pc += 1; }
            }
            0xF5 => {
                self.pc += 1;
                if self.at(self.pc) != 0 {
                    self.depth += 1;
                    self.stack[self.depth] = Entry { kind: 0xF5, skip: self.skip, tier: self.input_tier, position: self.context, pc: start + 2, count: self.stack[self.depth].count };
                    self.find_marker(0xF5, 0);
                    self.pc += 1;
                }
                self.context -= d;
                return true;
            }
            0xF6 => {
                self.pc += 1;
                match self.at(self.pc) {
                    0 => {}
                    1 => { self.depth += 1; self.stack[self.depth] = Entry { kind: 0xF6, skip: self.skip, tier: self.input_tier, position: self.context, count: 1, pc: start + 2 }; }
                    _ => { self.find_marker(0xF6, 0); self.pc += 1; }
                }
                self.context -= d;
                return true;
            }
            0xF7 => return self.repeat_element(st, start, tier),
            0xF9..=0xFC => {
                self.skip_context(st, tier);
                self.current = st.t(tier, self.context);
                if self.current == EDGE {
                    matched = false;
                    self.pc = if op == 0xFB { start + 1 } else { start };
                } else { self.pc += 1; matched = self.simple_test(op, self.at(self.pc), self.current); }
            }
            0xFD => { self.skip_context(st, tier); self.pc += 1; self.current = st.t(tier, self.context); matched = self.variable_matches(self.at(self.pc), self.current); }
            _ => { self.skip_context(st, tier); self.current = st.t(tier, self.context); matched = self.current == op; }
        }
        self.skip = d;
        matched
    }

    fn repeat_element(&mut self, st: &State, start: usize, tier: usize) -> bool {
        let d = self.direction;
        self.pc = start + 3;
        let mut matched = true;
        if !self.repeat_fresh {
            self.skip_context(st, tier);
            let p = self.context;
            self.current = st.t(tier, p);
            self.repeat_fresh = true;
            matched = self.current != EDGE && self.match_test_list(st, 0xF7, p);
            let e = &mut self.stack[self.depth];
            e.position = self.context + d;
            e.skip = d;
            if !matched { self.depth -= 1; }
            self.skip = d;
            return matched;
        }
        self.depth += 1;
        let e = self.depth;
        self.stack[e].kind = 0xF7;
        self.stack[e].count = 0;
        self.stack[e].tier = self.input_tier;
        self.stack[e].pc = start;
        let mut tier = self.input_tier;
        if self.at(start + 1) != 0 {
            while matched {
                matched = false;
                let p = if self.skip != 0 { self.skip_from(st, tier, self.context, self.skip) } else { self.context };
                self.current = st.t(tier, p);
                self.stack[e].count = self.stack[e].count.wrapping_add(1);
                self.pc = start + 3;
                self.context = p;
                if self.current != EDGE { matched = self.match_test_list(st, 0xF7, p); tier = self.input_tier; }
                self.context += d;
                self.skip = d;
                if self.stack[e].count >= self.at(start + 1) { break; }
            }
        }
        self.stack[e].skip = self.skip;
        if self.stack[e].count == 0 {
            let mut pc = start + 3;
            while self.at(pc) != 0xF7 { pc += 2; }
            self.pc = pc;
        }
        self.stack[e].position = self.context;
        if !matched { self.depth -= 1; }
        self.context -= d;
        matched
    }

    fn run_elements(&mut self, st: &State) -> bool {
        let mut matched = true;
        while self.at(self.pc) != END && matched {
            matched = self.context_element(st);
            self.pc += 1;
            self.context += self.direction;
        }
        matched
    }
    fn match_context(&mut self, st: &State) -> bool {
        self.depth = 0;
        self.skip = self.direction;
        self.repeat_fresh = true;
        let mut matched = true;
        loop {
            self.pc += 1;
            if self.at(self.pc) == END || !matched { break; }
            matched = self.context_element(st);
            self.context += self.direction;
        }
        if matched && self.at(self.pc) == END { return true; }
        // Go back to the last place where there was a choice.
        loop {
            if self.depth < 1 { return matched; }
            let d = self.depth;
            self.stack[d].count = self.stack[d].count.wrapping_add(1);
            let e = self.stack[d];
            (self.context, self.pc, self.input_tier, self.skip) = (e.position, e.pc, e.tier, e.skip);
            match e.kind {
                0xF5 => { self.depth -= 1; matched = self.run_elements(st); }
                0xF6 => {
                    let found = self.find_marker(0xF6, e.count);
                    self.pc += 2;
                    if !found { self.depth -= 1; if matched { return true; } continue; }
                    matched = self.run_elements(st);
                }
                0xF7 => {
                    if self.at(self.pc + 2) < e.count { self.depth -= 1; if matched { return true; } continue; }
                    self.repeat_fresh = false;
                    matched = self.run_elements(st);
                }
                _ => { if matched { return true; } continue; }
            }
            if matched && self.at(self.pc) == END { return true; }
        }
    }

    // ------------------------------------------------------------ changing

    /// Puts what follows aside, so that a procedure has room to work.
    fn park_tail(&mut self, st: &mut State, start: i32, end: i32) -> bool {
        if self.tail_top - (end + 2 - start) < 0 { self.fail(); return false; }
        for c in (start..=end + 1).rev() {
            self.tail_top -= 1;
            st.move_cell(c, self.tail_top);
            st.anchors[self.tail_top as usize] = st.anchors[c as usize];
            st.anchors[c as usize] = 0;
        }
        true
    }
    fn restore_tail(&mut self, st: &mut State, mut end: i32) -> i32 {
        loop {
            let previous = end;
            end += 1;
            if end >= CELLS as i32 || self.tail_top >= CELLS as i32 { self.fail(); return previous; }
            st.move_cell(self.tail_top, end);
            st.anchors[end as usize] = st.anchors[self.tail_top as usize];
            self.tail_top += 1;
            if st.t(1, end) == EDGE { return previous; }
        }
    }
    fn apply_action(&mut self, st: &mut State, number: usize, f: &mut Frame) -> Res {
        self.output_tier = f.output;
        let mut result = true;
        let length = self.focus_length;
        let match_end = f.position + length;
        let count = |st: &State, f: &mut Frame, stop: i32, amount: i32| for c in f.position..stop { f.histogram[st.t(1, c) as usize] += amount; };
        let mut advance;
        if self.at(self.pc + 1) == 0xFE {
            self.pc += 2;
            match self.at(self.pc) as usize {
                1 => advance = length - 1,
                2 => { advance = length - 1; f.position = STOP_CELL; f.rule = self.module.rules.len(); }
                procedure => {
                    count(st, f, match_end, -1);
                    if !self.park_tail(st, match_end, f.end) { f.fired = false; return Ok(false); }
                    f.end = match_end - 1;
                    result = self.call(st, procedure, f.position, &mut f.end)?;
                    let new_end = f.end;
                    if self.tail_top <= new_end { self.failed = true; f.fired = false; return Ok(false); }
                    for c in (new_end + 1..match_end).rev() { st.anchors[new_end as usize] = st.anchors[new_end as usize].wrapping_add(st.anchors[c as usize]); }
                    count(st, f, new_end + 1, 1);
                    advance = if result { new_end - f.position } else { 0 };
                    f.end = self.restore_tail(st, new_end);
                }
            }
        } else {
            let mut new_length = self.module.rule(number).output_length as i32;
            let mut pad = 0;
            self.pc += 1;
            if self.at(self.pc) == 0xE9 {
                if new_length < length { pad = length - new_length; new_length = length; }
                self.pc += 1;
            }
            let delta = new_length - length;
            advance = new_length - 1;
            if f.end + 1 + delta >= CELLS as i32 { self.fail(); return Ok(false); }
            count(st, f, match_end, -1);
            if delta < 0 {
                for c in match_end..=f.end + 1 {
                    st.move_cell(c, c + delta);
                    st.anchors[(c + delta) as usize] = st.anchors[(c + delta) as usize].wrapping_add(st.anchors[c as usize]);
                    st.anchors[c as usize] = 0;
                }
            } else if delta > 0 {
                for c in (match_end..=f.end + 1).rev() { st.move_cell(c, c + delta); st.anchors[(c + delta) as usize] = st.anchors[c as usize]; st.anchors[c as usize] = 0; }
            }
            f.end += delta;
            for c in match_end..match_end + delta { for t in &mut st.tiers { t[c as usize] = EMPTY; } }
            let mut write = f.position;
            while self.at(self.pc) != END {
                match self.at(self.pc) {
                    0xEC => for _ in 0..pad { st.set(self.output_tier, write, EMPTY); write += 1; },
                    0xEE | 0xF0 => { self.output_tier = f.output; self.pc += 1; }
                    0xEF | 0xF1 => { self.output_tier = self.at(self.pc + 1) as usize; self.pc += 1; }
                    0xF8 => { self.pc += 1; st.set(self.output_tier, write, self.module.series_maps[self.at(self.pc) as usize - 1][self.series_register as usize - 1]); write += 1; }
                    0xFD => { self.pc += 1; st.set(self.output_tier, write, self.variables[self.at(self.pc) as usize]); write += 1; }
                    op => { st.set(self.output_tier, write, op); write += 1; }
                }
                self.pc += 1;
            }
            count(st, f, write, 1);
        }
        if f.keep_largest && f.advance >= advance { advance = f.advance; }
        f.advance = advance;
        Ok(result)
    }
}
