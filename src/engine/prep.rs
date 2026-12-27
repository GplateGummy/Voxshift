//! The background thread: loads projects, reads audio files, runs sound and
//! speech effects. Nothing here can make live audio stutter.

use super::rt::RtCmd;
use super::{Kind, Library, Shared};
use crate::dsp::{offline, Buf};
use crate::sound_opts::SoundOpts;
use crate::script::meta::{self, Key};
use crate::script::project::{Part, Project};
use crate::script::vm::{Program, Vm};
use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

pub enum PrepCmd {
    Open(PathBuf),
    Close,
    Reload,
    Block(usize),
    Play { key: Key, only_me: bool },
    /// Start, end or direction of a sound was changed. If it plays, it goes on with the new part.
    Cut { key: Key, opts: Box<SoundOpts> },
    Preview(Vec<Key>),
    /// Cuts the sub-sounds and hands the board to the live thread.
    Beat(Box<crate::beats::Beat>),
}

type Stamp = Vec<Option<SystemTime>>;
fn stamp(p: &Project) -> Stamp {
    let t = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let mut v = vec![t(&p.dir.join(crate::script::project::FILE))];
    v.extend(Part::ALL.iter().map(|x| t(&p.path(*x))));
    v
}

pub struct Prep {
    rt: Sender<RtCmd>,
    shared: Arc<Shared>,
    vm: Option<Vm>,
    project: Option<Project>,
    dir: Option<PathBuf>,
    seen: Stamp,
    block: usize,
    cache: HashMap<PathBuf, (Option<SystemTime>, Arc<Buf>)>,
    warm: Vec<PathBuf>,
    sample: Option<Arc<Buf>>,
    next: u64,
    /// What the live thread runs now: Main, Voices, block and pitch window.
    live: Option<(String, String, usize, usize)>,
    /// Start, end and direction of each sound the last time it was played.
    cut_of: HashMap<Key, (f32, f32, bool)>,
    tuned: HashMap<Key, SoundOpts>,
    /// Pieces that are already cut, with what they were cut from.
    cuts: Vec<(crate::beats::Sub, Option<SystemTime>, Arc<Buf>)>,
}

impl Prep {
    pub fn new(rt: Sender<RtCmd>, shared: Arc<Shared>, block: usize) -> Prep {
        Prep { rt, shared, vm: None, project: None, dir: None, seen: vec![], block, cache: HashMap::new(), warm: vec![], sample: None, next: 1, live: None, cut_of: HashMap::new(), tuned: HashMap::new(), cuts: vec![] }
    }

    fn load(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        let mut lib = Library { dir: Some(dir.clone()), ..Default::default() };
        let mut tuned: Vec<(Key, SoundOpts)> = vec![];
        let r = Project::open(&dir).and_then(|p| {
            self.seen = stamp(&p);
            lib.project = Some(p.clone());
            self.project = Some(p.clone());
            let prog = Program::load(&p)?;
            // The app lists voices and sounds even when a script has a mistake.
            for (part, list) in [(Part::Voices, &mut lib.voices), (Part::Sounds, &mut lib.sounds)] {
                if let Ok(m) = meta::read(prog.text(part)) { *list = m.entries; }
            }
            for part in Part::ALL { lib.text[part as usize] = prog.text(part).to_string(); }
            // The live scripts are only replaced when they really changed, so editing a
            // sound's settings never disturbs your voice.
            let now = (prog.text(Part::Main).to_string(), prog.text(Part::Voices).to_string(), self.block, crate::dsp::pitch_window());
            let live = if self.live.as_ref() != Some(&now) {
                let s = self.shared.clone();
                Some(Vm::new(&prog, self.block, Arc::new(move |l| s.log(l)))?)
            } else { None };
            let s = self.shared.clone();
            let own = Vm::new(&prog, self.block, Arc::new(move |l| s.log(l)))?;
            for (part, list) in [(Part::Voices, &mut lib.voices), (Part::Sounds, &mut lib.sounds)] {
                // Only show what the script really returned.
                let keys = own.keys(part);
                list.retain(|e| keys.contains(&e.key));
                let lost: Vec<usize> = meta::hidden(list).iter().map(|e| e.line).collect();
                for e in list.iter().filter(|e| lost.contains(&e.line)) {
                    self.shared.warn(format!("{}:{}: {}[{}] is used again further down, so \"{}\" is never used. Give it another number.", part.name(), e.line, part.name(), e.key, e.name()));
                }
                list.retain(|e| !lost.contains(&e.line));
            }
            if let Some(v) = live { let _ = self.rt.send(RtCmd::Script(Box::new(v))); self.live = Some(now); }
            tuned = lib.sounds.iter().map(|e| (e.key.clone(), SoundOpts::read(&e.tags))).collect();
            self.vm = Some(own);
            self.warm = lib.sounds.iter().filter_map(|e| e.tags.get("file")).map(|f| p.dir.join(f)).collect();
            Ok(())
        });
        match r {
            Ok(()) => self.shared.info(format!("Loaded {} voices and {} sounds.", lib.voices.len(), lib.sounds.len())),
            Err(e) => {
                self.shared.error(format!("{e}{}", if self.vm.is_some() { "\nThe last working version keeps running." } else { "" }));
                lib.error = Some(e);
            }
        }
        let mut l = self.shared.library.lock();
        if lib.error.is_some() && l.dir == lib.dir {
            // A file that can't be read keeps showing what it had before.
            for (new, old) in [(&mut lib.voices, &l.voices), (&mut lib.sounds, &l.sounds)] {
                if new.is_empty() { *new = old.clone(); }
            }
            if lib.project.is_none() { lib.project = l.project.clone(); }
        }
        lib.version = l.version + 1;
        *l = lib;
        drop(l);
        // Only what is new, so a slider that is being moved right now isn't pulled back.
        for (k, o) in tuned {
            if self.tuned.get(&k) == Some(&o) { continue; }
            self.tuned.insert(k.clone(), o.clone());
            let _ = self.rt.send(RtCmd::Tune(k.clone(), Box::new(o.clone())));
            if let Err(e) = self.recut(k, o) { self.shared.error(e); }
        }
        self.shared.wake();
    }

    fn audio(&mut self, p: &Path) -> Result<Arc<Buf>, String> {
        let t = std::fs::metadata(p).and_then(|m| m.modified()).ok();
        if let Some((s, b)) = self.cache.get(p) { if *s == t { return Ok(b.clone()); } }
        let b = Arc::new(crate::media::load(p)?);
        // Keep at most about half an hour of decoded audio.
        let held: usize = self.cache.values().map(|(_, b)| b.len()).sum();
        if held + b.len() > 48_000 * 1800 { self.cache.clear(); }
        self.cache.insert(p.to_path_buf(), (t, b.clone()));
        Ok(b)
    }

    fn play(&mut self, key: Key, only_me: bool) -> Result<(), String> {
        let (Some(p), Some(_)) = (self.project.clone(), &self.vm) else { return Err("Open a project first.".into()) };
        let e = self.shared.library.lock().sounds.iter().find(|e| e.key == key).cloned().ok_or("That sound is no longer in the project.")?;
        let f = e.tags.get("file").ok_or(format!("\"{}\" has no @file line, so there is nothing to play.", e.name()))?;
        let o = SoundOpts::read(&e.tags);
        let (out, _) = self.piece(&p.dir.join(f), &key, &e.name(), &o)?;
        self.next += 1;
        let pitch = Box::new(super::live::Pitch::new(&o));
        self.cut_of.insert(key.clone(), o.cut());
        let _ = self.rt.send(RtCmd::Play { id: self.next, kind: Kind::Sound, key, audio: Arc::new(out), opts: Box::new(o), pitch, only_me });
        Ok(())
    }
    /// The part of the file that is played, after the sound's own script. Also the length of the whole file.
    fn piece(&mut self, f: &Path, key: &Key, name: &str, o: &SoundOpts) -> Result<(Buf, usize), String> {
        let a = self.audio(f)?;
        let mut b = (*a).clone();
        if o.start > 0.0 || o.end > 0.0 { offline::trim(&mut b, o.start, o.end); }
        if b.is_empty() { return Err(format!("\"{name}\" is cut so short that nothing is left.")); }
        if o.reverse { offline::reverse(&mut b); }
        Ok((self.vm.as_ref().ok_or("Open a project first.")?.prepare(key, b)?, a.len()))
    }
    fn recut(&mut self, key: Key, o: SoundOpts) -> Result<(), String> {
        let on = self.shared.playing.lock().iter().any(|n| n.kind == Kind::Sound && n.key == key);
        if !on || self.cut_of.get(&key) == Some(&o.cut()) { return Ok(()); }
        let Some(p) = self.project.clone() else { return Ok(()) };
        let Some(e) = self.shared.library.lock().sounds.iter().find(|e| e.key == key).cloned() else { return Ok(()) };
        let Some(f) = e.tags.get("file") else { return Ok(()) };
        let (b, len) = self.piece(&p.dir.join(f), &key, &e.name(), &o)?;
        self.cut_of.insert(key.clone(), o.cut());
        let _ = self.rt.send(RtCmd::Swap { key, audio: Arc::new(b), opts: Box::new(o), len });
        Ok(())
    }

    pub fn command(&mut self, c: PrepCmd) {
        let r = match c {
            PrepCmd::Open(d) => {
                if crate::script::project::drop_speech(&d) == Ok(true) { self.shared.info("Text to Speech has its sliders built in now, so TTS.luau is no longer used. Your old file is kept as TTS.backup.luau.".into()); }
                self.dir = Some(d); self.vm = None; self.live = None; self.cache.clear(); self.load(); Ok(())
            }
            PrepCmd::Close => { self.dir = None; self.project = None; let mut l = self.shared.library.lock(); *l = Library { version: l.version + 1, ..Default::default() }; Ok(()) }
            PrepCmd::Reload => { self.load(); Ok(()) }
            PrepCmd::Block(n) => { if n != self.block { self.block = n; self.load(); } Ok(()) }
            PrepCmd::Play { key, only_me } => self.play(key, only_me),
            PrepCmd::Cut { key, opts } => self.recut(key, *opts),
            PrepCmd::Beat(b) => {
                let Some(dir) = self.dir.clone() else { return };
                let mut audio = vec![];
                let mut cuts = vec![];
                let mut bad = None;
                for s in &b.subs {
                    // Volume, steps and the pad don't change the cut.
                    let what = crate::beats::Sub { id: 0, name: s.file.clone(), kind: s.kind, file: s.file.clone(), start: s.start, end: s.end, pitch: if s.kind == crate::beats::Kind::Hit { s.pitch } else { 0.0 }, reverse: s.reverse, ..Default::default() };
                    let f = dir.join(&s.file);
                    let t = std::fs::metadata(&f).and_then(|m| m.modified()).ok();
                    let a = match self.cuts.iter().chain(&cuts).find(|c| c.0 == what && c.1 == t).map(|c| c.2.clone()) {
                        Some(a) => a,
                        None => match self.audio(&f) { Ok(a) => Arc::new(crate::beats::cut(&a, s)), Err(e) => { bad = Some(format!("{}: {e}", s.name)); Arc::new(Buf::silence(1, 0)) } },
                    };
                    cuts.push((what, t, a.clone()));
                    audio.push(a);
                }
                self.cuts = cuts;
                let _ = self.rt.send(RtCmd::Beat(super::beat::BeatCmd::Board(b, audio)));
                bad.map_or(Ok(()), Err)
            }
            PrepCmd::Preview(keys) => {
                let a = self.sample.get_or_insert_with(|| {
                    let mut b = crate::tts::built_in("Hello! This is how I sound right now.", "vox:mid", 1.0).unwrap_or_default();
                    b.scale(0.6);
                    Arc::new(b)
                }).clone();
                let _ = self.rt.send(RtCmd::Preview { audio: a, keys });
                Ok(())
            }
        };
        if let Err(e) = r { self.shared.toast(e.clone()); self.shared.error(e); }
        self.shared.wake();
    }

    /// Reloads when a file was changed in another editor.
    fn watch(&mut self) {
        if let Some(p) = &self.project {
            let now = stamp(p);
            if now != self.seen {
                std::thread::sleep(Duration::from_millis(60));
                self.load();
            }
        }
    }
}

pub fn run(rx: Receiver<PrepCmd>, mut p: Prep) {
    let mut held: Option<PrepCmd> = None;
    loop {
        if let Some(mut c) = held.take() {
            // While a handle is dragged only the newest place matters.
            while let PrepCmd::Cut { key, .. } = &c {
                match rx.try_recv() {
                    Ok(n) if matches!(&n, PrepCmd::Cut { key: k, .. } if k == key) => c = n,
                    Ok(n) => { held = Some(n); break; }
                    Err(_) => break,
                }
            }
            p.command(c);
            continue;
        }
        let wait = if p.warm.is_empty() { 400 } else { 5 };
        match rx.recv_timeout(Duration::from_millis(wait)) {
            Ok(c) => held = Some(c),
            Err(RecvTimeoutError::Timeout) => match p.warm.pop() {
                // Read sound files ahead of time so the first press is instant.
                Some(f) => { let _ = p.audio(&f); }
                None => p.watch(),
            },
            Err(_) => return,
        }
    }
}
