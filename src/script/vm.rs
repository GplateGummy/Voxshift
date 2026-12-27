//! Runs the user's Luau. Scripts only pass around small handles; the audio
//! itself stays in Rust, which is what makes live streaming fast enough.

use super::meta::Key;
use super::project::{tidy, Part, Project};
use crate::dsp::analysis::{self, PitchTracker};
use crate::dsp::registry::{FxSpec, ParamKind, EFFECTS};
use crate::dsp::{self, coef, db, offline, step, to_db, wave, Buf, Fx, SR, WAVES};
use mlua::{Error, Function, Lua, MultiValue, Result as LResult, Table, UserData, UserDataMethods, Value, Variadic, VmState};
use parking_lot::Mutex;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

pub type LogFn = Arc<dyn Fn(Log) + Send + Sync>;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Level { Info, Warn, Error }
#[derive(Clone, Debug)]
pub struct Log { pub level: Level, pub text: String }

/// The four scripts, read from disk once.
#[derive(Clone)]
pub struct Program {
    pub project: Project,
    pub text: [String; 3],
}
impl Program {
    pub fn load(p: &Project) -> Result<Program, String> {
        let mut text: [String; 3] = Default::default();
        for (i, part) in Part::ALL.iter().enumerate() { text[i] = p.read(*part)?; }
        Ok(Program { project: p.clone(), text })
    }
    pub fn text(&self, p: Part) -> &str { &self.text[p as usize] }
}

/// What a script holds instead of the audio itself.
#[derive(Clone, Copy)]
struct Handle { gen: u32, idx: u32, file: bool }

struct Slot { buf: Buf, id: u64 }
enum State { Fx(Box<dyn Fx>), Pitch(PitchTracker), Recent(Vec<f32>), Memory(Table), Num(f32), Noise(dsp::noise::Colored) }

/// Audio and effect memory shared by all Engine functions of one VM.
struct Host {
    gen: u32,
    slots: Vec<Slot>,
    /// Live effects, found again each block by where they sit in the chain.
    states: HashMap<u64, (u64, State)>,
    /// How often the same effect was used on the same input this block.
    seen: HashMap<u64, u32>,
    block: u64,
    head: Option<Buf>,
    mic: Option<Buf>,
    held: usize,
}

const NOT_AUDIO: &str = "needs a StreamData or AudioFile as its first argument";
/// About 25 minutes of stereo per script call.
const MAX_HELD: usize = 48_000 * 60 * 50;

fn hash(parts: &[u64]) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}
fn err(s: impl Into<String>) -> Error { Error::RuntimeError(s.into()) }

impl Host {
    fn new() -> Self {
        Host { gen: 1, slots: vec![], states: HashMap::new(), seen: HashMap::new(), block: 0, head: None, mic: None, held: 0 }
    }
    fn begin(&mut self) {
        self.gen = self.gen.wrapping_add(1);
        self.slots.clear();
        self.seen.clear();
        self.held = 0;
        self.head = None;
        self.mic = None;
        self.block += 1;
        if self.block % 512 == 0 {
            // Forget effects that have not been used for a while.
            let old = self.block.saturating_sub(300);
            self.states.retain(|_, (used, _)| *used >= old);
        }
    }
    fn push(&mut self, buf: Buf, id: u64, file: bool) -> LResult<Handle> {
        self.held += buf.len() * buf.channels();
        if self.held > MAX_HELD || self.slots.len() > 20_000 {
            return Err(err("the script made too much audio in one go"));
        }
        self.slots.push(Slot { buf, id });
        Ok(Handle { gen: self.gen, idx: self.slots.len() as u32 - 1, file })
    }
    fn get(&self, h: Handle) -> LResult<&Slot> {
        if h.gen != self.gen {
            return Err(err("this audio is from an earlier block and is gone. Use Engine.Delay or Engine.Memory to keep things"));
        }
        self.slots.get(h.idx as usize).ok_or_else(|| err("unknown audio"))
    }
    /// A stable id for "this function, on this input, the n-th time".
    fn key(&mut self, parent: u64, what: u64) -> u64 {
        let k = hash(&[parent, what]);
        let n = self.seen.entry(k).or_insert(0);
        *n += 1;
        hash(&[k, *n as u64])
    }
    fn state(&mut self, key: u64, make: impl FnOnce() -> State) -> &mut State {
        let b = self.block;
        let e = self.states.entry(key).or_insert_with(|| (b, make()));
        e.0 = b;
        &mut e.1
    }
}

type Shared = Arc<Mutex<Host>>;

impl UserData for Handle {
    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        // `Stream:Pitch(5):Reverb()` reads the same as Engine.Reverb(Engine.Pitch(Stream, 5)).
        m.add_meta_method(mlua::MetaMethod::Index, |lua, _, k: String| {
            let e: Table = lua.named_registry_value("engine")?;
            e.raw_get::<Value>(k)
        });
        m.add_meta_function(mlua::MetaMethod::Add, |lua, (a, b): (Value, Value)| {
            let e: Table = lua.named_registry_value("engine")?;
            e.raw_get::<Function>("Mix")?.call::<Value>((a, b))
        });
        m.add_meta_function(mlua::MetaMethod::Mul, |lua, (a, b): (Value, Value)| {
            let e: Table = lua.named_registry_value("engine")?;
            let (a, b) = if matches!(a, Value::Number(_) | Value::Integer(_)) { (b, a) } else { (a, b) };
            e.raw_get::<Function>(if matches!(b, Value::UserData(_)) { "Multiply" } else { "Volume" })?.call::<Value>((a, b))
        });
        m.add_meta_method(mlua::MetaMethod::ToString, |_, h, ()| Ok(if h.file { "AudioFile" } else { "StreamData" }));
    }
}

fn describe(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Nil) => "nil".into(),
        Some(Value::UserData(_)) => "something else".into(),
        Some(v) => format!("a {}", v.type_name()),
    }
}
fn handle(v: Option<&Value>, name: &str) -> LResult<Handle> {
    if let Some(Value::UserData(u)) = v {
        if let Ok(h) = u.borrow::<Handle>() { return Ok(*h); }
    }
    Err(err(format!("Engine.{name} {NOT_AUDIO}, but got {}", describe(v))))
}
fn handle_n(v: Option<&Value>, name: &str, n: &str) -> LResult<Handle> {
    handle(v, name).map_err(|_| err(format!("Engine.{name} needs audio as its {n} argument, but got {}", describe(v))))
}
fn num(v: Option<&Value>) -> Option<f32> {
    match v { Some(Value::Integer(i)) => Some(*i as f32), Some(Value::Number(n)) if n.is_finite() => Some(*n as f32), _ => None }
}

fn param(e: &FxSpec, i: usize, v: &Value) -> LResult<f32> {
    let p = &e.params[i];
    let bad = |want: String| Err(err(format!("Engine.{}: {} must be {want}, but got {}", e.name, p.name, match v { Value::String(s) => format!("\"{}\"", s.to_string_lossy()), v => describe(Some(v)) })));
    match p.kind {
        ParamKind::Num { min, max, .. } => match num(Some(v)) { Some(n) => Ok(n.clamp(min, max)), None => bad("a number".into()) },
        ParamKind::Bool(_) => match v { Value::Boolean(b) => Ok(*b as u8 as f32), _ => bad("true or false".into()) },
        ParamKind::Choice(list, _) => match v {
            Value::String(s) => match list.iter().position(|l| l.eq_ignore_ascii_case(&s.to_string_lossy())) {
                Some(i) => Ok(i as f32),
                None => bad(format!("one of: {}", list.join(", "))),
            },
            _ => bad(format!("one of: {}", list.join(", "))),
        },
    }
}
fn params(e: &FxSpec, args: &[Value]) -> LResult<Vec<f32>> {
    let mut p: Vec<f32> = e.params.iter().map(|p| p.default()).collect();
    for (i, v) in args.iter().enumerate() {
        match v {
            Value::Nil => {}
            Value::Table(t) if i == 0 => {
                for kv in t.pairs::<Value, Value>() {
                    let (k, v) = kv?;
                    let k = match &k { Value::String(s) => s.to_string_lossy(), _ => return Err(err(format!("Engine.{}: write settings by name, like {{ {} = ... }}", e.name, e.params.first().map_or("Name", |p| p.name)))) };
                    let Some(i) = e.params.iter().position(|p| p.name.eq_ignore_ascii_case(&k)) else {
                        let all: Vec<_> = e.params.iter().map(|p| p.name).collect();
                        return Err(err(format!("Engine.{} has no setting called \"{k}\". It has: {}", e.name, if all.is_empty() { "none".into() } else { all.join(", ") })));
                    };
                    p[i] = param(e, i, &v)?;
                }
                return Ok(p);
            }
            v => {
                if i >= p.len() { return Err(err(format!("Engine.{} takes {} settings, but got more", e.name, p.len()))); }
                p[i] = param(e, i, v)?;
            }
        }
    }
    Ok(p)
}

fn option<'a>(t: &'a Option<Table>, k: &str) -> Option<Value> { t.as_ref().and_then(|t| t.get::<Value>(k).ok()).filter(|v| !v.is_nil()) }
fn choice(t: &Option<Table>, k: &str, list: &[&str], d: usize, name: &str) -> LResult<usize> {
    match option(t, k) {
        None => Ok(d),
        Some(Value::String(s)) => list.iter().position(|l| l.eq_ignore_ascii_case(&s.to_string_lossy())).ok_or_else(|| err(format!("Engine.{name}: {k} must be one of: {}", list.join(", ")))),
        Some(_) => Err(err(format!("Engine.{name}: {k} must be one of: {}", list.join(", ")))),
    }
}

fn build_engine(lua: &Lua, host: &Shared, block: usize, start: Instant) -> LResult<Table> {
    let e = lua.create_table()?;
    for (i, spec) in EFFECTS.iter().enumerate() {
        let h = host.clone();
        e.set(spec.name, lua.create_function(move |_, args: MultiValue| {
            let args: Vec<Value> = args.into_vec();
            let a = handle(args.first(), spec.name)?;
            let p = params(spec, &args[1..])?;
            let mut host = h.lock();
            let src = host.get(a)?;
            let (mut buf, parent) = (src.buf.clone(), src.id);
            let key = host.key(parent, i as u64);
            if spec.stereo { buf.to_stereo(); }
            if a.file {
                let mut fx = (spec.make)();
                dsp::run_on_file(fx.as_mut(), &mut buf, &p);
            } else if let State::Fx(fx) = host.state(key, || State::Fx((spec.make)())) {
                fx.run(&mut buf, &p);
                buf.sanitize();
            }
            host.push(buf, key, a.file)
        })?)?;
    }

    macro_rules! def {
        ($name:literal, |$lua:ident, $h:ident, $args:ident| $body:expr) => {{
            let shared = host.clone();
            e.set($name, lua.create_function(move |$lua, args: MultiValue| {
                let $args: Vec<Value> = args.into_vec();
                #[allow(unused_mut)]
                let mut $h = shared.lock();
                $body
            })?)?;
        }};
    }
    /// Joins two sounds sample by sample.
    fn pair(h: &mut Host, args: &[Value], name: &str, what: u64, f: impl Fn(f32, f32) -> f32) -> LResult<Handle> {
        let (a, b) = (handle_n(args.first(), name, "first")?, handle_n(args.get(1), name, "second")?);
        let (sa, sb) = (h.get(a)?, h.get(b)?);
        let id = hash(&[sa.id, sb.id, what]);
        let n = sa.buf.len().max(sb.buf.len());
        let c = sa.buf.channels().max(sb.buf.channels());
        let out = Buf { ch: (0..c).map(|c| { let (x, y) = (sa.buf.side(c), sb.buf.side(c)); (0..n).map(|i| f(x.get(i).copied().unwrap_or(0.0), y.get(i).copied().unwrap_or(0.0))).collect() }).collect() };
        h.push(out, id, a.file)
    }

    def!("Mix", |_l, h, args| {
        let mut out = Buf::default();
        let (mut ids, mut file) = (vec![1000], None);
        for (i, v) in args.iter().enumerate() {
            if v.is_nil() { continue; }
            let a = handle_n(Some(v), "Mix", ["first", "second", "third"].get(i).unwrap_or(&"next"))?;
            let s = h.get(a)?;
            ids.push(s.id);
            if out.ch.is_empty() { out = s.buf.clone() } else { out.add(&s.buf, 1.0) }
            file.get_or_insert(a.file);
        }
        if out.ch.is_empty() { out = Buf::silence(1, block); }
        h.push(out, hash(&ids), file.unwrap_or(false))
    });
    def!("Blend", |_l, h, args| {
        let m = num(args.get(2)).unwrap_or(0.5).clamp(0.0, 1.0);
        pair(&mut h, &args, "Blend", 1001, |a, b| a + (b - a) * m)
    });
    def!("Subtract", |_l, h, args| pair(&mut h, &args, "Subtract", 1002, |a, b| a - b));
    def!("Multiply", |_l, h, args| pair(&mut h, &args, "Multiply", 1003, |a, b| a * b));
    def!("Duck", |_l, h, args| {
        let (a, k) = (handle_n(args.first(), "Duck", "first")?, handle_n(args.get(1), "Duck", "second")?);
        let amount = num(args.get(2)).unwrap_or(0.7).clamp(0.0, 1.0);
        let key = h.get(k)?.buf.clone();
        let (mut buf, id) = { let s = h.get(a)?; (s.buf.clone(), s.id) };
        let id = h.key(id, 1004);
        let mut local = State::Num(0.0);
        let st = if a.file { &mut local } else { h.state(id, || State::Num(0.0)) };
        if let State::Num(env) = st {
            let (at, re) = (coef(15.0), coef(280.0));
            for i in 0..buf.len() {
                let x = key.ch.iter().fold(0.0f32, |m, c| m.max(c.get(i).copied().unwrap_or(0.0).abs()));
                let t = (x * 12.0).min(1.0);
                *env = t + (*env - t) * if t > *env { at } else { re };
                buf.ch.iter_mut().for_each(|c| c[i] *= 1.0 - amount * *env);
            }
        }
        h.push(buf, id, a.file)
    });
    def!("Tone", |_l, h, args| {
        let a = handle(args.first(), "Tone")?;
        let o = args.get(1).and_then(|v| v.as_table().cloned());
        let hz = num(option(&o, "Frequency").as_ref()).unwrap_or(440.0).clamp(0.01, 20_000.0);
        let lv = num(option(&o, "Level").as_ref()).unwrap_or(0.3).clamp(0.0, 4.0);
        let w = choice(&o, "Wave", WAVES, 0, "Tone")?;
        let (n, id) = { let s = h.get(a)?; (s.buf.len(), s.id) };
        let id = h.key(id, 1005);
        let mut local = State::Num(0.0);
        let st = if a.file { &mut local } else { h.state(id, || State::Num(0.0)) };
        let mut out = vec![0.0; n];
        if let State::Num(ph) = st { out.iter_mut().for_each(|x| *x = wave(w, step(ph, hz)) * lv); }
        h.push(Buf::mono(out), id, a.file)
    });
    def!("Noise", |_l, h, args| {
        let a = handle(args.first(), "Noise")?;
        let o = args.get(1).and_then(|v| v.as_table().cloned());
        let lv = num(option(&o, "Level").as_ref()).unwrap_or(0.2).clamp(0.0, 4.0);
        let c = choice(&o, "Color", dsp::noise::COLORS, 0, "Noise")?;
        let (n, id) = { let s = h.get(a)?; (s.buf.len(), s.id) };
        let id = h.key(id, 1006);
        let mut out = vec![0.0; n];
        if let State::Noise(r) = h.state(id, || State::Noise(dsp::noise::Colored::new(id as u32))) { out.iter_mut().for_each(|x| *x = r.next(c) * lv); }
        h.push(Buf::mono(out), id, a.file)
    });
    def!("Silence", |_l, h, args| {
        let a = handle(args.first(), "Silence")?;
        let n = h.get(a)?.buf.len();
        let id = h.key(7, 1007);
        h.push(Buf::silence(1, n), id, a.file)
    });
    def!("Level", |_l, h, args| Ok(h.get(handle(args.first(), "Level")?)?.buf.rms()));
    def!("Loudness", |_l, h, args| Ok(to_db(h.get(handle(args.first(), "Loudness")?)?.buf.rms())));
    def!("Length", |_l, h, args| Ok(h.get(handle(args.first(), "Length")?)?.buf.seconds()));
    def!("IsSpeaking", |_l, h, args| {
        let a = handle(args.first(), "IsSpeaking")?;
        let (r, id) = { let s = h.get(a)?; (s.buf.rms(), s.id) };
        let on = r > db(num(args.get(1)).unwrap_or(-45.0));
        if a.file { return Ok(on); }
        let id = h.key(id, 1008);
        // Stay true for a moment, so gaps between words don't flicker.
        if let State::Num(left) = h.state(id, || State::Num(0.0)) {
            *left = if on { 0.25 } else { (*left - block as f32 / SR).max(0.0) };
            return Ok(*left > 0.0);
        }
        Ok(on)
    });
    def!("PitchOf", |_l, h, args| {
        let a = handle(args.first(), "PitchOf")?;
        let (x, id) = { let s = h.get(a)?; (s.buf.mono_copy(), s.id) };
        if a.file { return Ok(analysis::detect_pitch(&x)); }
        let id = h.key(id, 1009);
        if let State::Pitch(t) = h.state(id, || State::Pitch(PitchTracker::new())) { t.push(&x); return Ok(t.get()); }
        Ok(None)
    });
    def!("Spectrum", |_l, h, args| {
        let a = handle(args.first(), "Spectrum")?;
        let n = num(args.get(1)).unwrap_or(16.0).clamp(1.0, 256.0) as usize;
        let (x, id) = { let s = h.get(a)?; (s.buf.mono_copy(), s.id) };
        if a.file { return Ok(analysis::spectrum(&x, n)); }
        let id = h.key(id, 1010);
        if let State::Recent(r) = h.state(id, || State::Recent(vec![0.0; 2048])) {
            r.extend_from_slice(&x);
            let cut = r.len() - 2048;
            r.drain(..cut);
            return Ok(analysis::spectrum(r, n));
        }
        Ok(vec![])
    });
    def!("Extract", |lua, h, args| {
        let a = handle(args.first(), "Extract")?;
        let b = h.get(a)?.buf.clone();
        drop(h);
        let t = lua.create_table()?;
        t.set("Samples", lua.create_sequence_from(b.ch[0].iter().copied())?)?;
        if b.channels() > 1 { t.set("Right", lua.create_sequence_from(b.ch[1].iter().copied())?)?; }
        t.set("SampleRate", SR)?;
        t.set("Length", b.len())?;
        t.set("IsFile", a.file)?;
        Ok(t)
    });
    def!("Rebuild", |_l, h, args| {
        let Some(Value::Table(t)) = args.first() else { return Err(err(format!("Engine.Rebuild needs the table from Engine.Extract, but got {}", describe(args.first())))) };
        let file = t.get::<Option<bool>>("IsFile")?.unwrap_or(false);
        let read = |k: &str| -> LResult<Option<Vec<f32>>> {
            let Some(s) = t.get::<Option<Table>>(k)? else { return Ok(None) };
            let mut v = Vec::with_capacity(s.raw_len());
            for x in s.sequence_values::<Value>() { v.push(num(Some(&x?)).unwrap_or(0.0)); }
            Ok(Some(v))
        };
        let l = read("Samples")?.ok_or_else(|| err("Engine.Rebuild: the table has no Samples"))?;
        let n = if file { l.len() } else { block };
        let mut b = Buf { ch: vec![l] };
        if let Some(r) = read("Right")? { b.ch.push(r); }
        b.ch.iter_mut().for_each(|c| c.resize(n, 0.0));
        b.sanitize();
        let id = h.key(11, 1011);
        h.push(b, id, file)
    });
    def!("Memory", |lua, h, args| {
        let a = handle(args.first(), "Memory")?;
        let id = h.get(a)?.id;
        let id = h.key(id, 1012);
        if let Some((_, State::Memory(t))) = h.states.get(&id) { let t = t.clone(); let b = h.block; h.states.get_mut(&id).unwrap().0 = b; return Ok(t); }
        let t = lua.create_table()?;
        h.state(id, || State::Memory(t.clone()));
        Ok(t)
    });
    e.set("Time", lua.create_function(move |_, ()| Ok(start.elapsed().as_secs_f64()))?)?;
    e.set("NoteToHz", lua.create_function(|_, s: String| {
        let up = s.trim().to_uppercase();
        let (n, o) = up.split_at(up.find(|c: char| c.is_ascii_digit() || c == '-').unwrap_or(up.len()));
        let n = match n { "DB" => "C#", "EB" => "D#", "GB" => "F#", "AB" => "G#", "BB" => "A#", n => n };
        let k = dsp::spectral::KEYS.iter().position(|k| *k == n).ok_or_else(|| err(format!("Engine.NoteToHz: \"{s}\" is not a note. Try \"A4\" or \"C#3\"")))?;
        let o: i32 = o.parse().unwrap_or(4);
        Ok(440.0 * 2f64.powf((k as f64 + (o as f64 + 1.0) * 12.0 - 69.0) / 12.0))
    })?)?;

    macro_rules! file_fn {
        ($name:literal, |$b:ident, $h:ident, $args:ident| $body:expr) => {
            def!($name, |_l, $h, $args| {
                let a = handle($args.first(), $name)?;
                if !a.file { return Err(err(concat!("Engine.", $name, " only works on audio files, so it can be used in Sounds but not on live voices"))); }
                #[allow(unused_mut)]
                let mut $b = $h.get(a)?.buf.clone();
                $body;
                let id = $h.key(13, 1013);
                $h.push($b, id, true)
            })
        };
    }
    let need = |args: &[Value], i: usize, name: &str, what: &str| num(args.get(i)).ok_or_else(|| err(format!("Engine.{name} needs a number for {what}, but got {}", describe(args.get(i)))));
    file_fn!("Speed", |b, h, args| offline::speed(&mut b, need(&args, 1, "Speed", "Factor")?));
    file_fn!("Stretch", |b, h, args| offline::stretch(&mut b, need(&args, 1, "Stretch", "Factor")?));
    file_fn!("Reverse", |b, h, args| offline::reverse(&mut b));
    file_fn!("Trim", |b, h, args| offline::trim(&mut b, need(&args, 1, "Trim", "Start")?, num(args.get(2)).unwrap_or(0.0)));
    file_fn!("TrimSilence", |b, h, args| offline::trim_silence(&mut b, num(args.get(1)).unwrap_or(-50.0)));
    file_fn!("FadeIn", |b, h, args| offline::fade(&mut b, need(&args, 1, "FadeIn", "Seconds")?, false));
    file_fn!("FadeOut", |b, h, args| offline::fade(&mut b, need(&args, 1, "FadeOut", "Seconds")?, true));
    file_fn!("Normalize", |b, h, args| offline::normalize(&mut b, num(args.get(1)).unwrap_or(-1.0).min(0.0)));
    file_fn!("Pad", |b, h, args| offline::pad(&mut b, need(&args, 1, "Pad", "Before")?.min(60.0), num(args.get(2)).unwrap_or(0.0).min(60.0)));
    file_fn!("Repeat", |b, h, args| offline::repeat(&mut b, need(&args, 1, "Repeat", "Times")?.max(1.0) as usize, 48_000 * 900));
    file_fn!("Join", |b, h, args| { let o = h.get(handle_n(args.get(1), "Join", "second")?)?.buf.clone(); offline::join(&mut b, &o) });
    file_fn!("Overlay", |b, h, args| {
        let mut o = h.get(handle_n(args.get(1), "Overlay", "second")?)?.buf.clone();
        offline::pad(&mut o, num(args.get(2)).unwrap_or(0.0).min(600.0), 0.0);
        b.add(&o, 1.0)
    });
    e.set("SampleRate", SR)?;
    e.set("BlockSize", block)?;
    Ok(e)
}

const STD: &str = include_str!("std.luau");

fn to_json(v: &Value, depth: u32) -> LResult<serde_json::Value> {
    use serde_json::Value as J;
    if depth > 60 { return Err(err("Json.Encode: the table is too deep, or contains itself")); }
    Ok(match v {
        Value::Nil => J::Null,
        Value::Boolean(b) => J::Bool(*b),
        Value::Integer(i) => J::from(*i),
        Value::Number(n) => if n.fract() == 0.0 && n.abs() < 9e15 { J::from(*n as i64) } else { serde_json::Number::from_f64(*n).map_or(J::Null, J::Number) },
        Value::String(s) => J::String(s.to_string_lossy()),
        Value::Table(t) if t.raw_len() > 0 => J::Array(t.sequence_values::<Value>().map(|x| to_json(&x?, depth + 1)).collect::<LResult<_>>()?),
        Value::Table(t) => {
            let mut m = serde_json::Map::new();
            for kv in t.pairs::<Value, Value>() { let (k, x) = kv?; m.insert(k.to_string()?, to_json(&x, depth + 1)?); }
            J::Object(m)
        }
        v => return Err(err(format!("Json.Encode can't store {}", describe(Some(v))))),
    })
}
fn from_json(lua: &Lua, j: &serde_json::Value) -> LResult<Value> {
    use serde_json::Value as J;
    Ok(match j {
        J::Null => Value::Nil,
        J::Bool(b) => Value::Boolean(*b),
        J::Number(n) => Value::Number(n.as_f64().unwrap_or(0.0)),
        J::String(s) => Value::String(lua.create_string(s)?),
        J::Array(a) => { let t = lua.create_table()?; for (i, x) in a.iter().enumerate() { t.set(i + 1, from_json(lua, x)?)?; } Value::Table(t) }
        J::Object(o) => { let t = lua.create_table()?; for (k, x) in o { t.set(k.as_str(), from_json(lua, x)?)?; } Value::Table(t) }
    })
}
fn json_library(lua: &Lua) -> LResult<Table> {
    let t = lua.create_table()?;
    t.set("Encode", lua.create_function(|_, (v, pretty): (Value, Option<bool>)| {
        let j = to_json(&v, 0)?;
        Ok(if pretty == Some(true) { serde_json::to_string_pretty(&j) } else { serde_json::to_string(&j) }.unwrap_or_default())
    })?)?;
    t.set("Decode", lua.create_function(|lua, s: String| {
        let j: serde_json::Value = serde_json::from_str(&s).map_err(|e| err(format!("Json.Decode: this is not valid JSON ({e})")))?;
        from_json(lua, &j)
    })?)?;
    t.set_readonly(true);
    Ok(t)
}

/// Remembers which modules Main has asked for.
#[derive(Default)]
struct Required { got: Vec<(Part, Table)>, closed: bool }

/// Runs audio through voices, one after the other.
fn run_voices(host: &Shared, voices: &Table, keys: &[Value], mut a: Handle) -> LResult<Handle> {
    for k in keys {
        let Value::Function(f) = voices.get::<Value>(k)? else { continue };
        let out: Value = f.call(a)?;
        a = match &out { Value::UserData(u) => u.borrow::<Handle>().ok().map(|h| *h), _ => None }.ok_or_else(|| err(format!("Voices[{}] must return the Stream, but it returned {}", k.to_string().unwrap_or_default(), describe(Some(&out)))))?;
        host.lock().get(a)?;
    }
    Ok(a)
}

pub struct Vm {
    lua: Lua,
    host: Shared,
    main: Table,
    modules: [Table; 2],
    selected: Table,
    settings: Table,
    deadline: Arc<AtomicU64>,
    start: Instant,
    block: usize,
    input: Arc<Mutex<[Option<Handle>; 3]>>,
}

pub fn clean(e: &Error) -> String {
    let s = match e {
        Error::CallbackError { cause, .. } => return with_place(e, &clean(cause)),
        Error::RuntimeError(s) => s.clone(),
        Error::SyntaxError { message, .. } => message.clone(),
        Error::MemoryError(_) => "the script used too much memory".into(),
        e => e.to_string(),
    };
    // Keep the message, drop the call stack.
    let s = s.split("\nstack traceback:").next().unwrap_or(&s).trim();
    s.replace("[string \"", "").replace("\"]:", ":").to_string()
}
/// Adds "Voices:12:" to errors that come from inside an Engine function.
fn with_place(e: &Error, msg: &str) -> String {
    if let Error::CallbackError { traceback, .. } = e {
        for l in traceback.lines().map(str::trim) {
            for p in Part::ALL {
                if let Some(r) = l.strip_prefix(p.name()).and_then(|r| r.strip_prefix(':')) {
                    let n: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
                    if !n.is_empty() && !Part::ALL.iter().any(|p| msg.starts_with(&format!("{}:", p.name()))) {
                        return format!("{}:{n}: {msg}", p.name());
                    }
                }
            }
        }
    }
    msg.to_string()
}

impl Vm {
    pub fn new(prog: &Program, block: usize, log: LogFn) -> Result<Vm, String> {
        Vm::build(prog, block, log).map_err(|e| clean(&e))
    }

    fn build(prog: &Program, block: usize, log: LogFn) -> LResult<Vm> {
        let lua = Lua::new();
        let _ = lua.set_memory_limit(1 << 30);
        let host: Shared = Arc::new(Mutex::new(Host::new()));
        let start = Instant::now();
        let deadline = Arc::new(AtomicU64::new(u64::MAX));
        {
            // Stops endless loops instead of freezing the audio.
            let d = deadline.clone();
            lua.set_interrupt(move |_| {
                if start.elapsed().as_millis() as u64 > d.load(Ordering::Relaxed) {
                    return Err(err("the script took too long and was stopped. Is there an endless loop?"));
                }
                Ok(VmState::Continue)
            });
        }
        let engine = build_engine(&lua, &host, block, start)?;
        let selected = lua.create_table()?;
        let settings = lua.create_table_from([("HearMyself", false), ("MicOn", true)])?;
        engine.set("SelectedVoices", &selected)?;
        engine.set("Settings", &settings)?;
        lua.set_named_registry_value("engine", &engine)?;
        engine.set_metatable(Some(lua.create_table_from([("__index", lua.create_function(|_, (_, k): (Value, Value)| -> LResult<Value> {
            Err(err(format!("Engine has no function called \"{}\"", k.to_string().unwrap_or_default())))
        })?)])?));
        engine.set_readonly(true);
        selected.set_readonly(true);
        settings.set_readonly(true);
        let std: Table = lua.load(STD).set_name("=Std").eval()?;
        for kv in std.pairs::<String, Table>() {
            let (k, t) = kv?;
            t.set_readonly(true);
            lua.globals().set(k, t)?;
        }
        lua.globals().set("Json", json_library(&lua)?)?;
        lua.sandbox(true)?;

        // Every file gets its own globals, so voices and sounds can't reach each other.
        let make_env = |part: Part| -> LResult<Table> {
            let env = lua.create_table()?;
            env.set("Engine", &engine)?;
            for (name, level) in [("print", Level::Info), ("warn", Level::Warn)] {
                let log = log.clone();
                env.set(name, lua.create_function(move |_, v: Variadic<Value>| {
                    let t: Vec<String> = v.iter().map(|v| v.to_string().unwrap_or_else(|_| v.type_name().into())).collect();
                    log(Log { level, text: format!("{}: {}", part.name(), t.join(" ")) });
                    Ok(())
                })?)?;
            }
            let meta = lua.create_table()?;
            meta.set("__index", lua.globals())?;
            env.set_metatable(Some(meta));
            Ok(env)
        };

        let input: Arc<Mutex<[Option<Handle>; 3]>> = Default::default();
        let service = lua.create_table()?;
        for (i, name) in ["Input", "Sounds", "TTS"].iter().enumerate() {
            let inp = input.clone();
            let t = lua.create_table()?;
            t.set("Read", lua.create_function(move |_, _: MultiValue| {
                inp.lock()[i].ok_or_else(|| err("there is no live audio here. Read it inside Main.Process"))
            })?)?;
            t.set_readonly(true);
            service.set(*name, t)?;
        }
        let writer = |head: bool, mic: bool| -> LResult<Function> {
            let h = host.clone();
            lua.create_function(move |_, args: MultiValue| {
                let v = args.into_vec();
                let Some(a) = v.iter().rev().find_map(|v| if let Value::UserData(u) = v { u.borrow::<Handle>().ok().map(|h| *h) } else { None }) else {
                    return Err(err(format!("Write needs StreamData, but got {}. Write it like Service.Output:Write(Stream)", describe(v.get(1)))));
                };
                let mut h = h.lock();
                let b = h.get(a)?.buf.clone();
                if head { match &mut h.head { Some(x) => x.add(&b, 1.0), n => *n = Some(b.clone()) } }
                if mic { match &mut h.mic { Some(x) => x.add(&b, 1.0), n => *n = Some(b) } }
                Ok(())
            })
        };
        let output = lua.create_table()?;
        output.set("Write", writer(true, true)?)?;
        for (n, a, b) in [("Headphones", true, false), ("VirtualMic", false, true)] {
            let t = lua.create_table()?;
            t.set("Write", writer(a, b)?)?;
            t.set_readonly(true);
            output.set(n, t)?;
        }
        output.set_readonly(true);
        service.set("Output", output)?;
        // Main is the one place that may use voices on sounds.
        let apply: Arc<Mutex<Option<Table>>> = Default::default();
        {
            let (h, v) = (host.clone(), apply.clone());
            service.set("ApplyVoices", lua.create_function(move |_, args: MultiValue| {
                let args = args.into_vec();
                let skip = usize::from(matches!(args.first(), Some(Value::Table(_))));
                let a = handle(args.get(skip), "ApplyVoices").map_err(|_| err("Service:ApplyVoices needs audio and a list of voices, like Service:ApplyVoices(File, { 8, 25 })"))?;
                let Some(Value::Table(list)) = args.get(skip + 1) else { return Err(err("Service:ApplyVoices needs a list of voices, like { 8, 25 }")) };
                let voices = v.lock().clone().ok_or_else(|| err("voices are not loaded yet"))?;
                let keys: Vec<Value> = list.sequence_values::<Value>().collect::<LResult<_>>()?;
                if !a.file { return run_voices(&h, &voices, &keys, a); }
                // Files go through in small pieces, exactly like live audio.
                let (src, outer) = { let mut x = h.lock(); let s = (x.get(a)?.buf.clone(), std::mem::take(&mut x.seen)); s };
                let salt = { let x = h.lock(); let n = x.block; hash(&[n, a.idx as u64, 99]) };
                let mut out: Vec<Vec<f32>> = vec![vec![], vec![]];
                let mut quiet = 0;
                let mut pos = 0;
                while pos < src.len() || (quiet < 30 && pos < src.len() + 48_000 * 8) {
                    let mut b = Buf::silence(src.channels(), block);
                    for (d, s) in b.ch.iter_mut().zip(&src.ch) { if pos < s.len() { let n = block.min(s.len() - pos); d[..n].copy_from_slice(&s[pos..pos + n]); } }
                    let (mark, hd, held) = { let mut x = h.lock(); x.seen.clear(); let m = (x.slots.len(), x.held); (m.0, x.push(b, salt, false)?, m.1) };
                    let r = run_voices(&h, &voices, &keys, hd)?;
                    let mut x = h.lock();
                    let mut b = x.get(r)?.buf.clone();
                    x.slots.truncate(mark);
                    x.held = held;
                    b.to_stereo();
                    if pos >= src.len() { if b.peak() < 1e-3 { quiet += 1 } else { quiet = 0 } }
                    for k in 0..2 { out[k].extend_from_slice(&b.ch[k]); }
                    pos += block;
                }
                let mut x = h.lock();
                x.seen = outer;
                let id = x.key(a.idx as u64, 1014);
                x.push(Buf { ch: out }, id, true)
            })?)?;
        }
        service.set_readonly(true);

        let main_env = make_env(Part::Main)?;
        main_env.set("Service", service)?;

        // Load both modules first, so their own mistakes are reported clearly.
        deadline.store(start.elapsed().as_millis() as u64 + 3000, Ordering::Relaxed);
        let mut loaded: Vec<(Part, Table)> = vec![];
        for part in [Part::Voices, Part::Sounds] {
            let env = make_env(part)?;
            let p = part.name();
            env.set("require", lua.create_function(move |_, _: MultiValue| -> LResult<()> {
                Err(err(format!("require can only be used in Main, not in {p}")))
            })?)?;
            let v: Value = lua.load(prog.text(part)).set_name(format!("={p}")).set_environment(env).eval()?;
            let Value::Table(t) = v else { return Err(err(format!("{p} must return its table. Add `return {p}` as the last line"))) };
            loaded.push((part, t));
        }

        *apply.lock() = Some(loaded[0].1.clone());

        let required = Arc::new(Mutex::new(Required::default()));
        {
            let (req, project, loaded, old) = (required.clone(), prog.project.clone(), loaded.clone(), lua.create_table()?);
            main_env.set("require", lua.create_function(move |_, (path, kind): (Value, Value)| {
                let mut r = req.lock();
                if r.closed { return Err(err("require only works at the top of Main, not inside functions")); }
                let how = "Write it like require(\"./Voices\", \"Voices\")";
                let (Value::String(path), Value::String(kind)) = (&path, &kind) else { return Err(err(format!("require needs a path and a module type. {how}"))) };
                let (path, kind) = (path.to_string_lossy(), kind.to_string_lossy());
                // Speech effects used to be a script. Older projects may still ask for it.
                if kind == "TTS" { return Ok(old.clone()); }
                let Some((part, table)) = loaded.iter().find(|(p, _)| p.name() == kind) else {
                    return Err(err(format!("\"{kind}\" is not a module type. The only types are \"Voices\" and \"Sounds\"")));
                };
                if r.got.iter().any(|(p, _)| p == part) { return Err(err(format!("\"{kind}\" is required twice. Each module must be required exactly once"))); }
                let want = project.path(*part);
                let near = project.path(Part::Main).parent().map(PathBuf::from).unwrap_or_default();
                let ok = [near, project.dir.clone()].iter().any(|base| {
                    let f = tidy(&base.join(&path));
                    let mut g = f.clone().into_os_string();
                    g.push(".luau");
                    f == want || PathBuf::from(g) == want
                });
                if !ok { return Err(err(format!("require path \"{path}\" does not lead to the {kind} file. default.project.json says it is \"{}\"", project.relative(*part)))); }
                r.got.push((*part, table.clone()));
                Ok(table.clone())
            })?)?;
        }
        let v: Value = lua.load(prog.text(Part::Main)).set_name("=Main").set_environment(main_env).eval()?;
        {
            let mut r = required.lock();
            r.closed = true;
            let missing: Vec<_> = [Part::Voices, Part::Sounds].iter().filter(|p| !r.got.iter().any(|(g, _)| g == *p)).map(|p| format!("\"{}\"", p.name())).collect();
            if !missing.is_empty() { return Err(err(format!("Main must require both modules. Missing: {}", missing.join(", ")))); }
        }
        let Value::Table(main) = v else { return Err(err("Main must return its table. Add `return Main` as the last line")) };
        if !matches!(main.get::<Value>("Process")?, Value::Function(_)) {
            return Err(err("Main needs a function called Process. It runs for every block of live audio"));
        }
        deadline.store(u64::MAX, Ordering::Relaxed);
        let mut it = loaded.into_iter().map(|(_, t)| t);
        let modules = [it.next().unwrap(), it.next().unwrap()];
        Ok(Vm { lua, host, main, modules, selected, settings, deadline, start, block, input })
    }

    pub fn block(&self) -> usize { self.block }

    /// Numbers and names found in a module's table, numbers first.
    pub fn keys(&self, part: Part) -> Vec<Key> {
        let t = match part { Part::Voices => &self.modules[0], Part::Sounds => &self.modules[1], Part::Main => return vec![] };
        let mut v: Vec<Key> = t.pairs::<Value, Value>().flatten().filter(|(_, v)| v.is_function()).filter_map(|(k, _)| match k {
            Value::Integer(i) => Some(Key::Num(i as i64)),
            Value::Number(n) if n.fract() == 0.0 => Some(Key::Num(n as i64)),
            Value::String(s) => Some(Key::Str(s.to_string_lossy())),
            _ => None,
        }).collect();
        v.sort();
        v
    }

    pub fn set_selected(&self, keys: &[Key]) {
        self.selected.set_readonly(false);
        let _ = self.selected.clear();
        for (i, k) in keys.iter().enumerate() {
            let _ = match k { Key::Num(n) => self.selected.raw_set(i + 1, *n), Key::Str(s) => self.selected.raw_set(i + 1, s.as_str()) };
        }
        self.selected.set_readonly(true);
    }
    pub fn set_settings(&self, hear_myself: bool, mic_on: bool) {
        self.settings.set_readonly(false);
        let _ = self.settings.raw_set("HearMyself", hear_myself);
        let _ = self.settings.raw_set("MicOn", mic_on);
        self.settings.set_readonly(true);
    }

    fn limit(&self, ms: u64) { self.deadline.store(self.start.elapsed().as_millis() as u64 + ms, Ordering::Relaxed); }

    /// Runs one block of live audio: (headphones, virtual mic).
    pub fn process(&self, mic: Buf, sounds: Buf, tts: Buf) -> Result<(Buf, Buf), String> {
        self.limit(400);
        let run = || -> LResult<(Buf, Buf)> {
            {
                let mut h = self.host.lock();
                h.begin();
                let a = h.push(mic, 1, false)?;
                let b = h.push(sounds, 2, false)?;
                let c = h.push(tts, 3, false)?;
                *self.input.lock() = [Some(a), Some(b), Some(c)];
            }
            let f: Function = self.main.raw_get("Process")?;
            f.call::<()>(())?;
            let mut h = self.host.lock();
            let quiet = || Buf::silence(2, self.block);
            Ok((h.head.take().unwrap_or_else(quiet), h.mic.take().unwrap_or_else(quiet)))
        };
        let r = run().map_err(|e| clean(&e));
        *self.input.lock() = [None; 3];
        r
    }

    /// Runs one block of something through voices. `id` keeps effects of different
    /// sounds apart. Must be called before `process` in the same block.
    pub fn voices(&self, id: u64, keys: &[Key], audio: Buf) -> Result<Buf, String> {
        self.limit(400);
        let run = || -> LResult<Buf> {
            let a = {
                let mut h = self.host.lock();
                h.begin();
                h.block -= 1;
                h.push(audio, hash(&[id, 4242]), false)?
            };
            let keys: Vec<Value> = keys.iter().map(|k| self.key(k)).collect::<LResult<_>>()?;
            let r = run_voices(&self.host, &self.modules[0], &keys, a)?;
            Ok(self.host.lock().get(r)?.buf.clone())
        };
        run().map_err(|e| clean(&e))
    }
    fn key(&self, k: &Key) -> LResult<Value> {
        Ok(match k { Key::Num(n) => Value::Integer(*n as _), Key::Str(s) => Value::String(self.lua.create_string(s)?) })
    }

    /// Runs voices over something that is already complete, with their echo at the end.
    pub fn voiced(&self, keys: &[Key], a: Buf) -> Result<Buf, String> {
        let n = self.block;
        let mut out = Buf::silence(2, 0);
        let (mut pos, mut quiet) = (0, 0);
        while pos < a.len() || (quiet < 30 && pos < a.len() + 48_000 * 8) {
            let mut b = Buf::silence(a.channels().max(1), n);
            for (d, s) in b.ch.iter_mut().zip(&a.ch) { if pos < s.len() { let m = n.min(s.len() - pos); d[..m].copy_from_slice(&s[pos..pos + m]); } }
            // `process` keeps blocks apart when live. Here nothing else runs.
            self.host.lock().block += 1;
            let mut b = self.voices(77, keys, b)?;
            b.to_stereo();
            if pos >= a.len() { if b.peak() < 8e-4 { quiet += 1 } else { quiet = 0 } }
            for (o, x) in out.ch.iter_mut().zip(&b.ch) { o.extend_from_slice(x); }
            pos += n;
        }
        Ok(out)
    }

    /// Runs a sound's function once over a whole file.
    pub fn prepare(&self, key: &Key, audio: Buf) -> Result<Buf, String> {
        self.limit(20_000);
        let run = || -> LResult<Buf> {
            let a = {
                let mut h = self.host.lock();
                h.begin();
                h.push(audio, 5, true)?
            };
            let k = self.key(key)?;
            let out: Value = match self.main.raw_get::<Value>("OnSound")? {
                Value::Function(f) => f.call((k, a))?,
                _ => match self.modules[1].get::<Value>(k)? {
                    Value::Function(f) => f.call(a)?,
                    _ => return Err(err(format!("Sounds[{key}] does not exist"))),
                },
            };
            let h = match &out { Value::UserData(u) => u.borrow::<Handle>().ok().map(|h| *h), _ => None };
            let Some(h) = h else { return Err(err(format!("Sounds[{key}] must return the AudioFile, but it returned {}", describe(Some(&out))))) };
            let mut host = self.host.lock();
            host.get(h)?;
            let mut b = std::mem::take(&mut host.slots[h.idx as usize].buf);
            b.sanitize();
            Ok(b)
        };
        let r = run().map_err(|e| clean(&e));
        let mut h = self.host.lock();
        h.begin();
        h.states.clear();
        r
    }
}

/// Checks that pasted or imported code is valid Luau.
pub fn check_syntax(name: &str, text: &str) -> Result<(), String> {
    Lua::new().load(text).set_name(format!("={name}")).into_function().map(|_| ()).map_err(|e| clean(&e))
}
