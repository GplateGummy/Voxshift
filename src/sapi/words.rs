//! Pronunciation: the dictionaries, and the rules for words that aren't in them.

use super::data::{Dictionary, Prosody};
use super::rules::{Abort, Machine, State, CELLS, EMPTY};

/// Reads sounds in the ARPAbet spelling, like "HH AH0 L OW1".
pub fn from_arpabet(p: &Prosody, text: &[u8]) -> Option<Vec<u8>> {
    let mut out = vec![];
    for name in text.split(|c| *c == b' ').filter(|n| !n.is_empty()) {
        let last = name[name.len() - 1];
        let (name, stress) = if last.is_ascii_digit() { (&name[..name.len() - 1], last) } else { (name, b'0') };
        match stress { b'1' => out.push(b'\''), b'2' => out.push(b'`'), _ => {} }
        let code = if stress == b'0' && name == b"AH" { b'$' } else { p.phone_codes.iter().copied().find(|c| p.phone_names[*c as usize].as_ref().is_some_and(|n| n.name.as_bytes() == name))? };
        match code { 0 => return None, b'X' => out.extend(b"dZ"), b'Q' => out.extend(b"tS"), b'e' => out.extend(b"er"), c => out.push(c) }
    }
    Some(out)
}

const HOMOGRAPHS: usize = 53;
const VERBS: usize = 54;

pub fn native(m: &mut Machine, st: &mut State, number: usize, start: i32, end: &mut i32) -> Result<bool, Abort> {
    Ok(match number {
        // Number the syllables from the back.
        3 => {
            let mut count = 1;
            for c in (start..=*end).rev() { if st.t(1, c) == b'-' { if count < 10 { st.set(4, c, b'0' + count); } count = count.saturating_add(1); } }
            true
        }
        4 => { for c in start..=*end { st.set(4, c, b' '); } true }
        23 => { for c in start..=*end { let v = st.t(2, c); st.set(1, c, v); } true }
        30 => return morphology(m, st, start, end),
        31 => { for c in start..=*end { let v = st.t(1, c); for t in 2..=4 { st.set(t, c, v); } } true }
        42 => expand_optional_suffix(st, start, end),
        52 => { for c in start..=*end { let v = st.t(4, c); st.set(1, c, v); } true }
        n => {
            let d = m.dictionaries;
            let found = d.dictionaries.get(&n).is_some_and(|d| lookup(d, st, start, end));
            match n { HOMOGRAPHS => m.homograph_found = found, VERBS => m.verb_found = found, _ => {} }
            found
        }
    })
}

fn lookup(d: &Dictionary, st: &mut State, start: i32, end: &mut i32) -> bool {
    if start < 1 || *end < start || *end - start + 1 > 31 { return false; }
    let Some(entry) = d.words.get(&st.tiers[0][start as usize..=*end as usize]) else { return false };
    let mut last = [*end; 5];
    let mut at = 0;
    for (i, f) in d.fields.iter().enumerate() {
        let mut c = start;
        let is_last = i == d.fields.len() - 1;
        while at < entry.len() && (is_last || entry[at] != f.separator) { st.set(f.tier, c, entry[at]); c += 1; at += 1; }
        at += 1;
        last[f.tier] = c - 1;
    }
    let new_end = last[1..].iter().copied().fold(start, i32::max);
    for t in 1..=4 { for c in last[t] + 1..=new_end { st.set(t, c, EMPTY); } }
    *end = new_end;
    true
}

/// Takes endings off a word until the rest is in a dictionary.
fn morphology(m: &mut Machine, st: &mut State, start: i32, end: &mut i32) -> Result<bool, Abort> {
    m.homograph_found = false;
    m.verb_found = false;
    m.apply_group(st, 57, start, end)?;
    let mut found = m.homograph_found || m.verb_found;
    while !found {
        let fired = m.apply_group(st, 56, start, end)?;
        if fired { m.apply_group(st, 57, start, end)?; }
        found = m.homograph_found || m.verb_found;
        if !fired { break; }
    }
    m.apply_group(st, if found { 58 } else { 59 }, start, end)?;
    Ok(found)
}

/// "cat(s)" becomes "cat or cats".
fn expand_optional_suffix(st: &mut State, start: i32, end: &mut i32) -> bool {
    if start + 2 * (*end - start + 1) + 4 >= CELLS as i32 { return false; }
    let Some(open) = (start..=*end).find(|c| st.t(1, *c) == b'(') else { return false };
    let Some(close) = (open..=*end).find(|c| st.t(1, *c) == b')') else { return false };
    let part = |a: i32, b: i32| &st.tiers[0][a as usize..b as usize];
    let (stem, suffix, rest) = (part(start, open), part(open + 1, close), part(close + 1, *end + 1));
    let new = [stem, rest, b" or ", stem, suffix, rest].concat();
    for (i, v) in new.iter().enumerate() { st.set(2, start + i as i32, *v); st.set(1, start + i as i32, *v); }
    *end = start + new.len() as i32 - 1;
    true
}
