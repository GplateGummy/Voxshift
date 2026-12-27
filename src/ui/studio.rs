//! Studio: the code editor, the effect list and the output log.

use super::theme::{self, Palette};
use super::widgets::*;
use super::App;
use crate::dsp::registry::EFFECTS;
use crate::engine::prep::PrepCmd;
use crate::engine::Library;
use crate::script::project::{example, insert_effect, Part, EXTRA};
use crate::script::vm::Level;
use egui::text::{LayoutJob, TextFormat};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, FontId, RichText, Sense, Ui};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

#[derive(Default)]
struct Doc { text: String, disk: String }

pub struct Studio {
    docs: [Doc; 3],
    part: Part,
    dir: Option<std::path::PathBuf>,
    jump: Option<usize>,
    help: bool,
    find: String,
    cache: Option<(u64, Arc<LayoutJob>)>,
    /// The last selection in the editor, kept when the effect list is clicked.
    sel: (usize, usize),
    insert: Option<String>,
}
impl Default for Studio {
    fn default() -> Self { Studio { docs: Default::default(), part: Part::Main, dir: None, jump: None, help: true, find: String::new(), cache: None, sel: (0, 0), insert: None } }
}
impl Studio {
    pub fn is_dirty(&self, p: Part) -> bool { self.docs[p as usize].text != self.docs[p as usize].disk }
    pub fn dirty(&self) -> bool { Part::ALL.iter().any(|p| self.is_dirty(*p)) }
    pub fn jump(&mut self, p: Part, line: usize) { self.part = p; self.jump = Some(line); }
    /// Takes over what changed on disk, but never throws away unsaved typing.
    pub fn refresh(&mut self, l: &Library) {
        if l.project.is_none() { *self = Studio::default(); return; }
        let new = self.dir != l.dir;
        self.dir = l.dir.clone();
        for p in Part::ALL {
            let t = &l.text[p as usize];
            if t.is_empty() { continue; }
            let clean = !self.is_dirty(p);
            let d = &mut self.docs[p as usize];
            if new || clean { d.text = t.clone(); }
            d.disk = t.clone();
        }
    }
}

/// Finds "Voices:12:" at the start of a message.
fn place(t: &str) -> Option<(Part, usize)> {
    Part::ALL.into_iter().find_map(|p| t.strip_prefix(p.name())?.strip_prefix(':')?.split(':').next()?.trim().parse().ok().map(|n| (p, n)))
}

impl App {
    fn save_studio(&mut self) {
        let Some(p) = self.lib.project.clone() else { return };
        for part in Part::ALL {
            if !self.studio.is_dirty(part) { continue; }
            let d = &mut self.studio.docs[part as usize];
            match p.write(part, &d.text) { Ok(()) => d.disk = d.text.clone(), Err(e) => return self.fail(e) }
        }
        let _ = self.eng.prep.send(PrepCmd::Reload);
    }

    pub fn studio_tab(&mut self, ui: &mut Ui) {
        let p = self.pal;
        if ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S)) { self.save_studio(); }
        let name = self.lib.project.as_ref().map(|p| p.file.name.clone()).unwrap_or_default();
        header(ui, "Studio", |ui| {
            ui.add_enabled_ui(self.studio.dirty(), |ui| if button(ui, &p, "floppy-disk", "Save", Look::Confirm).on_hover_text("Ctrl+S. Changes are live right away").clicked() { self.save_studio(); });
            if button(ui, &p, "book-open", "Effects", if self.studio.help { Look::Plain } else { Look::Quiet }).on_hover_text("Show or hide the effect list").clicked() { self.studio.help = !self.studio.help; }
            if button(ui, &p, "code-block", "VS Code", Look::Quiet).on_hover_text("Open this project in Visual Studio Code").clicked() {
                self.save_studio();
                if let Some(pr) = self.lib.project.clone() {
                    let line = pr.read(self.studio.part).map(|t| t.chars().take(self.studio.sel.0).filter(|c| *c == '\n').count() + 1).unwrap_or(1);
                    if let Err(e) = open_code(&pr.dir, &pr.path(self.studio.part), line) { self.fail(e); }
                }
            }
            if button(ui, &p, "arrow-square-out", FILES, Look::Quiet).on_hover_text(format!("Show this file in {FILES}")).clicked() { if let Some(pr) = &self.lib.project { reveal(&pr.path(self.studio.part)); } }
            if button(ui, &p, "file-plus", "", Look::Quiet).on_hover_text("New project").clicked() { self.pick_new(ui.ctx()); }
            if button(ui, &p, "folder-open", "", Look::Quiet).on_hover_text("Open another project").clicked() { self.pick_open(ui.ctx()); }
            let g = fit(ui, &name, FontId::proportional(14.0), p.muted, 160.0);
            let (r, resp) = ui.allocate_exact_size(g.size(), Sense::hover());
            ui.painter().galley(r.min, g, p.muted);
            if let Some(d) = &self.lib.dir { resp.on_hover_text(d.display().to_string()); }
        });
        let err = self.lib.error.clone().or(self.eng.shared.live_error.lock().clone());
        let bad = err.as_deref().and_then(place);

        let total = ui.available_height();
        let log_h = 150.0f32.min(total * 0.3);
        let help_w = if self.studio.help { 250.0 } else { 0.0 };
        let w = ui.available_width() - if self.studio.help { help_w + 14.0 } else { 0.0 };
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 14.0;
            column(ui, vec2(w, total), |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                self.file_tabs(ui, bad);
                self.editor(ui, w, total - log_h - 40.0 - 22.0, bad);
                ui.add_space(8.0);
                self.output(ui, w, log_h, err.is_none());
            });
            if self.studio.help { column(ui, vec2(help_w, total), |ui| self.help_list(ui, help_w, total - 14.0)); }
        });
    }

    fn file_tabs(&mut self, ui: &mut Ui, bad: Option<(Part, usize)>) {
        let p = self.pal;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for part in Part::ALL {
                let on = self.studio.part == part;
                let dirty = self.studio.is_dirty(part);
                let g = ui.painter().layout_no_wrap(part.name().into(), FontId::new(15.0, theme::semi()), p.text);
                let (rect, r) = ui.allocate_exact_size(vec2(g.size().x + 48.0, 38.0), Sense::click());
                let code = if p.dark { p.deep } else { p.panel };
                if on || r.hovered() { ui.painter().rect_filled(rect, CornerRadius { nw: 9, ne: 9, sw: 0, se: 0 }, if on { code } else { p.panel }); }
                let c = match part { Part::Main => p.text, Part::Voices => p.voice, Part::Sounds => p.sound };
                draw_icon(ui, pos2(rect.left() + 18.0, rect.center().y), match part { Part::Main => "git-merge", Part::Voices => "microphone-stage", Part::Sounds => "squares-four" }, 17.0, on, c);
                let fg = if on { p.text } else { p.muted };
                ui.painter().galley_with_override_text_color(pos2(rect.left() + 32.0, rect.center().y - g.size().y / 2.0), g, fg);
                let dot = pos2(rect.right() - 10.0, rect.center().y);
                if bad.is_some_and(|b| b.0 == part) { ui.painter().circle_filled(dot, 4.0, p.bad); } else if dirty { ui.painter().circle_filled(dot, 4.0, p.muted); }
                if r.on_hover_cursor(CursorIcon::PointingHand).clicked() { self.studio.part = part; }
            }
        });
    }

    fn editor(&mut self, ui: &mut Ui, w: f32, h: f32, bad: Option<(Part, usize)>) {
        let p = self.pal;
        let size = self.cfg.code_size;
        let font = FontId::monospace(size);
        let st = &mut self.studio;
        let part = st.part;
        let code = if p.dark { p.deep } else { p.panel };
        let id = egui::Id::new(("code", part.name()));
        let doc = &mut st.docs[part as usize].text;
        let mut select = None;
        if let Some(name) = st.insert.take() {
            let var = match part { Part::Voices => "Stream", Part::Main => "Voice", _ => "File" };
            let (t, s) = insert_effect(doc, st.sel, &name, var);
            *doc = t;
            select = Some(s);
        }
        let lines = doc.lines().count().max(1) + doc.ends_with('\n') as usize;
        let row_h = ui.fonts(|f| f.row_height(&font));
        let gutter = 18.0 + ui.fonts(|f| f.glyph_width(&font, '0')) * (lines.to_string().len().max(3) as f32);
        egui::Frame::new().fill(code).corner_radius(CornerRadius { nw: if part == Part::Main { 0 } else { 9 }, ne: 9, sw: 9, se: 9 }).show(ui, |ui| {
            ui.set_min_size(vec2(w, h));
            let frame = egui::Rect::from_min_size(ui.max_rect().min, vec2(w, h));
            let mut area = egui::ScrollArea::both().id_salt(id).max_height(h).max_width(w).auto_shrink(false);
            let jump = st.jump.take();
            if let Some(l) = jump { area = area.vertical_scroll_offset(((l as f32 - 6.0) * row_h).max(0.0)); }
            area.show(ui, |ui| {
                let cache = &mut st.cache;
                let mut lay = |ui: &Ui, s: &str, _w: f32| {
                    let mut hs = std::collections::hash_map::DefaultHasher::new();
                    (s, size.to_bits(), p.dark, p.deep.to_array()).hash(&mut hs);
                    let k = hs.finish();
                    if cache.as_ref().is_none_or(|c| c.0 != k) { *cache = Some((k, Arc::new(paint_code(s, &font, &p)))); }
                    ui.fonts(|f| f.layout_job((*cache.as_ref().unwrap().1).clone()))
                };
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(gutter);
                    let out = egui::TextEdit::multiline(doc).id(id).code_editor().frame(false).desired_width(f32::INFINITY).desired_rows((h / row_h) as usize).margin(egui::Margin { left: 10, right: 10, top: 8, bottom: 40 }).layouter(&mut lay).show(ui);
                    if let Some(c) = out.cursor_range.filter(|_| out.response.has_focus()) { let (a, b) = (c.primary.ccursor.index, c.secondary.ccursor.index); st.sel = (a.min(b), a.max(b)); }
                    if let Some(l) = jump {
                        let at: usize = doc.split('\n').take(l.saturating_sub(1)).map(|x| x.chars().count() + 1).sum();
                        let mut s = out.state;
                        s.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(at))));
                        s.store(ui.ctx(), id);
                        ui.ctx().memory_mut(|m| m.request_focus(id));
                        st.sel = (at, at);
                    } else if let Some((a, b)) = select {
                        // Leave the new effect selected, so the next click wraps it again.
                        let mut s = out.state;
                        s.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b))));
                        s.store(ui.ctx(), id);
                        ui.ctx().memory_mut(|m| m.request_focus(id));
                        st.sel = (a, b);
                    }
                    // Line numbers, painted on top so they stay put when scrolling sideways.
                    let clip = ui.clip_rect().intersect(frame);
                    let x = clip.left();
                    let pt = ui.painter().with_clip_rect(clip);
                    pt.rect_filled(egui::Rect::from_min_max(clip.min, pos2(x + gutter, clip.max.y)), CornerRadius { nw: if part == Part::Main { 0 } else { 9 }, sw: 9, ne: 0, se: 0 }, code);
                    let top = out.galley_pos.y;
                    let first = out.galley.rows.partition_point(|r| top + r.rect.bottom() < clip.top());
                    for n in first..lines.min(first + (h / row_h) as usize + 3) {
                        let y = out.galley.rows.get(n).map_or(top + n as f32 * row_h, |r| top + r.rect.top());
                        let is_bad = bad == Some((part, n + 1));
                        if is_bad { pt.rect_filled(egui::Rect::from_min_max(pos2(x, y), pos2(clip.right(), y + row_h)), 0.0, p.bad.gamma_multiply(0.16)); }
                        pt.text(pos2(x + gutter - 6.0, y), Align2::RIGHT_TOP, n + 1, font.clone(), if is_bad { p.bad } else { p.faint.gamma_multiply(0.8) });
                    }
                });
            });
        });
    }

    fn output(&mut self, ui: &mut Ui, w: f32, h: f32, ok: bool) {
        let p = self.pal;
        let mut go = None;
        egui::Frame::new().fill(p.panel).corner_radius(9).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(w - 24.0);
            ui.set_height(h - 16.0);
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Output").font(FontId::new(14.0, theme::semi())).color(p.muted));
                ui.label(RichText::new(if ok { "Running" } else { "Needs a fix" }).font(FontId::new(14.0, theme::semi())).color(if ok { p.good } else { p.bad }));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.add(egui::Label::new(RichText::new("Clear").small().color(p.muted)).sense(Sense::click())).on_hover_cursor(CursorIcon::PointingHand).clicked() { self.eng.shared.logs.lock().clear(); }
                    ui.label(RichText::new(format!("Audio load {:.0}%", self.tape.load * 100.0)).small().color(p.faint)).on_hover_text("How much of the available time the live scripts use. Under 50% is safe.");
                });
            });
            egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
                for l in self.eng.shared.logs.lock().iter() {
                    let at = place(&l.text);
                    let c = match l.level { Level::Info => p.text, Level::Warn => p.sound, Level::Error => p.bad };
                    let r = ui.add(egui::Label::new(RichText::new(&l.text).font(FontId::monospace(12.5)).color(c)).wrap().sense(if at.is_some() { Sense::click() } else { Sense::hover() }));
                    if let Some(a) = at { if r.on_hover_text("Go to this line").on_hover_cursor(CursorIcon::PointingHand).clicked() { go = Some(a); } }
                }
            });
        });
        if let Some((a, l)) = go { self.studio.jump(a, l); }
    }

    fn help_list(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let p = self.pal;
        search(ui, &p, &mut self.studio.find, "Search effects", w);
        let q = self.studio.find.trim().to_lowercase();
        let mut groups: Vec<(&str, Vec<(&str, &str)>)> = vec![];
        for (n, g, d) in EFFECTS.iter().map(|e| (e.name, e.group, e.doc)).chain(EXTRA.iter().map(|e| (e.0, e.3, e.4))) {
            if !q.is_empty() && !n.to_lowercase().contains(&q) && !d.to_lowercase().contains(&q) { continue; }
            match groups.iter_mut().find(|x| x.0 == g) { Some(x) => x.1.push((n, d)), None => groups.push((g, vec![(n, d)])) }
        }
        let mut pick = None;
        egui::ScrollArea::vertical().max_height(h - 40.0).auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            for (g, list) in groups {
                ui.add_space(8.0);
                ui.label(RichText::new(g).font(FontId::new(14.5, theme::semi())).color(p.muted));
                ui.add_space(2.0);
                for (n, d) in list {
                    let (rect, r) = ui.allocate_exact_size(vec2(w - 10.0, 26.0), Sense::click());
                    if r.hovered() { ui.painter().rect_filled(rect, CornerRadius::same(5), p.raised); }
                    ui.painter().text(pos2(rect.left() + 8.0, rect.center().y), Align2::LEFT_CENTER, n, FontId::monospace(13.0), p.text);
                    let r = r.on_hover_cursor(CursorIcon::PointingHand).on_hover_ui(|ui| {
                        ui.set_max_width(330.0);
                        ui.label(d);
                        ui.label(RichText::new(example(n)).font(FontId::monospace(12.0)).color(p.speech));
                        if let Some(e) = EFFECTS.iter().find(|e| e.name == n) { for q in e.params.iter().filter(|q| !q.doc.is_empty()) { ui.label(RichText::new(format!("{}: {}", q.name, q.doc)).small().color(p.muted)); } }
                        ui.label(RichText::new("Click to put it around what you selected, or on a new line").small().color(p.faint));
                    });
                    if r.clicked() { pick = Some(n.to_string()); }
                }
            }
            ui.add_space(20.0);
        });
        if pick.is_some() { self.studio.insert = pick; }
    }
}

/// Starts a program without a console window popping up.
fn start(mut c: std::process::Command) -> std::io::Result<()> {
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); }
    c.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().map(|_| ())
}
/// What the program for files is called.
pub const FILES: &str = if cfg!(windows) { "Explorer" } else if cfg!(target_os = "macos") { "Finder" } else { "Files" };
/// Opens a folder in it.
pub fn explore(dir: &std::path::Path) {
    let mut c = std::process::Command::new(if cfg!(windows) { "explorer" } else if cfg!(target_os = "macos") { "open" } else { "xdg-open" });
    c.arg(dir);
    let _ = start(c);
}
/// Shows a file in its folder.
pub fn reveal(f: &std::path::Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let mut c = std::process::Command::new("explorer");
        c.raw_arg(format!("/select,\"{}\"", f.display().to_string().replace('/', "\\")));
        let _ = start(c);
    }
    #[cfg(target_os = "macos")]
    { let mut c = std::process::Command::new("open"); c.arg("-R").arg(f); let _ = start(c); }
    #[cfg(not(any(windows, target_os = "macos")))]
    explore(f.parent().unwrap_or(f));
}
/// Opens a project in VS Code at one line of a file.
fn open_code(dir: &std::path::Path, f: &std::path::Path, line: usize) -> Result<(), String> {
    let mut tries: Vec<std::path::PathBuf> = vec![];
    for (v, sub) in [("LOCALAPPDATA", "Programs"), ("ProgramFiles", ""), ("ProgramFiles(x86)", "")] {
        if let Some(b) = std::env::var_os(v) { for (d, e) in [("Microsoft VS Code", "Code.exe"), ("Microsoft VS Code Insiders", "Code - Insiders.exe")] { tries.push(std::path::Path::new(&b).join(sub).join(d).join(e)); } }
    }
    #[cfg(target_os = "macos")]
    for d in [std::path::PathBuf::from("/Applications"), std::path::PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join("Applications")] { tries.push(d.join("Visual Studio Code.app/Contents/Resources/app/bin/code")); }
    // Installed somewhere else: ask PATH.
    for d in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) { for e in ["code.cmd", "code"] { tries.push(d.join(e)); } }
    let Some(exe) = tries.into_iter().find(|t| t.is_file() && (cfg!(not(windows)) || t.extension().is_some())) else { return Err("VS Code was not found. Install it from code.visualstudio.com, or open the folder yourself.".into()) };
    let mut c = std::process::Command::new(exe);
    c.arg(dir).arg("-g").arg(format!("{}:{line}", f.display()));
    start(c).map_err(|e| format!("VS Code didn't start: {e}"))
}

/// Colours Luau code.
pub fn paint_code(s: &str, font: &FontId, p: &Palette) -> LayoutJob {
    const WORDS: &[&str] = &["and", "break", "continue", "do", "else", "elseif", "end", "export", "false", "for", "function", "if", "in", "local", "nil", "not", "or", "repeat", "return", "then", "true", "type", "until", "while"];
    let mut j = LayoutJob::default();
    j.wrap.max_width = f32::INFINITY;
    let mut put = |t: &str, c: Color32| j.append(t, 0.0, TextFormat { font_id: font.clone(), color: c, ..Default::default() });
    let (key, text, number, call) = (p.voice, p.good, p.sound, p.speech);
    let b = s.as_bytes();
    let mut i = 0;
    // Length of a long bracket such as [[ or [==[ at a position.
    let long = |i: usize| -> Option<usize> { let mut k = i + 1; while b.get(k) == Some(&b'=') { k += 1; } (b.get(i) == Some(&b'[') && b.get(k) == Some(&b'[')).then_some(k - i - 1) };
    let long_end = |i: usize, eq: usize| -> usize { let close = format!("]{}]", "=".repeat(eq)); s[i..].find(&close).map_or(s.len(), |e| i + e + close.len()) };
    while i < b.len() {
        let c = b[i];
        let start = i;
        if s[i..].starts_with("--") {
            i = match long(i + 2) { Some(eq) => long_end(i + 2, eq), None => s[i..].find('\n').map_or(s.len(), |e| i + e) };
            // Tags such as @name stand out inside comments.
            for part in s[start..i].split_inclusive('\n') {
                let t = part.trim_start_matches(|c: char| c.is_whitespace() || c == '-' || c == '[');
                if t.starts_with('@') {
                    let a = part.len() - t.len();
                    let z = a + t.find(|c: char| c.is_whitespace()).unwrap_or(t.len());
                    put(&part[..a], p.faint); put(&part[a..z], call); put(&part[z..], p.muted);
                } else { put(part, p.faint); }
            }
        } else if let Some(eq) = long(i) {
            i = long_end(i, eq);
            put(&s[start..i], text);
        } else if matches!(c, b'"' | b'\'' | b'`') {
            i += 1;
            while i < b.len() && b[i] != c && (b[i] != b'\n' || c == b'`') { if b[i] == b'\\' { i += 1; } i += 1; }
            i = (i + 1).min(b.len());
            while !s.is_char_boundary(i) { i += 1; }
            put(&s[start..i], text);
        } else if c.is_ascii_digit() {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'.' || b[i] == b'_') { i += 1; }
            put(&s[start..i], number);
        } else if c.is_ascii_alphabetic() || c == b'_' {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') { i += 1; }
            let w = &s[start..i];
            put(w, if WORDS.contains(&w) { key } else if w == "Engine" || w == "Service" || (b.get(i) == Some(&b'(')) { call } else { p.text });
        } else {
            i += 1;
            while i < b.len() && !b[i].is_ascii_alphanumeric() && !matches!(b[i], b'_' | b'-' | b'[' | b'"' | b'\'' | b'`') { i += 1; }
            while !s.is_char_boundary(i) { i += 1; }
            put(&s[start..i], p.muted);
        }
    }
    j
}
