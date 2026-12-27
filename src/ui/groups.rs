//! Sound groups: separate boards that open like folders on a phone. Inside a
//! group, sounds can be sorted into categories.

use super::pics;
use super::sounds::Do;
use super::theme::{self, blend, Palette};
use super::voices::menu_item;
use super::widgets::*;
use super::App;
use crate::engine::Kind;
use crate::script::meta::{self, Entry, Key, Tags};
use crate::script::project::{Group, Part};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::sync::Arc;
use std::time::Instant;

/// The group of every sound that was never moved.
pub const DEFAULT: &str = "Default";
pub fn group_of(t: &Tags) -> &str { t.get("group").unwrap_or(DEFAULT) }
fn tag_of(group: &str) -> &str { if group == DEFAULT { "" } else { group } }

/// Asks for a name, or if a group may really go.
pub enum GroupBox {
    /// A group, or a category inside the group that is open. `old` when it is renamed.
    Name { category: bool, old: Option<String>, name: String, sound: Option<Key>, opened: bool },
    Drop(String),
}
impl GroupBox {
    pub fn new(category: bool, sound: Option<Key>) -> GroupBox { GroupBox::Name { category, old: None, name: String::new(), sound, opened: false } }
    pub fn rename(category: bool, old: &str) -> GroupBox { GroupBox::Name { category, old: Some(old.into()), name: old.into(), sound: None, opened: false } }
}

impl App {
    /// All groups in their order, each with all its categories. "Default" always exists.
    pub fn groups(&self) -> Vec<Group> {
        let mut l: Vec<Group> = vec![];
        for g in self.lib.project.iter().flat_map(|p| p.file.groups.iter()) { if !g.name.trim().is_empty() && !l.iter().any(|x| x.name == g.name) { l.push(g.clone()); } }
        if !l.iter().any(|g| g.name == DEFAULT) { l.insert(0, Group { name: DEFAULT.into(), categories: vec![] }); }
        for e in &self.lib.sounds {
            let n = group_of(&e.tags);
            let i = l.iter().position(|g| g.name == n).unwrap_or_else(|| { l.push(Group { name: n.into(), categories: vec![] }); l.len() - 1 });
            if let Some(c) = e.tags.get("category") { if !l[i].categories.iter().any(|x| x == c) { l[i].categories.push(c.into()); } }
        }
        l
    }
    /// The group that is open, or `None` on the screen with all groups.
    pub fn open_group(&self) -> Option<String> { self.cfg.open_group.clone().filter(|g| self.groups().iter().any(|x| x.name == *g)) }
    /// New sounds go into the group that is open.
    pub fn put_in_group(&self, new: &mut [meta::NewEntry]) -> String {
        let g = self.open_group().unwrap_or(DEFAULT.into());
        for e in new.iter_mut() { e.tags.set("group", tag_of(&g)); }
        g
    }
    pub fn enter_group(&mut self, g: Option<String>) {
        self.flush_panel();
        self.board.panel = None;
        self.board.category = None;
        self.board.marked.clear();
        self.board.search.clear();
        self.cfg.open_group = g;
    }

    fn save_groups(&mut self, l: Vec<Group>) {
        let Some(p) = self.lib.project.clone() else { return };
        if let Err(e) = p.save_groups(&l) { return self.fail(e); }
        if let Some(p) = &mut Arc::make_mut(&mut self.lib).project { p.file.groups = l.clone(); }
        self.wrote_groups = Some((l, Instant::now()));
        let _ = self.eng.prep.send(crate::engine::prep::PrepCmd::Reload);
    }
    /// Changes a tag on every sound that fits.
    fn retag(&mut self, fits: impl Fn(&Tags) -> bool, tag: &str, to: &str) {
        if !self.lib.sounds.iter().any(|e| fits(&e.tags)) { return; }
        self.change(Part::Sounds, |s| meta::edit_each(s, |_, t| { let hit = fits(t); if hit { t.set(tag, to); } hit }));
    }

    pub fn many_to_group(&mut self, l: &[Key], g: &str) {
        if self.change(Part::Sounds, |s| meta::edit_each(s, |k, t| { let hit = l.contains(k); if hit && group_of(t) != g { t.set("group", tag_of(g)); t.set("category", ""); } hit })).is_some() { self.toast(format!("Moved {} sounds to {g}", l.len())); }
    }

    /// What the menus of groups and categories ask for.
    pub fn group_do(&mut self, d: Do) {
        self.flush_panel();
        let open = self.open_group().unwrap_or(DEFAULT.into());
        let mut l = self.groups();
        match d {
            Do::Enter(g) => self.enter_group(Some(g)),
            Do::ToGroup(k, g) => {
                let name = self.lib.sounds.iter().find(|e| e.key == k).map_or(String::new(), Entry::name);
                if self.change(Part::Sounds, |s| meta::edit_tags(s, &k, |t| { t.set("group", tag_of(&g)); t.set("category", ""); })).is_some() {
                    if self.board.panel.as_ref().is_some_and(|p| p.key == k) && g != open { self.board.panel = None; }
                    self.toast(format!("Moved {name} to {g}"));
                }
            }
            Do::ToCategory(k, c) => self.set_tag(Part::Sounds, &k, "category", &c),
            Do::New(category, k) => self.group_box = Some(GroupBox::new(category, k)),
            Do::Rename(category, n) => self.group_box = Some(GroupBox::rename(category, &n)),
            Do::DropGroup(g) => { if self.lib.sounds.iter().any(|e| group_of(&e.tags) == g) { self.group_box = Some(GroupBox::Drop(g)); } else { l.retain(|x| x.name != g); self.save_groups(l); } }
            Do::DropCategory(c) => {
                if let Some(g) = l.iter_mut().find(|g| g.name == open) { g.categories.retain(|x| *x != c); }
                self.retag(|t| group_of(t) == open && t.get("category") == Some(&c), "category", "");
                self.save_groups(l);
            }
            Do::Shift(category, n, by) => {
                let go = |i: usize, len: usize| (i as i32 + by).clamp(0, len as i32 - 1) as usize;
                if !category { if let Some(i) = l.iter().position(|g| g.name == n) { let j = go(i, l.len()); l.swap(i, j); } }
                else if let Some(g) = l.iter_mut().find(|g| g.name == open) { if let Some(i) = g.categories.iter().position(|c| *c == n) { let j = go(i, g.categories.len()); g.categories.swap(i, j); } }
                self.save_groups(l);
            }
            Do::Fold(c) => { let k = format!("{open}/{c}"); let f = &mut self.cfg.closed_categories; if let Some(i) = f.iter().position(|x| *x == k) { f.remove(i); } else { f.push(k); } }
            _ => {}
        }
    }

    /// The first screen: every group as a folder with some of its sounds.
    pub fn groups_home(&mut self, ui: &mut Ui, w: f32, todo: &mut Vec<Do>) {
        let p = self.pal;
        let lib = self.lib.clone();
        let groups = self.groups();
        egui::ScrollArea::vertical().id_salt("groups").auto_shrink(false).show(ui, |ui| {
            let w = w - 10.0;
            let gap = 18.0;
            let size = (self.cfg.pad_size * 1.12).clamp(140.0, 260.0);
            let cols = ((w + gap) / (size + gap)).floor().max(1.0) as usize;
            ui.add_space(4.0);
            // One more place for the button that makes a new group.
            for row in (0..=groups.len()).collect::<Vec<_>>().chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for &i in row {
                        let (all, r) = ui.allocate_exact_size(vec2(size, size + 50.0), Sense::click());
                        let r = r.on_hover_cursor(CursorIcon::PointingHand);
                        let folder = Rect::from_min_size(all.min, Vec2::splat(size));
                        let hov = ui.ctx().animate_bool(r.id.with("h"), r.hovered() || r.has_focus());
                        let folder = folder.expand(hov * 2.0);
                        let round = CornerRadius::same(28);
                        let below = pos2(all.center().x, all.top() + size + 9.0);
                        let Some(g) = groups.get(i) else {
                            ui.painter().rect(folder, round, blend(p.bg, p.panel, hov), Stroke::new(2.0_f32, blend(p.line, p.muted, hov)), StrokeKind::Inside);
                            draw_icon(ui, folder.center(), "plus", 36.0, false, blend(p.muted, p.text, hov));
                            ui.painter().text(below, Align2::CENTER_TOP, "New group", FontId::new(16.0, theme::semi()), p.muted);
                            r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "New group"));
                            if r.clicked() { todo.push(Do::New(false, None)); }
                            continue;
                        };
                        let sounds: Vec<&Entry> = lib.sounds.iter().filter(|e| group_of(&e.tags) == g.name).collect();
                        let playing = self.playing.iter().any(|n| n.kind == Kind::Sound && sounds.iter().any(|e| e.key == n.key));
                        let on = ui.ctx().animate_bool(r.id.with("on"), playing);
                        ui.painter().rect_filled(folder, round, blend(blend(p.panel, p.raised, hov), p.sound, on * 0.2));
                        // Favourites first, then the rest, like icons in a phone's folder.
                        let mut show = sounds.clone();
                        show.sort_by_key(|e| e.tags.get("favorite").is_none());
                        let n = if sounds.len() > 4 { 3 } else { 2 };
                        let inner = folder.shrink(size * 0.11);
                        let space = size * 0.045;
                        let cell = (inner.width() - space * (n - 1) as f32) / n as f32;
                        for (k, e) in show.iter().take(n * n).enumerate() {
                            let c = Rect::from_min_size(inner.min + vec2((k % n) as f32, (k / n) as f32) * (cell + space), Vec2::splat(cell));
                            ui.painter().rect_filled(c, CornerRadius::same((cell * 0.24) as u8), blend(p.raised, p.hover, hov));
                            match self.entry_pic(&e.tags) {
                                Some(t) => pics::paint(ui, &t, c.shrink(cell * 0.05), (cell * 0.2) as u8, Color32::WHITE),
                                None => draw_icon(ui, c.center(), e.tags.get("icon").filter(|i| has_icon(i)).unwrap_or("music-notes-simple"), cell * 0.55, playing && self.playing.iter().any(|n| n.key == e.key), p.sound),
                            }
                        }
                        if sounds.is_empty() { ui.painter().text(folder.center(), Align2::CENTER_CENTER, "Empty", FontId::proportional(15.0), p.faint); }
                        if r.has_focus() { ui.painter().rect_stroke(folder, round, Stroke::new(2.0_f32, p.speech), StrokeKind::Inside); }
                        let t = fit(ui, &g.name, FontId::new(16.0, theme::semi()), p.text, size);
                        ui.painter().galley(pos2(below.x - t.size().x / 2.0, below.y), t, p.text);
                        ui.painter().text(below + vec2(0.0, 21.0), Align2::CENTER_TOP, format!("{} sound{}", sounds.len(), if sounds.len() == 1 { "" } else { "s" }), FontId::proportional(13.0), p.muted);
                        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Open {}", g.name)));
                        if r.clicked() { todo.push(Do::Enter(g.name.clone())); }
                        r.context_menu(|ui| {
                            ui.set_width(190.0);
                            if menu_item(ui, &p, "folder-open", "Open") { todo.push(Do::Enter(g.name.clone())); ui.close_menu(); }
                            name_menu(ui, &p, false, &g.name, i, groups.len(), todo);
                        });
                    }
                });
                ui.add_space(12.0);
            }
        });
    }

    /// The windows for names, and before a group is deleted.
    pub fn groups_box(&mut self, ctx: &egui::Context) {
        let p = self.pal;
        let Some(b) = self.group_box.take() else { return };
        let (mut yes, mut close) = (false, false);
        let open = self.open_group().unwrap_or(DEFAULT.into());
        let mut l = self.groups();
        let (category, old, mut name, sound, mut opened) = match b {
            GroupBox::Name { category, old, name, sound, opened } => (category, old, name, sound, opened),
            GroupBox::Drop(g) => {
                let n = self.lib.sounds.iter().filter(|e| group_of(&e.tags) == g).count();
                let m = dialog(ctx, "drop-group").show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.label(RichText::new(format!("Delete {g}?")).font(FontId::new(20.0, theme::bold())));
                    ui.add(egui::Label::new(RichText::new(if n == 1 { format!("The sound in it is kept. It moves to {DEFAULT}.") } else { format!("The {n} sounds in it are kept. They move to {DEFAULT}.") }).color(p.muted)).wrap());
                    ui.add_space(10.0);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        yes = button(ui, &p, "trash", "Delete the group", Look::Stop).clicked();
                        close = button(ui, &p, "x", "Cancel", Look::Outline).clicked();
                    });
                });
                if yes { self.retag(|t| group_of(t) == g, "group", ""); l.retain(|x| x.name != g); self.save_groups(l); if self.cfg.open_group.as_ref() == Some(&g) { self.enter_group(None); } }
                else if !close && !m.should_close() { self.group_box = Some(GroupBox::Drop(g)); }
                return;
            }
        };
        let what = if category { "category" } else { "group" };
        let new = name.trim().to_string();
        let names: Vec<String> = if category { l.iter().find(|g| g.name == open).map(|g| g.categories.clone()).unwrap_or_default() } else { l.iter().map(|g| g.name.clone()).collect() };
        let taken = names.iter().any(|g| g.eq_ignore_ascii_case(&new) && Some(g) != old.as_ref());
        let m = dialog(ctx, "group").show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new(if old.is_some() { format!("Rename the {what}") } else { format!("New {what}") }).font(FontId::new(20.0, theme::bold())));
            let r = ui.add(egui::TextEdit::singleline(&mut name).hint_text(if category { "For example Loud" } else { "For example Memes" }).desired_width(f32::INFINITY).margin(egui::Margin::symmetric(9, 7)));
            if !opened { r.request_focus(); opened = true; }
            let ok = !new.is_empty() && !taken;
            if taken { ui.label(RichText::new(format!("There is already a {what} with this name.")).color(p.bad)); }
            if ok && r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { yes = true; }
            ui.add_space(8.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_enabled_ui(ok, |ui| if button(ui, &p, "check", if old.is_some() { "Rename" } else { "Create" }, Look::Confirm).clicked() { yes = true; });
                close = button(ui, &p, "x", "Cancel", Look::Outline).clicked();
            });
        });
        if !yes { if !close && !m.should_close() { self.group_box = Some(GroupBox::Name { category, old, name, sound, opened }); } return; }
        if old.as_ref() == Some(&new) { return; }
        match (category, old) {
            (false, Some(o)) => {
                self.retag(|t| group_of(t) == o, "group", &new);
                for g in l.iter_mut().filter(|g| g.name == o) { g.name = new.clone(); }
                self.save_groups(l);
                if self.cfg.open_group.as_ref() == Some(&o) { self.cfg.open_group = Some(new); }
            }
            (false, None) => {
                l.push(Group { name: new.clone(), categories: vec![] });
                self.save_groups(l);
                if let Some(k) = sound { self.group_do(Do::ToGroup(k, new)); }
            }
            (true, Some(o)) => {
                self.retag(|t| group_of(t) == open && t.get("category") == Some(&o), "category", &new);
                for g in l.iter_mut().filter(|g| g.name == open) { for c in g.categories.iter_mut().filter(|c| **c == o) { *c = new.clone(); } }
                self.save_groups(l);
                if self.board.category.as_ref() == Some(&o) { self.board.category = Some(new); }
            }
            (true, None) => {
                for g in l.iter_mut().filter(|g| g.name == open) { g.categories.push(new.clone()); }
                self.save_groups(l);
                if let Some(k) = sound { self.set_tag(Part::Sounds, &k, "category", &new); }
            }
        }
    }
}

/// Rename, move and delete, for a group or a category.
pub fn name_menu(ui: &mut Ui, p: &Palette, category: bool, name: &str, i: usize, n: usize, todo: &mut Vec<Do>) {
    ui.set_width(190.0);
    // "Default" must always exist under this name.
    let own = category || name != DEFAULT;
    for (ic, t, d, ok) in [("pencil-simple", "Rename", Do::Rename(category, name.into()), own), ("arrow-left", "Move forward", Do::Shift(category, name.into(), -1), i > 0), ("arrow-right", "Move back", Do::Shift(category, name.into(), 1), i + 1 < n), ("trash", "Delete", if category { Do::DropCategory(name.into()) } else { Do::DropGroup(name.into()) }, own)] {
        if ok && menu_item(ui, p, ic, t) { todo.push(d); ui.close_menu(); }
    }
}
/// A line in a menu that opens another menu.
pub fn sub_menu(ui: &mut Ui, p: &Palette, ic: &str, label: &str, add: impl FnOnce(&mut Ui)) {
    let mut t = egui::text::LayoutJob::default();
    let f = |font_id, color| egui::TextFormat { font_id, color, valign: egui::Align::Center, ..Default::default() };
    t.append(icon(ic), 3.0, f(FontId::new(17.0, theme::icons()), p.text));
    t.append(label, 9.0, f(FontId::proportional(14.5), p.text));
    ui.menu_button(t, |ui| { ui.set_min_width(150.0); add(ui) });
}
