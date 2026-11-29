//! Qt QSettings uyumlu kayit defteri ayarlari. Python surumunun yazdigi
//! degerler (REG_SZ "25", "true", "tr_q") yukseltmeden sonra da okunur.
#![allow(dead_code)]

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

use crate::config::{
    CLEAR_AUTO_INDENT_DEFAULT, SAFE_PROFILE, TARGET_LAYOUTS, TARGET_LAYOUT_DEFAULT, TYPE_CPS_MIN,
};

pub const SETTINGS_PATH: &str = r"Software\Coraspirin\AutoWriter";

/// Eski surumlerden kalan, artik kullanilmayan anahtarlar.
const OBSOLETE_KEYS: [&str; 3] = ["mode", "expand_tabs", "tab_width"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub cps: u32,
    pub clear_auto_indent: bool,
    pub target_layout: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cps: SAFE_PROFILE.cps_default,
            clear_auto_indent: CLEAR_AUTO_INDENT_DEFAULT,
            target_layout: TARGET_LAYOUT_DEFAULT.to_string(),
        }
    }
}

fn read_cps(key: &RegKey) -> Option<u32> {
    let raw: i64 = if let Ok(n) = key.get_value::<u32, _>("cps") {
        i64::from(n)
    } else {
        key.get_value::<String, _>("cps")
            .ok()?
            .trim()
            .parse()
            .ok()?
    };
    let clamped = raw.clamp(i64::from(TYPE_CPS_MIN), i64::from(SAFE_PROFILE.cps_max));
    u32::try_from(clamped).ok()
}

fn read_bool(key: &RegKey, name: &str) -> Option<bool> {
    if let Ok(n) = key.get_value::<u32, _>(name) {
        return Some(n != 0);
    }
    let text = key.get_value::<String, _>(name).ok()?;
    match text.trim().to_ascii_lowercase().as_str() {
        "true" | "1" => Some(true),
        "false" | "0" => Some(false),
        _ => None,
    }
}

fn read_layout(key: &RegKey) -> Option<String> {
    let text: String = key.get_value("target_layout").ok()?;
    TARGET_LAYOUTS
        .iter()
        .any(|(k, _, _)| *k == text)
        .then_some(text)
}

/// Ayarlari okur; eksik/bozuk degerler varsayilana duser. Eski anahtarlari siler.
pub fn load_from(path: &str) -> Settings {
    let mut s = Settings::default();
    let Ok(key) =
        RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(path, KEY_READ | KEY_WRITE)
    else {
        return s;
    };
    for name in OBSOLETE_KEYS {
        let _ = key.delete_value(name);
    }
    if let Some(cps) = read_cps(&key) {
        s.cps = cps;
    }
    if let Some(b) = read_bool(&key, "clear_auto_indent") {
        s.clear_auto_indent = b;
    }
    if let Some(l) = read_layout(&key) {
        s.target_layout = l;
    }
    s
}

/// Ayarlari Qt'nin yazdigi bicimde (REG_SZ) kaydeder; hatalar sessizce yutulur.
pub fn save_to(path: &str, s: &Settings) {
    let Ok((key, _)) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(path) else {
        return;
    };
    let _ = key.set_value("cps", &s.cps.to_string());
    let _ = key.set_value(
        "clear_auto_indent",
        &if s.clear_auto_indent { "true" } else { "false" },
    );
    let _ = key.set_value("target_layout", &s.target_layout);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Mutex, MutexGuard};

    const TEST_PATH: &str = r"Software\Coraspirin\AutoWriterTest";
    static LOCK: Mutex<()> = Mutex::new(());

    struct Guard(#[allow(dead_code)] MutexGuard<'static, ()>);

    fn wipe() {
        let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(TEST_PATH);
    }

    fn setup() -> Guard {
        let g = Guard(LOCK.lock().unwrap_or_else(|e| e.into_inner()));
        wipe();
        g
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            wipe();
        }
    }

    fn test_key() -> RegKey {
        RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(TEST_PATH)
            .unwrap()
            .0
    }

    fn defaults() -> Settings {
        Settings {
            cps: 25,
            clear_auto_indent: true,
            target_layout: "auto".into(),
        }
    }

    #[test]
    fn missing_key_gives_defaults() {
        let _g = setup();
        assert_eq!(load_from(TEST_PATH), defaults());
    }

    #[test]
    fn reg_sz_values_are_clamped_and_validated() {
        let _g = setup();
        let k = test_key();
        k.set_value("cps", &"99").unwrap();
        k.set_value("clear_auto_indent", &"false").unwrap();
        k.set_value("target_layout", &"xx").unwrap();
        let s = load_from(TEST_PATH);
        assert_eq!(
            s,
            Settings {
                cps: 40,
                clear_auto_indent: false,
                target_layout: "auto".into()
            }
        );
    }

    #[test]
    fn reg_dword_is_accepted_and_clamped_up() {
        let _g = setup();
        let k = test_key();
        k.set_value("cps", &3u32).unwrap();
        k.set_value("clear_auto_indent", &0u32).unwrap();
        let s = load_from(TEST_PATH);
        assert_eq!(s.cps, 5);
        assert!(!s.clear_auto_indent);
    }

    #[test]
    fn bools_parse_case_insensitively_and_garbage_falls_back() {
        let _g = setup();
        let k = test_key();
        k.set_value("clear_auto_indent", &"FALSE").unwrap();
        assert!(!load_from(TEST_PATH).clear_auto_indent);
        k.set_value("clear_auto_indent", &"0").unwrap();
        assert!(!load_from(TEST_PATH).clear_auto_indent);
        k.set_value("clear_auto_indent", &"maybe").unwrap();
        k.set_value("cps", &"abc").unwrap();
        let s = load_from(TEST_PATH);
        assert!(s.clear_auto_indent);
        assert_eq!(s.cps, 25);
    }

    #[test]
    fn round_trip_writes_qt_style_strings() {
        let _g = setup();
        let s = Settings {
            cps: 12,
            clear_auto_indent: false,
            target_layout: "tr_q".into(),
        };
        save_to(TEST_PATH, &s);
        assert_eq!(load_from(TEST_PATH), s);
        let k = test_key();
        assert_eq!(k.get_value::<String, _>("cps").unwrap(), "12");
        assert_eq!(
            k.get_value::<String, _>("clear_auto_indent").unwrap(),
            "false"
        );
    }

    #[test]
    fn obsolete_keys_are_deleted_on_load() {
        let _g = setup();
        let k = test_key();
        for name in OBSOLETE_KEYS {
            k.set_value(name, &"1").unwrap();
        }
        load_from(TEST_PATH);
        for name in OBSOLETE_KEYS {
            assert!(k.get_value::<String, _>(name).is_err(), "{name} kaldi");
        }
    }
}
