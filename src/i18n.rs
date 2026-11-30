//! TR/EN metin tablosu ve dil seçimi (şimdilik yalnızca gereken anahtarlar).
#![allow(dead_code)] // sonraki görevler kullanana kadar

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Tr,
    En,
}

impl Lang {
    /// Ayar dosyasında saklanan anahtar.
    pub fn key(self) -> &'static str {
        match self {
            Lang::Tr => "tr",
            Lang::En => "en",
        }
    }
    pub fn from_key(s: &str) -> Option<Lang> {
        match s {
            "tr" => Some(Lang::Tr),
            "en" => Some(Lang::En),
            _ => None,
        }
    }
}

/// Geçerli dil; iş parçacıkları arası paylaşılır (0 = Tr, 1 = En).
static LANG: AtomicU8 = AtomicU8::new(0);

pub fn set_lang(l: Lang) {
    LANG.store(if l == Lang::Tr { 0 } else { 1 }, Ordering::Relaxed);
}

pub fn lang() -> Lang {
    if LANG.load(Ordering::Relaxed) == 0 {
        Lang::Tr
    } else {
        Lang::En
    }
}

/// Windows arayüz dili Türkçe (birincil dil 0x1F) ise Tr, değilse En.
pub fn system_lang() -> Lang {
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    if id & 0x3FF == 0x1F {
        Lang::Tr
    } else {
        Lang::En
    }
}

/// K, ALL ve t aynı listeden üretilir; bir dil unutulamaz.
macro_rules! texts {
    ($($k:ident => ($tr:expr, $en:expr)),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum K { $($k),* }
        pub const ALL: &[K] = &[$(K::$k),*];
        pub fn t(k: K) -> &'static str {
            match (k, lang()) {
                $((K::$k, Lang::Tr) => $tr, (K::$k, Lang::En) => $en,)*
            }
        }
    };
}

texts! {
    LayoutAuto => ("Otomatik", "Automatic"),
    CountdownTitle => ("Yazma başlayacak", "Typing starts in"),
    Typing => ("Yazılıyor", "Typing"),
    EstRemaining => ("Tahmini kalan", "Est. remaining"),
    F10Stops => ("F10 durdurur", "F10 stops"),
    LayoutLoadFailed => ("Seçili klavye düzeni yüklenemedi", "The selected keyboard layout could not be loaded"),
    Cancelled => ("İşlem durduruldu.", "Stopped."),
    FocusLost => ("Odak değişti, yazma durduruldu.", "Focus changed, typing stopped."),
    Done => ("Yazma işlemi tamamlandı", "Typing finished"),
    // Ayarlar paneli
    Settings => ("Ayarlar", "Settings"),
    Close => ("Kapat", "Close"),
    SecTheme => ("TEMA", "THEME"),
    SecKeyboards => ("KLAVYELER", "KEYBOARDS"),
    SecSpeedLimit => ("YAZMA HIZI SINIRI", "TYPING SPEED LIMIT"),
    SecLanguage => ("DİL", "LANGUAGE"),
    ModeLabel => ("Mod:", "Mode:"),
    PaletteLabel => ("Renk:", "Color:"),
    FontLabel => ("Yazı boyutu:", "Text size:"),
    ModeLight => ("Açık", "Light"),
    ModeDark => ("Koyu", "Dark"),
    ModeSystem => ("Sistem", "System"),
    PaletteCoral => ("Mercan", "Coral"),
    PaletteOcean => ("Okyanus", "Ocean"),
    PaletteForest => ("Orman", "Forest"),
    PaletteViolet => ("Mor", "Violet"),
    PaletteGraphite => ("Grafit", "Graphite"),
    FontSmall => ("Küçük", "Small"),
    FontNormal => ("Normal", "Normal"),
    FontLarge => ("Büyük", "Large"),
    SpeedSlow => ("Yavaş", "Slow"),
    SpeedSafe => ("Güvenli", "Safe"),
    SpeedFast => ("Hızlı", "Fast"),
    SpeedTurbo => ("Turbo", "Turbo"),
    SpeedWarning => ("RDP'de karakter kaçabilir", "Characters may drop over RDP"),
    BuiltIn => ("(sabit)", "(built-in)"),
    RemoveLayout => ("Listeden kaldır", "Remove from list"),
    AddKeyboard => ("Klavye ekle", "Add keyboard"),
    Add => ("Ekle", "Add"),
    Cancel => ("İptal", "Cancel"),
    SearchLayouts => ("Ad veya KLID ile ara…", "Search by name or KLID…"),
    NoLayoutMatch => ("Eşleşen klavye düzeni yok", "No matching keyboard layout"),
}

/// Kalan süre metni: "~45 sn" / "~9 dk 16 sn" (En: "~45 s" / "~9 min 16 s").
pub fn remaining(secs: u64) -> String {
    let (m, s) = (secs / 60, secs % 60);
    let (mu, su) = match lang() {
        Lang::Tr => ("dk", "sn"),
        Lang::En => ("min", "s"),
    };
    if m == 0 {
        format!("~{s} {su}")
    } else {
        format!("~{m} {mu} {s} {su}")
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Mutex;
    pub(crate) static LOCK: Mutex<()> = Mutex::new(());

    #[test]
    fn every_key_has_both_languages() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for &k in ALL {
            set_lang(Lang::Tr);
            assert!(!t(k).is_empty(), "{k:?} tr");
            set_lang(Lang::En);
            assert!(!t(k).is_empty(), "{k:?} en");
        }
        set_lang(Lang::Tr);
    }
    #[test]
    fn remaining_formats() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_lang(Lang::Tr);
        assert_eq!(remaining(45), "~45 sn");
        assert_eq!(remaining(556), "~9 dk 16 sn");
        set_lang(Lang::En);
        assert_eq!(remaining(45), "~45 s");
        assert_eq!(remaining(556), "~9 min 16 s");
        set_lang(Lang::Tr);
    }
    #[test]
    fn layout_load_failed_exact_copy() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set_lang(Lang::Tr);
        assert_eq!(t(K::LayoutLoadFailed), "Seçili klavye düzeni yüklenemedi");
        set_lang(Lang::En);
        assert_eq!(t(K::LayoutLoadFailed), "The selected keyboard layout could not be loaded");
        set_lang(Lang::Tr);
    }
    #[test]
    fn lang_keys_round_trip() {
        for l in [Lang::Tr, Lang::En] {
            assert_eq!(Lang::from_key(l.key()), Some(l));
        }
        assert_eq!(Lang::from_key("de"), None);
    }
}
