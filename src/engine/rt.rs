//! The live thread. Every few milliseconds it reads the mic, mixes sounds,
//! runs Main.Process and feeds the headphones and the virtual mic.

use super::beat::{BeatCmd, Player};
use super::live::{Pitch, Reader};
use super::pipe::Puller;
use super::{Kind, Now, Shared};
use crate::config::{Config, Replay};
use crate::sound_opts::{Again, Output, SoundOpts, Voices};
use crate::dsp::{db, registry, Buf, Fx, SR};
use crate::script::meta::Key;
use crate::script::vm::Vm;
use crossbeam_channel::Receiver;
use rtrb::Producer;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub enum RtCmd {
    Mic(Option<Puller>),
    Headphones(Option<Producer<f32>>),
    VirtualMic(Option<Producer<f32>>),
    Script(Box<Vm>),
    Settings(Box<Config>),
    Play { id: u64, kind: Kind, key: Key, audio: Arc<Buf>, opts: Box<SoundOpts>, pitch: Box<Pitch>, only_me: bool },
    /// Changes the settings of a sound while it plays.
    Tune(Key, Box<SoundOpts>),
    /// Another part of the file, for a sound that plays. `len` is the whole file in samples.
    Swap { key: Key, audio: Arc<Buf>, opts: Box<SoundOpts>, len: usize },
    Pause(Kind, Key),
    /// `None` stops every sound.
    Stop(Option<(Kind, Key)>),
    StopAll,
    /// Lets you hear a voice on a sample sentence.
    Preview { audio: Arc<Buf>, keys: Vec<Key> },
    Beat(BeatCmd),
}

struct Playing {
    id: u64,
    kind: Kind,
    key: Key,
    seconds: f32,
    read: Reader,
    pitch: Box<Pitch>,
    opts: Box<SoundOpts>,
    /// Start, end and direction of the audio that is loaded.
    cut: (f32, f32, bool),
    only_me: bool,
    /// Falls to 0 after Stop.
    fade: f32,
    ending: bool,
    paused: bool,
    level: f32,
    side: [f32; 2],
    /// What is still inside the pitch effect once the file is over.
    left: Option<usize>,
    /// Everything is over; only the echo of its voices is left.
    over: bool,
    quiet: u32,
    tail: usize,
}
impl Playing {
    fn done(&self) -> bool { self.fade <= 0.0 || (self.over && self.quiet > 25) || self.tail > SR as usize * 9 }
    /// The next block, before voices.
    fn next(&mut self, n: usize) -> Buf {
        let frozen = self.paused && self.level < 0.001;
        if frozen && !self.ending { return Buf::silence(1, n); }
        let mut b = if self.over { Buf::silence(1, n) } else { self.read.read(n, &self.opts) };
        if !self.over {
            self.pitch.run(&mut b, &self.opts);
            if self.read.over() {
                let left = self.left.unwrap_or_else(|| self.pitch.tail()).saturating_sub(n);
                self.left = Some(left);
                self.over = left == 0;
            }
        }
        let drop = 1.0 / (self.opts.fade_out.max(0.0125) * SR);
        for i in 0..n {
            self.level += (if self.paused { 0.0 } else { 1.0 } - self.level) * 0.01;
            if self.ending { self.fade = (self.fade - drop).max(0.0); }
            for c in &mut b.ch { c[i] *= self.level * self.fade; }
        }
        b
    }
    /// Goes on at the same moment of the file, but with another start, end or direction.
    fn swap(&mut self, audio: Arc<Buf>, o: &SoundOpts, len: usize) {
        let all = len as f32 / SR;
        let part = |c: (f32, f32, bool)| { let a = c.0.min(all); (a, if c.1 <= 0.0 { all } else { c.1.clamp(a, all) }, c.2) };
        let ((a, z, r), (a2, z2, r2)) = (part(self.cut), part(o.cut()));
        let p = self.read.progress(&self.opts);
        let t = if r { z - (z - a) * p } else { a + (z - a) * p };
        let p = if r2 { z2 - t } else { t - a2 } / (z2 - a2).max(1e-3);
        self.seconds = audio.seconds();
        self.read.swap(audio, p, &self.opts);
        self.cut = o.cut();
        *self.opts = o.clone();
    }
}

struct Preview { audio: Arc<Buf>, pos: usize, keys: Vec<Key> }

fn make(name: &str) -> Box<dyn Fx> { (registry::find(name).unwrap().make)() }

pub struct Rt {
    shared: Arc<Shared>,
    vm: Option<Box<Vm>>,
    cfg: Box<Config>,
    mic: Option<Puller>,
    head: Option<Producer<f32>>,
    vmic: Option<Producer<f32>>,
    playing: Vec<Playing>,
    preview: Option<Preview>,
    beat: Player,
    /// Selection currently used by the script, and a countdown before a change.
    active: Vec<Key>,
    wait: u32,
    mic_level: f32,
    duck: f32,
    gate: Box<dyn Fx>,
    clean: Box<dyn Fx>,
    lim: [Box<dyn Fx>; 2],
    vol: [f32; 4],
    broken: Option<String>,
    good: u32,
    n: u64,
}

fn stereo_into(p: &mut Option<Producer<f32>>, b: &Buf) {
    if let Some(p) = p {
        let (l, r) = (b.side(0), b.side(1));
        if p.slots() >= l.len() * 2 {
            for i in 0..l.len() { let _ = p.push(l[i]); let _ = p.push(r[i]); }
        }
    }
}

impl Rt {
    pub fn new(shared: Arc<Shared>, cfg: Config) -> Rt {
        Rt {
            shared, vm: None, cfg: Box::new(cfg), mic: None, head: None, vmic: None, playing: vec![], preview: None, beat: Player::new(),
            active: vec![], wait: 0, mic_level: 0.0, duck: 1.0, gate: make("Gate"), clean: make("Denoise"), lim: [make("Limiter"), make("Limiter")],
            vol: [0.0; 4], broken: None, good: 0, n: 0,
        }
    }

    pub fn command(&mut self, c: RtCmd) {
        match c {
            RtCmd::Mic(m) => self.mic = m,
            RtCmd::Headphones(p) => self.head = p,
            RtCmd::VirtualMic(p) => self.vmic = p,
            RtCmd::Script(v) => {
                v.set_selected(&self.active);
                self.vm = Some(v);
                self.broken = None;
                *self.shared.live_error.lock() = None;
                self.push_settings();
            }
            RtCmd::Settings(c) => {
                if c.denoise > 0.0 && self.cfg.denoise <= 0.0 { self.clean = make("Denoise"); }
                self.cfg = c;
                self.push_settings();
            }
            RtCmd::Play { id, kind, key, audio, opts, pitch, only_me } => {
                let again = match (opts.again, self.cfg.replay) { (Again::Default, Replay::Overlap) => Again::Overlap, (Again::Default, _) => Again::Restart, (a, _) => a };
                for p in &mut self.playing {
                    let same = p.kind == kind && p.key == key;
                    let stop = match kind {
                        Kind::Sound => p.kind == kind && (self.cfg.one_at_a_time || opts.solo || (same && again != Again::Overlap)),
                        Kind::Speech | Kind::Catalog => p.kind == kind,
                    };
                    // A restart should be instant, not fade for seconds.
                    if stop { p.ending = true; if same { p.opts.fade_out = 0.0; } }
                }
                self.playing.push(Playing { id, kind, key, seconds: audio.seconds(), read: Reader::new(audio), pitch, cut: opts.cut(), opts, only_me, left: None, fade: 1.0, ending: false, paused: false, level: 1.0, side: [f32::NAN; 2], over: false, quiet: 0, tail: 0 });
            }
            RtCmd::Tune(k, o) => for p in self.playing.iter_mut().filter(|p| p.kind == Kind::Sound && p.key == k) { p.opts = o.clone(); },
            RtCmd::Swap { key, audio, opts, len } => for p in self.playing.iter_mut().filter(|p| p.kind == Kind::Sound && p.key == key && !p.ending) { p.swap(audio.clone(), &opts, len); },
            RtCmd::Pause(kind, k) => for p in self.playing.iter_mut().filter(|p| p.kind == kind && p.key == k) { p.paused = !p.paused; },
            RtCmd::Stop(w) => for p in &mut self.playing {
                if w.as_ref().is_none_or(|(k, i)| p.kind == *k && p.key == *i) { p.ending = true; p.paused = false; }
            },
            RtCmd::StopAll => {
                // This button means "silence now", so long fades are cut short.
                for p in &mut self.playing { p.ending = true; p.paused = false; p.opts.fade_out = p.opts.fade_out.min(0.05); }
                self.preview = None;
                self.beat.silence();
            }
            RtCmd::Beat(c) => self.beat.command(c),
            RtCmd::Preview { audio, keys } => self.preview = Some(Preview { audio, pos: 0, keys }),
        }
    }

    fn push_settings(&self) {
        if let Some(v) = &self.vm { v.set_settings(self.cfg.hear_myself || self.preview.is_some(), self.cfg.mic_on); }
    }

    /// Mixes everything that plays: [sounds, speech, only me, only others].
    fn mix(&mut self, n: usize) -> [Buf; 4] {
        let mut out = [Buf::silence(2, n), Buf::silence(2, n), Buf::silence(2, n), Buf::silence(2, n)];
        let mut list = std::mem::take(&mut self.playing);
        for p in &mut list {
            let mut b = p.next(n);
            let mix = || if self.cfg.voices_on { self.cfg.selected.clone() } else { vec![] };
            let keys = match (p.kind, &p.opts.voices) {
                (_, Voices::List(k)) => k.clone(),
                (_, Voices::Mix) => mix(),
                (Kind::Sound, Voices::None) if self.cfg.mix_on_sounds => mix(),
                _ => vec![],
            };
            if !keys.is_empty() && self.broken.is_none() {
                if let Some(v) = &self.vm {
                    match v.voices(p.id, &keys, b.clone()) {
                        Ok(x) => b = x,
                        Err(e) => self.shared.live(&e),
                    }
                }
            }
            if p.over {
                p.tail += n;
                if keys.is_empty() || b.peak() < 8e-4 { p.quiet += if keys.is_empty() { 100 } else { 1 }; } else { p.quiet = 0; }
            }
            b.to_stereo();
            let vol = if p.kind == Kind::Sound { p.opts.volume } else { 1.0 };
            let want = [vol * (1.0 - p.opts.pan.max(0.0)), vol * (1.0 + p.opts.pan.min(0.0))];
            for c in 0..2 {
                if p.side[c].is_nan() { p.side[c] = want[c]; }
                let (g0, d) = (p.side[c], (want[c] - p.side[c]) / n as f32);
                for (i, x) in b.ch[c].iter_mut().enumerate() { *x *= g0 + d * i as f32; }
                p.side[c] = want[c];
            }
            // With voices, the fade must also cover their echo.
            if !keys.is_empty() && p.ending { b.scale(p.fade); }
            let to = if p.only_me || p.kind == Kind::Catalog || p.opts.output == Output::OnlyMe { 2 } else if p.opts.output == Output::OnlyOthers { 3 } else if p.kind == Kind::Sound { 0 } else { 1 };
            let g = match p.kind { Kind::Sound | Kind::Catalog => self.cfg.sound_volume, Kind::Speech => self.cfg.speech_volume };
            out[to].add(&b, g);
        }
        list.retain(|p| !p.done());
        self.playing = list;
        out
    }

    pub fn block(&mut self, n: usize) {
        self.n += 1;
        let m = self.shared.clone();
        let m = &m.meters;

        // 1. Microphone, or silence for people without one.
        let mut x = Buf::silence(1, n);
        if let Some(r) = &mut self.mic { r.read(n, |i, f| x.ch[0][i] = f[0]); }
        if self.cfg.mic_gain_db != 0.0 { x.scale(db(self.cfg.mic_gain_db)); }
        m.mic.show(x.peak());
        if self.cfg.denoise > 0.0 { self.clean.run(&mut x, &[self.cfg.denoise]); }
        if self.cfg.gate_on { self.gate.run(&mut x, &[self.cfg.gate_db, 2.0, 140.0, 90.0]); }

        // 2. A preview takes the place of the mic, and only you hear it.
        let had_preview = self.preview.is_some();
        if let Some(p) = &mut self.preview {
            for i in 0..n { x.ch[0][i] = p.audio.ch[0].get(p.pos + i).copied().unwrap_or(0.0); }
            p.pos += n;
            // Leave time for echoes to fade.
            if p.pos > p.audio.len() + SR as usize { self.preview = None; }
        }

        // 3. Fade the mic out briefly before voices change, so it never clicks.
        let want: Vec<Key> = match &self.preview { Some(p) => p.keys.clone(), None if self.cfg.voices_on => self.cfg.selected.clone(), None => vec![] };
        if want != self.active {
            self.wait += 1;
            if self.wait as usize * n > 1900 {
                if let Some(v) = &self.vm { v.set_selected(&want); }
                self.active = want.clone();
                self.wait = 0;
            }
        } else {
            self.wait = 0;
        }
        if had_preview != self.preview.is_some() || self.n % 64 == 1 { self.push_settings(); }
        let to = if want == self.active && (self.cfg.mic_on || self.preview.is_some()) { 1.0 } else { 0.0 };
        for s in &mut x.ch[0] {
            self.mic_level += (to - self.mic_level) * 0.012;
            *s *= self.mic_level;
        }

        // 4. Sounds and speech, with the voices they use.
        let hush = self.playing.iter().filter(|p| p.kind == Kind::Sound && !p.paused && !p.over && !p.ending && !p.only_me).map(|p| if p.opts.mute_mic { 0.0 } else { 1.0 - p.opts.duck }).fold(1.0f32, f32::min);
        for s in &mut x.ch[0] {
            self.duck += (hush - self.duck) * if hush < self.duck { 0.002 } else { 0.0003 };
            *s *= self.duck;
        }
        let [mut snd, spk, mut snd_me, others] = self.mix(n);
        if let Some(b) = self.beat.block(n) { if self.beat.only_me() { snd_me.add(&b, 1.0); } else { snd.add(&b, 1.0); } }
        m.sounds.show(snd.peak().max(snd_me.peak()).max(others.peak()));
        m.speech.show(spk.peak());

        // 5. The user's Main.luau decides the rest.
        let voice_in = x.peak();
        let plain = |a: &Buf, b: &Buf| { let mut o = a.clone(); o.add(b, 1.0); o };
        let (mut head, mut vmic) = match &self.vm {
            Some(v) if self.broken.is_none() => match v.process(x, snd.clone(), spk.clone()) {
                Ok(r) => {
                    self.good += 1;
                    if self.good == 200 { *self.shared.live_error.lock() = None; }
                    r
                }
                Err(e) => {
                    self.good = 0;
                    self.shared.live(&e);
                    if e.contains("took too long") { self.broken = Some(e); }
                    // Never leak the plain voice when the script fails.
                    (plain(&snd, &spk), plain(&snd, &spk))
                }
            },
            _ => (plain(&snd, &spk), plain(&snd, &spk)),
        };
        head.add(&snd_me, 1.0);
        vmic.add(&others, 1.0);
        if had_preview { vmic = Buf::silence(2, n); }
        head.to_stereo();
        vmic.to_stereo();
        let mut voice = vmic.clone();
        voice.add(&snd, -1.0);
        voice.add(&spk, -1.0);
        voice.add(&others, -1.0);
        m.voice.show(if voice_in > 1e-5 || self.mic.is_some() { voice.peak() } else { 0.0 });

        // 6. Volumes and safety limiters.
        for (k, (b, v)) in [(&mut head, self.cfg.headphone_volume), (&mut vmic, self.cfg.virtual_mic_volume)].into_iter().enumerate() {
            let (g0, d) = (self.vol[k], (v - self.vol[k]) / n as f32);
            for c in &mut b.ch { for (i, x) in c.iter_mut().enumerate() { *x *= g0 + d * i as f32; } }
            self.vol[k] = v;
            self.lim[k].run(b, &[-0.5, 90.0]);
        }
        m.headphones.show(head.peak());
        m.virtual_mic.show(vmic.peak());
        stereo_into(&mut self.head, &head);
        stereo_into(&mut self.vmic, &vmic);
        #[cfg(test)]
        { self.shared.tap.lock().push((head, vmic)); }

        if self.n % 3 == 0 {
            if let Some(mut b) = self.shared.beat.try_lock() { *b = self.beat.now_playing(); }
            if let Some(mut l) = self.shared.playing.try_lock() {
                l.clear();
                l.extend(self.playing.iter().filter(|p| !p.ending && !p.over).map(|p| Now { id: p.id, kind: p.kind, key: p.key.clone(), at: p.read.progress(&p.opts), seconds: p.seconds / p.opts.speed, paused: p.paused, looped: p.opts.looped }));
                self.shared.previewing.store(self.preview.is_some(), Relaxed);
            }
        }
    }
}

pub fn run(rx: Receiver<RtCmd>, shared: Arc<Shared>, cfg: Config) {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::Threading::*;
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let _ = windows::Win32::Media::timeBeginPeriod(1);
    }
    let mut n = cfg.block;
    let mut rt = Rt::new(shared.clone(), cfg);
    let mut next = Instant::now();
    loop {
        loop {
            match rx.try_recv() {
                Ok(c) => rt.command(c),
                Err(crossbeam_channel::TryRecvError::Empty) => break,
                Err(_) => return,
            }
        }
        // The script says how big its blocks are, so size and script change together.
        if let Some(v) = &rt.vm { n = v.block(); }
        let t = Instant::now();
        rt.block(n);
        let len = Duration::from_secs_f64(n as f64 / SR as f64);
        shared.meters.load.show(t.elapsed().as_secs_f32() / len.as_secs_f32());
        next += len;
        let now = Instant::now();
        if next > now { std::thread::sleep(next - now); } else if now - next > Duration::from_millis(120) { next = now; }
    }
}
