//! TR/EN metin tablosu ve dil seçimi.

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

/// İlk açılış dili: Windows arayüz dili desteklenen dillerdense o, değilse İngilizce.
pub fn system_lang() -> Lang {
    // SAFETY: argümansız sorgu.
    let id = unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() };
    lang_for_langid(id)
}

/// LANGID'in birincil dilini (alt 10 bit) desteklenen dile eşler; bilinmeyen -> En.
fn lang_for_langid(id: u16) -> Lang {
    match id & 0x3FF {
        0x1F => Lang::Tr, // LANG_TURKISH
        _ => Lang::En,    // LANG_ENGLISH ve listede olmayan her dil
    }
}

#[cfg(test)]
mod system_lang_tests {
    use super::*;

    #[test]
    fn supported_ui_languages_are_kept_others_fall_back_to_english() {
        assert_eq!(lang_for_langid(0x041F), Lang::Tr); // tr-TR
        assert_eq!(lang_for_langid(0x0409), Lang::En); // en-US
        assert_eq!(lang_for_langid(0x0809), Lang::En); // en-GB
        assert_eq!(lang_for_langid(0x0407), Lang::En); // de-DE: listede yok
        assert_eq!(lang_for_langid(0x0411), Lang::En); // ja-JP: listede yok
    }
}

/// K, ALL ve t aynı listeden üretilir; bir dil unutulamaz.
macro_rules! texts {
    ($($k:ident => ($tr:expr, $en:expr)),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub enum K { $($k),* }
        #[cfg(test)]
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
    Paused => ("Duraklatıldı", "Paused"),
    LayoutLoadFailed => ("Seçili klavye düzeni yüklenemedi", "The selected keyboard layout could not be loaded"),
    Cancelled => ("İşlem durduruldu.", "Stopped."),
    PausedByRequest => ("Duraklatıldı.", "Paused."),
    PausedByInput => ("Klavye/fare kullanıldı, duraklatıldı.", "Keyboard/mouse used, paused."),
    PausedByFocus => ("Odak değişti, duraklatıldı.", "Focus changed, paused."),
    ClipboardEmpty => ("Panoda yazılacak metin yok.", "There is no text on the clipboard."),
    Undo => ("Geri al", "Undo"),
    // Tepsi
    TrayShow => ("Göster", "Show"),
    TrayClipboard => ("Panodan yaz", "Type clipboard"),
    TrayQuit => ("Çıkış", "Quit"),
    // Kısayollar (Ayarlar)
    SecShortcuts => ("KISAYOLLAR", "SHORTCUTS"),
    ShortcutStop => ("Durdur:", "Stop:"),
    ShortcutPause => ("Duraklat / devam:", "Pause / resume:"),
    ShortcutClipboard => ("Panodan yaz:", "Type clipboard:"),
    PressKey => ("Tuşa basın… (Esc iptal)", "Press a key… (Esc cancels)"),
    ShortcutTip => (
        "Değiştirmek için tıklayın. F1–F24 tek başına; harf, rakam ve Insert/Home/End/PageUp/PageDown Ctrl veya Alt ile birlikte kullanılabilir.",
        "Click to change. F1–F24 work alone; letters, digits and Insert/Home/End/PageUp/PageDown need Ctrl or Alt."
    ),
    ShortcutNeedsMod => ("Bu tuş Ctrl veya Alt ile birlikte kullanılmalı.", "This key needs Ctrl or Alt."),
    ResetShortcuts => ("Varsayılanlar", "Defaults"),
    CloseLabel => ("Kapatınca:", "On close:"),
    CloseQuit => ("Çık", "Quit"),
    CloseTray => ("Tepsiye küçült", "Minimize to tray"),
    CloseTooltip => (
        "Tepsiye küçült: pencereyi kapatınca uygulama sistem tepsisinde çalışmaya devam eder; kısayollar çalışır. Tepsi simgesine tıklayınca pencere açılır, sağ tık menüsünden çıkılır.",
        "Minimize to tray: closing the window keeps the app running in the system tray, so shortcuts keep working. Click the tray icon to open the window; quit from its right-click menu."
    ),
    Done => ("Yazma işlemi tamamlandı", "Typing finished"),
    NotifyLabel => ("Bitince bildir:", "Notify when done:"),
    NotifyTooltip => (
        "Açık: 10 saniyeden uzun süren bir yazma bitince Windows bildirimi gösterilir (sesli). Bildirime tıklayınca pencere açılır.",
        "On: when typing that took longer than 10 seconds finishes, a Windows notification is shown (with sound). Click it to open the window."
    ),
    // Ayarlar paneli
    Settings => ("Ayarlar", "Settings"),
    Close => ("Kapat", "Close"),
    // Hakkında penceresi
    About => ("Hakkında", "About"),
    AboutPurpose => (
        "Kopyala-yapıştırın çalışmadığı yerlere (uzak masaüstü, sanal makine konsolu, kısıtlı alanlar) metni klavyeden yazılıyormuş gibi tuş tuş gönderir.",
        "Sends text key by key, as if typed on the keyboard, into places where copy-paste does not work (remote desktop, VM consoles, restricted fields)."
    ),
    AboutDeveloper => ("Geliştirici", "Developer"),
    AboutContact => ("İletişim", "Contact"),
    AboutLicense => ("Lisans", "License"),
    AboutLicenseText => (
        "MIT Lisansı. Yazılım \"olduğu gibi\", hiçbir garanti olmaksızın sunulur; telif notu korunarak serbestçe kullanılabilir, değiştirilebilir ve dağıtılabilir.",
        "MIT License. The software is provided \"as is\", without warranty of any kind; it may be freely used, modified and distributed provided the copyright notice is kept."
    ),
    SecGeneral => ("GENEL", "GENERAL"),
    SecKeyboards => ("KLAVYELER", "KEYBOARDS"),
    LanguageLabel => ("Dil:", "Language:"),
    SpeedLimitLabel => ("Hız sınırı:", "Speed limit:"),
    ModeLabel => ("Mod:", "Mode:"),
    PaletteLabel => ("Renk:", "Color:"),
    FontLabel => ("Yazı boyutu:", "Text size:"),
    TabsLabel => ("Tab → boşluk:", "Tab → spaces:"),
    TabsOn => ("Açık", "On"),
    TabsOff => ("Kapalı", "Off"),
    TabsTooltip => (
        "Açık: metindeki Tab'lar 4 sütunluk hizaya göre boşluğa çevrilir; hedef editörün Tab ayarından bağımsız olarak görünüm korunur.\nKapalı: Tab tuşu gönderilir; girintiyi hedef editör belirler.",
        "On: tabs in the text are converted to spaces using 4-column stops, so the layout is kept regardless of the target editor's tab settings.\nOff: the Tab key is sent; the target editor decides the indent."
    ),
    ModeLight => ("Açık", "Light"),
    ModeDark => ("Koyu", "Dark"),
    ModeSystem => ("Sistem", "System"),
    PaletteCoral => ("Mercan", "Coral"),
    PaletteCrimson => ("Yakut", "Crimson"),
    PaletteRose => ("Gül", "Rose"),
    PalettePlum => ("Erik", "Plum"),
    PaletteViolet => ("Mor", "Violet"),
    PaletteIndigo => ("Çivit", "Indigo"),
    PaletteNavy => ("Lacivert", "Navy"),
    PaletteOcean => ("Okyanus", "Ocean"),
    PaletteSky => ("Gök", "Sky"),
    PaletteTeal => ("Turkuaz", "Teal"),
    PaletteForest => ("Orman", "Forest"),
    PaletteOlive => ("Zeytin", "Olive"),
    PaletteAmber => ("Kehribar", "Amber"),
    PaletteBrown => ("Kahve", "Brown"),
    PaletteGraphite => ("Grafit", "Graphite"),
    FontSmall => ("Küçük", "Small"),
    FontNormal => ("Normal", "Normal"),
    FontLarge => ("Büyük", "Large"),
    SpeedSlow => ("Yavaş", "Slow"),
    SpeedSafe => ("Güvenli", "Safe"),
    SpeedFast => ("Hızlı", "Fast"),
    SpeedTurbo => ("Turbo", "Turbo"),
    SpeedWarning => ("RDP'de karakter kaçabilir", "Characters may drop over RDP"),
    LastLayout => ("En az bir klavye kalmalı", "At least one keyboard must remain"),
    RemoveLayout => ("Listeden kaldır", "Remove from list"),
    AddKeyboard => ("Klavye ekle", "Add keyboard"),
    Add => ("Ekle", "Add"),
    Cancel => ("İptal", "Cancel"),
    SearchLayouts => ("Ad veya KLID ile ara…", "Search by name or KLID…"),
    NoLayoutMatch => ("Eşleşen klavye düzeni yok", "No matching keyboard layout"),
    // Ana ekran
    Speed => ("Hız", "Speed"),
    PerSec => ("/sn", "/s"),
    LinesUnit => ("satır", "lines"),
    CharsUnit => ("karakter", "characters"),
    ClearIndent => ("Kod girintisini temizle", "Clear code indent"),
    TargetKeyboard => ("Hedef klavye", "Target keyboard"),
    CheckUpdates => ("Güncellemeleri denetle", "Check for updates"),
    Checking => ("Denetleniyor…", "Checking…"),
    UpToDate => ("Güncel", "Up to date"),
    CheckFailed => ("Denetlenemedi", "Check failed"),
    UpdateBtn => ("Güncelle", "Update"),
    Run => ("Çalıştır", "Run"),
    StopBtn => ("Durdur", "Stop"),
    PauseBtn => ("Duraklat", "Pause"),
    ResumeBtn => ("Devam", "Resume"),
    ClearText => ("Metni temizle", "Clear text"),
    Placeholder => (
        "Yazdırılacak metni buraya girin. Satırlar ve özel karakterler korunur.",
        "Enter the text to type here. Lines and special characters are preserved."
    ),
    IndentTooltip => (
        "Kod editörlerinin Enter sonrası eklediği otomatik girintiyi siler (her satırda Shift+Home, Delete).\nDüz metin yazarken kapatmak satır başına zaman kazandırır.",
        "Removes the automatic indent code editors add after Enter (Shift+Home, Delete on every line).\nTurning it off for plain text saves time per line."
    ),
    LayoutTooltip => (
        "Yazılan makinenin (ör. RDP'deki uzak bilgisayarın) klavye düzeni.\nOtomatik: bu bilgisayarın düzeni. TR-Q: Türkçe Q. US-US: İngilizce (ABD).\nUzak makinenin düzeni bu bilgisayardan farklıysa seçin; aksi halde Türkçe harfler ve semboller yanlış çıkar.",
        "Keyboard layout of the machine being typed into (e.g. the remote computer over RDP).\nAutomatic: this computer's layout. TR-Q: Turkish Q. US-US: English (US).\nChoose it if the remote layout differs from this computer; otherwise Turkish letters and symbols come out wrong."
    ),
    // Durum satırı
    Ready => ("Hazır", "Ready"),
    CountdownStatus => ("Geri sayım", "Countdown"),
    UnitSec => ("sn", "s"),
    Stopping => ("Durduruluyor...", "Stopping..."),
    Closing => ("Kapatılıyor...", "Closing..."),
    AlreadyRunning => ("Bir yazma işlemi zaten devam ediyor.", "A typing job is already running."),
    EnterTextFirst => ("Önce yazılacak metni girin.", "Enter the text to type first."),
    TypingError => ("Yazma hatası", "Typing error"),
    Unexpected => ("Beklenmeyen hata", "Unexpected error"),
    WaitTypingUpdate => (
        "Güncellemek için önce yazma işleminin bitmesini bekleyin.",
        "Wait for typing to finish before updating."
    ),
    // Güncelleme akışı
    UpdateTitle => ("Güncelleme", "Update"),
    NewVersion => ("Yeni sürüm", "New version"),
    CurrentVersion => ("Şu anki sürüm", "Current version"),
    InstallQuestion => (
        "İndirilip kurulsun mu? Uygulama kapanıp yeni sürümle yeniden açılacak.",
        "Download and install? The app will close and reopen with the new version."
    ),
    ManualDownload => ("Yeni sürümü elle de indirebilirsiniz:", "You can also download the new version manually:"),
    Downloading => ("İndiriliyor", "Downloading"),
    Installing => ("Kuruluyor", "Installing"),
    InstallingAfterTyping => ("Kuruluyor… (yazma bitince)", "Installing… (when typing ends)"),
    ErrUpdateInfo => ("Güncelleme bilgisi alınamadı", "Could not fetch update info"),
    ErrDownload => ("İndirme başarısız", "Download failed"),
    ErrIncomplete => ("İndirilen dosya eksik, tekrar deneyin.", "The downloaded file is incomplete, try again."),
    ErrHash => (
        "İndirilen dosya doğrulanamadı (SHA-256 uyuşmuyor).",
        "The downloaded file could not be verified (SHA-256 mismatch)."
    ),
    ErrExeOnly => (
        "Otomatik kurulum yalnızca exe sürümünde çalışır.",
        "Automatic install only works with the exe version."
    ),
    ErrReplace => ("Uygulama dosyası değiştirilemedi", "Could not replace the application file"),
    ErrWritePerm => ("Klasöre yazma izni olmayabilir.", "You may not have write permission to the folder."),
    ErrPlace => ("Yeni sürüm yerleştirilemedi", "Could not put the new version in place"),
    SendFailed => ("Windows klavye girdisi gönderilemedi.", "Could not send Windows keyboard input."),
    ErrLaunch => ("Yeni sürüm başlatılamadı", "Could not start the new version"),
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

/// Bitiş bildirimi: "1250 karakter yazıldı (3 dk 12 sn)."
pub fn notify_body(chars: usize, secs: u64) -> String {
    let dur = remaining(secs);
    let dur = dur.trim_start_matches('~');
    match lang() {
        Lang::Tr => format!("{chars} karakter yazıldı ({dur})."),
        Lang::En => format!("{chars} characters typed ({dur})."),
    }
}

/// Girdi gönderilemedi, hata kodlu.
pub fn send_failed_with_code(code: i32) -> String {
    match lang() {
        Lang::Tr => format!("Windows klavye girdisi gönderilemedi. Hata kodu: {code}"),
        Lang::En => format!("Could not send Windows keyboard input. Error code: {code}"),
    }
}

/// Kurulum durumu: "Kuruluyor…".
pub fn installing_text() -> String {
    format!("{}…", t(K::Installing))
}

/// İndirme yüzdesi: "%45" / "45%".
pub fn percent(p: u64) -> String {
    match lang() {
        Lang::Tr => format!("%{p}"),
        Lang::En => format!("{p}%"),
    }
}

/// Duraklatılmış durum satırının sonu: "Devam için F9." / "Press F9 to resume."
pub fn resume_hint(label: &str) -> String {
    match lang() {
        Lang::Tr => format!("Devam için {label}."),
        Lang::En => format!("Press {label} to resume."),
    }
}

/// Kısayol ipucu: "F9 duraklat · F10 durdur" / duraklatılmışken "F9 devam · …".
pub fn keys_hint(paused: bool, pause: &str, stop: &str) -> String {
    match (lang(), paused) {
        (Lang::Tr, false) => format!("{pause} duraklat · {stop} durdur"),
        (Lang::Tr, true) => format!("{pause} devam · {stop} durdur"),
        (Lang::En, false) => format!("{pause} pause · {stop} stop"),
        (Lang::En, true) => format!("{pause} resume · {stop} stop"),
    }
}

/// Kısayol başka eylemde kullanılıyor uyarısı.
pub fn shortcut_taken(action: &str) -> String {
    match lang() {
        Lang::Tr => format!(
            "Bu kısayol zaten kullanılıyor: {}",
            action.trim_end_matches(':')
        ),
        Lang::En => format!("Already used by: {}", action.trim_end_matches(':')),
    }
}

/// Güncel sürüm ipucu.
pub fn up_to_date_tip(version: &str) -> String {
    match lang() {
        Lang::Tr => format!("Bu sürüm (v{version}) en günceli."),
        Lang::En => format!("This version (v{version}) is the latest."),
    }
}

/// Yeni sürüm düğmesi ipucu.
pub fn update_ready_tip(new: &str, current: &str) -> String {
    match lang() {
        Lang::Tr => {
            format!("Yeni sürüm hazır: v{new} (şu an v{current}). İndirip kurmak için tıklayın.")
        }
        Lang::En => format!(
            "New version ready: v{new} (currently v{current}). Click to download and install."
        ),
    }
}

/// Kısayol başka uygulamada kullanılıyor uyarısı.
pub fn hotkey_in_use(label: &str) -> String {
    match lang() {
        Lang::Tr => format!("Uyarı: {label} kısayolu başka bir uygulama tarafından kullanılıyor."),
        Lang::En => {
            format!("Warning: the {label} shortcut is already used by another application.")
        }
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
        assert_eq!(
            t(K::LayoutLoadFailed),
            "The selected keyboard layout could not be loaded"
        );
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
