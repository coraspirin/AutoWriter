//! Sistem tepsisi simgesi: kendi iş parçacığında gizli pencere + Shell_NotifyIcon.
//! Sol tık pencereyi gösterir; sağ tık menü açar. `notify` bildirim balonu gösterir.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Once};
use std::thread::JoinHandle;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NIN_BALLOONHIDE, NIN_BALLOONTIMEOUT, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, PostMessageW,
    PostThreadMessageW, RegisterClassExW, RegisterWindowMessageW, SetForegroundWindow,
    TrackPopupMenu, HICON, ICONINFO, MF_SEPARATOR, MF_STRING, MSG, TPM_BOTTOMALIGN, TPM_RETURNCMD,
    TPM_RIGHTBUTTON, WINDOW_EX_STYLE, WM_APP, WM_CONTEXTMENU, WM_LBUTTONDBLCLK, WM_LBUTTONUP,
    WM_NULL, WM_QUIT, WM_RBUTTONUP, WNDCLASSEXW, WS_POPUP,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayEvent {
    Show,
    Clipboard,
    Quit,
    /// Bildirim balonuna tıklandı.
    NotificationClicked,
    /// Bildirim balonu kapandı ya da zaman aşımına uğradı.
    NotificationClosed,
}

/// Menü ve ipucu metinleri (geçerli dilde).
#[derive(Debug, Clone)]
pub struct TrayTexts {
    pub tooltip: String,
    pub show: String,
    pub clipboard: String,
    pub quit: String,
}

/// RGBA simge (genişlik × yükseklik × 4 bayt).
pub struct TrayIcon {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

/// Düşünce simge kaldırılır ve iş parçacığı biter.
pub struct Tray {
    thread_id: u32,
    hwnd: isize,
    thread: Option<JoinHandle<()>>,
}

impl Tray {
    /// Windows bildirimi (sesli) gösterir; tıklanınca `NotificationClicked`.
    pub fn notify(&self, title: &str, body: &str) {
        let data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: HWND(self.hwnd as *mut _),
            uID: ICON_ID,
            uFlags: NIF_INFO,
            szInfo: wide_fixed(body),
            szInfoTitle: wide_fixed(title),
            dwInfoFlags: NIIF_INFO,
            ..Default::default()
        };
        // SAFETY: pencere, `Tray` yaşadıkça tepsi iş parçacığında var olur.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &data);
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        // SAFETY: iş parçacığının ileti kuyruğu var; başarısızlık zararsız.
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

const CLASS_NAME: PCWSTR = w!("AutoWriterTray");
const CALLBACK: u32 = WM_APP + 10;
const ICON_ID: u32 = 1;
const CMD_SHOW: u32 = 1;
const CMD_CLIPBOARD: u32 = 2;
const CMD_QUIT: u32 = 3;
/// Gezgin yeniden başlayınca yayınlanan ileti; simge yeniden eklenir.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

struct Local {
    on_event: Box<dyn Fn(TrayEvent)>,
    texts: TrayTexts,
    data: NOTIFYICONDATAW,
}

thread_local! {
    static LOCAL: RefCell<Option<Local>> = const { RefCell::new(None) };
}

/// Simgeyi ekler. Başarısızsa `None` (ör. Gezgin çalışmıyor).
pub fn spawn(
    icon: TrayIcon,
    texts: TrayTexts,
    on_event: impl Fn(TrayEvent) + Send + 'static,
) -> Option<Tray> {
    let (tx, rx) = mpsc::channel::<Option<(u32, isize)>>();
    let thread = std::thread::spawn(move || run(tx, icon, texts, on_event));
    match rx.recv() {
        Ok(Some((thread_id, hwnd))) => Some(Tray {
            thread_id,
            hwnd,
            thread: Some(thread),
        }),
        _ => {
            let _ = thread.join();
            None
        }
    }
}

fn wide_fixed<const N: usize>(s: &str) -> [u16; N] {
    let mut out = [0u16; N];
    for (slot, u) in out.iter_mut().zip(s.encode_utf16().take(N - 1)) {
        *slot = u;
    }
    out
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// RGBA'dan alfa kanallı HICON.
unsafe fn create_icon(icon: &TrayIcon) -> Option<HICON> {
    let (w, h) = (icon.width as i32, icon.height as i32);
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // yukarıdan aşağı
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
    let color = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
    if bits.is_null() {
        let _ = DeleteObject(color.into());
        return None;
    }
    let dst = std::slice::from_raw_parts_mut(bits as *mut u8, icon.rgba.len());
    for (d, s) in dst
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(icon.rgba.as_chunks::<4>().0)
    {
        *d = [s[2], s[1], s[0], s[3]]; // RGBA -> BGRA
    }
    let mask_bits = vec![0u8; ((w + 15) / 16 * 2 * h) as usize];
    let mask = CreateBitmap(w, h, 1, 1, Some(mask_bits.as_ptr() as *const _));
    let info = ICONINFO {
        fIcon: true.into(),
        xHotspot: 0,
        yHotspot: 0,
        hbmMask: mask,
        hbmColor: color,
    };
    let result = CreateIconIndirect(&info).ok();
    let _ = DeleteObject(color.into());
    let _ = DeleteObject(mask.into());
    result
}

fn emit(e: TrayEvent) {
    LOCAL.with(|l| {
        if let Some(l) = l.borrow().as_ref() {
            (l.on_event)(e);
        }
    });
}

unsafe fn show_menu(hwnd: HWND) {
    let Some(texts) = LOCAL.with(|l| l.borrow().as_ref().map(|l| l.texts.clone())) else {
        return;
    };
    let Ok(menu) = CreatePopupMenu() else {
        return;
    };
    let (show, clip, quit) = (wide(&texts.show), wide(&texts.clipboard), wide(&texts.quit));
    let _ = AppendMenuW(menu, MF_STRING, CMD_SHOW as usize, PCWSTR(show.as_ptr()));
    let _ = AppendMenuW(
        menu,
        MF_STRING,
        CMD_CLIPBOARD as usize,
        PCWSTR(clip.as_ptr()),
    );
    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    let _ = AppendMenuW(menu, MF_STRING, CMD_QUIT as usize, PCWSTR(quit.as_ptr()));
    let mut pt = POINT::default();
    let _ = GetCursorPos(&mut pt);
    // Menü dışına tıklanınca kapanması için pencere öne alınmalı (Win32 kuralı).
    let _ = SetForegroundWindow(hwnd);
    let cmd = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
        pt.x,
        pt.y,
        Some(0),
        hwnd,
        None,
    )
    .0 as u32;
    let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
    let _ = DestroyMenu(menu);
    match cmd {
        CMD_SHOW => emit(TrayEvent::Show),
        CMD_CLIPBOARD => emit(TrayEvent::Clipboard),
        CMD_QUIT => emit(TrayEvent::Quit),
        _ => {}
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == CALLBACK {
        match lparam.0 as u32 & 0xFFFF {
            WM_LBUTTONUP | WM_LBUTTONDBLCLK => emit(TrayEvent::Show),
            WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
            NIN_BALLOONUSERCLICK => emit(TrayEvent::NotificationClicked),
            NIN_BALLOONTIMEOUT | NIN_BALLOONHIDE => emit(TrayEvent::NotificationClosed),
            _ => {}
        }
        return LRESULT(0);
    }
    let taskbar = TASKBAR_CREATED.load(Ordering::Relaxed);
    if taskbar != 0 && msg == taskbar {
        LOCAL.with(|l| {
            if let Some(l) = l.borrow().as_ref() {
                let _ = Shell_NotifyIconW(NIM_ADD, &l.data);
            }
        });
        return LRESULT(0);
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

fn run(
    ready: mpsc::Sender<Option<(u32, isize)>>,
    icon: TrayIcon,
    texts: TrayTexts,
    on_event: impl Fn(TrayEvent) + 'static,
) {
    static REGISTER: Once = Once::new();
    // SAFETY: pencere, simge ve tepsi kaydı bu iş parçacığında oluşturulur ve
    // döngü sonunda serbest bırakılır.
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
            TASKBAR_CREATED.store(
                RegisterWindowMessageW(w!("TaskbarCreated")),
                Ordering::Relaxed,
            );
        });
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            CLASS_NAME,
            w!("AutoWriterTray"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(hinstance.into()),
            None,
        ) else {
            let _ = ready.send(None);
            return;
        };
        let hicon = create_icon(&icon);
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: ICON_ID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: CALLBACK,
            szTip: wide_fixed(&texts.tooltip),
            ..Default::default()
        };
        if let Some(h) = hicon {
            data.hIcon = h;
        }
        if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
            if let Some(h) = hicon {
                let _ = DestroyIcon(h);
            }
            let _ = DestroyWindow(hwnd);
            let _ = ready.send(None);
            return;
        }
        LOCAL.with(|l| {
            *l.borrow_mut() = Some(Local {
                on_event: Box::new(on_event),
                texts,
                data,
            })
        });
        let _ = ready.send(Some((GetCurrentThreadId(), hwnd.0 as isize)));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }

        if let Some(l) = LOCAL.with(|l| l.borrow_mut().take()) {
            let _ = Shell_NotifyIconW(NIM_DELETE, &l.data);
        }
        if let Some(h) = hicon {
            let _ = DestroyIcon(h);
        }
        let _ = DestroyWindow(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_wide_strings_are_truncated_and_terminated() {
        let a: [u16; 4] = wide_fixed("abcdef");
        assert_eq!(a, [97, 98, 99, 0]);
        let b: [u16; 4] = wide_fixed("a");
        assert_eq!(b, [97, 0, 0, 0]);
    }
}
