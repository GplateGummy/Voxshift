//! The "Add sounds" window: pair audio files with their Luau files.

use super::theme::{self, blend, Palette};
use super::widgets::*;
use super::App;
use crate::media;
use crate::script::meta;
use crate::script::project::Part;
use egui::{pos2, vec2, Color32, CornerRadius, CursorIcon, FontId, Mesh, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui};
use std::path::PathBuf;

/// Pairs get a colour from this list. Far enough apart to tell at a glance.
const COLORS: [u32; 8] = [0xFF8F6B, 0x8FC7FF, 0xFFC857, 0x6FD69A, 0xD79BFF, 0xFF8FC0, 0x5FD9D9, 0xC9D36B];

pub struct Importer {
    audio: Vec<PathBuf>,
    scripts: Vec<(PathBuf, Result<(), String>)>,
    /// For each script, the audio file it belongs to.
    pair: Vec<Option<usize>>,
    held: Option<Held>,
    error: Option<String>,
}
#[derive(Clone, Copy, PartialEq)]
enum Held { Audio(usize), Script(usize) }

fn name(p: &std::path::Path) -> String { p.file_name().unwrap_or_default().to_string_lossy().into_owned() }
fn color(i: usize) -> Color32 { let c = COLORS[i % 8]; Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8) }

impl Importer {
    fn add(&mut self, files: Vec<PathBuf>) {
        for f in files {
            if media::is_audio(&f) {
                if !self.audio.contains(&f) { self.audio.push(f); }
            } else if f.extension().is_some_and(|e| e == "luau" || e == "lua") && !self.scripts.iter().any(|s| s.0 == f) {
                let ok = std::fs::read_to_string(&f).map_err(|e| e.to_string()).and_then(|t| {
                    crate::script::vm::check_syntax(&name(&f), &t)?;
                    match meta::read_import(&t, "x")?.len() { 1 => Ok(()), n => Err(format!("it has {n} functions, but a sound script must have exactly one")) }
                });
                self.scripts.push((f, ok));
                self.pair.push(None);
            }
        }
        // Files with the same name go together.
        for i in 0..self.scripts.len() {
            if self.pair[i].is_some() || self.scripts[i].1.is_err() { continue; }
            let s = self.scripts[i].0.file_stem().unwrap_or_default().to_ascii_lowercase();
            self.pair[i] = self.audio.iter().position(|a| a.file_stem().unwrap_or_default().to_ascii_lowercase() == s).filter(|a| !self.pair.contains(&Some(*a)));
        }
    }
    fn link(&mut self, a: usize, s: usize) {
        self.pair.iter_mut().for_each(|p| if *p == Some(a) { *p = None });
        self.pair[s] = Some(a);
        self.held = None;
    }
    fn click(&mut self, h: Held) {
        match (self.held, h) {
            (Some(Held::Audio(a)), Held::Script(s)) | (Some(Held::Script(s)), Held::Audio(a)) => self.link(a, s),
            // Clicking something that is already paired takes the pair apart.
            (_, Held::Audio(a)) if self.pair.contains(&Some(a)) => { self.pair.iter_mut().for_each(|p| if *p == Some(a) { *p = None }); self.held = None; }
            (_, Held::Script(s)) if self.pair[s].is_some() => { self.pair[s] = None; self.held = None; }
            (Some(x), h) if x == h => self.held = None,
            _ => self.held = Some(h),
        }
    }
    fn remove(&mut self, h: Held) {
        self.held = None;
        match h {
            Held::Audio(a) => { self.audio.remove(a); self.pair.iter_mut().for_each(|p| *p = match *p { Some(x) if x == a => None, Some(x) if x > a => Some(x - 1), x => x }); }
            Held::Script(s) => { let _ = self.scripts.remove(s); self.pair.remove(s); }
        }
    }
}

impl App {
    pub fn start_import(&mut self, files: Vec<PathBuf>) {
        let i = self.importer.get_or_insert_with(|| Importer { audio: vec![], scripts: vec![], pair: vec![], held: None, error: None });
        i.add(files);
        if i.audio.is_empty() && i.scripts.is_empty() { self.importer = None; return self.fail("Those files are not sounds. Voxshift can use mp3, wav, ogg, flac, m4a and aac."); }
        // Nothing to decide when there are only audio files.
        if i.scripts.is_empty() { self.finish_import(); }
    }

    fn finish_import(&mut self) {
        let (Some(i), Some(p)) = (self.importer.take(), self.lib.project.clone()) else { return };
        let r: Result<Vec<_>, String> = i.audio.iter().enumerate().map(|(a, f)| {
            let s = i.pair.iter().position(|x| *x == Some(a)).map(|s| i.scripts[s].0.as_path());
            crate::import::sound(&p, f, s)
        }).collect();
        match r {
            Ok(mut new) => {
                // Sounds go into the group that is open.
                let group = self.put_in_group(&mut new);
                let n = new.len();
                let first = new[0].tags.get("name").unwrap_or("sound").to_string();
                if self.change(Part::Sounds, |s| meta::add(s, &new).map(|r| r.0)).is_some() { self.toast(if n == 1 { format!("Added {first} to {group}") } else { format!("Added {n} sounds to {group}") }); }
            }
            Err(e) if i.scripts.is_empty() => self.fail(e),
            Err(e) => self.importer = Some(Importer { error: Some(e), ..i }),
        }
    }

    pub fn import_box(&mut self, ctx: &egui::Context) {
        let p = self.pal;
        let Some(mut i) = self.importer.take() else { return };
        let (mut submit, mut cancel, mut more) = (false, false, false);
        let mut remove = None;
        let lonely = i.pair.iter().filter(|p| p.is_none()).count();
        let m = dialog(ctx, "import").show(ctx, |ui| {
            ui.set_width(640.0);
            ui.label(RichText::new("Match sounds with their scripts").font(FontId::new(21.0, theme::bold())));
            ui.add(egui::Label::new(RichText::new("Files with the same name are matched for you. To match others, click a sound, then its script. Click a matched one to undo it.").color(p.muted)).wrap());
            ui.add_space(8.0);
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                ui.columns(2, |c| {
                    c[0].label(RichText::new("Sounds").font(FontId::new(15.0, theme::semi())).color(p.muted));
                    c[1].label(RichText::new("Scripts").font(FontId::new(15.0, theme::semi())).color(p.muted));
                    for a in 0..i.audio.len() {
                        let on = i.pair.contains(&Some(a));
                        let (hit, x) = chip(&mut c[0], &p, "file-audio", &name(&i.audio[a]), on.then(|| color(a)), i.held == Some(Held::Audio(a)), None);
                        if hit { i.click(Held::Audio(a)); }
                        if x { remove = Some(Held::Audio(a)); }
                    }
                    for s in 0..i.scripts.len() {
                        let bad = i.scripts[s].1.as_ref().err().cloned();
                        let (hit, x) = chip(&mut c[1], &p, "file-code", &name(&i.scripts[s].0), i.pair[s].map(color), i.held == Some(Held::Script(s)), bad.as_deref());
                        if hit && bad.is_none() { i.click(Held::Script(s)); }
                        if x { remove = Some(Held::Script(s)); }
                    }
                });
            });
            ui.add_space(6.0);
            if let Some(e) = &i.error { ui.add(egui::Label::new(RichText::new(e).color(p.bad)).wrap()); }
            ui.horizontal(|ui| {
                more = button(ui, &p, "plus", "Add files", Look::Outline).clicked();
                let t = if i.audio.is_empty() { "Add at least one sound.".into() } else if lonely > 0 { format!("{lonely} script{} a match.", if lonely == 1 { " needs" } else { "s need" }) } else { String::new() };
                ui.label(RichText::new(t).color(p.muted).small());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_enabled_ui(lonely == 0 && !i.audio.is_empty(), |ui| submit = button(ui, &p, "check", &format!("Add {} sound{}", i.audio.len(), if i.audio.len() == 1 { "" } else { "s" }), Look::Confirm).clicked());
                    cancel = button(ui, &p, "x", "Cancel", Look::Outline).clicked();
                });
            });
        });
        if let Some(h) = remove { i.remove(h); }
        if more { self.pick_sounds(ctx); }
        if cancel || m.should_close() { return; }
        self.importer = Some(i);
        if submit { self.finish_import(); }
    }
}

/// A file with a soft round glow in the colour of its pair.
fn chip(ui: &mut Ui, p: &Palette, ic: &str, text: &str, pair: Option<Color32>, held: bool, bad: Option<&str>) -> (bool, bool) {
    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
    let round = CornerRadius::same(10);
    ui.painter().rect_filled(rect, round, if r.hovered() { p.hover } else { p.raised });
    let at = pos2(rect.left() + 26.0, rect.center().y);
    if let Some(c) = pair { glow(ui, rect, at, 170.0, blend(p.raised, c, 0.75), if r.hovered() { p.hover } else { p.raised }); }
    if held { ui.painter().rect_stroke(rect, round, Stroke::new(2.0_f32, p.text), StrokeKind::Inside); }
    draw_icon(ui, at, ic, 24.0, pair.is_some(), if bad.is_some() { p.bad } else if pair.is_some() { p.on_color } else { p.muted });
    let sub = bad.map(|b| format!("Can't use this: {b}")).or(held.then(|| "Now click its match".into()));
    let w = rect.width() - 84.0;
    let y = rect.center().y - if sub.is_some() { 17.0 } else { 9.0 };
    ui.painter().galley(pos2(rect.left() + 50.0, y), fit(ui, text, FontId::new(15.0, theme::semi()), p.text, w), p.text);
    if let Some(s) = &sub { let c = if bad.is_some() { p.bad } else { p.muted }; ui.painter().galley(pos2(rect.left() + 50.0, y + 18.0), fit(ui, s, FontId::proportional(12.5), c, w), c); }
    let b = Rect::from_center_size(pos2(rect.right() - 20.0, rect.center().y), vec2(28.0, 28.0));
    let x = ui.interact(b, r.id.with("x"), Sense::click()).on_hover_text("Leave this file out").on_hover_cursor(CursorIcon::PointingHand);
    draw_icon(ui, b.center(), "x", 14.0, false, if x.hovered() { p.text } else { p.muted });
    let hit = r.clicked() && !x.hovered();
    if let Some(b) = bad { r.on_hover_text(b); } else { r.on_hover_cursor(CursorIcon::PointingHand); }
    (hit, x.clicked())
}

/// A radial gradient that follows the chip's rounded corners.
fn glow(ui: &Ui, chip: Rect, c: Pos2, radius: f32, inner: Color32, outer: Color32) {
    const TURNS: u32 = 96;
    const RINGS: u32 = 18;
    let round = 10.0;
    let r = chip.shrink(0.5);
    let inside = |q: Pos2| {
        let near = pos2(q.x.clamp(r.left() + round, r.right() - round), q.y.clamp(r.top() + round, r.bottom() - round));
        near.distance(q) <= round
    };
    let mut m = Mesh::default();
    m.colored_vertex(c, inner);
    for i in 0..TURNS {
        let a = i as f32 / TURNS as f32 * std::f32::consts::TAU;
        let d = vec2(a.cos(), a.sin());
        // Find where this direction leaves the chip.
        let (mut lo, mut hi) = (0.0f32, chip.width());
        for _ in 0..14 { let mid = (lo + hi) / 2.0; if inside(c + d * mid) { lo = mid } else { hi = mid } }
        for k in 1..=RINGS {
            let far = lo.min(radius) * k as f32 / RINGS as f32;
            let t = ((far - 20.0) / (radius - 20.0)).clamp(0.0, 1.0);
            m.colored_vertex(c + d * far, blend(inner, outer, t * t * (3.0 - 2.0 * t)));
        }
    }
    for i in 0..TURNS {
        let (a, b) = (1 + i * RINGS, 1 + ((i + 1) % TURNS) * RINGS);
        m.add_triangle(0, a, b);
        for k in 0..RINGS - 1 {
            m.add_triangle(a + k, a + k + 1, b + k + 1);
            m.add_triangle(a + k, b + k + 1, b + k);
        }
    }
    ui.painter().add(Shape::mesh(m));
}
