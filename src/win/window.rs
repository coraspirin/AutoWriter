use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetForegroundWindow, IsIconic, IsWindow, SetForegroundWindow, ShowWindow,
    SW_RESTORE,
};

fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

/// Ön plandaki pencere; yoksa 0.
#[allow(dead_code)] // Task 5 (odak) kullanacak
pub fn foreground() -> isize {
    // SAFETY: argümansız sorgu.
    unsafe { GetForegroundWindow() }.0 as isize
}

#[allow(dead_code)] // Task 5 (odak) kullanacak
pub fn is_window(h: isize) -> bool {
    // SAFETY: geçersiz tutamaç IsWindow için güvenlidir (false döner).
    unsafe { IsWindow(Some(hwnd(h))) }.as_bool()
}

/// Simge durumundaki pencereyi geri yükler ve ön plana getirmeyi dener.
#[allow(dead_code)] // Task 5 (odak) kullanacak
pub fn restore(h: isize) -> bool {
    let w = hwnd(h);
    // SAFETY: geçersiz tutamaçta çağrılar başarısız olur, tanımsız davranış yok.
    unsafe {
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_RESTORE);
        }
        SetForegroundWindow(w).as_bool()
    }
}

/// Tam başlığa göre pencere bulur; bulunamazsa 0.
#[allow(dead_code)] // Task 5 (odak) kullanacak
pub fn find_by_title(title: &str) -> isize {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` NUL sonlandırılmış ve çağrı boyunca canlı.
    unsafe { FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) }
        .map(|h| h.0 as isize)
        .unwrap_or(0)
}
