use std::collections::HashSet;

use windows::core::PCWSTR;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardLayoutList, LoadKeyboardLayoutW, MapVirtualKeyExW, ToUnicodeEx,
    UnloadKeyboardLayout, VkKeyScanExW, HKL, KLF_NOTELLSHELL, MAPVK_VK_TO_VSC, VK_CONTROL, VK_MENU,
    VK_SHIFT, VK_SPACE,
};

/// VkKeyScanEx modifier maskesi: bit0 = Shift, bit1 = Ctrl, bit2 = Alt.
pub(crate) const VKKS_SHIFT: u8 = 0b001;
pub(crate) const VKKS_CTRL: u8 = 0b010;
pub(crate) const VKKS_ALT: u8 = 0b100;

pub(crate) fn layout_list() -> Vec<isize> {
    // SAFETY: önce boyut sorgulanır, sonra o boyutta tampon verilir.
    unsafe {
        let count = GetKeyboardLayoutList(None);
        if count <= 0 {
            return Vec::new();
        }
        let mut buf = vec![HKL::default(); count as usize];
        let n = GetKeyboardLayoutList(Some(&mut buf));
        buf.truncate(n.max(0) as usize);
        buf.into_iter().map(|h| h.0 as isize).collect()
    }
}

/// Seçili klavye düzeni yüklenemedi (bilinmeyen KLID veya geçersiz HKL).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutLoadError;

fn klid_registered(klid: &str) -> bool {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;
    if klid.len() != 8 || !klid.chars().all(|c| c.is_ascii_hexdigit()) {
        return false;
    }
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            format!(r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts\{klid}"),
            KEY_READ,
        )
        .is_ok()
}

/// Windows'un bildiği klavye düzenleri (KLID + görünen ad), ada göre sıralı.
pub fn available_layouts() -> Vec<crate::settings::CustomLayout> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(root) = hklm.open_subkey_with_flags(
        r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts",
        KEY_READ,
    ) else {
        return Vec::new();
    };
    let mut out: Vec<crate::settings::CustomLayout> = root
        .enum_keys()
        .flatten()
        // IME düzenleri (KLID'in ilk hanesi E) yazmada kullanılamaz.
        .filter(|klid| !klid.starts_with(['E', 'e']))
        .filter_map(|klid| {
            // "Layout File" değeri olmayan kayıtlar gerçek düzen değildir.
            let has_file = root
                .open_subkey_with_flags(&klid, KEY_READ)
                .ok()
                .is_some_and(|k| k.get_value::<String, _>("Layout File").is_ok());
            if !has_file {
                return None;
            }
            let name = root
                .open_subkey_with_flags(&klid, KEY_READ)
                .ok()
                .and_then(|k| display_name(&k))
                .unwrap_or_else(|| klid.clone());
            Some(crate::settings::CustomLayout {
                klid: klid.to_uppercase(),
                name,
            })
        })
        .collect();
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.klid.cmp(&b.klid))
    });
    out
}

/// Düzen kaydının görünen adı: yerelleştirilmiş "Layout Display Name", yoksa "Layout Text".
fn display_name(key: &winreg::RegKey) -> Option<String> {
    key.get_value::<String, _>("Layout Display Name")
        .ok()
        .and_then(|v| load_indirect_string(&v))
        .or_else(|| key.get_value::<String, _>("Layout Text").ok())
        .filter(|n| !n.trim().is_empty())
}

/// Windows'ta bu iş parçacığı için seçili klavye düzeni (KLID + görünen ad).
/// Uygulama açılırken çağrıldığında kullanıcının varsayılan giriş düzenidir.
pub fn current_layout() -> Option<crate::settings::CustomLayout> {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutNameW;
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    use winreg::RegKey;

    let mut buf = [0u16; 9]; // KL_NAMELENGTH: 8 hane + NUL
                             // SAFETY: tampon KL_NAMELENGTH boyutunda ve çağrı boyunca canlı.
    unsafe { GetKeyboardLayoutNameW(&mut buf) }.ok()?;
    let klid = String::from_utf16_lossy(&buf[..8]).to_uppercase();
    if !klid_registered(&klid) {
        return None;
    }
    let name = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(
            format!(r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts\{klid}"),
            KEY_READ,
        )
        .ok()
        .and_then(|k| display_name(&k))
        .unwrap_or_else(|| klid.clone());
    Some(crate::settings::CustomLayout { klid, name })
}

/// `@%SystemRoot%\system32\input.dll,-5000` gibi dolaylı dizeyi çözer.
fn load_indirect_string(src: &str) -> Option<String> {
    use windows::Win32::UI::Shell::SHLoadIndirectString;
    let wide: Vec<u16> = src.encode_utf16().chain(std::iter::once(0)).collect();
    let mut buf = [0u16; 256];
    // SAFETY: kaynak NUL sonlandırılmış, çıktı tamponu geçerli ve boyutu verilmiş.
    unsafe { SHLoadIndirectString(PCWSTR(wide.as_ptr()), &mut buf, None).ok()? };
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let s = String::from_utf16_lossy(&buf[..len]);
    (!s.trim().is_empty()).then_some(s)
}

/// Yazma süresince hedef klavye düzenini sağlar. `klid` None ise bu iş parçacığının
/// düzeni kullanılır. Düzen sistemde yüklü değilse KLF_ACTIVATE OLMADAN yüklenir
/// (kullanıcının aktif düzeni değişmez) ve Drop'ta geri kaldırılır; böylece dil
/// çubuğuna kalıcı bir düzen eklenmez.
pub struct ActiveLayout {
    pub hkl: HKL,
    unload_on_drop: bool,
}

impl ActiveLayout {
    pub fn acquire(klid: Option<&str>) -> Result<ActiveLayout, LayoutLoadError> {
        // SAFETY: argümansız sorgu.
        let current = || unsafe { GetKeyboardLayout(0) };
        let Some(klid) = klid else {
            return Ok(ActiveLayout {
                hkl: current(),
                unload_on_drop: false,
            });
        };

        // LoadKeyboardLayoutW bilinmeyen KLID için de bir HKL döndürebilir; önce
        // sistemin düzen kaydında gerçekten var olduğunu doğrula.
        if !klid_registered(klid) {
            return Err(LayoutLoadError);
        }
        let loaded_before = layout_list();
        let wide: Vec<u16> = klid.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` NUL sonlandırılmış ve çağrı boyunca canlı.
        let loaded = unsafe { LoadKeyboardLayoutW(PCWSTR(wide.as_ptr()), KLF_NOTELLSHELL) };
        match loaded {
            Ok(hkl) if !hkl.is_invalid() => Ok(ActiveLayout {
                hkl,
                unload_on_drop: !loaded_before.contains(&(hkl.0 as isize)),
            }),
            // Yüklenemezse sessizce yerel düzene düşmek yanlış karakter yazar; hata ver.
            _ => Err(LayoutLoadError),
        }
    }
}

impl Drop for ActiveLayout {
    fn drop(&mut self) {
        if self.unload_on_drop {
            // SAFETY: yalnızca bizim yüklediğimiz tutamaç kaldırılır.
            unsafe {
                let _ = UnloadKeyboardLayout(self.hkl);
            }
        }
    }
}

/// Verilen karakterlerden hangilerinin bu düzende ölü tuş (dead key) olduğunu bulur.
/// Türkçe Q'da ^ ~ ` ´ ölü tuştur: bir boşluk gelince o boşluk aksanı tek başına
/// çevirmek için tüketilir ve kaybolur. Çağıran bu karakterlerden sonra bir "commit"
/// boşluğu gönderip gerçek boşluğu korur.
pub fn detect_dead_keys(chars: impl IntoIterator<Item = char>, hkl: HKL) -> HashSet<char> {
    let mut dead = HashSet::new();
    let mut buf = [0u16; 8];
    // SAFETY: tüm çağrılar geçerli tampon/tutamaçlarla yapılır.
    let space_scan = unsafe { MapVirtualKeyExW(VK_SPACE.0 as u32, MAPVK_VK_TO_VSC, Some(hkl)) };

    for ch in chars {
        let mut units = [0u16; 2];
        if ch.encode_utf16(&mut units).len() != 1 {
            continue;
        }
        let scan_result = unsafe { VkKeyScanExW(units[0], hkl) };
        if scan_result == -1 {
            continue;
        }
        let vk = (scan_result & 0xFF) as u32;
        let mods = ((scan_result >> 8) & 0xFF) as u8;
        let scan = unsafe { MapVirtualKeyExW(vk, MAPVK_VK_TO_VSC, Some(hkl)) };

        let mut state = [0u8; 256];
        if mods & VKKS_SHIFT != 0 {
            state[VK_SHIFT.0 as usize] = 0x80;
        }
        if mods & VKKS_CTRL != 0 {
            state[VK_CONTROL.0 as usize] = 0x80;
        }
        if mods & VKKS_ALT != 0 {
            state[VK_MENU.0 as usize] = 0x80;
        }
        let result = unsafe { ToUnicodeEx(vk, scan, &state, &mut buf, 0, Some(hkl)) };
        if result < 0 {
            dead.insert(ch);
        }

        // ToUnicodeEx ölü tuş durumunu çekirdek tamponunda bırakır; sonraki gerçek
        // yazımı bozmamak için boşluk vuruşuyla tamponu boşaltıyoruz.
        let empty = [0u8; 256];
        unsafe {
            ToUnicodeEx(
                VK_SPACE.0 as u32,
                space_scan,
                &empty,
                &mut buf,
                0,
                Some(hkl),
            );
        }
    }
    dead
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win::input::{resolve_char, KeyStroke};
    use crate::win::LAYOUT_LOCK;

    const US: &str = "00000409";
    const TR: &str = "0000041F";

    #[test]
    fn us_layout_resolves_chars() {
        let _g = LAYOUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let us = ActiveLayout::acquire(Some(US)).unwrap();
        assert_eq!(
            resolve_char('a', us.hkl),
            Some(KeyStroke {
                scan: 0x1E,
                extended: false,
                shift: false,
                altgr: false
            })
        );
        assert!(resolve_char('A', us.hkl).unwrap().shift);
        assert_eq!(resolve_char('😀', us.hkl), None);
        assert!(detect_dead_keys(['^'], us.hkl).is_empty());
    }

    #[test]
    fn tr_layout_resolves_altgr_and_dead_keys() {
        let _g = LAYOUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let tr = ActiveLayout::acquire(Some(TR)).unwrap();
        let at = resolve_char('@', tr.hkl).unwrap();
        assert!(at.altgr && !at.shift);
        assert!(resolve_char('ş', tr.hkl).is_some());
        let dead = detect_dead_keys(['^', 'a'], tr.hkl);
        assert!(dead.contains(&'^'));
        assert!(!dead.contains(&'a'));
    }

    #[test]
    fn drop_leaves_layout_list_unchanged() {
        let _g = LAYOUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let before = layout_list();
        {
            let _tr = ActiveLayout::acquire(Some(TR)).unwrap();
            let _us = ActiveLayout::acquire(Some(US)).unwrap();
        }
        assert_eq!(layout_list(), before);
        let cur = ActiveLayout::acquire(None).unwrap();
        assert!(!cur.unload_on_drop);
    }

    #[test]
    fn unknown_klid_fails() {
        let _g = LAYOUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert!(ActiveLayout::acquire(Some("DEADBEEF")).is_err());
    }

    #[test]
    fn none_is_current_layout() {
        let _g = LAYOUT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert!(ActiveLayout::acquire(None).is_ok());
    }

    #[test]
    fn available_layouts_contains_us_and_tr() {
        let list = available_layouts();
        assert!(list.iter().any(|l| l.klid == US));
        assert!(list.iter().any(|l| l.klid == TR));
        assert!(list.iter().all(|l| !l.name.is_empty()));
        assert!(list.iter().all(|l| !l.klid.starts_with('E')));
    }
}
