//! Ayarlar paneli ve "Klavye ekle" iletişim kutusu. Her değişiklik anında
//! `settings`'e yazılır; kaydetme ve yeniden uygulama çağıranın işidir.

use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, FontId, Frame, Id, Layout, Margin, Modal, Response,
    RichText, ScrollArea, Sense, Stroke, TextEdit, Ui,
};

use super::editor::layout_label;
use super::{icons, theme};
use crate::config::TARGET_LAYOUTS;
use crate::i18n::{t, Lang, K};
use crate::settings::{CustomLayout, FontSize, PaletteId, Settings, SpeedLimit, ThemeMode};

const PANEL_WIDTH: f32 = 440.0;
const ADD_WIDTH: f32 = 380.0;
const LABEL_WIDTH: f32 = 96.0;
const CHIP_HEIGHT: f32 = 28.0;

/// Panelin kareler arası durumu.
#[derive(Default)]
pub struct PanelState {
    add_open: bool,
    query: String,
    /// Windows düzen listesi; "Klavye ekle" ilk açıldığında bir kez okunur.
    layouts: Option<Vec<CustomLayout>>,
    /// Listede tek tıkla seçilen KLID.
    picked: Option<String>,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelResult {
    /// Ayarlar değişti: kaydedilmeli ve yeniden uygulanmalı.
    pub changed: bool,
    /// Panel kapatılmak istendi (✕, Esc veya dışarı tıklama).
    pub close: bool,
}

/// Arama için katlama: küçük harf, Türkçe harfler ASCII karşılığına (İ/I/ı → i, ü → u ...).
fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'İ' | 'I' | 'ı' => out.push('i'),
            '\u{307}' => {} // birleşik üst nokta
            other => {
                for lc in other.to_lowercase() {
                    out.push(match lc {
                        'ç' => 'c',
                        'ğ' => 'g',
                        'ö' => 'o',
                        'ş' => 's',
                        'ü' => 'u',
                        '\u{307}' => continue,
                        x => x,
                    });
                }
            }
        }
    }
    out
}

/// Ad ve KLID içinde, Türkçe karakter ve büyük/küçük harf duyarsız arar;
/// `exclude` içindeki KLID'ler (sabitler + eklenmişler) elenir.
pub fn filter_layouts<'a>(
    all: &'a [CustomLayout],
    query: &str,
    exclude: &[String],
) -> Vec<&'a CustomLayout> {
    let q = fold(query.trim());
    all.iter()
        .filter(|l| !exclude.iter().any(|e| e.eq_ignore_ascii_case(&l.klid)))
        .filter(|l| q.is_empty() || fold(&l.name).contains(&q) || fold(&l.klid).contains(&q))
        .collect()
}

fn mode_label(m: ThemeMode) -> &'static str {
    match m {
        ThemeMode::Light => t(K::ModeLight),
        ThemeMode::Dark => t(K::ModeDark),
        ThemeMode::System => t(K::ModeSystem),
    }
}

fn palette_label(p: PaletteId) -> &'static str {
    match p {
        PaletteId::Coral => t(K::PaletteCoral),
        PaletteId::Ocean => t(K::PaletteOcean),
        PaletteId::Forest => t(K::PaletteForest),
        PaletteId::Violet => t(K::PaletteViolet),
        PaletteId::Graphite => t(K::PaletteGraphite),
    }
}

fn font_label(f: FontSize) -> &'static str {
    match f {
        FontSize::Small => t(K::FontSmall),
        FontSize::Normal => t(K::FontNormal),
        FontSize::Large => t(K::FontLarge),
    }
}

fn speed_label(s: SpeedLimit) -> String {
    let name = match s {
        SpeedLimit::Slow => t(K::SpeedSlow),
        SpeedLimit::Safe => t(K::SpeedSafe),
        SpeedLimit::Fast => t(K::SpeedFast),
        SpeedLimit::Turbo => t(K::SpeedTurbo),
    };
    format!("{name} {}", s.max_cps())
}

/// Sabit düzenlerin ve eklenmiş düzenlerin KLID'leri (ekleme listesinden elenir).
fn taken_klids(settings: &Settings) -> Vec<String> {
    TARGET_LAYOUTS
        .iter()
        .filter_map(|(_, klid)| klid.map(str::to_string))
        .chain(settings.custom_layouts.iter().map(|l| l.klid.clone()))
        .collect()
}

fn panel_frame(ctx: &egui::Context) -> Frame {
    let c = theme::colors(ctx);
    Frame::NONE
        .fill(c.card)
        .stroke(Stroke::new(1.0, c.card_border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(18))
}

/// Ayarlar panelini çizer.
pub fn show(ctx: &egui::Context, settings: &mut Settings, state: &mut PanelState) -> PanelResult {
    let mut res = PanelResult::default();
    let max_scroll = (ctx.content_rect().height() - 140.0).max(160.0);
    let modal = Modal::new(Id::unique("settings_panel"))
        .frame(panel_frame(ctx))
        .show(ctx, |ui| {
            ui.set_width(PANEL_WIDTH);
            if title_row(ui, t(K::Settings)) {
                res.close = true;
            }
            ui.add_space(4.0);
            ScrollArea::vertical()
                .max_height(max_scroll)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    res.changed |= theme_section(ui, settings);
                    ui.separator();
                    res.changed |= keyboards_section(ui, settings, state);
                    ui.separator();
                    res.changed |= speed_section(ui, settings);
                    ui.separator();
                    res.changed |= language_section(ui, settings);
                });
        });
    if modal.should_close() {
        res.close = true;
    }
    if state.add_open {
        res.changed |= add_dialog(ctx, settings, state);
    }
    res
}

/// Başlık ve sağda ✕; ✕ tıklanırsa true.
fn title_row(ui: &mut Ui, title: &str) -> bool {
    let c = theme::colors(ui.ctx());
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .font(theme::semibold(17.0))
                .color(c.text),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            close = small_icon_button(ui, icons::close)
                .on_hover_text(t(K::Close))
                .clicked();
        });
    });
    close
}

fn section_title(ui: &mut Ui, text: &str) {
    let c = theme::colors(ui.ctx());
    ui.label(
        RichText::new(text)
            .font(theme::semibold(12.0))
            .color(c.muted),
    );
}

/// Soldaki sabit genişlikli satır etiketi, sağında sarmalanan içerik.
fn row(ui: &mut Ui, label: &str, content: impl FnOnce(&mut Ui)) {
    let c = theme::colors(ui.ctx());
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(LABEL_WIDTH, CHIP_HEIGHT),
            Layout::left_to_right(Align::Center),
            |ui| {
                ui.label(RichText::new(label).size(13.0).color(c.dark_text));
            },
        );
        ui.horizontal_wrapped(content);
    });
}

/// Seçili-düğme grubu öğesi; isteğe bağlı renk dairesiyle.
fn chip(ui: &mut Ui, selected: bool, text: &str, dot: Option<Color32>) -> Response {
    let c = theme::colors(ui.ctx());
    let color = if selected { c.primary } else { c.dark_text };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), FontId::proportional(13.0), color);
    let dot_w = if dot.is_some() { 16.0 } else { 0.0 };
    let size = egui::vec2(12.0 + dot_w + galley.size().x + 12.0, CHIP_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let hovered = response.hovered();
    let fill = if selected || hovered {
        c.primary_tint
    } else {
        c.card
    };
    let border = if selected || hovered {
        Stroke::new(if selected { 1.5 } else { 1.0 }, c.primary)
    } else {
        Stroke::new(1.0, c.border)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        border,
        egui::StrokeKind::Inside,
    );
    let mut x = rect.left() + 12.0;
    if let Some(d) = dot {
        painter.circle_filled(egui::pos2(x + 5.0, rect.center().y), 5.0, d);
        x += dot_w;
    }
    painter.galley(
        egui::pos2(x, rect.center().y - galley.size().y / 2.0),
        galley,
        color,
    );
    response
}

/// Çerçevesiz küçük ikon düğmesi (✕ gibi).
fn small_icon_button(ui: &mut Ui, icon: fn(&egui::Painter, egui::Rect, Color32)) -> Response {
    let c = theme::colors(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), c.primary_tint);
    }
    let color = if hovered { c.primary } else { c.muted };
    icon(ui.painter(), icons::square(rect.center(), 12.0), color);
    response
}

fn theme_section(ui: &mut Ui, settings: &mut Settings) -> bool {
    let mut changed = false;
    let dark = ui.ctx().theme() == egui::Theme::Dark;
    section_title(ui, t(K::SecTheme));
    row(ui, t(K::ModeLabel), |ui| {
        for &m in ThemeMode::ALL {
            if chip(ui, settings.theme_mode == m, mode_label(m), None).clicked()
                && settings.theme_mode != m
            {
                settings.theme_mode = m;
                changed = true;
            }
        }
    });
    row(ui, t(K::PaletteLabel), |ui| {
        for &p in PaletteId::ALL {
            let dot = theme::colors_for(p, dark).primary;
            if chip(ui, settings.palette == p, palette_label(p), Some(dot)).clicked()
                && settings.palette != p
            {
                settings.palette = p;
                changed = true;
            }
        }
    });
    row(ui, t(K::FontLabel), |ui| {
        for &f in FontSize::ALL {
            if chip(ui, settings.editor_font == f, font_label(f), None).clicked()
                && settings.editor_font != f
            {
                settings.editor_font = f;
                changed = true;
            }
        }
    });
    changed
}

fn keyboards_section(ui: &mut Ui, settings: &mut Settings, state: &mut PanelState) -> bool {
    let c = theme::colors(ui.ctx());
    section_title(ui, t(K::SecKeyboards));
    let fixed = TARGET_LAYOUTS
        .iter()
        .map(|(k, _)| layout_label(k))
        .collect::<Vec<_>>()
        .join(" · ");
    ui.horizontal(|ui| {
        ui.label(RichText::new(fixed).size(13.0).color(c.muted));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(t(K::BuiltIn)).size(12.5).color(c.muted));
        });
    });
    let mut remove = None;
    for l in &settings.custom_layouts {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&l.name).size(13.0).color(c.text))
                .on_hover_text(&l.klid);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if small_icon_button(ui, icons::close)
                    .on_hover_text(t(K::RemoveLayout))
                    .clicked()
                {
                    remove = Some(l.klid.clone());
                }
            });
        });
    }
    let add = Button::new(RichText::new(format!("+ {}", t(K::AddKeyboard))).size(13.0))
        .corner_radius(CornerRadius::same(8));
    if ui.add(add).clicked() {
        state.add_open = true;
        state.query.clear();
        state.picked = None;
        if state.layouts.is_none() {
            state.layouts = Some(crate::win::layout::available_layouts());
        }
        ui.data_mut(|d| d.insert_temp(search_focus_id(), true));
    }
    match remove {
        Some(klid) => {
            settings.remove_layout(&klid);
            true
        }
        None => false,
    }
}

fn speed_section(ui: &mut Ui, settings: &mut Settings) -> bool {
    let c = theme::colors(ui.ctx());
    let mut changed = false;
    section_title(ui, t(K::SecSpeedLimit));
    ui.horizontal_wrapped(|ui| {
        for &s in SpeedLimit::ALL {
            if chip(ui, settings.speed_limit == s, &speed_label(s), None).clicked()
                && settings.speed_limit != s
            {
                settings.set_speed_limit(s);
                changed = true;
            }
        }
    });
    if matches!(settings.speed_limit, SpeedLimit::Fast | SpeedLimit::Turbo) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
            icons::warning(ui.painter(), rect, c.warning);
            ui.label(
                RichText::new(t(K::SpeedWarning))
                    .size(12.5)
                    .color(c.warning),
            );
        });
    }
    changed
}

fn language_section(ui: &mut Ui, settings: &mut Settings) -> bool {
    let mut changed = false;
    section_title(ui, t(K::SecLanguage));
    ui.horizontal(|ui| {
        // Dil adları her dilde kendi yazımıyla gösterilir.
        for (l, name) in [(Lang::Tr, "Türkçe"), (Lang::En, "English")] {
            if chip(ui, settings.language == l, name, None).clicked() && settings.language != l {
                settings.language = l;
                changed = true;
            }
        }
    });
    changed
}

fn search_focus_id() -> Id {
    Id::unique("add_layout_search_focus")
}

/// "Klavye ekle" iletişim kutusu; düzen eklenirse true.
fn add_dialog(ctx: &egui::Context, settings: &mut Settings, state: &mut PanelState) -> bool {
    let c = theme::colors(ctx);
    let taken = taken_klids(settings);
    let mut add: Option<CustomLayout> = None;
    let mut close = false;
    let modal = Modal::new(Id::unique("add_layout_dialog"))
        .frame(panel_frame(ctx))
        .show(ctx, |ui| {
            ui.set_width(ADD_WIDTH);
            if title_row(ui, t(K::AddKeyboard)) {
                close = true;
            }
            let search = ui.add(
                TextEdit::singleline(&mut state.query)
                    .hint_text(t(K::SearchLayouts))
                    .desired_width(f32::INFINITY),
            );
            if ui
                .data_mut(|d| d.remove_temp::<bool>(search_focus_id()))
                .is_some()
            {
                search.request_focus();
            }
            let all = state.layouts.as_deref().unwrap_or(&[]);
            let list = filter_layouts(all, &state.query, &taken);
            Frame::NONE
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(4))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .max_height(260.0)
                        .min_scrolled_height(260.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            if list.is_empty() {
                                ui.label(
                                    RichText::new(t(K::NoLayoutMatch)).size(13.0).color(c.muted),
                                );
                            }
                            for l in list {
                                let picked = state.picked.as_deref() == Some(l.klid.as_str());
                                let item =
                                    Button::selectable(picked, RichText::new(&l.name).size(13.0))
                                        .right_text(
                                            RichText::new(&l.klid).size(11.5).color(c.muted),
                                        )
                                        .min_size(egui::vec2(ui.available_width(), 26.0));
                                let r = ui.add(item);
                                if r.clicked() {
                                    state.picked = Some(l.klid.clone());
                                }
                                if r.double_clicked() {
                                    add = Some(l.clone());
                                }
                            }
                        });
                });
            ui.add_space(4.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let can_add = state.picked.is_some();
                let ok = Button::new(
                    RichText::new(t(K::Add))
                        .font(theme::semibold(13.5))
                        .color(c.on_primary),
                )
                .fill(c.primary)
                .stroke(Stroke::new(1.0, c.primary))
                .corner_radius(CornerRadius::same(8))
                .min_size(egui::vec2(84.0, 30.0));
                if ui.add_enabled(can_add, ok).clicked() {
                    add = state.picked.as_ref().and_then(|k| {
                        all.iter()
                            .find(|l| &l.klid == k && !taken.contains(&l.klid))
                            .cloned()
                    });
                }
                let cancel = Button::new(RichText::new(t(K::Cancel)).size(13.5))
                    .corner_radius(CornerRadius::same(8))
                    .min_size(egui::vec2(84.0, 30.0));
                if ui.add(cancel).clicked() {
                    close = true;
                }
            });
        });
    if modal.should_close() {
        close = true;
    }
    let added = add.is_some();
    if let Some(l) = add {
        settings.custom_layouts.push(l);
        close = true;
    }
    if close {
        state.add_open = false;
        state.query.clear();
        state.picked = None;
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(klid: &str, name: &str) -> CustomLayout {
        CustomLayout {
            klid: klid.to_string(),
            name: name.to_string(),
        }
    }

    fn sample() -> Vec<CustomLayout> {
        vec![
            l("00000409", "ABD"),
            l("00000407", "Almanca"),
            l("00000807", "İsviçre Almancası"),
            l("0001041F", "Türkçe F"),
            l("0000041F", "Türkçe Q"),
        ]
    }

    fn names(v: Vec<&CustomLayout>) -> Vec<&str> {
        v.into_iter().map(|l| l.name.as_str()).collect()
    }

    #[test]
    fn settings_panel_filter_by_name_case_insensitive() {
        let all = sample();
        assert_eq!(
            names(filter_layouts(&all, "alm", &[])),
            ["Almanca", "İsviçre Almancası"]
        );
        assert_eq!(
            names(filter_layouts(&all, "ALM", &[])),
            ["Almanca", "İsviçre Almancası"]
        );
    }

    #[test]
    fn settings_panel_filter_folds_turkish_letters() {
        let all = sample();
        assert_eq!(
            names(filter_layouts(&all, "turk", &[])),
            ["Türkçe F", "Türkçe Q"]
        );
        assert_eq!(
            names(filter_layouts(&all, "isvic", &[])),
            ["İsviçre Almancası"]
        );
        assert_eq!(names(filter_layouts(&all, "TÜRKÇE F", &[])), ["Türkçe F"]);
    }

    #[test]
    fn settings_panel_filter_by_klid() {
        let all = sample();
        assert_eq!(names(filter_layouts(&all, "0407", &[])), ["Almanca"]);
        assert_eq!(names(filter_layouts(&all, "1041f", &[])), ["Türkçe F"]);
    }

    #[test]
    fn settings_panel_filter_excludes_klids() {
        let all = sample();
        let exclude = vec!["0000041F".to_string(), "00000407".to_string()];
        assert_eq!(
            names(filter_layouts(&all, "", &exclude)),
            ["ABD", "İsviçre Almancası", "Türkçe F"]
        );
        // Küçük harfli KLID de elenir.
        let exclude = vec!["0001041f".to_string()];
        assert_eq!(names(filter_layouts(&all, "turk", &exclude)), ["Türkçe Q"]);
    }

    #[test]
    fn settings_panel_empty_query_lists_all() {
        let all = sample();
        assert_eq!(filter_layouts(&all, "  ", &[]).len(), all.len());
    }

    #[test]
    fn settings_panel_taken_includes_fixed_and_custom() {
        let mut s = Settings::default();
        s.custom_layouts.push(l("00000407", "Almanca"));
        let taken = taken_klids(&s);
        assert!(taken.contains(&"0000041F".to_string()));
        assert!(taken.contains(&"00000409".to_string()));
        assert!(taken.contains(&"00000407".to_string()));
        assert_eq!(taken.len(), 3);
    }
}
