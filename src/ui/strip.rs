//! The signal strip at the bottom: what is coming in, what is going out.

use super::theme::{self, blend};
use super::widgets::*;
use super::{App, SettingsPage, Tab};
use crate::config::Pick;
use crate::engine::rt::RtCmd;
use crate::engine::io::other_end;
use egui::{pos2, vec2, Color32, CornerRadius, CursorIcon, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui};
use std::collections::VecDeque;

/// Recent levels, newest last.
#[derive(Default)]
pub struct Tape { pub voice: VecDeque<f32>, pub sounds: VecDeque<f32>, pub speech: VecDeque<f32>, pub mic: f32, pub head: f32, pub vmic: f32, pub load: f32 }
const KEEP: usize = 260;
/// Width of one output with its mute button.
const OUT: f32 = 212.0;
/// Free space between the tape and the outputs.
const TAPE_GAP: f32 = 18.0;

impl App {
    /// Reads the meters once per frame.
    pub fn read_meters(&mut self) {
        let m = &self.eng.shared.meters;
        let t = &mut self.tape;
        for (q, v) in [(&mut t.voice, m.voice.take()), (&mut t.sounds, m.sounds.take()), (&mut t.speech, m.speech.take())] {
            q.push_back(v.min(1.0));
            while q.len() > KEEP { q.pop_front(); }
        }
        let fall = |old: f32, new: f32| new.min(1.0).max(old * 0.86);
        t.mic = fall(t.mic, m.mic.take());
        t.head = fall(t.head, m.headphones.take());
        t.vmic = fall(t.vmic, m.virtual_mic.take());
        t.load += (m.load.take() - t.load) * 0.05;
    }

    pub fn strip(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let io = self.io.clone();
        let full = ui.max_rect();
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(full.shrink2(vec2(12.0, 8.0))).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            // Inputs
            let has_mic = io.mic.open.is_some();
            let (ic, tip) = if !has_mic { ("microphone-slash", if self.cfg.mic == crate::config::Pick::Off { "Soundboard only. Click to choose a microphone" } else { "No microphone. Click to choose one" }) } else if self.cfg.mic_on { ("microphone", "Mute your microphone") } else { ("microphone-slash", "Microphone is muted. Click to unmute") };
            if self.round(ui, ic, has_mic && self.cfg.mic_on, p.voice, tip, Some(self.tape.mic)).clicked() {
                if has_mic { self.cfg.mic_on = !self.cfg.mic_on; } else { self.tab = Tab::Settings; self.page = SettingsPage::Audio; }
            }
            if self.round(ui, "magic-wand", self.cfg.voices_on, p.voice, if self.cfg.voices_on { "Voice changer is on" } else { "Voice changer is off" }, None).clicked() { self.cfg.voices_on = !self.cfg.voices_on; }
            if self.round(ui, "ear", self.cfg.hear_myself, p.voice, if self.cfg.hear_myself { "You hear yourself. Click to stop" } else { "Hear yourself" }, None).clicked() { self.cfg.hear_myself = !self.cfg.hear_myself; }
            let busy = !self.playing.is_empty() || self.eng.shared.previewing.load(std::sync::atomic::Ordering::Relaxed);
            if self.stop_round(ui, busy).clicked() { let _ = self.eng.rt.send(RtCmd::StopAll); }
            ui.add_space(6.0);

            // Outputs take a fixed space on the right; the tape gets the rest, with a gap to them.
            // Too little room left? Then there is no tape, so it never runs under the outputs.
            let w = ui.available_width() - (2.0 * OUT + ui.spacing().item_spacing.x) - TAPE_GAP;
            if w >= 40.0 {
                let (rect, _) = ui.allocate_exact_size(vec2(w, 48.0), Sense::hover());
                self.draw_tape(ui, rect);
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let v = &io.virtual_mic;
                let cable = v.open.as_deref().map(|n| short(&other_end(n)));
                self.out(ui, "broadcast", "Others hear", cable.clone(), self.tape.vmic, true, &match (&cable, &v.problem) {
                    (Some(n), _) => format!("In Discord or your game, choose \"{n}\" as the microphone.\nDrag to change how loud others hear you."),
                    (None, Some(e)) => format!("Others can't hear Voxshift yet: {e}. Click for help."),
                    _ => "Switched off in settings.".into(),
                });
                self.out(ui, "headphones", "You hear", io.headphones.open.as_deref().map(short), self.tape.head, false, &match (&io.headphones.open, &io.headphones.problem) {
                    (Some(n), _) => format!("{n}\nDrag to change how loud it is for you."),
                    (None, Some(e)) => format!("You can't hear Voxshift: {e}."),
                    _ => "Switched off in settings.".into(),
                });
            });
        });
    }

    /// Stops everything. Next to the other round buttons.
    fn stop_round(&self, ui: &mut Ui, busy: bool) -> egui::Response {
        let p = self.pal;
        let (rect, r) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::click());
        let k = p.skin(p.stop, ui.ctx().animate_bool(r.id, r.hovered()));
        let t = ui.ctx().animate_bool(r.id.with("on"), busy);
        ui.painter().circle_filled(rect.center(), 18.0, blend(blend(p.deep, k.bg, 0.72), k.bg, t));
        if let Some(e) = k.edge { ui.painter().circle_stroke(rect.center(), 17.5, Stroke::new(1.5_f32, e)); }
        draw_icon(ui, rect.center(), "stop", 19.0, true, k.fg);
        if r.has_focus() { ui.painter().circle_stroke(rect.center(), 21.0, Stroke::new(2.0_f32, p.speech)); }
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Stop all"));
        r.on_hover_text("Stop all sounds and speech").on_hover_cursor(CursorIcon::PointingHand)
    }

    fn round(&self, ui: &mut Ui, ic: &str, on: bool, color: Color32, tip: &str, level: Option<f32>) -> egui::Response {
        let p = self.pal;
        let (rect, r) = ui.allocate_exact_size(vec2(42.0, 42.0), Sense::click());
        let h = ui.ctx().animate_bool(r.id, r.hovered());
        let c = rect.center();
        if let Some(l) = level.filter(|_| on) { ui.painter().circle_filled(c, 18.0 + 5.0 * l.sqrt(), color.gamma_multiply(0.28)); }
        ui.painter().circle_filled(c, 18.0, if on { blend(color, p.text, h * 0.2) } else { blend(p.panel, p.hover, h) });
        draw_icon(ui, c, ic, 20.0, on, if on { p.on_color } else { blend(p.muted, p.text, h) });
        if r.has_focus() { ui.painter().circle_stroke(c, 21.0, Stroke::new(2.0_f32, p.speech)); }
        r.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand)
    }

    /// One output: name, level, volume and a mute button that hangs on its side.
    fn out(&mut self, ui: &mut Ui, ic: &str, title: &str, name: Option<String>, level: f32, mic: bool, tip: &str) {
        let p = self.pal;
        let (all, _) = ui.allocate_exact_size(vec2(OUT, 48.0), Sense::hover());
        let rect = Rect::from_min_max(all.min, pos2(all.right() - 38.0, all.bottom()));
        let id = ui.id().with(title);
        let r = ui.interact(rect, id, Sense::click_and_drag());
        let ok = name.is_some();
        ui.painter().rect_filled(rect, CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, if r.hovered() { p.raised } else { p.panel });
        let bar = Rect::from_min_max(pos2(rect.left() + 34.0, rect.bottom() - 12.0), pos2(rect.right() - 10.0, rect.bottom() - 8.0));
        {
            let (vol, last) = if mic { (&mut self.cfg.virtual_mic_volume, &mut self.cfg.virtual_mic_last) } else { (&mut self.cfg.headphone_volume, &mut self.cfg.headphone_last) };
            if ok {
                if r.dragged() || r.drag_started() { if let Some(q) = r.interact_pointer_pos() { *vol = (((q.x - bar.left()) / bar.width()).clamp(0.0, 1.0) * 150.0).round() / 100.0; } }
                if r.double_clicked() { *vol = 1.0; }
            }
            // Mute: down to 0, and back to where it was.
            let off = *vol <= 0.0;
            let side = Rect::from_min_max(pos2(rect.right() + 1.0, all.top()), all.max);
            let (ic, tip) = match (mic, off) { (true, false) => ("microphone", "Mute: others hear nothing from Voxshift"), (true, true) => ("microphone-slash", "Muted for others. Click to turn it back on"), (false, false) => ("speaker-high", "Mute: you hear nothing from Voxshift"), (false, true) => ("speaker-slash", "Muted for you. Click to turn it back on") };
            if super::slide::side_button(ui, &p, side, id.with("mute"), ic, off, tip).clicked() {
                if off { *vol = if *last > 0.0 { *last } else { 1.0 }; } else { *last = *vol; *vol = 0.0; }
            }
        }
        if !ok && r.clicked() { self.tab = Tab::Settings; self.page = SettingsPage::Audio; }
        draw_icon(ui, pos2(rect.left() + 18.0, rect.center().y - 4.0), ic, 18.0, false, if ok { p.text } else { p.faint });
        let w = rect.width() - if ok { 98.0 } else { 44.0 };
        ui.painter().galley(pos2(rect.left() + 34.0, rect.top() + 4.0), fit(ui, title, FontId::new(12.0, theme::semi()), p.muted, w), p.muted);
        ui.painter().galley(pos2(rect.left() + 34.0, rect.top() + 17.0), fit(ui, name.as_deref().unwrap_or("Not connected"), FontId::new(13.0, theme::semi()), if ok { p.text } else { p.bad }, w), p.text);
        let vol = if mic { &mut self.cfg.virtual_mic_volume } else { &mut self.cfg.headphone_volume };
        if ok {
            let mut v = (*vol * 100.0).round();
            let bx = Rect::from_min_size(pos2(rect.right() - 58.0, rect.top() + 6.0), vec2(50.0, 22.0));
            if super::slide::value_box(ui, &p, bx, id.with("box"), &mut v, 0.0, 150.0, 0, "%", true) { *vol = v / 100.0; }
            let vol = *vol;
            ui.painter().rect_filled(bar, CornerRadius::same(2), p.hover);
            let mut l = bar;
            l.set_width(bar.width() * (level.sqrt()).min(1.0) * (vol / 1.5).min(1.0).max(0.02));
            let mut v = bar;
            v.set_width(bar.width() * vol / 1.5);
            ui.painter().rect_filled(v, CornerRadius::same(2), p.faint);
            if level > 0.002 { ui.painter().rect_filled(l, CornerRadius::same(2), p.good); }
            ui.painter().circle_filled(pos2(v.right(), bar.center().y), 5.0, if vol <= 0.0 { p.stop_color() } else { p.text });
        }
        // The number box moves the layout's cursor. Put it back, or the next output overlaps this one.
        ui.advance_cursor_after_rect(all);
        if !r.dragged() { r.on_hover_text(tip).on_hover_cursor(if ok { CursorIcon::ResizeHorizontal } else { CursorIcon::PointingHand }); }
    }

    /// Voice, sounds and speech drawn on top of each other, newest on the right.
    fn draw_tape(&self, ui: &Ui, rect: Rect) {
        let p = self.pal;
        let mid = rect.center().y;
        let paint = ui.painter().with_clip_rect(rect);
        let gap = 5.0;
        let n = (rect.width() / gap) as usize;
        let at = |q: &VecDeque<f32>, back: usize| q.len().checked_sub(1 + back).map_or(0.0, |i| q[i]);
        let mut dots = vec![];
        for i in 0..n {
            let x = rect.right() - 2.0 - i as f32 * gap;
            let old = 1.0 - 0.75 * i as f32 / n as f32;
            let mut parts = [(at(&self.tape.voice, i), p.voice), (at(&self.tape.sounds, i), p.sound), (at(&self.tape.speech, i), p.speech)];
            if parts.iter().all(|(v, _)| *v < 0.004) {
                dots.push(Shape::circle_filled(pos2(x, mid), 1.0, p.line));
                continue;
            }
            // Loudest first, so quieter sources stay visible in front.
            parts.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (v, c) in parts {
                if v < 0.004 { continue; }
                let h = (v.sqrt() * 21.0).max(1.0);
                dots.push(Shape::line_segment([pos2(x, mid - h), pos2(x, mid + h)], Stroke::new(3.0_f32, blend(p.deep, c, old))));
            }
        }
        paint.extend(dots);
        if self.tape.voice.iter().chain(&self.tape.sounds).chain(&self.tape.speech).all(|v| *v < 0.004) {
            let t = if self.io.mic.open.is_some() { "Say something or play a sound" } else { "Play a sound or type something to say" };
            let g = ui.painter().layout_no_wrap(t.into(), FontId::proportional(13.0), p.faint);
            let r = Rect::from_center_size(rect.center(), g.size() + vec2(20.0, 4.0));
            if r.width() < rect.width() {
                paint.rect_filled(r, CornerRadius::ZERO, p.deep);
                paint.galley(Pos2::new(r.left() + 10.0, r.top() + 2.0), g, p.faint);
            }
        }
    }

    /// A Mac app has no installer pages, so Voxshift asks for BlackHole itself. It only links to it.
    pub fn cable_box(&mut self, ctx: &egui::Context) {
        if !cfg!(target_os = "macos") || !self.cfg.ask_cable || !self.io.ready || self.cfg.virtual_mic == Pick::Off || self.updates.busy() { return; }
        if self.io.virtual_mic.open.is_some() { return; }
        let p = self.pal;
        let mut no = false;
        let m = dialog(ctx, "cable").show(ctx, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new("Let others hear you").font(FontId::new(20.0, theme::bold())));
            cable_steps(ui, &p);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                if button(ui, &p, "download-simple", CABLE.2, Look::Confirm).clicked() { ctx.open_url(egui::OpenUrl::new_tab(CABLE.3)); }
                if button(ui, &p, "arrow-clockwise", "Look again", Look::Plain).clicked() { let _ = self.eng.io.send(crate::engine::io::IoCmd::Refresh); }
                no = button(ui, &p, "x", "Not now", Look::Outline).on_hover_text("You find this again in Settings, Audio").clicked();
            });
        });
        if no || m.should_close() { self.cfg.ask_cable = false; self.toast("You find this again in Settings, Audio"); }
    }

    /// Explains how to get heard by other people.
    pub fn cable_help(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let c = self.io.virtual_mic.open.clone();
        egui::Frame::new().fill(p.panel).corner_radius(10).inner_margin(16).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(n) = c {
                ui.label(RichText::new("Others can hear you").font(FontId::new(17.0, theme::semi())));
                ui.add(egui::Label::new(RichText::new(format!("In Discord, OBS or your game, choose \"{}\" as the microphone. Leave your headphones as they are.", other_end(&n))).color(p.muted)).wrap());
                return;
            }
            ui.label(RichText::new("One step left before others can hear you").font(FontId::new(17.0, theme::semi())));
            cable_steps(ui, &p);
            ui.horizontal(|ui| {
                if button(ui, &p, "download-simple", CABLE.2, Look::Fill(p.voice)).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(CABLE.3)); }
                if button(ui, &p, "arrow-clockwise", "Look again", Look::Plain).clicked() { let _ = self.eng.io.send(crate::engine::io::IoCmd::Refresh); }
            });
        });
    }
}

/// Why a virtual mic is needed and how to get one.
fn cable_steps(ui: &mut Ui, p: &theme::Palette) {
    ui.add(egui::Label::new(RichText::new(CABLE.0).color(p.muted)).wrap());
    for (i, t) in CABLE.1.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}.", i + 1)).color(p.voice).font(FontId::new(15.0, theme::bold())));
            ui.add(egui::Label::new(*t).wrap());
        });
    }
}

/// "CABLE Output (VB-Audio Virtual Cable)" becomes "CABLE Output".
fn short(n: &str) -> String { n.split(" (").next().unwrap_or(n).to_string() }

/// How to get a virtual mic: why, steps, button and its link.
#[cfg(windows)]
const CABLE: (&str, [&str; 3], &str, &str) = ("Voxshift needs a virtual cable to act as your microphone in other apps. VB-CABLE is free and works well. Voxshift finds it by itself.",
    ["Download VB-CABLE and extract the zip file.", "Right-click VBCABLE_Setup_x64 (not VBCABLE_Setup) and choose \"Run as administrator\". Restart your PC.", "In Discord or your game, choose \"CABLE Output\" as the microphone."],
    "Get VB-CABLE", "https://vb-audio.com/Cable/");
#[cfg(target_os = "macos")]
const CABLE: (&str, [&str; 3], &str, &str) = ("Voxshift needs a virtual cable to act as your microphone in other apps. BlackHole 2ch works well, and Voxshift finds it by itself.",
    ["Download BlackHole 2ch and run its installer. To get it for free, choose \"I can't afford to donate\" on its page.", "Press Look again. If it isn't found, restart your Mac.", "In Discord or your game, choose \"BlackHole 2ch\" as the microphone."],
    "Get BlackHole", "https://existential.audio/blackhole/");
#[cfg(not(any(windows, target_os = "macos")))]
const CABLE: (&str, [&str; 3], &str, &str) = ("On Linux, Voxshift makes its own virtual mic. It needs the small programs pactl and pacat for that, and they are missing here.",
    ["Install the package pulseaudio-utils. On Arch it is called libpulse.", "Press Look again.", "In Discord or your game, choose \"Voxshift\" as the microphone."],
    "About the package", "https://pkgs.org/search/?q=pulseaudio-utils");
