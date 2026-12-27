//! Catalog: find sounds online, listen, and add them with one click.

use super::pics::{self, Pic};
use super::theme::{self, blend};
use super::widgets::*;
use super::{App, Picked};
use crate::catalog::{self, Item, ItemKey, Page, Source};
use crate::engine::Kind;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use std::collections::HashSet;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::Arc;

pub struct Browse {
    source: Source,
    query: String,
    /// What the shown results belong to.
    shown: String,
    items: Vec<Item>,
    page: u32,
    more: bool,
    busy: bool,
    error: Option<String>,
    /// Counts searches, so late answers are ignored.
    turn: Arc<AtomicU32>,
    started: bool,
    adding: HashSet<String>,
    added: HashSet<String>,
    fetching: Option<String>,
}
impl Default for Browse {
    fn default() -> Self { Browse { source: Source::MyInstants, query: String::new(), shown: String::new(), items: vec![], page: 0, more: false, busy: false, error: None, turn: Default::default(), started: false, adding: Default::default(), added: Default::default(), fetching: None } }
}

const IDEAS: [&str; 10] = ["bruh", "vine boom", "laugh", "fail", "wow", "drum roll", "crickets", "alarm", "anime", "cat"];

impl App {
    fn look_up(&mut self, ctx: &egui::Context, fresh: bool) {
        let b = &mut self.browse;
        if fresh { b.items.clear(); b.page = 0; b.shown = b.query.trim().into(); }
        b.busy = true;
        b.error = None;
        b.started = true;
        let turn = b.turn.fetch_add(1, Relaxed) + 1;
        let (s, q, n) = (b.source, b.shown.clone(), b.page + 1);
        self.pick(ctx, move || Some(Picked::Found(turn, catalog::search(s, &q, n))));
    }
    pub fn found(&mut self, turn: u32, r: Result<Page, String>) {
        let b = &mut self.browse;
        if turn != b.turn.load(Relaxed) { return; }
        b.busy = false;
        match r {
            Ok(p) => { b.page += 1; b.more = p.more && !p.items.is_empty(); for i in p.items { if !b.items.iter().any(|x| x.id == i.id) { b.items.push(i); } } }
            Err(e) => b.error = Some(e),
        }
    }
    pub fn heard(&mut self, id: String, r: Result<crate::dsp::Buf, String>) {
        if self.browse.fetching.as_ref() != Some(&id) { return; }
        self.browse.fetching = None;
        match r { Ok(a) => self.eng.listen(&id, a), Err(e) => self.fail(e) }
    }
    pub fn catalog_added(&mut self, id: String, r: Result<crate::script::meta::NewEntry, String>) {
        self.browse.adding.remove(&id);
        match r {
            Ok(mut e) => {
                let g = self.put_in_group(std::slice::from_mut(&mut e));
                let n = e.tags.get("name").unwrap_or("sound").to_string();
                if self.change(crate::script::project::Part::Sounds, |s| crate::script::meta::add(s, &[e]).map(|r| r.0)).is_some() { self.browse.added.insert(id); self.toast(format!("Added {n} to {g} on your soundboard")); }
            }
            Err(e) => self.fail(e),
        }
    }

    pub fn catalog_tab(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let mut go = false;
        header(ui, "Catalog", |ui| {
            let src = self.browse.source;
            if button(ui, &p, "arrow-square-out", "Open the site", Look::Quiet).clicked() { ui.ctx().open_url(egui::OpenUrl::new_tab(src.site(&self.browse.query))); }
        });
        ui.horizontal(|ui| {
            let all: Vec<(Source, &str)> = Source::ALL.iter().map(|s| (*s, s.name())).collect();
            if segments(ui, &p, &mut self.browse.source, &all) { go = true; }
            let w = (ui.available_width() - 110.0).min(420.0);
            let r = search(ui, &p, &mut self.browse.query, "What are you looking for?", w);
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) { go = true; }
            if button(ui, &p, "magnifying-glass", "Search", Look::Fill(p.sound)).clicked() { go = true; }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for i in IDEAS { if chip(ui, &p, i, self.browse.shown == i, p.sound).clicked() { self.browse.query = i.into(); go = true; } }
        });
        ui.label(RichText::new(self.browse.source.about()).small().color(p.muted));
        if go || !self.browse.started { self.look_up(ui.ctx(), true); }

        let mut act: Option<(usize, bool)> = None;
        let mut more = false;
        let mut again = false;
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let w = ui.available_width() - 10.0;
            let gap = 10.0;
            let cols = ((w + gap) / (166.0 + gap)).floor().max(1.0);
            let cw = (w - gap * (cols - 1.0)) / cols;
            let n = self.browse.items.len();
            for row in (0..n).step_by(cols as usize) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for i in row..(row + cols as usize).min(n) { if let Some(add) = self.catalog_tile(ui, i, cw) { act = Some((i, add)); } }
                });
                ui.add_space(2.0);
            }
            ui.add_space(8.0);
            ui.vertical_centered(|ui| {
                if let Some(e) = self.browse.error.clone() {
                    ui.add_space(20.0);
                    ui.label(RichText::new("That didn't work").font(FontId::new(19.0, theme::bold())));
                    ui.label(RichText::new(e).color(p.muted));
                    if button(ui, &p, "arrow-clockwise", "Try again", Look::Plain).clicked() { again = true; }
                } else if self.browse.busy {
                    ui.add_space(12.0);
                    ui.spinner();
                } else if n == 0 {
                    ui.add_space(30.0);
                    ui.label(RichText::new("Nothing found").font(FontId::new(19.0, theme::bold())));
                    ui.label(RichText::new("Try another word. English words find the most.").color(p.muted));
                } else if self.browse.more && button(ui, &p, "arrow-down", "Show more", Look::Plain).clicked() { more = true; }
            });
            ui.add_space(20.0);
        });
        if more { self.look_up(ui.ctx(), false); }
        if again { let f = self.browse.items.is_empty(); self.look_up(ui.ctx(), f); }
        let Some((i, add)) = act else { return };
        let it = self.browse.items[i].clone();
        if add {
            let Some(pr) = self.lib.project.clone() else { return };
            self.browse.adding.insert(it.id.clone());
            self.pick(ui.ctx(), move || Some(Picked::Added(it.id.clone(), crate::import::from_catalog(&pr, &it))));
        } else if self.playing.iter().any(|n| n.kind == Kind::Catalog && n.key.to_string() == it.id) {
            self.eng.stop(Kind::Catalog, &crate::script::meta::Key::Str(it.id));
        } else {
            self.browse.fetching = Some(it.id.clone());
            self.pick(ui.ctx(), move || Some(Picked::Heard(it.id.clone(), catalog::fetch(&it).and_then(|(b, e)| crate::media::decode(b, Some(e))))));
        }
    }

    /// `Some(true)` = add, `Some(false)` = listen.
    fn catalog_tile(&self, ui: &mut Ui, i: usize, w: f32) -> Option<bool> {
        let p = self.pal;
        let it = &self.browse.items[i];
        let (rect, r) = ui.allocate_exact_size(vec2(w, 172.0), Sense::click());
        let hov = ui.ctx().animate_bool(r.id, ui.rect_contains_pointer(rect));
        ui.painter().rect_filled(rect, CornerRadius::same(14), blend(p.panel, p.raised, hov));
        let now = self.playing.iter().find(|n| n.kind == Kind::Catalog && n.key.to_string() == it.id);
        let c = pos2(rect.center().x, rect.top() + 56.0);
        let s = 88.0 + hov * 4.0;
        let br = Rect::from_center_size(c, Vec2::splat(s));
        match self.pics.get(&Pic::Web(Box::new(ItemKey(it.clone())))) {
            Some(t) => pics::paint(ui, &t, br, if it.picture.is_some() { 16 } else { 0 }, Color32::WHITE),
            None => { ui.painter().circle_filled(c, 40.0, Color32::from_rgb(it.color[0], it.color[1], it.color[2])); }
        }
        let wait = self.browse.fetching.as_ref() == Some(&it.id);
        if hov > 0.02 || now.is_some() || wait {
            ui.painter().circle_filled(c, 20.0, Color32::from_black_alpha(if now.is_some() || wait { 170 } else { (170.0 * hov) as u8 }));
            if wait { ui.put(Rect::from_center_size(c, Vec2::splat(22.0)), egui::Spinner::new().color(Color32::WHITE)); ui.advance_cursor_after_rect(rect); } else { if now.is_some() { ui.painter().circle_filled(c, 20.0, p.stop_color()); } draw_icon(ui, c, if now.is_some() { "stop" } else { "play" }, 20.0, true, if now.is_some() { p.on(p.stop_color()) } else { Color32::WHITE }); }
        }
        if let Some(n) = now {
            let mut b = Rect::from_min_size(pos2(rect.left() + 14.0, rect.top() + 106.0), vec2(w - 28.0, 3.0));
            ui.painter().rect_filled(b, CornerRadius::same(2), p.line);
            b.set_width(b.width() * n.at);
            ui.painter().rect_filled(b, CornerRadius::same(2), p.sound);
        }
        let g = fit(ui, &it.title, FontId::new(14.0, theme::semi()), p.text, w - 16.0);
        ui.painter().galley(pos2(rect.center().x - g.size().x / 2.0, rect.top() + 113.0), g, p.text);
        // Foot: licence on the left, Add on the right.
        let info = it.seconds.map_or(it.licence.clone(), |s| format!("{s:.1} s, {}", it.licence));
        ui.painter().galley(pos2(rect.left() + 10.0, rect.bottom() - 25.0), fit(ui, &info, FontId::proportional(11.5), p.muted, w - 62.0), p.muted);
        let done = self.browse.added.contains(&it.id);
        let b = Rect::from_center_size(pos2(rect.right() - 26.0, rect.bottom() - 22.0), Vec2::splat(34.0));
        let ar = ui.interact(b, r.id.with("add"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        ar.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Add {}", it.title)));
        if self.browse.adding.contains(&it.id) {
            ui.put(b.shrink(6.0), egui::Spinner::new().color(p.sound));
            ui.advance_cursor_after_rect(rect);
        } else {
            ui.painter().circle_filled(b.center(), if ar.hovered() { 17.0 } else { 15.5 }, if done { p.confirm_color() } else { p.sound });
            draw_icon(ui, b.center(), if done { "check" } else { "plus" }, 18.0, false, if done { p.on(p.confirm_color()) } else { p.on_color });
        }
        let hit = if ar.clicked() && !self.browse.adding.contains(&it.id) { Some(true) } else if r.clicked() { Some(false) } else { None };
        if r.has_focus() { ui.painter().rect_stroke(rect, CornerRadius::same(14), Stroke::new(2.0_f32, p.speech), StrokeKind::Inside); }
        ar.on_hover_text(if done { "Already added. Click to add it again" } else { "Add to my soundboard" });
        let tip = [Some(it.title.clone()), (!it.by.is_empty()).then(|| format!("By {}", it.by)), Some(it.licence.clone())].into_iter().flatten().collect::<Vec<_>>().join("\n");
        r.on_hover_text(tip).on_hover_cursor(CursorIcon::PointingHand);
        let _ = Align2::CENTER_CENTER;
        hit
    }
}
