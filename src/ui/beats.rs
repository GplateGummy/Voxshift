//! Beats: cut sub-sounds out of soundboard sounds and play them in time.

use super::slide::{percent, slide};
use super::theme::{self, blend, Palette};
use super::voices::menu_item;
use super::widgets::*;
use super::{App, Picked};
use crate::beats::{self, Axis, Beat, Kind, Snap, Sub, RHYTHMS, STEPS};
use crate::dsp::{Buf, SR};
use crate::engine::beat::{BeatCmd, BeatNow};
use crate::engine::prep::PrepCmd;
use crate::script::meta::Entry;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Recordings share a list of running jobs with speech, so their numbers start far away.
/// Samples per column of the ready-made picture.
const HOP: usize = 240;

/// A sound file for drawing and cutting.
#[derive(Clone)]
pub struct Wave { pub buf: Arc<Buf>, peaks: Arc<Vec<f32>> }
impl Wave {
    pub fn new(buf: Buf) -> Wave {
        let n = buf.len().div_ceil(HOP);
        let peaks = (0..n).map(|i| buf.ch.iter().flat_map(|c| c[i * HOP..((i + 1) * HOP).min(c.len())].iter()).fold(0.0f32, |m, x| m.max(x.abs()))).collect();
        Wave { buf: Arc::new(buf), peaks: Arc::new(peaks) }
    }
    fn len(&self) -> f32 { self.buf.seconds().max(0.01) }
    /// The loudest sample between two times.
    fn peak(&self, a: f32, b: f32) -> f32 {
        let (i, j) = ((a.max(0.0) * SR) as usize, (b.max(0.0) * SR) as usize);
        if j.saturating_sub(i) < HOP * 2 { return self.buf.ch.iter().map(|c| c[i.min(c.len())..j.max(i + 1).min(c.len()).max(i.min(c.len()))].iter().fold(0.0f32, |m, x| m.max(x.abs()))).fold(0.0, f32::max); }
        let (i, j) = ((i / HOP).min(self.peaks.len()), (j / HOP + 1).min(self.peaks.len()));
        self.peaks[i.min(j)..j].iter().copied().fold(0.0, f32::max)
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Cut { Hits, Equal, Hand }
struct Slicer {
    file: String,
    name: String,
    cut: Cut,
    /// 0 to 100.
    amount: f32,
    equal: usize,
    cuts: Vec<f32>,
    /// Parts that will not be added, by their start.
    out: Vec<f32>,
    kind: Kind,
    /// What is visible, in seconds.
    view: (f32, f32),
    drag: Option<usize>,
    ready: bool,
}
#[derive(Clone, Copy, PartialEq)]
enum For { Add, Slice }

#[derive(Default)]
pub struct Beats {
    beat: Beat,
    saved: Beat,
    sent: Option<Beat>,
    sent_at: Option<Instant>,
    changed: Option<Instant>,
    dir: Option<PathBuf>,
    /// The file has a mistake, so it must not be written over.
    locked: bool,
    open: Option<u32>,
    choose: Option<(For, String)>,
    slicer: Option<Slicer>,
    waves: HashMap<String, Option<Wave>>,
    /// Drawing steps: switch them on or off while the mouse is down.
    paint: Option<bool>,
    /// Hits that show all their tracks.
    wide: HashSet<u32>,
    /// The window that asks where to save the recording is open.
    saving: bool,
}

enum Do { Tap(u32), Loop(u32, bool), Hold(u32, bool), Open(u32), Copy(u32), Delete(u32), Move(u32, i32) }

impl App {
    /// Loads, saves and hands the beat to the engine.
    pub fn tend_beats(&mut self, ctx: &egui::Context) {
        if self.beats.dir != self.lib.dir && self.lib.project.is_some() {
            self.flush_beats();
            let dir = self.lib.dir.clone();
            let r = Beat::load(dir.as_deref().unwrap_or(std::path::Path::new(".")));
            let locked = r.is_err();
            let beat = match r { Ok(b) => b, Err(e) => { self.fail(e); Beat::default() } };
            self.beats = Beats { saved: beat.clone(), beat, dir, locked, ..Default::default() };
        }
        let b = &mut self.beats;
        if b.dir.is_none() { return; }
        // While the mouse drags something, a few updates a second are enough.
        if b.sent.as_ref() != Some(&b.beat) {
            let only_pads = b.sent.as_ref().is_some_and(|s| {
                let mut s = s.clone();
                if s.subs.len() != b.beat.subs.len() { return false; }
                for (o, n) in s.subs.iter_mut().zip(&b.beat.subs) { (o.x, o.y) = (n.x, n.y); }
                s == b.beat
            });
            if only_pads {
                for (o, n) in b.sent.as_ref().unwrap().subs.iter().zip(&b.beat.subs) { if (o.x, o.y) != (n.x, n.y) { self.eng.beat(BeatCmd::Pad(n.id, n.x, n.y)); } }
                b.sent = Some(b.beat.clone());
            } else if b.sent_at.is_none_or(|t| t.elapsed() > Duration::from_millis(60)) {
                let _ = self.eng.prep.send(PrepCmd::Beat(Box::new(b.beat.clone())));
                b.sent = Some(b.beat.clone());
                b.sent_at = Some(Instant::now());
            } else { ctx.request_repaint_after(Duration::from_millis(60)); }
            b.changed = Some(Instant::now());
        }
        if b.changed.is_some_and(|t| t.elapsed() > Duration::from_millis(600)) && !ctx.input(|i| i.pointer.any_down()) { self.flush_beats(); }
    }
    pub fn flush_beats(&mut self) {
        let b = &mut self.beats;
        b.changed = None;
        if b.beat == b.saved || b.locked { return; }
        let Some(d) = b.dir.clone() else { return };
        match b.beat.save(&d) { Ok(()) => b.saved = b.beat.clone(), Err(e) => self.fail(e) }
    }

    /// Asks for a sound file once. `None` while it loads or when it can't be read.
    fn beat_wave(&mut self, ctx: &egui::Context, file: &str) -> Option<Wave> {
        if let Some(w) = self.beats.waves.get(file) { return w.clone(); }
        let dir = self.beats.dir.clone()?;
        // A long song takes a lot of memory, so only a few stay.
        if self.beats.waves.len() > 12 { self.beats.waves.clear(); }
        self.beats.waves.insert(file.into(), None);
        let f = file.to_string();
        self.pick(ctx, move || { let r = crate::media::load(&dir.join(&f)).map(Wave::new); Some(Picked::BeatWave(f, r)) });
        None
    }
    pub fn got_beat_wave(&mut self, f: String, r: Result<Wave, String>) {
        match r { Ok(w) => { self.beats.waves.insert(f, Some(w)); } Err(e) => { self.beats.slicer = None; self.fail(e); } }
    }

    pub fn beats_tab(&mut self, ui: &mut Ui) {
        if self.beats.slicer.is_some() { return self.slice_page(ui); }
        let p = self.pal;
        let now = self.eng.shared.beat.lock().clone();
        let rec = *self.eng.shared.recording.lock();
        header(ui, "Beats", |ui| {
            match rec {
                Some(s) => { let t = s as u32; if button(ui, &p, "stop", &format!("Stop recording  {}:{:02}", t / 60, t % 60), Look::Stop).clicked() { self.eng.stop_recording(); } }
                None => if button(ui, &p, "record", "Record", Look::Plain).on_hover_text("Records everything you play here").clicked() { self.eng.record_beat(); },
            }
            if button(ui, &p, "scissors", "Slice a sound", Look::Plain).on_hover_text("Cuts a drum loop or a song into many sub-sounds").clicked() { self.beats.choose = Some((For::Slice, String::new())); }
            if button(ui, &p, "plus", "Add a sound", Look::Fill(p.sound)).on_hover_text("Makes a sub-sound from a sound on your soundboard").clicked() { self.beats.choose = Some((For::Add, String::new())); }
        });
        self.beat_bar(ui, &now);
        ui.add_space(8.0);
        let h = ui.available_height();
        let side = if self.beats.open.is_some_and(|i| self.beats.beat.subs.iter().any(|s| s.id == i)) { 330.0 } else { 0.0 };
        let mut todo = vec![];
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let w = ui.available_width() - side - if side > 0.0 { 16.0 } else { 0.0 };
            column(ui, vec2(w, h), |ui| egui::ScrollArea::both().id_salt("beats").auto_shrink(false).show(ui, |ui| {
                // In a small window the squares keep their size and scroll sideways.
                self.hits(ui, &now, (w - 10.0).max(720.0), &mut todo);
                self.loops(ui, &now, w - 10.0, &mut todo);
                ui.add_space(16.0);
            }));
            if side > 0.0 { ui.add_space(16.0); column(ui, vec2(side, h), |ui| self.sub_panel(ui, side, h, &now, &mut todo)); }
        });
        for d in todo { self.beat_do(d); }
    }
    fn beat_do(&mut self, d: Do) {
        let b = &mut self.beats;
        let at = |b: &Beats, id: u32| b.beat.subs.iter().position(|s| s.id == id);
        match d {
            Do::Tap(i) => self.eng.beat(BeatCmd::Tap(i)),
            Do::Loop(i, on) => self.eng.beat(BeatCmd::Loop(i, on)),
            Do::Hold(i, on) => self.eng.beat(BeatCmd::Hold(i, on)),
            Do::Open(i) => b.open = if b.open == Some(i) { None } else { Some(i) },
            Do::Copy(i) => if let Some(k) = at(b, i) { let mut s = b.beat.subs[k].clone(); s.id = b.beat.next_id(); s.name = format!("{} copy", s.name.trim()); b.open = Some(s.id); b.beat.subs.insert(k + 1, s); },
            Do::Delete(i) => { b.beat.subs.retain(|s| s.id != i); if b.open == Some(i) { b.open = None; } }
            Do::Move(i, by) => if let Some(k) = at(b, i) {
                // Past the next one of the same kind.
                let kind = b.beat.subs[k].kind;
                let j = if by < 0 { (0..k).rev().find(|j| b.beat.subs[*j].kind == kind) } else { (k + 1..b.beat.subs.len()).find(|j| b.beat.subs[*j].kind == kind) };
                if let Some(j) = j { b.beat.subs.swap(k, j); }
            },
        }
    }

    /// Start, speed, the lights of the bar, and who hears it.
    fn beat_bar(&mut self, ui: &mut Ui, now: &BeatNow) {
        let p = self.pal;
        egui::Frame::new().fill(p.panel).corner_radius(12).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let b = &mut self.beats.beat;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if now.running { if button(ui, &p, "stop", "Stop", Look::Stop).clicked() { self.eng.beat(BeatCmd::Run(false)); } }
                else if button(ui, &p, "play", "Start", Look::Confirm).on_hover_text("Starts the beat. Hits with repeat on begin to play").clicked() { self.eng.beat(BeatCmd::Run(true)); }
                ui.label(RichText::new("Speed").color(p.muted));
                slide(&p, 40.0, 240.0).step(1.0).unit("bpm").home(100.0).width(230.0).color(p.sound).name("Beats a minute").show(ui, &p, &mut b.bpm).on_hover_text("Beats a minute");
                ui.label(RichText::new("Volume").color(p.muted));
                percent(ui, &p, slide(&p, 0.0, 150.0).home(90.0).width(190.0).color(p.sound).name("Beat volume"), &mut b.volume);
                // One light per step, bigger on the beat.
                let w = ui.available_width();
                if w > 150.0 {
                    let (r, _) = ui.allocate_exact_size(vec2(w.min(330.0), 30.0), Sense::hover());
                    for i in 0..STEPS {
                        let on = now.running && now.step as usize == i;
                        let c = pos2(r.left() + r.width() * (i as f32 + 0.5) / STEPS as f32, r.center().y);
                        ui.painter().circle_filled(c, if i % 4 == 0 { 6.0 } else { 3.5 } + if on { 2.0 } else { 0.0 }, if on { p.sound } else { p.line });
                    }
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 6.0);
                ui.label(RichText::new("What you tap starts").color(p.muted));
                segments(ui, &p, &mut b.snap, &[(Snap::Off, "At once"), (Snap::Quarter, "On a quarter beat"), (Snap::Half, "On a half beat"), (Snap::Beat, "On the beat"), (Snap::Bar, "On the bar")]);
                ui.add_space(8.0);
                ui.label(RichText::new("Heard by").color(p.muted));
                segments(ui, &p, &mut b.only_me, &[(true, "Only me"), (false, "Everyone")]);
            });
        });
    }

    fn hits(&mut self, ui: &mut Ui, now: &BeatNow, w: f32, todo: &mut Vec<Do>) {
        let p = self.pal;
        ui.label(RichText::new("Hits").font(FontId::new(17.0, theme::semi())));
        ui.label(RichText::new("Tap the name to play it once, on the beat. Click the squares to make it repeat. The arrow on the right adds tracks that play after it.").color(p.muted));
        ui.add_space(4.0);
        ui.spacing_mut().item_spacing.y = 6.0;
        let open = self.beats.open;
        let (down, pressed) = ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_pressed()));
        if !down { self.beats.paint = None; }
        let mut paint = self.beats.paint;
        let mut any = false;
        let wide = &mut self.beats.wide;
        // The letters get a column of their own, so the squares of all sounds stay in line.
        let letters = self.beats.beat.subs.iter().any(|s| s.kind == Kind::Hit && (s.tracks.len() > 1 || wide.contains(&s.id)));
        const ROW: f32 = 46.0;
        for s in self.beats.beat.subs.iter_mut().filter(|s| s.kind == Kind::Hit) {
            any = true;
            let l = now.of(s.id);
            let full = wide.contains(&s.id);
            let shown = if full { s.tracks.len() } else { 1 };
            let (rect, _) = ui.allocate_exact_size(vec2(w, 54.0 + if full { (shown - 1) as f32 * ROW + 42.0 } else { 0.0 }), Sense::hover());
            let back = if open == Some(s.id) { p.raised } else { p.panel };
            ui.painter().rect_filled(rect, CornerRadius::same(12), back);
            // Everything of a sound that is off is pale.
            let pale = |c: Color32, on: bool| if on { c } else { blend(back, c, 0.4) };
            let head = Rect::from_min_size(rect.min, vec2(w, 54.0));
            on_square(ui, &p, Rect::from_min_size(head.min + vec2(6.0, 6.0), Vec2::splat(42.0)), ("on", s.id), &s.name, p.sound, &mut s.enabled);
            // The pad.
            let pad = Rect::from_min_size(head.min + vec2(53.0, 6.0), vec2(142.0, 42.0));
            let r = ui.interact(pad, ui.id().with(("hit", s.id)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Play {}", s.name)));
            let glow = ui.ctx().animate_value_with_time(r.id.with("glow"), if l.sounding { 1.0 } else { 0.0 }, 0.08);
            ui.painter().rect_filled(pad, CornerRadius::same(9), pale(blend(blend(p.raised, p.sound, if r.hovered() { 0.34 } else { 0.2 }), p.sound, glow), s.enabled));
            if l.waiting && s.enabled { ui.painter().rect_stroke(pad, CornerRadius::same(9), Stroke::new(2.0_f32, p.sound), StrokeKind::Inside); }
            let fg = if !s.enabled { p.faint } else if glow > 0.5 { p.on(p.sound) } else { p.text };
            ui.painter().galley(pos2(pad.left() + 13.0, pad.center().y - 10.0), fit(ui, &s.name, FontId::new(15.0, theme::semi()), fg, 118.0), fg);
            // Sound on the press, not on the release.
            if pressed && r.contains_pointer() { todo.push(Do::Tap(s.id)); }
            r.context_menu(|ui| sub_menu(ui, &p, s.id, todo));
            // Right side: repeat, rhythms, settings, more tracks.
            let btns = Rect::from_min_max(pos2(rect.right() - if letters { 188.0 } else { 162.0 }, head.top()), head.max);
            ui.allocate_new_ui(egui::UiBuilder::new().id_salt(("hit buttons", s.id)).max_rect(btns).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if button(ui, &p, "repeat", "", if s.repeat && s.has_steps() { Look::Fill(pale(p.sound, s.enabled)) } else { Look::Quiet }).on_hover_text(if s.repeat { "Repeats while the beat runs. Click to pause it" } else { "Paused. Click to repeat again" }).clicked() { s.repeat = !s.repeat; if s.repeat && !s.has_steps() { s.tracks[0].steps = RHYTHMS[0].1; } }
                if let Some(st) = rhythms(ui, &p, ("rhythm", s.id, 0), s.tracks[0].steps) { s.tracks[0].steps = st; s.repeat = true; }
                if button(ui, &p, "sliders-horizontal", "", Look::Quiet).on_hover_text("Settings").clicked() { todo.push(Do::Open(s.id)); }
                let more = s.tracks.len() - shown;
                if button(ui, &p, if full { "caret-up" } else { "caret-down" }, &if more > 0 { format!("+{more}") } else { String::new() }, Look::Quiet).on_hover_text(if full { "Hide the other tracks" } else { "More tracks, played one after the other" }).clicked() { if full { wide.remove(&s.id); } else { wide.insert(s.id); } }
            });
            // The tracks: letter, how many bars, and the squares of one bar.
            let left = pad.right() + if letters { 90.0 } else { 14.0 };
            let several = s.tracks.len() > 1;
            let mut drop = None;
            let mut copy = None;
            for k in 0..shown {
                let mid = if k == 0 { head.center().y } else { head.bottom() + (k as f32 - 0.5) * ROW - 2.0 };
                let playing = now.running && l.track == Some(k);
                let t = &mut s.tracks[k];
                let name = (b'A' + k as u8) as char;
                if several || full {
                    let q = Rect::from_center_size(pos2(pad.right() + 26.0, mid), Vec2::splat(28.0));
                    let r = ui.interact(q, ui.id().with(("track", s.id, k)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, t.on, format!("{} track {name}", s.name)));
                    if t.on { ui.painter().rect_filled(q, CornerRadius::same(7), pale(if r.hovered() { blend(p.sound, p.text, 0.2) } else { p.sound }, s.enabled)); }
                    else { ui.painter().rect_stroke(q, CornerRadius::same(7), Stroke::new(1.5_f32, if r.hovered() { p.text } else { p.faint }), StrokeKind::Inside); }
                    if playing && t.on && s.enabled { ui.painter().rect_stroke(q.expand(3.0), CornerRadius::same(10), Stroke::new(2.0_f32, p.text), StrokeKind::Inside); }
                    ui.painter().text(q.center(), Align2::CENTER_CENTER, name, FontId::new(15.0, theme::bold()), if t.on && s.enabled { p.on(p.sound) } else if t.on { back } else { p.muted });
                    r.context_menu(|ui| {
                        ui.set_width(150.0);
                        if menu_item(ui, &p, "copy", "Copy") { copy = Some(k); ui.close_menu(); }
                        if several && menu_item(ui, &p, "trash", "Delete") { drop = Some(k); ui.close_menu(); }
                    });
                    if r.on_hover_text(if t.on { "Plays when it is its turn. Click to skip it" } else { "Skipped. Click to use it again" }).clicked() { t.on = !t.on; }
                    // How many bars in a row.
                    let q = Rect::from_center_size(pos2(pad.right() + 63.0, mid), vec2(38.0, 28.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().id_salt(("bars", s.id, k)).max_rect(q).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                        let (q, r) = ui.allocate_exact_size(q.size(), Sense::click());
                        let r = r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("How many bars it plays before the next track");
                        if r.hovered() { ui.painter().rect_filled(q, CornerRadius::same(7), p.hover); }
                        ui.painter().text(q.center(), Align2::CENTER_CENTER, format!("{}×", t.bars), FontId::new(14.5, theme::semi()), if t.on && s.enabled { p.text } else { p.faint });
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{} track {name}, bars", s.name)));
                        let id = ui.id().with("popup");
                        if r.clicked() { ui.memory_mut(|m| m.toggle_popup(id)); }
                        egui::popup_below_widget(ui, id, &r, egui::PopupCloseBehavior::CloseOnClick, |ui| {
                            ui.set_min_width(90.0);
                            for n in [1, 2, 3, 4, 6, 7, 8, 16] { if ui.selectable_label(t.bars == n, if n == 1 { "1 bar".into() } else { format!("{n} bars") }).clicked() { t.bars = n; } }
                        });
                    });
                }
                let area = Rect::from_min_max(pos2(left, mid - 18.0), pos2(btns.left() - 10.0, mid + 18.0));
                let gap = 8.0;
                let sw = (area.width() - gap * 3.0) / STEPS as f32;
                let used = s.enabled && t.on;
                for i in 0..STEPS {
                    let x = area.left() + sw * i as f32 + gap * (i / 4) as f32;
                    let q = Rect::from_min_size(pos2(x + 1.5, area.top()), vec2(sw - 3.0, area.height()));
                    let on = t.steps >> i & 1 == 1;
                    let r = ui.interact(q, ui.id().with(("step", s.id, k, i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
                    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, on, format!("{} {name} step {}", s.name, i + 1)));
                    if r.contains_pointer() {
                        if pressed { paint = Some(!on); }
                        if let Some(v) = paint.filter(|_| down || pressed) { if v { t.steps |= 1 << i; s.repeat = true; } else { t.steps &= !(1 << i); } }
                    }
                    let live = playing && used && now.step as usize == i;
                    let base = blend(if open == Some(s.id) { p.hover } else { p.raised }, p.text, if i / 4 % 2 == 0 { 0.07 } else { 0.0 });
                    let c = pale(if on { if s.repeat { p.sound } else { blend(p.raised, p.sound, 0.4) } } else { base }, used);
                    ui.painter().rect_filled(q, CornerRadius::same(5), if live { blend(c, p.text, 0.35) } else if r.hovered() { blend(c, p.text, 0.15) } else { c });
                }
                if k > 0 {
                    let b = Rect::from_min_max(pos2(btns.left(), mid - 18.0), pos2(btns.right(), mid + 18.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().id_salt(("track buttons", s.id, k)).max_rect(b).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        if let Some(st) = rhythms(ui, &p, ("rhythm", s.id, k), t.steps) { t.steps = st; s.repeat = true; }
                        if button(ui, &p, "copy", "", Look::Quiet).on_hover_text("Copy this track").clicked() { copy = Some(k); }
                        if button(ui, &p, "trash", "", Look::Quiet).on_hover_text("Delete this track").clicked() { drop = Some(k); }
                    });
                }
            }
            if full {
                let b = Rect::from_min_max(pos2(pad.right() + 12.0, rect.bottom() - 44.0), pos2(btns.left(), rect.bottom() - 6.0));
                ui.allocate_new_ui(egui::UiBuilder::new().id_salt(("new track", s.id)).max_rect(b).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let next = (b'A' + s.tracks.len() as u8) as char;
                    ui.add_enabled_ui(s.tracks.len() < beats::MOST_TRACKS, |ui| {
                        if button(ui, &p, "plus", &format!("Add {next}"), Look::Quiet).on_hover_text("An empty track that plays after the others").clicked() { s.tracks.push(Default::default()); }
                        if button(ui, &p, "copy", &format!("Copy {} to {next}", (next as u8 - 1) as char), Look::Quiet).on_hover_text("Starts with the same squares").clicked() { copy = Some(s.tracks.len() - 1); }
                    });
                });
            }
            if let Some(k) = copy.filter(|_| s.tracks.len() < beats::MOST_TRACKS) { let t = beats::Track { on: true, ..s.tracks[k].clone() }; s.tracks.push(t); wide.insert(s.id); }
            if let Some(k) = drop { s.tracks.remove(k); }
            ui.advance_cursor_after_rect(rect);
        }
        self.beats.paint = paint;
        if !any && !self.beats.beat.subs.iter().any(|s| s.kind == Kind::Loop) {
            ui.add_space(10.0);
            egui::Frame::new().fill(p.panel).corner_radius(12).inner_margin(20).show(ui, |ui| {
                ui.set_width(w - 44.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("No sub-sounds yet").font(FontId::new(20.0, theme::bold())));
                    ui.label(RichText::new("A sub-sound is a piece of a sound on your soundboard. Slice a drum loop into kick, snare and hat, or add one sound and choose where it starts and ends.").color(p.muted));
                });
            });
        } else if !any { ui.label(RichText::new("No hits yet.").color(p.faint)); }
        ui.add_space(12.0);
    }

    fn loops(&mut self, ui: &mut Ui, now: &BeatNow, w: f32, todo: &mut Vec<Do>) {
        if !self.beats.beat.subs.iter().any(|s| s.kind == Kind::Loop) { return; }
        let p = self.pal;
        ui.label(RichText::new("Loops").font(FontId::new(17.0, theme::semi())));
        ui.label(RichText::new("They play round and round. Drag the point to bend the sound. Double-click puts it back in the middle.").color(p.muted));
        ui.add_space(4.0);
        let gap = 12.0;
        let cols = ((w + gap) / (270.0 + gap)).floor().max(1.0);
        let cw = (w - gap * (cols - 1.0)) / cols;
        let open = self.beats.open;
        let ids: Vec<usize> = (0..self.beats.beat.subs.len()).filter(|i| self.beats.beat.subs[*i].kind == Kind::Loop).collect();
        for row in ids.chunks(cols as usize) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for i in row {
                    let s = &mut self.beats.beat.subs[*i];
                    let l = now.of(s.id);
                    let (lit, wait) = (l.sounding || l.on, l.waiting);
                    let (rect, _) = ui.allocate_exact_size(vec2(cw, 236.0), Sense::hover());
                    ui.painter().rect_filled(rect, CornerRadius::same(12), if open == Some(s.id) { p.raised } else { p.panel });
                    let head = Rect::from_min_size(rect.min + vec2(10.0, 8.0), vec2(cw - 20.0, 36.0));
                    ui.allocate_new_ui(egui::UiBuilder::new().id_salt(("loop", s.id)).max_rect(head).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let (q, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                        on_square(ui, &p, q, ("on", s.id), &s.name, p.voice, &mut s.enabled);
                        if button(ui, &p, if lit { "stop" } else { "play" }, "", if lit { Look::Stop } else { Look::Fill(p.voice) }).on_hover_text(if wait { "Waits for the beat" } else if lit { "Stop" } else { "Play" }).clicked() { todo.push(Do::Loop(s.id, !lit)); }
                        if wait { ui.spinner(); }
                        let g = fit(ui, &s.name, FontId::new(15.0, theme::semi()), if s.enabled { p.text } else { p.faint }, cw - 165.0 - if wait { 26.0 } else { 0.0 });
                        let (r, _) = ui.allocate_exact_size(g.size(), Sense::hover());
                        ui.painter().galley(r.min, g, p.text);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if button(ui, &p, "sliders-horizontal", "", Look::Quiet).on_hover_text("Settings").clicked() { todo.push(Do::Open(s.id)); });
                    });
                    let area = Rect::from_min_max(pos2(rect.left() + 10.0, head.bottom() + 6.0), rect.max - vec2(10.0, 10.0));
                    pad(ui, &p, area, s, lit && s.enabled, todo);
                    ui.advance_cursor_after_rect(rect);
                }
            });
            ui.add_space(6.0);
        }
        ui.add_space(8.0);
    }

    /// Everything about one sub-sound.
    fn sub_panel(&mut self, ui: &mut Ui, w: f32, h: f32, now: &BeatNow, todo: &mut Vec<Do>) {
        let p = self.pal;
        let Some(i) = self.beats.beat.subs.iter().position(|s| Some(s.id) == self.beats.open) else { return };
        let mut s = self.beats.beat.subs[i].clone();
        let wave = self.beat_wave(ui.ctx(), &s.file);
        let from = self.lib.sounds.iter().find(|e| e.tags.get("file") == Some(&s.file)).map_or_else(|| s.file.clone(), Entry::name);
        let lit = now.of(s.id).sounding;
        let iw = w - 42.0;
        egui::Frame::new().fill(p.panel).corner_radius(14).inner_margin(egui::Margin { left: 16, right: 8, top: 14, bottom: 8 }).show(ui, |ui| {
            ui.set_width(w - 24.0);
            ui.set_height((h - 34.0).max(200.0));
            if !p.dark { ui.visuals_mut().extreme_bg_color = p.raised; }
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut s.name).id(ui.id().with(("sub name", s.id))).hint_text("Name").font(FontId::new(17.0, theme::bold())).desired_width(iw - 62.0).margin(egui::Margin::symmetric(8, 5)));
                if button(ui, &p, "x", "", Look::Quiet).on_hover_text("Close").clicked() { todo.push(Do::Open(s.id)); }
            });
            ui.add(egui::Label::new(RichText::new(format!("From {from}")).small().color(p.muted)).truncate());
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt(("sub", s.id)).auto_shrink(false).show(ui, |ui| {
                ui.set_width(iw);
                let sl = |a: f32, b: f32| slide(&p, a, b).width(iw - 92.0).color(p.sound);
                let title = |ui: &mut Ui, t: &str| { ui.add_space(8.0); ui.label(RichText::new(t).font(FontId::new(15.0, theme::bold()))); };
                let line = |ui: &mut Ui, t: &str, f: &mut dyn FnMut(&mut Ui)| { ui.horizontal(|ui| { let (r, _) = ui.allocate_exact_size(vec2(78.0, 28.0), Sense::hover()); ui.painter().text(pos2(r.left(), r.center().y), Align2::LEFT_CENTER, t, FontId::proportional(14.0), p.muted); f(ui); }); };
                let switch = |ui: &mut Ui, t: &str, help: &str, v: &mut bool| { ui.horizontal(|ui| { ui.label(RichText::new(t).font(FontId::proportional(14.5))).on_hover_text(help); ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| toggle(ui, &p, v, p.sound)); }); };
                ui.horizontal(|ui| {
                    if s.kind == Kind::Hit { if button(ui, &p, "play", "Play", Look::Fill(p.sound)).clicked() { todo.push(Do::Tap(s.id)); } }
                    else if button(ui, &p, if lit { "stop" } else { "play" }, if lit { "Stop" } else { "Play" }, if lit { Look::Stop } else { Look::Fill(p.voice) }).clicked() { todo.push(Do::Loop(s.id, !lit)); }
                });
                title(ui, "Kind");
                segments(ui, &p, &mut s.kind, &[(Kind::Hit, "Hit"), (Kind::Loop, "Loop")]);
                ui.add(egui::Label::new(RichText::new(if s.kind == Kind::Hit { "Plays once, like a kick. It can repeat on the beat." } else { "Plays round and round, like a synth. The pad bends its pitch." }).small().color(p.muted)).wrap());

                title(ui, "Which piece");
                let len = wave.as_ref().map_or(0.0, Wave::len);
                trim(ui, &p, iw - 6.0, wave.as_ref(), &mut s.start, &mut s.end);
                if len > 0.0 {
                    line(ui, "Start", &mut |ui| { sl(0.0, len).dec(3).unit("s").home(0.0).name("Start").show(ui, &p, &mut s.start); });
                    line(ui, "End", &mut |ui| { let mut e = if s.end <= 0.0 { len } else { s.end.min(len) }; if sl(0.0, len).dec(3).unit("s").home(len).name("End").show(ui, &p, &mut e).changed() { s.end = if e >= len - 0.002 { 0.0 } else { e }; } });
                    let end = if s.end <= 0.0 { len } else { s.end };
                    s.start = s.start.min(len - 0.01).max(0.0);
                    if end < s.start + 0.01 { s.end = s.start + 0.01; }
                }

                title(ui, "Sound");
                line(ui, "Volume", &mut |ui| { percent(ui, &p, sl(0.0, 200.0).home(100.0).name("Volume"), &mut s.volume); });
                line(ui, "Pitch", &mut |ui| { sl(-24.0, 24.0).step(1.0).unit("st").home(0.0).name("Pitch").show(ui, &p, &mut s.pitch).on_hover_text("Higher is also shorter, like a record that turns faster"); });
                switch(ui, "Play it backwards", "", &mut s.reverse);
                if s.kind == Kind::Loop {
                    title(ui, "The pad");
                    ui.label(RichText::new("Left and right is the pitch. Up and down is").color(p.muted));
                    egui::ComboBox::from_id_salt("axis").width(iw - 10.0).selected_text(axis_name(s.axis)).show_ui(ui, |ui| for a in [Axis::Tone, Axis::Volume, Axis::Wobble, Axis::Echo] { ui.selectable_value(&mut s.axis, a, axis_name(a)); });
                    switch(ui, "Only whole notes", "The pitch jumps from note to note. Off lets it slide freely", &mut s.notes);
                    switch(ui, "Start over with every bar", "Keeps a drum loop in time with the beat", &mut s.sync);
                }
                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if button(ui, &p, "copy", "Copy", Look::Quiet).clicked() { todo.push(Do::Copy(s.id)); }
                    if button(ui, &p, "trash", "Delete", Look::Quiet).clicked() { todo.push(Do::Delete(s.id)); }
                    if button(ui, &p, "arrow-up", "", Look::Quiet).on_hover_text("Move up").clicked() { todo.push(Do::Move(s.id, -1)); }
                    if button(ui, &p, "arrow-down", "", Look::Quiet).on_hover_text("Move down").clicked() { todo.push(Do::Move(s.id, 1)); }
                });
                ui.add_space(12.0);
            });
        });
        self.beats.beat.subs[i] = s;
    }

    /// The window after a recording: keep it as a file, or throw it away.
    pub fn take_box(&mut self, ctx: &egui::Context) {
        let Some(t) = self.eng.shared.take.lock().clone() else { return };
        let p = self.pal;
        let busy = self.beats.saving;
        let (mut save, mut drop) = (false, false);
        dialog(ctx, "take").show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new("Your recording").font(FontId::new(20.0, theme::bold())));
            ui.label(RichText::new(format!("{}:{:02} long. Download it as an MP3 file, or cancel to throw it away.", t.seconds as u32 / 60, t.seconds as u32 % 60)).color(p.muted));
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.add_enabled_ui(!busy, |ui| {
                save = button(ui, &p, "download-simple", "Download", Look::Confirm).clicked();
                drop = button(ui, &p, "x", "Cancel", Look::Outline).clicked();
            }));
        });
        // A click beside the window does nothing, so a recording can't get lost by accident.
        if drop { *self.eng.shared.take.lock() = None; }
        if save {
            self.beats.saving = true;
            self.pick(ctx, move || {
                let Some(mut to) = super::speech::ask_where("Save your recording", "My beat.mp3") else { return Some(Picked::Take(Ok(None))) };
                if to.extension().is_none() { to.set_extension("mp3"); }
                Some(Picked::Take(std::fs::write(&to, t.mp3.as_slice()).map(|_| to.file_name().map(|n| n.to_string_lossy().into_owned())).map_err(|e| format!("Can't save the file: {e}"))))
            });
        }
    }
    /// The file window was closed. Without a file, the question stays open.
    pub fn took(&mut self, r: Result<Option<String>, String>) {
        self.beats.saving = false;
        match r { Ok(Some(n)) => { *self.eng.shared.take.lock() = None; self.toast(format!("Saved {n}")); } Ok(None) => {} Err(e) => self.fail(e) }
    }

    /// The window that picks a sound from the soundboard.
    pub fn beat_box(&mut self, ctx: &egui::Context) {
        let Some((what, mut q)) = self.beats.choose.take() else { return };
        let p = self.pal;
        let mut done: Option<Entry> = None;
        let mut close = false;
        let lib = self.lib.clone();
        let m = dialog(ctx, "beat-sound").show(ctx, |ui| {
            ui.set_width(440.0);
            ui.label(RichText::new(if what == For::Add { "Which sound?" } else { "Which sound do you want to slice?" }).font(FontId::new(20.0, theme::bold())));
            let r = search(ui, &p, &mut q, "Search your soundboard", 440.0);
            if ui.memory(|m| m.focused().is_none()) { r.request_focus(); }
            let l = q.trim().to_lowercase();
            egui::ScrollArea::vertical().max_height(360.0).auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                let hits: Vec<&Entry> = lib.sounds.iter().filter(|e| e.tags.get("file").is_some() && (l.is_empty() || e.name().to_lowercase().contains(&l))).collect();
                if hits.is_empty() { ui.label(RichText::new(if lib.sounds.is_empty() { "Your soundboard is empty. Add sounds there first." } else { "Nothing matches" }).color(p.muted)); }
                for e in hits {
                    let (rect, r) = ui.allocate_exact_size(vec2(426.0, 42.0), Sense::click());
                    if r.hovered() || r.has_focus() { ui.painter().rect_filled(rect, CornerRadius::same(8), p.hover); }
                    let c = pos2(rect.left() + 24.0, rect.center().y);
                    match self.entry_pic(&e.tags) { Some(t) => super::pics::paint(ui, &t, Rect::from_center_size(c, Vec2::splat(30.0)), 7, Color32::WHITE), None => draw_icon(ui, c, e.tags.get("icon").filter(|i| has_icon(i)).unwrap_or("music-notes-simple"), 22.0, false, p.sound) }
                    ui.painter().galley(pos2(rect.left() + 48.0, rect.center().y - 10.0), fit(ui, &e.name(), FontId::new(15.0, theme::semi()), p.text, 250.0), p.text);
                    ui.painter().text(pos2(rect.right() - 10.0, rect.center().y), Align2::RIGHT_CENTER, super::groups::group_of(&e.tags), FontId::proportional(13.0), p.faint);
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, e.name()));
                    if r.on_hover_cursor(CursorIcon::PointingHand).clicked() { done = Some(e.clone()); }
                }
            });
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| close = button(ui, &p, "x", "Cancel", Look::Outline).clicked());
        });
        if let Some(e) = done {
            let file = e.tags.get("file").unwrap_or("").to_string();
            match what {
                For::Add => {
                    let id = self.beats.beat.next_id();
                    self.beats.beat.subs.push(Sub { id, name: e.name(), file, ..Default::default() });
                    self.beats.open = Some(id);
                }
                For::Slice => {
                    self.beats.waves.remove(&file);
                    self.beats.slicer = Some(Slicer { file, name: e.name(), cut: Cut::Hits, amount: 50.0, equal: 8, cuts: vec![], out: vec![], kind: Kind::Hit, view: (0.0, 0.0), drag: None, ready: false });
                }
            }
        } else if !close && !m.should_close() { self.beats.choose = Some((what, q)); }
    }

    /// Cuts one sound into many sub-sounds.
    fn slice_page(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let Some(mut s) = self.beats.slicer.take() else { return };
        let wave = self.beat_wave(ui.ctx(), &s.file);
        let (mut add, mut close) = (false, false);
        let mut again = false;
        if let (Some(w), false) = (&wave, s.ready) { s.ready = true; s.view = (0.0, w.len()); again = true; }
        let len = wave.as_ref().map_or(0.0, Wave::len);
        let parts = |s: &Slicer| beats::parts(&s.cuts, len);
        let kept = |s: &Slicer| parts(s).into_iter().filter(|p| !s.out.iter().any(|o| (o - p.0).abs() < 0.002)).collect::<Vec<_>>();
        header(ui, &format!("Slice {}", s.name), |ui| {
            let n = kept(&s).len();
            ui.add_enabled_ui(n > 0, |ui| if button(ui, &p, "check", &format!("Add {n} sub-sound{}", if n == 1 { "" } else { "s" }), Look::Confirm).clicked() { add = true; });
            close = button(ui, &p, "x", "Cancel", Look::Outline).clicked();
        });
        egui::Frame::new().fill(p.panel).corner_radius(12).inner_margin(12).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 6.0);
                ui.label(RichText::new("Cut").color(p.muted));
                again |= segments(ui, &p, &mut s.cut, &[(Cut::Hits, "At every hit"), (Cut::Equal, "In equal parts"), (Cut::Hand, "By hand")]);
                match s.cut {
                    Cut::Hits => { ui.label(RichText::new("How many").color(p.muted)); again |= slide(&p, 0.0, 100.0).step(1.0).unit("%").home(50.0).width(240.0).color(p.sound).name("How many hits to find").show(ui, &p, &mut s.amount).on_hover_text("Left finds only loud hits, right also quiet ones").changed(); }
                    Cut::Equal => again |= segments(ui, &p, &mut s.equal, &[(2, "2"), (4, "4"), (8, "8"), (16, "16"), (32, "32")]),
                    Cut::Hand => {}
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Add them as").color(p.muted));
                segments(ui, &p, &mut s.kind, &[(Kind::Hit, "Hits"), (Kind::Loop, "Loops")]);
            });
        });
        if let (true, Some(w)) = (again, &wave) {
            match s.cut { Cut::Hits => { s.cuts = beats::find_hits(&w.buf, s.amount / 100.0); s.out.clear(); } Cut::Equal => { s.cuts = (0..s.equal).map(|i| len * i as f32 / s.equal as f32).collect(); s.out.clear(); } Cut::Hand => {} }
        }
        ui.add_space(8.0);
        ui.label(RichText::new("Click a part to hear it. Double-click to add a cut, drag a cut to move it, right-click a cut to remove it. The mouse wheel zooms. Click a number to leave that part out.").color(p.muted));
        ui.add_space(4.0);
        let h = (ui.available_height() - 60.0).clamp(140.0, 340.0);
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click_and_drag());
        ui.painter().rect_filled(rect, CornerRadius::same(12), if p.dark { p.deep } else { p.raised });
        let Some(w) = &wave else {
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Reading the sound...", FontId::proportional(15.0), p.muted);
            if !close { self.beats.slicer = Some(s); }
            return;
        };
        let area = rect.shrink2(vec2(8.0, 0.0));
        let span = (s.view.1 - s.view.0).max(1e-4);
        let x = |t: f32| area.left() + area.width() * (t - s.view.0) / span;
        let t_at = |x: f32| (s.view.0 + span * (x - area.left()) / area.width()).clamp(0.0, len);
        let list = parts(&s);
        let out = |a: f32| s.out.iter().any(|o| (o - a).abs() < 0.002);
        let paint = ui.painter().with_clip_rect(rect);
        for (i, (a, b)) in list.iter().enumerate() {
            let q = Rect::from_x_y_ranges(x(*a)..=x(*b), rect.y_range());
            paint.rect_filled(q, CornerRadius::ZERO, blend(if p.dark { p.deep } else { p.raised }, p.sound, if out(*a) { 0.0 } else if i % 2 == 0 { 0.13 } else { 0.07 }));
        }
        let mid = rect.center().y + 10.0;
        let mut px = area.left();
        let mut at = 0;
        while px < area.right() {
            let (a, b) = (s.view.0 + span * (px - area.left()) / area.width(), s.view.0 + span * (px + 2.0 - area.left()) / area.width());
            while at + 1 < list.len() && list[at + 1].0 <= a { at += 1; }
            let on = list.get(at).is_some_and(|q| a >= q.0 && !out(q.0));
            let y = (w.peak(a, b) * (h * 0.5 - 22.0)).max(0.7);
            paint.line_segment([pos2(px, mid - y), pos2(px, mid + y)], Stroke::new(1.4_f32, if on { p.sound } else { p.line }));
            px += 2.0;
        }
        // Cuts.
        let near = |q: egui::Pos2, s: &Slicer| s.cuts.iter().enumerate().map(|(i, c)| (i, (x(*c) - q.x).abs())).filter(|c| c.1 < 7.0).min_by(|a, b| a.1.total_cmp(&b.1)).map(|c| c.0);
        let hover = r.hover_pos().and_then(|q| near(q, &s));
        for (i, c) in s.cuts.iter().enumerate() {
            let hot = hover == Some(i) || s.drag == Some(i);
            paint.vline(x(*c), rect.y_range(), Stroke::new(if hot { 3.0_f32 } else { 1.5 }, if hot { p.text } else { blend(p.sound, p.text, 0.4) }));
        }
        let mut hit_number = false;
        let mut flip = None;
        for (i, (a, b)) in list.iter().enumerate() {
            let (l, e) = (x(*a), x(*b));
            if e - l < 22.0 || l < rect.left() - 4.0 || l > rect.right() { continue; }
            let q = Rect::from_min_size(pos2(l + 5.0, rect.top() + 7.0), vec2(26.0_f32.min(e - l - 6.0), 20.0));
            let k = ui.interact(q, ui.id().with(("part", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).on_hover_text(if out(*a) { "Take this part" } else { "Leave this part out" });
            ui.painter().rect_filled(q, CornerRadius::same(6), if out(*a) { p.line } else { p.sound });
            ui.painter().text(q.center(), Align2::CENTER_CENTER, (i + 1).to_string(), FontId::new(12.5, theme::bold()), if out(*a) { p.muted } else { p.on(p.sound) });
            hit_number |= k.contains_pointer();
            if k.clicked() { flip = Some(*a); }
        }
        let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
        let mut view = s.view;
        if r.contains_pointer() && (scroll != Vec2::ZERO || pinch != 1.0) {
            let q = r.hover_pos().unwrap_or(rect.center());
            let t = t_at(q.x);
            let new = (span * (-scroll.y * 0.004).exp() / pinch).clamp(0.02_f32.min(len), len);
            let a = (t - (q.x - area.left()) / area.width() * new - scroll.x / area.width() * new).clamp(0.0, len - new);
            view = (a, a + new);
        }
        let mut play = None;
        if let Some(q) = r.interact_pointer_pos() {
            let t = t_at(q.x);
            if r.drag_started() { s.drag = near(ui.input(|i| i.pointer.press_origin()).unwrap_or(q), &s); }
            if r.dragged() {
                if let Some(i) = s.drag {
                    let old = s.cuts[i];
                    s.cuts[i] = t;
                    s.out.iter_mut().filter(|o| (**o - old).abs() < 0.002).for_each(|o| *o = t);
                    s.cut = Cut::Hand;
                } else {
                    let d = -r.drag_delta().x / area.width() * span;
                    let a = (view.0 + d).clamp(0.0, (len - span).max(0.0));
                    view = (a, a + span);
                }
            }
            if !hit_number && r.double_clicked() { s.cuts.push(t); s.cut = Cut::Hand; }
            else if r.secondary_clicked() { if let Some(i) = near(q, &s) { s.cuts.remove(i); s.cut = Cut::Hand; } }
            else if !hit_number && r.clicked() { play = list.iter().find(|q| t >= q.0 && t < q.1).copied(); }
        }
        if r.drag_stopped() { s.drag = None; s.cuts.sort_by(f32::total_cmp); }
        if let Some(a) = flip { if let Some(i) = s.out.iter().position(|o| (o - a).abs() < 0.002) { s.out.remove(i); } else { s.out.push(a); } }
        let r = if s.drag.is_some() || hover.is_some() { r.on_hover_cursor(CursorIcon::ResizeHorizontal) } else { r.on_hover_cursor(CursorIcon::PointingHand) };
        let _ = r;
        // Where the visible part is in the whole sound.
        if span < len * 0.995 {
            let (b, _) = ui.allocate_exact_size(vec2(rect.width(), 8.0), Sense::hover());
            ui.painter().rect_filled(b, CornerRadius::same(4), p.panel);
            ui.painter().rect_filled(Rect::from_x_y_ranges(b.left() + b.width() * view.0 / len..=b.left() + b.width() * view.1 / len, b.y_range()), CornerRadius::same(4), p.muted);
        }
        s.view = view;
        if let Some((a, b)) = play { self.eng.listen("slice", beats::cut(&w.buf, &Sub { start: a, end: b, ..Default::default() })); }
        if add {
            let list = kept(&s);
            let one = list.len() == 1;
            for (i, (a, b)) in list.into_iter().enumerate() {
                let id = self.beats.beat.next_id();
                self.beats.beat.subs.push(Sub { id, name: if one { s.name.clone() } else { format!("{} {}", s.name, i + 1) }, file: s.file.clone(), kind: s.kind, start: a, end: if b >= len - 0.002 { 0.0 } else { b }, ..Default::default() });
            }
            self.toast("Added. Rename them in their settings");
        } else if !close { self.beats.slicer = Some(s); }
    }
}

fn axis_name(a: Axis) -> &'static str { match a { Axis::Tone => "Tone: dull to thin", Axis::Volume => "Volume: quiet to loud", Axis::Wobble => "Wobble: steady to shaky", Axis::Echo => "Echo: none to a lot" } }

/// The square on the left of every sound: filled is on, empty is off.
fn on_square(ui: &mut Ui, p: &Palette, q: Rect, id: impl std::hash::Hash, name: &str, color: Color32, on: &mut bool) {
    let r = ui.interact(q, ui.id().with(id), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    if r.clicked() { *on = !*on; }
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, format!("{name} on")));
    let hov = r.hovered() || r.has_focus();
    let round = CornerRadius::same(9);
    if *on { ui.painter().rect_filled(q, round, blend(p.raised, color, if hov { 0.68 } else { 0.55 })); }
    else { ui.painter().rect_stroke(q, round, Stroke::new(2.0_f32, if hov { p.muted } else { p.line }), StrokeKind::Inside); }
    r.on_hover_text(if *on { "On. Click to silence this sound" } else { "Off. Click to hear it again, still in time" });
}
/// The button with ready-made rhythms.
fn rhythms(ui: &mut Ui, p: &Palette, id: impl std::hash::Hash, now: u16) -> Option<u16> {
    let id = ui.id().with(id);
    let m = button(ui, p, "dots-three", "", Look::Quiet).on_hover_text("Ready-made rhythms");
    if m.clicked() { ui.memory_mut(|m| m.toggle_popup(id)); }
    let mut got = None;
    egui::popup_below_widget(ui, id, &m, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(170.0);
        for (n, st) in RHYTHMS { if ui.selectable_label(now == *st, *n).clicked() { got = Some(*st); } }
        ui.separator();
        if ui.selectable_label(now == 0, "No squares").clicked() { got = Some(0); }
    });
    got
}

fn sub_menu(ui: &mut Ui, p: &Palette, id: u32, todo: &mut Vec<Do>) {
    ui.set_width(170.0);
    for (ic, t, d) in [("sliders-horizontal", "Settings", Do::Open(id)), ("arrow-up", "Move up", Do::Move(id, -1)), ("arrow-down", "Move down", Do::Move(id, 1)), ("copy", "Copy", Do::Copy(id)), ("trash", "Delete", Do::Delete(id))] {
        if menu_item(ui, p, ic, t) { todo.push(d); ui.close_menu(); }
    }
}

/// The 2D pad: a point whose place is the pitch and one more thing.
fn pad(ui: &mut Ui, p: &Palette, area: Rect, s: &mut Sub, lit: bool, todo: &mut Vec<Do>) {
    let r = ui.interact(area, ui.id().with(("pad", s.id)), Sense::click_and_drag()).on_hover_cursor(CursorIcon::Crosshair);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Slider, true, format!("Pad of {}", s.name)));
    let bg = if p.dark { p.deep } else { p.raised };
    let paint = ui.painter().with_clip_rect(area);
    paint.rect_filled(area, CornerRadius::same(9), blend(bg, p.voice, if lit { 0.1 } else { 0.0 }));
    let inner = area.shrink(12.0);
    let to = |x: f32, y: f32| pos2(inner.center().x + x * inner.width() * 0.5, inner.center().y - y * inner.height() * 0.5);
    for i in -4..=4 {
        let k = i as f32 / 4.0;
        let c = blend(bg, p.text, if i == 0 { 0.22 } else { 0.07 });
        paint.vline(to(k, 0.0).x, area.y_range(), Stroke::new(1.0_f32, c));
        if i % 2 == 0 { paint.hline(area.x_range(), to(0.0, k).y, Stroke::new(1.0_f32, c)); }
    }
    let small = FontId::proportional(11.5);
    let (up, down) = match s.axis { Axis::Tone => ("thin", "dull"), Axis::Volume => ("loud", "quiet"), Axis::Wobble => ("shaky", "steady"), Axis::Echo => ("echo", "no echo") };
    paint.text(pos2(area.center().x + 5.0, area.top() + 3.0), Align2::LEFT_TOP, up, small.clone(), p.muted);
    paint.text(pos2(area.center().x + 5.0, area.bottom() - 3.0), Align2::LEFT_BOTTOM, down, small.clone(), p.muted);
    paint.text(pos2(area.left() + 6.0, area.center().y - 2.0), Align2::LEFT_BOTTOM, "low", small.clone(), p.muted);
    paint.text(pos2(area.right() - 6.0, area.center().y - 2.0), Align2::RIGHT_BOTTOM, "high", small, p.muted);
    // Touching the pad of a silent loop plays it for as long as it is held.
    let id = r.id.with("held");
    let held = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let down = r.is_pointer_button_down_on() && ui.input(|i| i.pointer.primary_down());
    if down && !held { ui.data_mut(|d| d.insert_temp(id, true)); if !lit { todo.push(Do::Hold(s.id, true)); } }
    if !down && held { ui.data_mut(|d| d.insert_temp(id, false)); todo.push(Do::Hold(s.id, false)); }
    if r.double_clicked() { (s.x, s.y) = (0.0, 0.0); }
    else if down { if let Some(q) = r.interact_pointer_pos().or(ui.input(|i| i.pointer.interact_pos())) {
        if r.dragged() || !held { s.x = ((q.x - inner.center().x) / (inner.width() * 0.5)).clamp(-1.0, 1.0); s.y = (-(q.y - inner.center().y) / (inner.height() * 0.5)).clamp(-1.0, 1.0); }
    } }
    let at = to(s.bend() / beats::BEND, s.y);
    paint.circle_filled(at, 22.0, p.voice.gamma_multiply(if lit { 0.3 } else { 0.12 }));
    paint.circle(at, 9.0, if lit { p.voice } else { blend(bg, p.voice, 0.75) }, Stroke::new(2.5_f32, p.text));
    let b = s.bend();
    let t = if b.abs() < 0.05 { "0".to_string() } else { format!("{b:+.0}") };
    paint.text(pos2(area.right() - 6.0, area.bottom() - 4.0), Align2::RIGHT_BOTTOM, t, FontId::new(12.5, theme::semi()), p.text);
}

/// The waveform with handles for start and end.
fn trim(ui: &mut Ui, p: &Palette, w: f32, wave: Option<&Wave>, start: &mut f32, end: &mut f32) {
    let (rect, r) = ui.allocate_exact_size(vec2(w, 66.0), Sense::click_and_drag());
    ui.painter().rect_filled(rect, CornerRadius::same(8), if p.dark { p.deep } else { p.raised });
    let Some(v) = wave else { ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Reading the sound...", FontId::proportional(13.0), p.faint); return };
    let len = v.len();
    let e = if *end <= 0.0 { len } else { end.min(len) };
    // A short piece of a long song would only be a line, so the picture moves in on it.
    let piece = (e - *start).max(0.02);
    let id = r.id.with("view");
    let (a, b) = match ui.data(|d| d.get_temp::<(f32, f32)>(id)).filter(|_| r.dragged() || r.is_pointer_button_down_on()) {
        Some(v) => v,
        None => { let s = (piece * 2.4).clamp(0.05_f32.min(len), len); let a = ((*start + e) * 0.5 - s * 0.5).clamp(0.0, len - s); ui.data_mut(|d| d.insert_temp(id, (a, a + s))); (a, a + s) }
    };
    let x = |t: f32| rect.left() + rect.width() * ((t - a) / (b - a)).clamp(0.0, 1.0);
    let n = (w / 2.0) as usize;
    for i in 0..n {
        let (t0, t1) = (a + (b - a) * i as f32 / n as f32, a + (b - a) * (i + 1) as f32 / n as f32);
        let h = (v.peak(t0, t1) * 29.0).max(0.6);
        let px = rect.left() + (i as f32 + 0.5) * 2.0;
        ui.painter().line_segment([pos2(px, rect.center().y - h), pos2(px, rect.center().y + h)], Stroke::new(1.3_f32, if t0 >= *start && t0 <= e { p.sound } else { p.line }));
    }
    let which = r.id.with("end");
    if r.drag_started() { if let Some(q) = ui.input(|i| i.pointer.press_origin()) { ui.data_mut(|d| d.insert_temp(which, (q.x - x(e)).abs() < (q.x - x(*start)).abs())); } }
    if r.dragged() { if let Some(q) = r.interact_pointer_pos() {
        let t = (a + (b - a) * (q.x - rect.left()) / rect.width()).clamp(0.0, len);
        if ui.data(|d| d.get_temp::<bool>(which)).unwrap_or(false) { *end = if t >= len - 0.004 { 0.0 } else { t.max(*start + 0.01) }; } else { *start = if t < 0.004 { 0.0 } else { t.min(e - 0.01).max(0.0) }; }
    } }
    for t in [*start, if *end <= 0.0 { len } else { *end }] {
        let px = x(t).clamp(rect.left() + 1.5, rect.right() - 1.5);
        ui.painter().vline(px, rect.y_range(), Stroke::new(2.0_f32, p.text));
        ui.painter().circle_filled(pos2(px, rect.top() + 7.0), 5.0, p.text);
    }
    r.on_hover_cursor(CursorIcon::ResizeHorizontal);
}
