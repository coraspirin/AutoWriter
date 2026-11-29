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

#[allow(dead_code)] // Task 4 kullanacak (ve testler)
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

/// Yazma süresince hedef klavye düzenini sağlar. `klid` None ise bu iş parçacığının
/// düzeni kullanılır. Düzen sistemde yüklü değilse KLF_ACTIVATE OLMADAN yüklenir
/// (kullanıcının aktif düzeni değişmez) ve Drop'ta geri kaldırılır; böylece dil
/// çubuğuna kalıcı bir düzen eklenmez.
pub struct ActiveLayout {
    pub hkl: HKL,
    unload_on_drop: bool,
}

impl ActiveLayout {
    #[allow(dead_code)] // Task 4 kullanacak
    pub fn acquire(klid: Option<&str>) -> ActiveLayout {
        // SAFETY: argümansız sorgu.
        let current = || unsafe { GetKeyboardLayout(0) };
        let Some(klid) = klid else {
            return ActiveLayout {
                hkl: current(),
                unload_on_drop: false,
            };
        };

        let loaded_before = layout_list();
        let wide: Vec<u16> = klid.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: `wide` NUL sonlandırılmış ve çağrı boyunca canlı.
        let loaded = unsafe { LoadKeyboardLayoutW(PCWSTR(wide.as_ptr()), KLF_NOTELLSHELL) };
        match loaded {
            Ok(hkl) if !hkl.is_invalid() => ActiveLayout {
                hkl,
                unload_on_drop: !loaded_before.contains(&(hkl.0 as isize)),
            },
            // Yüklenemezse yerel düzenle devam et; yazma tamamen durmasın.
            _ => ActiveLayout {
                hkl: current(),
                unload_on_drop: false,
            },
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
#[allow(dead_code)] // Task 4 kullanacak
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
        let us = ActiveLayout::acquire(Some(US));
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
        let tr = ActiveLayout::acquire(Some(TR));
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
            let _tr = ActiveLayout::acquire(Some(TR));
            let _us = ActiveLayout::acquire(Some(US));
        }
        assert_eq!(layout_list(), before);
        let cur = ActiveLayout::acquire(None);
        assert!(!cur.unload_on_drop);
    }
}
