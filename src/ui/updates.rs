//! The question about a new version, and the Updates page in the settings.

use super::theme::{self};
use super::widgets::*;
use super::{App, Picked};
use crate::update::{self, Release};
use egui::{FontId, RichText, Ui};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::Arc;

#[derive(Default)]
pub struct Updates {
    pub found: Option<Release>,
    /// The question is on the screen.
    ask: bool,
    checking: bool,
    /// Looked and found nothing newer.
    fresh: bool,
    problem: Option<String>,
    /// Bytes that have arrived.
    loading: Option<Arc<AtomicU64>>,
    stop: Arc<AtomicBool>,
}

impl Updates {
    /// One of the update windows is on the screen.
    pub fn busy(&self) -> bool { self.ask || self.loading.is_some() }
}

impl App {
    /// Asked by hand from the settings, or by itself when Voxshift starts.
    pub fn look_for_update(&mut self, ctx: &egui::Context, by_hand: bool) {
        if self.updates.checking || self.updates.loading.is_some() { return; }
        self.updates.checking = true;
        self.updates.problem = None;
        self.updates.fresh = false;
        self.pick(ctx, move || Some(Picked::Update(update::check(), by_hand)));
    }
    pub fn update_answer(&mut self, r: Result<Option<Release>, String>, by_hand: bool) {
        let u = &mut self.updates;
        u.checking = false;
        match r {
            Ok(Some(r)) => { u.found = Some(r); u.ask = true; }
            Ok(None) => { u.found = None; u.fresh = true; }
            // Without internet at the start, nobody needs a message.
            Err(e) => if by_hand { u.problem = Some(e); },
        }
    }
    fn start_update(&mut self, ctx: &egui::Context) {
        let Some(r) = self.updates.found.clone() else { return };
        let (seen, stop) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
        self.updates.loading = Some(seen.clone());
        self.updates.stop = stop.clone();
        self.updates.problem = None;
        self.updates.ask = false;
        let c = ctx.clone();
        self.pick(ctx, move || Some(Picked::Updated(update::download(&r, &stop, |n| { seen.fetch_add(n, Relaxed); c.request_repaint(); }))));
    }
    /// The new version is here: start its installer and close.
    pub fn update_ready(&mut self, ctx: &egui::Context, r: Result<PathBuf, String>) {
        self.updates.loading = None;
        match r.and_then(|f| update::install(&f)) {
            Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) if e == "stopped" => {}
            Err(e) => { self.updates.problem = Some(e.clone()); self.fail(e); }
        }
    }

    /// The window that asks, and the one that shows the download.
    pub fn update_box(&mut self, ctx: &egui::Context) {
        let p = self.pal;
        let Some(r) = self.updates.found.clone() else { return };
        if let Some(seen) = self.updates.loading.clone() {
            dialog(ctx, "updating").show(ctx, |ui| {
                ui.set_width(360.0);
                ui.label(RichText::new(format!("Getting Voxshift {}", r.version)).font(FontId::new(20.0, theme::bold())));
                ui.label(RichText::new("Voxshift closes when it is ready, and opens again by itself.").color(p.muted));
                ui.add_space(8.0);
                let k = seen.load(Relaxed) as f32 / r.size.max(1) as f32;
                ui.add(egui::ProgressBar::new(k.min(1.0)).desired_height(8.0).fill(p.speech));
                ui.add_space(8.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| if button(ui, &p, "x", "Cancel", Look::Outline).clicked() { self.updates.stop.store(true, Relaxed); });
            });
            return;
        }
        if !self.updates.ask { return; }
        let (mut yes, mut no, mut never) = (false, false, false);
        let m = dialog(ctx, "update").show(ctx, |ui| {
            ui.set_width(430.0);
            ui.label(RichText::new("A new version is ready").font(FontId::new(20.0, theme::bold())));
            ui.label(RichText::new(format!("Voxshift {}. You have {}.", r.version, update::current())).color(p.muted));
            if !r.notes.is_empty() {
                ui.add_space(6.0);
                egui::ScrollArea::vertical().max_height(150.0).show(ui, |ui| { ui.add(egui::Label::new(&r.notes).wrap()); });
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                yes = button(ui, &p, "download-simple", "Update", Look::Confirm).clicked();
                no = button(ui, &p, "x", "Not now", Look::Outline).clicked();
                never = button(ui, &p, "bell-slash", "Don't ask again", Look::Quiet).on_hover_text("You can still update in Settings, Updates").clicked();
            });
        });
        if never { self.cfg.ask_updates = false; self.toast("You can still update in Settings, Updates"); }
        if yes { self.start_update(ctx); } else if no || never || m.should_close() { self.updates.ask = false; }
    }

    pub fn page_updates(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let ctx = ui.ctx().clone();
        let u = &self.updates;
        let (found, checking) = (u.found.clone(), u.checking);
        let state = if checking { "Looking for a new version...".into() } else if let Some(e) = &u.problem { e.clone() } else if let Some(r) = &found { format!("Voxshift {} is ready", r.version) } else if u.fresh { "This is the newest version".into() } else { String::new() };
        super::settings::row(ui, p.text, p.muted, p.line, &format!("Voxshift {}", update::current()), &state, |ui| {
            if found.is_some() { if button(ui, &p, "download-simple", "Update now", Look::Confirm).clicked() { self.start_update(&ctx); } }
            ui.add_enabled_ui(!checking, |ui| if button(ui, &p, "arrow-clockwise", "Look for updates", Look::Plain).clicked() { self.look_for_update(&ctx, true); });
        });
        super::settings::row(ui, p.text, p.muted, p.line, "Ask about updates at the start", "Looks on GitHub when Voxshift opens and asks before it installs anything.", |ui| { toggle(ui, &p, &mut self.cfg.ask_updates, p.speech); });
        if button(ui, &p, "arrow-square-out", "All versions on GitHub", Look::Quiet).clicked() { ctx.open_url(egui::OpenUrl::new_tab(format!("https://github.com/{}/releases", update::REPO))); }
    }
}
