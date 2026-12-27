//! Speaking, and remembering what was said.
//!
//! The settings of a message are copied the moment it is spoken. The finished
//! MP3 is kept for the newest messages for a few minutes. After that it is made
//! again from the stored settings, so later changes can't creep in.

use super::rt::RtCmd;
use super::{Kind, Shared};
use crate::config::Config;
use crate::dsp::{db, Buf};
use crate::script::meta::Key;
use crate::script::vm::{Program, Vm};
use crate::sound_opts::{SoundOpts, Voices};
use crossbeam_channel::Sender;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const KEEP: usize = 3;
pub const FOR: Duration = Duration::from_secs(180);
const LIST: usize = 30;

/// Everything needed to make a message again, exactly as it was.
pub struct Recipe {
    pub text: String,
    pub speaker: String,
    /// The engine's own settings, only what was changed.
    pub engine: crate::tts::settings::Values,
    /// Piper varies a little each time. The same seed gives the same result.
    pub seed: u64,
    /// The sliders under "How it sounds" that were moved.
    pub values: Vec<(&'static str, f32)>,
    pub voices: Vec<Key>,
    /// The scripts as they were.
    pub program: Option<Arc<Program>>,
    pub block: usize,
    /// For the list: "Speed 1.2x, Echo 40%".
    pub about: String,
}

impl Recipe {
    /// The spoken text with all sliders, but without voices on top.
    fn speech(&self) -> Result<Buf, String> {
        let mut a = crate::tts::speak(self)?;
        a.scale(db(-1.0));
        crate::speech_fx::apply(&mut a, &self.values);
        Ok(a)
    }
    fn vm(&self, s: &Arc<Shared>) -> Result<Option<Vm>, String> {
        let Some(p) = &self.program else { return Ok(None) };
        let s = s.clone();
        Vm::new(p, self.block, Arc::new(move |l| s.log(l))).map(Some)
    }
    fn finish(&self, vm: Option<&Vm>, a: Buf) -> Result<Vec<u8>, String> {
        let a = match vm { Some(v) if !self.voices.is_empty() => v.voiced(&self.voices, a)?, _ => a };
        crate::mp3::encode(&a)
    }
    /// Makes the whole MP3 from scratch.
    pub fn mp3(&self, s: &Arc<Shared>) -> Result<Vec<u8>, String> {
        let vm = self.vm(s)?;
        let a = self.speech()?;
        self.finish(vm.as_ref(), a)
    }
}

#[derive(Clone)]
pub struct Said {
    pub id: u64,
    pub recipe: Arc<Recipe>,
    pub at: Instant,
    /// Gone after a while; `Recipe` brings it back.
    pub mp3: Option<Arc<Vec<u8>>>,
    /// Still being made for the first time.
    pub making: bool,
}
impl Said {
    /// Seconds until the finished file is dropped.
    pub fn left(&self) -> Option<u64> { self.mp3.as_ref().map(|_| FOR.saturating_sub(self.at.elapsed()).as_secs()) }
}

#[derive(Clone, Copy, PartialEq)]
pub enum How { Say, /// Only you hear it, and it isn't remembered.
    Listen, /// Something from the list again.
    Again }

static NEXT: AtomicU64 = AtomicU64::new(1);

pub fn recipe(text: &str, c: &Config, s: &Shared, block: usize) -> Recipe {
    let l = s.library.lock();
    let values = crate::speech_fx::values(&c.speech_values);
    let engine = c.engine_values.get(&c.speaker).cloned().unwrap_or_default();
    let about = crate::tts::settings::about(&c.speaker, &engine).into_iter()
        .chain(values.iter().filter_map(|(k, v)| crate::speech_fx::find(k).map(|s| s.text(*v))))
        .chain(voices(c).iter().filter_map(|k| l.voices.iter().find(|e| e.key == *k).map(|e| e.name()))).collect::<Vec<_>>().join(", ");
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64);
    Recipe {
        text: text.into(), speaker: c.speaker.clone(), engine, seed: n,
        values, voices: voices(c), block, about,
        program: l.project.clone().filter(|_| l.error.is_none()).map(|project| Arc::new(Program { project, text: l.text.clone() })),
    }
}
fn voices(c: &Config) -> Vec<Key> { if c.mix_on_speech { if c.voices_on { c.selected.clone() } else { vec![] } } else { c.speech_voices.clone() } }

/// Makes and plays speech on its own thread, because a Piper voice may need a second.
pub fn speak(r: Arc<Recipe>, how: How, live_mix: bool, rt: Sender<RtCmd>, s: Arc<Shared>) {
    if s.speaking.swap(true, Relaxed) { return; }
    let id = NEXT.fetch_add(1, Relaxed);
    if how == How::Say {
        let mut l = s.said.lock();
        l.insert(0, Said { id, recipe: r.clone(), at: Instant::now(), mp3: None, making: true });
        l.truncate(LIST);
    }
    std::thread::spawn(move || {
        let run = || -> Result<(Option<Vm>, Buf), String> {
            let vm = r.vm(&s)?;
            let a = r.speech()?;
            Ok((vm, a))
        };
        let out = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)).unwrap_or_else(|_| Err("This voice crashed. Try another one.".into()));
        match out {
            Ok((vm, a)) => {
                let voices = if live_mix && how == How::Say { Voices::Mix } else if r.voices.is_empty() { Voices::None } else { Voices::List(r.voices.clone()) };
                let _ = rt.send(RtCmd::Play { id: (1 << 40) + id, kind: Kind::Speech, key: Key::Num(id as i64), audio: Arc::new(a.clone()), opts: Box::new(SoundOpts { voices, ..Default::default() }), pitch: Box::new(super::live::Pitch::new(&SoundOpts::default())), only_me: how == How::Listen });
                s.speaking.store(false, Relaxed);
                s.wake();
                if how == How::Say {
                    // The file is made right away, while everything is as it was.
                    let mp3 = r.finish(vm.as_ref(), a);
                    if let Some(x) = s.said.lock().iter_mut().find(|x| x.id == id) { x.making = false; x.mp3 = mp3.ok().map(Arc::new); }
                    s.tidy_said();
                }
            }
            Err(e) => {
                s.speaking.store(false, Relaxed);
                s.said.lock().retain(|x| x.id != id);
                s.toast(e.clone());
                s.error(e);
            }
        }
        s.wake();
    });
}

impl Shared {
    /// Drops finished files that are too old or not among the newest.
    pub fn tidy_said(&self) {
        for (i, x) in self.said.lock().iter_mut().enumerate() { if x.mp3.is_some() && (i >= KEEP || x.at.elapsed() >= FOR) { x.mp3 = None; } }
    }
    /// The MP3 of a message: the stored one, or made again from its settings.
    pub fn said_mp3(self: &Arc<Self>, id: u64) -> Result<Arc<Vec<u8>>, String> {
        let x = self.said.lock().iter().find(|x| x.id == id).cloned().ok_or("That message is gone.")?;
        match x.mp3 { Some(m) => Ok(m), None => x.recipe.mp3(self).map(Arc::new) }
    }
}
