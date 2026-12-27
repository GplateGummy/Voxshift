//! The one slider used everywhere: a track to drag and a box to type in.

use super::theme::{self, blend, Palette};
use super::widgets::*;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Key, Rect, Response, Sense, Stroke, StrokeKind, Ui};

#[derive(Clone, Copy)]
pub struct Slide<'a> {
    pub min: f32,
    pub max: f32,
    pub step: f32,
    pub decimals: usize,
    pub unit: &'a str,
    /// Width of everything, box included.
    pub width: f32,
    pub color: Color32,
    /// Double-click goes back to this. The track is filled from here.
    pub home: Option<f32>,
    /// Equal distances mean equal factors, for things like speed.
    pub log: bool,
    pub name: &'a str,
}
pub fn slide<'a>(p: &Palette, min: f32, max: f32) -> Slide<'a> { Slide { min, max, step: 0.0, decimals: 0, unit: "", width: 230.0, color: p.text, home: None, log: false, name: "" } }
impl<'a> Slide<'a> {
    pub fn unit(mut self, u: &'a str) -> Self { self.unit = u; self }
    pub fn dec(mut self, d: usize) -> Self { self.decimals = d; self }
    pub fn step(mut self, s: f32) -> Self { self.step = s; self }
    pub fn width(mut self, w: f32) -> Self { self.width = w; self }
    pub fn color(mut self, c: Color32) -> Self { self.color = c; self }
    pub fn home(mut self, h: f32) -> Self { self.home = Some(h); self }
    pub fn log(mut self) -> Self { self.log = true; self }
    pub fn name(mut self, n: &'a str) -> Self { self.name = n; self }

    fn to(&self, v: f32) -> f32 { let v = v.clamp(self.min, self.max); if self.log { (v / self.min).ln() / (self.max / self.min).ln() } else { (v - self.min) / (self.max - self.min).max(1e-9) } }
    fn from(&self, t: f32) -> f32 { let t = t.clamp(0.0, 1.0); if self.log { self.min * (self.max / self.min).powf(t) } else { self.min + (self.max - self.min) * t } }
    fn snap(&self, v: f32) -> f32 {
        let s = if self.step > 0.0 { self.step } else { 10f32.powi(-(self.decimals as i32)) };
        // Going through text keeps 0.30000001 away.
        let x = ((v / s).round() as f64 * s as f64) as f32;
        format!("{x:.4}").parse::<f32>().unwrap_or(x).clamp(self.min, self.max)
    }

    /// Track and box. The answer has `changed()` set when the value moved.
    pub fn show(self, ui: &mut Ui, p: &Palette, v: &mut f32) -> Response {
        let bw = box_width(ui, self.min, self.max, self.decimals, self.unit);
        let (all, _) = ui.allocate_exact_size(vec2(self.width.max(bw + 50.0), 30.0), Sense::hover());
        let track = Rect::from_min_max(all.min, pos2(all.right() - bw - 10.0, all.bottom()));
        let mut r = ui.interact(track, ui.id().with(("slide", ui.next_auto_id(), self.name)), Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
        ui.skip_ahead_auto_ids(1);
        let before = *v;
        let (a, b) = (track.left() + 9.0, track.right() - 9.0);
        if r.clicked() || r.dragged() { if let Some(q) = r.interact_pointer_pos() { *v = self.snap(self.from((q.x - a) / (b - a))); r.request_focus(); } }
        if r.double_clicked() { if let Some(h) = self.home { *v = h; } }
        if r.has_focus() {
            ui.memory_mut(|m| m.set_focus_lock_filter(r.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
            let s = if self.step > 0.0 { self.step } else { 10f32.powi(-(self.decimals as i32)) };
            let big = ((self.max - self.min) / 100.0).max(s);
            ui.input(|i| { if i.key_pressed(Key::ArrowRight) { *v = self.snap(*v + big); } if i.key_pressed(Key::ArrowLeft) { *v = self.snap(*v - big); } });
        }
        let h = ui.ctx().animate_bool(r.id.with("h"), (r.hovered() || r.dragged()) && ui.is_enabled());
        let y = track.center().y;
        let on = ui.is_enabled();
        let col = if on { self.color } else { p.faint };
        let x = |v: f32| a + (b - a) * self.to(v);
        ui.painter().rect_filled(Rect::from_min_max(pos2(a - 2.0, y - 2.5), pos2(b + 2.0, y + 2.5)), CornerRadius::same(3), p.line);
        // Sliders with a middle, like pitch, are filled from the middle.
        let zero = if self.min < 0.0 && self.max > 0.0 { x(0.0) } else if self.log { self.home.map_or(a, x) } else { a - 2.0 };
        let k = x(*v);
        ui.painter().rect_filled(Rect::from_x_y_ranges(zero.min(k)..=zero.max(k), y - 2.5..=y + 2.5), CornerRadius::same(3), col);
        if zero > a { ui.painter().rect_filled(Rect::from_center_size(pos2(zero, y), vec2(2.0, 11.0)), CornerRadius::same(1), p.faint); }
        ui.painter().circle(pos2(k, y), 7.0 + h, col, Stroke::new(3.0_f32, if p.dark { p.bg } else { p.panel }));
        if r.has_focus() { ui.painter().circle_stroke(pos2(k, y), 11.0, Stroke::new(2.0_f32, p.speech)); }
        let (now, name) = (*v as f64, self.name.to_string());
        r.widget_info(|| egui::WidgetInfo::slider(on, now, &name));
        let bx = Rect::from_min_size(pos2(all.right() - bw, all.top() + 1.0), vec2(bw, 28.0));
        value_box(ui, p, bx, r.id.with("box"), v, self.min, self.max, self.decimals, self.unit, false);
        ui.advance_cursor_after_rect(all);
        if *v != before { r.mark_changed(); }
        r
    }
}

fn number(v: f32, dec: usize) -> String { let s = format!("{v:.dec$}"); if s.trim_start_matches('-').chars().all(|c| c == '0' || c == '.') { s.trim_start_matches('-').into() } else { s } }

fn box_width(ui: &Ui, min: f32, max: f32, dec: usize, unit: &str) -> f32 {
    let w = |s: String, f: f32| ui.painter().layout_no_wrap(s, FontId::new(f, theme::semi()), Color32::WHITE).size().x;
    let n = w(number(min, dec), 14.0).max(w(number(max, dec), 14.0));
    (n + if unit.is_empty() { 0.0 } else { w(unit.into(), 12.5) + 4.0 } + 18.0).clamp(62.0, 96.0)
}

/// A box with a number in it. Click it, type, press Enter.
pub fn value_box(ui: &mut Ui, p: &Palette, rect: Rect, id: Id, v: &mut f32, min: f32, max: f32, dec: usize, unit: &str, small: bool) -> bool {
    let held: Option<String> = ui.data(|d| d.get_temp(id));
    let mut s = held.clone().unwrap_or_else(|| number(*v, dec));
    let open = held.is_some();
    let hov = ui.rect_contains_pointer(rect) && ui.is_enabled();
    let size = if small { 12.5 } else { 14.0 };
    let round = CornerRadius::same(if small { 5 } else { 7 });
    ui.painter().rect_filled(rect, round, if p.dark { p.deep } else { p.bg });
    ui.painter().rect_stroke(rect, round, Stroke::new(1.0_f32, if open { p.speech } else if hov { p.muted } else { p.line }), StrokeKind::Inside);
    let unit_w = if unit.is_empty() { 0.0 } else { ui.painter().text(pos2(rect.right() - 7.0, rect.center().y), Align2::RIGHT_CENTER, unit, FontId::new(size - 1.5, theme::semi()), p.faint).width() + 3.0 };
    let inner = Rect::from_min_max(rect.min + vec2(5.0, 1.0), pos2(rect.right() - 7.0 - unit_w, rect.bottom() - 1.0));
    let r = ui.scope_builder(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
        let f = FontId::new(size, theme::semi());
        ui.add_sized(inner.size(), egui::TextEdit::singleline(&mut s).id(id).frame(false).font(f).text_color(if ui.is_enabled() { p.text } else { p.faint }).horizontal_align(egui::Align::RIGHT).vertical_align(egui::Align::Center).margin(egui::Margin::ZERO).clip_text(true))
    }).inner;
    ui.advance_cursor_after_rect(rect);
    let r = if r.has_focus() { r } else { r.on_hover_text("Click to type a number").on_hover_cursor(CursorIcon::Text) };
    if r.gained_focus() {
        // Everything is selected, so typing replaces the old number.
        let mut st = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
        st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(s.chars().count()))));
        st.store(ui.ctx(), id);
    }
    let set = |v: &mut f32, s: &str| -> bool {
        let t: String = s.replace(',', ".").chars().filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-').collect();
        let Ok(x) = t.parse::<f32>() else { return false };
        let x = x.clamp(min, max);
        if (x - *v).abs() < 1e-6 { return false; }
        *v = x;
        true
    };
    if r.has_focus() {
        let (up, down) = ui.input(|i| (i.key_pressed(Key::ArrowUp), i.key_pressed(Key::ArrowDown)));
        if up || down {
            let st = 10f32.powi(-(dec as i32));
            set(v, &s);
            *v = (*v + if up { st } else { -st }).clamp(min, max);
            ui.data_mut(|d| d.insert_temp(id, number(*v, dec)));
            return true;
        }
        ui.data_mut(|d| d.insert_temp(id, s));
        return false;
    }
    if open {
        ui.data_mut(|d| d.remove::<String>(id));
        if !ui.input(|i| i.key_pressed(Key::Escape)) { return set(v, &s); }
    }
    false
}

/// Shows 0 to 1 as 0% to 100%.
pub fn percent(ui: &mut Ui, p: &Palette, s: Slide, v: &mut f32) -> Response {
    let mut x = (*v * 1000.0).round() / 10.0;
    let r = s.unit("%").show(ui, p, &mut x);
    if r.changed() { *v = x / 100.0; }
    r
}

/// A square button that hangs on to the side of something else.
pub fn side_button(ui: &Ui, p: &Palette, rect: Rect, id: Id, ic: &str, on: bool, tip: &str) -> Response {
    let r = ui.interact(rect, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let round = CornerRadius { nw: 0, sw: 0, ne: 8, se: 8 };
    let (bg, fg) = if on { (p.stop_color(), p.on(p.stop_color())) } else { (blend(if p.dark { p.raised } else { p.hover }, if p.dark { p.hover } else { p.line }, ui.ctx().animate_bool(id, r.hovered())), p.text) };
    ui.painter().rect_filled(rect, round, bg);
    draw_icon(ui, rect.center(), ic, 18.0, on, fg);
    if r.has_focus() { ui.painter().rect_stroke(rect, round, Stroke::new(2.0_f32, p.speech), StrokeKind::Inside); }
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, on, tip));
    r.on_hover_text(tip)
}
