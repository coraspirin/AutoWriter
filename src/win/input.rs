use std::fmt;
use std::time::Duration;

use windows::Win32::Foundation::SetLastError;
use windows::Win32::Foundation::WIN32_ERROR;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyExW, SendInput, VkKeyScanExW, HKL, INPUT, INPUT_0,
    INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC_EX, VIRTUAL_KEY, VK_CONTROL, VK_LSHIFT,
    VK_LWIN, VK_MENU, VK_RMENU, VK_RWIN, VK_SHIFT,
};

use super::layout::{VKKS_ALT, VKKS_CTRL, VKKS_SHIFT};
use super::timing::precise_sleep;

// Donanım scan-code'ları (set 1). Enter/Tab/Home/Delete browser RDP uyumu için gerçek
// scan-code olarak gönderilir. Home/Delete "extended" tuşlardır.
#[allow(dead_code)] // Task 4 kullanacak
pub const SC_TAB: u16 = 0x0F;
#[allow(dead_code)]
pub const SC_RETURN: u16 = 0x1C;
pub const SC_LSHIFT: u16 = 0x2A;
#[allow(dead_code)]
pub const SC_HOME: u16 = 0x47;
#[allow(dead_code)]
pub const SC_DELETE: u16 = 0x53;
/// Sağ Alt (AltGr) scan-code'u; extended tuş olarak gönderilir.
pub const SC_RMENU: u16 = 0x38;
#[allow(dead_code)]
pub const SC_SPACE: u16 = 0x39;

const SEND_INPUT_RETRIES: usize = 3;
const SEND_INPUT_RETRY_DELAY: Duration = Duration::from_millis(10);

/// Bir karakteri yazmak için gereken fiziksel tuş: scan-code ve modifier'lar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyStroke {
    pub scan: u16,
    pub extended: bool,
    pub shift: bool,
    pub altgr: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputError(pub String);

impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for InputError {}

/// Karakteri donanım scan-code'una çözer. Browser tabanlı (HTML5) RDP istemcileri
/// klavyeyi gerçek tuş olaylarından okur; Unicode (VK_PACKET) enjeksiyonunu göremez,
/// bu yüzden scan-code şart.
///
/// AltGr karakterleri (Türkçe Q'da @ # $ { } [ ] \ | ~): SAĞ ALT (AltGr) scan-code'u ile
/// gönderilir, Ctrl BASILMAZ. Uzak makinenin sürücüsü sağ Alt'i AltGr olarak işleyip
/// karakteri kendisi üretir; fiziksel AltGr'nin yaptığı budur. Düzende olmayan (-1),
/// scan-code'u 0 olan veya BMP dışındaki karakterlerde None -> Unicode fallback.
#[allow(dead_code)] // Task 4 kullanacak
pub fn resolve_char(ch: char, hkl: HKL) -> Option<KeyStroke> {
    let mut units = [0u16; 2];
    if ch.encode_utf16(&mut units).len() != 1 {
        return None;
    }
    // SAFETY: yalnızca değer parametreleri alan sorgu çağrıları.
    let scan_result = unsafe { VkKeyScanExW(units[0], hkl) };
    if scan_result == -1 {
        return None;
    }
    let vk = (scan_result & 0xFF) as u32;
    let mods = ((scan_result >> 8) & 0xFF) as u8;

    let scan_ex = unsafe { MapVirtualKeyExW(vk, MAPVK_VK_TO_VSC_EX, Some(hkl)) };
    if scan_ex == 0 {
        return None;
    }
    // _EX sonucu extended tuşlarda 0xE0xx / 0xE1xx döner. wScan'e yalnızca alt bayt
    // gider; ön ek KEYEVENTF_EXTENDEDKEY bayrağı ile bildirilir.
    Some(KeyStroke {
        scan: (scan_ex & 0xFF) as u16,
        extended: matches!(scan_ex >> 8, 0xE0 | 0xE1),
        shift: mods & VKKS_SHIFT != 0,
        altgr: mods & (VKKS_CTRL | VKKS_ALT) != 0,
    })
}

fn scan_input(scan: u16, extended: bool, keyup: bool) -> INPUT {
    let mut flags = KEYEVENTF_SCANCODE;
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if keyup {
        flags |= KEYEVENTF_KEYUP;
    }
    keyboard_input(VIRTUAL_KEY(0), scan, flags)
}

fn keyboard_input(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    }
}

/// Bas/bekle/bırak. Basma ya da bekleme sırasında hata olsa da bırakma olayları
/// gönderilir; aksi halde Shift/AltGr hedefte basılı kalır ve kullanıcının klavyesi
/// bozuk davranır. Basma hatası öncelikli döner.
fn press_and_release(down: &[INPUT], up: &[INPUT], hold: Duration) -> Result<(), InputError> {
    let pressed = send_input(down);
    if pressed.is_ok() {
        precise_sleep(hold);
    }
    let released = send_input(up);
    pressed.and(released)
}

/// Karakteri KEYEVENTF_UNICODE (VK_PACKET) ile gönderir. Klavye düzeninden bağımsızdır
/// ve hiçbir modifier basmadığı için kısayol tetikleyemez.
#[allow(dead_code)] // Task 4 kullanacak
pub fn send_unicode(ch: char, hold: Duration) -> Result<(), InputError> {
    let mut units = [0u16; 2];
    let units = ch.encode_utf16(&mut units);
    // Surrogate çiftleri tek SendInput çağrısında ardışık gitmek zorunda.
    let down: Vec<INPUT> = units
        .iter()
        .map(|&u| keyboard_input(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE))
        .collect();
    let up: Vec<INPUT> = units
        .iter()
        .map(|&u| keyboard_input(VIRTUAL_KEY(0), u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP))
        .collect();
    press_and_release(&down, &up, hold)
}

/// Tek bir scan-code tuşu; `shift` ise Shift basılıyken (örn. Shift+Home ile otomatik
/// girinti temizleme).
#[allow(dead_code)] // Task 4 kullanacak
pub fn send_scancode(
    scan: u16,
    extended: bool,
    shift: bool,
    hold: Duration,
) -> Result<(), InputError> {
    let mut down = Vec::new();
    let mut up = Vec::new();
    if shift {
        down.push(scan_input(SC_LSHIFT, false, false));
        up.push(scan_input(SC_LSHIFT, false, true));
    }
    down.push(scan_input(scan, extended, false));
    up.insert(0, scan_input(scan, extended, true));
    press_and_release(&down, &up, hold)
}

/// Çözülmüş tuş vuruşunu gönderir. Basma sırası AltGr, Shift, tuş; bırakma tersi.
#[allow(dead_code)] // Task 4 kullanacak
pub fn send_keystroke(k: KeyStroke, hold: Duration) -> Result<(), InputError> {
    let mut down = Vec::new();
    let mut up = Vec::new();
    if k.altgr {
        down.push(scan_input(SC_RMENU, true, false));
        up.insert(0, scan_input(SC_RMENU, true, true));
    }
    if k.shift {
        down.push(scan_input(SC_LSHIFT, false, false));
        up.insert(0, scan_input(SC_LSHIFT, false, true));
    }
    down.push(scan_input(k.scan, k.extended, false));
    up.insert(0, scan_input(k.scan, k.extended, true));
    press_and_release(&down, &up, hold)
}

fn key_down(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: yalnızca değer parametreli sorgu.
    (unsafe { GetAsyncKeyState(vk.0 as i32) } as u16) & 0x8000 != 0
}

/// Şu an basılı görünen modifier sanal tuşları (Shift, Ctrl, Alt, Win).
#[allow(dead_code)] // Task 4 kullanacak
pub fn held_modifiers() -> Vec<u16> {
    [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .filter(|&vk| key_down(vk))
        .map(|vk| vk.0)
        .collect()
}

/// Yazma başlarken kullanıcının elinde kalmış modifier tuşlarını bırakır. Basılı bir
/// Ctrl, sonraki her karakteri kısayola çevirir. Hata çağırana döner: bırakılamazsa
/// yazma durmalı, yoksa her karakter kısayola dönüşür.
#[allow(dead_code)] // Task 4 kullanacak
pub fn release_modifier_keys() -> Result<(), InputError> {
    let events: Vec<INPUT> = held_modifiers()
        .into_iter()
        .map(|vk| keyboard_input(VIRTUAL_KEY(vk), 0, KEYEVENTF_KEYUP))
        .collect();
    send_input(&events)
}

/// Yazma bittiğinde/kesildiğinde bizim enjekte ettiğimiz Shift ve AltGr hâlâ basılı
/// görünüyorsa scan-code keyup gönderir. Hata yutulur: bu bir temizlik adımıdır,
/// asıl hatayı gizlememeli.
#[allow(dead_code)] // Task 4 kullanacak
pub fn release_injected_modifiers() {
    let mut events = Vec::new();
    if key_down(VK_LSHIFT) {
        events.push(scan_input(SC_LSHIFT, false, true));
    }
    if key_down(VK_RMENU) {
        events.push(scan_input(SC_RMENU, true, true));
    }
    let _ = send_input(&events);
}

/// SendInput, ALT+TAB anlarında veya yetkili bir pencere öndeyken (UIPI) geçici olarak
/// engellenebilir. Kısa gecikmelerle tekrar denenir. SendInput kaç olayı eklediğini
/// döndürür: tekrar denemede yalnızca KALANLAR gönderilir, yoksa başarılı kısım
/// (örn. Shift basma) ikinci kez gider.
fn send_input(events: &[INPUT]) -> Result<(), InputError> {
    if events.is_empty() {
        return Ok(());
    }
    let mut remaining = events;
    for attempt in 0..SEND_INPUT_RETRIES {
        // SAFETY: `remaining` geçerli INPUT dilimi; cbSize doğru yapı boyutu.
        let sent = unsafe {
            SetLastError(WIN32_ERROR(0));
            SendInput(remaining, std::mem::size_of::<INPUT>() as i32)
        } as usize;
        if sent >= remaining.len() {
            return Ok(());
        }
        remaining = &remaining[sent..];
        if attempt < SEND_INPUT_RETRIES - 1 {
            std::thread::sleep(SEND_INPUT_RETRY_DELAY);
        }
    }
    let code = std::io::Error::last_os_error().raw_os_error().unwrap_or(0);
    if code != 0 {
        Err(InputError(format!(
            "Windows klavye girdisi gönderilemedi. Hata kodu: {code}"
        )))
    } else {
        Err(InputError(
            "Windows klavye girdisi gönderilemedi.".to_string(),
        ))
    }
}
