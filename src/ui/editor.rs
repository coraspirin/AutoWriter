//! Ana pencere düzeni (`editor_window.py` karşılığı). Durumsuzdur: her karede
//! verilen modeli çizer ve kullanıcının istediği eylemleri döndürür.

use eframe::egui::{
    self, Align, Button, ComboBox, CornerRadius, Frame, Id, Layout, Margin, ProgressBar, RichText,
    ScrollArea, Slider, Stroke, TextEdit, Ui,
};

use super::theme;
use crate::config::{APP_VERSION, HOTKEY_STOP_LABEL, SAFE_PROFILE, TARGET_LAYOUTS, TYPE_CPS_MIN};
use crate::settings::Settings;

const TEXT_ID: &str = "editor_text";
const BUTTON_SIZE: egui::Vec2 = egui::vec2(132.0, 44.0);

const INDENT_TOOLTIP: &str = "Kod editörlerinin Enter sonrası eklediği otomatik girintiyi siler \
(her satırda Shift+Home, Delete).\n\
Düz metin yazarken kapatmak satır başına zaman kazandırır.";
const LAYOUT_TOOLTIP: &str = "Yazılan makinenin (ör. RDP'deki uzak bilgisayarın) klavye düzeni.\n\
Otomatik: bu bilgisayarın düzeni. TR-Q: Türkçe Q. US-US: İngilizce (ABD).\n\
Uzak makinenin düzeni bu bilgisayardan farklıysa seçin; aksi halde \
Türkçe harfler ve semboller yanlış çıkar.";
const PLACEHOLDER: &str = "Yazdırılacak metni buraya girin. Satırlar ve özel karakterler korunur.";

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
}

pub struct EditorView<'a> {
    pub text: &'a mut String,
    pub settings: &'a mut Settings,
    pub status: &'a str,
    pub busy: bool,
    /// (yazılan, toplam) karakter; yazma sürerken.
    pub progress: Option<(usize, usize)>,
    pub update: &'a UpdateView,
}

pub fn show(ui: &mut Ui, view: EditorView<'_>) -> Vec<Action> {
    let mut actions = Vec::new();
    Frame::NONE
        .fill(theme::BG)
        .inner_margin(Margin::same(18))
        .show(ui, |ui| {
            Frame::NONE
                .fill(egui::Color32::from_rgb(0xf3, 0xf8, 0xf7))
                .stroke(Stroke::new(1.0, egui::Color32::from_rgb(0xd3, 0xe3, 0xe1)))
                .corner_radius(CornerRadius::same(22))
                .inner_margin(Margin::same(20))
                .show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.spacing_mut().item_spacing.y = 16.0;
                    header(ui, view.update, &mut actions);
                    ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                        footer(ui, view.status, view.busy, view.progress, &mut actions);
                        speed_card(ui, view.settings, &mut actions);
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            text_area(ui, view.text);
                        });
                    });
                });
        });
    actions
}

fn header(ui: &mut Ui, update: &UpdateView, actions: &mut Vec<Action>) {
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(
                RichText::new("coraspirin")
                    .size(20.0)
                    .strong()
                    .color(theme::PRIMARY),
            );
            ui.label(
                RichText::new(format!("Auto Writer  v{APP_VERSION}"))
                    .size(12.0)
                    .color(theme::MUTED),
            );
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let check = Button::new(RichText::new("🔄").size(16.0).color(theme::PRIMARY))
                .min_size(egui::vec2(34.0, 34.0))
                .corner_radius(CornerRadius::same(17));
            let enabled = *update != UpdateView::Checking;
            if ui
                .add_enabled(enabled, check)
                .on_hover_text("Güncellemeleri denetle")
                .clicked()
            {
                actions.push(Action::CheckUpdates);
            }
            update_area(ui, update, actions);
        });
    });
}

fn update_area(ui: &mut Ui, update: &UpdateView, actions: &mut Vec<Action>) {
    let small = |text: &str, color| RichText::new(text).size(12.0).color(color);
    match update {
        UpdateView::Hidden => {}
        UpdateView::Checking => {
            ui.label(small("Denetleniyor…", theme::MUTED));
        }
        UpdateView::UpToDate => {
            ui.label(small("✓ Güncel", theme::PRIMARY).strong())
                .on_hover_text(format!("Bu sürüm (v{APP_VERSION}) en günceli."));
        }
        UpdateView::Failed => {
            ui.label(small("Denetlenemedi", theme::WARNING));
        }
        UpdateView::Available(version) => {
            let button = update_button(
                &format!("⬇  Güncelle  v{version}"),
                theme::UPDATE_FILL,
                theme::UPDATE_BORDER,
                theme::UPDATE_TEXT,
            );
            if ui
                .add(button)
                .on_hover_text(format!(
                    "Yeni sürüm hazır: v{version} (şu an v{APP_VERSION}). \
                     İndirip kurmak için tıklayın."
                ))
                .clicked()
            {
                actions.push(Action::Update);
            }
        }
        UpdateView::Working(text) => {
            let button = update_button(
                text,
                theme::UPDATE_BUSY_FILL,
                theme::UPDATE_BUSY_BORDER,
                theme::UPDATE_BUSY_TEXT,
            );
            // Pasif görünüm egui'nin soluklaştırması yerine amber renklerle verilir.
            ui.add(button.sense(egui::Sense::hover()));
        }
    }
}

fn update_button(
    text: &str,
    fill: egui::Color32,
    border: egui::Color32,
    color: egui::Color32,
) -> Button<'static> {
    Button::new(
        RichText::new(text.to_owned())
            .size(13.0)
            .strong()
            .color(color),
    )
    .fill(fill)
    .stroke(Stroke::new(1.0, border))
    .corner_radius(CornerRadius::same(12))
    .min_size(egui::vec2(0.0, 32.0))
}

fn text_area(ui: &mut Ui, text: &mut String) {
    let id = Id::unique(TEXT_ID);
    let focused = ui.memory(|m| m.has_focus(id));
    let stroke = if focused {
        Stroke::new(2.0, theme::PRIMARY)
    } else {
        Stroke::new(1.0, theme::BORDER)
    };
    Frame::NONE
        .fill(theme::CARD)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let size = ui.available_size();
                    ui.add(
                        TextEdit::multiline(text)
                            .id(id)
                            .frame(Frame::NONE)
                            .hint_text(PLACEHOLDER)
                            .desired_width(f32::INFINITY)
                            .min_size(size),
                    );
                });
        });
}

fn speed_card(ui: &mut Ui, settings: &mut Settings, actions: &mut Vec<Action>) {
    Frame::NONE
        .fill(egui::Color32::from_rgb(0xfb, 0xfd, 0xfd))
        .stroke(Stroke::new(1.0, theme::CARD_BORDER))
        .corner_radius(CornerRadius::same(18))
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Yazma Hızı")
                        .size(15.0)
                        .strong()
                        .color(theme::SECTION),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!("~{} karakter/sn", settings.cps))
                            .size(13.0)
                            .strong()
                            .color(theme::PRIMARY),
                    );
                });
            });

            ui.spacing_mut().slider_width = ui.available_width();
            let slider = Slider::new(&mut settings.cps, TYPE_CPS_MIN..=SAFE_PROFILE.cps_max)
                .show_value(false)
                .step_by(1.0);
            if ui.add(slider).changed() {
                actions.push(Action::SettingsChanged);
            }
            ui.horizontal(|ui| {
                let hint = |t| RichText::new(t).size(12.0).color(theme::MUTED);
                ui.label(hint("Yavaş"));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(hint("Hızlı"));
                });
            });
            ui.separator();

            ui.horizontal(|ui| {
                let indent = ui
                    .checkbox(
                        &mut settings.clear_auto_indent,
                        RichText::new("Kod girintisini temizle").size(13.0),
                    )
                    .on_hover_text(INDENT_TOOLTIP);
                if indent.changed() {
                    actions.push(Action::SettingsChanged);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if layout_combo(ui, &mut settings.target_layout) {
                        actions.push(Action::SettingsChanged);
                    }
                    ui.label(
                        RichText::new("Hedef klavye")
                            .size(12.0)
                            .strong()
                            .color(theme::DARK_TEXT),
                    );
                });
            });
        });
}

/// Seçim değiştiyse true.
fn layout_combo(ui: &mut Ui, selected: &mut String) -> bool {
    let label = TARGET_LAYOUTS
        .iter()
        .find(|(k, _, _)| k == selected)
        .map_or("", |(_, label, _)| label);
    let mut changed = false;
    ComboBox::from_id_salt("target_layout")
        .selected_text(label)
        .width(130.0)
        .show_ui(ui, |ui| {
            for (key, label, _) in TARGET_LAYOUTS {
                if ui
                    .selectable_label(selected.as_str() == *key, *label)
                    .clicked()
                    && selected.as_str() != *key
                {
                    *selected = (*key).to_string();
                    changed = true;
                }
            }
        })
        .response
        .on_hover_text(LAYOUT_TOOLTIP);
    changed
}

fn footer(
    ui: &mut Ui,
    status: &str,
    busy: bool,
    progress: Option<(usize, usize)>,
    actions: &mut Vec<Action>,
) {
    ui.spacing_mut().item_spacing.y = 8.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let run = Button::new(
                RichText::new("Çalıştır")
                    .strong()
                    .color(egui::Color32::WHITE),
            )
            .fill(theme::PRIMARY)
            .stroke(Stroke::new(1.0, theme::PRIMARY))
            .corner_radius(CornerRadius::same(14))
            .min_size(BUTTON_SIZE);
            if ui.add_enabled(!busy, run).clicked() {
                actions.push(Action::Run);
            }
            let stop = Button::new(format!("Durdur ({HOTKEY_STOP_LABEL})"))
                .corner_radius(CornerRadius::same(14))
                .min_size(BUTTON_SIZE);
            if ui.add(stop).clicked() {
                actions.push(Action::Stop);
            }
            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                ui.add(
                    egui::Label::new(RichText::new(status).size(13.0).color(theme::DARK_TEXT))
                        .truncate(),
                );
            });
        });
    });
    if let Some((done, total)) = progress.filter(|&(_, t)| t > 0) {
        ui.add(
            ProgressBar::new(done as f32 / total as f32)
                .desired_height(8.0)
                .fill(theme::PRIMARY)
                .corner_radius(CornerRadius::same(4)),
        );
    }
}
