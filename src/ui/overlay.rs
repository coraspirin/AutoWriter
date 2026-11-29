//! Geri sayım kartı: odak almayan, fareyi geçiren, en üstte duran ham Win32
//! penceresi. UI iş parçacığında yaşar; çizim `WM_PAINT` içinde GDI ile.

use std::sync::Once;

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
    GetWindowLongPtrW, RegisterClassExW, SetLayeredWindowAttributes, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, GWLP_USERDATA, HWND_TOPMOST, LWA_ALPHA, LWA_COLORKEY, SM_CXSCREEN,
    SM_CYSCREEN, SWP_NOACTIVATE, SW_HIDE, SW_SHOWNOACTIVATE, WM_PAINT, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const CLASS_NAME: PCWSTR = w!("AutoWriterCountdownOverlay");
const TITLE: &str = "Yazma başlayacak";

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

/// Köşelerin saydam görünmesi için renk anahtarı (kartta kullanılmaz).
const KEY_COLOR: COLORREF = rgb(255, 0, 255);
const CARD_FILL: COLORREF = rgb(15, 23, 42);
/// rgba(148, 163, 184, 80) kart rengiyle karıştırılmış hali.
const CARD_BORDER: COLORREF = rgb(56, 65, 84);
const TITLE_COLOR: COLORREF = rgb(0xe2, 0xe8, 0xf0);
const NUMBER_COLOR: COLORREF = rgb(255, 255, 255);
/// rgba(.., 230) karşılığı pencere saydamlığı.
const CARD_ALPHA: u8 = 230;

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF(r as u32 | (g as u32) << 8 | (b as u32) << 16)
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

    /// Sayıyı gösterir; odak çalmaz.
    pub fn show(&self, n: u32) {
        if self.hwnd.is_invalid() {
            return;
        }
        // SAFETY: pencere bu nesneye ait ve canlı.
        unsafe {
            SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, n as isize);
            let scale = |v: i32| v * dpi(None) / 96;
            let (w, h) = (scale(CARD_WIDTH), scale(CARD_HEIGHT));
            // Python `_move_to_corner`: imlecin bulunduğu ekranın çalışma
            // alanının (görev çubuğu hariç) sağ alt köşesi. Her gösterimde
            // yeniden hesaplanır; imleç çalıştırmalar arasında taşınmış olabilir.
            let work = work_area_under_cursor();
            let margin = scale(CORNER_MARGIN);
            let x = work.right - w - margin;
            let y = work.bottom - h - margin;
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE);
            let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(Some(self.hwnd), None, true);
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
    let top = scale(PADDING_Y);
    let title_bottom = top + scale(TITLE_HEIGHT);
    let mut title_rect = RECT {
        left: 0,
        top,
        right: client.right,
        bottom: title_bottom,
    };
    draw_text(
        hdc,
        TITLE,
        TITLE_PT,
        FW_SEMIBOLD.0,
        TITLE_COLOR,
        &mut title_rect,
    );

    let n = GetWindowLongPtrW(hwnd, GWLP_USERDATA);
    let mut number_rect = RECT {
        left: 0,
        top: title_bottom,
        right: client.right,
        bottom: client.bottom - scale(PADDING_Y),
    };
    draw_text(
        hdc,
        &n.to_string(),
        NUMBER_PT,
        FW_BOLD.0,
        NUMBER_COLOR,
        &mut number_rect,
    );

    let _ = EndPaint(hwnd, &ps);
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
