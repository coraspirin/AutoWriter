//! `styles.py` renklerinin egui karşılığı ; açık/koyu mod ve renk paletleri.

use std::sync::Arc;

use crate::settings::{PaletteId, ThemeMode};
use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle,
    Theme, ThemePreference,
};

/// Çalışma zamanında seçilen palet/moda göre tüm arayüz renkleri.
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub primary: Color32,
    pub primary_hover: Color32,
    pub primary_tint: Color32,
    /// Ana renk zemin üzerindeki yazı (beyaz ya da koyu; hangisi daha okunaklıysa).
    pub on_primary: Color32,
    /// Metin seçimi zemini.
    pub selection: Color32,
    pub bg: Color32,
    pub card: Color32,
    pub border: Color32,
    pub card_border: Color32,
    pub divider: Color32,
    pub muted: Color32,
    pub dark_text: Color32,
    pub text: Color32,
    pub warning: Color32,
    pub error: Color32,
    pub disabled_fill: Color32,
    /// "Güncelle" düğmesi (amber).
    pub update_fill: Color32,
    pub update_border: Color32,
    pub update_text: Color32,
    pub update_busy_fill: Color32,
    pub update_busy_border: Color32,
    pub update_busy_text: Color32,
}

const fn rgb(h: u32) -> Color32 {
    Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
}

/// `a`'dan `b`'ye doğrusal karışım (t = 0..1).
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// WCAG göreli parlaklığı (0..1).
fn luminance(c: Color32) -> f32 {
    let lin = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// İki renk arası WCAG karşıtlık oranı (1..21).
fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Ana renk üzerinde beyaz ile koyu yazıdan daha okunaklı olanı.
fn on_primary(primary: Color32) -> Color32 {
    let dark = rgb(0x1c1a19);
    if contrast(primary, Color32::WHITE) >= contrast(primary, dark) {
        Color32::WHITE
    } else {
        dark
    }
}

/// Paletin ana rengi (açık, koyu).
fn primary_pair(p: PaletteId) -> (Color32, Color32) {
    match p {
        PaletteId::Coral => (rgb(0xd04c36), rgb(0xe8705c)),
        PaletteId::Crimson => (rgb(0xb42335), rgb(0xef6b7a)),
        PaletteId::Rose => (rgb(0xc2306f), rgb(0xf07aa9)),
        PaletteId::Plum => (rgb(0x8e3a8e), rgb(0xd08ad0)),
        PaletteId::Violet => (rgb(0x7046c2), rgb(0xa283e6)),
        PaletteId::Indigo => (rgb(0x3b4bc4), rgb(0x8b97f0)),
        PaletteId::Navy => (rgb(0x1e3a6e), rgb(0x7d9ad6)),
        PaletteId::Ocean => (rgb(0x1f6fb2), rgb(0x5aa0e0)),
        PaletteId::Sky => (rgb(0x0a7aa3), rgb(0x45c3e6)),
        PaletteId::Teal => (rgb(0x0f7c7a), rgb(0x4fc1bd)),
        PaletteId::Forest => (rgb(0x2f7d4f), rgb(0x5fb383)),
        PaletteId::Olive => (rgb(0x667520), rgb(0xa9bd52)),
        PaletteId::Amber => (rgb(0xb35c00), rgb(0xf0a04b)),
        PaletteId::Brown => (rgb(0x8a5a3c), rgb(0xc99a78)),
        PaletteId::Graphite => (rgb(0x4a5260), rgb(0xa3acb9)),
    }
}

pub fn colors_for(p: PaletteId, dark: bool) -> Colors {
    let (light_primary, dark_primary) = primary_pair(p);
    if dark {
        let primary = dark_primary;
        let bg = rgb(0x1c1a19);
        let card = rgb(0x262322);
        Colors {
            primary,
            primary_hover: mix(primary, Color32::WHITE, 0.18),
            primary_tint: mix(card, primary, 0.22),
            on_primary: on_primary(primary),
            selection: mix(bg, primary, 0.45),
            bg,
            card,
            border: rgb(0x3a3533),
            card_border: rgb(0x3a3533),
            divider: rgb(0x302c2b),
            muted: rgb(0xa39894),
            dark_text: rgb(0xd4cbc8),
            text: rgb(0xece6e4),
            warning: rgb(0xf0a54a),
            error: rgb(0xf87171),
            disabled_fill: rgb(0x332f2d),
            update_fill: rgb(0x3a2a14),
            update_border: rgb(0xb97a0b),
            update_text: rgb(0xfbbf77),
            update_busy_fill: rgb(0x3d3412),
            update_busy_border: rgb(0x8a6d1a),
            update_busy_text: rgb(0xf3d27a),
        }
    } else {
        let primary = light_primary;
        // Mercan: önceki sabitlerle birebir; diğerleri ana renkten türetilir.
        let (primary_hover, primary_tint, selection) = if p == PaletteId::Coral {
            (rgb(0xb63f2c), rgb(0xfbeae6), rgb(0xf6ccc3))
        } else {
            (
                mix(primary, Color32::BLACK, 0.15),
                mix(Color32::WHITE, primary, 0.10),
                mix(Color32::WHITE, primary, 0.28),
            )
        };
        Colors {
            primary,
            primary_hover,
            primary_tint,
            on_primary: on_primary(primary),
            selection,
            bg: rgb(0xf6f4f3),
            card: Color32::WHITE,
            border: rgb(0xe2dcda),
            card_border: rgb(0xe2dcda),
            divider: rgb(0xece7e5),
            muted: rgb(0x7a6f6c),
            dark_text: rgb(0x4a3f3c),
            text: rgb(0x2b2220),
            warning: rgb(0xb45309),
            error: rgb(0x9f1d14),
            disabled_fill: rgb(0xe9e4e2),
            update_fill: rgb(0xfff7ed),
            update_border: rgb(0xf59e0b),
            update_text: rgb(0x9a3412),
            update_busy_fill: rgb(0xfef3c7),
            update_busy_border: rgb(0xfcd34d),
            update_busy_text: rgb(0x92400e),
        }
    }
}

/// Basılı düğme zemini (yalnızca stil kurulumunda kullanılır).
fn pressed_fill(p: PaletteId, c: &Colors, dark: bool) -> Color32 {
    if !dark && p == PaletteId::Coral {
        rgb(0xf5d5ce)
    } else {
        mix(c.primary_tint, c.primary, 0.2)
    }
}

/// Paletin açık moddaki ana rengi (RGB); overlay vurgusu için.
pub fn accent_rgb(p: PaletteId) -> [u8; 3] {
    let c = primary_pair(p).0;
    [c.r(), c.g(), c.b()]
}

fn palette_id() -> egui::Id {
    egui::Id::unique("autowriter_palette")
}

/// Geçerli egui temasına (açık/koyu) ve kayıtlı palete göre renkler.
pub fn colors(ctx: &egui::Context) -> Colors {
    let p = ctx
        .data(|d| d.get_temp::<PaletteId>(palette_id()))
        .unwrap_or(PaletteId::Coral);
    colors_for(p, ctx.theme() == Theme::Dark)
}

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

fn style_for(ctx: &egui::Context, theme: Theme, p: PaletteId) {
    let dark = theme == Theme::Dark;
    let c = colors_for(p, dark);
    ctx.style_mut_of(theme, |style| {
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
        v.dark_mode = dark;
        v.override_text_color = Some(c.text);
        v.panel_fill = c.bg;
        v.window_fill = c.card;
        v.extreme_bg_color = c.card;
        v.text_edit_bg_color = Some(c.card);
        v.faint_bg_color = c.bg;
        // Seçili metin `selection.stroke` rengiyle çizilir: zemin açık ton,
        // yazı koyu kalmalı (ikisi de ana renk olunca seçim okunmuyordu).
        v.selection.bg_fill = c.selection;
        v.selection.stroke = Stroke::new(1.0, c.text);
        v.hyperlink_color = c.primary;

        let radius = CornerRadius::same(8);
        let w = &mut v.widgets;
        w.noninteractive.bg_stroke = Stroke::new(1.0, c.divider);
        w.noninteractive.fg_stroke = Stroke::new(1.0, c.text);
        w.noninteractive.corner_radius = radius;

        w.inactive.bg_fill = c.disabled_fill;
        w.inactive.weak_bg_fill = c.card;
        w.inactive.bg_stroke = Stroke::new(1.0, c.border);
        w.inactive.fg_stroke = Stroke::new(1.0, c.text);
        w.inactive.corner_radius = radius;

        w.hovered.bg_fill = c.primary_hover;
        w.hovered.weak_bg_fill = c.primary_tint;
        w.hovered.bg_stroke = Stroke::new(1.0, c.primary);
        w.hovered.fg_stroke = Stroke::new(1.5, c.text);
        w.hovered.corner_radius = radius;

        w.active.bg_fill = c.primary_hover;
        w.active.weak_bg_fill = pressed_fill(p, &c, dark);
        w.active.bg_stroke = Stroke::new(1.0, c.primary);
        w.active.fg_stroke = Stroke::new(1.5, c.text);
        w.active.corner_radius = radius;

        w.open.weak_bg_fill = c.card;
        w.open.bg_stroke = Stroke::new(1.0, c.primary);
        w.open.corner_radius = radius;
    });
}

/// Paleti kaydeder, iki egui temasının stilini kurar ve modu seçer.
/// Fontlar yalnızca ilk çağrıda yüklenir.
pub fn apply(ctx: &egui::Context, mode: ThemeMode, palette: PaletteId) {
    let fonts_id = egui::Id::unique("autowriter_fonts_installed");
    if ctx.data(|d| d.get_temp::<bool>(fonts_id)).is_none() {
        install_fonts(ctx);
        ctx.data_mut(|d| d.insert_temp(fonts_id, true));
    }
    ctx.data_mut(|d| d.insert_temp(palette_id(), palette));
    style_for(ctx, Theme::Light, palette);
    style_for(ctx, Theme::Dark, palette);
    ctx.set_theme(match mode {
        ThemeMode::Light => ThemePreference::Light,
        ThemeMode::Dark => ThemePreference::Dark,
        ThemeMode::System => ThemePreference::System,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rgb(h: u32) -> Color32 {
        Color32::from_rgb((h >> 16) as u8, (h >> 8) as u8, h as u8)
    }

    fn luma(c: Color32) -> f32 {
        0.299 * f32::from(c.r()) + 0.587 * f32::from(c.g()) + 0.114 * f32::from(c.b())
    }

    #[test]
    fn coral_light_matches_previous_constants() {
        let c = colors_for(PaletteId::Coral, false);
        assert_eq!(c.primary, rgb(0xd04c36));
        assert_eq!(c.primary_hover, rgb(0xb63f2c));
        assert_eq!(c.primary_tint, rgb(0xfbeae6));
        assert_eq!(c.on_primary, Color32::WHITE);
        assert_eq!(c.selection, rgb(0xf6ccc3));
        assert_eq!(c.bg, rgb(0xf6f4f3));
        assert_eq!(c.card, Color32::WHITE);
        assert_eq!(c.border, rgb(0xe2dcda));
        assert_eq!(c.card_border, rgb(0xe2dcda));
        assert_eq!(c.divider, rgb(0xece7e5));
        assert_eq!(c.muted, rgb(0x7a6f6c));
        assert_eq!(c.dark_text, rgb(0x4a3f3c));
        assert_eq!(c.text, rgb(0x2b2220));
        assert_eq!(c.warning, rgb(0xb45309));
        assert_eq!(c.error, rgb(0x9f1d14));
        assert_eq!(c.disabled_fill, rgb(0xe9e4e2));
        assert_eq!(c.update_fill, rgb(0xfff7ed));
        assert_eq!(c.update_border, rgb(0xf59e0b));
        assert_eq!(c.update_text, rgb(0x9a3412));
        assert_eq!(c.update_busy_fill, rgb(0xfef3c7));
        assert_eq!(c.update_busy_border, rgb(0xfcd34d));
        assert_eq!(c.update_busy_text, rgb(0x92400e));
    }

    #[test]
    fn dark_text_contrasts_with_card() {
        for &p in PaletteId::ALL {
            let c = colors_for(p, true);
            assert!((luma(c.text) - luma(c.card)).abs() > 120.0, "{p:?}");
        }
    }

    #[test]
    fn on_primary_is_readable() {
        for dark in [false, true] {
            for &p in PaletteId::ALL {
                let c = colors_for(p, dark);
                let ratio = contrast(c.on_primary, c.primary);
                assert!(ratio >= 4.0, "{p:?} dark={dark}");
            }
        }
        // Koyu modda açık ana renkler koyu yazı alır.
        for p in [PaletteId::Graphite, PaletteId::Ocean] {
            assert_ne!(colors_for(p, true).on_primary, Color32::WHITE, "{p:?}");
        }
    }

    #[test]
    fn palettes_have_distinct_primary() {
        for dark in [false, true] {
            let all: Vec<Color32> = PaletteId::ALL
                .iter()
                .map(|&p| colors_for(p, dark).primary)
                .collect();
            for i in 0..all.len() {
                for j in i + 1..all.len() {
                    assert_ne!(all[i], all[j]);
                }
            }
        }
    }
}
