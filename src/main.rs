#![windows_subsystem = "windows"]

mod app;
mod config;
mod flow;
mod focus;
mod hotkey;
mod settings;
mod text;
mod typing;
mod ui;
mod updater;
mod win;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_title(config::WINDOW_TITLE)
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
