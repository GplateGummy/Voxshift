//! The Guide tab: the documentation, and every effect with a button to hear it.

use super::doc::{put, Doc};
use super::theme::{self, blend};
use super::voices::menu_item;
use super::widgets::*;
use super::{App, Picked};
use crate::dsp::registry::{FxSpec, ParamKind, EFFECTS};
use crate::script::project::{call, EXTRA};
use egui::text::LayoutJob;
use egui::{pos2, vec2, Color32, CornerRadius, CursorIcon, FontId, RichText, Sense, Stroke, Ui};

const PAGES: [(&str, &str, &str); 6] = [
    ("How it works", "compass", include_str!("../../docs/START.md")),
    ("Soundboard and catalog", "squares-four", include_str!("../../docs/SOUNDS.md")),
    ("Beats", "metronome", include_str!("../../docs/BEATS.md")),
    ("Text to Speech", "chat-teardrop-text", include_str!("../../docs/SPEECH.md")),
    ("Make your own", "hammer", include_str!("../../docs/OWN-EFFECTS.md")),
    ("Luau in Voxshift", "code", include_str!("../../docs/LUAU.md")),
];

#[derive(Default)]
pub struct Guide { page: usize, search: String, top: bool, trying: Option<String>, doc: Doc }

/// One sentence, spoken by the built-in voice, through one effect.
pub fn try_effect(e: &FxSpec) -> crate::dsp::Buf {
    let Ok(mut b) = crate::tts::built_in("Hello. This is how I sound now.", "vox:mid", 1.0) else { return Default::default() };
    if e.stereo { b.to_stereo(); }
    let mut p: Vec<f32> = e.params.iter().map(|p| p.default()).collect();
    // Some effects do nothing until a setting is changed, so move those.
    for (i, x) in e.params.iter().enumerate() {
        if let (ParamKind::Num { default, min, max }, true) = (x.kind, matches!(x.name, "Semitones" | "Pitch" | "Formant" | "Gain" | "Pan" | "Db" | "Hz" | "Shift" | "Low" | "Mid" | "High")) { if default == 0.0 { p[i] = if max >= 24.0 { 6.0 } else { min + (max - min) * 0.8 }; } }
    }
    crate::dsp::run_on_file(&mut *(e.make)(), &mut b, &p);
    let k = b.peak();
    if k > 0.9 { b.scale(0.9 / k); }
    b
}

impl App {
    pub fn guide_tab(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let effects = PAGES.len();
        let mut copy = false;
        header(ui, "Guide", |ui| {
            copy = button(ui, &p, "copy", "Copy page", Look::Plain).on_hover_text("Copies this whole page").clicked();
            if self.guide.page == effects { search(ui, &p, &mut self.guide.search, "Search effects", 230.0); }
        });
        let h = ui.available_height();
        ui.horizontal_top(|ui| {
            column(ui, vec2(208.0, h), |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for (i, (t, ic)) in PAGES.iter().map(|x| (x.0, x.1)).chain([("All effects", "sliders-horizontal")]).enumerate() {
                    let on = self.guide.page == i;
                    let (rect, r) = ui.allocate_exact_size(vec2(208.0, 38.0), Sense::click());
                    if on || r.hovered() || r.has_focus() { ui.painter().rect_filled(rect, CornerRadius::same(8), if on { p.raised } else { p.panel }); }
                    let c = if on { p.text } else { p.muted };
                    draw_icon(ui, pos2(rect.left() + 20.0, rect.center().y), ic, 19.0, on, c);
                    ui.painter().text(pos2(rect.left() + 38.0, rect.center().y), egui::Align2::LEFT_CENTER, t, FontId::new(15.0, theme::semi()), c);
                    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, t));
                    if r.on_hover_cursor(CursorIcon::PointingHand).clicked() { self.guide.page = i; self.guide.top = true; }
                }
            });
            ui.add_space(20.0);
            let w = ui.available_width();
            column(ui, vec2(w, h), |ui| {
                let mut s = egui::ScrollArea::vertical().id_salt(("guide", self.guide.page)).max_height(h).auto_shrink(false);
                if std::mem::take(&mut self.guide.top) { s = s.vertical_scroll_offset(0.0); }
                s.show(ui, |ui| {
                    ui.set_width((ui.available_width() - 14.0).min(760.0));
                    let mut d = std::mem::take(&mut self.guide.doc);
                    let top = ui.cursor().min;
                    d.begin(ui, ui.id().with(("page", self.guide.page)));
                    if self.guide.page == effects { self.effects_page(ui, &mut d); } else if let Some(to) = markdown(ui, &mut d, &p, PAGES[self.guide.page].2, self.cfg.code_size) {
                        self.guide.page = ["START", "SOUNDS", "BEATS", "SPEECH", "OWN-EFFECTS", "LUAU"].iter().position(|x| to.contains(x)).unwrap_or(effects);
                        self.guide.top = true;
                    }
                    let end = pos2(top.x + ui.min_rect().width(), ui.cursor().min.y.max(ui.clip_rect().bottom()));
                    copy |= d.end(ui, egui::Rect::from_min_max(top, end), |ui, ic, t| menu_item(ui, &p, ic, t));
                    self.guide.doc = d;
                    ui.add_space(30.0);
                });
            });
        });
        if copy {
            let t = if self.guide.page == effects { crate::script::project::reference() } else { PAGES[self.guide.page].2.to_string() };
            ui.ctx().copy_text(t);
            self.toast("Copied the page");
        }
    }

    pub fn tried(&mut self, name: &str, b: crate::dsp::Buf) {
        if self.guide.trying.as_deref() == Some(name) { self.guide.trying = None; self.eng.listen(name, b); }
    }

    fn effects_page(&mut self, ui: &mut Ui, d: &mut Doc) {
        let p = self.pal;
        let q = self.guide.search.trim().to_lowercase();
        let hit = |n: &str, d: &str, g: &str| q.is_empty() || n.to_lowercase().contains(&q) || d.to_lowercase().contains(&q) || g.to_lowercase().contains(&q);
        if q.is_empty() {
            put(ui, d, plain_job(&format!("{} live effects and {} other functions. Hear it plays a sentence through the effect, only for you.", EFFECTS.len(), EXTRA.len()), FontId::proportional(theme::BODY), p.muted), 0.0, p.muted, "\n", "");
        }
        let mut groups: Vec<&str> = vec![];
        for g in EFFECTS.iter().map(|e| e.group).chain(EXTRA.iter().map(|e| e.3)) { if !groups.contains(&g) { groups.push(g); } }
        let mut any = false;
        for g in groups {
            let live: Vec<_> = EFFECTS.iter().filter(|e| e.group == g && hit(e.name, e.doc, g)).collect();
            let more: Vec<_> = EXTRA.iter().filter(|e| e.3 == g && hit(e.0, e.4, g)).collect();
            if live.is_empty() && more.is_empty() { continue; }
            any = true;
            ui.add_space(14.0);
            put(ui, d, plain_job(g, FontId::new(22.0, theme::bold()), p.text), 0.0, p.text, "\n\n", "");
            for e in live {
                self.effect_head(ui, d, e.name, e.doc, Some(e));
                code(ui, d, &p, &call(e.name, "Audio"), self.cfg.code_size);
                if !e.params.is_empty() {
                    let rows: Vec<Vec<String>> = e.params.iter().map(|x| vec![x.name.into(), match x.kind {
                        ParamKind::Num { default, min, max } => format!("{default}, from {min} to {max}"),
                        ParamKind::Bool(b) => format!("{b}, or {}", !b),
                        ParamKind::Choice(l, i) => format!("{}, also {}", l[i], l.iter().enumerate().filter(|x| x.0 != i).map(|x| *x.1).collect::<Vec<_>>().join(", ")),
                    }, x.doc.into()]).collect();
                    table(ui, d, &p, &["Setting".into(), "Default".into(), "".into()], &rows);
                }
            }
            for e in more { self.effect_head(ui, d, e.0, e.4, None); code(ui, d, &p, &call(e.0, "Audio"), self.cfg.code_size); }
        }
        if !any { ui.add_space(40.0); ui.vertical_centered(|ui| ui.label(RichText::new("No effect matches").font(FontId::new(19.0, theme::bold())))); }
    }
    fn effect_head(&mut self, ui: &mut Ui, d: &mut Doc, name: &str, doc: &str, e: Option<&'static FxSpec>) {
        let p = self.pal;
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            let g = ui.fonts(|f| f.layout_job(plain_job(name, FontId::new(17.0, theme::bold()), p.text)));
            let (q, _) = ui.allocate_exact_size(vec2(g.size().x, 30.0), Sense::hover());
            d.text(ui, pos2(q.left(), q.center().y - g.size().y / 2.0), g, p.text, "\n\n", "");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let Some(e) = e else { return };
                if self.guide.trying.as_deref() == Some(name) { ui.spinner(); }
                else if button(ui, &p, "play", "Hear it", Look::Plain).clicked() {
                    self.guide.trying = Some(name.into());
                    self.pick(ui.ctx(), move || Some(Picked::Tried(e.name, try_effect(e))));
                }
            });
        });
        put(ui, d, inline(&p, doc, theme::BODY, p.muted), 0.0, p.muted, "\n", "");
    }
}

fn plain_job(t: &str, font: FontId, c: Color32) -> LayoutJob { LayoutJob::simple(t.into(), font, c, f32::INFINITY) }

/// A block of code with colours and a copy button.
fn code(ui: &mut Ui, d: &mut Doc, p: &theme::Palette, t: &str, size: f32) {
    let r = egui::Frame::new().fill(if p.dark { p.deep } else { p.raised }).corner_radius(8).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        egui::ScrollArea::horizontal().id_salt((t, ui.next_auto_id())).show(ui, |ui| {
            let g = ui.fonts(|f| f.layout_job(super::studio::paint_code(t, &FontId::monospace(size), p)));
            let (q, _) = ui.allocate_exact_size(g.size(), Sense::hover());
            d.text(ui, q.min, g, p.text, "\n\n", "");
        });
    }).response;
    let b = egui::Rect::from_center_size(r.rect.right_top() + vec2(-18.0, 18.0), vec2(26.0, 26.0));
    let c = ui.interact(b, ui.id().with(("copy", b.min.y as i32, t.len())), Sense::click()).on_hover_text("Copy").on_hover_cursor(CursorIcon::PointingHand);
    if ui.rect_contains_pointer(r.rect) { ui.painter().rect_filled(b, CornerRadius::same(6), p.raised); draw_icon(ui, b.center(), "copy", 16.0, false, if c.hovered() { p.text } else { p.muted }); }
    if c.clicked() { ui.ctx().copy_text(t.to_string()); }
    ui.add_space(2.0);
}

/// A block of text that isn't Luau, such as a list of files.
fn plain(ui: &mut Ui, d: &mut Doc, p: &theme::Palette, t: &str, size: f32) {
    egui::Frame::new().fill(if p.dark { p.deep } else { p.raised }).corner_radius(8).inner_margin(egui::Margin::symmetric(12, 9)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        put(ui, d, plain_job(t, FontId::monospace(size), p.text), 0.0, p.text, "\n\n", "");
    });
    ui.add_space(2.0);
}

/// Bold and code inside a line of text.
fn inline(p: &theme::Palette, t: &str, size: f32, color: egui::Color32) -> egui::text::LayoutJob {
    let mut j = egui::text::LayoutJob::default();
    let mut add = |s: &str, font: FontId, c, bg| if !s.is_empty() { j.append(s, 0.0, egui::TextFormat { font_id: font, color: c, background: bg, line_height: Some(size * 1.45), valign: egui::Align::Center, ..Default::default() }); };
    // Links show their text only.
    let mut clean = String::new();
    let mut rest = t;
    while let Some(i) = rest.find("](") {
        let (Some(a), Some(b)) = (rest[..i].rfind('['), rest[i..].find(')')) else { break };
        clean += &rest[..a];
        clean += &rest[a + 1..i];
        rest = &rest[i + b + 1..];
    }
    clean += rest;
    for (i, part) in clean.split('`').enumerate() {
        if i % 2 == 1 { add(part, FontId::new(size * 0.9, egui::FontFamily::Monospace), p.text, blend(p.bg, p.text, 0.1)); continue; }
        for (k, s) in part.split("**").enumerate() { if k % 2 == 1 { add(s, FontId::new(size, theme::bold()), p.text, egui::Color32::TRANSPARENT) } else { add(s, FontId::proportional(size), color, egui::Color32::TRANSPARENT) } }
    }
    j
}

fn table(ui: &mut Ui, d: &mut Doc, p: &theme::Palette, head: &[String], rows: &[Vec<String>]) {
    let w = ui.available_width();
    let n = head.len();
    // Width by the longest cell, with a fair share for long texts.
    let long: Vec<f32> = (0..n).map(|c| rows.iter().chain([&head.to_vec()]).map(|r| r.get(c).map_or(0, |x| x.chars().count())).max().unwrap_or(1).clamp(6, 46) as f32).collect();
    // Effect settings always use the same widths, so their tables line up.
    let long = if n == 3 { vec![22.0, 34.0, 44.0] } else { long };
    let sum: f32 = long.iter().sum();
    let ws: Vec<f32> = long.iter().map(|l| w * l / sum).collect();
    let mut first = true;
    let mut line = |cells: &[String], top: bool| {
        let g: Vec<_> = cells.iter().enumerate().take(n).map(|(i, c)| {
            let mut j = inline(p, c, 14.0, if top { p.muted } else { p.text });
            j.wrap.max_width = ws[i] - 14.0;
            ui.fonts(|f| f.layout_job(j))
        }).collect();
        let h = g.iter().map(|g| g.size().y).fold(0.0, f32::max) + 9.0;
        let (r, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
        let mut x = r.left();
        for (i, g) in g.into_iter().enumerate() { d.text(ui, pos2(x + 2.0, r.top() + 4.0), g, p.text, if i > 0 { "\t" } else if first { "\n\n" } else { "\n" }, ""); x += ws[i]; }
        first = false;
        ui.painter().hline(r.x_range(), r.bottom(), Stroke::new(1.0_f32, if top { p.muted.gamma_multiply(0.6) } else { p.line.gamma_multiply(0.7) }));
    };
    if head.iter().any(|h| !h.is_empty()) { line(head, true); }
    for r in rows { line(r, false); }
    ui.add_space(4.0);
}

/// Draws the small part of Markdown that the guide uses. Returns a clicked link to another page.
fn markdown(ui: &mut Ui, d: &mut Doc, p: &theme::Palette, t: &str, size: f32) -> Option<String> {
    let mut go = None;
    let mut list = false;
    let mut it = t.lines().peekable();
    ui.spacing_mut().item_spacing.y = 5.0;
    while let Some(l) = it.next() {
        if l.is_empty() { ui.add_space(3.0); list = false; continue; }
        if let Some(lang) = l.strip_prefix("```") {
            let mut b = vec![];
            for x in it.by_ref() { if x.starts_with("```") { break; } b.push(x); }
            if lang == "luau" { code(ui, d, p, &b.join("\n"), size) } else { plain(ui, d, p, &b.join("\n"), size) }
        } else if let Some(h) = l.strip_prefix("# ") { put(ui, d, plain_job(h, FontId::new(28.0, theme::bold()), p.text), 0.0, p.text, "\n\n", ""); }
        else if let Some(h) = l.strip_prefix("## ") { ui.add_space(12.0); put(ui, d, plain_job(h, FontId::new(20.0, theme::bold()), p.text), 0.0, p.text, "\n\n", ""); }
        else if let Some(h) = l.strip_prefix("### ") { ui.add_space(8.0); put(ui, d, plain_job(h, FontId::new(17.0, theme::bold()), p.text), 0.0, p.text, "\n\n", ""); }
        else if l.starts_with('|') {
            let cells = |l: &str| l.trim().trim_matches('|').split('|').map(|c| c.trim().to_string()).collect::<Vec<_>>();
            let head = cells(l);
            it.next();
            let mut rows = vec![];
            while let Some(r) = it.peek().filter(|r| r.starts_with('|')) { rows.push(cells(r)); it.next(); }
            table(ui, d, p, &head, &rows);
        } else {
            let num = l.split_once(". ").filter(|x| x.0.chars().all(|c| c.is_ascii_digit()) && !x.0.is_empty());
            let (mark, text) = if let Some(r) = l.strip_prefix("- ") { ("\u{2022}".to_string(), r) } else if let Some((n, r)) = num { (format!("{n}."), r) } else { (String::new(), l) };
            let indent = if mark.is_empty() { 0.0 } else { 18.0 };
            let copied = if mark.is_empty() { String::new() } else if num.is_some() { format!("{mark} ") } else { "- ".into() };
            let q = put(ui, d, inline(p, text, theme::BODY, p.text), indent, p.text, if list { "\n" } else { "\n\n" }, &copied);
            list = true;
            if !mark.is_empty() { ui.painter().text(pos2(q.left() - 16.0, q.top() + theme::BODY * 0.725), egui::Align2::LEFT_CENTER, mark, FontId::new(theme::BODY, theme::semi()), p.muted); }
            // A line with a link opens it when clicked.
            let link = text.split("](").nth(1).and_then(|x| x.split(')').next()).map(String::from).or_else(|| text.split_whitespace().find(|w| w.starts_with("https://")).map(|w| w.trim_end_matches(['.', ',']).to_string()));
            if let Some(k) = link { let r = ui.interact(q, ui.id().with(("link", text)), Sense::click()); if r.on_hover_text(if k.starts_with("http") { k.clone() } else { "Open this page".into() }).on_hover_cursor(CursorIcon::PointingHand).clicked() { if k.starts_with("http") { ui.ctx().open_url(egui::OpenUrl::new_tab(k)); } else { go = Some(k); } } }
        }
    }
    go
}
