//! Geri sayım / ilerleme kartı: odak almayan, fareyi geçiren, en üstte duran
//! ham Win32 penceresi. UI iş parçacığında yaşar; çizim `WM_PAINT` içinde GDI ile.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, Once};

use crate::i18n::{remaining, t, K};
use std::time::Duration;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint,
    FillRect, GetDeviceCaps, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, RoundRect,
    SelectObject, SetBkMode, SetTextColor, UpdateWindow, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DEFAULT_PITCH, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FONT_QUALITY,
    FW_BOLD, FW_SEMIBOLD, HDC, HGDIOBJ, LOGPIXELSX, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetCursorPos, GetSystemMetrics,
    IsWindowVisible, RegisterClassExW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow,
    HWND_TOPMOST, LWA_ALPHA, LWA_COLORKEY, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE, SW_HIDE,
    SW_SHOWNOACTIVATE, WM_PAINT, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const CLASS_NAME: PCWSTR = w!("AutoWriterCountdownOverlay");

/// Mantıksal boyutlar (96 DPI); ekran DPI'sına göre ölçeklenir.
const CARD_WIDTH: i32 = 220;
const CARD_HEIGHT: i32 = 130;
const CARD_RADIUS: i32 = 44;
const PADDING_Y: i32 = 20;
const TITLE_HEIGHT: i32 = 26;
const TITLE_PT: i32 = 11;
/// Ekran kenarına uzaklık (Python ile aynı).
const CORNER_MARGIN: i32 = 28;
const NUMBER_PT: i32 = 32;
/// İlerleme kartı (mantıksal boyutlar).
// Kalan süre ve kısayol ipucu ayrı satırlarda; 300 px her ikisine de pay bırakır.
const PROGRESS_WIDTH: i32 = 300;
const PROGRESS_HEIGHT: i32 = 158;
const COUNT_PT: i32 = 18;
const HINT_PT: i32 = 9;
const BAR_MARGIN_X: i32 = 26;
const BAR_HEIGHT: i32 = 6;

/// Köşelerin saydam görünmesi için renk anahtarı (kartta kullanılmaz).
const KEY_COLOR: COLORREF = rgb(255, 0, 255);
const CARD_FILL: COLORREF = rgb(15, 23, 42);
/// rgba(148, 163, 184, 80) kart rengiyle karıştırılmış hali.
const CARD_BORDER: COLORREF = rgb(56, 65, 84);
const TITLE_COLOR: COLORREF = rgb(0xe2, 0xe8, 0xf0);
const NUMBER_COLOR: COLORREF = rgb(255, 255, 255);
const HINT_COLOR: COLORREF = rgb(0x94, 0xa3, 0xb8);
const BAR_TRACK: COLORREF = rgb(51, 65, 85);
/// Çubuk dolgusu varsayılanı: Mercan (#D04C36); 0x00BBGGRR (COLORREF) olarak.
static BAR_FILL_RGB: AtomicU32 = AtomicU32::new(0xd0 | 0x4c << 8 | 0x36 << 16);

fn accent() -> COLORREF {
    COLORREF(BAR_FILL_RGB.load(Ordering::Relaxed))
}

fn set_accent_color(c: [u8; 3]) {
    BAR_FILL_RGB.store(rgb(c[0], c[1], c[2]).0, Ordering::Relaxed);
}
/// rgba(.., 230) karşılığı pencere saydamlığı.
const CARD_ALPHA: u8 = 230;

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
}

/// Kartta gösterilen içerik. `wnd_proc` aynı (UI) iş parçacığında okur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Content {
    Countdown(u32),
    Progress {
        done: usize,
        total: usize,
        remaining: Duration,
        paused: bool,
    },
}

static CONTENT: Mutex<Content> = Mutex::new(Content::Countdown(0));

fn content() -> Content {
    *CONTENT.lock().unwrap_or_else(|e| e.into_inner())
}

fn set_content(c: Content) {
    *CONTENT.lock().unwrap_or_else(|e| e.into_inner()) = c;
}

pub struct Overlay {
    hwnd: HWND,
}

impl Overlay {
    /// Pencereyi gizli olarak oluşturur. Başarısız olursa kart hiç görünmez.
    pub fn new() -> Self {
        static REGISTER: Once = Once::new();
        // SAFETY: sınıf bir kez kaydedilir; pencere bu iş parçacığında
        // oluşturulur ve Drop'ta yok edilir.
        unsafe {
            let hinstance = GetModuleHandleW(None).unwrap_or_default();
            REGISTER.call_once(|| {
                let class = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(wnd_proc),
                    hInstance: hinstance.into(),
                    lpszClassName: CLASS_NAME,
                    ..Default::default()
                };
                RegisterClassExW(&class);
            });
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT,
                CLASS_NAME,
                w!("AutoWriterCountdown"),
                WS_POPUP,
                0,
                0,
                CARD_WIDTH,
                CARD_HEIGHT,
                None,
                None,
                Some(hinstance.into()),
                None,
            )
            .unwrap_or_default();
            if !hwnd.is_invalid() {
                let _ = SetLayeredWindowAttributes(
                    hwnd,
                    KEY_COLOR,
                    CARD_ALPHA,
                    LWA_COLORKEY | LWA_ALPHA,
                );
            }
            Self { hwnd }
        }
    }

    pub fn hwnd(&self) -> isize {
        self.hwnd.0 as isize
    }

    /// Geri sayım sayısını gösterir; odak çalmaz.
    pub fn show(&self, n: u32) {
        set_content(Content::Countdown(n));
        self.present(CARD_WIDTH, CARD_HEIGHT, true);
    }

    /// Yazma ilerlemesini (ya da duraklatılmış hâlini) gösterir. İlk çağrıda kart
    /// köşeye yerleşir; sonrakiler yalnızca yeniden çizer (imleç taşınsa da kart
    /// yerinde kalır).
    pub fn show_progress(&self, done: usize, total: usize, remaining: Duration, paused: bool) {
        let c = Content::Progress {
            done,
            total,
            remaining,
            paused,
        };
        let placed = matches!(content(), Content::Progress { .. }) && self.visible();
        if placed && content() == c {
            return;
        }
        set_content(c);
        self.present(PROGRESS_WIDTH, PROGRESS_HEIGHT, !placed);
    }

    /// Çubuk dolgu rengini değiştirir (bir sonraki çizimde geçerli olur).
    pub fn set_accent(&self, rgb: [u8; 3]) {
        set_accent_color(rgb);
    }

    fn visible(&self) -> bool {
        // SAFETY: salt okunur sorgu.
        !self.hwnd.is_invalid() && unsafe { IsWindowVisible(self.hwnd).as_bool() }
    }

    fn present(&self, width: i32, height: i32, place: bool) {
        if self.hwnd.is_invalid() {
            return;
        }
        // SAFETY: pencere bu nesneye ait ve canlı.
        unsafe {
            if place {
                let scale = |v: i32| v * dpi(None) / 96;
                let (w, h) = (scale(width), scale(height));
                // Python `_move_to_corner`: imlecin bulunduğu ekranın çalışma
                // alanının (görev çubuğu hariç) sağ alt köşesi. Her gösterimde
                // yeniden hesaplanır; imleç çalıştırmalar arasında taşınmış olabilir.
                let work = work_area_under_cursor();
                let margin = scale(CORNER_MARGIN);
                let x = work.right - w - margin;
                let y = work.bottom - h - margin;
                let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE);
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            let _ = InvalidateRect(Some(self.hwnd), None, false);
            let _ = UpdateWindow(self.hwnd);
        }
    }

    pub fn hide(&self) {
        if !self.hwnd.is_invalid() {
            // SAFETY: pencere bu nesneye ait.
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
        }
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        if !self.hwnd.is_invalid() {
            // SAFETY: pencereyi oluşturan iş parçacığındayız.
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

/// İmlecin altındaki (yoksa birincil) ekranın çalışma alanı.
fn work_area_under_cursor() -> RECT {
    // SAFETY: yalnızca yerel yapılara yazan sorgular.
    unsafe {
        let mut cursor = POINT::default();
        let _ = GetCursorPos(&mut cursor);
        let monitor = MonitorFromPoint(cursor, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info).as_bool() {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: GetSystemMetrics(SM_CXSCREEN),
                bottom: GetSystemMetrics(SM_CYSCREEN),
            }
        }
    }
}

/// Ekran DC'sinin (ya da verilen DC'nin) yatay DPI'sı.
fn dpi(hdc: Option<HDC>) -> i32 {
    // SAFETY: NULL DC ekranı temsil eder; GetDC/ReleaseDC eşleşir.
    unsafe {
        match hdc {
            Some(dc) => GetDeviceCaps(Some(dc), LOGPIXELSX),
            None => {
                use windows::Win32::Graphics::Gdi::{GetDC, ReleaseDC};
                let dc = GetDC(None);
                let v = GetDeviceCaps(Some(dc), LOGPIXELSX);
                ReleaseDC(None, dc);
                v
            }
        }
        .max(96)
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

unsafe fn draw_text(hdc: HDC, text: &str, pt: i32, weight: u32, color: COLORREF, rect: &mut RECT) {
    let height = -(pt * dpi(Some(hdc)) / 72);
    let font = CreateFontW(
        height,
        0,
        0,
        0,
        weight as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        FONT_QUALITY(5), // CLEARTYPE_QUALITY
        (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
        w!("Segoe UI"),
    );
    let old = SelectObject(hdc, font.into());
    SetTextColor(hdc, color);
    let mut buf = wide(text);
    DrawTextW(
        hdc,
        &mut buf,
        rect,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    SelectObject(hdc, old);
    let _ = DeleteObject(font.into());
}

unsafe fn paint(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    let scale = |v: i32| v * dpi(Some(hdc)) / 96;
    let mut client = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut client);

    let key = CreateSolidBrush(KEY_COLOR);
    FillRect(hdc, &client, key);
    let _ = DeleteObject(key.into());

    let fill = CreateSolidBrush(CARD_FILL);
    let pen = CreatePen(PS_SOLID, 1, CARD_BORDER);
    let old_brush = SelectObject(hdc, fill.into());
    let old_pen = SelectObject(hdc, pen.into());
    let radius = scale(CARD_RADIUS);
    let _ = RoundRect(hdc, 0, 0, client.right, client.bottom, radius, radius);
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(HGDIOBJ::from(fill));
    let _ = DeleteObject(HGDIOBJ::from(pen));

    SetBkMode(hdc, TRANSPARENT);
    match content() {
        Content::Countdown(n) => paint_countdown(hdc, &client, n),
        Content::Progress {
            done,
            total,
            remaining,
            paused,
        } => paint_progress(hdc, &client, done, total, remaining, paused),
    }

    let _ = EndPaint(hwnd, &ps);
}

/// Yatay şerit: kartın tam genişliğinde, `top`'tan `height` yüksekliğinde.
fn row(client: &RECT, top: i32, height: i32) -> RECT {
    RECT {
        left: 0,
        top,
        right: client.right,
        bottom: top + height,
    }
}

unsafe fn paint_countdown(hdc: HDC, client: &RECT, n: u32) {
    let scale = |v: i32| v * dpi(Some(hdc)) / 96;
    let top = scale(PADDING_Y);
    let mut title_rect = row(client, top, scale(TITLE_HEIGHT));
    draw_text(
        hdc,
        t(K::CountdownTitle),
        TITLE_PT,
        FW_SEMIBOLD.0,
        TITLE_COLOR,
        &mut title_rect,
    );
    let mut number_rect = RECT {
        top: title_rect.bottom,
        bottom: client.bottom - scale(PADDING_Y),
        ..*client
    };
    draw_text(
        hdc,
        &n.to_string(),
        NUMBER_PT,
        FW_BOLD.0,
        NUMBER_COLOR,
        &mut number_rect,
    );
}

unsafe fn paint_progress(
    hdc: HDC,
    client: &RECT,
    done: usize,
    total: usize,
    remaining: Duration,
    paused: bool,
) {
    let scale = |v: i32| v * dpi(Some(hdc)) / 96;
    let percent = (done * 100).checked_div(total).unwrap_or(0);
    let mut title = row(client, scale(18), scale(22));
    let state = if paused { t(K::Paused) } else { t(K::Typing) };
    draw_text(
        hdc,
        &format!("{state} · %{percent}"),
        TITLE_PT,
        FW_SEMIBOLD.0,
        TITLE_COLOR,
        &mut title,
    );
    let mut count = row(client, scale(42), scale(34));
    draw_text(
        hdc,
        &format!("{} / {}", group_thousands(done), group_thousands(total)),
        COUNT_PT,
        FW_BOLD.0,
        NUMBER_COLOR,
        &mut count,
    );

    let (left, right) = (scale(BAR_MARGIN_X), client.right - scale(BAR_MARGIN_X));
    let (top, height) = (scale(84), scale(BAR_HEIGHT));
    rounded_bar(hdc, left, right, top, height, BAR_TRACK);
    if done > 0 && total > 0 {
        let width = ((right - left) as f64 * done.min(total) as f64 / total as f64) as i32;
        // Duraklatılmışken dolgu gri: kart "beklemede" olduğunu renkle de söyler.
        let fill = if paused { HINT_COLOR } else { accent() };
        rounded_bar(hdc, left, left + width.max(height), top, height, fill);
    }

    let mut hint = row(client, scale(98), scale(20));
    draw_text(
        hdc,
        &hint_text(remaining.as_secs_f64().ceil() as u64),
        HINT_PT,
        FW_SEMIBOLD.0,
        HINT_COLOR,
        &mut hint,
    );
    let mut keys = row(client, scale(118), scale(20));
    draw_text(
        hdc,
        &keys_text(paused),
        HINT_PT,
        FW_SEMIBOLD.0,
        if paused { accent() } else { HINT_COLOR },
        &mut keys,
    );
}

unsafe fn rounded_bar(hdc: HDC, left: i32, right: i32, top: i32, height: i32, color: COLORREF) {
    let brush = CreateSolidBrush(color);
    let pen = CreatePen(PS_SOLID, 1, color);
    let old_brush = SelectObject(hdc, brush.into());
    let old_pen = SelectObject(hdc, pen.into());
    let _ = RoundRect(hdc, left, top, right, top + height, height, height);
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(HGDIOBJ::from(brush));
    let _ = DeleteObject(HGDIOBJ::from(pen));
}

/// 22359 → "22.359" (Türkçe binlik ayırıcı).
fn group_thousands(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// "Tahmini kalan: ~45 sn" (geçerli dilde).
fn hint_text(secs: u64) -> String {
    format!("{}: {}", t(K::EstRemaining), remaining(secs))
}

/// Kısayol ipucu: yazarken "F9 duraklat · F10 durdur", duraklatılmışken "F9 devam · …".
fn keys_text(paused: bool) -> String {
    use crate::shortcuts::{label, HotkeyAction};
    crate::i18n::keys_hint(
        paused,
        &label(HotkeyAction::Pause),
        &label(HotkeyAction::Stop),
    )
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_PAINT {
        paint(hwnd);
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_thousands_with_dots() {
        assert_eq!(group_thousands(0), "0");
        assert_eq!(group_thousands(84), "84");
        assert_eq!(group_thousands(999), "999");
        assert_eq!(group_thousands(1000), "1.000");
        assert_eq!(group_thousands(22359), "22.359");
        assert_eq!(group_thousands(1234567), "1.234.567");
    }

    #[test]
    fn formats_remaining_time() {
        use crate::i18n::{set_lang, Lang};
        let _g = crate::i18n::tests::LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        set_lang(Lang::Tr);
        assert_eq!(hint_text(45), "Tahmini kalan: ~45 sn");
        assert_eq!(hint_text(556), "Tahmini kalan: ~9 dk 16 sn");
        assert_eq!(keys_text(false), "F9 duraklat · F10 durdur");
        assert_eq!(keys_text(true), "F9 devam · F10 durdur");
        set_lang(Lang::En);
        assert_eq!(hint_text(45), "Est. remaining: ~45 s");
        set_lang(Lang::Tr);
    }

    #[test]
    fn accent_defaults_and_updates() {
        assert_eq!(accent(), rgb(0xd0, 0x4c, 0x36));
        set_accent_color([1, 2, 3]);
        assert_eq!(accent(), rgb(1, 2, 3));
        set_accent_color([0xd0, 0x4c, 0x36]);
    }
}
