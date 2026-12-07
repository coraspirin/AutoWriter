//! Qt QSettings uyumlu kayit defteri ayarlari. Python surumunun yazdigi
//! degerler (REG_SZ "25", "true", "tr_q") yukseltmeden sonra da okunur.

use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
use winreg::RegKey;

use crate::config::{
    CLEAR_AUTO_INDENT_DEFAULT, EXPAND_TABS_DEFAULT, FALLBACK_LAYOUT, LEGACY_LAYOUT_KEYS,
    NOTIFY_DONE_DEFAULT, SAFE_PROFILE, TARGET_LAYOUT_AUTO, TARGET_LAYOUT_DEFAULT, TYPE_CPS_MIN,
};
use crate::i18n::{system_lang, Lang};
use crate::shortcuts::{HotkeyAction, Shortcut, Shortcuts};

pub const SETTINGS_PATH: &str = r"Software\Coraspirin\AutoWriter";

/// Kısayolların kayıt defteri adları (`HotkeyAction::index` sırasıyla).
const HOTKEY_KEYS: [&str; 3] = ["hotkey_stop", "hotkey_pause", "hotkey_clipboard"];

/// Eski surumlerden kalan, artik kullanilmayan anahtarlar.
const OBSOLETE_KEYS: [&str; 3] = ["mode", "expand_tabs", "tab_width"];

/// `key()`/`from_key()` ciftli, kayit defterinde metin olarak saklanan enum'lar.
macro_rules! key_enum {
    ($name:ident { $($v:ident => $k:literal),* $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum $name { $($v),* }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$v),*];
            pub fn key(self) -> &'static str {
                match self { $($name::$v => $k),* }
            }
            pub fn from_key(s: &str) -> Option<$name> {
                match s { $($k => Some($name::$v),)* _ => None }
            }
        }
    };
}

key_enum!(ThemeMode { Light => "light", Dark => "dark", System => "system" });
key_enum!(PaletteId {
    Coral => "coral",
    Crimson => "crimson",
    Rose => "rose",
    Plum => "plum",
    Violet => "violet",
    Indigo => "indigo",
    Navy => "navy",
    Ocean => "ocean",
    Sky => "sky",
    Teal => "teal",
    Forest => "forest",
    Olive => "olive",
    Amber => "amber",
    Brown => "brown",
    Graphite => "graphite",
});
key_enum!(FontSize { Small => "small", Normal => "normal", Large => "large" });
key_enum!(SpeedLimit { Slow => "slow", Safe => "safe", Fast => "fast", Turbo => "turbo" });

impl FontSize {
    /// Editor metin alani yazi boyutu (pt).
    pub fn points(self) -> f32 {
        match self {
            FontSize::Small => 12.5,
            FontSize::Normal => 14.0,
            FontSize::Large => 16.0,
        }
    }
}

impl SpeedLimit {
    /// Kaydirici ust siniri (karakter/saniye).
    pub fn max_cps(self) -> u32 {
        match self {
            SpeedLimit::Slow => 15,
            SpeedLimit::Safe => 40,
            SpeedLimit::Fast => 60,
            SpeedLimit::Turbo => 80,
        }
    }
}

/// Listedeki klavye duzeni (8 haneli onaltilik KLID + gorunen ad). Varsayilanlar
/// (TR-Q, US-US) dahil hepsi bu bicimdedir; "sabit" duzen yoktur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomLayout {
    pub klid: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub cps: u32,
    pub clear_auto_indent: bool,
    /// Tab'lar boşluğa çevrilsin mi.
    pub expand_tabs: bool,
    pub target_layout: String,
    pub theme_mode: ThemeMode,
    pub palette: PaletteId,
    pub editor_font: FontSize,
    pub speed_limit: SpeedLimit,
    pub language: Lang,
    pub custom_layouts: Vec<CustomLayout>,
    pub shortcuts: Shortcuts,
    /// Pencere kapatılınca uygulama tepside çalışmaya devam etsin mi.
    pub close_to_tray: bool,
    /// Uzun yazma bitince Windows bildirimi gösterilsin mi.
    pub notify_done: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            cps: SAFE_PROFILE.cps_default,
            clear_auto_indent: CLEAR_AUTO_INDENT_DEFAULT,
            expand_tabs: EXPAND_TABS_DEFAULT,
            target_layout: TARGET_LAYOUT_DEFAULT.to_string(),
            theme_mode: ThemeMode::Light,
            palette: PaletteId::Coral,
            editor_font: FontSize::Normal,
            speed_limit: SpeedLimit::Safe,
            language: system_lang(),
            custom_layouts: default_layouts(),
            shortcuts: Shortcuts::default(),
            close_to_tray: false,
            notify_done: NOTIFY_DONE_DEFAULT,
        }
    }
}

/// Ilk acilista (ya da liste bos okundugunda) gelen klavye listesi: Windows'ta
/// secili duzen. Okunamazsa `FALLBACK_LAYOUT`.
pub fn default_layouts() -> Vec<CustomLayout> {
    let layout = crate::win::layout::current_layout().unwrap_or_else(|| CustomLayout {
        klid: FALLBACK_LAYOUT.0.to_string(),
        name: FALLBACK_LAYOUT.1.to_string(),
    });
    vec![layout]
}

impl Settings {
    /// Listedeki KLID icin KLID; "auto"/bilinmeyen -> `None`.
    pub fn klid_for(&self, key: &str) -> Option<String> {
        self.custom_layouts
            .iter()
            .find(|l| l.klid == key)
            .map(|l| l.klid.clone())
    }

    pub fn set_speed_limit(&mut self, l: SpeedLimit) {
        self.speed_limit = l;
        self.cps = self.cps.min(l.max_cps());
    }

    /// Son klavye silinemez: listede en az bir duzen kalir.
    pub fn can_remove_layout(&self) -> bool {
        self.custom_layouts.len() > 1
    }

    /// Duzeni siler (son kalan duzen silinmez); secili ise "auto"ya doner.
    pub fn remove_layout(&mut self, klid: &str) {
        if !self.can_remove_layout() {
            return;
        }
        self.custom_layouts.retain(|l| l.klid != klid);
        if self.target_layout == klid {
            self.target_layout = TARGET_LAYOUT_DEFAULT.to_string();
        }
    }
}

fn read_cps(key: &RegKey, max: u32) -> Option<u32> {
    let raw: i64 = if let Ok(n) = key.get_value::<u32, _>("cps") {
        i64::from(n)
    } else {
        key.get_value::<String, _>("cps")
            .ok()?
            .trim()
            .parse()
            .ok()?
    };
    let clamped = raw.clamp(i64::from(TYPE_CPS_MIN), i64::from(max));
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

fn read_enum<T>(key: &RegKey, name: &str, parse: fn(&str) -> Option<T>) -> Option<T> {
    let text: String = key.get_value(name).ok()?;
    parse(text.trim())
}

/// Kısayollar; bozuk olan varsayılana düşer. Sonuç çakışıyorsa hepsi varsayılan.
fn read_shortcuts(key: &RegKey) -> Shortcuts {
    let mut out = Shortcuts::default();
    for (a, name) in HotkeyAction::ALL.into_iter().zip(HOTKEY_KEYS) {
        if let Some(sc) = read_enum(key, name, Shortcut::parse) {
            out.set(a, sc);
        }
    }
    if out.is_valid() {
        out
    } else {
        Shortcuts::default()
    }
}

/// "KLID=Ad;KLID=Ad" -> liste; bozuk girdiler (8 onaltilik hane olmayan KLID, bos ad) atlanir.
fn parse_custom_layouts(raw: &str) -> Vec<CustomLayout> {
    raw.split(';')
        .filter_map(|part| {
            let (klid, name) = part.split_once('=')?;
            let (klid, name) = (klid.trim(), name.trim());
            let valid = klid.len() == 8 && klid.chars().all(|c| c.is_ascii_hexdigit());
            (valid && !name.is_empty()).then(|| CustomLayout {
                klid: klid.to_string(),
                name: name.to_string(),
            })
        })
        .collect()
}

fn format_custom_layouts(list: &[CustomLayout]) -> String {
    list.iter()
        .map(|l| format!("{}={}", l.klid, l.name.replace(';', ",")))
        .collect::<Vec<_>>()
        .join(";")
}

/// Hedef duzeni okur. Eski sabit anahtarlar ("tr_q", "us") KLID'e cevrilir ve o duzen
/// listede yoksa eklenir; boylece yukseltme secimi kaybettirmez.
fn read_layout(key: &RegKey, layouts: &mut Vec<CustomLayout>) -> Option<String> {
    let text: String = key.get_value("target_layout").ok()?;
    if text == TARGET_LAYOUT_AUTO {
        return Some(text);
    }
    if let Some((_, klid, name)) = LEGACY_LAYOUT_KEYS.iter().find(|(k, ..)| *k == text) {
        if !layouts.iter().any(|l| l.klid == *klid) {
            layouts.push(CustomLayout {
                klid: (*klid).to_string(),
                name: (*name).to_string(),
            });
        }
        return Some((*klid).to_string());
    }
    layouts.iter().any(|l| l.klid == text).then_some(text)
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
    if let Some(v) = read_enum(&key, "theme_mode", ThemeMode::from_key) {
        s.theme_mode = v;
    }
    if let Some(v) = read_enum(&key, "palette", PaletteId::from_key) {
        s.palette = v;
    }
    if let Some(v) = read_enum(&key, "editor_font", FontSize::from_key) {
        s.editor_font = v;
    }
    if let Some(v) = read_enum(&key, "speed_limit", SpeedLimit::from_key) {
        s.speed_limit = v;
    }
    if let Some(v) = read_enum(&key, "language", Lang::from_key) {
        s.language = v;
    }
    if let Ok(raw) = key.get_value::<String, _>("custom_layouts") {
        s.custom_layouts = parse_custom_layouts(&raw);
    }
    // Liste hic bos kalmaz: eski surumlerin yazdigi bos liste varsayilanlarla dolar.
    if s.custom_layouts.is_empty() {
        s.custom_layouts = default_layouts();
    }
    // cps hiz sinirina gore, hedef duzen birlesik listeye gore dogrulanir.
    if let Some(cps) = read_cps(&key, s.speed_limit.max_cps()) {
        s.cps = cps;
    }
    if let Some(b) = read_bool(&key, "clear_auto_indent") {
        s.clear_auto_indent = b;
    }
    if let Some(b) = read_bool(&key, "tabs_to_spaces") {
        s.expand_tabs = b;
    }
    if let Some(b) = read_bool(&key, "close_to_tray") {
        s.close_to_tray = b;
    }
    if let Some(b) = read_bool(&key, "notify_done") {
        s.notify_done = b;
    }
    s.shortcuts = read_shortcuts(&key);
    if let Some(l) = read_layout(&key, &mut s.custom_layouts) {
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
    let _ = key.set_value(
        "tabs_to_spaces",
        &if s.expand_tabs { "true" } else { "false" },
    );
    let _ = key.set_value("target_layout", &s.target_layout);
    let _ = key.set_value("theme_mode", &s.theme_mode.key());
    let _ = key.set_value("palette", &s.palette.key());
    let _ = key.set_value("editor_font", &s.editor_font.key());
    let _ = key.set_value("speed_limit", &s.speed_limit.key());
    let _ = key.set_value("language", &s.language.key());
    let _ = key.set_value("custom_layouts", &format_custom_layouts(&s.custom_layouts));
    let _ = key.set_value(
        "close_to_tray",
        &if s.close_to_tray { "true" } else { "false" },
    );
    let _ = key.set_value("notify_done", &if s.notify_done { "true" } else { "false" });
    for (a, name) in HotkeyAction::ALL.into_iter().zip(HOTKEY_KEYS) {
        let _ = key.set_value(name, &s.shortcuts.get(a).label());
    }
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
            expand_tabs: true,
            target_layout: "auto".into(),
            theme_mode: ThemeMode::Light,
            palette: PaletteId::Coral,
            editor_font: FontSize::Normal,
            speed_limit: SpeedLimit::Safe,
            language: crate::i18n::system_lang(),
            custom_layouts: default_layouts(),
            shortcuts: Shortcuts::default(),
            close_to_tray: false,
            notify_done: true,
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
                target_layout: "auto".into(),
                ..defaults()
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
            target_layout: "0000041F".into(),
            ..defaults()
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
    fn shortcuts_and_tray_round_trip() {
        let _g = setup();
        let mut sc = Shortcuts::default();
        sc.set(HotkeyAction::Pause, Shortcut::parse("Ctrl+Alt+P").unwrap());
        let s = Settings {
            shortcuts: sc,
            close_to_tray: true,
            notify_done: false,
            ..defaults()
        };
        save_to(TEST_PATH, &s);
        assert_eq!(load_from(TEST_PATH), s);
        assert_eq!(
            test_key().get_value::<String, _>("hotkey_pause").unwrap(),
            "Ctrl+Alt+P"
        );
    }

    #[test]
    fn bad_or_conflicting_shortcuts_fall_back() {
        let _g = setup();
        let k = test_key();
        k.set_value("hotkey_stop", &"nonsense").unwrap();
        k.set_value("hotkey_pause", &"F11").unwrap();
        let s = load_from(TEST_PATH);
        assert_eq!(s.shortcuts.get(HotkeyAction::Stop).label(), "F10");
        assert_eq!(s.shortcuts.get(HotkeyAction::Pause).label(), "F11");
        // Durdur ve duraklat aynı tuş: hepsi varsayılana döner.
        k.set_value("hotkey_stop", &"F11").unwrap();
        assert_eq!(load_from(TEST_PATH).shortcuts, Shortcuts::default());
    }

    #[test]
    fn expand_tabs_round_trips() {
        let _g = setup();
        let s = Settings {
            expand_tabs: false,
            ..defaults()
        };
        save_to(TEST_PATH, &s);
        assert_eq!(load_from(TEST_PATH), s);
        assert_eq!(
            test_key().get_value::<String, _>("tabs_to_spaces").unwrap(),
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

    fn cl(klid: &str, name: &str) -> CustomLayout {
        CustomLayout {
            klid: klid.into(),
            name: name.into(),
        }
    }

    #[test]
    fn missing_new_values_give_defaults() {
        let _g = setup();
        test_key();
        let s = load_from(TEST_PATH);
        assert_eq!(s.theme_mode, ThemeMode::Light);
        assert_eq!(s.palette, PaletteId::Coral);
        assert_eq!(s.editor_font, FontSize::Normal);
        assert_eq!(s.speed_limit, SpeedLimit::Safe);
        assert_eq!(s.custom_layouts, default_layouts());
        assert_eq!(s.language, crate::i18n::system_lang());
    }

    #[test]
    fn new_values_round_trip() {
        let _g = setup();
        let s = Settings {
            theme_mode: ThemeMode::System,
            palette: PaletteId::Graphite,
            editor_font: FontSize::Large,
            speed_limit: SpeedLimit::Fast,
            language: crate::i18n::Lang::En,
            ..defaults()
        };
        save_to(TEST_PATH, &s);
        assert_eq!(load_from(TEST_PATH), s);
        let k = test_key();
        assert_eq!(k.get_value::<String, _>("theme_mode").unwrap(), "system");
        assert_eq!(k.get_value::<String, _>("language").unwrap(), "en");
    }

    #[test]
    fn cps_is_clamped_by_speed_limit() {
        let _g = setup();
        let k = test_key();
        k.set_value("cps", &"35").unwrap();
        k.set_value("speed_limit", &"slow").unwrap();
        assert_eq!(load_from(TEST_PATH).cps, 15);
        k.set_value("cps", &"99").unwrap();
        k.set_value("speed_limit", &"turbo").unwrap();
        assert_eq!(load_from(TEST_PATH).cps, 80);
    }

    #[test]
    fn custom_layouts_round_trip() {
        let _g = setup();
        let s = Settings {
            custom_layouts: vec![cl("00000407", "Almanca"), cl("0001041F", "Türkçe F")],
            ..defaults()
        };
        save_to(TEST_PATH, &s);
        assert_eq!(load_from(TEST_PATH), s);
        assert_eq!(
            test_key().get_value::<String, _>("custom_layouts").unwrap(),
            "00000407=Almanca;0001041F=Türkçe F"
        );
    }

    #[test]
    fn semicolon_in_name_is_replaced() {
        let _g = setup();
        let s = Settings {
            custom_layouts: vec![cl("00000407", "A;B")],
            ..defaults()
        };
        save_to(TEST_PATH, &s);
        let l = load_from(TEST_PATH).custom_layouts;
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].name, "A,B");
    }

    #[test]
    fn garbage_custom_layouts_are_skipped() {
        let _g = setup();
        test_key()
            .set_value("custom_layouts", &"xx;=Ad;00000407=Almanca;")
            .unwrap();
        assert_eq!(
            load_from(TEST_PATH).custom_layouts,
            vec![cl("00000407", "Almanca")]
        );
    }

    #[test]
    fn target_layout_may_be_custom_klid() {
        let _g = setup();
        let k = test_key();
        k.set_value("custom_layouts", &"00000407=Almanca").unwrap();
        k.set_value("target_layout", &"00000407").unwrap();
        assert_eq!(load_from(TEST_PATH).target_layout, "00000407");
        k.set_value("target_layout", &"00000408").unwrap();
        assert_eq!(load_from(TEST_PATH).target_layout, "auto");
    }

    #[test]
    fn set_speed_limit_lowers_cps() {
        let mut s = Settings {
            cps: 35,
            ..defaults()
        };
        s.set_speed_limit(SpeedLimit::Slow);
        assert_eq!((s.speed_limit, s.cps), (SpeedLimit::Slow, 15));
        s.set_speed_limit(SpeedLimit::Turbo);
        assert_eq!((s.speed_limit, s.cps), (SpeedLimit::Turbo, 15));
    }

    #[test]
    fn remove_selected_layout_resets_to_auto() {
        let mut s = Settings {
            custom_layouts: vec![
                cl("00000407", "Almanca"),
                cl("0001041F", "F"),
                cl("00000409", "US-US"),
            ],
            target_layout: "00000407".into(),
            ..defaults()
        };
        s.remove_layout("0001041F");
        assert_eq!(s.target_layout, "00000407");
        assert_eq!(s.custom_layouts.len(), 2);
        s.remove_layout("00000407");
        assert_eq!(s.target_layout, "auto");
        assert_eq!(s.custom_layouts, vec![cl("00000409", "US-US")]);
    }

    #[test]
    fn last_layout_cannot_be_removed() {
        let mut s = Settings {
            custom_layouts: vec![cl("00000409", "US-US")],
            target_layout: "00000409".into(),
            ..defaults()
        };
        assert!(!s.can_remove_layout());
        s.remove_layout("00000409");
        assert_eq!(s.custom_layouts, vec![cl("00000409", "US-US")]);
        assert_eq!(s.target_layout, "00000409");
    }

    #[test]
    fn fresh_settings_have_windows_layout() {
        let s = Settings::default();
        assert_eq!(s.custom_layouts.len(), 1);
        let l = &s.custom_layouts[0];
        assert_eq!(l.klid.len(), 8);
        assert!(l.klid.chars().all(|c| c.is_ascii_hexdigit()));
        assert!(!l.name.is_empty());
        // Okunan KLID gerçekten bu bilgisayarın seçili düzeni.
        if let Some(cur) = crate::win::layout::current_layout() {
            assert_eq!(*l, cur);
        }
        assert_eq!(s.target_layout, "auto");
    }

    #[test]
    fn empty_saved_list_falls_back_to_defaults() {
        let _g = setup();
        test_key().set_value("custom_layouts", &"").unwrap();
        assert_eq!(load_from(TEST_PATH).custom_layouts, default_layouts());
    }

    #[test]
    fn legacy_fixed_target_is_migrated_to_klid() {
        let _g = setup();
        let k = test_key();
        k.set_value("custom_layouts", &"00000407=Almanca").unwrap();
        k.set_value("target_layout", &"tr_q").unwrap();
        let s = load_from(TEST_PATH);
        assert_eq!(s.target_layout, "0000041F");
        assert_eq!(
            s.custom_layouts,
            vec![cl("00000407", "Almanca"), cl("0000041F", "TR-Q")]
        );
        // Zaten listede olan düzen tekrar eklenmez.
        k.set_value("custom_layouts", &"00000409=US-US").unwrap();
        k.set_value("target_layout", &"us").unwrap();
        let s = load_from(TEST_PATH);
        assert_eq!(s.target_layout, "00000409");
        assert_eq!(s.custom_layouts, vec![cl("00000409", "US-US")]);
    }

    #[test]
    fn klid_for_resolves_keys() {
        let s = Settings {
            custom_layouts: vec![cl("00000407", "Almanca")],
            ..defaults()
        };
        assert_eq!(s.klid_for("auto"), None);
        // Eski sabit anahtarlar artık hedef değil (yüklemede KLID'e çevrilir).
        assert_eq!(s.klid_for("tr_q"), None);
        assert_eq!(s.klid_for("00000407").as_deref(), Some("00000407"));
        assert_eq!(s.klid_for("zzz"), None);
    }
}
