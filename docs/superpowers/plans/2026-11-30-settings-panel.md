# Ayarlar Paneli Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Başlıkta dişli düğmesiyle açılan Ayarlar paneli (Tema, Klavyeler, Yazma hızı sınırı, Dil) ve ilerleme kartında gerçekçi "Tahmini kalan" süre.

**Architecture:** Yeni `i18n.rs` (TR/EN metin tablosu, global dil), `settings.rs` yeni alanlarla genişler, `theme.rs` sabit renklerden çalışma zamanı `Colors` yapısına geçer, yeni `ui/settings_panel.rs` egui `Modal` ile paneli ve "Klavye ekle" penceresini çizer. Yazma iş parçacığı kalan süreyi önceden hesaplanmış bir tablodan okuyup `Progress` olayıyla gönderir.

**Tech Stack:** Rust 2021, eframe/egui 0.37, windows 0.62, winreg 0.56.

**Spec:** `docs/superpowers/specs/2026-11-30-settings-panel-design.md`

## Global Constraints

- Ana ekran yerleşimi değişmez; başlığa yalnızca dişli düğmesi eklenir (en sağda, yenile düğmesinin sağında).
- Yazma zamanlaması her zaman `SAFE_PROFILE` (key_hold 12 ms, line_break_extra 150 ms, burst 50/100 ms, word_break_extra 80 ms). Hız sınırı yalnızca kaydırıcı üst sınırıdır.
- Hız sınırları: Yavaş 15, Güvenli 40 (varsayılan), Hızlı 60, Turbo 80. Hızlı/Turbo uyarısı: TR "RDP'de karakter kaçabilir" / EN "Characters may drop over RDP".
- Kayıt defteri: `Software\Coraspirin\AutoWriter`, tüm yeni değerler REG_SZ: `theme_mode` (`light|dark|system`), `palette` (`coral|ocean|forest|violet|graphite`), `editor_font` (`small|normal|large`), `custom_layouts` (`KLID=Ad;KLID=Ad`), `speed_limit` (`slow|safe|fast|turbo`), `language` (`tr|en`). Bozuk değer varsayılana düşer.
- Varsayılanlar: Açık mod, Mercan, Normal yazı (14 pt), Güvenli; dil = Windows arayüz dili Türkçe ise `tr`, değilse `en`.
- Editör yazı boyutu: Küçük 12.5 / Normal 14 / Büyük 16 — yalnızca metin alanı.
- Mercan + Açık mod, bugünkü `theme.rs` renkleriyle birebir aynı.
- Kalan süre metni: TR "Tahmini kalan: ~45 sn · F10 durdurur", "Tahmini kalan: ~9 dk 16 sn · F10 durdurur"; EN "Est. remaining: ~45 s · F10 stops", "Est. remaining: ~9 min 16 s · F10 stops".
- Düzen yüklenemezse hiç tuş gönderilmez; hata: TR "Seçili klavye düzeni yüklenemedi" / EN "The selected keyboard layout could not be loaded".
- Panel açıkken/yazma sürerken: `flow.is_busy()` iken dişli devre dışı. Kaydet düğmesi yok; her değişiklik `Action::SettingsChanged` ile anında kaydedilir.
- Yeni dış crate yok (yalnızca `windows` özelliği eklenebilir: `Win32_Globalization`).

## Review Focus

1. Eski kullanıcının kayıt defterinde yeni değerler hiç yok → açılış bugünkü gibi görünür (Mercan/Açık/Güvenli), `cps` korunur. (Task 2 testi)
2. `speed_limit=slow` ve kayıtlı `cps=35` → yüklemede `cps=15`; kaydırıcı 15'i aşamaz. (Task 2 testi)
3. Seçili özel düzen silindi veya `custom_layouts` bozuk → `target_layout` "auto"ya düşer, uygulama açılır. (Task 2 testi)
4. Düzen adı `;` içeriyor → kayıt/okuma sonrası liste bozulmaz. (Task 2 testi)
5. Dil İngilizceyken yazma iş parçacığından gelen mesajlar (iptal, odak kaybı, düzen hatası) İngilizce. (Task 1 + Task 4 testi)

---

### Task 1: i18n modülü

**Files:**
- Create: `src/i18n.rs`
- Modify: `src/main.rs` (mod bildirimi), `Cargo.toml` (`windows` özelliklerine `"Win32_Globalization"`)

**Interfaces:**
- Produces:
  - `#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum Lang { Tr, En }` + `Lang::key(self) -> &'static str` (`"tr"|"en"`), `Lang::from_key(&str) -> Option<Lang>`
  - `pub fn set_lang(l: Lang)`, `pub fn lang() -> Lang` (global `AtomicU8`; iş parçacıkları arası)
  - `pub fn system_lang() -> Lang` — `GetUserDefaultUILanguage() & 0x3FF == 0x1F` ise `Tr`
  - `#[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum K { ... }`, `pub const ALL: &[K]`, `pub fn t(k: K) -> &'static str`
  - `pub fn remaining(secs: u64) -> String` — "~45 sn" / "~9 dk 16 sn" / "~45 s" / "~9 min 16 s" (ön ek ve F10 kısmı yok)

- [ ] **Step 1: Write the failing tests** (`i18n.rs` içinde `#[cfg(test)]`)

```rust
#[test] fn every_key_has_both_languages() {
    for &k in ALL { set_lang(Lang::Tr); assert!(!t(k).is_empty(), "{k:?} tr");
                    set_lang(Lang::En); assert!(!t(k).is_empty(), "{k:?} en"); }
    set_lang(Lang::Tr);
}
#[test] fn remaining_formats() {
    set_lang(Lang::Tr); assert_eq!(remaining(45), "~45 sn"); assert_eq!(remaining(556), "~9 dk 16 sn");
    set_lang(Lang::En); assert_eq!(remaining(45), "~45 s");  assert_eq!(remaining(556), "~9 min 16 s");
    set_lang(Lang::Tr);
}
#[test] fn lang_keys_round_trip() {
    for l in [Lang::Tr, Lang::En] { assert_eq!(Lang::from_key(l.key()), Some(l)); }
    assert_eq!(Lang::from_key("de"), None);
}
```
Global dil değiştiren testler bir `static LOCK: Mutex<()>` ile sıralanır.

- [ ] **Step 2: Run** `cargo test i18n` → FAIL (modül yok).

- [ ] **Step 3: Implement.** Anahtarlar tek bir `macro_rules!` ile tanımlanır; böylece `K`, `ALL` ve `t` aynı listeden üretilir ve bir dil unutulamaz:

```rust
macro_rules! texts {
    ($($k:ident => ($tr:expr, $en:expr)),* $(,)?) => {
        #[derive(Clone, Copy, PartialEq, Eq, Debug)] pub enum K { $($k),* }
        pub const ALL: &[K] = &[$(K::$k),*];
        pub fn t(k: K) -> &'static str { match (k, lang()) { $((K::$k, Lang::Tr) => $tr, (K::$k, Lang::En) => $en,)* } }
    };
}
```
Bu görevde yalnızca şimdilik gereken anahtarlar girilir: `EstRemaining` ("Tahmini kalan" / "Est. remaining"), `F10Stops` ("F10 durdurur" / "F10 stops"), `LayoutLoadFailed`, `Cancelled` ("İşlem durduruldu." / "Stopped."), `FocusLost` ("Odak değişti, yazma durduruldu." / "Focus changed, typing stopped."), `Done` ("Yazma işlemi tamamlandı" / "Typing finished"). Sonraki görevler kendi anahtarlarını bu makroya ekler.

- [ ] **Step 4: Run** `cargo test i18n` → PASS.

- [ ] **Step 5: Commit** `git commit -m "feat(i18n): TR/EN metin tablosu ve dil seçimi"`

---

### Task 2: Ayar modeli ve kayıt defteri

**Files:**
- Modify: `src/settings.rs`, `src/config.rs`

**Interfaces:**
- Consumes: `i18n::{Lang, system_lang}`
- Produces (hepsi `settings.rs`, `Copy` enum'lar `key()`/`from_key()` ile):
  - `enum ThemeMode { Light, Dark, System }` (`light|dark|system`)
  - `enum PaletteId { Coral, Ocean, Forest, Violet, Graphite }` + `PaletteId::ALL: [PaletteId; 5]`
  - `enum FontSize { Small, Normal, Large }` + `fn points(self) -> f32` (12.5 / 14.0 / 16.0)
  - `enum SpeedLimit { Slow, Safe, Fast, Turbo }` + `fn max_cps(self) -> u32` (15/40/60/80) + `ALL`
  - `#[derive(Clone, Debug, PartialEq, Eq)] pub struct CustomLayout { pub klid: String, pub name: String }`
  - `Settings` yeni alanlar: `theme_mode, palette, editor_font, speed_limit, language: Lang, custom_layouts: Vec<CustomLayout>`
  - `pub fn klid_for(&self, key: &str) -> Option<String>` — sabit anahtar veya özel KLID; "auto" → `None`
  - `pub fn set_speed_limit(&mut self, l: SpeedLimit)` — sınırı yazar, `cps = cps.min(l.max_cps())`
  - `pub fn remove_layout(&mut self, klid: &str)` — siler; seçiliyse `target_layout = "auto"`
- `config.rs`: `TARGET_LAYOUTS` etiket sütunu kalkar → `&[(&str, Option<&str>)]`; etiketler i18n'de (`LayoutAuto` "Otomatik"/"Automatic"; "TR-Q", "US-US" sabit metin).

- [ ] **Step 1: Write the failing tests** (mevcut test düzeniyle, `TEST_PATH`):
  - `missing_new_values_give_defaults`: boş anahtar → `theme_mode==Light, palette==Coral, editor_font==Normal, speed_limit==Safe, custom_layouts.is_empty(), language==system_lang()`.
  - `cps_is_clamped_by_speed_limit`: `cps="35"`, `speed_limit="slow"` → `cps==15`; `speed_limit="turbo"`, `cps="99"` → `cps==80`.
  - `custom_layouts_round_trip`: `[{00000407,"Almanca"},{0001041F,"Türkçe F"}]` kaydet/oku eşit; ham değer `"00000407=Almanca;0001041F=Türkçe F"`.
  - `semicolon_in_name_is_replaced`: ad `"A;B"` → okunan ad `"A,B"`, liste uzunluğu 1.
  - `garbage_custom_layouts_are_skipped`: `"xx;=Ad;00000407=Almanca;"` → yalnız `00000407` kalır (KLID 8 onaltılık hane olmalı).
  - `target_layout_may_be_custom_klid`: `custom_layouts="00000407=Almanca"`, `target_layout="00000407"` → korunur; `target_layout="00000408"` → `"auto"`.
  - `set_speed_limit_lowers_cps` ve `remove_selected_layout_resets_to_auto` (saf, kayıt defteri yok).
  - `klid_for`: `"auto"→None`, `"tr_q"→Some("0000041F")`, özel → kendi KLID'i.
  - Mevcut `defaults()` yardımcı ve testleri yeni alanlarla güncellenir; `cps: 40` beklentisi `reg_sz_values_are_clamped_and_validated` içinde aynı kalır (varsayılan sınır Güvenli).

- [ ] **Step 2: Run** `cargo test settings` → FAIL.

- [ ] **Step 3: Implement.** `load_from` sırası: önce `speed_limit`, sonra `cps` bu sınıra göre kırpılır; önce `custom_layouts`, sonra `target_layout` birleşik listeye göre doğrulanır. `language` yoksa `system_lang()`. `save_to` tüm alanları yazar; ad içindeki `;` → `,`.

- [ ] **Step 4: Run** `cargo test settings` → PASS; `cargo build` derlenir (editor/app'teki `TARGET_LAYOUTS` kullanımları yeni biçime uyarlanır, davranış aynı).

- [ ] **Step 5: Commit** `git commit -m "feat(settings): tema, palet, yazı boyutu, hız sınırı, dil ve özel klavyeler"`

---

### Task 3: Klavye düzeni yükleme hatası ve Windows düzen listesi

**Files:**
- Modify: `src/win/layout.rs`

**Interfaces:**
- Produces:
  - `ActiveLayout::acquire(klid: Option<&str>) -> Result<ActiveLayout, LayoutLoadError>` (`pub struct LayoutLoadError;`). `None` → her zaman `Ok` (geçerli düzen). KLID yüklenemez veya geçersiz HKL → `Err`.
  - `pub fn available_layouts() -> Vec<CustomLayout>` — `HKLM\SYSTEM\CurrentControlSet\Control\Keyboard Layouts` alt anahtarları; ad: `Layout Display Name` → `SHLoadIndirectString` (`windows::Win32::UI::Shell`), olmazsa `Layout Text`, o da yoksa KLID. Ada göre sıralı.

- [ ] **Step 1: Write the failing tests**
  - `unknown_klid_fails`: `ActiveLayout::acquire(Some("DEADBEEF")).is_err()`.
  - `none_is_current_layout`: `acquire(None).is_ok()`.
  - `available_layouts_contains_us_and_tr`: KLID listesinde `00000409` ve `0000041F` var; hiçbir ad boş değil.
  - Mevcut testler `.unwrap()` ile güncellenir.

- [ ] **Step 2: Run** `cargo test layout` → FAIL.
- [ ] **Step 3: Implement** (mevcut "yüklenemezse yerel düzenle devam" kolu `Err` döner).
- [ ] **Step 4: Run** `cargo test layout` → PASS.
- [ ] **Step 5: Commit** `git commit -m "feat(layout): yüklenemeyen düzen hata verir; Windows düzen listesi"`

---

### Task 4: Yazma motoru — tahmini süre, KLID ve çevrilmiş mesajlar

**Files:**
- Modify: `src/typing.rs`, `src/app.rs` (`start_typing`, `poll_typing`)

**Interfaces:**
- Consumes: `ActiveLayout::acquire -> Result`, `i18n::{t, K}`
- Produces:
  - `pub fn remaining_table(text: &str, cps: u32, profile: &TypingProfile, clear_auto_indent: bool, dead_keys: &HashSet<char>) -> Vec<Duration>` — uzunluk `n+1`; `table[i]` = `i` karakter yazılmışken kalan süre; `table[n] == 0`.
  - `TypingEvent::Progress { done: usize, total: usize, remaining: Duration }`
  - `run_typing(text: String, layout_klid: Option<String>, ...)` (önceden `Option<&'static str>`)

- [ ] **Step 1: Write the failing tests**
  - `remaining_table_plain_text`: profil `key_hold=0`, ekstralar 0, burst 0, `cps=10`, metin `"abc"` → `[300ms, 200ms, 100ms, 0]`.
  - `remaining_table_key_hold_dominates`: `SAFE_PROFILE`, `cps=80`, `"aaaa"` (boşluk/enter yok) → `table[0] == 50ms` (aralık 12.5 ms > 12 ms basış → 4 × 12.5 ms); `cps=200` → `table[0] == 48ms` (4 × 12 ms).
  - `remaining_table_counts_pauses`: `SAFE_PROFILE`, `cps=40`, `clear_auto_indent=true`, `"ab cd\nx"` → beklenen değeri adımdaki formülle elle hesapla ve sabit olarak yaz.
  - `remaining_table_burst`: burst 50 → 50 karakterlik metinde son karaktere `burst_pause` eklenir.
  - `messages_follow_language`: `set_lang(En)`; iptal edilen yazmanın `Finished.message == "Stopped."` (mevcut test altyapısıyla `type_text` + iptal).
  - `layout_failure_sends_no_keys`: `run_typing("abc", Some("DEADBEEF".into()), ...)` → `Finished { ok: false, cancelled: false, message: t(K::LayoutLoadFailed) }` ve öncesinde hiç `Progress` yok.

- [ ] **Step 2: Run** `cargo test typing` → FAIL.

- [ ] **Step 3: Implement `remaining_table`** — `type_loop`'un çizelgesini taklit eder; `interval = 1/cps`, `hold = key_hold`, `prev` önceki karakter. Her karakter `i` (index = i+1) için:
  - `pre` = `'\n'` ve önceki boşluk değilse `word_break_extra`, değilse 0
  - `keys` = `'\n'`: clear ise 3 değilse 1; ölü tuş: 2; diğer: 1
  - `inline` = `'\n'` ve clear ise `word_break_extra`, değilse 0
  - `extra` = `'\n'`→`line_break_extra`; `index % burst == 0`→ `+burst_pause`; `' '` ve önceki boşluk değilse `+word_break_extra`
  - `cost_i = pre + max(interval, keys*hold + inline) + extra`; tablo sondan önek toplamıyla doldurulur (`table[i] = Σ cost_{i..n}`).
  Tablo `run_inner` içinde `detect_dead_keys` sonrasında bir kez hesaplanır; `Progress` gönderilirken `remaining = table[done]`. Düzen hatası `TypingError::Failed(t(K::LayoutLoadFailed).into())`. `MSG_*` sabitleri `t(K::...)` olur. `app.rs`: KLID `self.settings.klid_for(&self.settings.target_layout)`; `set_progress(done, total, remaining)`.

- [ ] **Step 4: Run** `cargo test` → PASS.
- [ ] **Step 5: Commit** `git commit -m "feat(typing): beklemeleri hesaba katan tahmini süre; düzen hatasında yazma durur"`

---

### Task 5: İlerleme kartı metni ve vurgu rengi

**Files:**
- Modify: `src/ui/overlay.rs`, `src/app.rs`

**Interfaces:**
- Consumes: `TypingEvent::Progress.remaining`, `i18n::{t, K, remaining}`
- Produces: `Overlay::show_progress(&self, done: usize, total: usize, remaining: Duration)`; `Overlay::set_accent(&self, rgb: [u8; 3])` (çubuk dolgusu; varsayılan `d04c36`). Geri sayım başlığı/`PROGRESS_TITLE` da i18n'e (`CountdownTitle` "Yazma başlayacak"/"Typing starts in", `Typing` "Yazılıyor"/"Typing").

- [ ] **Step 1: Test** — `formats_remaining_time` şu fonksiyonu test edecek şekilde değişir: `fn hint_text(secs: u64) -> String`; TR: `hint_text(45) == "Tahmini kalan: ~45 sn · F10 durdurur"`, `hint_text(556) == "Tahmini kalan: ~9 dk 16 sn · F10 durdurur"`; EN: `"Est. remaining: ~45 s · F10 stops"`.
- [ ] **Step 2: Run** `cargo test overlay` → FAIL.
- [ ] **Step 3: Implement** (`format_remaining` kalkar; kalan saniye `remaining.as_secs_f64().ceil()`).
- [ ] **Step 4: Run** `cargo test overlay` → PASS.
- [ ] **Step 5: Commit** `git commit -m "feat(overlay): tahmini kalan süre etiketi"`

---

### Task 6: Çalışma zamanı tema (mod, palet, yazı boyutu)

**Files:**
- Modify: `src/ui/theme.rs`, `src/ui/editor.rs` (tüm `theme::SABIT` kullanımları), `src/app.rs` (`theme::apply` çağrısı)

**Interfaces:**
- Consumes: `ThemeMode`, `PaletteId`, `FontSize`
- Produces:
  - `#[derive(Clone, Copy)] pub struct Colors { primary, primary_hover, primary_tint, selection, bg, card, border, card_border, divider, muted, dark_text, text, warning, error, disabled_fill, update_fill, update_border, update_text, update_busy_fill, update_busy_border, update_busy_text: Color32 }`
  - `pub fn colors_for(p: PaletteId, dark: bool) -> Colors`
  - `pub fn colors(ctx: &egui::Context) -> Colors` — `ctx.theme() == Theme::Dark`'a göre, kayıtlı palet `ctx.data` içinde
  - `pub fn apply(ctx: &egui::Context, mode: ThemeMode, palette: PaletteId)` — her iki egui temasının stilini kurar, `ctx.set_theme(ThemePreference::{Light,Dark,System})`; fontlar yalnızca ilk çağrıda yüklenir
  - `pub fn accent_rgb(p: PaletteId) -> [u8; 3]` (overlay için)

- [ ] **Step 1: Tests**
  - `coral_light_matches_previous_constants`: `colors_for(Coral, false)` her alanı bugünkü sabitlerle (`PRIMARY = d04c36`, `BG = f6f4f3`, ... `UPDATE_BUSY_TEXT = 92400e`) eşit.
  - `dark_text_contrasts_with_card`: her palet için koyu modda `text` ve `card` parlaklık farkı > 120 (0–255 luma).
  - `palettes_have_distinct_primary`: 5 paletin `primary` değerleri farklı.
- [ ] **Step 2: Run** `cargo test theme` → FAIL.
- [ ] **Step 3: Implement.** Önerilen ana renkler (açık / koyu): Mercan `d04c36`/`e8705c`, Okyanus `1f6fb2`/`5aa0e0`, Orman `2f7d4f`/`5fb383`, Mor `7046c2`/`a283e6`, Grafit `4a5260`/`a3acb9`. Koyu nötrler: bg `1c1a19`, card `262322`, border `3a3533`, text `ece6e4`, muted `a39894`. Editör metin alanı `FontSize::points()` ile `FontId` alır. Editör tüm renkleri `theme::colors(ui.ctx())` üzerinden okur.
- [ ] **Step 4: Run** `cargo test` → PASS; `cargo run` ile varsayılan görünüm eskisiyle aynı (göz kontrolü).
- [ ] **Step 5: Commit** `git commit -m "feat(theme): açık/koyu/sistem modu, 5 renk paleti, editör yazı boyutu"`

---

### Task 7: Ayarlar paneli ve "Klavye ekle"

**Files:**
- Create: `src/ui/settings_panel.rs`
- Modify: `src/ui/mod.rs`, `src/ui/icons.rs` (`pub fn gear(painter: &Painter, rect: Rect, color: Color32)`), `src/ui/editor.rs` (başlık dişlisi, `layout_combo` birleşik liste, kaydırıcı `..=settings.speed_limit.max_cps()`), `src/app.rs`

**Interfaces:**
- Consumes: Task 2 ayar API'si, `available_layouts()`, `theme::{apply, colors, accent_rgb}`, `Overlay::set_accent`, `i18n`
- Produces:
  - `Action::OpenSettings`; `AutoWriterApp.settings_open: bool`
  - `pub struct PanelState { add_open: bool, query: String, layouts: Option<Vec<CustomLayout>>, picked: Option<String> }` (`Default`)
  - `pub fn show(ctx: &egui::Context, settings: &mut Settings, state: &mut PanelState) -> PanelResult` — `pub struct PanelResult { pub changed: bool, pub close: bool }`
  - `pub fn filter_layouts<'a>(all: &'a [CustomLayout], query: &str, exclude: &[String]) -> Vec<&'a CustomLayout>` — ad ve KLID içinde, Türkçe dahil büyük/küçük harf duyarsız (`to_lowercase` + `İ/I→i`, `ı→i` normalize), `exclude` KLID'leri (sabitler + eklenmişler) elenir.

- [ ] **Step 1: Test** `filter_layouts`: `"alm"` → "Almanca", "İsviçre Almancası"; `"ALM"` aynı; `"turk"` "Türkçe F"yi bulur (ü→u normalize); `"0407"` KLID ile bulur; `exclude` içindeki KLID dönmez.
- [ ] **Step 2: Run** `cargo test settings_panel` → FAIL.
- [ ] **Step 3: Implement.**
  - Başlık: right_to_left düzende ilk eklenen en sağda olur → önce dişli (`icon_button(ui, !busy, icons::gear)`, ipucu `K::Settings`), sonra yenile, sonra güncelleme alanı.
  - Panel: `egui::Modal`, genişlik ~440, içerik `ScrollArea::vertical`; başlıkta ✕; Esc kapatır. Bölüm sırası ve görünüm spec'teki çizimle aynı. Mod/palet/yazı/hız/dil seçimleri seçili-düğme grubu (`selectable_label`), palet seçimleri renk dairesi + ad.
  - Hız uyarısı yalnız Hızlı/Turbo seçiliyken, `warning` renginde.
  - Klavye listesi: sabitler tek satır soluk metin; eklenenler ad + ✕ (`remove_layout`).
  - "Klavye ekle" ikinci `Modal`: açılınca `available_layouts()` bir kez okunur (`state.layouts`), arama kutusu odaklı, liste `filter_layouts`, tek tık seçer, çift tık veya Ekle ekler (sona), İptal kapatır.
  - Herhangi bir değişiklikte `changed = true` → app `Action::SettingsChanged` yolu (kaydet) + tema/dil/accent yeniden uygulanır (`theme::apply`, `i18n::set_lang`, `overlay.set_accent`). Açılışta da aynı üçü kayıtlı ayarlarla uygulanır.
  - Busy olunca panel açıksa kapanır (geri sayım yalnız Idle'dan başlar; modal arka planı zaten tıklanamaz).
- [ ] **Step 4: Run** `cargo test` → PASS; `cargo run`: panel açılır/kapanır, her bölüm çalışır, "Almanca" eklenince ana ekrandaki Hedef klavye listesinde görünür, Yavaş seçilince kaydırıcı 15'te biter.
- [ ] **Step 5: Commit** `git commit -m "feat(ui): ayarlar paneli ve klavye ekleme"`

---

### Task 8: Kalan tüm arayüz metinlerinin çevirisi

**Files:**
- Modify: `src/ui/editor.rs`, `src/ui/settings_panel.rs`, `src/app.rs`, `src/flow.rs`, `src/updater.rs` (kullanıcıya görünen metinler), `src/i18n.rs`

**Interfaces:**
- Consumes: `i18n::{t, K}`
- Produces: yeni `K` anahtarları; dışa yeni API yok.

- [ ] **Step 1: Envanter.** `grep -n '"' src/**/*.rs` ile kullanıcıya görünen her metni listele (durum satırı, ipuçları, yer tutucu, düğmeler, ileti kutuları, güncelleme durumları, flow mesajları). Çevrilmeyenler: `APP_NAME`, `WINDOW_TITLE`, "coraspirin", "TR-Q", "US-US", "F10", günlük/teknik metinler.
- [ ] **Step 2: Test** — `every_key_has_both_languages` yeni anahtarları kapsar (makro sayesinde otomatik); ek olarak `flow.rs` testlerinde `MSG_READY` karşılaştırmaları `t(K::Ready)` ile yapılır ve `set_lang(En)` ile bir test "Ready" döndüğünü doğrular.
- [ ] **Step 3: Implement** — her metni `t(K::...)` / biçimli olanları `i18n` yardımcılarıyla değiştir. `flow.status` içinde saklanan metinler dil değişince bir sonraki durum güncellemesinde yenilenir (anında çeviri gerekmez).
- [ ] **Step 4: Run** `cargo test` → PASS; `cargo build --release` uyarısız; `cargo run` ile English seç → ana ekran, panel, ileti kutusu, ilerleme kartı İngilizce.
- [ ] **Step 5: Commit** `git commit -m "feat(i18n): tüm arayüz metinleri Türkçe/İngilizce"`

---

### Task 9: Elle doğrulama ve sürüm

- [ ] `cargo test` ve `cargo build --release` temiz.
- [ ] Elle: eski kayıt defteri değerleriyle açılış (görünüm aynı); Koyu + her palet okunur; Sistem modu Windows temasını izler; yazı boyutu yalnız metin alanını büyütür; Almanca ekle → seç → Notepad'e yaz; ekleneni sil (seçiliyse Otomatik'e döner); geçersiz düzen (kayıt defterine `target_layout`'u var olmayan bir KLID'li özel düzen yaz) → yazma başlamaz, hata mesajı; Turbo + uyarı; ilerleme kartı "Tahmini kalan" ve gerçek süreye yakın (1000 karakterlik metinde ±%10).
- [ ] `Cargo.toml` sürümü `2.1.0`; commit `chore: v2.1.0`. Yayın (`gh release create`) kullanıcı onayıyla ayrı yapılır.
