//! "Hakkında" penceresi: sürüm, kullanım amacı, geliştirici, iletişim ve lisans.

use eframe::egui::{self, Id, Modal, RichText, Ui};

use super::settings_panel::{panel_frame, title_row};
use super::theme;
use crate::config::{APP_NAME, APP_VERSION, CONTACT_EMAIL, DEVELOPER, GITHUB_REPO};
use crate::i18n::{t, K};

const WIDTH: f32 = 380.0;
const LABEL_WIDTH: f32 = 86.0;

/// Pencereyi çizer; kapatılmak istenirse (✕, Esc, dışarı tıklama) true.
pub fn show(ctx: &egui::Context) -> bool {
    let mut close = false;
    let modal = Modal::new(Id::unique("about_dialog"))
        .frame(panel_frame(ctx))
        .show(ctx, |ui| {
            ui.set_width(WIDTH);
            if title_row(ui, t(K::About)) {
                close = true;
            }
            let c = theme::colors(ui.ctx());
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(APP_NAME)
                        .font(theme::semibold(15.0))
                        .color(c.primary),
                );
                ui.label(
                    RichText::new(format!("v{APP_VERSION}"))
                        .size(12.5)
                        .color(c.muted),
                );
            });
            ui.label(RichText::new(t(K::AboutPurpose)).size(13.0).color(c.text));
            ui.separator();
            info_row(ui, t(K::AboutDeveloper), |ui| {
                ui.hyperlink_to(
                    RichText::new(DEVELOPER).size(13.0),
                    format!("https://github.com/{DEVELOPER}"),
                );
            });
            info_row(ui, t(K::AboutContact), |ui| {
                ui.hyperlink_to(
                    RichText::new(CONTACT_EMAIL).size(13.0),
                    format!("mailto:{CONTACT_EMAIL}"),
                );
            });
            info_row(ui, "GitHub", |ui| {
                ui.hyperlink_to(
                    RichText::new(GITHUB_REPO).size(13.0),
                    format!("https://github.com/{GITHUB_REPO}"),
                );
            });
            info_row(ui, t(K::AboutLicense), |ui| {
                ui.label(RichText::new("MIT").size(13.0).color(c.text));
            });
            ui.label(
                RichText::new(t(K::AboutLicenseText))
                    .size(12.0)
                    .color(c.muted),
            );
            ui.label(
                RichText::new(format!("© 2026 {DEVELOPER}"))
                    .size(12.0)
                    .color(c.muted),
            );
        });
    close || modal.should_close()
}

/// Soldaki sabit genişlikli etiket, sağında değer.
fn info_row(ui: &mut Ui, label: &str, value: impl FnOnce(&mut Ui)) {
    let c = theme::colors(ui.ctx());
    ui.horizontal(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(LABEL_WIDTH, 20.0),
            egui::Layout::left_to_right(egui::Align::Center),
            |ui| {
                ui.label(RichText::new(label).size(13.0).color(c.dark_text));
            },
        );
        value(ui);
    });
}
