//! The app window.

mod updates;
mod beats;
mod browse;
mod ask;
mod doc;
mod groups;
mod guide;
mod importer;
mod pics;
mod settings;
mod slide;
mod sounds;
mod speech;
mod strip;
mod studio;
pub mod theme;
mod voices;
mod welcome;
mod widgets;

use crate::config::{Config, Side};
use crate::engine::io::IoState;
use crate::engine::prep::PrepCmd;
use crate::engine::rt::RtCmd;
use crate::engine::{Engine, Library, Now};
use crate::hotkeys::{self, Hotkeys};
use crate::script::meta::{self, Key, Tags};
use crate::script::project::{self, Part, Project};
use crossbeam_channel::{unbounded, Receiver, Sender};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, RichText, Sense, Shape, Stroke, StrokeKind};
use std::path::PathBuf;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;
use std::time::{Duration, Instant};
use theme::Palette;
use widgets::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab { Studio, Voices, Sounds, Beats, Catalog, Speech, Guide, Settings }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum SettingsPage { Audio, Microphone, Soundboard, Hotkeys, Look, Project, Updates, About }

/// Answers from file windows, which run on their own thread.
pub enum Picked { OpenProject(PathBuf), NewProject(PathBuf), Voices(Vec<PathBuf>), Sounds(Vec<PathBuf>), Second(Option<PathBuf>),
    Wave(PathBuf, Arc<Vec<f32>>, f32),
    Picture(Key, PathBuf),
    PiperFiles(Vec<(String, Result<String, String>)>),
    Found(u32, Result<crate::catalog::Page, String>),
    Heard(String, Result<crate::dsp::Buf, String>),
    Added(String, Result<meta::NewEntry, String>),
    Tried(&'static str, crate::dsp::Buf),
    Saved(u64, Result<String, String>),
    Kept(u64, Result<meta::NewEntry, String>),
    Take(Result<Option<String>, String>),
    /// A new version was found or not, and if it was asked by hand.
    Update(Result<Option<crate::update::Release>, String>, bool),
    Updated(Result<PathBuf, String>),
    BeatWave(String, Result<beats::Wave, String>),
}

/// Which hotkey is being recorded.
#[derive(Clone, PartialEq, Debug)]
pub enum HotkeyFor { Mute, Voices, Hear, Stop, Voice(Key), Sound(Key) }

/// What a pressed hotkey does.
#[derive(Clone, Debug)]
enum Action { Mute, Voices, Hear, Stop, Voice(Key), Sound(Key) }

struct Toast { text: String, until: Instant, undo: Option<(Part, String)>, bad: bool }

/// A small form for a voice.
struct EditForm { part: Part, key: Key, name: String, description: String, category: String, icon: String, old_name: String }

pub struct App {
    eng: Arc<Engine>,
    piper: Arc<crate::piper_store::Store>,
    pics: pics::Pics,
    cfg: Config,
    /// Settings as last sent to the engine, and when they last changed.
    sent: Config,
    save_at: Option<Instant>,
    pal: Palette,
    tab: Tab,
    page: SettingsPage,
    updates: updates::Updates,
    /// The question before uninstalling is open.
    leaving: bool,
    /// Voxshift was uninstalled and closes now.
    gone: bool,
    lib: Arc<Library>,
    io: IoState,
    playing: Vec<Now>,
    tape: strip::Tape,
    toasts: Vec<Toast>,
    tx: Sender<Picked>,
    rx: Receiver<Picked>,
    keys: Hotkeys,
    actions: Vec<Action>,
    /// Keys let go a moment ago, in case the sound was still loading.
    let_go: Vec<(Key, Instant)>,
    recording: Option<HotkeyFor>,
    armed: bool,
    edit: Option<EditForm>,
    pub importer: Option<importer::Importer>,
    voice_search: String,
    board: sounds::Board,
    beats: beats::Beats,
    browse: browse::Browse,
    guide: guide::Guide,
    /// The sound whose picture is being changed.
    pick_menu: Option<Key>,
    icon_box: Option<(Key, String)>,
    speech_choose: bool,
    /// What this window just saved. Until the background thread has read exactly
    /// this, what it reports is older and would make things jump back.
    wrote: [Option<(String, Instant)>; 3],
    wrote_groups: Option<(Vec<project::Group>, Instant)>,
    /// The project that was already checked for old built-in things.
    checked: Option<PathBuf>,
    group_box: Option<groups::GroupBox>,
    /// The project still has built-in voices from an older version.
    renewable: bool,
    speech: speech::Speech,
    studio: studio::Studio,
    on_path: bool,
    shot: Option<(PathBuf, u32)>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext, open: Option<PathBuf>) -> App {
        cc.egui_ctx.set_fonts(theme::fonts());
        theme::more_fonts(cc.egui_ctx.clone());
        cc.egui_ctx.options_mut(|o| { o.fallback_theme = egui::Theme::Dark; o.theme_preference = egui::ThemePreference::Dark; });
        let mut cfg = Config::load();
        if let Some(d) = open { cfg.project = Some(d); }
        if cfg.project.as_ref().is_some_and(|d| !d.join(project::FILE).is_file()) { cfg.project = None; }
        let eng = Arc::new(Engine::start(&cfg));
        let c = cc.egui_ctx.clone();
        *eng.shared.waker.lock() = Some(Box::new(move || c.request_repaint()));
        let c = cc.egui_ctx.clone();
        let keys = Hotkeys::start(move || c.request_repaint());
        let (tx, rx) = unbounded();
        let (t, c) = (tx.clone(), cc.egui_ctx.clone());
        crate::single::listen(move |p| {
            let _ = t.send(Picked::Second(p));
            c.request_repaint();
        });
        // For tests: opens the Add sounds window with these files.
        #[cfg(debug_assertions)]
        if let Some(l) = std::env::var_os("VOXSHIFT_ADD") {
            let t = tx.clone();
            std::thread::spawn(move || { std::thread::sleep(Duration::from_secs(2)); let _ = t.send(Picked::Sounds(std::env::split_paths(&l).collect())); });
        }
        let pal = theme::with_buttons(&cfg);
        theme::apply(&cc.egui_ctx, &pal, !cfg.reduce_motion);
        let tab = match std::env::var("VOXSHIFT_TAB").as_deref() { Ok("studio") => Tab::Studio, Ok("sounds") => Tab::Sounds, Ok("beats") => Tab::Beats, Ok("speech") => Tab::Speech, Ok("settings") => Tab::Settings, Ok("catalog") => Tab::Catalog, Ok("guide") => Tab::Guide, _ => Tab::Voices };
        let app = App {
            sent: cfg.clone(), save_at: None, pal, tab, page: match std::env::var("VOXSHIFT_PAGE").as_deref() { Ok("updates") => SettingsPage::Updates, Ok(_) => SettingsPage::Look, _ => SettingsPage::Audio }, updates: Default::default(), leaving: false, gone: false, lib: Default::default(), io: Default::default(), playing: vec![], tape: Default::default(), toasts: vec![],
            tx, rx, keys, actions: vec![], let_go: vec![], recording: None, armed: false, edit: None, importer: None, voice_search: String::new(), board: Default::default(), beats: Default::default(), browse: Default::default(), guide: Default::default(), pick_menu: None, icon_box: None, speech_choose: false, wrote: Default::default(), wrote_groups: None, checked: None, group_box: None, renewable: false, piper: Default::default(), pics: pics::Pics::new(cc.egui_ctx.clone()),
            speech: Default::default(), studio: Default::default(), on_path: crate::shell_path::is_on(), shot: None, eng, cfg,
        };
        // A copy that is being worked on doesn't need this.
        let mut app = app;
        if app.cfg.ask_updates && (!cfg!(debug_assertions) || std::env::var_os("VOXSHIFT_UPDATES").is_some()) && std::env::var_os("VOXSHIFT_SHOT").is_none() { app.look_for_update(&cc.egui_ctx, false); }
        app
    }

    fn toast(&mut self, t: impl Into<String>) { self.push_toast(t.into(), None, false); }
    fn fail(&mut self, t: impl Into<String>) { self.push_toast(t.into(), None, true); }
    fn push_toast(&mut self, text: String, undo: Option<(Part, String)>, bad: bool) {
        self.toasts.retain(|t| t.text != text);
        let secs = if undo.is_some() || bad { 8 } else { 4 };
        self.toasts.push(Toast { text, until: Instant::now() + Duration::from_secs(secs), undo, bad });
        if self.toasts.len() > 4 { self.toasts.remove(0); }
    }

    /// Opens a file window without freezing the app.
    fn pick(&self, ctx: &egui::Context, f: impl FnOnce() -> Option<Picked> + Send + 'static) {
        let (tx, c) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            if let Some(p) = f() { let _ = tx.send(p); }
            c.request_repaint();
        });
    }
    fn pick_open(&self, ctx: &egui::Context) { self.pick(ctx, || ask::Ask::new().set_title("Open a Voxshift project folder").pick_folder().map(Picked::OpenProject)); }
    fn pick_new(&self, ctx: &egui::Context) { self.pick(ctx, || ask::Ask::new().set_title("Choose a folder for the new project").pick_folder().map(Picked::NewProject)); }
    fn pick_voices(&self, ctx: &egui::Context) { self.pick(ctx, || ask::Ask::new().set_title("Import voices").add_filter("Luau voices", &["luau", "lua"]).pick_files().map(Picked::Voices)); }
    fn pick_sounds(&self, ctx: &egui::Context) {
        self.pick(ctx, || {
            let mut all = crate::media::EXTENSIONS.to_vec();
            all.extend(["luau", "lua"]);
            ask::Ask::new().set_title("Add sounds, with or without their .luau files").add_filter("Sounds and scripts", &all).pick_files().map(Picked::Sounds)
        });
    }

    fn open_project(&mut self, d: PathBuf) {
        let d = if d.is_file() { d.parent().map(PathBuf::from).unwrap_or(d) } else { d };
        match Project::open(&d) {
            Ok(_) => {
                if self.studio.dirty() { return self.fail("Save or undo your changes in Studio before opening another project."); }
                self.cfg.recent.retain(|r| *r != d);
                self.cfg.recent.insert(0, d.clone());
                self.cfg.recent.truncate(6);
                if self.cfg.project.as_ref() != Some(&d) { self.cfg.selected.clear(); self.cfg.speech_values.clear(); self.cfg.speech_voices.clear(); self.cfg.open_group = None; }
                self.cfg.project = Some(d.clone());
                let _ = self.eng.prep.send(PrepCmd::Open(d));
            }
            Err(e) => self.fail(e),
        }
    }
    fn new_project(&mut self, d: PathBuf) {
        // Fill the chosen folder if it is empty, otherwise make one inside it.
        let d = if std::fs::read_dir(&d).map(|mut r| r.next().is_none()).unwrap_or(true) { d } else { (1..).map(|i| d.join(if i == 1 { "Voxshift project".into() } else { format!("Voxshift project {i}") })).find(|p| !p.exists()).unwrap() };
        match std::fs::create_dir_all(&d).map_err(|e| e.to_string()).and_then(|_| project::init(&d, None)) {
            Ok(_) => { self.open_project(d.clone()); self.toast(format!("Created a new project in {}", d.display())); }
            Err(e) => self.fail(e),
        }
    }

    /// Changes one project file on disk. Every edit made in the app goes through here.
    fn change(&mut self, part: Part, f: impl FnOnce(&str) -> Result<String, String>) -> Option<String> {
        let p = self.lib.project.clone()?;
        if self.studio.is_dirty(part) {
            self.fail(format!("{} has unsaved changes in Studio. Save them first.", part.name()));
            return None;
        }
        let r = p.read(part).and_then(|old| {
            let new = f(&old)?;
            crate::script::vm::check_syntax(part.name(), &new)?;
            p.write(part, &new)?;
            Ok((old, new))
        });
        let _ = self.eng.prep.send(PrepCmd::Reload);
        match r { Ok((old, new)) => { self.show_now(part, new); Some(old) } Err(e) => { self.fail(e); None } }
    }
    /// Shows a saved change at once, without waiting for the background thread.
    fn show_now(&mut self, part: Part, text: String) {
        if let Ok(m) = meta::read(&text) {
            let lost: Vec<usize> = meta::hidden(&m.entries).iter().map(|e| e.line).collect();
            let list: Vec<_> = m.entries.into_iter().filter(|e| !lost.contains(&e.line)).collect();
            let l = Arc::make_mut(&mut self.lib);
            match part { Part::Voices => l.voices = list, Part::Sounds => l.sounds = list, Part::Main => {} }
            l.text[part as usize] = text.clone();
            self.studio.refresh(&self.lib);
            self.actions.clear();
            self.merge_panel();
        }
        self.wrote[part as usize] = Some((text, Instant::now()));
    }
    fn set_tag(&mut self, part: Part, key: &Key, tag: &str, value: &str) { self.change(part, |s| meta::edit_tags(s, key, |t: &mut Tags| t.set(tag, value))); }
    fn delete(&mut self, part: Part, key: &Key, name: &str) {
        if let Some(old) = self.change(part, |s| meta::remove(s, key)) {
            if part == Part::Voices { self.cfg.selected.retain(|k| k != key); }
            self.push_toast(format!("Deleted {name}"), Some((part, old)), false);
        }
    }
    /// Deletes several sounds in one step, so one undo brings them all back.
    fn delete_many(&mut self, keys: &[Key]) {
        if let Some(old) = self.change(Part::Sounds, |s| keys.iter().try_fold(s.to_string(), |s, k| meta::remove(&s, k))) {
            self.push_toast(format!("Deleted {} sounds", keys.len()), Some((Part::Sounds, old)), false);
        }
    }
    fn duplicate(&mut self, part: Part, key: &Key) {
        self.change(part, |s| {
            let mut c = meta::copy_of(s, key)?;
            // Names may repeat, but a number makes the copy easy to find.
            let names: Vec<String> = meta::read(s)?.entries.iter().map(|e| e.name()).collect();
            let n = meta::unique_name(&names, c.tags.get("name").unwrap_or("Untitled"));
            c.tags.set("name", &n);
            Ok(meta::add(s, &[c])?.0)
        });
    }
    /// Offers to update a project from an older Voxshift.
    fn old_notice(&mut self, ui: &mut egui::Ui) {
        if !self.renewable { return; }
        let p = self.pal;
        if notice(ui, &p, "sparkle", p.good, "This project still has the old built-in sounds or voices. What you changed or added stays, and the old files are kept as a backup.", Some("Update them")) { self.renew(); }
        ui.add_space(8.0);
    }
    /// Swaps old built-in things for the current ones.
    fn renew(&mut self) {
        if self.studio.dirty() { return self.fail("Save or undo your changes in Studio first."); }
        self.flush_panel();
        let Some(p) = self.lib.project.clone() else { return };
        match project::renew_all(&p) {
            Ok(n) => { self.renewable = false; self.toast(format!("Done, {n} new or updated")); let _ = self.eng.prep.send(PrepCmd::Reload); }
            Err(e) => self.fail(e),
        }
    }
    fn show_in_studio(&mut self, part: Part, line: usize) { self.tab = Tab::Studio; self.studio.jump(part, line); }
    fn import_voices(&mut self, files: Vec<PathBuf>) {
        let mut all = vec![];
        for f in files {
            let n = f.file_name().unwrap_or_default().to_string_lossy().into_owned();
            let r = std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| { crate::script::vm::check_syntax(&n, &t)?; meta::read_import(&t, &n) });
            match r { Ok(v) => all.extend(v), Err(e) => return self.fail(format!("{n}: {e}")) }
        }
        let mut names = vec![];
        let n = all.len();
        if self.change(Part::Voices, |s| { let (t, keys) = meta::add(s, &all)?; names = meta::read(&t)?.entries.into_iter().filter(|e| keys.contains(&e.key)).map(|e| e.name()).collect(); Ok(t) }).is_some() {
            self.toast(if n == 1 { format!("Added {}", names[0]) } else { format!("Added {n} voices: {}", names.join(", ")) });
        }
    }

    /// Picks up everything the other threads have reported.
    fn sync(&mut self, ctx: &egui::Context) {
        let s = self.eng.shared.clone();
        let mut fresh = false;
        {
            let l = s.library.lock();
            // Older than what was just saved here: wait for the next one.
            let soon = |at: &Instant| at.elapsed() < Duration::from_secs(3);
            let old = self.wrote.iter().zip(&l.text).any(|(w, t)| w.as_ref().is_some_and(|w| w.0 != *t && soon(&w.1)))
                || self.wrote_groups.as_ref().is_some_and(|w| soon(&w.1) && l.project.as_ref().is_some_and(|p| p.file.groups != w.0));
            if l.version != self.lib.version && old { ctx.request_repaint_after(Duration::from_millis(100)); }
            else if l.version != self.lib.version {
                self.wrote = Default::default();
                self.wrote_groups = None;
                self.lib = Arc::new(l.clone());
                drop(l);
                let v = &self.lib.voices;
                if self.lib.error.is_none() { self.cfg.selected.retain(|k| v.iter().any(|e| e.key == *k)); }
                self.studio.refresh(&self.lib);
                self.actions.clear();
                self.pics.refresh();
                if self.checked != self.lib.dir && self.lib.project.is_some() {
                    self.checked = self.lib.dir.clone();
                    self.renewable = project::can_renew(&self.lib.text);
                }
                fresh = true;
            }
        }
        self.io = s.io.lock().clone();
        self.playing = s.playing.lock().clone();
        for t in s.toasts.lock().drain(..).collect::<Vec<_>>() { self.fail(t); }
        self.read_meters();
        self.pics.poll(ctx);
        self.tend_speech();
        if fresh { self.merge_panel(); }
        self.tend_panel(ctx);
        self.tend_beats(ctx);

        while let Ok(p) = self.rx.try_recv() {
            match p {
                Picked::OpenProject(d) => self.open_project(d),
                Picked::NewProject(d) => self.new_project(d),
                Picked::Voices(f) => self.import_voices(f),
                Picked::Sounds(f) => self.start_import(f),
                Picked::Wave(f, w, s) => self.got_wave(f, w, s),
                Picked::Picture(k, f) => self.set_picture(&k, f),
                Picked::PiperFiles(l) => self.voices_added(l),
                Picked::Found(t, r) => self.found(t, r),
                Picked::Heard(i, r) => self.heard(i, r),
                Picked::Added(i, r) => self.catalog_added(i, r),
                Picked::Tried(n, b) => self.tried(n, b),
                Picked::Saved(i, r) => self.saved(i, r),
                Picked::Kept(i, r) => self.kept(i, r),
                Picked::Take(r) => self.took(r),
                Picked::Update(r, hand) => self.update_answer(r, hand),
                Picked::Updated(r) => self.update_ready(ctx, r),
                Picked::BeatWave(f, r) => self.got_beat_wave(f, r),
                Picked::Second(d) => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    if let Some(d) = d { self.open_project(d); }
                }
            }
        }
        // Files dropped on the window.
        let drop: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        if !drop.is_empty() {
            if drop.len() == 1 && (drop[0].is_dir() || drop[0].ends_with(project::FILE)) { self.open_project(drop[0].clone()); }
            else if self.lib.project.is_none() { self.fail("Open a project first, then drop files here."); }
            else if drop.iter().any(|f| crate::media::is_audio(f)) || self.importer.is_some() { self.tab = Tab::Sounds; self.start_import(drop); }
            else if drop.iter().all(|f| f.extension().is_some_and(|e| e == "luau" || e == "lua")) { self.tab = Tab::Voices; self.import_voices(drop); }
            else { self.fail("Drop audio files, .luau files or a project folder."); }
        }
        self.hotkeys(ctx);
    }

    fn hotkeys(&mut self, ctx: &egui::Context) {
        if self.actions.is_empty() || self.save_at.is_some() {
            let c = &self.cfg;
            let mut a: Vec<(String, Action)> = vec![(c.hk_mute.clone(), Action::Mute), (c.hk_voices.clone(), Action::Voices), (c.hk_hear.clone(), Action::Hear), (c.hk_stop.clone(), Action::Stop)];
            a.extend(self.lib.voices.iter().filter_map(|e| e.tags.get("hotkey").map(|h| (h.into(), Action::Voice(e.key.clone())))));
            a.extend(self.lib.sounds.iter().filter_map(|e| e.tags.get("hotkey").map(|h| (h.into(), Action::Sound(e.key.clone())))));
            self.keys.set(a.iter().enumerate().filter(|_| c.hotkeys_on).map(|(i, x)| (x.0.clone(), i)));
            self.actions = a.into_iter().map(|x| x.1).collect();
        }
        self.keys.paused.store(ctx.wants_keyboard_input() && ctx.input(|i| i.focused) || self.recording.is_some(), Relaxed);
        while let Ok((i, down)) = self.keys.pressed.try_recv() {
            let what = self.actions.get(i).cloned();
            if !down {
                // Sounds that only play while their key is held.
                if let Some(Action::Sound(k)) = what { if self.lib.sounds.iter().any(|e| e.key == k && crate::sound_opts::SoundOpts::read(&e.tags).hold) { self.eng.stop(crate::engine::Kind::Sound, &k); self.let_go.push((k, Instant::now())); } }
                continue;
            }
            match what {
                Some(Action::Mute) => self.cfg.mic_on = !self.cfg.mic_on,
                Some(Action::Voices) => self.cfg.voices_on = !self.cfg.voices_on,
                Some(Action::Hear) => self.cfg.hear_myself = !self.cfg.hear_myself,
                Some(Action::Stop) => { let _ = self.eng.rt.send(RtCmd::StopAll); }
                Some(Action::Voice(k)) => self.pick_voice(&k, false),
                Some(Action::Sound(k)) => { self.let_go.retain(|x| x.0 != k); self.eng.trigger(&k, self.cfg.replay, false); }
                None => {}
            }
        }
        self.let_go.retain(|x| x.1.elapsed() < Duration::from_secs(2));
        for (k, _) in &self.let_go { if self.playing.iter().any(|n| n.kind == crate::engine::Kind::Sound && n.key == *k) { self.eng.stop(crate::engine::Kind::Sound, k); } }
        let Some(what) = self.recording.clone() else { return };
        ctx.request_repaint_after(Duration::from_millis(16));
        let held = if cfg!(windows) { hotkeys::held() } else { ctx.input(|i| i.events.iter().find_map(|e| match e { egui::Event::Key { key, pressed: true, modifiers, .. } if *key != egui::Key::Escape => Some(format!("{}{}{}{}", if modifiers.ctrl { "Ctrl+" } else { "" }, if modifiers.alt { "Alt+" } else { "" }, if modifiers.shift { "Shift+" } else { "" }, key.name())), _ => None })) };
        // Wait until everything is released once, so the key that opened this isn't recorded.
        if held.is_none() { self.armed = true; }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) { self.recording = None; return; }
        if let (true, Some(h)) = (self.armed, held) {
            if hotkeys::Combo::parse(&h).is_some() { self.recording = None; self.set_hotkey(&what, &h); }
        }
    }
    fn record(&mut self, w: HotkeyFor) { self.recording = Some(w); self.armed = false; }
    fn set_hotkey(&mut self, w: &HotkeyFor, h: &str) {
        self.actions.clear();
        match w {
            HotkeyFor::Mute => self.cfg.hk_mute = h.into(),
            HotkeyFor::Voices => self.cfg.hk_voices = h.into(),
            HotkeyFor::Hear => self.cfg.hk_hear = h.into(),
            HotkeyFor::Stop => self.cfg.hk_stop = h.into(),
            HotkeyFor::Voice(k) => self.set_tag(Part::Voices, k, "hotkey", h),
            HotkeyFor::Sound(k) => self.set_tag(Part::Sounds, k, "hotkey", h),
        }
    }

    fn sidebar(&mut self, ctx: &egui::Context) {
        let p = self.pal;
        let left = self.cfg.sidebar == Side::Left;
        let panel = if left { egui::SidePanel::left("side") } else { egui::SidePanel::right("side") };
        panel.exact_width(66.0).resizable(false).show_separator_line(false).frame(egui::Frame::new().fill(p.deep)).show(ctx, |ui| {
            let full = ui.max_rect();
            // The logo: a V made of level bars.
            let c = pos2(full.center().x, full.top() + 32.0);
            for (i, (a, b)) in [(-13.0, 1.0), (-7.0, 8.0), (-1.0, 14.0), (-7.0, 8.0), (-13.0, 1.0)].iter().enumerate() {
                let x = c.x + (i as f32 - 2.0) * 7.0;
                ui.painter().line_segment([pos2(x, c.y + a), pos2(x, c.y + b)], Stroke::new(4.0_f32, [p.voice, p.voice, p.sound, p.speech, p.speech][i]));
            }
            let items = [(Tab::Studio, "code", "Studio"), (Tab::Voices, "microphone-stage", "Voice Changer"), (Tab::Sounds, "squares-four", "Soundboard"), (Tab::Beats, "metronome", "Beats"), (Tab::Catalog, "globe-hemisphere-west", "Catalog"), (Tab::Speech, "chat-teardrop-text", "Text to Speech"), (Tab::Guide, "book-open", "Guide"), (Tab::Settings, "gear-six", "Settings")];
            for (i, (tab, ic, name)) in items.into_iter().enumerate() {
                let y = if tab == Tab::Settings { full.bottom() - 34.0 } else { full.top() + 90.0 + i as f32 * 54.0 };
                let r = Rect::from_center_size(pos2(full.center().x, y), vec2(46.0, 46.0));
                let resp = ui.interact(r, ui.id().with(name), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                resp.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, self.tab == tab, name));
                let on = self.tab == tab;
                let h = ctx.animate_bool(resp.id.with("h"), resp.hovered() || resp.has_focus());
                let a = ctx.animate_bool(resp.id.with("a"), on);
                let bg = theme::blend(theme::blend(p.deep, p.raised, h), p.hover, a);
                // Round when idle, squarer when picked.
                ui.painter().rect_filled(r, CornerRadius::same(egui::lerp(23.0..=13.0, a.max(h)) as u8), bg);
                draw_icon(ui, r.center(), ic, 24.0, on, theme::blend(p.muted, p.text, a.max(h)));
                // A marker on the window's edge, like a pulled fader.
                let len = 8.0 * h.max(a) + 22.0 * a;
                if len > 1.0 {
                    let x = if left { full.left() } else { full.right() - 4.0 };
                    ui.painter().rect_filled(Rect::from_min_size(pos2(x, y - len / 2.0), vec2(4.0, len)), CornerRadius::same(2), p.text);
                }
                if resp.clicked() { self.tab = tab; }
                if resp.hovered() || resp.has_focus() { tip(ctx, &p, r, name, left); }
                let warn = tab == Tab::Studio && (self.lib.error.is_some() || self.eng.shared.live_error.lock().is_some());
                if warn { ui.painter().circle(r.right_top() + vec2(-6.0, 6.0), 5.0, p.bad, Stroke::new(2.0_f32, p.deep)); }
            }
        });
    }

    fn toasts(&mut self, ctx: &egui::Context) {
        let p = self.pal;
        let now = Instant::now();
        self.toasts.retain(|t| t.until > now);
        let mut undo = None;
        let mut close = None;
        egui::Area::new("toasts".into()).anchor(Align2::CENTER_BOTTOM, vec2(0.0, -78.0)).order(egui::Order::Foreground).show(ctx, |ui| {
            ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| for (i, t) in self.toasts.iter().enumerate() {
                egui::Frame::new().fill(p.text).corner_radius(9).inner_margin(egui::Margin::symmetric(14, 9)).shadow(ctx.style().visuals.popup_shadow).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let bg = p.bg;
                        ui.label(RichText::new(icon(if t.bad { "warning-circle" } else { "check-circle" })).font(FontId::new(18.0, theme::icons_fill())).color(if t.bad { theme::blend(p.bad, bg, 0.25) } else { theme::blend(p.good, bg, 0.35) }));
                        let g = ui.painter().layout(t.text.clone(), FontId::new(14.5, theme::semi()), bg, 460.0);
                        let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                        ui.painter().galley(r.min, g, bg);
                        if t.undo.is_some() && ui.add(egui::Label::new(RichText::new("Undo").font(FontId::new(14.5, theme::bold())).color(bg).underline()).sense(Sense::click())).on_hover_cursor(CursorIcon::PointingHand).clicked() { undo = Some(i); }
                        if ui.add(egui::Label::new(RichText::new(icon("x")).font(FontId::new(14.0, theme::icons())).color(bg)).sense(Sense::click())).on_hover_cursor(CursorIcon::PointingHand).clicked() { close = Some(i); }
                    });
                });
            });
        });
        if let Some(i) = undo {
            if let Some((part, text)) = self.toasts.remove(i).undo { if self.change(part, |_| Ok(text)).is_some() { self.toast("Restored"); } }
        } else if let Some(i) = close { self.toasts.remove(i); }
        if !self.toasts.is_empty() { ctx.request_repaint_after(Duration::from_millis(250)); }
    }

    fn recording_box(&mut self, ctx: &egui::Context) {
        if self.recording.is_none() { return; }
        let p = self.pal;
        let m = dialog(ctx, "hotkey").show(ctx, |ui| {
            ui.set_width(330.0);
            ui.vertical_centered(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new(icon("keyboard")).font(FontId::new(40.0, theme::icons())).color(p.speech));
                ui.label(RichText::new("Press the keys you want").font(FontId::new(19.0, theme::bold())));
                ui.label(RichText::new("For example Ctrl+1 or F6. Esc cancels.").color(p.muted));
                ui.add_space(8.0);
                if button(ui, &p, "", "Remove hotkey", Look::Quiet).clicked() { if let Some(w) = self.recording.take() { self.set_hotkey(&w, ""); } }
            });
        });
        if m.should_close() { self.recording = None; }
    }

    fn start_edit(&mut self, part: Part, key: &Key) {
        let list = if part == Part::Voices { &self.lib.voices } else { &self.lib.sounds };
        let Some(e) = list.iter().find(|e| e.key == *key) else { return };
        let g = |k: &str| e.tags.get(k).unwrap_or("").to_string();
        self.edit = Some(EditForm { part, key: key.clone(), name: e.name(), old_name: e.name(), description: g("description"), category: g("category"), icon: g("icon") });
    }

    fn edit_box(&mut self, ctx: &egui::Context) {
        let p = self.pal;
        let Some(mut f) = self.edit.take() else { return };
        let (mut save, mut cancel) = (false, false);
        let m = dialog(ctx, "edit").show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label(RichText::new(format!("Edit {}", f.old_name)).font(FontId::new(20.0, theme::bold())));
            ui.add_space(6.0);
            let field = |ui: &mut egui::Ui, l: &str, t: &mut String| {
                ui.label(RichText::new(l).color(p.muted).small());
                ui.add(egui::TextEdit::singleline(t).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 7)))
            };
            field(ui, "Name", &mut f.name);
            field(ui, "Description", &mut f.description);
            if f.part == Part::Voices { field(ui, "Group", &mut f.category); }
            ui.label(RichText::new("Icon").color(p.muted).small());
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(32.0, 32.0), Sense::hover());
                draw_icon(ui, r.center(), &f.icon, 24.0, true, if f.part == Part::Voices { p.voice } else { p.sound });
                ui.add(egui::TextEdit::singleline(&mut f.icon).hint_text("search, for example ghost").desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 7)));
            });
            let q = f.icon.trim().to_lowercase();
            let hits: Vec<&str> = crate::icons_table::ICONS.iter().map(|i| i.0).filter(|n| if has_icon(&q) || q.is_empty() { ["ghost", "robot", "skull", "alien", "fire", "music-notes", "megaphone", "smiley", "heart", "star", "lightning", "bell", "drum", "game-controller"].contains(n) } else { n.contains(q.as_str()) }).take(14).collect();
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 1.0;
                for n in hits {
                    let (r, resp) = ui.allocate_exact_size(vec2(27.0, 30.0), Sense::click());
                    draw_icon(ui, r.center(), n, 20.0, false, if resp.hovered() { p.text } else { p.muted });
                    if resp.on_hover_text(n).on_hover_cursor(CursorIcon::PointingHand).clicked() { f.icon = n.into(); }
                }
            });
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(!f.name.trim().is_empty(), |ui| save = button(ui, &p, "", "Save", Look::Confirm).clicked());
                cancel = button(ui, &p, "", "Cancel", Look::Quiet).clicked();
            });
        });
        if save {
            let k = f.key.clone();
            self.change(f.part, |s| meta::edit_tags(s, &k, |t| {
                t.set("name", &f.name);
                t.set("description", &f.description);
                if f.part == Part::Voices { t.set("category", &f.category); }
                t.set("icon", if has_icon(f.icon.trim()) || sounds::is_path(f.icon.trim()) { f.icon.trim() } else { "" });
            }));
        } else if !cancel && !m.should_close() { self.edit = Some(f); }
    }

    fn drop_hint(&self, ctx: &egui::Context) {
        if ctx.input(|i| i.raw.hovered_files.is_empty()) { return; }
        let p = self.pal;
        let r = ctx.screen_rect();
        let l = ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, "drop".into()));
        l.rect_filled(r, 0.0, p.deep.gamma_multiply(0.92));
        l.rect_stroke(r.shrink(18.0), 14.0, Stroke::new(3.0_f32, p.sound), StrokeKind::Inside);
        l.text(r.center(), Align2::CENTER_CENTER, "Drop sounds, voices or a project folder", FontId::new(26.0, theme::bold()), p.text);
    }
}

/// The name next to a hovered sidebar button, with a small pointer.
fn tip(ctx: &egui::Context, p: &Palette, r: Rect, name: &str, left: bool) {
    let l = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, "side-tip".into()));
    let g = l.layout_no_wrap(name.into(), FontId::new(15.5, theme::semi()), p.bg);
    let w = g.size().x + 26.0;
    let x = if left { r.right() + 18.0 } else { r.left() - 18.0 - w };
    let b = Rect::from_min_size(pos2(x, r.center().y - 18.0), vec2(w, 36.0));
    let (tipx, base) = if left { (b.left() - 6.0, b.left() + 1.0) } else { (b.right() + 6.0, b.right() - 1.0) };
    l.add(Shape::convex_polygon(vec![pos2(tipx, b.center().y), pos2(base, b.center().y - 6.0), pos2(base, b.center().y + 6.0)], p.text, Stroke::NONE));
    l.rect_filled(b, CornerRadius::same(7), p.text);
    l.galley(pos2(b.left() + 13.0, b.center().y - g.size().y / 2.0), g, Color32::BLACK);
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        self.sync(ctx);
        if (ctx.zoom_factor() - self.cfg.scale).abs() > 0.001 && !ctx.input(|i| i.pointer.any_down()) { ctx.set_zoom_factor(self.cfg.scale); }
        let p = self.pal;
        self.sidebar(ctx);
        egui::TopBottomPanel::bottom("strip").exact_height(64.0).show_separator_line(false).frame(egui::Frame::new().fill(p.deep)).show(ctx, |ui| self.strip(ui));
        egui::CentralPanel::default().frame(egui::Frame::new().fill(p.bg).inner_margin(egui::Margin { left: 22, right: 22, top: 16, bottom: 0 })).show(ctx, |ui| {
            if self.lib.project.is_none() && !matches!(self.tab, Tab::Settings | Tab::Guide) { return self.welcome(ui); }
            match self.tab {
                Tab::Studio => self.studio_tab(ui),
                Tab::Voices => self.voices_tab(ui),
                Tab::Sounds => self.sounds_tab(ui),
                Tab::Beats => self.beats_tab(ui),
                Tab::Catalog => self.catalog_tab(ui),
                Tab::Guide => self.guide_tab(ui),
                Tab::Speech => self.speech_tab(ui),
                Tab::Settings => self.settings_tab(ui),
            }
        });
        self.import_box(ctx);
        self.edit_box(ctx);
        self.icons_box(ctx);
        self.groups_box(ctx);
        self.beat_box(ctx);
        self.take_box(ctx);
        self.update_box(ctx);
        self.cable_box(ctx);
        self.leave_box(ctx);
        self.recording_box(ctx);
        self.toasts(ctx);
        self.drop_hint(ctx);

        // Send changed settings to the audio threads at once, save them a moment later.
        let now = serde_json::to_string(&self.cfg).unwrap_or_default();
        if now != serde_json::to_string(&self.sent).unwrap_or_default() {
            self.eng.apply(&self.sent, &self.cfg);
            if self.sent.theme != self.cfg.theme || self.sent.reduce_motion != self.cfg.reduce_motion || self.sent.stop_button != self.cfg.stop_button || self.sent.confirm_button != self.cfg.confirm_button {
                self.pal = theme::with_buttons(&self.cfg);
                theme::apply(ctx, &self.pal, !self.cfg.reduce_motion);
            }
            self.sent = self.cfg.clone();
            self.save_at = Some(Instant::now() + Duration::from_millis(400));
        }
        if !self.gone && self.save_at.is_some_and(|t| t < Instant::now()) { self.cfg.save(); self.save_at = None; self.actions.clear(); }

        // Keep meters moving, but rest when nobody is looking.
        let min = ctx.input(|i| i.viewport().minimized == Some(true));
        ctx.request_repaint_after(Duration::from_millis(if min { 400 } else if ctx.input(|i| i.focused) { 33 } else { 80 }));
        self.take_shot(ctx);
    }
    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        #[cfg(target_os = "linux")]
        crate::engine::linux_mic::close();
        // Nothing is written any more, or the uninstaller would leave a file behind.
        if self.gone { return; }
        self.flush_panel();
        self.flush_beats();
        self.cfg.save(); }
}

impl App {
    /// Saves a picture of the window and quits. Used to check the design.
    fn take_shot(&mut self, ctx: &egui::Context) {
        if self.shot.is_none() { self.shot = std::env::var_os("VOXSHIFT_SHOT").map(|p| (p.into(), 0)); }
        let Some((path, n)) = &mut self.shot else { return };
        *n += 1;
        ctx.request_repaint();
        if *n == 60 { ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default())); }
        let img = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
        if let Some(i) = img {
            let _ = image::save_buffer(&*path, i.as_raw(), i.width() as u32, i.height() as u32, image::ColorType::Rgba8);
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

pub fn run(open: Option<PathBuf>) -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../assets/icon.png")).expect("icon");
    let o = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title("Voxshift").with_app_id("Voxshift").with_inner_size([1180.0, 780.0]).with_min_inner_size([820.0, 560.0]).with_icon(icon).with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native("Voxshift", o, Box::new(move |cc| Ok(Box::new(App::new(cc, open)))))
}
