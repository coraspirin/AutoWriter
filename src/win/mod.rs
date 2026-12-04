//! Win32 katmanı: zamanlama, klavye düzeni, SendInput ve pencere yardımcıları.

pub mod clipboard;
pub mod input;
pub mod layout;
pub mod timing;
pub mod tray;
pub mod window;

/// Klavye düzeni yükleyen testler sistem durumuna dokunur; paralel çalışmasın.
#[cfg(test)]
pub(crate) static LAYOUT_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
