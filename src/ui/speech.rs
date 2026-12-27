//! Text to Speech: type something and say it. Also the Piper voice library.

use super::slide::slide;
use super::theme::{self, blend};
use super::voices::menu_item;
use super::widgets::*;
use super::{App, Picked};
use crate::engine::rt::RtCmd;
use crate::engine::speech::{How, Said};
use crate::engine::Kind;
use crate::piper_store::{self, Local, Remote};
use crate::sapi::Info;
use crate::speech_fx::SLIDERS;
use crate::tts::settings::{self, Ctl, Setting};
use crate::sapi_store;
use crate::script::meta::{self, Key};
use crate::script::project::Part;
use crate::tts::Speaker;
use egui::{pos2, vec2, Align2, CornerRadius, CursorIcon, FontId, Rect, RichText, Sense, Ui, Vec2};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::Arc;

#[derive(Default)]
pub struct Speech {
    text: String,
    /// Messages whose file is being saved.
    working: std::collections::HashSet<u64>,
    /// The engine settings of the voice in use, and which voice that is.
    settings: Vec<Setting>,
    settings_for: String,
    /// Voices from this PC are being checked and copied.
    copying: bool,
    basic: Vec<Speaker>,
    local: Vec<Local>,
    /// The Microsoft SAPI4 voices, if they are on this PC.
    sapi: Vec<Info>,
    seen: Option<u64>,
    library: bool,
    online: bool,
    search: String,
    language: String,
    quality: String,
}

pub fn ask_where(title: &str, name: &str) -> Option<std::path::PathBuf> {
    // Tests can't click in the file window of the system.
    #[cfg(debug_assertions)]
    if let Some(to) = std::env::var_os("VOXSHIFT_SAVE") { return Some(to.into()); }
    super::ask::Ask::new().set_title(title).set_file_name(name).add_filter("MP3", &["mp3"]).save_file()
}

/// Leaves out a language's own name if this PC has no letters for it.
fn readable(ui: &Ui, l: &str) -> String {
    match l.split_once(" (") { Some((a, b)) if !ui.fonts(|f| f.has_glyphs(&FontId::proportional(13.0), b)) => a.into(), _ => l.into() }
}
/// Piper voices, and the zip file with the SAPI4 voices.
fn add_voices(files: &[std::path::PathBuf]) -> Vec<(String, Result<String, String>)> {
    let (zip, piper): (Vec<_>, Vec<_>) = files.iter().cloned().partition(|f| f.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip")));
    let mut l = piper_store::add_many(&piper);
    l.extend(zip.iter().map(|z| (z.file_name().unwrap_or_default().to_string_lossy().into_owned(), sapi_store::add_zip(z).map(|_| sapi_store::JOB.to_string()))));
    l
}
fn mb(b: u64) -> String { format!("{:.0} MB", b as f64 / 1e6) }

impl Speech { pub fn forget(&mut self) { self.seen = None; self.settings_for.clear(); } }

impl App {
    fn say(&mut self, t: &str, how: How) {
        let t = t.trim().to_string();
        if !t.is_empty() { self.eng.speak(&t, &self.cfg, how); }
    }
    fn waker(&self, ctx: &egui::Context) -> Arc<dyn Fn() + Send + Sync> { let c = ctx.clone(); Arc::new(move || c.request_repaint()) }

    /// Keeps the list of voices on this PC up to date.
    pub fn tend_speech(&mut self) {
        let v = self.piper.changed.load(Relaxed);
        if self.speech.seen != Some(v) {
            self.speech.seen = Some(v);
            self.speech.local = piper_store::installed();
            self.speech.sapi = sapi_store::installed();
            self.speech.settings_for.clear();
            if self.speech.basic.is_empty() { self.speech.basic = crate::tts::speakers(); }
        }
        let news = std::mem::take(&mut *self.piper.news.lock());
        for (t, bad) in news { if bad { self.fail(t) } else { self.toast(t) } }
    }
    fn speaker_name(&self) -> (String, String) {
        if let Some(id) = self.cfg.speaker.strip_prefix("piper:") {
            let (n, q) = piper_store::nice(id);
            let l = self.speech.local.iter().find(|l| l.id == id);
            return (n, l.map_or("Not on this PC any more".into(), |l| format!("Piper, {}{}", l.cfg.language(), if q.is_empty() { String::new() } else { format!(", {q}") })));
        }
        if let Some(n) = self.cfg.speaker.strip_prefix("sapi:") { return (n.into(), if self.speech.sapi.iter().any(|v| v.name == n) { "Microsoft SAPI4, English" } else { "Not on this PC any more" }.into()); }
        self.speech.basic.iter().find(|s| s.id == self.cfg.speaker).map_or(("Vox Mid".into(), "Built in, English".into()), |s| (s.name.clone(), s.language.clone()))
    }

    pub fn speech_tab(&mut self, ui: &mut Ui) {
        if self.speech.library { return self.voice_library(ui); }
        let p = self.pal;
        header(ui, "Text to Speech", |_| {});
        self.old_notice(ui);
        let busy = self.eng.shared.speaking.load(Relaxed);
        let talking = self.playing.iter().any(|n| n.kind == Kind::Speech);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.set_width(ui.available_width() - 10.0);
            let (mut go, mut listen) = (false, false);
            egui::Frame::new().fill(p.panel).corner_radius(12).inner_margin(14).show(ui, |ui| {
                let r = ui.add(egui::TextEdit::multiline(&mut self.speech.text).hint_text(RichText::new("What do you want to say?").color(p.faint)).desired_rows(3).desired_width(f32::INFINITY).font(FontId::proportional(20.0)).frame(false).return_key(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, egui::Key::Enter)));
                if r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift) { go = true; }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    // The current voice. Opens the library.
                    let (name, about) = self.speaker_name();
                    let (rect, r) = ui.allocate_exact_size(vec2(250.0, 46.0), Sense::click());
                    ui.painter().rect_filled(rect, CornerRadius::same(9), if r.hovered() { p.hover } else { p.raised });
                    draw_icon(ui, pos2(rect.left() + 24.0, rect.center().y), "user-sound", 24.0, true, p.speech);
                    ui.painter().galley(pos2(rect.left() + 46.0, rect.top() + 5.0), fit(ui, &name, FontId::new(15.0, theme::semi()), p.text, 170.0), p.text);
                    ui.painter().galley(pos2(rect.left() + 46.0, rect.top() + 24.0), fit(ui, &about, FontId::proportional(12.5), p.muted, 170.0), p.muted);
                    draw_icon(ui, pos2(rect.right() - 18.0, rect.center().y), "caret-right", 16.0, false, p.muted);
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Choose a voice"));
                    if r.on_hover_text("Choose a voice, or get new ones").on_hover_cursor(CursorIcon::PointingHand).clicked() { self.speech.library = true; }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_enabled_ui(!busy && !self.speech.text.trim().is_empty(), |ui| if button(ui, &p, "paper-plane-right", "Say it", Look::Confirm).on_hover_text("Enter").clicked() { go = true; });
                        if talking { if button(ui, &p, "stop", "Stop", Look::Stop).clicked() { for k in self.playing.iter().filter(|n| n.kind == Kind::Speech).map(|n| n.key.clone()) { let _ = self.eng.rt.send(RtCmd::Stop(Some((Kind::Speech, k)))); } } }
                        else { ui.add_enabled_ui(!busy, |ui| if button(ui, &p, "headphones", "Listen", Look::Plain).on_hover_text("Hear it first. Nobody else hears this").clicked() { listen = true; }); }
                        if busy { ui.spinner(); }
                    });
                });
                self.engine_settings(ui);
            });
            if go && !busy {
                let t = self.speech.text.clone();
                self.say(&t, How::Say);
                if self.cfg.clear_after_speaking { self.speech.text.clear(); }
            }
            if listen {
                let t = if self.speech.text.trim().is_empty() { "Hello! This is how I sound right now.".to_string() } else { self.speech.text.clone() };
                self.say(&t, How::Listen);
            }

            if self.speech.local.is_empty() {
                ui.add_space(8.0);
                if notice(ui, &p, "user-sound", p.speech, "Want a voice that sounds like a real person? Piper voices are free and run on your PC.", Some("Get voices")) { self.speech.library = true; self.speech.online = true; let w = self.waker(ui.ctx()); self.piper.browse(false, w); }
            }
            ui.add_space(12.0);
            self.sound_sliders(ui);

            ui.add_space(14.0);
            ui.label(RichText::new("Voices on top").font(FontId::new(17.0, theme::semi())));
            ui.label(RichText::new("Anything from the Voice Changer also works on speech.").color(p.muted));
            let mut kind = if self.cfg.mix_on_speech { 1 } else if !self.cfg.speech_voices.is_empty() || self.speech_choose { 2 } else { 0 };
            if segments(ui, &p, &mut kind, &[(0, "None"), (1, "My mix"), (2, "Choose")]) {
                self.cfg.mix_on_speech = kind == 1;
                self.speech_choose = kind == 2;
                if kind == 0 { self.cfg.speech_voices.clear(); }
            }
            if kind == 1 { ui.label(RichText::new("Uses whatever is switched on in the Voice Changer.").small().color(p.muted)); }
            if kind == 2 { let mut l = self.cfg.speech_voices.clone(); self.voice_picker(ui, &mut l, "speech-voices", 330.0); self.cfg.speech_voices = l; }

            self.said_list(ui, busy);
            ui.add_space(14.0);
        });
    }

    /// Every setting of the speech engine itself, for the voice in use.
    fn engine_settings(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let id = self.cfg.speaker.clone();
        if self.speech.settings_for != id { self.speech.settings = settings::of(&id); self.speech.settings_for = id.clone(); }
        if self.speech.settings.is_empty() { return; }
        let list = self.speech.settings.clone();
        let mut v = self.cfg.engine_values.get(&id).cloned().unwrap_or_default();
        let old = v.clone();
        ui.add_space(8.0);
        let (gap, w) = (22.0, ui.available_width());
        let cols = ((w + gap) / (330.0 + gap)).floor().clamp(1.0, 4.0);
        let cw = (w - gap * (cols - 1.0)) / cols;
        for row in list.chunks(cols as usize) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for s in row {
                    let (rect, r) = ui.allocate_exact_size(vec2(cw, 32.0), Sense::hover());
                    let mut x = settings::get(&v, s.id, s.home);
                    let on = (x - s.home).abs() > 1e-3;
                    ui.painter().galley(pos2(rect.left(), rect.center().y - 9.0), fit(ui, s.name, FontId::proportional(14.5), if on { p.text } else { p.muted }, 112.0), p.text);
                    let at = Rect::from_min_max(pos2(rect.left() + 118.0, rect.top()), rect.max);
                    ui.allocate_new_ui(egui::UiBuilder::new().id_salt(("engine", s.id)).max_rect(at).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| match &s.ctl {
                        Ctl::Slide { min, max, step, unit } => { slide(&p, *min, *max).step(*step).dec(s.decimals()).unit(unit).home(s.home).width(at.width()).color(p.speech).name(s.name).show(ui, &p, &mut x); }
                        Ctl::Switch => { let mut b = x > 0.5; toggle(ui, &p, &mut b, p.speech); x = b as u8 as f32; }
                        Ctl::Pick(l) => {
                            let now = l.iter().find(|i| i.0 == x as i32).map_or("", |i| i.1.as_str());
                            egui::ComboBox::from_id_salt(("pick", s.id)).width(at.width() - 8.0).height(300.0).selected_text(now).show_ui(ui, |ui| for (i, n) in l { if ui.selectable_label(*i == x as i32, n).clicked() { x = *i as f32; } });
                        }
                    });
                    ui.advance_cursor_after_rect(rect);
                    r.on_hover_text(s.help);
                    if (x - s.home).abs() < 1e-3 { v.remove(s.id); } else { v.insert(s.id.into(), x); }
                }
            });
        }
        if v != old { if v.is_empty() { self.cfg.engine_values.remove(&id); } else { self.cfg.engine_values.insert(id, v); } }
    }

    /// The sliders that Voxshift puts on every voice.
    fn sound_sliders(&mut self, ui: &mut Ui) {
        let p = self.pal;
        ui.label(RichText::new("How it sounds").font(FontId::new(17.0, theme::semi())));
        ui.label(RichText::new("Added by Voxshift, on top of any voice. Double-click a slider to put it back.").color(p.muted));
        let w = ui.available_width();
        let cols = if w > 1040.0 { 3 } else if w > 700.0 { 2 } else { 1 };
        let cw = (w - 8.0 * (cols - 1) as f32) / cols as f32;
        let mut groups: Vec<&str> = vec![];
        for s in SLIDERS { if !groups.contains(&s.group) { groups.push(s.group); } }
        for g in groups {
            ui.add_space(6.0);
            ui.label(RichText::new(g).font(FontId::new(14.0, theme::semi())).color(p.muted));
            let list: Vec<_> = SLIDERS.iter().filter(|s| s.group == g).collect();
            for row in list.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    for s in row {
                        let mut v = self.cfg.speech_values.get(s.id).copied().unwrap_or(s.home).clamp(s.min, s.max);
                        let on = s.changed(v);
                        let (rect, r) = ui.allocate_exact_size(vec2(cw, 42.0), Sense::hover());
                        ui.painter().rect_filled(rect, CornerRadius::same(10), blend(p.panel, p.speech, if on { 0.16 } else { 0.0 }));
                        draw_icon(ui, pos2(rect.left() + 21.0, rect.center().y), s.icon, 19.0, on, p.speech);
                        let nw = (cw * 0.3).clamp(84.0, 128.0);
                        let g = fit(ui, s.name, FontId::new(14.5, theme::semi()), p.text, nw);
                        ui.painter().galley(pos2(rect.left() + 39.0, rect.center().y - g.size().y / 2.0), g, p.text);
                        let at = Rect::from_min_max(pos2(rect.left() + 45.0 + nw, rect.top() + 6.0), pos2(rect.right() - 10.0, rect.bottom() - 6.0));
                        let changed = ui.allocate_new_ui(egui::UiBuilder::new().id_salt(("fx", s.id)).max_rect(at).layout(if s.switch() { egui::Layout::right_to_left(egui::Align::Center) } else { egui::Layout::left_to_right(egui::Align::Center) }), |ui| {
                            if s.switch() { let mut b = v > 0.5; let c = toggle(ui, &p, &mut b, p.speech).changed(); v = b as u8 as f32; c }
                            else { slide(&p, s.min, s.max).step(s.step).dec(s.decimals()).unit(s.unit).home(s.home).width(at.width()).color(p.speech).name(s.name).show(ui, &p, &mut v).changed() }
                        }).inner;
                        ui.advance_cursor_after_rect(rect);
                        r.on_hover_text(s.help);
                        if changed { if s.changed(v) { self.cfg.speech_values.insert(s.id.into(), v); } else { self.cfg.speech_values.remove(s.id); } }
                    }
                });
            }
        }
    }

    /// Everything said so far, with its file.
    fn said_list(&mut self, ui: &mut Ui, busy: bool) {
        let p = self.pal;
        self.eng.shared.tidy_said();
        let list: Vec<Said> = self.eng.shared.said.lock().clone();
        if list.is_empty() { return; }
        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Said before").font(FontId::new(17.0, theme::semi())));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if button(ui, &p, "trash", "Clear list", Look::Quiet).clicked() { self.eng.shared.said.lock().clear(); });
        });
        ui.spacing_mut().item_spacing.y = 6.0;
        for s in &list {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 54.0), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(10), p.panel);
            let work = self.speech.working.contains(&s.id);
            let btns = ui.allocate_new_ui(egui::UiBuilder::new().id_salt(("said", s.id)).max_rect(rect.shrink2(vec2(10.0, 11.0))).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                if s.making || work { ui.add_space(6.0); ui.spinner(); } else {
                    if button(ui, &p, "plus", "Add to Soundboard", Look::Plain).clicked() { self.keep_said(ui.ctx(), s); }
                    if button(ui, &p, "download-simple", "Download", Look::Plain).on_hover_text("Save it as an MP3 file").clicked() { self.save_said(ui.ctx(), s); }
                }
                ui.min_rect().left()
            }).inner;
            ui.advance_cursor_after_rect(rect);
            let b = Rect::from_center_size(pos2(rect.left() + 26.0, rect.center().y), Vec2::splat(34.0));
            let r = ui.interact(b, ui.id().with(("again", s.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            let on = self.playing.iter().any(|n| n.kind == Kind::Speech && n.key == Key::Num(s.id as i64));
            ui.painter().circle_filled(b.center(), 16.0, if on { p.stop_color() } else if r.hovered() { p.hover } else { p.raised });
            draw_icon(ui, b.center(), if on { "stop" } else { "play" }, 16.0, true, if on { p.on(p.stop_color()) } else { p.speech });
            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, if on { "Stop" } else { "Say it again" }));
            if r.on_hover_text(if on { "Stop" } else { "Say it again, the way it was" }).clicked() { if on { self.eng.stop(Kind::Speech, &Key::Num(s.id as i64)); } else if !busy { self.eng.say_again(s.id); } }
            let w = (btns - rect.left() - 62.0).max(60.0);
            ui.painter().galley(pos2(rect.left() + 52.0, rect.top() + 8.0), fit(ui, &s.recipe.text.replace('\n', " "), FontId::new(15.0, theme::semi()), p.text, w), p.text);
            let who = match s.recipe.speaker.strip_prefix("piper:") { Some(i) => piper_store::nice(i).0, None if s.recipe.speaker.starts_with("sapi:") => s.recipe.speaker[5..].into(), None => self.speech.basic.iter().find(|b| b.id == s.recipe.speaker).map_or("Voice".into(), |b| b.name.clone()) };
            let how = if s.recipe.about.is_empty() { who } else { format!("{who}, {}", s.recipe.about) };
            let file = match s.left() { _ if s.making => "making the file".to_string(), Some(t) => format!("file kept for {}:{:02}", t / 60, t % 60), None => "file is made again from these settings".into() };
            ui.painter().galley(pos2(rect.left() + 52.0, rect.top() + 29.0), fit(ui, &format!("{how}  ({file})"), FontId::proportional(12.5), p.muted, w), p.muted);
        }
    }
    fn save_said(&mut self, ctx: &egui::Context, s: &Said) {
        let (shared, id, text) = (self.eng.shared.clone(), s.id, s.recipe.text.clone());
        self.speech.working.insert(id);
        self.pick(ctx, move || {
            let name = format!("{}.mp3", crate::import::safe(&text));
            let to = ask_where("Save this message", &name);
            let Some(mut to) = to else { return Some(Picked::Saved(id, Ok(String::new()))) };
            if to.extension().is_none() { to.set_extension("mp3"); }
            let r = shared.said_mp3(id).and_then(|b| std::fs::write(&to, b.as_slice()).map_err(|e| format!("Can't save the file: {e}")));
            Some(Picked::Saved(id, r.map(|_| format!("Saved {}", to.file_name().unwrap_or_default().to_string_lossy()))))
        });
    }
    fn keep_said(&mut self, ctx: &egui::Context, s: &Said) {
        let Some(pr) = self.lib.project.clone() else { return };
        let (shared, id, text) = (self.eng.shared.clone(), s.id, s.recipe.text.clone());
        self.speech.working.insert(id);
        self.pick(ctx, move || Some(Picked::Kept(id, shared.said_mp3(id).and_then(|b| crate::import::from_speech(&pr, &text, &b)))));
    }
    pub fn saved(&mut self, id: u64, r: Result<String, String>) {
        self.speech.working.remove(&id);
        match r { Ok(t) if t.is_empty() => {} Ok(t) => self.toast(t), Err(e) => self.fail(e) }
    }
    pub fn kept(&mut self, id: u64, r: Result<meta::NewEntry, String>) {
        self.speech.working.remove(&id);
        match r {
            Ok(mut e) => { let g = self.put_in_group(std::slice::from_mut(&mut e)); let n = e.tags.get("name").unwrap_or("speech").to_string(); if self.change(Part::Sounds, |s| meta::add(s, &[e]).map(|r| r.0)).is_some() { self.toast(format!("Added \"{n}\" to {g} on your soundboard")); } }
            Err(e) => self.fail(e),
        }
    }

    /// Offers the SAPI4 voices, or shows how far the download is.
    fn sapi_offer(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let w = ui.available_width() - 10.0;
        let (rect, _) = self.row(ui, "Sam, Mike, Mary and 16 more", &format!("The old Windows voices from Microsoft SAPI4. English, {}", mb(sapi_store::BYTES)), false, w);
        let job = self.piper.jobs.lock().get(sapi_store::JOB).cloned();
        let at = Rect::from_min_max(pos2(rect.right() - 250.0, rect.top() + 13.0), pos2(rect.right() - 12.0, rect.bottom() - 13.0));
        ui.allocate_new_ui(egui::UiBuilder::new().id_salt("sapi-offer").max_rect(at).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| match job {
            Some(j) => {
                if button(ui, &p, "stop", "", Look::Stop).on_hover_text("Stop the download").clicked() { j.stop.store(true, Relaxed); }
                let t = (j.done.load(Relaxed) as f32 / j.total as f32).min(1.0);
                ui.add(egui::ProgressBar::new(t).desired_width(150.0).fill(blend(p.bg, p.speech, 0.5)).text(RichText::new(if t < 1.0 { format!("{:.0}%", t * 100.0) } else { "Checking".into() }).color(p.text)));
            }
            None => if button(ui, &p, "download-simple", "Download", Look::Plain).on_hover_text(format!("From {}", sapi_store::SITE)).clicked() { let w = self.waker(ui.ctx()); sapi_store::download(&self.piper, w); }
        });
        ui.advance_cursor_after_rect(rect);
    }

    pub fn voices_added(&mut self, l: Vec<(String, Result<String, String>)>) {
        self.speech.copying = false;
        if l.is_empty() { return; }
        let old: Vec<bool> = l.iter().map(|x| x.1.as_deref() == Ok(sapi_store::JOB)).collect();
        if old.contains(&true) { self.speech.forget(); self.speech.online = false; self.toast("The SAPI4 voices are ready to use"); }
        let l: Vec<_> = l.into_iter().zip(old).filter(|x| !x.1).map(|x| x.0).collect();
        if l.is_empty() { return; }
        let good: Vec<&String> = l.iter().filter_map(|x| x.1.as_ref().ok()).collect();
        let bad: Vec<String> = l.iter().filter_map(|x| x.1.as_ref().err().map(|e| format!("{}: {e}", x.0))).collect();
        if !good.is_empty() {
            self.speech.forget();
            // Show them where they are now.
            self.speech.online = false;
            self.speech.search.clear();
            if let [one] = good[..] { self.cfg.speaker = format!("piper:{one}"); }
            self.toast(if good.len() == 1 { format!("{} is now in Voxshift's Piper voices", piper_store::nice(good[0]).0) } else { format!("{} voices are now in Voxshift's Piper voices", good.len()) });
        }
        if !bad.is_empty() { self.fail(format!("Not added. {}", bad.join(" "))); }
    }

    /// All voices: built in, on this PC, and the ones that can be downloaded.
    fn voice_library(&mut self, ui: &mut Ui) {
        let p = self.pal;
        header(ui, "Speech voices", |ui| {
            if button(ui, &p, "check", "Done", Look::Confirm).clicked() { self.speech.library = false; }
            if self.speech.copying { ui.spinner(); }
            else if button(ui, &p, "file-plus", "Add from this PC", Look::Plain).on_hover_text("Choose one or more Piper .onnx files. They are copied into Voxshift's Piper voices. Each needs its .onnx.json file in the same folder. The zip file with the SAPI4 voices works too").clicked() {
                self.speech.copying = true;
                self.pick(ui.ctx(), || {
                    #[cfg(debug_assertions)]
                    if let Some(l) = std::env::var_os("VOXSHIFT_VOICES") { return Some(Picked::PiperFiles(add_voices(&std::env::split_paths(&l).collect::<Vec<_>>()))); }
                    let files = super::ask::Ask::new().set_title("Choose one or more voices").add_filter("Voices", &["onnx", "zip"]).pick_files().unwrap_or_default();
                    Some(Picked::PiperFiles(add_voices(&files)))
                });
            }
        });
        ui.horizontal(|ui| {
            if segments(ui, &p, &mut self.speech.online, &[(false, "On this PC"), (true, "Get more voices")]) && self.speech.online && self.piper.list.lock().is_none() { let w = self.waker(ui.ctx()); self.piper.browse(false, w); }
            search(ui, &p, &mut self.speech.search, "Search voices", 220.0);
            if self.speech.online {
                let list = self.piper.list.lock().clone();
                if let Some(Ok(l)) = list {
                    let mut langs: Vec<&str> = l.iter().map(|r| r.language.as_str()).collect();
                    langs.dedup();
                    langs.sort();
                    langs.dedup();
                    egui::ComboBox::from_id_salt("lang").width(190.0).height(380.0).selected_text(if self.speech.language.is_empty() { "All languages" } else { &self.speech.language }).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.speech.language, String::new(), "All languages");
                        for x in langs { { let t = readable(ui, x); ui.selectable_value(&mut self.speech.language, x.to_string(), t); } }
                    });
                    egui::ComboBox::from_id_salt("quality").width(120.0).selected_text(if self.speech.quality.is_empty() { "Any quality" } else { &self.speech.quality }).show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.speech.quality, String::new(), "Any quality");
                        for x in ["high", "medium", "low", "x_low"] { ui.selectable_value(&mut self.speech.quality, x.to_string(), x); }
                    });
                }
            }
        });
        if self.speech.online { self.online_voices(ui); } else { self.local_voices(ui); }
    }

    fn row(&self, ui: &mut Ui, title: &str, about: &str, on: bool, w: f32) -> (Rect, egui::Response) {
        let p = self.pal;
        let (rect, r) = ui.allocate_exact_size(vec2(w, 58.0), Sense::click());
        ui.painter().rect_filled(rect, CornerRadius::same(10), if on { blend(p.panel, p.speech, 0.24) } else if r.hovered() { p.raised } else { p.panel });
        draw_icon(ui, pos2(rect.left() + 28.0, rect.center().y), "user-sound", 25.0, on, p.speech);
        ui.painter().galley(pos2(rect.left() + 54.0, rect.center().y - 20.0), fit(ui, title, FontId::new(15.5, theme::semi()), p.text, w - 330.0), p.text);
        ui.painter().galley(pos2(rect.left() + 54.0, rect.center().y + 1.0), fit(ui, about, FontId::proportional(13.0), p.muted, w - 330.0), p.muted);
        (rect, r)
    }

    fn local_voices(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let q = self.speech.search.trim().to_lowercase();
        let mut gone = None;
        let mut no_sapi = false;
        egui::ScrollArea::vertical().id_salt("local").auto_shrink(false).show(ui, |ui| {
            let w = ui.available_width() - 10.0;
            ui.spacing_mut().item_spacing.y = 6.0;
            let title = |ui: &mut Ui, t: &str| { ui.add_space(6.0); ui.label(RichText::new(t).font(FontId::new(16.0, theme::semi())).color(p.muted)); };
            title(ui, "Piper voices, shared by all projects");
            let list = self.speech.local.clone();
            if list.is_empty() {
                if notice(ui, &p, "user-sound", p.speech, "Piper voices sound like real people and run on your PC. You have none yet.", Some("Get voices")) { self.speech.online = true; let w = self.waker(ui.ctx()); self.piper.browse(false, w); }
            }
            for l in list.iter().filter(|l| q.is_empty() || l.id.to_lowercase().contains(&q)) {
                let id = format!("piper:{}", l.id);
                let (n, ql) = piper_store::nice(&l.id);
                let people = l.cfg.speakers().len();
                let about = [Some(l.cfg.language().to_string()), (!ql.is_empty()).then_some(ql), (people > 1).then(|| format!("{people} people")), Some(mb(l.bytes))].into_iter().flatten().collect::<Vec<_>>().join(", ");
                let on = self.cfg.speaker == id;
                let (rect, r) = self.row(ui, &n, &about, on, w);
                if on { ui.painter().text(pos2(rect.right() - 20.0, rect.center().y), Align2::RIGHT_CENTER, "In use", FontId::new(14.0, theme::semi()), p.speech); }
                if r.clicked() { self.cfg.speaker = id.clone(); }
                r.on_hover_cursor(CursorIcon::PointingHand).context_menu(|ui| { ui.set_width(180.0); if menu_item(ui, &p, "trash", "Delete from this PC") { gone = Some(l.id.clone()); ui.close_menu(); } });
                if !on {
                    let b = Rect::from_center_size(pos2(rect.right() - 26.0, rect.center().y), Vec2::splat(30.0));
                    let x = ui.interact(b, ui.id().with(("del", &l.id)), Sense::click()).on_hover_text("Delete from this PC").on_hover_cursor(CursorIcon::PointingHand);
                    draw_icon(ui, b.center(), "trash", 18.0, false, if x.hovered() { p.bad } else { p.faint });
                    if x.clicked() { gone = Some(l.id.clone()); }
                }
            }
            title(ui, "Microsoft SAPI4");
            if self.speech.sapi.is_empty() { if q.is_empty() || "microsoft sapi4 sam mike mary".contains(&q) { self.sapi_offer(ui); } }
            for v in self.speech.sapi.clone().iter().filter(|v| q.is_empty() || v.name.to_lowercase().contains(&q) || "microsoft sapi4".contains(&q)) {
                let id = format!("sapi:{}", v.name);
                let on = self.cfg.speaker == id;
                let (rect, r) = self.row(ui, &v.name, &format!("{}, English, {} words a minute, {} Hz", if v.female { "Woman" } else { "Man" }, v.speed, v.pitch), on, w);
                if on { ui.painter().text(pos2(rect.right() - 20.0, rect.center().y), Align2::RIGHT_CENTER, "In use", FontId::new(14.0, theme::semi()), p.speech); }
                if r.clicked() { self.cfg.speaker = id; }
                r.on_hover_cursor(CursorIcon::PointingHand).context_menu(|ui| { ui.set_width(275.0); if menu_item(ui, &p, "trash", "Delete all SAPI4 voices from this PC") { no_sapi = true; ui.close_menu(); } });
            }
            for (t, pre) in [("Windows voices", "win:"), ("Built into Voxshift", "vox:")] {
                let l: Vec<Speaker> = self.speech.basic.iter().filter(|s| s.id.starts_with(pre) && (q.is_empty() || s.name.to_lowercase().contains(&q))).cloned().collect();
                if l.is_empty() { continue; }
                title(ui, t);
                for s in l {
                    let on = self.cfg.speaker == s.id;
                    let (rect, r) = self.row(ui, &s.name, &s.language, on, w);
                    if on { ui.painter().text(pos2(rect.right() - 20.0, rect.center().y), Align2::RIGHT_CENTER, "In use", FontId::new(14.0, theme::semi()), p.speech); }
                    if r.on_hover_cursor(CursorIcon::PointingHand).clicked() { self.cfg.speaker = s.id; }
                }
            }
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Saved in {}", piper_store::dir().display())).small().color(p.faint));
                if button(ui, &p, "folder-open", "Open", Look::Quiet).clicked() { let _ = std::fs::create_dir_all(piper_store::dir()); super::studio::explore(&piper_store::dir()); }
            });
            ui.add_space(16.0);
        });
        if no_sapi {
            match sapi_store::remove() {
                Ok(()) => { if self.cfg.speaker.starts_with("sapi:") { self.cfg.speaker = "vox:mid".into(); } self.toast("Deleted the SAPI4 voices"); }
                Err(e) => self.fail(e),
            }
            self.speech.forget();
        }
        if let Some(id) = gone {
            match piper_store::remove(&id) {
                Ok(()) => { if self.cfg.speaker == format!("piper:{id}") { self.cfg.speaker = "vox:mid".into(); } self.speech.seen = None; self.toast(format!("Deleted {}", piper_store::nice(&id).0)); }
                Err(e) => self.fail(e),
            }
        }
    }

    fn online_voices(&mut self, ui: &mut Ui) {
        let p = self.pal;
        if self.speech.sapi.is_empty() && self.speech.search.is_empty() { self.sapi_offer(ui); ui.add_space(4.0); }
        let list = self.piper.list.lock().clone();
        let l = match list {
            Some(Ok(l)) => l,
            Some(Err(e)) => {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("The voice list didn't load").font(FontId::new(19.0, theme::bold())));
                    ui.label(RichText::new(e).color(p.muted));
                    if button(ui, &p, "arrow-clockwise", "Try again", Look::Plain).clicked() { let w = self.waker(ui.ctx()); self.piper.browse(true, w); }
                    if button(ui, &p, "arrow-square-out", "Open the site", Look::Quiet).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(piper_store::SITE)); }
                });
                return;
            }
            None => { ui.add_space(50.0); ui.vertical_centered(|ui| { ui.spinner(); ui.label(RichText::new("Loading the list of voices").color(p.muted)); }); return; }
        };
        let q = self.speech.search.trim().to_lowercase();
        let hits: Vec<&Remote> = l.iter().filter(|r| (self.speech.language.is_empty() || r.language == self.speech.language) && (self.speech.quality.is_empty() || r.quality == self.speech.quality) && (q.is_empty() || format!("{} {} {} {}", r.name, r.language, r.country, r.code).to_lowercase().contains(&q))).collect();
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} voices from the Piper project. Medium is a good choice for most PCs.", hits.len())).small().color(p.muted));
            ui.hyperlink_to(RichText::new("Website").small(), piper_store::SITE);
        });
        let jobs = self.piper.jobs.lock().clone();
        let sampling = self.piper.sampling.lock().clone();
        let mut act: Option<(u8, Remote)> = None;
        egui::ScrollArea::vertical().id_salt("online").auto_shrink(false).show_rows(ui, 58.0, hits.len(), |ui, range| {
            let w = ui.available_width() - 10.0;
            for r in &hits[range] {
                let have = self.speech.local.iter().any(|x| x.id == r.id);
                let id = format!("piper:{}", r.id);
                let about = [Some(readable(ui, &r.language)), (!r.country.is_empty()).then(|| r.country.clone()), Some(r.quality.clone()), (r.speakers > 1).then(|| format!("{} people", r.speakers)), Some(mb(r.bytes))].into_iter().flatten().collect::<Vec<_>>().join(", ");
                let (rect, _) = self.row(ui, &r.name, &about, self.cfg.speaker == id, w);
                let at = Rect::from_min_max(pos2(rect.right() - 250.0, rect.top() + 13.0), pos2(rect.right() - 12.0, rect.bottom() - 13.0));
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(at).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
                    if let Some(j) = jobs.get(&r.id) {
                        if button(ui, &p, "stop", "", Look::Stop).on_hover_text("Stop the download").clicked() { j.stop.store(true, Relaxed); }
                        let t = (j.done.load(Relaxed) as f32 / j.total as f32).min(1.0);
                        ui.add(egui::ProgressBar::new(t).desired_width(150.0).fill(blend(p.bg, p.speech, 0.5)).text(RichText::new(format!("{:.0}%", t * 100.0)).color(p.text)));
                    } else if have {
                        if self.cfg.speaker == id { ui.label(RichText::new("In use").color(p.speech).font(FontId::new(14.0, theme::semi()))); } else if button(ui, &p, "", "Use", Look::Confirm).clicked() { act = Some((2, (*r).clone())); }
                    } else if button(ui, &p, "download-simple", "Download", Look::Plain).clicked() { act = Some((1, (*r).clone())); }
                    if sampling.as_ref() == Some(&r.id) { ui.spinner(); } else if button(ui, &p, "play", "", Look::Quiet).on_hover_text("Hear a sample").clicked() { act = Some((0, (*r).clone())); }
                });
                ui.advance_cursor_after_rect(rect);
            }
        });
        let w = self.waker(ui.ctx());
        match act {
            Some((0, r)) => { let e = self.eng.clone(); let id = format!("sample {}", r.id); self.piper.sample(&r, move |b| e.listen(&id, b), w); }
            Some((1, r)) => self.piper.download(&r, w),
            Some((_, r)) => self.cfg.speaker = format!("piper:{}", r.id),
            None => {}
        }
    }
}
