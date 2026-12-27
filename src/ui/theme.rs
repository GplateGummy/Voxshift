//! Colours, fonts and sizes. Every colour in the app comes from here.
//!
//! The idea: colour tells you where sound comes from. Your voice is coral,
//! soundboard sounds are yellow and speech is sky blue, everywhere in the app.

use crate::config::{ButtonLook, Fill, ThemeName};
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};
use std::sync::Arc;

#[derive(Clone, Copy)]
pub struct Palette {
    pub dark: bool,
    /// Sidebar and signal strip.
    pub deep: Color32,
    pub bg: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub faint: Color32,
    pub voice: Color32,
    pub sound: Color32,
    pub speech: Color32,
    pub good: Color32,
    pub bad: Color32,
    /// Text on top of a coloured fill.
    pub on_color: Color32,
    /// Chosen in settings, the same for every theme.
    pub stop: ButtonLook,
    pub confirm: ButtonLook,
}
/// Background, text and border of a button.
pub struct Skin { pub bg: Color32, pub fg: Color32, pub edge: Option<Color32> }
impl Palette {
    pub fn stop_color(&self) -> Color32 { let c = self.stop.color; Color32::from_rgb(c[0], c[1], c[2]) }
    pub fn confirm_color(&self) -> Color32 { let c = self.confirm.color; Color32::from_rgb(c[0], c[1], c[2]) }
    /// Black or white, whichever is easier to read on a colour.
    pub fn on(&self, c: Color32) -> Color32 {
        let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.04 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } };
        let l = 0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b());
        if l > 0.22 { Color32::from_rgb(0x12, 0x13, 0x15) } else { Color32::WHITE }
    }
    /// `t` goes from 0 to 1 while the mouse is on it.
    pub fn skin(&self, l: ButtonLook, t: f32) -> Skin {
        let c = Color32::from_rgb(l.color[0], l.color[1], l.color[2]);
        // Coloured text has to stay readable on the panel behind it.
        let ink = blend(c, self.text, 0.35);
        match l.fill {
            Fill::Full => Skin { bg: blend(c, self.text, t * 0.16), fg: self.on(c), edge: None },
            Fill::Soft => Skin { bg: blend(self.panel, c, 0.22 + t * 0.12), fg: ink, edge: None },
            Fill::Outline => Skin { bg: blend(self.panel, c, t * 0.18), fg: ink, edge: Some(c) },
        }
    }
}

const fn c(h: u32) -> Color32 { Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8) }

/// The default: plain dark grey without a tint.
pub const DARK: Palette = Palette {
    dark: true, deep: c(0x161719), bg: c(0x1D1E21), panel: c(0x26272B), raised: c(0x303237), hover: c(0x3C3F45), line: c(0x44474E),
    text: c(0xF2F3F5), muted: c(0xB4B7BE), faint: c(0x8A8E97),
    voice: c(0xFF8F6B), sound: c(0xFFC857), speech: c(0x8FC7FF), good: c(0x6FD69A), bad: c(0xFF7D7D), on_color: c(0x17181A), stop: ButtonLook::STOP, confirm: ButtonLook::CONFIRM,
};
/// Pure black, for OLED screens.
pub const BLACK: Palette = Palette {
    dark: true, deep: c(0x000000), bg: c(0x080809), panel: c(0x141416), raised: c(0x1F2023), hover: c(0x2C2D31), line: c(0x37393E),
    text: c(0xF2F3F5), muted: c(0xAEB1B8), faint: c(0x82868E),
    voice: c(0xFF8F6B), sound: c(0xFFC857), speech: c(0x8FC7FF), good: c(0x6FD69A), bad: c(0xFF7D7D), on_color: c(0x0A0A0B), stop: ButtonLook::STOP, confirm: ButtonLook::CONFIRM,
};
pub const AQUA: Palette = Palette {
    dark: true, deep: c(0x0F2127), bg: c(0x152B32), panel: c(0x1B353D), raised: c(0x23424B), hover: c(0x2C4F59), line: c(0x31555F),
    text: c(0xEDF5F2), muted: c(0xA3BDBE), faint: c(0x7A989B),
    voice: c(0xFF8F6B), sound: c(0xFFC857), speech: c(0x8FC7FF), good: c(0x6FD69A), bad: c(0xFF7D7D), on_color: c(0x10242A), stop: ButtonLook::STOP, confirm: ButtonLook::CONFIRM,
};
pub const GRAPE: Palette = Palette {
    dark: true, deep: c(0x1A1326), bg: c(0x221A31), panel: c(0x2C223E), raised: c(0x382C4E), hover: c(0x463861), line: c(0x50416D),
    text: c(0xF4F0FA), muted: c(0xC0B4D2), faint: c(0x9789AD),
    voice: c(0xFF8F6B), sound: c(0xFFC857), speech: c(0x8FC7FF), good: c(0x6FD69A), bad: c(0xFF7D7D), on_color: c(0x1C1429), stop: ButtonLook::STOP, confirm: ButtonLook::CONFIRM,
};
pub const FOREST: Palette = Palette {
    dark: true, deep: c(0x121C16), bg: c(0x19271F), panel: c(0x213228), raised: c(0x2B4034), hover: c(0x365041), line: c(0x3F5B4B),
    text: c(0xEEF5F0), muted: c(0xABC1B3), faint: c(0x809A8A),
    voice: c(0xFF8F6B), sound: c(0xFFC857), speech: c(0x8FC7FF), good: c(0x6FD69A), bad: c(0xFF7D7D), on_color: c(0x142019), stop: ButtonLook::STOP, confirm: ButtonLook::CONFIRM,
};
pub const COCOA: Palette = Palette {
    dark: true, deep: c(0x1E1614), bg: c(0x281E1B), panel: c(0x342825), raised: c(0x413330), hover: c(0x50403C), line: c(0x5A4945),
    text: c(0xF8F1EE), muted: c(0xCDBBB5), faint: c(0xA18D86),
    voice: c(0xFF8F6B), sound: c(0xFFC857), speech: c(0x8FC7FF), good: c(0x6FD69A), bad: c(0xFF7D7D), on_color: c(0x211815), stop: ButtonLook::STOP, confirm: ButtonLook::CONFIRM,
};
pub const LIGHT: Palette = Palette {
    dark: false, deep: c(0xE3E5E8), bg: c(0xF3F4F6), panel: c(0xFFFFFF), raised: c(0xE7E9ED), hover: c(0xD9DCE1), line: c(0xC9CDD4),
    text: c(0x1B1D21), muted: c(0x565B65), faint: c(0x747A85),
    voice: c(0xC4441F), sound: c(0x946500), speech: c(0x1D66AE), good: c(0x1B7A47), bad: c(0xB92F2F), on_color: c(0xFFFFFF), stop: ButtonLook::STOP, confirm: ButtonLook::CONFIRM,
};

/// Every theme with its name, in the order shown in settings.
pub const THEMES: [(ThemeName, &str); 7] = [
    (ThemeName::Dark, "Dark"), (ThemeName::Black, "Black"), (ThemeName::Aqua, "Aqua"), (ThemeName::Grape, "Grape"),
    (ThemeName::Forest, "Forest"), (ThemeName::Cocoa, "Cocoa"), (ThemeName::Light, "Light"),
];

pub fn palette(t: ThemeName) -> Palette {
    match t {
        ThemeName::Dark => DARK,
        ThemeName::Black => BLACK,
        ThemeName::Aqua => AQUA,
        ThemeName::Grape => GRAPE,
        ThemeName::Forest => FOREST,
        ThemeName::Cocoa => COCOA,
        ThemeName::Light => LIGHT,
    }
}

pub fn blend(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t.clamp(0.0, 1.0)).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

pub fn semi() -> FontFamily { FontFamily::Name("semi".into()) }
pub fn bold() -> FontFamily { FontFamily::Name("bold".into()) }
pub fn icons() -> FontFamily { FontFamily::Name("icons".into()) }
pub fn icons_fill() -> FontFamily { FontFamily::Name("icons-fill".into()) }

pub const BODY: f32 = 15.0;
pub const SMALL: f32 = 13.0;

/// Adds fonts of the system for languages that Barlow doesn't have, such as
/// Chinese, Korean or Arabic. Reading them takes a moment, so this runs later.
pub fn more_fonts(ctx: egui::Context) {
    let dir = std::env::var_os("WINDIR").map(|w| std::path::PathBuf::from(w).join("Fonts")).unwrap_or_default();
    // Full paths ignore the folder.
    let files: &[&str] = if cfg!(windows) { &["segoeui.ttf", "msyh.ttc", "malgun.ttf", "Nirmala.ttc", "Nirmala.ttf", "LeelawUI.ttf"] }
        else if cfg!(target_os = "macos") { &["/System/Library/Fonts/Hiragino Sans GB.ttc", "/System/Library/Fonts/AppleSDGothicNeo.ttc", "/System/Library/Fonts/GeezaPro.ttc", "/System/Library/Fonts/Supplemental/Arial Unicode.ttf"] }
        else { &["/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc", "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"] };
    std::thread::spawn(move || {
        let mut f = fonts();
        let mut any = false;
        for n in files.iter().copied() {
            let Ok(b) = std::fs::read(dir.join(n)) else { continue };
            f.font_data.insert(n.into(), Arc::new(FontData::from_owned(b)));
            for (k, v) in f.families.iter_mut() { if *k != icons() && *k != icons_fill() { v.push(n.into()); } }
            any = true;
        }
        if any { ctx.set_fonts(f); ctx.request_repaint(); }
    });
}

pub fn fonts() -> FontDefinitions {
    let mut f = FontDefinitions::default();
    let mut add = |n: &str, d: &'static [u8]| { f.font_data.insert(n.into(), Arc::new(FontData::from_static(d))); };
    add("barlow", include_bytes!("../../assets/fonts/Barlow-Medium.ttf"));
    add("barlow-semi", include_bytes!("../../assets/fonts/Barlow-SemiBold.ttf"));
    add("barlow-bold", include_bytes!("../../assets/fonts/Barlow-Bold.ttf"));
    add("jet", include_bytes!("../../assets/fonts/JetBrainsMono-Regular.ttf"));
    add("ph", include_bytes!("../../assets/fonts/Phosphor.ttf"));
    add("ph-fill", include_bytes!("../../assets/fonts/Phosphor-Fill.ttf"));
    let rest = f.families[&FontFamily::Proportional].clone();
    let with = |n: &str| { let mut v = vec![n.to_string()]; v.extend(rest.clone()); v };
    f.families.insert(FontFamily::Proportional, with("barlow"));
    f.families.insert(semi(), with("barlow-semi"));
    f.families.insert(bold(), with("barlow-bold"));
    f.families.insert(icons(), vec!["ph".into()]);
    f.families.insert(icons_fill(), vec!["ph-fill".into()]);
    f.families.get_mut(&FontFamily::Monospace).unwrap().insert(0, "jet".into());
    f
}

pub fn apply(ctx: &egui::Context, p: &Palette, motion: bool) {
    let mut s = egui::Style::default();
    s.text_styles = [
        (TextStyle::Heading, FontId::new(24.0, bold())),
        (TextStyle::Body, FontId::proportional(BODY)),
        (TextStyle::Button, FontId::new(BODY, semi())),
        (TextStyle::Small, FontId::proportional(SMALL)),
        (TextStyle::Monospace, FontId::monospace(13.5)),
    ].into();
    s.animation_time = if motion { 0.11 } else { 0.0 };
    s.spacing.item_spacing = egui::vec2(8.0, 8.0);
    s.spacing.button_padding = egui::vec2(12.0, 6.0);
    s.spacing.interact_size.y = 30.0;
    s.spacing.slider_width = 180.0;
    s.spacing.combo_width = 220.0;
    s.spacing.scroll = egui::style::ScrollStyle { bar_width: 8.0, floating: true, floating_width: 4.0, ..egui::style::ScrollStyle::floating() };
    s.spacing.menu_margin = egui::Margin::same(6);
    s.interaction.tooltip_delay = 0.35;
    s.interaction.selectable_labels = false;
    let mut v = if p.dark { egui::Visuals::dark() } else { egui::Visuals::light() };
    v.panel_fill = p.bg;
    v.window_fill = p.panel;
    v.window_stroke = Stroke::new(1.0_f32, p.line);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = if p.dark { p.deep } else { p.panel };
    v.faint_bg_color = p.panel;
    v.override_text_color = None;
    v.hyperlink_color = p.speech;
    v.selection.bg_fill = blend(p.panel, p.speech, 0.35);
    v.selection.stroke = Stroke::new(1.0_f32, p.text);
    v.slider_trailing_fill = true;
    v.handle_shape = egui::style::HandleShape::Circle;
    v.popup_shadow = egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(if p.dark { 110 } else { 40 }) };
    v.window_shadow = v.popup_shadow;
    let r = CornerRadius::same(6);
    let w = |bg: Color32, line: Color32, fg: Color32| egui::style::WidgetVisuals { bg_fill: bg, weak_bg_fill: bg, bg_stroke: Stroke::new(1.0_f32, line), fg_stroke: Stroke::new(1.0_f32, fg), corner_radius: r, expansion: 0.0 };
    v.widgets.noninteractive = w(p.panel, p.line, p.text);
    v.widgets.inactive = w(p.raised, Color32::TRANSPARENT, p.text);
    v.widgets.hovered = w(p.hover, Color32::TRANSPARENT, p.text);
    v.widgets.active = w(p.line, p.muted, p.text);
    v.widgets.open = w(p.hover, Color32::TRANSPARENT, p.text);
    s.visuals = v;
    ctx.set_style(s);
}

/// The chosen theme with the chosen stop and confirm buttons.
pub fn with_buttons(c: &crate::config::Config) -> Palette { Palette { stop: c.stop_button, confirm: c.confirm_button, ..palette(c.theme) } }
