//! Settings, one page per subject.

use super::slide::{percent, slide};
use super::theme::{self};
use super::widgets::*;
use super::{App, HotkeyFor, SettingsPage};
use crate::config::{ButtonLook, Config, Fill, Pick, Replay, Side};
use crate::engine::io::{cable_rank, is_cable_mic, IoCmd};
use egui::{pos2, vec2, CornerRadius, CursorIcon, FontId, RichText, Sense, Ui};

/// A setting: name and help on the left, control on the right.
#[allow(clippy::too_many_arguments)]
pub fn row(ui: &mut Ui, app_text: egui::Color32, muted: egui::Color32, line: egui::Color32, name: &str, help: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        let w = (ui.available_width() * 0.46).max(220.0);
        ui.allocate_ui_with_layout(vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            ui.set_width(w);
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(name).font(FontId::new(15.5, theme::semi())).color(app_text));
            if !help.is_empty() { ui.add(egui::Label::new(RichText::new(help).color(muted).small()).wrap()); }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
    ui.add_space(5.0);
    let r = ui.available_rect_before_wrap();
    ui.painter().hline(r.x_range(), r.top(), egui::Stroke::new(1.0_f32, line.gamma_multiply(0.6)));
    ui.add_space(7.0);
}

impl App {
    pub fn settings_tab(&mut self, ui: &mut Ui) {
        let p = self.pal;
        header(ui, "Settings", |_| {});
        let h = ui.available_height();
        ui.horizontal_top(|ui| {
            column(ui, vec2(178.0, h), |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for (page, ic, t) in [(SettingsPage::Audio, "headphones", "Devices"), (SettingsPage::Microphone, "microphone", "Microphone"), (SettingsPage::Soundboard, "squares-four", "Sounds and speech"), (SettingsPage::Hotkeys, "keyboard", "Hotkeys"), (SettingsPage::Look, "palette", "Appearance"), (SettingsPage::Project, "folder", "Project"), (SettingsPage::Updates, "download-simple", "Updates"), (SettingsPage::About, "info", "About")] {
                    let on = self.page == page;
                    let (rect, r) = ui.allocate_exact_size(vec2(178.0, 38.0), Sense::click());
                    if on || r.hovered() || r.has_focus() { ui.painter().rect_filled(rect, CornerRadius::same(8), if on { p.raised } else { p.panel }); }
                    let c = if on { p.text } else { p.muted };
                    draw_icon(ui, pos2(rect.left() + 20.0, rect.center().y), ic, 19.0, on, c);
                    ui.painter().text(pos2(rect.left() + 38.0, rect.center().y), egui::Align2::LEFT_CENTER, t, FontId::new(15.0, theme::semi()), c);
                    if r.on_hover_cursor(CursorIcon::PointingHand).clicked() { self.page = page; }
                }
            });
            ui.add_space(20.0);
            let rest = ui.available_width();
            column(ui, vec2(rest, h), |ui| egui::ScrollArea::vertical().id_salt(self.page as u8).max_height(h).auto_shrink(false).show(ui, |ui| {
                ui.set_width((ui.available_width() - 10.0).min(760.0));
                match self.page {
                    SettingsPage::Audio => self.page_audio(ui),
                    SettingsPage::Microphone => self.page_mic(ui),
                    SettingsPage::Soundboard => self.page_sounds(ui),
                    SettingsPage::Hotkeys => self.page_keys(ui),
                    SettingsPage::Look => self.page_look(ui),
                    SettingsPage::Project => self.page_project(ui),
                    SettingsPage::Updates => self.page_updates(ui),
                    SettingsPage::About => self.page_about(ui),
                }
                ui.add_space(20.0);
            }));
        });
    }

    fn device(&self, ui: &mut Ui, id: &str, pick: &mut Pick, list: &[String], auto: String, off: &str) {
        let text = match pick { Pick::Auto => auto.clone(), Pick::Off => off.into(), Pick::Named(n) => n.clone() };
        egui::ComboBox::from_id_salt(id).selected_text(text).width(300.0).truncate().show_ui(ui, |ui| {
            ui.selectable_value(pick, Pick::Auto, auto);
            for n in list { ui.selectable_value(pick, Pick::Named(n.clone()), n); }
            ui.selectable_value(pick, Pick::Off, off);
        });
    }

    fn page_audio(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let io = self.io.clone();
        let mut c = self.cfg.clone();
        let auto = |n: &Option<String>| n.as_ref().map_or("Automatic".into(), |n| format!("Automatic: {n}"));
        let trouble = |e: &Option<String>, fine: &str| e.as_ref().map_or(fine.to_string(), |e| format!("Problem: {e}."));
        row(ui, p.text, p.muted, p.line, "Microphone", &trouble(&io.mic.problem.clone().filter(|_| c.mic != Pick::Off), "What you speak into. No microphone? Choose soundboard only."), |ui| {
            let list: Vec<String> = io.inputs.iter().filter(|n| !is_cable_mic(n)).cloned().collect();
            self.device(ui, "mic", &mut c.mic, &list, auto(&io.mic.open), "None, soundboard only")
        });
        row(ui, p.text, p.muted, p.line, "Headphones", &trouble(&io.headphones.problem, "Where you hear sounds, speech and yourself."), |ui| {
            let list: Vec<String> = io.outputs.iter().filter(|n| cable_rank(n).is_none()).cloned().collect();
            self.device(ui, "head", &mut c.headphones, &list, auto(&io.headphones.open), "None")
        });
        row(ui, p.text, p.muted, p.line, "Virtual mic", &trouble(&io.virtual_mic.problem, "Carries Voxshift to Discord, OBS and games."), |ui| {
            self.device(ui, "vmic", &mut c.virtual_mic, &io.outputs, auto(&io.virtual_mic.open), "None")
        });
        self.cfg = c;
        self.cable_help(ui);
        ui.add_space(14.0);
        row(ui, p.text, p.muted, p.line, "Delay", "Fast has the least delay. Choose Safe if the sound crackles.", |ui| { segments(ui, &p, &mut self.cfg.block, &[(256, "Fast"), (480, "Balanced"), (960, "Safe")]); });
        row(ui, p.text, p.muted, p.line, "Pitch quality", "Higher quality sounds smoother but adds a little more delay.", |ui| { segments(ui, &p, &mut self.cfg.pitch_window, &[(1024, "Quick"), (1536, "Balanced"), (2048, "Smooth")]); });
        let ms = (self.cfg.block as f32 * 2.0 + 240.0 + 960.0) / 48.0;
        ui.label(RichText::new(format!("Your voice arrives about {:.0} ms later, or {:.0} ms with pitch effects. Your headphones add their own delay.", ms, ms + self.cfg.pitch_window as f32 / 48.0)).color(p.muted).small());
        ui.add_space(6.0);
        if button(ui, &p, "arrow-clockwise", "Look for devices again", Look::Plain).clicked() { let _ = self.eng.io.send(IoCmd::Refresh); }
    }

    fn page_mic(&mut self, ui: &mut Ui) {
        let p = self.pal;
        if self.io.mic.open.is_none() { notice(ui, &p, "microphone-slash", p.speech, "No microphone is in use, so these settings do nothing right now.", None); ui.add_space(6.0); }
        row(ui, p.text, p.muted, p.line, "Microphone on", "", |ui| { toggle(ui, &p, &mut self.cfg.mic_on, p.voice); });
        row(ui, p.text, p.muted, p.line, "Hear yourself", "Plays your changed voice in your headphones.", |ui| { toggle(ui, &p, &mut self.cfg.hear_myself, p.voice); });
        row(ui, p.text, p.muted, p.line, "Microphone volume", "Raise this if people say you are too quiet.", |ui| { slide(&p, -20.0, 30.0).dec(1).step(0.5).unit("dB").home(0.0).width(280.0).color(p.voice).show(ui, &p, &mut self.cfg.mic_gain_db); });
        row(ui, p.text, p.muted, p.line, "Mute when silent", "Cuts keyboard and room noise while you don't speak.", |ui| { toggle(ui, &p, &mut self.cfg.gate_on, p.voice); });
        if self.cfg.gate_on { row(ui, p.text, p.muted, p.line, "Silence level", "Everything quieter than this is muted.", |ui| { slide(&p, -80.0, -20.0).unit("dB").home(-52.0).width(280.0).color(p.voice).show(ui, &p, &mut self.cfg.gate_db); }); }
        row(ui, p.text, p.muted, p.line, "Noise removal", "Turns down fans and hum. Too much can sound watery.", |ui| {
            percent(ui, &p, slide(&p, 0.0, 100.0).home(0.0).width(280.0).color(p.voice), &mut self.cfg.denoise);
        });
    }

    fn page_sounds(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let pct = |ui: &mut Ui, v: &mut f32| { percent(ui, &p, slide(&p, 0.0, 150.0).home(100.0).width(280.0).color(p.sound), v); };
        row(ui, p.text, p.muted, p.line, "Soundboard volume", "", |ui| pct(ui, &mut self.cfg.sound_volume));
        row(ui, p.text, p.muted, p.line, "Pressing a sound that is playing", "", |ui| { segments(ui, &p, &mut self.cfg.replay, &[(Replay::Restart, "Starts over"), (Replay::Overlap, "Plays again on top"), (Replay::Stop, "Stops it")]); });
        row(ui, p.text, p.muted, p.line, "One sound at a time", "A new sound stops the one before it.", |ui| { toggle(ui, &p, &mut self.cfg.one_at_a_time, p.sound); });
        row(ui, p.text, p.muted, p.line, "Voices on all sounds", "Puts the voices from the Voice Changer on the whole soundboard.", |ui| { toggle(ui, &p, &mut self.cfg.mix_on_sounds, p.voice); });
        row(ui, p.text, p.muted, p.line, "Tile size", "", |ui| { slide(&p, 110.0, 240.0).home(160.0).width(280.0).unit("px").color(p.sound).show(ui, &p, &mut self.cfg.pad_size); });
        row(ui, p.text, p.muted, p.line, "Speech volume", "", |ui| pct(ui, &mut self.cfg.speech_volume));
        row(ui, p.text, p.muted, p.line, "Clear the text after speaking", "", |ui| { toggle(ui, &p, &mut self.cfg.clear_after_speaking, p.speech); });
    }

    fn page_keys(&mut self, ui: &mut Ui) {
        let p = self.pal;
        row(ui, p.text, p.muted, p.line, "Use hotkeys", "They also work while a game is open.", |ui| { toggle(ui, &p, &mut self.cfg.hotkeys_on, p.speech); });
        let mut rec = None;
        let mut list = vec![
            ("Mute microphone".to_string(), self.cfg.hk_mute.clone(), HotkeyFor::Mute), ("Voice changer on or off".into(), self.cfg.hk_voices.clone(), HotkeyFor::Voices),
            ("Hear yourself".into(), self.cfg.hk_hear.clone(), HotkeyFor::Hear), ("Stop all sounds".into(), self.cfg.hk_stop.clone(), HotkeyFor::Stop),
        ];
        list.extend(self.lib.voices.iter().filter_map(|e| Some((e.name(), e.tags.get("hotkey")?.to_string(), HotkeyFor::Voice(e.key.clone())))));
        list.extend(self.lib.sounds.iter().filter_map(|e| Some((e.name(), e.tags.get("hotkey")?.to_string(), HotkeyFor::Sound(e.key.clone())))));
        ui.add_enabled_ui(self.cfg.hotkeys_on, |ui| for (i, (n, k, w)) in list.iter().enumerate() {
            let twice = !k.is_empty() && list.iter().enumerate().any(|(j, x)| j != i && x.1 == *k);
            row(ui, p.text, if twice { p.bad } else { p.muted }, p.line, n, if twice { "This hotkey is used more than once." } else { "" }, |ui| {
                if button(ui, &p, "", if k.is_empty() { "Set hotkey" } else { k }, if k.is_empty() { Look::Quiet } else { Look::Plain }).clicked() { rec = Some(w.clone()); }
            });
        });
        if let Some(w) = rec { self.record(w); }
        ui.label(RichText::new("To give a voice or sound its own hotkey, right-click it and choose Set hotkey.").color(p.muted));
    }

    fn page_look(&mut self, ui: &mut Ui) {
        let p = self.pal;
        ui.label(RichText::new("Theme").font(FontId::new(15.5, theme::semi())));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
            for (t, n) in theme::THEMES {
                let q = theme::palette(t);
                let on = self.cfg.theme == t;
                // A tiny Voxshift window in the theme's own colours.
                let (rect, r) = ui.allocate_exact_size(vec2(100.0, 74.0), Sense::click());
                r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, on, n));
                ui.painter().rect_filled(rect, CornerRadius::same(9), q.bg);
                ui.painter().rect_filled(egui::Rect::from_min_size(rect.min, vec2(14.0, 74.0)), CornerRadius { nw: 9, sw: 9, ne: 0, se: 0 }, q.deep);
                for (i, c) in [q.voice, q.sound, q.speech].iter().enumerate() {
                    ui.painter().rect_filled(egui::Rect::from_min_size(rect.min + vec2(22.0 + i as f32 * 25.0, 12.0), vec2(20.0, 20.0)), CornerRadius::same(5), q.raised);
                    ui.painter().circle_filled(rect.min + vec2(32.0 + i as f32 * 25.0, 22.0), 5.0, *c);
                }
                ui.painter().text(pos2(rect.left() + 22.0, rect.bottom() - 21.0), egui::Align2::LEFT_CENTER, n, FontId::new(14.5, theme::semi()), q.text);
                let line = if on { p.text } else if r.hovered() || r.has_focus() { p.muted } else { p.line };
                ui.painter().rect_stroke(rect, CornerRadius::same(9), egui::Stroke::new(if on { 2.5_f32 } else { 1.0_f32 }, line), egui::StrokeKind::Outside);
                if r.on_hover_cursor(CursorIcon::PointingHand).clicked() { self.cfg.theme = t; }
            }
        });
        ui.add_space(16.0);
        let mut stop = self.cfg.stop_button;
        row(ui, p.text, p.muted, p.line, "Stop buttons", "Stop all, stop and mute.", |ui| look_picker(ui, &p, &mut stop, ButtonLook::STOP, &[[0xE5, 0x3E, 0x3E], [0xB3, 0x26, 0x2E], [0xF0, 0x6A, 0x2B], [0xE0, 0x47, 0x8A], [0x8A, 0x8E, 0x97]], ("stop", "Stop all", Look::Stop), "stop"));
        self.cfg.stop_button = stop;
        let mut yes = self.cfg.confirm_button;
        row(ui, p.text, p.muted, p.line, "Confirm buttons", "Save, add, use and done.", |ui| look_picker(ui, &p, &mut yes, ButtonLook::CONFIRM, &[[0x3D, 0xBE, 0x6C], [0x1F, 0x8A, 0x4C], [0x2B, 0xB5, 0xA8], [0x4C, 0x8D, 0xF6], [0xF2, 0xB9, 0x3B]], ("check", "Save", Look::Confirm), "confirm"));
        self.cfg.confirm_button = yes;
        row(ui, p.text, p.muted, p.line, "Sidebar", "Names appear on the opposite side of the icons.", |ui| { segments(ui, &p, &mut self.cfg.sidebar, &[(Side::Left, "Left"), (Side::Right, "Right")]); });
        row(ui, p.text, p.muted, p.line, "Size of everything", "", |ui| { percent(ui, &p, slide(&p, 80.0, 150.0).step(5.0).home(100.0).width(280.0), &mut self.cfg.scale); });
        row(ui, p.text, p.muted, p.line, "Code size", "Text in Studio.", |ui| { slide(&p, 10.0, 22.0).dec(1).step(0.5).home(13.5).unit("pt").width(280.0).show(ui, &p, &mut self.cfg.code_size); });
        row(ui, p.text, p.muted, p.line, "Less motion", "Turns off animations.", |ui| { toggle(ui, &p, &mut self.cfg.reduce_motion, p.speech); });
    }

    fn page_project(&mut self, ui: &mut Ui) {
        let p = self.pal;
        let dir = self.lib.dir.clone();
        row(ui, p.text, p.muted, p.line, &self.lib.project.as_ref().map_or("No project open".into(), |p| p.file.name.clone()), &dir.as_ref().map(|d| d.display().to_string()).unwrap_or_default(), |ui| {
            if button(ui, &p, "file-plus", "New", Look::Plain).clicked() { self.pick_new(ui.ctx()); }
            if button(ui, &p, "folder-open", "Open", Look::Plain).clicked() { self.pick_open(ui.ctx()); }
            if let Some(d) = &dir { if button(ui, &p, "arrow-square-out", "Show files", Look::Quiet).clicked() { super::studio::explore(d); } }
        });
        let on = self.on_path;
        if cfg!(windows) { row(ui, p.text, p.muted, p.line, "The voxshift command", if on { "Works in every PowerShell window. Try: voxshift init" } else { "Lets you type voxshift init in any folder in PowerShell." }, |ui| {
            if button(ui, &p, "terminal-window", if on { "Remove" } else { "Turn on" }, if on { Look::Quiet } else { Look::Plain }).clicked() {
                match crate::shell_path::set(!on) {
                    Ok(_) => { self.on_path = !on; self.toast(if on { "Removed the voxshift command" } else { "Done. Open a new PowerShell window to use it" }); }
                    Err(e) => self.fail(e),
                }
            }
        }); }
        let others: Vec<_> = self.cfg.recent.iter().filter(|r| Some(*r) != dir.as_ref() && r.is_dir()).cloned().collect();
        if !others.is_empty() {
            ui.label(RichText::new("Recent").font(FontId::new(16.0, theme::semi())).color(p.muted));
            for d in others { if button(ui, &p, "folder", &d.display().to_string(), Look::Quiet).clicked() { self.open_project(d); } }
        }
    }

    fn page_about(&mut self, ui: &mut Ui) {
        let p = self.pal;
        ui.label(RichText::new(format!("Voxshift {}", crate::update::current())).font(FontId::new(20.0, theme::bold())));
        ui.add(egui::Label::new(RichText::new("A voice changer and soundboard you can program. The voices are plain Luau and maths. Only Piper speech uses AI, and it runs on your own computer. The internet is used for the catalog, for downloading speech voices and to look for updates, and for nothing else.").color(p.muted)).wrap());
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new("Built with Rust, Luau by Roblox, egui, cpal, Symphonia, shine and full-moon, RTen, Lofty, ureq and eSpeak NG. Speech voices: Piper by Rhasspy. The SAPI4 engine follows OpenSAPI4 by phyce; its voices belong to Microsoft. Fonts: Barlow and JetBrains Mono. Icons: Phosphor.").color(p.muted)).wrap());
        ui.add_space(12.0);
        row(ui, p.text, p.muted, p.line, "Reset settings", "Voices, sounds and projects stay as they are.", |ui| if button(ui, &p, "arrow-counter-clockwise", "Reset", Look::Plain).clicked() {
            self.cfg = Config { project: self.cfg.project.clone(), recent: self.cfg.recent.clone(), ..Default::default() };
            self.toast("Settings are back to normal");
        });
        #[cfg(target_os = "linux")]
        if crate::uninstall::possible() {
            use crate::uninstall::menu;
            for (desk, name) in [(false, "Show in the app menu"), (true, "Desktop shortcut")] {
                let mut on = menu::is_on(desk);
                row(ui, p.text, p.muted, p.line, name, "", |ui| if toggle(ui, &p, &mut on, p.speech).changed() { if let Err(e) = menu::set(desk, on) { self.fail(e); } });
            }
        }
        if crate::uninstall::possible() {
            row(ui, p.text, p.muted, p.line, "Uninstall Voxshift", "Removes the app, its settings and the voices it downloaded. Your projects stay.", |ui| if button(ui, &p, "trash", "Uninstall", Look::Outline).clicked() { self.leaving = true; });
        }
    }
}

impl App {
    /// The question before Voxshift removes itself.
    pub fn leave_box(&mut self, ctx: &egui::Context) {
        if !self.leaving { return; }
        let p = self.pal;
        let (mut yes, mut no) = (false, false);
        let m = dialog(ctx, "leave").show(ctx, |ui| {
            ui.set_width(400.0);
            ui.label(RichText::new("Uninstall Voxshift?").font(FontId::new(20.0, theme::bold())));
            ui.add(egui::Label::new(RichText::new("This removes the app, its settings and the voices it downloaded. Your projects and sounds stay on your computer.").color(p.muted)).wrap());
            ui.add_space(10.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                yes = button(ui, &p, "trash", "Uninstall", Look::Stop).clicked();
                no = button(ui, &p, "x", "Cancel", Look::Outline).clicked();
            });
        });
        if yes {
            // Your last changes go into the project first.
            self.flush_panel();
            self.flush_beats();
            match crate::uninstall::all() {
                Ok(()) => { self.gone = true; ctx.send_viewport_cmd(egui::ViewportCommand::Close); }
                Err(e) => self.fail(e),
            }
        }
        if yes || no || m.should_close() { self.leaving = false; }
    }
}

/// Colour, style and a live example of a kind of button.
fn look_picker(ui: &mut Ui, p: &theme::Palette, l: &mut ButtonLook, normal: ButtonLook, colors: &[[u8; 3]], example: (&str, &str, Look), id: &str) {
    ui.vertical(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.set_min_height(34.0);
            // Any other colour.
            ui.color_edit_button_srgb(&mut l.color).on_hover_text("Any colour");
            for c in colors.iter().rev() {
                let (r, s) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
                let col = egui::Color32::from_rgb(c[0], c[1], c[2]);
                ui.painter().circle_filled(r.center(), 10.0, col);
                if l.color == *c { ui.painter().circle_stroke(r.center(), 12.5, egui::Stroke::new(2.0_f32, p.text)); }
                if s.on_hover_cursor(CursorIcon::PointingHand).clicked() { l.color = *c; }
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.set_min_height(36.0);
            button(ui, p, example.0, example.1, example.2).on_hover_text("This is how they look");
            ui.push_id(id, |ui| segments(ui, p, &mut l.fill, &[(Fill::Full, "Filled"), (Fill::Soft, "Soft"), (Fill::Outline, "Outline")]));
            if *l != normal && button(ui, p, "arrow-counter-clockwise", "", Look::Quiet).on_hover_text("Back to normal").clicked() { *l = normal; }
        });
    });
}
