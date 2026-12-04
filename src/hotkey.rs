//! Uygulama odakta olmasa da çalışan genel kısayollar (durdur, duraklat/devam,
//! panodan yaz). Yazma sürerken ayrıca gerçek (enjekte edilmemiş) klavye/fare
//! girdisini low-level hook'larla izler.

use crate::shortcuts::{HotkeyAction, Shortcut, Shortcuts};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, CreateWindowExW, DestroyWindow, GetMessageW, PostThreadMessageW,
    SetWindowsHookExW, UnhookWindowsHookEx, HC_ACTION, HHOOK, HWND_MESSAGE, KBDLLHOOKSTRUCT,
    LLKHF_INJECTED, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN,
    WM_QUIT, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_XBUTTONDOWN,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyEvent {
    Stop,
    TogglePause,
    /// Panodaki metni yaz.
    Clipboard,
    /// Yazma sürerken kullanıcı gerçek bir tuşa bastı ya da tıkladı.
    UserInput,
}

impl HotkeyEvent {
    fn for_action(a: HotkeyAction) -> Self {
        match a {
            HotkeyAction::Stop => HotkeyEvent::Stop,
            HotkeyAction::Pause => HotkeyEvent::TogglePause,
            HotkeyAction::Clipboard => HotkeyEvent::Clipboard,
        }
    }
}

/// Her eylemin kaydı başarılı mı (`HotkeyAction::index` sırasıyla). Başka
/// uygulama kapmışsa false.
pub type Registered = [bool; 3];

/// Kısayol iş parçacığına bekleyen yeni yapılandırma ve yanıt kanalı.
type Pending = Arc<Mutex<Option<(Shortcuts, mpsc::Sender<Registered>)>>>;

/// Düşünce kısayolları kaldırır ve iş parçacığını sonlandırır.
pub struct HotkeyHandle {
    thread_id: u32,
    thread: Option<JoinHandle<()>>,
    pending: Pending,
    pub registered: Registered,
}

/// Yazma sırasında eklenen değiştirici varyantları. Yazma motoru Shift / AltGr
/// (Ctrl+Alt) basılıyken kısayol gelirse Windows bunu tam eşleşme saymaz; bu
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
/// Eylem `i`'nin temel kimliği `ID_BASE + i * ID_SPAN`; varyantlar ardından gelir.
const ID_BASE: i32 = 100;
const ID_SPAN: i32 = 10;
const MSG_ARM: u32 = WM_APP + 1;
const MSG_DISARM: u32 = WM_APP + 2;
const MSG_APPLY: u32 = WM_APP + 3;
const MSG_SUSPEND: u32 = WM_APP + 4;
const MSG_RESUME: u32 = WM_APP + 5;
const APPLY_TIMEOUT: Duration = Duration::from_secs(1);

impl HotkeyHandle {
    /// Yazma başlarken: varyantları kaydeder ve gerçek girdi izlemeyi başlatır.
    pub fn arm(&self) {
        self.post(MSG_ARM);
    }

    /// Yazma bitince/duraklayınca: varyantları ve izlemeyi kaldırır.
    pub fn disarm(&self) {
        self.post(MSG_DISARM);
    }

    /// Kısayollar ayarlarda yakalanırken: tuşlar pencereye ulaşsın diye tüm
    /// kayıtlar geçici olarak kaldırılır.
    pub fn suspend(&self) {
        self.post(MSG_SUSPEND);
    }

    pub fn resume(&self) {
        self.post(MSG_RESUME);
    }

    /// Yeni kısayolları kaydeder; sonucu bekler.
    pub fn apply(&mut self, shortcuts: Shortcuts) -> Registered {
        let (tx, rx) = mpsc::channel();
        *self.pending.lock().unwrap_or_else(|e| e.into_inner()) = Some((shortcuts, tx));
        self.post(MSG_APPLY);
        if let Ok(r) = rx.recv_timeout(APPLY_TIMEOUT) {
            self.registered = r;
        }
        self.registered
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

/// Kısayolları kaydeder. `on_event` kısayol iş parçacığında çağrılır; hızlı
/// dönmelidir (low-level hook'lar tüm sistem girdisini bekletir). Yalnızca
/// iş parçacığı penceresi oluşturulamazsa `Err(())`.
#[allow(clippy::result_unit_err)]
pub fn spawn_hotkeys(
    shortcuts: Shortcuts,
    on_event: impl Fn(HotkeyEvent) + Send + 'static,
) -> Result<HotkeyHandle, ()> {
    let (tx, rx) = mpsc::channel::<Option<(u32, Registered)>>();
    let pending: Pending = Arc::new(Mutex::new(None));
    let thread_pending = Arc::clone(&pending);
    let thread = std::thread::spawn(move || run(tx, shortcuts, thread_pending, on_event));
    match rx.recv() {
        Ok(Some((thread_id, registered))) => Ok(HotkeyHandle {
            thread_id,
            thread: Some(thread),
            pending,
            registered,
        }),
        _ => {
            let _ = thread.join();
            Err(())
        }
    }
}

type EventFn = Rc<dyn Fn(HotkeyEvent)>;

thread_local! {
    /// Hook geri çağrıları kuran iş parçacığında çalışır; olay işleyicisi burada.
    static ON_EVENT: RefCell<Option<EventFn>> = const { RefCell::new(None) };
    /// Hook'un yok sayacağı kısayol tuşları.
    static HOTKEY_VKS: RefCell<[u32; 3]> = const { RefCell::new([0; 3]) };
}

fn notify_user_input() {
    ON_EVENT.with(|cb| {
        if let Some(cb) = cb.borrow().as_ref() {
            cb(HotkeyEvent::UserInput);
        }
    });
}

/// Gerçek tuş basışı mı? Enjekte edilenler (bizim yazdıklarımız) ve kısayol
/// tuşlarının kendisi sayılmaz.
fn is_user_key(msg: u32, vk: u32, injected: bool, hotkey_vks: &[u32]) -> bool {
    (msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN) && !injected && !hotkey_vks.contains(&vk)
}

/// Gerçek fare tıklaması mı? Hareket ve tekerlek imleci kaydırmaz, sayılmaz.
fn is_user_click(msg: u32, injected: bool) -> bool {
    !injected
        && matches!(
            msg,
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN
        )
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: HC_ACTION'da lparam bir KBDLLHOOKSTRUCT gösterir.
        let k = &*(lparam.0 as *const KBDLLHOOKSTRUCT);
        let injected = k.flags.contains(LLKHF_INJECTED);
        let user =
            HOTKEY_VKS.with(|v| is_user_key(wparam.0 as u32, k.vkCode, injected, &*v.borrow()));
        if user {
            notify_user_input();
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        // SAFETY: HC_ACTION'da lparam bir MSLLHOOKSTRUCT gösterir.
        let m = &*(lparam.0 as *const MSLLHOOKSTRUCT);
        if is_user_click(wparam.0 as u32, m.flags & LLMHF_INJECTED != 0) {
            notify_user_input();
        }
    }
    CallNextHookEx(None, code, wparam, lparam)
}

fn base_id(a: HotkeyAction) -> i32 {
    ID_BASE + a.index() as i32 * ID_SPAN
}

/// Kısayolun yazma sırasında eklenen varyant değiştiricileri (tekrarsız,
/// kısayolun kendisi hariç).
fn armed_variants(s: Shortcut) -> Vec<u32> {
    let base = s.mods();
    let mut out: Vec<u32> = Vec::new();
    for m in ARMED_MODIFIERS {
        let v = base | m.0;
        if v != base && !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// Kısayol kimliğinin olayı (temel ya da varyant).
fn event_for_id(id: i32) -> Option<HotkeyEvent> {
    HotkeyAction::ALL
        .into_iter()
        .find(|&a| (base_id(a)..base_id(a) + ID_SPAN).contains(&id))
        .map(HotkeyEvent::for_action)
}

/// Kısayol iş parçacığının durumu.
struct State {
    hwnd: HWND,
    shortcuts: Shortcuts,
    hooks: Vec<HHOOK>,
    armed: bool,
    suspended: bool,
}

impl State {
    /// SAFETY (tüm yöntemler): kısayol iş parçacığında, `hwnd` canlıyken.
    unsafe fn register_base(&self) -> Registered {
        let mut ok = [false; 3];
        for a in HotkeyAction::ALL {
            let s = self.shortcuts.get(a);
            let mods = HOT_KEY_MODIFIERS(s.mods()) | MOD_NOREPEAT;
            ok[a.index()] = RegisterHotKey(Some(self.hwnd), base_id(a), mods, s.vk).is_ok();
        }
        HOTKEY_VKS.with(|v| *v.borrow_mut() = self.shortcuts.0.map(|s| s.vk));
        ok
    }

    unsafe fn unregister_base(&self) {
        for a in HotkeyAction::ALL {
            let _ = UnregisterHotKey(Some(self.hwnd), base_id(a));
        }
    }

    unsafe fn arm(&mut self) {
        if self.armed {
            return;
        }
        self.armed = true;
        // Başka uygulamanın tuttuğu varyant atlanır; temel kısayol yine çalışır.
        // Panodan yaz yazma sırasında anlamsız; varyantı eklenmez.
        for a in [HotkeyAction::Stop, HotkeyAction::Pause] {
            let s = self.shortcuts.get(a);
            for (i, mods) in armed_variants(s).into_iter().enumerate() {
                let mods = HOT_KEY_MODIFIERS(mods) | MOD_NOREPEAT;
                let _ = RegisterHotKey(Some(self.hwnd), base_id(a) + 1 + i as i32, mods, s.vk);
            }
        }
        let module = GetModuleHandleW(None).ok().map(Into::into);
        self.hooks = [
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), module, 0),
            SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), module, 0),
        ]
        .into_iter()
        .flatten()
        .collect();
    }

    unsafe fn disarm(&mut self) {
        if !self.armed {
            return;
        }
        self.armed = false;
        for h in self.hooks.drain(..) {
            let _ = UnhookWindowsHookEx(h);
        }
        for a in HotkeyAction::ALL {
            for i in 1..ID_SPAN {
                let _ = UnregisterHotKey(Some(self.hwnd), base_id(a) + i);
            }
        }
    }

    unsafe fn apply(&mut self, shortcuts: Shortcuts) -> Registered {
        let armed = self.armed;
        self.disarm();
        self.unregister_base();
        self.shortcuts = shortcuts;
        let ok = if self.suspended {
            [true; 3]
        } else {
            self.register_base()
        };
        if armed {
            self.arm();
        }
        ok
    }
}

fn run(
    ready: mpsc::Sender<Option<(u32, Registered)>>,
    shortcuts: Shortcuts,
    pending: Pending,
    on_event: impl Fn(HotkeyEvent) + 'static,
) {
    let on_event: EventFn = Rc::new(on_event);
    ON_EVENT.with(|cb| *cb.borrow_mut() = Some(Rc::clone(&on_event)));
    // SAFETY: tüm çağrılar bu iş parçacığında; pencere, kısayollar ve hook'lar
    // döngü sonunda serbest bırakılır.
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
        let mut state = State {
            hwnd,
            shortcuts,
            hooks: Vec::new(),
            armed: false,
            suspended: false,
        };
        let registered = state.register_base();
        let _ = ready.send(Some((GetCurrentThreadId(), registered)));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            match msg.message {
                WM_HOTKEY => {
                    if let Some(e) = event_for_id(msg.wParam.0 as i32) {
                        on_event(e);
                    }
                }
                MSG_ARM => state.arm(),
                MSG_DISARM => state.disarm(),
                MSG_APPLY => {
                    let job = pending.lock().unwrap_or_else(|e| e.into_inner()).take();
                    if let Some((shortcuts, reply)) = job {
                        let _ = reply.send(state.apply(shortcuts));
                    }
                }
                MSG_SUSPEND if !state.suspended => {
                    state.suspended = true;
                    state.disarm();
                    state.unregister_base();
                }
                MSG_RESUME if state.suspended => {
                    state.suspended = false;
                    state.register_base();
                }
                _ => {}
            }
        }
        state.disarm();
        state.unregister_base();
        let _ = DestroyWindow(hwnd);
    }
    ON_EVENT.with(|cb| cb.borrow_mut().take());
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn spawn_and_drop_joins_quickly() {
        let start = Instant::now();
        if let Ok(handle) = spawn_hotkeys(Shortcuts::default(), |_| {}) {
            drop(handle);
        }
        assert!(start.elapsed() < Duration::from_secs(1));
    }

    #[test]
    fn arm_apply_suspend_then_drop_joins_quickly() {
        let start = Instant::now();
        if let Ok(mut handle) = spawn_hotkeys(Shortcuts::default(), |_| {}) {
            handle.arm();
            handle.disarm();
            handle.arm();
            handle.apply(Shortcuts::default());
            handle.suspend();
            handle.resume();
            drop(handle); // kayıtlı varyantlar döngü sonunda kaldırılır
        }
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn ids_map_to_events() {
        let stop = base_id(HotkeyAction::Stop);
        let pause = base_id(HotkeyAction::Pause);
        let clip = base_id(HotkeyAction::Clipboard);
        assert_eq!(event_for_id(stop), Some(HotkeyEvent::Stop));
        assert_eq!(event_for_id(stop + 7), Some(HotkeyEvent::Stop));
        assert_eq!(event_for_id(pause), Some(HotkeyEvent::TogglePause));
        assert_eq!(event_for_id(pause + 3), Some(HotkeyEvent::TogglePause));
        assert_eq!(event_for_id(clip), Some(HotkeyEvent::Clipboard));
        assert_eq!(event_for_id(clip + ID_SPAN), None);
        assert_eq!(event_for_id(0), None);
    }

    #[test]
    fn variants_exclude_base_and_duplicates() {
        assert_eq!(armed_variants(Shortcut::key(0x79)).len(), 7);
        let ctrl_shift = Shortcut {
            ctrl: true,
            shift: true,
            ..Shortcut::key(0x77)
        };
        // Ctrl+Shift üzerine yalnızca Alt eklemek yeni bir birleşim verir.
        assert_eq!(armed_variants(ctrl_shift), vec![0x7]);
        assert!((armed_variants(Shortcut::key(0x79)).len() as i32) < ID_SPAN);
    }

    #[test]
    fn only_real_non_hotkey_presses_count() {
        const VK_A: u32 = 0x41;
        let hk = [0x79, 0x78, 0x77];
        assert!(is_user_key(WM_KEYDOWN, VK_A, false, &hk));
        assert!(is_user_key(WM_SYSKEYDOWN, VK_A, false, &hk));
        assert!(!is_user_key(WM_KEYDOWN, VK_A, true, &hk));
        assert!(!is_user_key(WM_KEYDOWN, 0x78, false, &hk));
        assert!(!is_user_key(WM_KEYDOWN, 0x79, false, &hk));
        assert!(!is_user_key(WM_KEYDOWN + 1, VK_A, false, &hk)); // WM_KEYUP
        assert!(is_user_click(WM_LBUTTONDOWN, false));
        assert!(!is_user_click(WM_LBUTTONDOWN, true));
        assert!(!is_user_click(0x0200, false)); // WM_MOUSEMOVE
    }
}
