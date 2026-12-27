//! Connects the app to the three audio threads.

pub mod beat;
pub mod io;
#[cfg(target_os = "linux")]
pub mod linux_mic;
pub mod live;
pub mod pipe;
pub mod prep;
pub mod rt;
pub mod speech;

use crate::config::{Config, Replay};
use crate::script::meta::{Entry, Key};
use crate::script::project::Project;
use crate::script::vm::{Level, Log};
use crate::sound_opts::{Again, SoundOpts};
use crossbeam_channel::{unbounded, Sender};
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Sound,
    Speech,
    /// Listening to something in the catalog. Only you hear it.
    Catalog,
}

/// Something that is playing right now.
#[derive(Clone, Debug)]
pub struct Now { pub id: u64, pub kind: Kind, pub key: Key, pub at: f32, pub seconds: f32, pub paused: bool, pub looped: bool }

/// A recording from the Beats tab.
#[derive(Clone)]
pub struct Take { pub seconds: f32, pub mp3: Arc<Vec<u8>> }

/// A level that the audio thread writes and the app reads.
#[derive(Default)]
pub struct Meter(AtomicU32);
impl Meter {
    /// Keeps the highest value until the app has read it.
    pub fn show(&self, v: f32) {
        if v > f32::from_bits(self.0.load(Relaxed)) { self.0.store(v.to_bits(), Relaxed); }
    }
    pub fn take(&self) -> f32 { f32::from_bits(self.0.swap(0, Relaxed)) }
}
#[derive(Default)]
pub struct Meters { pub mic: Meter, pub voice: Meter, pub sounds: Meter, pub speech: Meter, pub headphones: Meter, pub virtual_mic: Meter, pub load: Meter }

/// Everything known about the open project.
#[derive(Clone, Default)]
pub struct Library {
    pub version: u64,
    pub dir: Option<PathBuf>,
    pub project: Option<Project>,
    pub text: [String; 3],
    pub voices: Vec<Entry>,
    pub sounds: Vec<Entry>,
    pub error: Option<String>,
}

#[derive(Default)]
pub struct Shared {
    pub meters: Meters,
    pub io: Mutex<io::IoState>,
    pub library: Mutex<Library>,
    pub playing: Mutex<Vec<Now>>,
    pub beat: Mutex<beat::BeatNow>,
    /// The finished recording of the Beats tab, until it is saved or thrown away.
    pub take: Mutex<Option<Take>>,
    /// Seconds of the recording that runs now.
    pub recording: Mutex<Option<f32>>,
    pub previewing: AtomicBool,
    pub speaking: AtomicBool,
    /// Messages, newest first.
    pub said: Mutex<Vec<speech::Said>>,
    pub live_error: Mutex<Option<String>>,
    pub logs: Mutex<VecDeque<Log>>,
    pub toasts: Mutex<VecDeque<String>>,
    pub waker: Mutex<Option<Box<dyn Fn() + Send + Sync>>>,
    #[cfg(test)]
    pub tap: Mutex<Vec<(crate::dsp::Buf, crate::dsp::Buf)>>,
}
impl Shared {
    pub fn log(&self, l: Log) {
        let mut q = self.logs.lock();
        if q.len() >= 500 { q.pop_front(); }
        q.push_back(l);
    }
    pub fn info(&self, t: String) { self.log(Log { level: Level::Info, text: t }); }
    pub fn warn(&self, t: String) { self.log(Log { level: Level::Warn, text: t }); }
    pub fn error(&self, t: String) { self.log(Log { level: Level::Error, text: t }); }
    pub fn toast(&self, t: String) { self.toasts.lock().push_back(t); }
    /// Reports a mistake that happened while audio was running, once.
    pub fn live(&self, e: &str) {
        let mut l = self.live_error.lock();
        if l.as_deref() != Some(e) {
            self.error(format!("{e}\nVoices are off until this is fixed. Sounds still play."));
            *l = Some(e.into());
        }
    }
    pub fn wake(&self) { if let Some(w) = &*self.waker.lock() { w(); } }
}

#[derive(Clone)]
pub struct Engine {
    pub shared: Arc<Shared>,
    pub rt: Sender<rt::RtCmd>,
    pub prep: Sender<prep::PrepCmd>,
    pub io: Sender<io::IoCmd>,
}

fn want(c: &Config) -> io::Want { io::Want { mic: c.mic.clone(), headphones: c.headphones.clone(), virtual_mic: c.virtual_mic.clone(), block: c.block } }

impl Engine {
    pub fn start(cfg: &Config) -> Engine {
        crate::dsp::set_pitch_window(cfg.pitch_window);
        let shared = Arc::new(Shared::default());
        let (rt, rt_rx) = unbounded();
        let (prep, prep_rx) = unbounded();
        let (io, io_rx) = unbounded();
        let (s, c) = (shared.clone(), cfg.clone());
        let go = |n: &str, f: Box<dyn FnOnce() + Send>| { std::thread::Builder::new().name(n.into()).spawn(f).expect("could not start a thread"); };
        go("live audio", Box::new(move || rt::run(rt_rx, s, c)));
        let (p, b) = (prep::Prep::new(rt.clone(), shared.clone(), cfg.block), prep_rx);
        go("background", Box::new(move || prep::run(b, p)));
        let (r, s) = (rt.clone(), shared.clone());
        go("devices", Box::new(move || io::run(io_rx, r, s)));
        let _ = io.send(io::IoCmd::Use(want(cfg)));
        if let Some(d) = &cfg.project { let _ = prep.send(prep::PrepCmd::Open(d.clone())); }
        Engine { shared, rt, prep, io }
    }

    /// Call after any setting changed.
    pub fn apply(&self, old: &Config, new: &Config) {
        if want(old) != want(new) { let _ = self.io.send(io::IoCmd::Use(want(new))); }
        let reload = old.pitch_window != new.pitch_window;
        if reload { crate::dsp::set_pitch_window(new.pitch_window); }
        if old.block != new.block { let _ = self.prep.send(prep::PrepCmd::Block(new.block)); } else if reload { let _ = self.prep.send(prep::PrepCmd::Reload); }
        let _ = self.rt.send(rt::RtCmd::Settings(Box::new(new.clone())));
    }

    /// Plays a sound, or stops or pauses it if it plays and the user chose that.
    pub fn trigger(&self, key: &Key, replay: Replay, only_me: bool) {
        let on = self.shared.playing.lock().iter().any(|p| p.kind == Kind::Sound && p.key == *key);
        let again = self.shared.library.lock().sounds.iter().find(|e| e.key == *key).map_or(Again::Default, |e| SoundOpts::read(&e.tags).again);
        let _ = match again {
            Again::Pause if on => self.rt.send(rt::RtCmd::Pause(Kind::Sound, key.clone())),
            Again::Stop if on => self.rt.send(rt::RtCmd::Stop(Some((Kind::Sound, key.clone())))),
            Again::Default if on && replay == Replay::Stop => self.rt.send(rt::RtCmd::Stop(Some((Kind::Sound, key.clone())))),
            _ => { let _ = self.prep.send(prep::PrepCmd::Play { key: key.clone(), only_me }); Ok(()) }
        };
    }
    pub fn stop(&self, kind: Kind, key: &Key) { let _ = self.rt.send(rt::RtCmd::Stop(Some((kind, key.clone())))); }

    /// Says something with the settings as they are now.
    pub fn speak(&self, text: &str, c: &Config, how: speech::How) {
        speech::speak(Arc::new(speech::recipe(text, c, &self.shared, c.block)), how, c.mix_on_speech, self.rt.clone(), self.shared.clone());
    }
    /// Says a message from the list again, with the settings it had.
    pub fn say_again(&self, id: u64) {
        let r = self.shared.said.lock().iter().find(|x| x.id == id).map(|x| x.recipe.clone());
        if let Some(r) = r { speech::speak(r, speech::How::Again, false, self.rt.clone(), self.shared.clone()); }
    }
    /// Records the Beats tab until `stop_recording`. The file is made in the background.
    pub fn record_beat(&self) {
        let (tx, rx) = unbounded::<crate::dsp::Buf>();
        *self.shared.recording.lock() = Some(0.0);
        let s = self.shared.clone();
        let rt = self.rt.clone();
        std::thread::spawn(move || {
            const MOST: usize = 48_000 * 60 * 20;
            let mut all = crate::dsp::Buf::silence(2, 0);
            for b in rx.iter() {
                for c in 0..2 { all.ch[c].extend_from_slice(&b.ch[c]); }
                *s.recording.lock() = Some(all.seconds());
                if all.len() > MOST { let _ = rt.send(rt::RtCmd::Beat(beat::BeatCmd::Record(None))); s.toast("The recording was stopped after 20 minutes.".into()); break; }
            }
            // Silence before the first sound is of no use.
            let first = (0..all.len()).find(|i| all.ch[0][*i].abs().max(all.ch[1][*i].abs()) > 1e-3);
            match first {
                None => s.toast("Nothing was recorded. Start the beat or tap a sound while recording.".into()),
                Some(i) => {
                    let i = i.saturating_sub(240);
                    for c in &mut all.ch { c.drain(..i); }
                    crate::dsp::offline::fade(&mut all, 0.02, true);
                    // MP3 makes peaks a little higher, so leave some room.
                    if all.peak() > 0.75 { crate::dsp::run_on_file((crate::dsp::registry::find("Limiter").unwrap().make)().as_mut(), &mut all, &[-2.5, 90.0]); }
                    match crate::mp3::encode(&all) {
                        Ok(m) => *s.take.lock() = Some(Take { seconds: all.seconds(), mp3: Arc::new(m) }),
                        Err(e) => s.toast(e),
                    }
                }
            }
            *s.recording.lock() = None;
            s.wake();
        });
        let _ = self.rt.send(rt::RtCmd::Beat(beat::BeatCmd::Record(Some(tx))));
    }
    pub fn stop_recording(&self) { let _ = self.rt.send(rt::RtCmd::Beat(beat::BeatCmd::Record(None))); }
    pub fn beat(&self, c: beat::BeatCmd) { let _ = self.rt.send(rt::RtCmd::Beat(c)); }

    /// Plays something only for you, such as a catalog sound.
    pub fn listen(&self, id: &str, audio: crate::dsp::Buf) {
        let _ = self.rt.send(rt::RtCmd::Play { id: u64::MAX, kind: Kind::Catalog, key: Key::Str(id.into()), audio: Arc::new(audio), opts: Default::default(), pitch: Box::new(live::Pitch::new(&Default::default())), only_me: true });
    }
}

#[cfg(test)]
mod tests {
    use super::{prep::*, rt::*, *};
    use crate::config::Config;
    use std::time::Duration;

    /// Runs both threads' code by hand, with no sound card, like a user without a mic.
    #[test]
    fn soundboard_works_without_a_microphone() {
        let d = std::env::temp_dir().join("vox-engine");
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        crate::script::project::init(&d, None).unwrap();
        let shared = Arc::new(Shared::default());
        let (tx, rx) = unbounded();
        let mut prep = Prep::new(tx.clone(), shared.clone(), 480);
        let mut cfg = Config::default();
        let mut rt = Rt::new(shared.clone(), cfg.clone());
        prep.command(PrepCmd::Open(d.clone()));
        assert!(shared.library.lock().error.is_none(), "{:?}", shared.library.lock().error);
        let pump = |rt: &mut Rt, n: usize| -> (f32, f32) {
            rx.try_iter().for_each(|c| rt.command(c));
            shared.tap.lock().clear();
            for _ in 0..n { rt.block(480); }
            let t = shared.tap.lock();
            (t.iter().map(|x| x.0.peak()).fold(0.0, f32::max), t.iter().map(|x| x.1.peak()).fold(0.0, f32::max))
        };
        assert_eq!(pump(&mut rt, 20), (0.0, 0.0), "silent at rest");
        prep.command(PrepCmd::Play { key: Key::Num(1), only_me: false });
        let (h, v) = pump(&mut rt, 50);
        assert!(h > 0.3 && v > 0.3, "both hear the sound: {h} {v}");
        assert_eq!(shared.playing.lock().len(), 1);
        rt.command(RtCmd::StopAll);
        pump(&mut rt, 5);
        assert_eq!(pump(&mut rt, 5), (0.0, 0.0), "stopped");
        prep.command(PrepCmd::Play { key: Key::Num(1), only_me: true });
        let (h, v) = pump(&mut rt, 50);
        assert!(h > 0.3 && v == 0.0, "only me");
        rt.command(RtCmd::StopAll);
        pump(&mut rt, 10);
        cfg.speech_values.insert("echo".into(), 60.0);
        cfg.speech_voices = vec![Key::Num(8)];
        let say = |c: &Config, how| {
            speech::speak(Arc::new(speech::recipe("Hello there", c, &shared, c.block)), how, false, tx.clone(), shared.clone());
            while shared.speaking.load(Relaxed) || shared.said.lock().iter().any(|x| x.making) { std::thread::sleep(Duration::from_millis(5)); }
        };
        say(&cfg, speech::How::Say);
        assert!(pump(&mut rt, 60).1 > 0.1, "speech reaches others");
        rt.command(RtCmd::StopAll);
        pump(&mut rt, 10);
        say(&cfg, speech::How::Listen);
        let (h, v) = pump(&mut rt, 60);
        assert!(h > 0.1 && v == 0.0, "listening is private");
        // What was said is stored, and made again the same after it is dropped.
        let first = shared.said.lock()[0].clone();
        assert_eq!(first.recipe.about, "Echo 60%, Robot");
        let mp3 = first.mp3.clone().unwrap();
        assert!(crate::media::decode(mp3.to_vec(), Some("mp3")).unwrap().rms() > 0.02);
        cfg.speech_values.insert("echo".into(), 0.0);
        for _ in 0..3 { say(&cfg, speech::How::Say); }
        {
            let l = shared.said.lock();
            assert_eq!(l.iter().map(|x| x.mp3.is_some()).collect::<Vec<_>>(), [true, true, true, false], "only the newest three are kept");
        }
        assert!(*shared.said_mp3(first.id).unwrap() == *mp3, "made again from its own settings, not from today's");
        shared.said.lock()[0].at -= Duration::from_secs(181);
        shared.tidy_said();
        assert!(shared.said.lock()[0].mp3.is_none(), "dropped after three minutes");
        cfg.speech_voices.clear();
        while rx.try_recv().is_ok() {}
        rt.command(RtCmd::StopAll);
        pump(&mut rt, 200);
        prep.command(PrepCmd::Preview(vec![Key::Num(3)]));
        let (h, v) = pump(&mut rt, 100);
        assert!(h > 0.05 && v == 0.0, "previews stay private: {h} {v}");
        pump(&mut rt, 400);

        // Per-sound settings: loop, pause, output, mute the mic and voices.
        let mut opts = |rt: &mut Rt, f: &str| {
            let src = std::fs::read_to_string(d.join("src/Sounds.luau")).unwrap();
            let t = crate::script::meta::edit_tags(&src, &Key::Num(4), |t| { t.0.retain(|(k, _)| ["name", "file"].contains(&k.as_str())); for p in f.split(';').filter(|p| !p.is_empty()) { let (k, v) = p.split_once('=').unwrap(); t.set(k, v); } }).unwrap();
            std::fs::write(d.join("src/Sounds.luau"), t).unwrap();
            prep.command(PrepCmd::Reload);
            rt.command(RtCmd::StopAll);
            pump(rt, 30);
            prep.command(PrepCmd::Play { key: Key::Num(4), only_me: false });
        };
        opts(&mut rt, "");
        pump(&mut rt, 200);
        assert!(shared.playing.lock().is_empty(), "plays once");
        opts(&mut rt, "loop=yes;gap=0.1");
        assert!(pump(&mut rt, 600).1 > 0.1 && !shared.playing.lock().is_empty(), "keeps looping");
        rt.command(RtCmd::Pause(Kind::Sound, Key::Num(4)));
        pump(&mut rt, 20);
        assert!(pump(&mut rt, 20).1 < 0.001 && shared.playing.lock()[0].paused, "paused");
        rt.command(RtCmd::Pause(Kind::Sound, Key::Num(4)));
        assert!(pump(&mut rt, 200).1 > 0.1, "goes on");
        opts(&mut rt, "loop=yes;loops=2");
        pump(&mut rt, 350);
        assert!(shared.playing.lock().is_empty(), "stops after two rounds");
        opts(&mut rt, "output=me");
        let (h, v) = pump(&mut rt, 60);
        assert!(h > 0.1 && v == 0.0, "only me");
        opts(&mut rt, "output=others");
        let (h, v) = pump(&mut rt, 60);
        assert!(h == 0.0 && v > 0.1, "only others");
        opts(&mut rt, "voices=3, 25");
        pump(&mut rt, 145);
        assert!(pump(&mut rt, 40).1 > 0.003, "the cave echoes after the sound is over");
        pump(&mut rt, 1200);
        assert!(shared.playing.lock().is_empty() && shared.live_error.lock().is_none());
        opts(&mut rt, "start=0.2;end=0.7;speed=2;reverse=yes;pitch=5;volume=50%");
        pump(&mut rt, 30);
        assert!(shared.playing.lock().is_empty(), "0.5 s at double speed takes 0.25 s");
        opts(&mut rt, "");
        rt.command(RtCmd::StopAll);
        pump(&mut rt, 30);

        // A broken edit keeps the last working version running.
        let p = d.join("src/Voices.luau");
        let good = std::fs::read_to_string(&p).unwrap();
        std::fs::write(&p, good.replacen("return Engine", "retrn Engine", 1)).unwrap();
        prep.command(PrepCmd::Reload);
        assert!(shared.library.lock().error.as_ref().unwrap().starts_with("Voices:"));
        assert_eq!(shared.library.lock().voices.len(), 40, "the list stays visible");
        prep.command(PrepCmd::Play { key: Key::Num(3), only_me: false });
        assert!(pump(&mut rt, 20).1 > 0.1);

        // A voice that crashes while live must mute the voice, not leak it.
        let mut bad = good.clone();
        bad = bad.replacen("Stream = Engine.VoiceShift(Stream, { Pitch = -4.5, Formant = -2.6 })", "error('boom')", 1);
        std::fs::write(&p, bad).unwrap();
        prep.command(PrepCmd::Reload);
        cfg.selected = vec![Key::Num(1)];
        rt.command(RtCmd::Settings(Box::new(cfg)));
        pump(&mut rt, 300);
        assert!(shared.live_error.lock().as_ref().unwrap().contains("boom"));
        prep.command(PrepCmd::Play { key: Key::Num(3), only_me: false });
        assert!(pump(&mut rt, 20).1 > 0.1, "sounds survive a broken voice");
        let _ = Duration::ZERO;
    }
}
