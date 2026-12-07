//! Uygulama sabitleri.

use std::time::Duration;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub const GITHUB_REPO: &str = "coraspirin/AutoWriter";
/// Açılıştan sonraki ilk güncelleme denetimi.
pub const UPDATE_CHECK_DELAY: Duration = Duration::from_millis(3000);
/// Uygulama açık kaldıkça denetim aralığı (elle denetim sayacı sıfırlar).
pub const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(60 * 60);

pub const APP_NAME: &str = "Auto Writer";
pub const WINDOW_TITLE: &str = "Auto Writer";
pub const DEVELOPER: &str = "coraspirin";
pub const CONTACT_EMAIL: &str = "mucahiderdogan@gmail.com";

pub const WINDOW_MIN_WIDTH: f32 = 640.0;
pub const WINDOW_MIN_HEIGHT: f32 = 580.0;

pub const FOCUS_POLL: Duration = Duration::from_millis(250);
pub const COUNTDOWN_SECONDS: u32 = 4;

/// Yazma zamanlama ayarlari.
///
/// `key_hold`: tus bas/birak arasindaki bekleme (RDP icin gerekli).
/// `line_break_extra`: satir sonlarinda ek bekleme.
/// `burst_size` / `burst_pause`: her N karakterde kisa mola. 0 = kapali.
#[derive(Debug, Clone, Copy)]
pub struct TypingProfile {
    pub cps_default: u32,
    pub key_hold: Duration,
    pub line_break_extra: Duration,
    pub burst_size: usize,
    pub burst_pause: Duration,
    /// Kelimeyi bitiren boşluktan sonra ek bekleme. Notepad'in yazım denetimi /
    /// otomatik düzeltmesi kelime sonunda çalışır; araya giren tuşlar düşebilir
    /// ya da bozulabilir. Ardışık boşluklarda (hizalama) yalnızca ilkine uygulanır.
    pub word_break_extra: Duration,
}

/// Hiz karakter/saniye olarak ifade edilir.
pub const TYPE_CPS_MIN: u32 = 5;

pub const SAFE_PROFILE: TypingProfile = TypingProfile {
    cps_default: 25,
    key_hold: Duration::from_millis(12),
    line_break_extra: Duration::from_millis(150),
    burst_size: 50,
    burst_pause: Duration::from_millis(100),
    word_break_extra: Duration::from_millis(80),
};

/// Hedef klavye "Otomatik": bu bilgisayarin o anki duzeni kullanilir (klavye degil, secenek).
pub const TARGET_LAYOUT_AUTO: &str = "auto";
pub const TARGET_LAYOUT_DEFAULT: &str = TARGET_LAYOUT_AUTO;

/// Windows'un secili duzeni okunamazsa listeye konan duzen: (KLID, ad).
pub const FALLBACK_LAYOUT: (&str, &str) = ("00000409", "US");

/// Eski surumlerin sabit hedef anahtarlari: (anahtar, KLID, ad). Yuklemede KLID'e
/// cevrilir; duzen listede yoksa bu adla eklenir.
pub const LEGACY_LAYOUT_KEYS: &[(&str, &str, &str)] =
    &[("tr_q", "0000041F", "TR-Q"), ("us", "00000409", "US-US")];

/// Tab'lar bosluga cevrilirken (ayar acikken) kullanilan sekme genisligi.
pub const TAB_WIDTH: usize = 4;

/// Tab'lari yazmadan once bosluga cevir (kapaliyken Tab tusu gonderilir).
pub const EXPAND_TABS_DEFAULT: bool = true;

/// Uzun yazma bitince Windows bildirimi goster.
pub const NOTIFY_DONE_DEFAULT: bool = true;

/// Bu sureden kisa yazmalarda (pencereye donmeden biter) bildirim gosterilmez.
pub const NOTIFY_MIN_DURATION: std::time::Duration = std::time::Duration::from_secs(10);

/// Kod editorlerinin Enter sonrasi ekledigi otomatik girintiyi temizle.
pub const CLEAR_AUTO_INDENT_DEFAULT: bool = true;

/// Ilerleme bildirimleri en az bu aralikla gonderilir.
pub const PROGRESS_EMIT_INTERVAL: Duration = Duration::from_millis(50);
