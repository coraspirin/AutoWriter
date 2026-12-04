//! Ayarlanabilir genel kısayollar: model, metin biçimi ve geçerli etiketler.

use std::sync::Mutex;

/// Kısayolla tetiklenen eylem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    Stop,
    Pause,
    Clipboard,
}

impl HotkeyAction {
    pub const ALL: [HotkeyAction; 3] = [
        HotkeyAction::Stop,
        HotkeyAction::Pause,
        HotkeyAction::Clipboard,
    ];

    pub fn index(self) -> usize {
        match self {
            HotkeyAction::Stop => 0,
            HotkeyAction::Pause => 1,
            HotkeyAction::Clipboard => 2,
        }
    }
}

/// RegisterHotKey değiştirici bitleri.
pub const MOD_ALT: u32 = 0x1;
pub const MOD_CONTROL: u32 = 0x2;
pub const MOD_SHIFT: u32 = 0x4;

const VK_F1: u32 = 0x70;
const VK_F24: u32 = 0x87;
const VK_PRIOR: u32 = 0x21;
const VK_NEXT: u32 = 0x22;
const VK_END: u32 = 0x23;
const VK_HOME: u32 = 0x24;
const VK_INSERT: u32 = 0x2D;

/// Tek bir kısayol: değiştiriciler + sanal tuş.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub vk: u32,
}

impl Shortcut {
    pub const fn key(vk: u32) -> Self {
        Self {
            ctrl: false,
            alt: false,
            shift: false,
            vk,
        }
    }

    /// RegisterHotKey için değiştirici bitleri.
    pub fn mods(&self) -> u32 {
        (if self.alt { MOD_ALT } else { 0 })
            | (if self.ctrl { MOD_CONTROL } else { 0 })
            | (if self.shift { MOD_SHIFT } else { 0 })
    }

    pub fn is_function_key(&self) -> bool {
        (VK_F1..=VK_F24).contains(&self.vk)
    }

    /// F tuşları tek başına olabilir; diğerleri yazmayı engellemesin diye
    /// Ctrl ya da Alt ister.
    pub fn is_valid(&self) -> bool {
        vk_name(self.vk).is_some() && (self.is_function_key() || self.ctrl || self.alt)
    }

    /// "Ctrl+Shift+F8".
    pub fn label(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".into());
        }
        if self.alt {
            parts.push("Alt".into());
        }
        if self.shift {
            parts.push("Shift".into());
        }
        parts.push(vk_name(self.vk).unwrap_or_else(|| "?".into()));
        parts.join("+")
    }

    /// `label` çıktısını geri okur (büyük/küçük harf duyarsız).
    pub fn parse(s: &str) -> Option<Self> {
        let mut out = Shortcut::key(0);
        let parts: Vec<&str> = s.split('+').map(str::trim).collect();
        let (key, mods) = parts.split_last()?;
        for m in mods {
            match m.to_ascii_lowercase().as_str() {
                "ctrl" => out.ctrl = true,
                "alt" => out.alt = true,
                "shift" => out.shift = true,
                _ => return None,
            }
        }
        out.vk = vk_from_name(key)?;
        out.is_valid().then_some(out)
    }
}

/// Desteklenen tuşların görünen adı.
pub fn vk_name(vk: u32) -> Option<String> {
    match vk {
        VK_F1..=VK_F24 => Some(format!("F{}", vk - VK_F1 + 1)),
        0x41..=0x5A | 0x30..=0x39 => char::from_u32(vk).map(String::from),
        VK_INSERT => Some("Insert".into()),
        VK_HOME => Some("Home".into()),
        VK_END => Some("End".into()),
        VK_PRIOR => Some("PageUp".into()),
        VK_NEXT => Some("PageDown".into()),
        _ => None,
    }
}

pub fn vk_from_name(name: &str) -> Option<u32> {
    let upper = name.to_ascii_uppercase();
    if let Some(n) = upper.strip_prefix('F').and_then(|d| d.parse::<u32>().ok()) {
        return (1..=24).contains(&n).then_some(VK_F1 + n - 1);
    }
    let mut chars = upper.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(c as u32);
        }
    }
    match upper.as_str() {
        "INSERT" => Some(VK_INSERT),
        "HOME" => Some(VK_HOME),
        "END" => Some(VK_END),
        "PAGEUP" => Some(VK_PRIOR),
        "PAGEDOWN" => Some(VK_NEXT),
        _ => None,
    }
}

/// Üç eylemin kısayolları.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shortcuts(pub [Shortcut; 3]);

impl Default for Shortcuts {
    fn default() -> Self {
        Self([
            Shortcut::key(0x79), // F10
            Shortcut::key(0x78), // F9
            Shortcut {
                ctrl: true,
                shift: true,
                ..Shortcut::key(0x77) // Ctrl+Shift+F8
            },
        ])
    }
}

impl Shortcuts {
    pub fn get(&self, a: HotkeyAction) -> Shortcut {
        self.0[a.index()]
    }

    pub fn set(&mut self, a: HotkeyAction, s: Shortcut) {
        self.0[a.index()] = s;
    }

    /// `s` başka bir eylemde kullanılıyorsa o eylem.
    pub fn conflict(&self, a: HotkeyAction, s: Shortcut) -> Option<HotkeyAction> {
        HotkeyAction::ALL
            .into_iter()
            .find(|&o| o != a && self.get(o) == s)
    }

    /// Hepsi geçerli ve birbirinden farklı mı.
    pub fn is_valid(&self) -> bool {
        self.0.iter().all(Shortcut::is_valid)
            && HotkeyAction::ALL
                .into_iter()
                .all(|a| self.conflict(a, self.get(a)).is_none())
    }
}

/// Arayüz metinlerinde (durum, kart, düğmeler) kullanılan geçerli kısayollar.
static CURRENT: Mutex<Option<Shortcuts>> = Mutex::new(None);

pub fn set_current(s: Shortcuts) {
    *CURRENT.lock().unwrap_or_else(|e| e.into_inner()) = Some(s);
}

pub fn current() -> Shortcuts {
    CURRENT
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .unwrap_or_default()
}

/// Eylemin geçerli kısayol etiketi ("F9").
pub fn label(a: HotkeyAction) -> String {
    current().get(a).label()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_are_f10_f9_ctrl_shift_f8() {
        let d = Shortcuts::default();
        assert_eq!(d.get(HotkeyAction::Stop).label(), "F10");
        assert_eq!(d.get(HotkeyAction::Pause).label(), "F9");
        assert_eq!(d.get(HotkeyAction::Clipboard).label(), "Ctrl+Shift+F8");
        assert!(d.is_valid());
    }

    #[test]
    fn labels_round_trip() {
        for s in [
            "F1",
            "F24",
            "Ctrl+Alt+Shift+K",
            "Alt+7",
            "Ctrl+PageDown",
            "Ctrl+Insert",
        ] {
            assert_eq!(Shortcut::parse(s).unwrap().label(), s);
        }
        assert_eq!(
            Shortcut::parse("ctrl+shift+f8").unwrap().label(),
            "Ctrl+Shift+F8"
        );
    }

    #[test]
    fn letters_need_ctrl_or_alt() {
        assert_eq!(Shortcut::parse("K"), None);
        assert_eq!(Shortcut::parse("Shift+K"), None);
        assert!(Shortcut::parse("Alt+K").is_some());
        assert!(Shortcut::parse("Shift+F5").is_some());
    }

    #[test]
    fn garbage_is_rejected() {
        for s in [
            "", "+", "Ctrl+", "Meta+F1", "F25", "F0", "Ctrl+Esc", "Ctrl+KK",
        ] {
            assert_eq!(Shortcut::parse(s), None, "{s}");
        }
    }

    #[test]
    fn duplicates_are_detected() {
        let mut s = Shortcuts::default();
        let f9 = s.get(HotkeyAction::Pause);
        assert_eq!(
            s.conflict(HotkeyAction::Stop, f9),
            Some(HotkeyAction::Pause)
        );
        s.set(HotkeyAction::Stop, f9);
        assert!(!s.is_valid());
    }
}
