use crate::config::{HOTKEY_ID_STOP, VK_F10};
use std::sync::mpsc;
use std::thread::JoinHandle;
use windows::core::w;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetMessageW, PostThreadMessageW, HWND_MESSAGE, MSG,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_HOTKEY, WM_QUIT,
};

/// Düşünce kısayolu kaldırır ve iş parçacığını sonlandırır.
#[allow(dead_code)] // Task 8 bağlayacak
pub struct HotkeyHandle {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

impl Drop for HotkeyHandle {
    fn drop(&mut self) {
        // SAFETY: iş parçacığı kimliği geçerli; ileti kuyruğu pencere ile
        // oluşturulmuştu.
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Uygulama odakta olmasa da çalışan F10 (durdur) kısayolu. `on_press`
/// kısayol iş parçacığında çağrılır. Kayıt başarısızsa (başka uygulama
/// kapmış olabilir) `Err(())` döner.
#[allow(dead_code)] // Task 8 bağlayacak
#[allow(clippy::result_unit_err)]
pub fn spawn_stop_hotkey(on_press: impl Fn() + Send + 'static) -> Result<HotkeyHandle, ()> {
    let (tx, rx) = mpsc::channel::<Option<u32>>();
    let thread = std::thread::spawn(move || run(tx, on_press));
    match rx.recv() {
        Ok(Some(thread_id)) => Ok(HotkeyHandle {
            thread_id,
            thread: Some(thread),
        }),
        _ => {
            let _ = thread.join();
            Err(())
        }
    }
}

fn run(ready: mpsc::Sender<Option<u32>>, on_press: impl Fn()) {
    // SAFETY: tüm çağrılar bu iş parçacığında; pencere ve kısayol döngü
    // sonunda serbest bırakılır.
    unsafe {
        let hinstance = GetModuleHandleW(None).ok().map(|m| m.into());
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("AutoWriterHotkey"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            hinstance,
            None,
        );
        let Ok(hwnd) = hwnd else {
            let _ = ready.send(None);
            return;
        };
        if RegisterHotKey(Some(hwnd), HOTKEY_ID_STOP, HOT_KEY_MODIFIERS(0), VK_F10).is_err() {
            let _ = DestroyWindow(hwnd);
            let _ = ready.send(None);
            return;
        }
        let _ = ready.send(Some(GetCurrentThreadId()));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            if msg.message == WM_HOTKEY && msg.wParam.0 as i32 == HOTKEY_ID_STOP {
                on_press();
            }
        }
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_ID_STOP);
        let _ = DestroyWindow(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn spawn_and_drop_joins_quickly() {
        let start = Instant::now();
        // Err: F10 başka bir uygulamada kayıtlı olabilir; bu da geçerli sonuç.
        if let Ok(handle) = spawn_stop_hotkey(|| {}) {
            drop(handle);
        }
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
