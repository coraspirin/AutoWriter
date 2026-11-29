# Auto Writer — Rust ile yeniden yazım (v2.0.0)

## Context
Auto Writer bugün ~2.500 satır Python + PySide6, PyInstaller ile tek exe (~40-60 MB). Metni aktif pencereye
scan-code olarak "yazar" (özellikle tarayıcı tabanlı RDP için). Rust'a geçişin üç amacı (kullanıcı hepsini seçti):
1. **Yazma güvenilirliği** — GC/yorumlayıcı kaynaklı zamanlama sapması olmasın (Python'da `gc.disable()` yaması var).
2. **Exe boyutu / hız** — birkaç MB'lık, anında açılan exe; daha az AV yanlış alarmı.
3. **Bakım / öğrenme** — kod tabanı Rust'ta, okunaklı modüller.

**Kararlar (kullanıcı):** Arayüz **egui/eframe**. Geliştirme **aynı repoda ayrı dalda** (`rust-rewrite`); hazır olunca
main'e birleşir ve **v2.0.0** olarak aynı GitHub Releases'e yayınlanır → mevcut Python kullanıcıları kendi
güncelleyicileriyle Rust exe'ye geçer.

**Hedef:** Davranışta birebir eşdeğerlik (feature parity). Yeni özellik yok. Anti-hedef: RDP'de Python sürümünden
daha kötü yazan bir exe — o durumda yayın yapılmaz.

## Approaches (değerlendirilen)
- **egui/eframe (seçildi)** — saf Rust, ~4-6 MB, öğrenmesi kolay, stil serbest.
- Saf Win32 — en küçük ama çok boilerplate, stil zor.
- Slint — ek DSL + lisans koşulları. (Tauri elendi: UI HTML/JS olur, öğrenme hedefine ters.)

## Yapı
Python kodu dalda silinir (geçmişte kalır), kökte tek Cargo crate:
```
Cargo.toml  build.rs (winres: ikon + manifest + sürüm bilgisi)
src/
  main.rs            // #![windows_subsystem="windows"], tek örnek, finish_pending_update, eframe başlat
  config.rs          // config.py sabitleri: APP_VERSION (= env!("CARGO_PKG_VERSION")), SAFE_PROFILE, TARGET_LAYOUTS, TAB_WIDTH=4, COUNTDOWN=4, F10...
  win/input.rs       // windows_api.py: SendInput (retry, kalanları gönder), scan-code, AltGr, Shift, extended, Unicode fallback, modifier bırakma
  win/layout.rs      // TargetLayout (RAII Drop ile Unload), detect_dead_keys (ToUnicodeEx + tampon temizleme)
  win/timing.rs      // TimerResolution (RAII timeBeginPeriod(1)), precise_sleep (sleep + spin, QueryPerformanceCounter/Instant)
  win/window.rs      // foreground/IsWindow/restore/FindWindow, RegisterHotKey
  typing.rs          // typing_service.py: NFC (unicode-normalization), mutlak zaman çizelgesi, burst, satır sonu ekstra,
                     //   auto-indent temizleme (Shift+Home, Delete), ölü tuş commit boşluğu, iptal/odak kontrolü
  focus.rs           // focus_tracker.py: 250 ms yoklama (arka plan thread), lock/release, is_target_focused (AtomicIsize)
  hotkey.rs          // F10: ayrı thread'de gizli message-only pencere + RegisterHotKey + GetMessage döngüsü → kanal
  settings.rs        // HKCU\Software\Coraspirin\AutoWriter (winreg crate) — Qt ile aynı anahtar/isimler: cps, clear_auto_indent, target_layout
  updater.rs         // updater.py: GitHub latest release (ureq + serde_json), .exe asset, digest sha256, indirme+doğrulama,
                     //   exe → .exe.old rename, yeniyi yerleştir, --updated-from-pid ile yeniden başlat, .old temizliği
  app.rs             // application.py state machine: Idle → Countdown → Typing → Idle; egui App impl
  ui/editor.rs       // editor_window.py: başlık/marka+sürüm, metin alanı, hız slider (5–40 cps), "Kod girintisini temizle",
                     //   hedef klavye combo (Otomatik/TR-Q/US), durum + ilerleme, Durdur (F10), Çalıştır, güncelle/denetle butonları
  ui/overlay.rs      // countdown_overlay.py: odak ÇALMAYAN topmost pencere (aşağıya bkz.)
  ui/theme.rs        // styles.py renkleri → egui Visuals; ikon resources.py'den PNG/ICO'ya dönüştürülür (assets/)
```

## Kritik tasarım noktaları
- **Thread modeli:** UI thread (eframe) ↔ yazma thread'i `std::thread` + `Arc<AtomicBool>` iptal + `mpsc` kanalı
  (Progress{done,total}, Finished{ok,msg,cancelled}); UI `ctx.request_repaint()` ile uyandırılır. Hotkey ve focus
  thread'leri de kanal/atomics ile konuşur; F10 geldiğinde iptal bayrağı UI'yı beklemeden doğrudan set edilir.
- **Zamanlama:** Python mantığı birebir: `next_send = max(next_send + interval, now) + extra`; `_wait_until` iptali
  ≤20 ms'de bir kontrol eder, son ~1.5 ms spin. Yazma thread'ine `SetThreadPriority(ABOVE_NORMAL)` (Python'da yok, ucuz kazanç).
- **Temizlik garantisi:** `release_injected_modifiers` bir guard'ın `Drop`'unda — panik/hata/iptal fark etmez; bas/bırak
  çiftinde bırakma her zaman gönderilir.
- **Overlay odak:** eframe ikinci viewport odak çalabildiği için overlay saf Win32 layered pencere olarak yapılır
  (`WS_EX_TOOLWINDOW|WS_EX_TOPMOST|WS_EX_NOACTIVATE|WS_EX_LAYERED`, `ShowWindow(SW_SHOWNOACTIVATE)`), GDI ile sayı çizimi.
  Kendi HWND'leri (ana pencere + overlay) focus tracker'a kaydedilir (ana HWND: `raw-window-handle` / `FindWindowW(title)`).
- **Tek örnek:** `CreateMutexW("CoraspirinAutoWriter_singleton")`; varsa `FindWindowW(WINDOW_TITLE)` + restore, çık.
- **Ayar geçişi:** QSettings Windows'ta `HKCU\Software\Coraspirin\AutoWriter` altına yazar; bool'lar "true"/"false"
  string, int'ler string olabilir → okuma toleranslı (REG_SZ ve REG_DWORD ikisini de kabul et). Eski `mode`,
  `expand_tabs`, `tab_width` silinir.
- **Güncelleme zinciri:** asset adı `AutoWriter.exe` korunur, etiket `v2.0.0`. Python updater'ı Rust exe'yi
  `--updated-from-pid <pid>` ile başlatır → Rust `main` bunu tanımalı (eski süreci bekle, `.old` sil).
  Rust'ta `is_frozen` yerine: `cfg!(debug_assertions)` ise sadece release sayfasını aç. İlk denetim açılıştan 3 sn sonra,
  ayrı thread'de; meşgulken (geri sayım/yazma) kurulum yapılmaz.
- **Metin hazırlığı:** `\r\n`/`\r`→`\n`, sonra sütun-hizalı `expandtabs(4)` (Python semantiği: sütun her `\n`'de sıfırlanır) — saf fonksiyon, test edilir.

## Crate'ler
`eframe`/`egui`, `windows` (Win32_UI_Input_KeyboardAndMouse, WindowsAndMessaging, Media, System_Threading, Graphics_Gdi…),
`unicode-normalization`, `winreg`, `ureq` (rustls), `serde`/`serde_json`, `sha2`, `winres` (build). Release profili:
`opt-level=3`, `lto=true`, `codegen-units=1`, `strip=true`; `panic="unwind"` kalır (Drop guard'ları modifier'ları bıraksın diye).

## Uygulama sırası (her adım ayrı commit, dal: `rust-rewrite`)
0. Dal aç; tasarımı `docs/superpowers/specs/2026-11-29-rust-rewrite-design.md` olarak commit et; superpowers:writing-plans ile ayrıntılı plan.
1. Cargo iskeleti + config + Python dosyalarının kaldırılması, `.gitignore` (target/), boş egui penceresi.
2. `win/*` + `typing.rs` — önce saf kısımlar için birim testleri (expandtabs, NFC, sürüm karşılaştırma, scan-code çıkarımı
   US/TR-Q için `VkKeyScanExW` ile; zaman çizelgesi hesabı), sonra gerçek SendInput.
3. focus + hotkey + app state machine + overlay.
4. Editör UI + tema + ayarlar (registry).
5. Updater + tek örnek + build.rs (ikon/manifest/sürüm), README güncellemesi (cargo build, yayın adımları).
6. Doğrulama (aşağıda) → main'e birleştir → `v2.0.0` release.

## Doğrulama
- `cargo test` (saf mantık), `cargo clippy -- -D warnings`, `cargo build --release`; exe boyutu raporlanır (hedef < 10 MB).
- Elle, yan yana Python v1.2.2 ile karşılaştırma: Notepad, VS Code (girinti temizleme, merdiven yok), Türkçe karakterler
  (ç ğ ı İ ş ö ü, birleşik "c+U+0327"), AltGr karakterleri (@ # { } [ ] \ | ~), ölü tuşlar (^ ` ´ ~), emoji (Unicode fallback),
  hedef düzen TR-Q/US, hız 5 ve 40 cps; **tarayıcı tabanlı RDP'de** 2-3 bin karakterlik kod bloğu — kayıp/bozulma olmamalı.
- F10 ile yazma ortasında durdurma, odak değişince durma, geri sayımda overlay'in odak çalmaması, Shift/AltGr takılı kalmaması.
- Ayar geçişi: Python sürümünde ayar değiştir → Rust exe aynı değerleri gösteriyor.
- Güncelleme zinciri: test reposunda / draft olmayan geçici bir pre-tag ile Python exe → Rust exe geçişi ve Rust → Rust
  (2.0.0 → 2.0.1) geçişi denenir.

## Builder'a bırakılanlar
Tema renklerinin egui'ye tam eşlemesi, ikonun dosya formatı, modül içi fonksiyon ayrımı, hata mesajı metinleri (Python'dakiler korunur).
