//! Voice Changer: pick voices and stack them.

use super::theme::{self, blend};
use super::widgets::*;
use super::{App, HotkeyFor};
use crate::config::Pick;
use crate::engine::prep::PrepCmd;
use crate::engine::rt::RtCmd;
use crate::script::meta::{Entry, Key, NewEntry, Tags};
use crate::script::project::Part;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

enum Do { Pick(Key, bool), Preview(Vec<Key>), Edit(Key), Copy(Key), Delete(Key, String), Hotkey(Key), Show(usize), Move(usize, usize), Drop(usize) }

impl App {
    /// `add` stacks the voice on top; otherwise it replaces the others.
    pub fn pick_voice(&mut self, k: &Key, add: bool) {
        let s = &mut self.cfg.selected;
        if let Some(i) = s.iter().position(|x| x == k) {
            if add || s.len() == 1 { s.remove(i); } else { *s = vec![k.clone()]; }
        } else {
            if !add { s.clear(); }
            s.push(k.clone());
        }
        if !s.is_empty() { self.cfg.voices_on = true; }
    }

    pub fn voices_tab(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let mut todo = vec![];
        header(ui, "Voice Changer", |ui| {
            if button(ui, &p, "plus", "New", Look::Plain).on_hover_text("Write a new voice in Studio").clicked() { self.new_voice(); }
            if button(ui, &p, "download-simple", "Import", Look::Plain).on_hover_text("Add voices from .luau files").clicked() { self.pick_voices(ui.ctx()); }
            search(ui, &p, &mut self.voice_search, "Search voices", 210.0);
        });
        if self.io.ready && self.io.mic.open.is_none() {
            let t = match (&self.cfg.mic, &self.io.mic.problem) {
                (Pick::Off, _) | (_, None) => "Voxshift is in soundboard-only mode. Voices need a microphone, but Soundboard and Text to Speech work without one. You can still listen to every voice here.".to_string(),
                (_, Some(e)) if e.starts_with("no microphone") => "No microphone found. That's fine: Soundboard and Text to Speech work without one. You can still listen to every voice here.".into(),
                (_, Some(e)) => format!("Your microphone isn't working: {e}."),
            };
            if notice(ui, &p, "microphone-slash", p.speech, &t, Some("Open the soundboard")) { self.tab = super::Tab::Sounds; }
            ui.add_space(4.0);
        }
        self.old_notice(ui);
        let h = ui.available_height();
        ui.horizontal_top(|ui| {
            let side = 262.0;
            let w = ui.available_width() - side - 18.0;
            column(ui, vec2(w, h), |ui| self.voice_list(ui, w, h, &mut todo));
            ui.add_space(10.0);
            column(ui, vec2(side, h), |ui| self.mix_panel(ui, side, h, &mut todo));
        });
        for d in todo {
            match d {
                Do::Pick(k, add) => self.pick_voice(&k, add),
                Do::Preview(k) => {
                    if self.eng.shared.previewing.load(std::sync::atomic::Ordering::Relaxed) { let _ = self.eng.rt.send(RtCmd::StopAll); } else { let _ = self.eng.prep.send(PrepCmd::Preview(k)); }
                }
                Do::Edit(k) => self.start_edit(Part::Voices, &k),
                Do::Copy(k) => self.duplicate(Part::Voices, &k),
                Do::Delete(k, n) => self.delete(Part::Voices, &k, &n),
                Do::Hotkey(k) => self.record(HotkeyFor::Voice(k)),
                Do::Show(l) => self.show_in_studio(Part::Voices, l),
                Do::Move(a, b) => { let k = self.cfg.selected.remove(a); let b = if b > a { b - 1 } else { b }; let n = self.cfg.selected.len(); self.cfg.selected.insert(b.min(n), k); }
                Do::Drop(i) => { self.cfg.selected.remove(i); }
            }
        }
    }

    fn new_voice(&mut self) {
        let mut t = Tags::default();
        t.set("name", "My voice");
        t.set("description", "Made by me");
        t.set("category", "Mine");
        let e = NewEntry { tags: t, code: "function(Stream)\n\t-- Change the audio here. The list on the right shows every effect.\n\tStream = Engine.Pitch(Stream, 3)\n\treturn Stream\nend".into() };
        let mut line = 1;
        if self.change(Part::Voices, |s| { let (t, k) = crate::script::meta::add(s, &[e])?; line = crate::script::meta::read(&t)?.entries.iter().find(|e| e.key == k[0]).map_or(1, |e| e.line); Ok(t) }).is_some() {
            self.show_in_studio(Part::Voices, line);
        }
    }

    fn voice_list(&mut self, ui: &mut Ui, w: f32, h: f32, todo: &mut Vec<Do>) {
        let p = self.pal;
        let q = self.voice_search.trim().to_lowercase();
        let lib = self.lib.clone();
        let hits: Vec<&Entry> = lib.voices.iter().filter(|e| q.is_empty() || e.name().to_lowercase().contains(&q) || ["description", "category"].iter().any(|t| e.tags.get(t).is_some_and(|v| v.to_lowercase().contains(&q)))).collect();
        let mut groups: Vec<String> = vec![];
        for e in &hits { let g = e.tags.get("category").unwrap_or("Other").to_string(); if !groups.contains(&g) { groups.push(g); } }
        egui::ScrollArea::vertical().max_height(h).auto_shrink(false).show(ui, |ui| {
            ui.set_width(w - 8.0);
            if hits.is_empty() {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| ui.label(RichText::new(if q.is_empty() { "This project has no voices yet. Press New or Import.".into() } else { format!("No voice matches \"{}\".", self.voice_search) }).color(p.muted)));
            }
            let cols = ((w - 8.0) / 236.0).floor().max(1.0);
            let gap = 8.0;
            let cw = ((w - 8.0) - gap * (cols - 1.0)) / cols;
            for g in groups {
                ui.label(RichText::new(&g).font(FontId::new(16.0, theme::semi())).color(p.muted));
                let list: Vec<&&Entry> = hits.iter().filter(|e| e.tags.get("category").unwrap_or("Other") == g).collect();
                for row in list.chunks(cols as usize) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(gap, gap);
                        for e in row { self.voice_tile(ui, e, cw, todo); }
                    });
                }
                ui.add_space(10.0);
            }
            ui.add_space(12.0);
        });
    }

    fn voice_tile(&self, ui: &mut Ui, e: &Entry, w: f32, todo: &mut Vec<Do>) {
        let p = self.pal;
        let place = self.cfg.selected.iter().position(|k| *k == e.key);
        let (rect, r) = ui.allocate_exact_size(vec2(w, 58.0), Sense::click());
        let name = e.name();
        r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, place.is_some(), &name));
        let hov = ui.rect_contains_pointer(rect);
        let h = ui.ctx().animate_bool(r.id.with("h"), hov);
        let a = ui.ctx().animate_bool(r.id.with("a"), place.is_some());
        let live = if self.cfg.voices_on { p.voice } else { blend(p.panel, p.voice, 0.55) };
        let bg = blend(blend(p.panel, p.raised, h), live, a);
        ui.painter().rect_filled(rect, CornerRadius::same(9), bg);
        if r.has_focus() { ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::same(11), Stroke::new(2.0_f32, p.speech), StrokeKind::Outside); }
        let (fg, sub) = (blend(p.text, p.on_color, a), blend(p.muted, p.on_color, a));
        match self.entry_pic(&e.tags) {
            Some(t) => super::pics::paint(ui, &t, Rect::from_center_size(pos2(rect.left() + 28.0, rect.center().y), Vec2::splat(38.0)), 9, Color32::WHITE),
            None => draw_icon(ui, pos2(rect.left() + 28.0, rect.center().y), e.tags.get("icon").filter(|i| has_icon(i)).unwrap_or("waveform"), 26.0, place.is_some(), blend(p.voice, p.on_color, a)),
        }
        let key = e.tags.get("hotkey");
        let right = if hov { 64.0 } else if place.is_some() && self.cfg.selected.len() > 1 { 34.0 } else if key.is_some() { 54.0 } else { 10.0 };
        let tw = w - 54.0 - right;
        let n = fit(ui, &name, FontId::new(15.5, theme::semi()), fg, tw);
        let d = fit(ui, e.tags.get("description").unwrap_or(""), FontId::proportional(12.5), sub, tw);
        ui.painter().galley(pos2(rect.left() + 54.0, rect.center().y - 19.0), n, fg);
        ui.painter().galley(pos2(rect.left() + 54.0, rect.center().y + 1.0), d, sub);
        let mut inner = false;
        if hov {
            // Small buttons that appear while pointing at a voice.
            for (i, (ic, t)) in [("play", "Listen to it"), (if place.is_some() { "minus" } else { "plus" }, if place.is_some() { "Take it out of the mix" } else { "Stack it on top of the others" })].into_iter().enumerate() {
                let b = Rect::from_center_size(pos2(rect.right() - 48.0 + i as f32 * 28.0, rect.center().y), Vec2::splat(26.0));
                let br = ui.interact(b, r.id.with(ic), Sense::click()).on_hover_text(t).on_hover_cursor(CursorIcon::PointingHand);
                if br.hovered() { ui.painter().circle_filled(b.center(), 13.0, if a > 0.5 { p.on_color.gamma_multiply(0.18) } else { p.line }); }
                draw_icon(ui, b.center(), ic, 16.0, i == 0, fg);
                inner |= br.hovered();
                if br.clicked() { todo.push(if i == 0 { Do::Preview(vec![e.key.clone()]) } else { Do::Pick(e.key.clone(), true) }); }
            }
        } else if let Some(i) = place.filter(|_| self.cfg.selected.len() > 1) {
            let c = pos2(rect.right() - 20.0, rect.center().y);
            ui.painter().circle_filled(c, 11.0, p.on_color);
            ui.painter().text(c, Align2::CENTER_CENTER, i + 1, FontId::new(13.0, theme::bold()), if p.dark { p.voice } else { Color32::WHITE });
        } else if let Some(k) = key {
            keycap(ui, pos2(rect.right() - 10.0, rect.center().y - 9.0), k, &p, sub);
        }
        if r.clicked() && !inner { todo.push(Do::Pick(e.key.clone(), ui.input(|i| i.modifiers.ctrl || i.modifiers.shift))); }
        r.on_hover_cursor(CursorIcon::PointingHand).context_menu(|ui| {
            ui.set_width(190.0);
            for (ic, t, d) in [("play", "Listen", Do::Preview(vec![e.key.clone()])), ("pencil-simple", "Edit name and icon", Do::Edit(e.key.clone())), ("keyboard", "Set hotkey", Do::Hotkey(e.key.clone())), ("code", "Open in Studio", Do::Show(e.line)), ("copy", "Duplicate", Do::Copy(e.key.clone())), ("trash", "Delete", Do::Delete(e.key.clone(), e.name()))] {
                if menu_item(ui, &p, ic, t) { todo.push(d); ui.close_menu(); }
            }
        });
    }

    /// The chosen voices, in the order they are applied.
    fn mix_panel(&mut self, ui: &mut Ui, w: f32, h: f32, todo: &mut Vec<Do>) {
        let p = self.pal;
        let lib = self.lib.clone();
        egui::Frame::new().fill(p.panel).corner_radius(12).inner_margin(14).show(ui, |ui| {
            ui.set_width(w - 28.0);
            ui.set_height((h - 44.0).max(200.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new("Your mix").font(FontId::new(18.0, theme::bold())));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| toggle(ui, &p, &mut self.cfg.voices_on, p.voice).on_hover_text("Turn the voice changer on or off"));
            });
            let sel = self.cfg.selected.clone();
            if sel.is_empty() {
                ui.add_space(8.0);
                ui.add(egui::Label::new(RichText::new("You sound like yourself. Click a voice to use it. Click + on a second voice to stack it on top.").color(p.muted)).wrap());
                return;
            }
            ui.label(RichText::new(if sel.len() == 1 { "Click + on another voice to stack it on top." } else { "Applied from top to bottom. Drag to change the order." }).color(p.muted).small());
            ui.add_space(2.0);
            let alpha = if self.cfg.voices_on { 1.0 } else { 0.5 };
            egui::ScrollArea::vertical().max_height(ui.available_height() - 46.0).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                let mut target = None;
                for (i, k) in sel.iter().enumerate() {
                    let Some(e) = lib.voices.iter().find(|e| e.key == *k) else { continue };
                    let id = egui::Id::new(("mix", k));
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                    let r = ui.interact(rect, id, Sense::click_and_drag());
                    let drag = r.dragged();
                    let off = if drag { r.interact_pointer_pos().map_or(0.0, |q| q.y - rect.center().y) } else { 0.0 };
                    if (drag || r.drag_stopped()) && sel.len() > 1 {
                        let y = r.interact_pointer_pos().map_or(rect.center().y, |q| q.y);
                        let to = (i as f32 + (y - rect.center().y) / 50.0 + 0.5).floor().clamp(0.0, sel.len() as f32 - 1.0) as usize;
                        if r.drag_stopped() && to != i { todo.push(Do::Move(i, if to > i { to + 1 } else { to })); }
                        if drag { target = Some((to, to > i, rect.top() + (to as f32 - i as f32) * 50.0)); }
                    }
                    let layer = if drag { ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, id)) } else { ui.painter().clone() };
                    let rect = rect.translate(vec2(0.0, off));
                    layer.rect_filled(rect, CornerRadius::same(8), if r.hovered() || drag { p.hover } else { p.raised });
                    layer.rect_filled(Rect::from_min_size(rect.min, vec2(4.0, rect.height())), CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, p.voice.gamma_multiply(alpha));
                    layer.text(pos2(rect.left() + 26.0, rect.center().y), Align2::CENTER_CENTER, icon(e.tags.get("icon").unwrap_or("waveform")), FontId::new(20.0, theme::icons()), p.voice.gamma_multiply(alpha));
                    layer.galley(pos2(rect.left() + 46.0, rect.center().y - 9.0), fit(ui, &e.name(), FontId::new(15.0, theme::semi()), p.text, rect.width() - 80.0), p.text);
                    let x = Rect::from_center_size(pos2(rect.right() - 18.0, rect.center().y), Vec2::splat(26.0));
                    let xr = ui.interact(x, id.with("x"), Sense::click()).on_hover_text("Remove").on_hover_cursor(CursorIcon::PointingHand);
                    layer.text(x.center(), Align2::CENTER_CENTER, icon("x"), FontId::new(14.0, theme::icons()), if xr.hovered() { p.text } else { p.muted });
                    if xr.clicked() { todo.push(Do::Drop(i)); }
                    r.on_hover_cursor(CursorIcon::Grab);
                }
                if let Some((_, after, y)) = target {
                    let y = if after { y + 47.0 } else { y - 3.0 };
                    ui.painter().hline(ui.max_rect().x_range(), y, Stroke::new(2.0_f32, p.text));
                }
            });
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                let on = self.eng.shared.previewing.load(std::sync::atomic::Ordering::Relaxed);
                ui.horizontal(|ui| {
                    if button(ui, &p, if on { "stop" } else { "play" }, if on { "Stop" } else { "Listen" }, if on { Look::Stop } else { Look::Plain }).on_hover_text("Hear this mix on a sample sentence. Only you hear it").clicked() { todo.push(Do::Preview(sel.clone())); }
                    if button(ui, &p, "", "Clear", Look::Quiet).clicked() { self.cfg.selected.clear(); }
                });
            });
        });
    }
}

pub fn menu_item(ui: &mut Ui, p: &theme::Palette, ic: &str, label: &str) -> bool {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
    if r.hovered() { ui.painter().rect_filled(rect, CornerRadius::same(5), p.hover); }
    let c = if ic == "trash" { p.bad } else { p.text };
    draw_icon(ui, pos2(rect.left() + 16.0, rect.center().y), ic, 17.0, false, c);
    ui.painter().text(pos2(rect.left() + 33.0, rect.center().y), Align2::LEFT_CENTER, label, FontId::proportional(14.5), c);
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}
