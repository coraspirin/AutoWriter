#![windows_subsystem = "windows"]

mod app;
mod config;
mod flow;
mod focus;
mod hotkey;
mod i18n;
mod settings;
mod shortcuts;
mod text;
mod typing;
mod ui;
mod updater;
mod win;

/// Tek örnek kilidi; süreç ömrü boyunca tutulur (süreç ölünce Windows serbest bırakır).
/// Zaten çalışan bir örnek varsa onun penceresini öne getirip `false` döner.
fn acquire_single_instance() -> bool {
    use windows::core::w;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;

    // SAFETY: sabit ad; tutamak bilerek kapatılmaz, süreç sonuna kadar yaşar.
    let created = unsafe { CreateMutexW(None, false, w!("CoraspirinAutoWriter_singleton")) };
    // SAFETY: CreateMutexW hemen ardından, aynı iş parçacığında okunur.
    let already = created.is_err() || unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
    if already {
        let existing = win::window::find_by_title(config::WINDOW_TITLE);
        if win::window::is_window(existing) {
            win::window::restore(existing);
        }
        return false;
    }
    true
}

fn main() -> eframe::Result<()> {
    // Güncellemeden sonra başlatıldıysak eski sürecin kapanmasını bekle; aksi halde
    // aşağıdaki tek örnek kontrolü yeni sürümü hemen kapatır.
    updater::finish_pending_update(&std::env::args().collect::<Vec<_>>());
    if !acquire_single_instance() {
        return Ok(());
    }

    // İkon kayıtlı paletin rengiyle çizilir; açılışta önce varsayılan renk görünmez.
    let palette = settings::load_from(settings::SETTINGS_PATH).palette;
    let icon = ui::app_icon::render(
        ui::theme::colors_for(palette, false).primary,
        ui::app_icon::ICON_PX,
    );
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(config::WINDOW_TITLE)
            .with_icon(icon)
            .with_inner_size([config::WINDOW_MIN_WIDTH, config::WINDOW_MIN_HEIGHT])
            .with_min_inner_size([config::WINDOW_MIN_WIDTH, config::WINDOW_MIN_HEIGHT]),
        ..Default::default()
    };
    eframe::run_native(
        config::WINDOW_TITLE,
        options,
        Box::new(|cc| Ok(Box::new(app::AutoWriterApp::new(cc)))),
    )
}
