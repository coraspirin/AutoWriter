//! Panodan Unicode metin okuma.

use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
};
use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;

/// Panoyu kapatır (açıkken her çıkış yolunda).
struct Open;

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: yalnızca başarılı OpenClipboard'dan sonra oluşturulur.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

/// Panodaki metin; yoksa ya da pano açılamazsa `None`.
pub fn read_text() -> Option<String> {
    let format = u32::from(CF_UNICODETEXT.0);
    // SAFETY: pano yalnızca bu işlev boyunca açık tutulur; bellek kilitlenip
    // `GlobalSize` sınırı içinde okunur, ardından kilit kaldırılır.
    unsafe {
        IsClipboardFormatAvailable(format).ok()?;
        OpenClipboard(None).ok()?;
        let _open = Open;
        let handle: HANDLE = GetClipboardData(format).ok()?;
        let global = HGLOBAL(handle.0);
        let ptr = GlobalLock(global) as *const u16;
        if ptr.is_null() {
            return None;
        }
        let max = GlobalSize(global) / 2;
        let units = std::slice::from_raw_parts(ptr, max);
        let len = units.iter().position(|&u| u == 0).unwrap_or(max);
        let text = String::from_utf16_lossy(&units[..len]);
        let _ = GlobalUnlock(global);
        Some(text)
    }
}
