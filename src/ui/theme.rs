//! `styles.py` renklerinin egui karşılığı (yalnızca açık tema).

use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Theme,
};

pub const PRIMARY: Color32 = Color32::from_rgb(0xd0, 0x4c, 0x36);
pub const PRIMARY_HOVER: Color32 = Color32::from_rgb(0xb6, 0x3f, 0x2c);
pub const PRIMARY_TINT: Color32 = Color32::from_rgb(0xfb, 0xea, 0xe6);
pub const BG: Color32 = Color32::from_rgb(0xf6, 0xf4, 0xf3);
pub const CARD: Color32 = Color32::WHITE;
pub const BORDER: Color32 = Color32::from_rgb(0xe2, 0xdc, 0xda);
pub const CARD_BORDER: Color32 = Color32::from_rgb(0xe2, 0xdc, 0xda);
pub const DIVIDER: Color32 = Color32::from_rgb(0xec, 0xe7, 0xe5);
pub const MUTED: Color32 = Color32::from_rgb(0x7a, 0x6f, 0x6c);
pub const DARK_TEXT: Color32 = Color32::from_rgb(0x4a, 0x3f, 0x3c);
pub const TEXT: Color32 = Color32::from_rgb(0x2b, 0x22, 0x20);
pub const WARNING: Color32 = Color32::from_rgb(0xb4, 0x53, 0x09);
pub const ERROR: Color32 = Color32::from_rgb(0x9f, 0x1d, 0x14);
pub const HOVER_FILL: Color32 = PRIMARY_TINT;
/// Metin seçimi zemini.
pub const SELECTION: Color32 = Color32::from_rgb(0xf6, 0xcc, 0xc3);
pub const DISABLED_FILL: Color32 = Color32::from_rgb(0xe9, 0xe4, 0xe2);

/// "Güncelle" düğmesi (amber).
pub const UPDATE_FILL: Color32 = Color32::from_rgb(0xff, 0xf7, 0xed);
pub const UPDATE_BORDER: Color32 = Color32::from_rgb(0xf5, 0x9e, 0x0b);
pub const UPDATE_TEXT: Color32 = Color32::from_rgb(0x9a, 0x34, 0x12);
pub const UPDATE_BUSY_FILL: Color32 = Color32::from_rgb(0xfe, 0xf3, 0xc7);
pub const UPDATE_BUSY_BORDER: Color32 = Color32::from_rgb(0xfc, 0xd3, 0x4d);
pub const UPDATE_BUSY_TEXT: Color32 = Color32::from_rgb(0x92, 0x40, 0x0e);

/// Yarı kalın (semibold) yazı ailesi; font yoksa normal Proportional'a düşer.
pub fn semibold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("semibold".into()))
}

fn load_system_font(file: &str) -> Option<Arc<FontData>> {
    let dir = std::env::var_os("WINDIR")?;
    let path = std::path::Path::new(&dir).join("Fonts").join(file);
    std::fs::read(path)
        .ok()
        .map(|b| Arc::new(FontData::from_owned(b)))
}

/// Segoe UI'yi (varsa) ilk Proportional font yapar; yoksa varsayılanlar kalır.
fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let mut semibold_chain: Vec<String> = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    if let Some(data) = load_system_font("segoeui.ttf") {
        fonts.font_data.insert("segoeui".into(), data);
        if let Some(list) = fonts.families.get_mut(&FontFamily::Proportional) {
            list.insert(0, "segoeui".into());
        }
        semibold_chain.insert(0, "segoeui".into());
    }
    if let Some(data) = load_system_font("seguisb.ttf") {
        fonts.font_data.insert("seguisb".into(), data);
        semibold_chain.insert(0, "seguisb".into());
    }
    fonts
        .families
        .insert(FontFamily::Name("semibold".into()), semibold_chain);
    ctx.set_fonts(fonts);
}

pub fn apply(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_theme(Theme::Light);
    ctx.style_mut_of(Theme::Light, |style| {
        style.text_styles = [
            (
                TextStyle::Small,
                FontId::new(12.5, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(14.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Heading,
                FontId::new(17.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(14.0, FontFamily::Monospace),
            ),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 8.0);
        style.spacing.button_padding = egui::vec2(12.0, 6.0);
        style.spacing.slider_width = 160.0;

        let v = &mut style.visuals;
        v.override_text_color = Some(TEXT);
        v.panel_fill = BG;
        v.window_fill = CARD;
        v.extreme_bg_color = CARD;
        v.text_edit_bg_color = Some(CARD);
        v.faint_bg_color = BG;
        // Seçili metin `selection.stroke` rengiyle çizilir: zemin açık ton,
        // yazı koyu kalmalı (ikisi de ana renk olunca seçim okunmuyordu).
        v.selection.bg_fill = SELECTION;
        v.selection.stroke = Stroke::new(1.0, TEXT);
        v.hyperlink_color = PRIMARY;

        let radius = CornerRadius::same(8);
        let w = &mut v.widgets;
        w.noninteractive.bg_stroke = Stroke::new(1.0, DIVIDER);
        w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
        w.noninteractive.corner_radius = radius;

        w.inactive.bg_fill = DISABLED_FILL;
        w.inactive.weak_bg_fill = CARD;
        w.inactive.bg_stroke = Stroke::new(1.0, BORDER);
        w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
        w.inactive.corner_radius = radius;

        w.hovered.bg_fill = PRIMARY_HOVER;
        w.hovered.weak_bg_fill = PRIMARY_TINT;
        w.hovered.bg_stroke = Stroke::new(1.0, PRIMARY);
        w.hovered.fg_stroke = Stroke::new(1.5, TEXT);
        w.hovered.corner_radius = radius;

        w.active.bg_fill = PRIMARY_HOVER;
        w.active.weak_bg_fill = Color32::from_rgb(0xf5, 0xd5, 0xce);
        w.active.bg_stroke = Stroke::new(1.0, PRIMARY);
        w.active.fg_stroke = Stroke::new(1.5, TEXT);
        w.active.corner_radius = radius;

        w.open.weak_bg_fill = CARD;
        w.open.bg_stroke = Stroke::new(1.0, PRIMARY);
        w.open.corner_radius = radius;
    });
}
