//! Soundboard: tiles to play, and a side panel with everything about one sound.

use super::groups::{group_of, name_menu, sub_menu};
use super::pics::{self, Pic};
use super::slide::{percent, slide};
use super::theme::{self, blend};
use super::voices::menu_item;
use super::widgets::*;
use super::{App, HotkeyFor, Picked};
use crate::config::Pick;
use crate::engine::rt::RtCmd;
use crate::engine::{Kind, Now};
use crate::script::meta::{Entry, Key, Tags};
use crate::script::project::Part;
use crate::sound_opts::{Again, Output, SoundOpts, Voices};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct Board {
    pub search: String,
    /// The category that is shown. `None` shows all of the group.
    pub category: Option<String>,
    /// Sounds that are selected with Ctrl or Shift.
    pub marked: Vec<Key>,
    pub panel: Option<Panel>,
}
/// The sound shown in the side panel, with changes that are not saved yet.
pub struct Panel {
    pub key: Key,
    pub tags: Tags,
    /// The tags as they are in the file. What differs is not saved yet.
    base: Tags,
    /// Exactly what was typed, with spaces at the end.
    name: String,
    about: String,
    /// "Choose" was picked, but no voice yet.
    choose: bool,
    changed: Option<Instant>,
    wave: Option<(Arc<Vec<f32>>, f32)>,
    wave_for: Option<PathBuf>,
}

pub enum Do {
    // Several at once.
    Mark(Key), MarkTo(Key, Vec<Key>), Unmark, DeleteMany(Vec<Key>), ManyToGroup(Vec<Key>, String), ManyToCategory(Vec<Key>, String),
    Play(Key, bool), Open(Key), Copy(Key), Delete(Key, String), Hotkey(Key), Show(usize), Star(Key, bool),
    // Groups and categories. `true` means a category.
    Enter(String), ToGroup(Key, String), ToCategory(Key, String), New(bool, Option<Key>), Rename(bool, String), Shift(bool, String, i32), DropGroup(String), DropCategory(String), Fold(String),
}

const STAR: &str = "Favourites";

impl App {
    /// The picture or icon of a sound or voice.
    pub fn entry_pic(&self, t: &Tags) -> Option<egui::TextureHandle> {
        let dir = self.lib.dir.as_ref()?;
        match t.get("icon") {
            Some(i) if is_path(i) => self.pics.get(&Pic::File(dir.join(i))),
            Some(_) => None,
            None => self.pics.get(&Pic::Inside(dir.join(t.get("file")?))),
        }
    }

    /// Opens the side panel for a sound.
    fn open_panel(&mut self, key: &Key) {
        self.flush_panel();
        self.board.panel = self.lib.sounds.iter().find(|e| e.key == *key).map(|e| Panel { key: key.clone(), tags: e.tags.clone(), base: e.tags.clone(), name: e.tags.get("name").unwrap_or("").into(), about: e.tags.get("description").unwrap_or("").into(), choose: false, changed: None, wave: None, wave_for: None });
    }
    /// Saves waiting changes from the side panel.
    pub fn flush_panel(&mut self) {
        let Some(p) = &mut self.board.panel else { return };
        if p.changed.take().is_none() { return; }
        // Only what was changed here, so nothing else is put back to an older state.
        let k = p.key.clone();
        let names = p.tags.0.iter().chain(&p.base.0).map(|x| x.0.clone()).collect::<std::collections::BTreeSet<_>>();
        let diff: Vec<(String, String)> = p.tags.0.iter().map(|x| x.0.clone()).chain(names).filter(|n| p.tags.get(n) != p.base.get(n)).map(|n| { let v = p.tags.get(&n).unwrap_or("").to_string(); (n, v) }).collect();
        if diff.is_empty() { return; }
        self.change(Part::Sounds, |s| crate::script::meta::edit_tags(s, &k, |x| for (n, v) in &diff { x.set(n, v); }));
    }
    /// Takes over what is new in the file, but never what is being edited here.
    pub fn merge_panel(&mut self) {
        let Some(p) = &mut self.board.panel else { return };
        let Some(e) = self.lib.sounds.iter().find(|e| e.key == p.key) else { if self.lib.error.is_none() { self.board.panel = None; } return };
        let names: std::collections::BTreeSet<String> = e.tags.0.iter().chain(&p.base.0).map(|x| x.0.clone()).collect();
        for n in names {
            let new = e.tags.get(&n).unwrap_or("");
            if p.tags.get(&n) != p.base.get(&n) || p.tags.get(&n).unwrap_or("") == new { continue; }
            p.tags.set(&n, new);
            if n == "name" { p.name = new.into(); }
            if n == "description" { p.about = new.into(); }
        }
        p.base = e.tags.clone();
    }
    /// Saves the panel a moment after the last change.
    pub fn tend_panel(&mut self, ctx: &egui::Context) {
        if let Some(t) = self.board.panel.as_ref().and_then(|p| p.changed) {
            if t.elapsed() > Duration::from_millis(450) && !ctx.input(|i| i.pointer.any_down()) { self.flush_panel(); } else { ctx.request_repaint_after(Duration::from_millis(120)); }
        }
    }
    pub fn got_wave(&mut self, f: PathBuf, w: Arc<Vec<f32>>, s: f32) {
        if let Some(p) = &mut self.board.panel { if p.wave_for.as_ref() == Some(&f) { p.wave = Some((w, s)); } }
    }

    pub fn sounds_tab(&mut self, ui: &mut Ui) {
        let p = self.pal;
        header(ui, "Soundboard", |ui| {
            let tight = ui.available_width() < 840.0;
            if button(ui, &p, "stop", "Stop all", Look::Stop).on_hover_text(if self.cfg.hk_stop.is_empty() { "Silence everything at once. You can give this a hotkey in settings".into() } else { format!("Silence everything at once ({})", self.cfg.hk_stop) }).clicked() { let _ = self.eng.rt.send(RtCmd::StopAll); }
            if button(ui, &p, "plus", "Add sounds", Look::Fill(p.sound)).clicked() { self.pick_sounds(ui.ctx()); }
            if button(ui, &p, "globe-hemisphere-west", if tight { "" } else { "Find more" }, Look::Plain).on_hover_text("Search the catalog for new sounds").clicked() { self.tab = super::Tab::Catalog; }
            search(ui, &p, &mut self.board.search, if self.cfg.open_group.is_some() { "Search this group" } else { "Search all sounds" }, if tight { 130.0 } else { 200.0 });
            ui.add_space(6.0);
            percent(ui, &p, slide(&p, 0.0, 150.0).width(if tight { 150.0 } else { 206.0 }).color(p.sound).home(80.0).name("Soundboard volume"), &mut self.cfg.sound_volume).on_hover_text("Volume of the whole soundboard");
            if !tight { ui.label(RichText::new(icon("speaker-high")).font(FontId::new(19.0, theme::icons())).color(p.muted)); }
        });
        self.old_notice(ui);
        self.transport(ui);
        ui.add_space(8.0);
        if self.io.ready && self.io.virtual_mic.open.is_none() && self.cfg.virtual_mic != Pick::Off && notice(ui, &p, "broadcast", p.sound, "Only you can hear these right now. To play them for others, Voxshift needs a virtual cable.", Some("Show me how")) {
            self.tab = super::Tab::Settings;
            self.page = super::SettingsPage::Audio;
        }
        ui.add_space(4.0);
        let h = ui.available_height();
        if self.open_group().is_none() && self.board.panel.is_some() { self.flush_panel(); self.board.panel = None; }
        let side = if self.board.panel.is_some() { 330.0 } else { 0.0 };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let w = ui.available_width() - side - if side > 0.0 { 16.0 } else { 0.0 };
            column(ui, vec2(w, h), |ui| self.board_list(ui, w));
            if side > 0.0 {
                ui.add_space(16.0);
                column(ui, vec2(side, h), |ui| self.side_panel(ui, side, h));
            }
        });
    }

    /// What is playing now, each with its own pause and stop.
    fn transport(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let w = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(vec2(w, 56.0), Sense::hover());
        ui.painter().rect_filled(rect, CornerRadius::same(12), p.panel);
        let now: Vec<Now> = self.playing.iter().filter(|n| n.kind != Kind::Catalog).cloned().collect();
        let on = !now.is_empty();
        // What is playing.
        let mut x = rect.left() + 9.0;
        let end = rect.right() - 9.0;
        if !on { ui.painter().text(pos2(x + 7.0, rect.center().y), Align2::LEFT_CENTER, "Nothing is playing", FontId::proportional(14.5), p.faint); }
        let lib = self.lib.clone();
        for (i, n) in now.iter().enumerate() {
            let cw = 168.0;
            if x + cw > end {
                ui.painter().text(pos2(x + 4.0, rect.center().y), Align2::LEFT_CENTER, format!("+{}", now.len() - i), FontId::new(14.0, theme::semi()), p.muted);
                break;
            }
            let (name, c) = match n.kind { Kind::Speech => ("Speech".to_string(), p.speech), _ => (lib.sounds.iter().find(|e| e.key == n.key).map_or("Sound".into(), |e| e.name()), p.sound) };
            let r = Rect::from_min_size(pos2(x, rect.top() + 9.0), vec2(cw, 38.0));
            ui.painter().rect_filled(r, CornerRadius::same(8), p.raised);
            let mut f = r;
            f.set_width(cw * n.at);
            ui.painter().with_clip_rect(f.intersect(ui.clip_rect())).rect_filled(r, CornerRadius::same(8), blend(p.raised, c, if n.paused { 0.18 } else { 0.4 }));
            if n.looped { draw_icon(ui, pos2(r.left() + 16.0, r.center().y), "repeat", 16.0, false, p.text); }
            let left = r.left() + if n.looped { 29.0 } else { 11.0 };
            ui.painter().galley(pos2(left, r.center().y - 9.0), fit(ui, &name, FontId::new(14.0, theme::semi()), p.text, r.right() - 58.0 - left), p.text);
            for (k, ic, tip) in [(0, if n.paused { "play" } else { "pause" }, if n.paused { "Go on" } else { "Pause" }), (1, "x", "Stop this one")] {
                let q = Rect::from_center_size(pos2(r.right() - 41.0 + 25.0 * k as f32, r.center().y), Vec2::splat(24.0));
                let a = ui.interact(q, ui.id().with((n.id, k)), Sense::click()).on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand);
                if a.hovered() { ui.painter().circle_filled(q.center(), 12.0, if k == 1 { p.stop_color() } else { p.line }); }
                draw_icon(ui, q.center(), ic, 15.0, k == 0, if k == 1 && a.hovered() { p.on(p.stop_color()) } else if k == 1 { blend(p.stop_color(), p.text, 0.35) } else { p.text });
                if a.clicked() { let _ = if k == 0 { self.eng.rt.send(RtCmd::Pause(n.kind, n.key.clone())) } else { self.eng.rt.send(RtCmd::Stop(Some((n.kind, n.key.clone())))) }; }
            }
            x += cw + 8.0;
        }
    }

    fn board_list(&mut self, ui: &mut Ui, w: f32) {
        let p = self.pal;
        let lib = self.lib.clone();
        let groups = self.groups();
        let open = self.open_group();
        let q = self.board.search.trim().to_lowercase();
        let mut todo = vec![];
        // The sound that is open in the side panel already shows its unsaved changes.
        let all: Vec<Entry> = lib.sounds.iter().filter(|e| open.as_ref().is_none_or(|g| group_of(&e.tags) == g)).map(|e| { let mut e = e.clone(); if let Some(p) = self.board.panel.as_ref().filter(|p| p.key == e.key) { e.tags = p.tags.clone(); } e }).collect();
        let hits: Vec<&Entry> = all.iter().filter(|e| q.is_empty() || e.name().to_lowercase().contains(&q) || ["category", "description"].iter().any(|k| e.tags.get(k).is_some_and(|d| d.to_lowercase().contains(&q)))).collect();
        let categories = open.as_ref().and_then(|g| groups.iter().find(|x| x.name == *g)).map(|g| g.categories.clone()).unwrap_or_default();
        let star = all.iter().any(|e| e.tags.get("favorite").is_some());
        if let Some(g) = &open {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                if button(ui, &p, "arrow-left", "All groups", Look::Plain).on_hover_text("Back to your sound groups").clicked() { self.enter_group(None); }
                let r = ui.add(egui::Label::new(RichText::new(g).font(FontId::new(19.0, theme::bold()))).truncate().sense(Sense::click()));
                let i = groups.iter().position(|x| x.name == *g).unwrap_or(0);
                r.context_menu(|ui| name_menu(ui, &p, false, g, i, groups.len(), &mut todo));
                ui.label(RichText::new(format!("{} sound{}", all.len(), if all.len() == 1 { "" } else { "s" })).color(p.muted));
                self.marked_line(ui);
            });
            ui.add_space(4.0);
            if self.board.category.as_ref().is_some_and(|c| !categories.contains(c) && !(c == STAR && star)) { self.board.category = None; }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                if star || !categories.is_empty() { if chip(ui, &p, "All", self.board.category.is_none(), p.sound).clicked() { self.board.category = None; } }
                if star && chip(ui, &p, STAR, self.board.category.as_deref() == Some(STAR), p.sound).clicked() { self.board.category = Some(STAR.into()); }
                for (i, c) in categories.iter().enumerate() {
                    let r = chip(ui, &p, c, self.board.category.as_ref() == Some(c), p.sound);
                    if r.clicked() { self.board.category = Some(c.clone()); }
                    r.context_menu(|ui| name_menu(ui, &p, true, c, i, categories.len(), &mut todo));
                }
                if chip(ui, &p, "+ Category", false, p.sound).on_hover_text("Sorts the sounds inside this group").clicked() { todo.push(Do::New(true, None)); }
            });
            ui.add_space(2.0);
        } else if q.is_empty() {
            self.groups_home(ui, w, &mut todo);
            return self.board_do(todo);
        }
        let names: Vec<String> = groups.iter().map(|g| g.name.clone()).collect();
        egui::ScrollArea::vertical().id_salt(("board", &open)).auto_shrink(false).show(ui, |ui| {
            let w = w - 10.0;
            if hits.is_empty() {
                ui.add_space(40.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(if q.is_empty() { "This group is empty" } else { "Nothing matches" }).font(FontId::new(20.0, theme::bold())));
                    if q.is_empty() { ui.label(RichText::new("Drop MP3 files here or press Add sounds. To move a sound here, right-click it in its own group.").color(p.muted)); }
                });
            }
            let gap = 10.0;
            let cols = ((w + gap) / (self.cfg.pad_size + gap)).floor().max(1.0);
            let cw = (w - gap * (cols - 1.0)) / cols;
            // Searching on the first screen looks through every group, one after the other.
            let parts: Vec<(&str, Vec<&&Entry>)> = match (&open, self.board.category.as_deref()) {
                (None, _) => names.iter().map(|g| (g.as_str(), hits.iter().filter(|e| group_of(&e.tags) == g).collect())).collect(),
                (_, Some(STAR)) => vec![("", hits.iter().filter(|e| e.tags.get("favorite").is_some()).collect())],
                (_, Some(c)) => vec![("", hits.iter().filter(|e| e.tags.get("category") == Some(c)).collect())],
                _ => std::iter::once(("", hits.iter().filter(|e| e.tags.get("category").is_none()).collect())).chain(categories.iter().map(|c| (c.as_str(), hits.iter().filter(|e| e.tags.get("category") == Some(c)).collect()))).collect(),
            };
            let order: Vec<Key> = parts.iter().flat_map(|(_, l)| l.iter().map(|e| e.key.clone())).collect();
            for (name, list) in parts {
                if list.is_empty() && (!q.is_empty() || name.is_empty()) { continue; }
                let mut closed = false;
                if !name.is_empty() {
                    closed = q.is_empty() && self.cfg.closed_categories.contains(&format!("{}/{name}", open.as_deref().unwrap_or("")));
                    self.part_head(ui, name, list.len(), closed, w, open.is_some().then_some(&categories), &mut todo);
                }
                if closed { continue; }
                if list.is_empty() { ui.label(RichText::new("Empty. Right-click a sound to put it here.").color(p.faint)); ui.add_space(8.0); }
                for row in list.chunks(cols as usize) {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = vec2(gap, gap);
                        for e in row { self.tile(ui, e, cw, &names, &categories, open.is_some(), &order, &mut todo); }
                    });
                    ui.add_space(gap - 8.0);
                }
            }
            ui.add_space(14.0);
        });
        self.board_do(todo);
    }
    /// "2 selected", with a button to let go of them.
    fn marked_line(&mut self, ui: &mut Ui) {
        let p = self.pal;
        self.board.marked.retain(|k| self.lib.sounds.iter().any(|e| e.key == *k));
        if self.board.marked.is_empty() { return; }
        ui.label(RichText::new(format!("{} selected", self.board.marked.len())).font(FontId::new(theme::BODY, theme::semi())).color(p.speech));
        let esc = ui.memory(|m| m.focused().is_none()) && ui.input(|i| i.key_pressed(egui::Key::Escape));
        if button(ui, &p, "x", "", Look::Quiet).on_hover_text("Select none (Esc)").clicked() || esc { self.board.marked.clear(); }
    }
    fn board_do(&mut self, todo: Vec<Do>) {
        for d in todo {
            match d {
                Do::Play(k, me) => { self.flush_panel(); self.eng.trigger(&k, self.cfg.replay, me); }
                Do::Open(k) => if self.open_group().is_none() {
                    // Found by searching all groups: go to the sound's own group.
                    let g = self.lib.sounds.iter().find(|e| e.key == k).map(|e| group_of(&e.tags).to_string());
                    self.enter_group(g);
                    self.open_panel(&k);
                } else if !self.board.marked.is_empty() { self.board.marked.clear(); self.open_panel(&k); } else if self.board.panel.as_ref().is_some_and(|p| p.key == k) { self.flush_panel(); self.board.panel = None; } else { self.open_panel(&k); },
                Do::Copy(k) => { self.flush_panel(); self.duplicate(Part::Sounds, &k); }
                Do::Delete(k, n) => { self.board.panel = None; self.delete(Part::Sounds, &k, &n); }
                Do::Hotkey(k) => { self.flush_panel(); self.record(HotkeyFor::Sound(k)); }
                Do::Show(l) => { self.flush_panel(); self.show_in_studio(Part::Sounds, l); }
                Do::Star(k, on) => { self.flush_panel(); self.set_tag(Part::Sounds, &k, "favorite", if on { "yes" } else { "" }); }
                Do::Mark(k) => {
                    // The sound that is open counts as the first one.
                    let first = self.board.panel.as_ref().map(|p| p.key.clone()).filter(|_| self.board.marked.is_empty());
                    self.flush_panel();
                    self.board.panel = None;
                    if let Some(f) = first.filter(|f| *f != k) { self.board.marked.push(f); }
                    if let Some(i) = self.board.marked.iter().position(|x| *x == k) { self.board.marked.remove(i); } else { self.board.marked.push(k); }
                }
                Do::MarkTo(k, order) => {
                    let from = self.board.marked.last().cloned().or(self.board.panel.as_ref().map(|p| p.key.clone())).unwrap_or(k.clone());
                    self.flush_panel();
                    self.board.panel = None;
                    let at = |k: &Key| order.iter().position(|x| x == k).unwrap_or(0);
                    let (a, z) = (at(&from).min(at(&k)), at(&from).max(at(&k)));
                    for x in &order[a..=z] { if !self.board.marked.contains(x) { self.board.marked.push(x.clone()); } }
                    // The next Shift+click goes on from the same place.
                    self.board.marked.retain(|x| *x != from);
                    self.board.marked.push(from);
                }
                Do::Unmark => self.board.marked.clear(),
                Do::DeleteMany(l) => {
                    self.flush_panel();
                    self.board.panel = None;
                    self.board.marked.clear();
                    self.delete_many(&l);
                }
                Do::ManyToGroup(l, g) => { self.board.marked.clear(); self.many_to_group(&l, &g); }
                Do::ManyToCategory(l, c) => { self.change(Part::Sounds, |s| crate::script::meta::edit_each(s, |k, t| { let hit = l.contains(k); if hit { t.set("category", &c); } hit })); }
                d => self.group_do(d),
            }
        }
    }

    /// The name above a category, or above a group in the search results.
    fn part_head(&self, ui: &mut Ui, name: &str, n: usize, closed: bool, w: f32, categories: Option<&Vec<String>>, todo: &mut Vec<Do>) {
        let p = self.pal;
        let (rect, r) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click());
        let x = if categories.is_some() { draw_icon(ui, pos2(rect.left() + 8.0, rect.center().y), if closed { "caret-right" } else { "caret-down" }, 13.0, true, if r.hovered() { p.text } else { p.muted }); 22.0 } else { 0.0 };
        let t = ui.painter().text(pos2(rect.left() + x, rect.center().y), Align2::LEFT_CENTER, name, FontId::new(16.0, theme::semi()), p.text);
        ui.painter().text(pos2(t.right() + 9.0, rect.center().y + 1.0), Align2::LEFT_CENTER, n.to_string(), FontId::proportional(13.5), p.muted);
        let Some(l) = categories else { return };
        r.context_menu(|ui| name_menu(ui, &p, true, name, l.iter().position(|x| x == name).unwrap_or(0), l.len(), todo));
        if r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Click to fold it, right-click for more").clicked() { todo.push(Do::Fold(name.into())); }
    }

    /// Click opens the panel, the small round button plays.
    fn tile(&self, ui: &mut Ui, e: &Entry, w: f32, groups: &[String], categories: &[String], inside: bool, order: &[Key], todo: &mut Vec<Do>) {
        let p = self.pal;
        let h = (self.cfg.pad_size * 0.86).max(108.0);
        let (rect, r) = ui.allocate_exact_size(vec2(w, h), Sense::click());
        let r = r.on_hover_cursor(CursorIcon::PointingHand);
        let name = e.name();
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Settings of {name}")));
        let now = self.playing.iter().filter(|n| n.kind == Kind::Sound && n.key == e.key).last();
        let picked = self.board.panel.as_ref().is_some_and(|p| p.key == e.key);
        let hov = ui.ctx().animate_bool(r.id.with("h"), ui.rect_contains_pointer(rect));
        let lit = ui.ctx().animate_bool(r.id.with("l"), now.is_some());
        let round = CornerRadius::same(14);
        let marked = self.board.marked.contains(&e.key);
        let back = blend(blend(p.panel, p.raised, hov), p.sound, lit * 0.16);
        ui.painter().rect_filled(rect, round, if marked { blend(back, p.speech, 0.24) } else { back });
        let foot = 46.0;
        let top = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - foot));
        let c = pos2(rect.center().x, top.center().y + 4.0);
        if let Some(t) = self.entry_pic(&e.tags) {
            let s = (top.height() - 18.0).min(w - 40.0);
            pics::paint(ui, &t, Rect::from_center_size(c, Vec2::splat(s)), (s * 0.18) as u8, Color32::WHITE);
        } else {
            draw_icon(ui, c, e.tags.get("icon").filter(|i| has_icon(i)).unwrap_or("music-notes-simple"), (top.height() * 0.5).min(46.0), now.is_some(), p.sound);
        }
        // Foot: play button, name, and small signs for special settings.
        let b = Rect::from_center_size(pos2(rect.left() + 26.0, rect.bottom() - 26.0), Vec2::splat(36.0));
        let br = ui.interact(b, r.id.with("play"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        br.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Play {name}")));
        let bh = ui.ctx().animate_bool(br.id, br.hovered());
        let dot = if now.is_some() { p.stop_color() } else { p.sound };
        ui.painter().circle_filled(b.center(), if br.is_pointer_button_down_on() { 16.0 } else { 17.0 + bh }, blend(dot, p.text, bh * 0.25));
        if let Some(n) = now {
            // A ring that fills while the sound plays.
            let pts: Vec<_> = (0..=(48.0 * n.at) as usize).map(|i| { let a = i as f32 / 48.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2; b.center() + vec2(a.cos(), a.sin()) * 21.0 }).collect();
            if pts.len() > 1 { ui.painter().add(egui::Shape::line(pts, Stroke::new(2.5_f32, p.sound))); }
        }
        draw_icon(ui, b.center(), if now.is_some() { "stop" } else { "play" }, 17.0, true, if now.is_some() { p.on(dot) } else { p.on_color });
        if br.clicked() { if now.is_some() && SoundOpts::read(&e.tags).again == Again::Default { self.eng.stop(Kind::Sound, &e.key); } else { todo.push(Do::Play(e.key.clone(), ui.input(|i| i.modifiers.shift))); } }
        let br = br.on_hover_text("Play. Hold Shift to hear it alone");

        let o = SoundOpts::read(&e.tags);
        let signs: Vec<&str> = [(o.looped, "repeat"), (o.voices != Voices::None, "magic-wand"), (o.output == Output::OnlyMe, "headphones"), (o.output == Output::OnlyOthers, "broadcast"), (o.mute_mic, "microphone-slash")].into_iter().filter(|x| x.0).map(|x| x.1).take(3).collect();
        let tw = w - 56.0 - 8.0;
        let y = rect.bottom() - 26.0;
        ui.painter().galley(pos2(rect.left() + 52.0, y - if signs.is_empty() { 9.0 } else { 17.0 }), fit(ui, &name, FontId::new(14.5, theme::semi()), p.text, tw), p.text);
        for (i, s) in signs.iter().enumerate() { draw_icon(ui, pos2(rect.left() + 59.0 + i as f32 * 18.0, y + 10.0), s, 14.0, false, p.muted); }

        if let Some(k) = e.tags.get("hotkey") { keycap(ui, pos2(rect.right() - 8.0, rect.top() + 8.0), k, &p, p.muted); }
        let star = e.tags.get("favorite").is_some();
        if star || hov > 0.5 {
            let s = Rect::from_center_size(pos2(rect.left() + 18.0, rect.top() + 18.0), Vec2::splat(24.0));
            let sr = ui.interact(s, r.id.with("star"), Sense::click()).on_hover_text(if star { "Remove from favourites" } else { "Add to favourites" }).on_hover_cursor(CursorIcon::PointingHand);
            draw_icon(ui, s.center(), "star", 17.0, star, if star { p.sound } else if sr.hovered() { p.text } else { p.muted });
            if sr.clicked() { todo.push(Do::Star(e.key.clone(), !star)); }
        }
        if e.tags.get("file").is_none() { draw_icon(ui, rect.right_top() + vec2(-18.0, 18.0), "warning", 17.0, true, p.bad); }
        if marked { ui.painter().rect_stroke(rect, round, Stroke::new(2.5_f32, p.speech), StrokeKind::Inside); }
        else if picked || r.has_focus() { ui.painter().rect_stroke(rect, round, Stroke::new(2.0_f32, if picked { p.text } else { p.speech }), StrokeKind::Inside); }
        if r.clicked() {
            let m = ui.input(|i| i.modifiers);
            todo.push(if m.command { Do::Mark(e.key.clone()) } else if m.shift { Do::MarkTo(e.key.clone(), order.to_vec()) } else { Do::Open(e.key.clone()) });
        }
        // A right-click on a sound that isn't selected is only about that one.
        if r.secondary_clicked() && !marked && !self.board.marked.is_empty() { todo.push(Do::Unmark); }
        let many = if marked { self.board.marked.clone() } else { vec![e.key.clone()] };
        let menu = |ui: &mut Ui, todo: &mut Vec<Do>| {
            ui.set_width(210.0);
            if many.len() > 1 {
                ui.label(RichText::new(format!("{} sounds", many.len())).font(FontId::new(14.0, theme::semi())).color(p.muted));
                sub_menu(ui, &p, "folder", "Move to group", |ui| for g in groups { if ui.button(g).clicked() { todo.push(Do::ManyToGroup(many.clone(), g.clone())); ui.close_menu(); } });
                if inside { sub_menu(ui, &p, "tag", "Category", |ui| for c in std::iter::once("").chain(categories.iter().map(String::as_str)) { if ui.button(if c.is_empty() { "None" } else { c }).clicked() { todo.push(Do::ManyToCategory(many.clone(), c.into())); ui.close_menu(); } }); }
                if menu_item(ui, &p, "trash", &format!("Delete {} sounds", many.len())) { todo.push(Do::DeleteMany(many.clone())); ui.close_menu(); }
                return;
            }
            for (ic, t, d) in [("play", "Play", Do::Play(e.key.clone(), false)), ("headphones", "Play only for me", Do::Play(e.key.clone(), true)), ("sliders-horizontal", "Settings", Do::Open(e.key.clone())), ("keyboard", "Set hotkey", Do::Hotkey(e.key.clone())), ("code", "Open in Studio", Do::Show(e.line)), ("copy", "Duplicate", Do::Copy(e.key.clone())), ("trash", "Delete", Do::Delete(e.key.clone(), e.name()))] {
                if menu_item(ui, &p, ic, t) { todo.push(d); ui.close_menu(); }
                if ic == "keyboard" {
                    sub_menu(ui, &p, "folder", "Move to group", |ui| {
                        for g in groups { if ui.selectable_label(group_of(&e.tags) == g, g).clicked() { todo.push(Do::ToGroup(e.key.clone(), g.clone())); ui.close_menu(); } }
                        ui.separator();
                        if ui.button("New group").clicked() { todo.push(Do::New(false, Some(e.key.clone()))); ui.close_menu(); }
                    });
                    if inside { sub_menu(ui, &p, "tag", "Category", |ui| {
                        let now = e.tags.get("category").unwrap_or("");
                        if ui.selectable_label(now.is_empty(), "None").clicked() { todo.push(Do::ToCategory(e.key.clone(), String::new())); ui.close_menu(); }
                        for c in categories { if ui.selectable_label(now == c, c).clicked() { todo.push(Do::ToCategory(e.key.clone(), c.clone())); ui.close_menu(); } }
                        ui.separator();
                        if ui.button("New category").clicked() { todo.push(Do::New(true, Some(e.key.clone()))); ui.close_menu(); }
                    }); }
                }
            }
        };
        br.context_menu(|ui| menu(ui, todo));
        let r = match e.tags.get("description") { Some(d) => r.on_hover_text(d), None => r };
        r.context_menu(|ui| menu(ui, todo));
    }

    fn side_panel(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let p = self.pal;
        let Some(mut pn) = self.board.panel.take() else { return };
        let before = pn.tags.clone();
        let mut o = SoundOpts::read(&pn.tags);
        let was = o.clone();
        let name = pn.tags.get("name").unwrap_or("Untitled").to_string();
        let file = self.lib.dir.as_ref().zip(pn.tags.get("file")).map(|(d, f)| d.join(f));
        if pn.wave_for != file {
            pn.wave_for = file.clone();
            pn.wave = None;
            if let Some(f) = file.clone() {
                self.pick(ui.ctx(), move || crate::media::load(&f).ok().map(|b| Picked::Wave(f, pics::peaks(&b, 270), b.seconds())));
            }
        }
        let now = self.playing.iter().filter(|n| n.kind == Kind::Sound && n.key == pn.key).last().cloned();
        let (mut close, mut after) = (false, None::<Do>);
        let iw = w - 42.0;
        egui::Frame::new().fill(p.panel).corner_radius(14).inner_margin(egui::Margin { left: 16, right: 8, top: 14, bottom: 8 }).show(ui, |ui| {
            ui.set_width(w - 24.0);
            ui.set_height((h - 34.0).max(200.0));
            ui.spacing_mut().item_spacing.x = 8.0;
            if !p.dark { ui.visuals_mut().extreme_bg_color = p.raised; }
            // Head: picture, name, close.
            ui.horizontal_top(|ui| {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(74.0), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::same(14), if resp.hovered() { p.hover } else { p.raised });
                match self.entry_pic(&pn.tags) { Some(t) => pics::paint(ui, &t, r.shrink(4.0), 11, Color32::WHITE), None => draw_icon(ui, r.center(), pn.tags.get("icon").filter(|i| has_icon(i)).unwrap_or("music-notes-simple"), 38.0, true, p.sound) }
                if resp.hovered() { ui.painter().rect_filled(r, CornerRadius::same(14), Color32::from_black_alpha(140)); draw_icon(ui, r.center(), "pencil-simple", 24.0, false, Color32::WHITE); }
                let k = pn.key.clone();
                resp.on_hover_text("Change the picture").on_hover_cursor(CursorIcon::PointingHand).clicked().then(|| self.pick_menu = if self.pick_menu.as_ref() == Some(&k) { None } else { Some(k) });
                column(ui, vec2(iw - 74.0 - 40.0, 74.0), |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    let id = ui.id().with(("sound name", &pn.key));
                    if ui.add(egui::TextEdit::singleline(&mut pn.name).id(id).hint_text("Name").font(FontId::new(17.0, theme::bold())).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(8, 5))).changed() { pn.tags.set("name", if pn.name.trim().is_empty() { "Untitled" } else { &pn.name }); }
                    if ui.add(egui::TextEdit::singleline(&mut pn.about).id(id.with("about")).hint_text("Description").font(FontId::proportional(13.5)).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(8, 5))).changed() { pn.tags.set("description", &pn.about); }
                });
                if button(ui, &p, "x", "", Look::Quiet).on_hover_text("Close").clicked() { close = true; }
            });
            if self.pick_menu.as_ref() == Some(&pn.key) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    if button(ui, &p, "image", "Picture", Look::Plain).clicked() {
                        let k = pn.key.clone();
                        self.pick(ui.ctx(), move || super::ask::Ask::new().set_title("Choose a picture").add_filter("Pictures", &["png", "jpg", "jpeg", "webp", "gif", "bmp"]).pick_file().map(|f| Picked::Picture(k, f)));
                        self.pick_menu = None;
                    }
                    if button(ui, &p, "smiley", "Icon", Look::Plain).clicked() { self.icon_box = Some((pn.key.clone(), String::new())); self.pick_menu = None; }
                    if button(ui, &p, "trash", "Clear", Look::Quiet).on_hover_text("Go back to the picture inside the audio file, if it has one").clicked() { pn.tags.set("icon", ""); self.pick_menu = None; }
                });
            }
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let on = now.is_some();
                if button(ui, &p, if on { "stop" } else { "play" }, if on { "Stop" } else { "Play" }, if on { Look::Stop } else { Look::Fill(p.sound) }).clicked() { if on { self.eng.stop(Kind::Sound, &pn.key); } else { after = Some(Do::Play(pn.key.clone(), false)); } }
                if button(ui, &p, "headphones", "Only for me", Look::Plain).clicked() { after = Some(Do::Play(pn.key.clone(), true)); }
                let star = pn.tags.get("favorite").is_some();
                let (r, s) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
                draw_icon(ui, r.center(), "star", 21.0, star, if star { p.sound } else { p.muted });
                if s.on_hover_text("Favourite").on_hover_cursor(CursorIcon::PointingHand).clicked() { pn.tags.set("favorite", if star { "" } else { "yes" }); }
            });
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt(("panel", &pn.key)).auto_shrink(false).show(ui, |ui| {
                ui.set_width(iw);
                let sl = |a: f32, b: f32| slide(&p, a, b).width(iw - 104.0).color(p.sound);
                let title = |ui: &mut Ui, t: &str| { ui.add_space(8.0); ui.label(RichText::new(t).font(FontId::new(15.0, theme::bold()))); };
                let line = |ui: &mut Ui, t: &str, f: &mut dyn FnMut(&mut Ui)| { ui.horizontal(|ui| { let (r, _) = ui.allocate_exact_size(vec2(90.0, 28.0), Sense::hover()); ui.painter().text(pos2(r.left(), r.center().y), Align2::LEFT_CENTER, t, FontId::proportional(14.0), p.muted); f(ui); }); };
                let switch = |ui: &mut Ui, t: &str, help: &str, v: &mut bool| { ui.horizontal(|ui| { let r = ui.label(RichText::new(t).font(FontId::proportional(14.5))); if !help.is_empty() { r.on_hover_text(help); } ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| toggle(ui, &p, v, p.sound)); }); };

                title(ui, "Key");
                ui.horizontal(|ui| {
                    let k = pn.tags.get("hotkey").unwrap_or("").to_string();
                    if button(ui, &p, "keyboard", if k.is_empty() { "Press to set a key" } else { &k }, if k.is_empty() { Look::Plain } else { Look::Fill(p.speech) }).clicked() { after = Some(Do::Hotkey(pn.key.clone())); }
                    if !k.is_empty() && button(ui, &p, "x", "", Look::Quiet).on_hover_text("Remove the key").clicked() { pn.tags.set("hotkey", ""); }
                });
                switch(ui, "Only while the key is held", "Letting go of the key stops the sound", &mut o.hold);

                title(ui, "Pressing it again");
                egui::ComboBox::from_id_salt("again").width(iw - 10.0).selected_text(again_name(o.again)).show_ui(ui, |ui| for a in [Again::Default, Again::Restart, Again::Overlap, Again::Stop, Again::Pause] { ui.selectable_value(&mut o.again, a, again_name(a)); });
                switch(ui, "Stop other sounds when it starts", "", &mut o.solo);

                title(ui, "Loop");
                switch(ui, "Repeat", "", &mut o.looped);
                if o.looped {
                    line(ui, "How often", &mut |ui| {
                        let mut forever = o.loops == 0;
                        if ui.checkbox(&mut forever, "Until stopped").changed() { o.loops = if forever { 0 } else { 2 }; }
                        if !forever { ui.add(egui::DragValue::new(&mut o.loops).range(1..=999).suffix(" times")); }
                    });
                    line(ui, "Wait between", &mut |ui| { sl(0.0, 10.0).dec(1).unit("s").home(0.0).show(ui, &p, &mut o.gap); });
                }

                title(ui, "Sound");
                line(ui, "Volume", &mut |ui| { percent(ui, &p, sl(0.0, 200.0).home(100.0), &mut o.volume); });
                line(ui, "Speed", &mut |ui| { sl(0.25, 4.0).dec(2).unit("x").home(1.0).log().show(ui, &p, &mut o.speed).on_hover_text("The pitch stays the same"); });
                line(ui, "Pitch", &mut |ui| { sl(-24.0, 24.0).dec(1).unit("st").home(0.0).show(ui, &p, &mut o.pitch).on_hover_text("In semitones. 12 is one octave"); });
                line(ui, "Left, right", &mut |ui| { let mut v = o.pan * 100.0; if sl(-100.0, 100.0).home(0.0).show(ui, &p, &mut v).changed() { o.pan = v / 100.0; } });
                switch(ui, "Play it backwards", "", &mut o.reverse);

                title(ui, "Trim and fade");
                let len = pn.wave.as_ref().map_or(0.0, |w| w.1);
                self.wave(ui, iw - 6.0, pn.wave.as_ref(), &mut o, now.as_ref());
                if len > 0.0 {
                    line(ui, "Start", &mut |ui| { sl(0.0, len).dec(2).unit("s").home(0.0).show(ui, &p, &mut o.start); });
                    line(ui, "End", &mut |ui| { let mut e = if o.end <= 0.0 { len } else { o.end.min(len) }; if sl(0.0, len).dec(2).unit("s").home(len).show(ui, &p, &mut e).changed() { o.end = if e >= len - 0.005 { 0.0 } else { e.max(o.start + 0.02) }; } });
                }
                line(ui, "Fade in", &mut |ui| { sl(0.0, 5.0).dec(1).unit("s").home(0.0).show(ui, &p, &mut o.fade_in); });
                line(ui, "Fade out", &mut |ui| { sl(0.0, 5.0).dec(1).unit("s").home(0.0).show(ui, &p, &mut o.fade_out).on_hover_text("Also used when you stop the sound"); });

                title(ui, "Who hears it");
                segments(ui, &p, &mut o.output, &[(Output::Everyone, "Everyone"), (Output::OnlyMe, "Only me"), (Output::OnlyOthers, "Only others")]);

                title(ui, "Your microphone meanwhile");
                switch(ui, "Mute me", "Turns your mic off while this plays", &mut o.mute_mic);
                if !o.mute_mic { line(ui, "Make quieter", &mut |ui| { percent(ui, &p, sl(0.0, 100.0).home(0.0), &mut o.duck); }); }

                title(ui, "Voices on this sound");
                let mut kind = match o.voices { Voices::None => if pn.choose { 2 } else { 0 }, Voices::Mix => 1, Voices::List(_) => 2 };
                if segments(ui, &p, &mut kind, &[(0, "None"), (1, "My mix"), (2, "Choose")]) { o.voices = if kind == 1 { Voices::Mix } else { Voices::None }; pn.choose = kind == 2; }
                if kind == 1 { ui.label(RichText::new("Uses whatever is switched on in the Voice Changer.").small().color(p.muted)); }
                if kind == 2 {
                    let mut l = if let Voices::List(l) = &o.voices { l.clone() } else { vec![] };
                    let old = l.clone();
                    self.voice_picker(ui, &mut l, "sound-voices", iw - 6.0);
                    if l != old { o.voices = if l.is_empty() { Voices::None } else { Voices::List(l) }; pn.choose = true; }
                }

                title(ui, "Group");
                let now_in = group_of(&pn.tags).to_string();
                let groups = self.groups();
                egui::ComboBox::from_id_salt("group").width(iw - 10.0).height(300.0).selected_text(&now_in).show_ui(ui, |ui| {
                    for g in &groups { if ui.selectable_label(g.name == now_in, &g.name).clicked() && g.name != now_in { after = Some(Do::ToGroup(pn.key.clone(), g.name.clone())); } }
                    ui.separator();
                    if ui.selectable_label(false, "New group").clicked() { after = Some(Do::New(false, Some(pn.key.clone()))); }
                });
                title(ui, "Category");
                let cat = pn.tags.get("category").unwrap_or("").to_string();
                egui::ComboBox::from_id_salt("category").width(iw - 10.0).height(300.0).selected_text(if cat.is_empty() { "None" } else { &cat }).show_ui(ui, |ui| {
                    if ui.selectable_label(cat.is_empty(), "None").clicked() { pn.tags.set("category", ""); }
                    for c in groups.iter().filter(|g| g.name == now_in).flat_map(|g| &g.categories) { if ui.selectable_label(*c == cat, c).clicked() { pn.tags.set("category", c); } }
                    ui.separator();
                    if ui.selectable_label(false, "New category").clicked() { after = Some(Do::New(true, Some(pn.key.clone()))); }
                });
                if let Some(s) = pn.tags.get("source") {
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new([pn.tags.get("author").map(|a| format!("By {a}")), pn.tags.get("license").map(String::from)].into_iter().flatten().collect::<Vec<_>>().join(", ")).small().color(p.muted));
                        ui.hyperlink_to(RichText::new("Original page").small(), s);
                    });
                }

                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    let line_no = self.lib.sounds.iter().find(|e| e.key == pn.key).map_or(1, |e| e.line);
                    if button(ui, &p, "code", "Studio", Look::Quiet).on_hover_text("Edit this sound's Luau").clicked() { after = Some(Do::Show(line_no)); }
                    if button(ui, &p, "folder-open", "File", Look::Quiet).on_hover_text(format!("Show the audio file in {}", super::studio::FILES)).clicked() { if let Some(f) = &file { super::studio::reveal(f); } }
                    if button(ui, &p, "copy", "Copy", Look::Quiet).clicked() { after = Some(Do::Copy(pn.key.clone())); }
                    if button(ui, &p, "arrow-counter-clockwise", "Reset", Look::Quiet).on_hover_text("Back to normal settings. Name, key and picture stay").clicked() { o = SoundOpts::default(); }
                    if button(ui, &p, "trash", "Delete", Look::Quiet).clicked() { after = Some(Do::Delete(pn.key.clone(), name.clone())); }
                });
                ui.add_space(20.0);
            });
        });
        if o != was {
            o.write(&mut pn.tags);
            // Changes are heard right away, even while the sound plays.
            let _ = self.eng.rt.send(RtCmd::Tune(pn.key.clone(), Box::new(o.clone())));
            if o.cut() != was.cut() { let _ = self.eng.prep.send(crate::engine::prep::PrepCmd::Cut { key: pn.key.clone(), opts: Box::new(o.clone()) }); }
        }
        if pn.tags != before { pn.changed = Some(Instant::now()); }
        self.board.panel = Some(pn);
        if close { self.flush_panel(); self.board.panel = None; }
        match after {
            Some(Do::Play(k, me)) => { self.flush_panel(); self.eng.trigger(&k, self.cfg.replay, me); }
            Some(Do::Hotkey(k)) => { self.flush_panel(); self.record(HotkeyFor::Sound(k)); }
            Some(Do::Show(l)) => { self.flush_panel(); self.show_in_studio(Part::Sounds, l); }
            Some(Do::Copy(k)) => { self.flush_panel(); self.duplicate(Part::Sounds, &k); }
            Some(Do::Delete(k, n)) => { self.board.panel = None; self.delete(Part::Sounds, &k, &n); }
            Some(d) => self.group_do(d),
            None => {}
        }
    }

    /// The waveform, with handles for start and end.
    fn wave(&self, ui: &mut Ui, w: f32, wave: Option<&(Arc<Vec<f32>>, f32)>, o: &mut SoundOpts, now: Option<&Now>) {
        let p = self.pal;
        let (rect, r) = ui.allocate_exact_size(vec2(w, 62.0), Sense::click_and_drag());
        ui.painter().rect_filled(rect, CornerRadius::same(8), if p.dark { p.deep } else { p.raised });
        let Some((pk, len)) = wave else { ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Reading the file...", FontId::proportional(13.0), p.faint); return };
        let len = len.max(0.01);
        let x = |t: f32| rect.left() + rect.width() * (t / len).clamp(0.0, 1.0);
        let end = if o.end <= 0.0 { len } else { o.end.min(len) };
        for (i, v) in pk.iter().enumerate() {
            let px = rect.left() + rect.width() * (i as f32 + 0.5) / pk.len() as f32;
            let on = px >= x(o.start) && px <= x(end);
            let h = (v * 27.0).max(0.6);
            ui.painter().line_segment([pos2(px, rect.center().y - h), pos2(px, rect.center().y + h)], Stroke::new(1.0_f32, if on { p.sound } else { p.line }));
        }
        let id = r.id.with("end");
        if r.drag_started() { if let Some(q) = r.interact_pointer_pos() { ui.data_mut(|d| d.insert_temp(id, (q.x - x(end)).abs() < (q.x - x(o.start)).abs())); } }
        if r.dragged() { if let Some(q) = r.interact_pointer_pos() {
            let t = ((q.x - rect.left()) / rect.width() * len).clamp(0.0, len);
            if ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false) { o.end = if t >= len - 0.01 { 0.0 } else { t.max(o.start + 0.02) }; } else { o.start = if t < 0.01 { 0.0 } else { t.min(end - 0.02).max(0.0) }; }
        } }
        for t in [o.start, end] {
            let px = x(t).clamp(rect.left() + 1.5, rect.right() - 1.5);
            ui.painter().vline(px, rect.y_range(), Stroke::new(2.0_f32, p.text));
            ui.painter().circle_filled(pos2(px, rect.top() + 7.0), 5.0, p.text);
        }
        if let Some(n) = now { let f = if o.reverse { 1.0 - n.at } else { n.at }; ui.painter().vline(x(o.start + (end - o.start) * f), rect.y_range(), Stroke::new(1.5_f32, p.speech)); }
        r.on_hover_cursor(CursorIcon::ResizeHorizontal);
    }

    /// Lets you pick and order voices for a sound or for speech.
    pub fn voice_picker(&self, ui: &mut Ui, list: &mut Vec<Key>, id: &str, w: f32) {
        let p = self.pal;
        let (mut gone, mut up) = (None, None);
        for (i, k) in list.iter().enumerate() {
            let e = self.lib.voices.iter().find(|e| e.key == *k);
            let (rect, _) = ui.allocate_exact_size(vec2(w, 34.0), Sense::hover());
            ui.painter().rect_filled(rect, CornerRadius::same(8), p.raised);
            ui.painter().rect_filled(Rect::from_min_size(rect.min, vec2(4.0, 34.0)), CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 }, p.voice);
            draw_icon(ui, pos2(rect.left() + 21.0, rect.center().y), e.and_then(|e| e.tags.get("icon")).filter(|i| has_icon(i)).unwrap_or("waveform"), 18.0, false, p.voice);
            ui.painter().galley(pos2(rect.left() + 38.0, rect.center().y - 9.0), fit(ui, &e.map_or(format!("Voice {k} is missing"), |e| e.name()), FontId::new(14.0, theme::semi()), p.text, w - 100.0), p.text);
            for (n, ic, tip) in [(0, "arrow-up", "Move up"), (1, "x", "Remove")] {
                if n == 0 && i == 0 { continue; }
                let q = Rect::from_center_size(pos2(rect.right() - 41.0 + 26.0 * n as f32, rect.center().y), Vec2::splat(24.0));
                let r = ui.interact(q, ui.id().with((id, i, n)), Sense::click()).on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand);
                draw_icon(ui, q.center(), ic, 14.0, false, if r.hovered() { p.text } else { p.muted });
                if r.clicked() { if n == 0 { up = Some(i); } else { gone = Some(i); } }
            }
        }
        if let Some(i) = up { list.swap(i, i - 1); }
        if let Some(i) = gone { list.remove(i); }
        egui::ComboBox::from_id_salt(id).width(w - 6.0).height(320.0).selected_text(RichText::new(if list.is_empty() { "Add a voice" } else { "Add another voice" }).color(p.muted)).show_ui(ui, |ui| {
            for e in &self.lib.voices { if !list.contains(&e.key) && ui.selectable_label(false, e.name()).clicked() { list.push(e.key.clone()); } }
        });
    }

    /// Puts a picture on a sound: inside the audio file if possible, else next to it.
    pub fn set_picture(&mut self, key: &Key, picture: PathBuf) {
        self.flush_panel();
        let Some(dir) = self.lib.dir.clone() else { return };
        let Some(e) = self.lib.sounds.iter().find(|e| e.key == *key).cloned() else { return };
        let r = std::fs::read(&picture).map_err(|e| e.to_string()).and_then(|b| crate::art::square(&b)).map(|i| crate::art::png(&i));
        let png = match r { Ok(p) => p, Err(e) => return self.fail(e) };
        let audio = e.tags.get("file").map(|f| dir.join(f));
        if audio.as_ref().is_some_and(|a| crate::art::write(a, &png, None).is_ok()) {
            self.pics.refresh();
            if e.tags.get("icon").is_some() { self.set_tag(Part::Sounds, key, "icon", ""); }
            return self.toast("The picture is saved inside the audio file");
        }
        match crate::import::save_icon(&dir, &self.lib.project.as_ref().map_or("audio".into(), |p| p.file.audio.clone()), &e.name(), &png) {
            Ok(rel) => { self.set_tag(Part::Sounds, key, "icon", &rel); self.pics.refresh(); self.toast("This audio type can't hold pictures, so it is saved next to it"); }
            Err(e) => self.fail(e),
        }
    }

    /// A window to pick one of the built-in icons.
    pub fn icons_box(&mut self, ctx: &egui::Context) {
        let p = self.pal;
        let Some((key, mut q)) = self.icon_box.take() else { return };
        let mut done = None;
        let m = dialog(ctx, "icons").show(ctx, |ui| {
            ui.set_width(430.0);
            ui.label(RichText::new("Pick an icon").font(FontId::new(20.0, theme::bold())));
            search(ui, &p, &mut q, "Search 1500 icons, for example ghost", 430.0).request_focus();
            let l = q.trim().to_lowercase();
            if !crate::icons_table::ICONS.iter().any(|i| i.0.contains(&l)) { ui.label(RichText::new("No icon has this name. Try another word, for example music.").color(p.muted)); }
            egui::ScrollArea::vertical().max_height(330.0).auto_shrink(false).show(ui, |ui| ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for (n, _) in crate::icons_table::ICONS.iter().filter(|i| l.is_empty() || i.0.contains(&l)).take(330) {
                    let (r, s) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::click());
                    if s.hovered() { ui.painter().rect_filled(r, CornerRadius::same(8), p.hover); }
                    draw_icon(ui, r.center(), n, 26.0, false, p.text);
                    if s.on_hover_text(*n).on_hover_cursor(CursorIcon::PointingHand).clicked() { done = Some(*n); }
                }
            }));
        });
        if let Some(n) = done { self.flush_panel(); self.set_tag(Part::Sounds, &key, "icon", n); return; }
        if !m.should_close() { self.icon_box = Some((key, q)); }
    }
}

pub fn is_path(i: &str) -> bool { i.contains(['/', '\\']) || [".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp"].iter().any(|e| i.to_ascii_lowercase().ends_with(e)) }
fn again_name(a: Again) -> &'static str {
    match a { Again::Default => "Use the setting for all sounds", Again::Restart => "Start over", Again::Overlap => "Play again on top", Again::Stop => "Stop", Again::Pause => "Pause and go on" }
}
