//! What you see before a project is open.

use super::theme;
use super::widgets::*;
use super::App;
use egui::{FontId, RichText, Ui};
use std::path::PathBuf;

fn documents() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_else(|| ".".into());
    let d = home.join("Documents");
    if d.is_dir() { d } else { home }
}

impl App {
    pub fn welcome(&mut self, ui: &mut Ui) {
        let p = self.pal;
        ui.add_space((ui.available_height() * 0.2).max(20.0));
        ui.horizontal(|ui| {
            ui.add_space((ui.available_width() * 0.12).max(0.0));
            ui.vertical(|ui| {
                ui.set_max_width(540.0);
                if let Some(e) = &self.lib.error { let e = e.clone(); notice(ui, &p, "warning-circle", p.bad, &e, None); ui.add_space(10.0); }
                ui.label(RichText::new("Sound like someone else").font(FontId::new(40.0, theme::bold())));
                ui.add(egui::Label::new(RichText::new("Voxshift keeps your voices and sounds in a project folder. Start with 40 voices and 15 sounds, then change anything you like in Luau.").font(FontId::proportional(17.0)).color(p.muted)).wrap());
                ui.add_space(16.0);
                ui.horizontal(|ui| {
                    let d = documents().join("Voxshift");
                    let there = d.join(crate::script::project::FILE).is_file();
                    if button(ui, &p, "play", if there { "Open my project" } else { "Start now" }, Look::Confirm).on_hover_text(d.display().to_string()).clicked() { if there { self.open_project(d); } else { self.new_project(d); } }
                    if button(ui, &p, "folder-open", "Open a project", Look::Plain).clicked() { self.pick_open(ui.ctx()); }
                    if button(ui, &p, "file-plus", "New in a folder", Look::Plain).clicked() { self.pick_new(ui.ctx()); }
                });
                ui.add_space(18.0);
                let recent: Vec<_> = self.cfg.recent.iter().filter(|r| r.is_dir()).cloned().collect();
                for d in recent { if button(ui, &p, "clock-counter-clockwise", &d.display().to_string(), Look::Quiet).clicked() { self.open_project(d); } }
                ui.add_space(10.0);
                if cfg!(windows) { ui.label(RichText::new("Prefer PowerShell? Run voxshift init in any folder.").color(p.faint)); }
            });
        });
    }
}
