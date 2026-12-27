//! Text that you can select and copy like on a website: drag over any number of
//! lines, headings, tables and code, then press Ctrl+C.

use egui::text::CCursor;
use egui::text_selection::{visuals::paint_text_selection, CursorRange};
use egui::{pos2, Color32, CursorIcon, Galley, Id, Pos2, Rect, Response, Sense, Ui};
use std::sync::Arc;

/// Piece of text and letter in it.
type Spot = (usize, usize);
struct Piece { g: Arc<Galley>, at: Pos2, /// Comes before it when copied, like a new line or a bullet.
    lead: &'static str, mark: String }

/// The text of one page as it was drawn, and what is selected in it.
#[derive(Default)]
pub struct Doc {
    pieces: Vec<Piece>,
    sel: Option<(Spot, Spot)>,


    page: Option<Id>,
    area: Option<Rect>,
    back: Option<Response>,
}

impl Doc {
    /// Before the page is drawn. Buttons and links that come later stay on top.
    pub fn begin(&mut self, ui: &mut Ui, page: Id) {
        if self.page != Some(page) { self.sel = None; self.page = Some(page); self.area = None; }
        self.pieces.clear();
        self.back = self.area.map(|r| ui.interact(r.intersect(ui.clip_rect()), page.with("text"), Sense::click_and_drag()));
    }
    /// Draws text that can be selected.
    pub fn text(&mut self, ui: &Ui, at: Pos2, g: Arc<Galley>, color: Color32, lead: &'static str, mark: &str) {
        let i = self.pieces.len();
        let mut show = g.clone();
        if let Some((a, z)) = self.range() {
            if i >= a.0 && i <= z.0 {
                let n = g.text().chars().count();
                let (from, to) = (if i == a.0 { a.1.min(n) } else { 0 }, if i == z.0 { z.1.min(n) } else { n });
                let r = CursorRange { primary: g.from_ccursor(CCursor::new(to)), secondary: g.from_ccursor(CCursor::new(from)) };
                paint_text_selection(&mut show, ui.visuals(), &r, None);
            }
        }
        ui.painter().galley(at, show, color);
        if ui.rect_contains_pointer(Rect::from_min_size(at, g.size())) && self.back.as_ref().is_some_and(|b| b.hovered() || b.dragged()) { ui.ctx().set_cursor_icon(CursorIcon::Text); }
        self.pieces.push(Piece { g, at, lead, mark: mark.into() });
    }
    fn range(&self) -> Option<(Spot, Spot)> { self.sel.map(|(a, z)| if a <= z { (a, z) } else { (z, a) }).filter(|(a, z)| a != z) }

    /// The letter closest to a point.
    fn hit(&self, p: Pos2) -> Option<Spot> {
        let far = |x: &Piece| { let r = Rect::from_min_size(x.at, x.g.size()); let dy = (r.top() - p.y).max(p.y - r.bottom()).max(0.0); let dx = (r.left() - p.x).max(p.x - r.right()).max(0.0); dy * 1000.0 + dx };
        let (i, x) = self.pieces.iter().enumerate().min_by(|a, b| far(a.1).total_cmp(&far(b.1)))?;
        // Above the text means its start, below means its end.
        if p.y > x.at.y + x.g.size().y + 6.0 { return Some((i, x.g.text().chars().count())); }
        if p.y < x.at.y - 6.0 { return Some((i, 0)); }
        Some((i, x.g.cursor_from_pos(p - x.at).ccursor.index))
    }
    fn word(&self, s: Spot) -> (Spot, Spot) {
        let t: Vec<char> = self.pieces[s.0].g.text().chars().collect();
        let ok = |c: char| c.is_alphanumeric() || c == '_' || c == '\'';
        let (mut a, mut z) = (s.1.min(t.len()), s.1.min(t.len()));
        while a > 0 && ok(t[a - 1]) { a -= 1; }
        while z < t.len() && ok(t[z]) { z += 1; }
        if a == z && z < t.len() { z += 1; }
        ((s.0, a), (s.0, z))
    }
    fn selected(&self) -> Option<String> {
        let (a, z) = self.range()?;
        let mut o = String::new();
        for (i, x) in self.pieces.iter().enumerate().take(z.0 + 1).skip(a.0) {
            let n = x.g.text().chars().count();
            let (from, to) = (if i == a.0 { a.1.min(n) } else { 0 }, if i == z.0 { z.1.min(n) } else { n });
            if i > a.0 { o += x.lead; }
            if from == 0 { o += &x.mark; }
            o.extend(x.g.text().chars().skip(from).take(to.saturating_sub(from)));
        }
        Some(o)
    }
    fn everything(&mut self) { if let Some(x) = self.pieces.last() { self.sel = Some(((0, 0), (self.pieces.len() - 1, x.g.text().chars().count()))); } }

    /// After the page is drawn: mouse, keys and the right-click menu.
    /// `area` is the whole page. Returns true for "Copy page".
    pub fn end(&mut self, ui: &mut Ui, area: Rect, menu: impl Fn(&mut Ui, &str, &str) -> bool) -> bool {
        self.area = Some(area);
        let mut page = false;
        if let Some(r) = self.back.take() {
            let at = r.interact_pointer_pos();
            if r.triple_clicked() { if let Some(s) = at.and_then(|p| self.hit(p)) { self.sel = Some(((s.0, 0), (s.0, self.pieces[s.0].g.text().chars().count()))); } }
            else if r.double_clicked() { if let Some(s) = at.and_then(|p| self.hit(p)) { self.sel = Some(self.word(s)); } }
            else if r.clicked() {
                let shift = ui.input(|i| i.modifiers.shift);
                self.sel = match (self.sel, at.and_then(|p| self.hit(p))) { (Some((a, _)), Some(z)) if shift => Some((a, z)), _ => None };
            }
            if r.drag_started_by(egui::PointerButton::Primary) {
                let from = ui.input(|i| i.pointer.press_origin()).or(at);

                self.sel = from.and_then(|p| self.hit(p)).map(|s| (s, s));
            }
            if r.dragged_by(egui::PointerButton::Primary) {
                if let (Some(p), Some((a, _))) = (ui.input(|i| i.pointer.latest_pos()), self.sel) {
                    if let Some(z) = self.hit(p) { self.sel = Some((a, z)); }
                    // Near the edge the page moves along.
                    let c = ui.clip_rect();
                    let by = if p.y < c.top() + 24.0 { c.top() + 24.0 - p.y } else if p.y > c.bottom() - 24.0 { c.bottom() - 24.0 - p.y } else { 0.0 };
                    if by != 0.0 { ui.scroll_with_delta_animation(egui::vec2(0.0, by.clamp(-60.0, 60.0) * 0.5), egui::style::ScrollAnimation::none()); ui.ctx().request_repaint(); }
                }
            }
            r.context_menu(|ui| {
                ui.set_width(150.0);
                if self.range().is_some() && menu(ui, "copy", "Copy") { if let Some(t) = self.selected() { ui.ctx().copy_text(t); } ui.close_menu(); }
                if menu(ui, "selection-all", "Select all") { self.everything(); ui.close_menu(); }
                if menu(ui, "file-text", "Copy page") { page = true; ui.close_menu(); }
            });
        }
        // Not while someone types in the search box.
        if ui.memory(|m| m.focused().is_none()) {
            if ui.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy | egui::Event::Cut))) { if let Some(t) = self.selected() { ui.ctx().copy_text(t); } }
            if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::A)) { self.everything(); }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) { self.sel = None; }
        }
        page
    }
}

/// Lays text out at the current place and draws it.
pub fn put(ui: &mut Ui, d: &mut Doc, mut job: egui::text::LayoutJob, indent: f32, color: Color32, lead: &'static str, mark: &str) -> Rect {
    job.wrap.max_width = (ui.available_width() - indent).max(40.0);
    let g = ui.fonts(|f| f.layout_job(job));
    let (r, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), g.size().y), Sense::hover());
    let r = Rect::from_min_size(pos2(r.left() + indent, r.top()), g.size());
    d.text(ui, r.min, g, color, lead, mark);
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn copies_across_lines_bullets_and_tables() {
        let ctx = egui::Context::default();
        let mut d = Doc::default();
        let _ = ctx.run(Default::default(), |ctx| { egui::CentralPanel::default().show(ctx, |ui| {
            for (t, lead, mark) in [("Beats", "", ""), ("Press Start", "\n\n", ""), ("one two", "\n", "- "), ("Name", "\n\n", ""), ("What", "\t", "")] {
                let g = ui.fonts(|f| f.layout_no_wrap(t.into(), egui::FontId::proportional(14.0), Color32::WHITE));
                let y = 20.0 * d.pieces.len() as f32;
                d.text(ui, pos2(10.0, y), g, Color32::WHITE, lead, mark);
            }
        }); });
        d.sel = Some(((2, 3), (0, 2)));
        assert_eq!(d.selected().unwrap(), "ats\n\nPress Start\n- one");
        d.everything();
        assert_eq!(d.selected().unwrap(), "Beats\n\nPress Start\n- one two\n\nName\tWhat");
        assert_eq!(d.word((2, 5)), ((2, 4), (2, 7)));
        assert_eq!(d.hit(pos2(0.0, 25.0)), Some((1, 0)));
        assert_eq!(d.hit(pos2(500.0, 45.0)), Some((2, 7)));
        d.sel = Some(((1, 1), (1, 1)));
        assert_eq!(d.selected(), None);
    }
}
