use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GetForegroundWindow, GetSystemMetrics, GetWindowRect, IsIconic, IsWindow,
    IsWindowVisible, SetForegroundWindow, SetWindowPos, ShowWindow, SM_CXSMICON, SWP_NOACTIVATE,
    SWP_NOZORDER, SW_RESTORE, SW_SHOW,
};

fn hwnd(h: isize) -> HWND {
    HWND(h as *mut _)
}

/// Ön plandaki pencere; yoksa 0.
pub fn foreground() -> isize {
    // SAFETY: argümansız sorgu.
    unsafe { GetForegroundWindow() }.0 as isize
}

pub fn is_window(h: isize) -> bool {
    // SAFETY: geçersiz tutamaç IsWindow için güvenlidir (false döner).
    unsafe { IsWindow(Some(hwnd(h))) }.as_bool()
}

/// Simge durumundaki ya da tepsiye gizlenmiş pencereyi geri yükler ve ön plana
/// getirmeyi dener.
pub fn restore(h: isize) -> bool {
    let w = hwnd(h);
    // SAFETY: geçersiz tutamaçta çağrılar başarısız olur, tanımsız davranış yok.
    unsafe {
        if !IsWindowVisible(w).as_bool() {
            let _ = ShowWindow(w, SW_SHOW);
        }
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_RESTORE);
        }
        SetForegroundWindow(w).as_bool()
    }
}

/// Pencereyi bulunduğu monitörün çalışma alanının (görev çubuğu hariç) tepesine
/// hizalar ve yüksekliğini o alana yayar; genişlik korunur. Görünmez DWM kenarlıkları
/// hesaba katılır, böylece görünen çerçeve tam olarak çalışma alanına oturur.
pub fn fit_height_to_work_area(h: isize) {
    let w = hwnd(h);
    // SAFETY: tüm çıktı yapıları yerel ve çağrı boyunca canlı; geçersiz tutamaçta
    // çağrılar başarısız olur ve erken çıkılır.
    unsafe {
        let mut win = RECT::default();
        if GetWindowRect(w, &mut win).is_err() {
            return;
        }
        // Görünen çerçeve; alınamazsa pencere dikdörtgeni kullanılır (kenarlık payı 0).
        let mut vis = win;
        let _ = DwmGetWindowAttribute(
            w,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut vis as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        );
        let monitor = MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return;
        }
        let work = info.rcWork;
        let (pad_l, pad_t) = (vis.left - win.left, vis.top - win.top);
        let pad_b = win.bottom - vis.bottom;
        let vis_w = vis.right - vis.left;
        // Görünen genişlik çalışma alanına sığacak şekilde yatay konum kırpılır.
        let max_left = (work.right - vis_w).max(work.left);
        let vis_left = vis.left.clamp(work.left, max_left);
        let _ = SetWindowPos(
            w,
            None,
            vis_left - pad_l,
            work.top - pad_t,
            win.right - win.left,
            (work.bottom - work.top) + pad_t + pad_b,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// Tepsi simgesi gibi küçük simgelerin piksel boyutu (DPI'ya göre).
pub fn small_icon_size() -> u32 {
    // SAFETY: argümansız sorgu.
    let px = unsafe { GetSystemMetrics(SM_CXSMICON) };
    u32::try_from(px).ok().filter(|&p| p > 0).unwrap_or(16)
}

/// Tam başlığa göre pencere bulur; bulunamazsa 0.
pub fn find_by_title(title: &str) -> isize {
    let wide: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` NUL sonlandırılmış ve çağrı boyunca canlı.
    unsafe { FindWindowW(PCWSTR::null(), PCWSTR(wide.as_ptr())) }
        .map(|h| h.0 as isize)
        .unwrap_or(0)
}
