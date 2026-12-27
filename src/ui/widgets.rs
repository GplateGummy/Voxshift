//! Small building blocks shared by every tab.

use super::theme::{self, blend, Palette};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};

/// Finds an icon by its Phosphor name.
pub fn icon(name: &str) -> &'static str {
    use std::collections::HashMap;
    use std::sync::OnceLock;
    static MAP: OnceLock<HashMap<&'static str, String>> = OnceLock::new();
    let m = MAP.get_or_init(|| crate::icons_table::ICONS.iter().map(|(n, c)| (*n, c.to_string())).collect());
    m.get(name).or_else(|| m.get("waveform")).map(|s| s.as_str()).unwrap_or("?")
}
pub fn has_icon(name: &str) -> bool { crate::icons_table::ICONS.binary_search_by(|(n, _)| (*n).cmp(name)).is_ok() }

/// A solid play triangle with round corners. Its balance point sits exactly on
/// `center`, which a letter from an icon font can't promise.
fn play_shape(center: egui::Pos2, size: f32, color: Color32) -> egui::Shape {
    let (far, round) = (size * 0.53, size * 0.085);
    let mut points = vec![];
    for corner in 0..3 {
        let a = corner as f32 * std::f32::consts::TAU / 3.0;
        let c = center + egui::Vec2::angled(a) * (far - 2.0 * round);
        for i in 0..=6 { points.push(c + egui::Vec2::angled(a + (i as f32 / 6.0 - 0.5) * std::f32::consts::TAU / 3.0) * round); }
    }
    egui::Shape::convex_polygon(points, color, Stroke::NONE)
}

pub fn draw_icon(ui: &Ui, center: egui::Pos2, name: &str, size: f32, fill: bool, color: Color32) {
    if name == "play" { ui.painter().add(play_shape(center, size, color)); return; }
    ui.painter().text(center, Align2::CENTER_CENTER, icon(name), FontId::new(size, if fill { theme::icons_fill() } else { theme::icons() }), color);
}

/// Keyboard users see which control is active.
fn focus(ui: &Ui, r: &Response, p: &Palette, radius: u8) {
    if r.has_focus() { ui.painter().rect_stroke(r.rect.expand(2.0), CornerRadius::same(radius + 2), Stroke::new(2.0_f32, p.speech), StrokeKind::Outside); }
}

/// Text cut with "..." to fit a width.
pub fn fit(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut j = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
    j.wrap = egui::text::TextWrapping::truncate_at_width(width);
    ui.fonts(|f| f.layout_job(j))
}

pub enum Look {
    Plain, Quiet, Fill(Color32), Outline,
    /// Stops something. Looks as chosen in settings, red by default.
    Stop,
    /// Says yes to something. Green by default.
    Confirm,
}

/// A button with an optional icon.
pub fn button(ui: &mut Ui, p: &Palette, ic: &str, label: &str, look: Look) -> Response {
    let on = ui.is_enabled();
    let font = FontId::new(theme::BODY, theme::semi());
    let g = ui.painter().layout_no_wrap(label.into(), font, Color32::WHITE);
    let iw = if ic.is_empty() { 0.0 } else { 18.0 + if label.is_empty() { 0.0 } else { 7.0 } };
    let size = vec2(g.size().x + iw + if label.is_empty() { 14.0 } else { 26.0 }, 32.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let t = ui.ctx().animate_bool(r.id.with("h"), r.hovered() && on);
    let skin = match &look { Look::Stop => Some(p.skin(p.stop, t)), Look::Confirm => Some(p.skin(p.confirm, t)), _ => None };
    let (bg, fg) = match &look {
        Look::Stop | Look::Confirm => { let s = skin.as_ref().unwrap(); (s.bg, s.fg) }
        Look::Plain => (blend(p.raised, p.hover, t), p.text),
        Look::Quiet => (if t > 0.0 { p.raised.gamma_multiply(t) } else { Color32::TRANSPARENT }, blend(p.muted, p.text, t)),
        Look::Fill(c) => (blend(*c, p.text, t * 0.18), p.on_color),
        Look::Outline => (blend(p.hover, p.line, t), p.text),
    };
    let edge = on && matches!(look, Look::Outline);
    let (bg, fg) = if on { (bg, fg) } else { (p.raised, p.faint) };
    let rect2 = if r.is_pointer_button_down_on() { rect.shrink(1.0) } else { rect };
    ui.painter().rect_filled(rect2, CornerRadius::same(7), bg);
    if edge { ui.painter().rect_stroke(rect2, CornerRadius::same(7), Stroke::new(1.5_f32, blend(p.muted, p.text, t)), StrokeKind::Inside); }
    if let Some(c) = skin.and_then(|s| s.edge).filter(|_| on) { ui.painter().rect_stroke(rect2, CornerRadius::same(7), Stroke::new(1.5_f32, c), StrokeKind::Inside); }
    let mut x = rect.left() + if label.is_empty() { 7.0 } else { 13.0 };
    if !ic.is_empty() {
        draw_icon(ui, pos2(x + 9.0, rect.center().y), ic, 18.0, false, fg);
        x += iw;
    }
    ui.painter().galley_with_override_text_color(pos2(x, rect.center().y - g.size().y / 2.0), g, fg);
    focus(ui, &r, p, 7);
    let label = if label.is_empty() { ic } else { label }.to_string();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, on, &label));
    if on { r.on_hover_cursor(CursorIcon::PointingHand) } else { r }
}

pub fn toggle(ui: &mut Ui, p: &Palette, on: &mut bool, color: Color32) -> Response {
    let (rect, mut r) = ui.allocate_exact_size(vec2(42.0, 24.0), Sense::click());
    if r.clicked() { *on = !*on; r.mark_changed(); }
    let t = ui.ctx().animate_bool(r.id, *on);
    ui.painter().rect_filled(rect, CornerRadius::same(12), blend(p.hover, color, t));
    ui.painter().circle_filled(pos2(egui::lerp(rect.left() + 12.0..=rect.right() - 12.0, t), rect.center().y), 8.5, if t > 0.5 { p.on_color } else { p.text });
    focus(ui, &r, p, 12);
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, ui.is_enabled(), *on, ""));
    r.on_hover_cursor(CursorIcon::PointingHand)
}

/// A row of choices where one is picked.
pub fn segments<T: PartialEq + Copy>(ui: &mut Ui, p: &Palette, value: &mut T, items: &[(T, &str)]) -> bool {
    let mut changed = false;
    let font = FontId::new(14.0, theme::semi());
    let gs: Vec<_> = items.iter().map(|(_, l)| ui.painter().layout_no_wrap(l.to_string(), font.clone(), Color32::WHITE)).collect();
    let w: f32 = gs.iter().map(|g| g.size().x + 24.0).sum::<f32>() + 6.0;
    let (rect, _) = ui.allocate_exact_size(vec2(w, 32.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(8), if p.dark { p.deep } else { p.raised });
    let mut x = rect.left() + 3.0;
    for (i, ((v, l), g)) in items.iter().zip(gs).enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top() + 3.0), vec2(g.size().x + 24.0, 26.0));
        let resp = ui.interact(r, ui.id().with((rect.left() as i32, rect.top() as i32, i, l)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        let on = *value == *v;
        if on { ui.painter().rect_filled(r, CornerRadius::same(6), if p.dark { p.hover } else { p.panel }); }
        let c = if on || resp.hovered() { p.text } else { p.muted };
        ui.painter().galley_with_override_text_color(pos2(r.center().x - g.size().x / 2.0, r.center().y - g.size().y / 2.0), g, c);
        if resp.clicked() && !on { *value = *v; changed = true; }
        focus(ui, &resp, p, 6);
        x += r.width();
    }
    changed
}

pub fn search(ui: &mut Ui, p: &Palette, text: &mut String, hint: &str, width: f32) -> Response {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 32.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(7), if p.dark { p.deep } else { p.raised });
    draw_icon(ui, pos2(rect.left() + 17.0, rect.center().y), "magnifying-glass", 16.0, false, p.faint);
    let inner = Rect::from_min_max(pos2(rect.left() + 31.0, rect.top() + 5.0), pos2(rect.right() - if text.is_empty() { 6.0 } else { 28.0 }, rect.bottom() - 4.0));
    let r = ui.put(inner, egui::TextEdit::singleline(text).hint_text(RichText::new(hint).color(p.faint)).frame(false).margin(egui::Margin::symmetric(0, 2)));
    if !text.is_empty() {
        let c = Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), Vec2::splat(22.0));
        let x = ui.interact(c, r.id.with("x"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        draw_icon(ui, c.center(), "x", 14.0, false, if x.hovered() { p.text } else { p.muted });
        if x.clicked() { text.clear(); }
    }
    ui.advance_cursor_after_rect(rect);
    r
}

/// A column with a fixed size, usable inside a row.
pub fn column<R>(ui: &mut Ui, size: Vec2, f: impl FnOnce(&mut Ui) -> R) -> R {
    ui.allocate_ui_with_layout(size, egui::Layout::top_down(egui::Align::Min), |ui| { ui.set_width(size.x); f(ui) }).inner
}

/// Page title with the tools for that page on the right.
pub fn header(ui: &mut Ui, title: &str, right: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(36.0);
        ui.label(RichText::new(title).heading());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
    ui.add_space(6.0);
}

/// A message with something the user can do about it.
pub fn notice(ui: &mut Ui, p: &Palette, ic: &str, color: Color32, text: &str, action: Option<&str>) -> bool {
    let w = ui.available_width();
    let btn = action.map(|a| ui.painter().layout_no_wrap(a.into(), FontId::new(theme::BODY, theme::semi()), p.text).size().x + 26.0);
    let g = ui.painter().layout(text.into(), FontId::proportional(theme::BODY), p.text, w - 58.0 - btn.map_or(0.0, |b| b + 16.0));
    let (rect, _) = ui.allocate_exact_size(vec2(w, g.size().y.max(30.0) + 18.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(8), blend(p.bg, color, if p.dark { 0.14 } else { 0.12 }));
    draw_icon(ui, pos2(rect.left() + 24.0, rect.center().y), ic, 21.0, false, color);
    ui.painter().galley(pos2(rect.left() + 46.0, rect.center().y - g.size().y / 2.0), g, p.text);
    let (Some(a), Some(b)) = (action, btn) else { return false };
    let at = Rect::from_min_size(pos2(rect.right() - b - 10.0, rect.center().y - 16.0), vec2(b, 32.0));
    let mut hit = false;
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(at), |ui| hit = button(ui, p, "", a, Look::Plain).clicked());
    ui.advance_cursor_after_rect(rect);
    hit
}

/// Shows a hotkey as a small keycap.
pub fn keycap(ui: &Ui, right_top: egui::Pos2, key: &str, p: &Palette, on: Color32) {
    let g = ui.painter().layout_no_wrap(key.into(), FontId::new(11.5, theme::semi()), on);
    let r = Rect::from_min_size(pos2(right_top.x - g.size().x - 10.0, right_top.y), g.size() + vec2(10.0, 4.0));
    ui.painter().rect_stroke(r, CornerRadius::same(4), Stroke::new(1.0_f32, on.gamma_multiply(0.45)), StrokeKind::Inside);
    ui.painter().galley(r.min + vec2(5.0, 2.0), g, p.text);
}

/// A window in front of everything else, with the rest dimmed.
pub fn dialog(ctx: &egui::Context, id: &str) -> egui::Modal {
    let f = egui::Frame::popup(&ctx.style()).inner_margin(20).corner_radius(14);
    egui::Modal::new(egui::Id::new(id)).frame(f).backdrop_color(Color32::from_black_alpha(130))
}

/// A small round filter button.
pub fn chip(ui: &mut Ui, p: &Palette, label: &str, on: bool, color: Color32) -> Response {
    let g = ui.painter().layout_no_wrap(label.into(), FontId::new(13.5, theme::semi()), p.text);
    let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + 24.0, 28.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, label));
    ui.painter().rect_filled(rect, CornerRadius::same(14), if on { color } else if r.hovered() { p.hover } else { p.raised });
    ui.painter().galley_with_override_text_color(pos2(rect.left() + 12.0, rect.center().y - g.size().y / 2.0), g, if on { p.on_color } else { p.text });
    focus(ui, &r, p, 14);
    r.on_hover_cursor(CursorIcon::PointingHand)
}
