use crate::config::{HOTKEY_ID_STOP, VK_F10};
use std::sync::mpsc;
use std::thread::JoinHandle;
use windows::core::w;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetMessageW, PostThreadMessageW, HWND_MESSAGE, MSG,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_HOTKEY, WM_QUIT,
};

/// Düşünce kısayolu kaldırır ve iş parçacığını sonlandırır.
pub struct HotkeyHandle {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
}

/// Yazma sırasında eklenen F10 + değiştirici varyantları. Yazma motoru Shift /
/// AltGr (Ctrl+Alt) basılıyken F10 gelirse Windows bunu düz F10 saymaz; bu
/// varyantlar o anı da yakalar. Yalnızca yazma süresince kayıtlıdır ki diğer
/// uygulamaların Shift+F10 gibi kısayolları boşta etkilenmesin.
const ARMED_MODIFIERS: [HOT_KEY_MODIFIERS; 7] = [
    MOD_SHIFT,
    MOD_CONTROL,
    MOD_ALT,
    HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0),
    HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_ALT.0 | MOD_SHIFT.0),
    HOT_KEY_MODIFIERS(MOD_CONTROL.0 | MOD_SHIFT.0),
    HOT_KEY_MODIFIERS(MOD_ALT.0 | MOD_SHIFT.0),
];
const MSG_ARM: u32 = WM_APP + 1;
const MSG_DISARM: u32 = WM_APP + 2;

impl HotkeyHandle {
    /// Yazma başlarken çağrılır: değiştiricili F10 varyantlarını da kaydeder.
    pub fn arm(&self) {
        self.post(MSG_ARM);
    }

    /// Yazma bitince çağrılır: varyantları kaldırır (düz F10 kalır).
    pub fn disarm(&self) {
        self.post(MSG_DISARM);
    }

    fn post(&self, msg: u32) {
        // SAFETY: iş parçacığının ileti kuyruğu var; başarısızlık zararsız.
        unsafe {
            let _ = PostThreadMessageW(self.thread_id, msg, WPARAM(0), LPARAM(0));
        }
    }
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

        let armed_ids = || (1..=ARMED_MODIFIERS.len() as i32).map(|i| HOTKEY_ID_STOP + i);
        let disarm = || {
            for id in armed_ids() {
                let _ = UnregisterHotKey(Some(hwnd), id);
            }
        };
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            match msg.message {
                WM_HOTKEY => {
                    let id = msg.wParam.0 as i32;
                    if id == HOTKEY_ID_STOP || armed_ids().any(|a| a == id) {
                        on_press();
                    }
                }
                MSG_ARM => {
                    // Başka uygulamanın tuttuğu varyant atlanır; düz F10 yine çalışır.
                    for (id, mods) in armed_ids().zip(ARMED_MODIFIERS) {
                        let _ = RegisterHotKey(Some(hwnd), id, mods | MOD_NOREPEAT, VK_F10);
                    }
                }
                MSG_DISARM => disarm(),
                _ => {}
            }
        }
        disarm();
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

    #[test]
    fn arm_disarm_then_drop_joins_quickly() {
        let start = Instant::now();
        if let Ok(handle) = spawn_stop_hotkey(|| {}) {
            handle.arm();
            handle.disarm();
            handle.arm();
            drop(handle); // kayıtlı varyantlar döngü sonunda kaldırılır
        }
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
