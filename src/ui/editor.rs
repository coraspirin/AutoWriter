//! Ana pencere düzeni (`editor_window.py` karşılığı). Durumsuzdur: her karede
//! verilen modeli çizer ve kullanıcının istediği eylemleri döndürür.

use eframe::egui::{
    self, Align, Button, Color32, ComboBox, CornerRadius, Frame, Id, Layout, Margin, RichText,
    ScrollArea, Sense, Slider, Stroke, TextEdit, Ui,
};

use super::{icons, theme};
use crate::config::{APP_NAME, APP_VERSION, HOTKEY_STOP_LABEL, TARGET_LAYOUT_AUTO, TYPE_CPS_MIN};
use crate::i18n::{self, t, K};
use crate::settings::{CustomLayout, Settings};

const TEXT_ID: &str = "editor_text";
const BUTTON_HEIGHT: f32 = 34.0;
const RADIUS: u8 = 8;

/// Sağ üstteki güncelleme alanının durumu.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum UpdateView {
    #[default]
    Hidden,
    Checking,
    UpToDate,
    Failed,
    /// Yeni sürüm var: tıklanabilir "Güncelle" düğmesi.
    Available(String),
    /// İndirme/kurulum sürüyor: düğme pasif, verilen metinle.
    Working(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Run,
    Stop,
    SettingsChanged,
    CheckUpdates,
    Update,
    OpenSettings,
    OpenAbout,
}

/// Durum noktasının rengini belirler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Idle,
    Busy,
    Error,
}

pub struct EditorView<'a> {
    pub text: &'a mut String,
    pub settings: &'a mut Settings,
    pub status: &'a str,
    pub busy: bool,
    pub tone: StatusTone,
    pub update: &'a UpdateView,
}

pub fn show(ui: &mut Ui, view: EditorView<'_>) -> Vec<Action> {
    let c = theme::colors(ui.ctx());
    let mut actions = Vec::new();
    Frame::NONE
        .fill(c.bg)
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ui.spacing_mut().item_spacing.y = 8.0;
            header(ui, view.update, view.busy, &mut actions);
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                footer(ui, view.status, (view.busy, view.tone), &mut actions);
                ui.add_space(12.0); // şerit ile alt çubuk arası 20 px (8 + 12)
                settings_strip(ui, view.settings, &mut actions);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    text_area(ui, view.text, view.settings.editor_font.points());
                });
            });
        });
    actions
}

fn header(ui: &mut Ui, update: &UpdateView, busy: bool, actions: &mut Vec<Action>) {
    let c = theme::colors(ui.ctx());
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        ui.label(
            RichText::new(APP_NAME)
                .font(theme::semibold(17.0))
                .color(c.primary),
        );
        ui.label(
            RichText::new(format!("v{APP_VERSION}"))
                .size(12.5)
                .color(c.muted),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            // Sağdan sola: önce eklenen en sağda (bilgi, dişli, yenile, güncelleme alanı).
            if icon_button(ui, !busy, icons::info)
                .on_hover_text(t(K::About))
                .clicked()
            {
                actions.push(Action::OpenAbout);
            }
            if icon_button(ui, !busy, icons::gear)
                .on_hover_text(t(K::Settings))
                .clicked()
            {
                actions.push(Action::OpenSettings);
            }
            let enabled = *update != UpdateView::Checking;
            if icon_button(ui, enabled, icons::refresh)
                .on_hover_text(t(K::CheckUpdates))
                .clicked()
            {
                actions.push(Action::CheckUpdates);
            }
            update_area(ui, update, actions);
        });
    });
}

/// Kare, kenarlıklı ikon düğmesi.
fn icon_button(
    ui: &mut Ui,
    enabled: bool,
    icon: fn(&egui::Painter, egui::Rect, Color32),
) -> egui::Response {
    let c = theme::colors(ui.ctx());
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), sense);
    let hovered = enabled && response.hovered();
    let fill = if hovered { c.primary_tint } else { c.card };
    let color = if enabled { c.primary } else { c.muted };
    let border = if hovered { c.primary } else { c.border };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    icon(painter, icons::square(rect.center(), 16.0), color);
    response
}

fn update_area(ui: &mut Ui, update: &UpdateView, actions: &mut Vec<Action>) {
    let c = theme::colors(ui.ctx());
    match update {
        UpdateView::Hidden => {}
        UpdateView::Checking => {
            ui.label(RichText::new(t(K::Checking)).size(12.5).color(c.muted));
        }
        UpdateView::UpToDate => {
            // Sağdan sola düzende önce metin, sonra (solunda) onay işareti.
            let label = ui
                .label(
                    RichText::new(t(K::UpToDate))
                        .font(theme::semibold(12.5))
                        .color(c.primary),
                )
                .on_hover_text(i18n::up_to_date_tip(APP_VERSION));
            let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
            icons::check(ui.painter(), rect, c.primary);
            let _ = label;
        }
        UpdateView::Failed => {
            ui.label(RichText::new(t(K::CheckFailed)).size(12.5).color(c.warning));
        }
        UpdateView::Available(version) => {
            let text = format!("{}  v{version}", t(K::UpdateBtn));
            let response = update_button(
                ui,
                &text,
                true,
                [c.update_fill, c.update_border, c.update_text],
            )
            .on_hover_text(i18n::update_ready_tip(version, APP_VERSION));
            if response.clicked() {
                actions.push(Action::Update);
            }
        }
        UpdateView::Working(text) => {
            // Pasif görünüm egui'nin soluklaştırması yerine amber renklerle verilir.
            update_button(
                ui,
                text,
                false,
                [c.update_busy_fill, c.update_busy_border, c.update_busy_text],
            );
        }
    }
}

/// Amber güncelleme düğmesi; solda çizilmiş indirme ikonu. `colors` = [dolgu, kenar, metin].
fn update_button(ui: &mut Ui, text: &str, clickable: bool, colors: [Color32; 3]) -> egui::Response {
    let [fill, border, color] = colors;
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), theme::semibold(13.0), color);
    let icon = 14.0;
    let size = egui::vec2(12.0 + icon + 6.0 + galley.size().x + 12.0, 32.0);
    let sense = if clickable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let fill = if clickable && response.hovered() {
        fill.gamma_multiply(0.92)
    } else {
        fill
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(RADIUS), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(RADIUS),
        Stroke::new(1.0, border),
        egui::StrokeKind::Inside,
    );
    let icon_rect = icons::square(
        egui::pos2(rect.left() + 12.0 + icon / 2.0, rect.center().y),
        icon,
    );
    icons::download(painter, icon_rect, color);
    painter.galley(
        egui::pos2(
            icon_rect.right() + 6.0,
            rect.center().y - galley.size().y / 2.0,
        ),
        galley,
        color,
    );
    response
}

fn text_area(ui: &mut Ui, text: &mut String, font_pt: f32) {
    let c = theme::colors(ui.ctx());
    let id = Id::unique(TEXT_ID);
    let focused = ui.memory(|m| m.has_focus(id));
    let stroke = if focused {
        Stroke::new(1.5, c.primary)
    } else {
        Stroke::new(1.0, c.border)
    };
    Frame::NONE
        .fill(c.card)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                text_stats(ui, text);
                let (line, _) =
                    ui.allocate_exact_size(egui::vec2(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(line, 0.0, c.divider);
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let size = ui.available_size();
                            ui.add(
                                TextEdit::multiline(text)
                                    .id(id)
                                    .frame(Frame::NONE)
                                    .font(egui::FontId::proportional(font_pt))
                                    .hint_text(t(K::Placeholder))
                                    .desired_width(f32::INFINITY)
                                    .min_size(size),
                            );
                        });
                });
            });
        });
}

/// Metin alanının altındaki ince bilgi satırı: satır ve karakter sayısı.
fn text_stats(ui: &mut Ui, text: &str) {
    let c = theme::colors(ui.ctx());
    let lines = if text.is_empty() {
        0
    } else {
        text.split('\n').count()
    };
    let chars = text.chars().filter(|&ch| ch != '\r').count();
    let size = egui::vec2(ui.available_width(), 14.0);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        ui.label(
            RichText::new(format!(
                "{lines} {}  ·  {chars} {}",
                t(K::LinesUnit),
                t(K::CharsUnit)
            ))
            .size(11.5)
            .color(c.muted),
        );
    });
}

fn separator(ui: &mut Ui) {
    let c = theme::colors(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(egui::vec2(1.0, 20.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, c.divider);
}

/// Alt ayar şeridindeki satırın yüksekliği (açılır liste yüksekliği).
const STRIP_ROW_HEIGHT: f32 = 30.0;

fn settings_strip(ui: &mut Ui, settings: &mut Settings, actions: &mut Vec<Action>) {
    let c = theme::colors(ui.ctx());
    Frame::NONE
        .fill(c.card)
        .stroke(Stroke::new(1.0, c.card_border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Sabit yükseklikli satır: tüm öğeler (en uzunu açılır liste) aynı dikey
            // merkezde hizalanır. `horizontal` varsayılan satır yüksekliğine göre ortalar.
            let row = egui::vec2(ui.available_width(), STRIP_ROW_HEIGHT);
            ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
                ui.set_min_height(STRIP_ROW_HEIGHT);
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(
                    RichText::new(t(K::Speed))
                        .font(theme::semibold(13.0))
                        .color(c.dark_text),
                );
                // Sabit öğelere pay bırakıp kalanı kaydırıcıya ver (en az 90 px).
                ui.spacing_mut().slider_width = (ui.available_width() - 410.0).clamp(90.0, 220.0);
                let max_cps = settings.speed_limit.max_cps();
                let slider = Slider::new(&mut settings.cps, TYPE_CPS_MIN..=max_cps)
                    .show_value(false)
                    .trailing_fill(true)
                    .step_by(1.0);
                // Dolgu `selection.bg_fill` rengini kullanır; kaydırıcıda ana renk olsun.
                let response = ui
                    .scope(|ui| {
                        ui.visuals_mut().selection.bg_fill = c.primary;
                        ui.add(slider)
                    })
                    .inner;
                // Kayıt yalnızca değer gerçekten değiştiyse ve sürükleme bittiğinde yazılır.
                let pending = Id::unique("cps_pending");
                if response.changed() {
                    if response.dragged() {
                        ui.data_mut(|d| d.insert_temp(pending, true));
                    } else {
                        actions.push(Action::SettingsChanged);
                    }
                }
                if response.drag_stopped()
                    && ui.data_mut(|d| d.remove_temp::<bool>(pending)).is_some()
                {
                    actions.push(Action::SettingsChanged);
                }
                ui.label(
                    RichText::new(format!("{}{}", settings.cps, t(K::PerSec)))
                        .font(theme::semibold(13.0))
                        .color(c.primary),
                );

                separator(ui);
                let indent = ui
                    .checkbox(
                        &mut settings.clear_auto_indent,
                        RichText::new(t(K::ClearIndent)).size(13.0),
                    )
                    .on_hover_text(t(K::IndentTooltip));
                if indent.changed() {
                    actions.push(Action::SettingsChanged);
                }

                separator(ui);
                ui.label(
                    RichText::new(t(K::TargetKeyboard))
                        .size(13.0)
                        .color(c.dark_text),
                );
                if layout_combo(ui, &mut settings.target_layout, &settings.custom_layouts) {
                    actions.push(Action::SettingsChanged);
                }
            });
        });
}

/// Sabit düzen anahtarının görünen adı.
/// "Otomatik", ardından listedeki düzenler (anahtar, görünen ad).
fn layout_entries(layouts: &[CustomLayout]) -> Vec<(&str, &str)> {
    std::iter::once((TARGET_LAYOUT_AUTO, t(K::LayoutAuto)))
        .chain(layouts.iter().map(|l| (l.klid.as_str(), l.name.as_str())))
        .collect()
}

/// Seçim değiştiyse true.
fn layout_combo(ui: &mut Ui, selected: &mut String, custom: &[CustomLayout]) -> bool {
    let entries = layout_entries(custom);
    let label = entries
        .iter()
        .find(|(key, _)| *key == selected.as_str())
        .map_or("", |(_, name)| *name)
        .to_string();
    let mut changed = false;
    ComboBox::from_id_salt("target_layout")
        .selected_text(label)
        .width(92.0)
        .truncate()
        .show_ui(ui, |ui| {
            // Uzun Windows düzen adları kırpılmasın; açılır liste genişlesin.
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
            for (key, name) in &entries {
                if ui
                    .selectable_label(selected.as_str() == *key, *name)
                    .clicked()
                    && selected.as_str() != *key
                {
                    *selected = (*key).to_string();
                    changed = true;
                }
            }
        })
        .response
        .on_hover_text(t(K::LayoutTooltip));
    changed
}

fn footer(ui: &mut Ui, status: &str, (busy, tone): (bool, StatusTone), actions: &mut Vec<Action>) {
    let c = theme::colors(ui.ctx());
    let size = egui::vec2(ui.available_width(), BUTTON_HEIGHT);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        {
            let run = Button::new(
                RichText::new(t(K::Run))
                    .font(theme::semibold(14.0))
                    .color(c.on_primary),
            )
            .fill(c.primary)
            .stroke(Stroke::new(1.0, c.primary))
            .corner_radius(CornerRadius::same(RADIUS))
            .min_size(egui::vec2(104.0, BUTTON_HEIGHT));
            if ui.add_enabled(!busy, run).clicked() {
                actions.push(Action::Run);
            }
            let stop = Button::new(format!("{} ({HOTKEY_STOP_LABEL})", t(K::StopBtn)))
                .corner_radius(CornerRadius::same(RADIUS))
                .min_size(egui::vec2(120.0, BUTTON_HEIGHT));
            if ui.add(stop).clicked() {
                actions.push(Action::Stop);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), Sense::hover());
                icons::dot(
                    ui.painter(),
                    rect,
                    match tone {
                        StatusTone::Idle => c.muted,
                        StatusTone::Busy => c.primary,
                        StatusTone::Error => c.error,
                    },
                );
                ui.add(
                    egui::Label::new(RichText::new(status).size(13.0).color(c.dark_text))
                        .truncate(),
                );
            });
        }
    });
}
