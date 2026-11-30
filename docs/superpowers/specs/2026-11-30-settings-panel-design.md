# Auto Writer — Ayarlar paneli (tema, klavyeler, hız sınırı, dil) + tahmini süre

## Amaç ve neden
Kullanıcı ana ekranı sade tutup ek tercihleri tek bir yerde toplamak istiyor. Sağ üstte, güncelleme
alanının sağında bir **dişli** düğmesi bir **Ayarlar** paneli açar. Panel dört bölümden oluşur
(yukarıdan aşağıya): **Tema**, **Klavyeler**, **Yazma hızı sınırı**, **Dil**. Ayrıca yazma
sırasındaki ilerleme kartında gösterilen sürenin **tahmini** olduğu belirtilir ve tahmin gerçeğe
yaklaştırılır.

## Hedefler
1. Tema: Açık / Koyu / Sistem modu; 5 renk paleti; editör yazı boyutu.
2. Klavyeler: "Klavye ekle" ile Windows'un bildiği herhangi bir düzen, ana ekrandaki **Hedef klavye**
   açılır listesine eklenir; eklenenler silinebilir.
3. Yazma hızı sınırı: Yavaş / Güvenli / Hızlı / Turbo düğmeleri ana ekrandaki hız kaydırıcısının
   **üst sınırını** belirler.
4. Dil: Türkçe ve İngilizce; tüm arayüz metinleri (ilerleme kartı, durum satırı, ileti kutuları dahil).
5. İlerleme kartı: "Tahmini kalan: ~45 sn · F10 durdurur"; tahmin bekleme sürelerini de hesaba katar.

## Hedef olmayanlar (kullanıcı kararı)
- **Ana ekranda hiçbir şey değişmez** — yalnızca başlığa dişli düğmesi eklenir. Hız kaydırıcısı,
  "Kod girintisini temizle", "Hedef klavye" yerinde ve aynı görünümde kalır (renkler temaya uyar,
  metinler dile uyar; yerleşim aynı).
- Kısayol ayarı yok (F10 sabit, başlatma kısayolu yok).
- Güncelleme denetimi kapatılamaz; ayarlarda bununla ilgili bir seçenek yok.

## Anti-hedefler
- **Yazma zamanlaması değişmez.** Hız düğmeleri yalnızca kaydırıcının üst sınırını değiştirir;
  `key_hold`, satır sonu / kelime sonu / 50 karakter molaları her zaman `SAFE_PROFILE` değerlerindedir.
  (v1.2.0'da zamanlamayı değiştiren modlar kullanıcı isteğiyle kaldırılmıştı.)
- Eklenen bir düzenin yüklenmesi kullanıcının klavye düzeni listesini kalıcı değiştirmemeli
  (mevcut `ActiveLayout` davranışı: `KLF_ACTIVATE` olmadan yükle, bitince kaldır).
- Mevcut kullanıcı ayarları (kayıt defterindeki `cps`, `clear_auto_indent`, `target_layout`) bozulmamalı.

## Değerlendirilen yaklaşımlar
**Klavye ekleme (kullanıcı A'yı seçti):**
- **A) Windows'taki tüm düzenler, aramalı liste (seçildi).** `HKLM\SYSTEM\CurrentControlSet\Control\Keyboard Layouts`
  altındaki her KLID; ad olarak `Layout Display Name` (yerelleştirilmiş, `SHLoadIndirectString` ile),
  yoksa `Layout Text`, o da yoksa KLID'in kendisi *(benim kararım)*. Hiçbir düzen eksik kalmaz, bakım gerektirmez.
- B) Elle seçilmiş 10–15 yaygın düzen — sade ama eksik düzen yeni sürüm ister. Elendi.

**Hız düğmeleri (kullanıcı A'yı seçti):**
- **A) Yalnızca kaydırıcı üst sınırı (seçildi).**
- B) Eski modlar gibi zamanlamayı da değiştirmek — RDP'de karakter kaybı geri gelir. Elendi.

**Panelin biçimi (benim kararım):** uygulama penceresi içinde açılan modal panel (egui `Modal`/`Window`).
Ayrı bir Windows penceresi (ikinci viewport) gereksiz karmaşa getirir.

## Tasarım

### Başlık ve panel
- Başlıkta sağdan sola sıra: **dişli** (en sağ) → yenile düğmesi → güncelleme alanı. Dişli, mevcut
  `icon_button` biçiminde; yeni ikon `icons::gear`. İpucu: "Ayarlar".
- Geri sayım veya yazma sürerken (`flow.is_busy()`) dişli devre dışıdır; panel açıkken yazma
  başlatılamaz (modal arka planı kilitler).
- Panel sağ üstte ✕ ile ve Esc ile kapanır. Kaydet düğmesi yok: her değişiklik anında uygulanır
  ve `Action::SettingsChanged` ile kaydedilir.

```
┌ Ayarlar ─────────────────────────────── ✕ ┐
│ TEMA                                       │
│  Mod:    (Açık) (Koyu) (Sistem)            │
│  Renk:   ● Mercan ● Okyanus ● Orman        │
│          ● Mor    ● Grafit                 │
│  Yazı boyutu: (Küçük) (Normal) (Büyük)     │
│ ────────────────────────────────────────── │
│ KLAVYELER                                  │
│  Otomatik · TR-Q · US-US      (sabit)      │
│  Almanca                          [✕]      │
│  [+ Klavye ekle]                           │
│ ────────────────────────────────────────── │
│ YAZMA HIZI SINIRI                          │
│  (Yavaş 15) (Güvenli 40) (Hızlı 60) (Turbo 80) │
│  ⚠ Hızlı/Turbo: RDP'de karakter kaçabilir  │
│ ────────────────────────────────────────── │
│ DİL                                        │
│  (Türkçe) (English)                        │
└────────────────────────────────────────────┘
```
Bölüm içeriği panel yüksekliğini aşarsa panel içi kaydırılır (pencere en küçük 640×580).

### 1. Tema
- **Mod:** Açık / Koyu / Sistem. Varsayılan **Açık** (bugünkü görünüm). Sistem, Windows'un uygulama
  modunu izler (egui `ThemePreference::System`).
- **Renk paleti:** Mercan (varsayılan, bugünkü `#d04c36`), Okyanus (mavi), Orman (yeşil), Mor, Grafit.
  Her palet açık ve koyu için ayrı ton seti tanımlar (ana renk, hover, tint, seçim zemini).
  Nötr renkler (zemin, kart, kenarlık, yazı) moda bağlıdır, palete değil.
- **Yazı boyutu:** Küçük 12.5 / Normal 14 / Büyük 16 pt — **yalnızca metin alanı**; arayüz sabit.
- Uygulama: `theme.rs`'deki `const` renkler çalışma zamanı `Palette` yapısına dönüşür
  (`theme::palette(ctx)` veya `EditorView` içinde taşınan referans). `theme::apply` ayar
  değiştiğinde yeniden çağrılır. Güncelleme düğmesinin amber renkleri palete bağlı değildir;
  koyu mod için ayrı amber tonları gerekir.
- İlerleme kartı (`overlay.rs`, GDI) zaten koyu; yalnızca çubuk dolgusu (`BAR_FILL`) paletin ana
  rengini alır.

### 2. Klavyeler
- Sabit girişler: Otomatik, TR-Q, US-US (silinemez, `TARGET_LAYOUTS`).
- **Klavye ekle** modalı: arama kutusu + Windows'un düzen listesi (yukarıdaki A). Arama, ad ve
  KLID içinde büyük/küçük harf ve Türkçe karakter duyarsız eşleşir. Zaten listede olanlar
  (sabitler dahil, KLID'e göre) gösterilmez veya devre dışıdır. Çift tıklama veya **Ekle** ekler.
- Eklenenler ana ekrandaki **Hedef klavye** listesinde sabitlerin altında, eklenme sırasıyla görünür;
  etiket Windows'un adıdır.
- Silme (✕): onay sormaz. Silinen düzen o an seçiliyse `target_layout` "auto"ya döner.
- Kayıt: yeni `custom_layouts` değeri, REG_SZ, `KLID=Ad` girdileri `;` ile ayrılmış
  (örn. `00000407=Almanca;0001041F=Türkçe F`). Ad, liste yeniden okunmadan gösterilebilsin diye saklanır.
- `target_layout` artık sabit anahtarlardan biri **veya** eklenmiş bir KLID olabilir. Okurken
  bilinmeyen değer "auto"ya düşer (bugünkü doğrulama genişletilir). `start_typing` KLID'i bu birleşik
  listeden çözer.
- **Düzen yüklenemezse** (`LoadKeyboardLayoutW` başarısız — ör. Windows'tan kaldırılmış bir düzen)
  **yazma başlamadan durdurulur** (kullanıcı kararı): hiçbir tuş gönderilmez, durum satırında hata
  tonuyla "Seçili klavye düzeni yüklenemedi" gösterilir. Bugün `ActiveLayout::acquire` sessizce
  sistemin geçerli düzenine düşüyor; bu davranış, KLID istenip yüklenemediğinde hata döndürecek
  şekilde değişir ("Otomatik" bundan etkilenmez). Sabit TR-Q / US için de aynı kural geçerlidir.
- "Klavye ekle" listesi kayıt defterindeki tüm düzenleri gösterir; yüklenebilirlik ön testi yapılmaz
  (*benim kararım* — hata yazma başında yakalanır).

### 3. Yazma hızı sınırı
| Düğme | Üst sınır |
|---|---|
| Yavaş | 15/sn |
| Güvenli | 40/sn (varsayılan; bugünkü değer) |
| Hızlı | 60/sn |
| Turbo | 80/sn (12 ms tuş basma süresiyle ulaşılabilen gerçek üst sınır; kullanıcı kararı) |
- Ana ekran kaydırıcısı `TYPE_CPS_MIN..=limit` aralığını kullanır.
- Sınır düşürülürse ve `cps > limit` ise `cps = limit` yapılır ve kaydedilir.
- Hızlı/Turbo seçiliyken düğmelerin altında uyarı: "RDP'de karakter kaçabilir".
- Kayıt: yeni `speed_limit` değeri (`slow|safe|fast|turbo`). `read_cps` artık sabit
  `SAFE_PROFILE.cps_max` yerine okunan sınıra göre kırpar (önce sınır okunur).
- `SAFE_PROFILE.cps_max` artık kaydırıcı sınırı olarak kullanılmaz; zamanlama değerleri aynen kalır.

### 4. Dil
- Türkçe ve İngilizce. Varsayılan: ilk açılışta Windows arayüz dili Türkçe ise Türkçe, değilse
  İngilizce (`GetUserDefaultUILanguage`). Kullanıcı seçtikten sonra kayıtlı değer geçerlidir.
- Kapsam: editör, ayarlar paneli, klavye ekleme modalı, durum satırı, `flow.rs`/`typing.rs`
  mesajları, ileti kutuları, güncelleme metinleri, ilerleme kartı. Pencere başlığı ve "coraspirin"
  markası çevrilmez.
- Yapı: `src/i18n.rs` — `enum Lang { Tr, En }` ve metin anahtarları (enum veya fonksiyonlar);
  dış bağımlılık yok. Biçimli metinler (`{n} sn`) için küçük yardımcılar. Geçerli dil global
  bir `AtomicU8` veya uygulama durumunda tutulur; arka plan iş parçacığından üretilen mesajlar
  (typing, updater) da doğru dilde olmalı.
- "Otomatik" gibi sabit düzen etiketleri de çevrilir; eklenen düzenlerin adı Windows'un verdiği
  addır (Windows diline göre), çevrilmez.
- Kayıt: yeni `language` değeri (`tr|en`).

### 5. Tahmini kalan süre
- Metin: TR "Tahmini kalan: ~45 sn · F10 durdurur" / "Tahmini kalan: ~9 dk 16 sn · …";
  EN "Est. remaining: ~45 s · F10 stops" / "~9 min 16 s".
- Hesap, `type_loop`'un gerçek zamanlamasını kalan metin üzerinden taklit eden saf bir fonksiyon
  (`typing.rs` içinde, `estimate_remaining(text_tail, cps, profile, clear_auto_indent) -> Duration`):
  - her karakter için `max(1/cps, gönderim süresi)`; gönderim süresi = tuş sayısı × `key_hold`
    (Enter + girinti temizleme = 3 tuş + `word_break_extra`, ölü tuş = 2 tuş, normal = 1),
  - `\n` → `line_break_extra`; kelimeyi bitiren boşluk/Enter → `word_break_extra`;
    her 50 karakterde `burst_pause`.
- Kalan süre her ilerleme bildiriminde yeniden hesaplanmaz: yazma başında karakter başına
  birikimli tahmin dizisi (veya toplam + önek toplamları) bir kez çıkarılır, kart `done` indeksine
  göre okur. Ölü tuş bilgisi yazma başında zaten hesaplanıyor (`detect_dead_keys`).
- Bu, Turbo'da gerçek hızın tuş basma süresiyle sınırlı olduğunu da doğru yansıtır.
- *(Benim kararım)* Tahmin yalnızca yazma aşamasını kapsar; 4 sn geri sayım kendi ekranında
  gösterildiği için eklenmez. Tahmin dizisi yazma iş parçacığında `ActiveLayout::acquire` ve
  `detect_dead_keys` sonrasında hesaplanır, böylece ölü tuşlar gerçek düzene göre sayılır.
  Scan-code ve Unicode yolları ikisi de tek basıştır; fark yalnızca ölü tuşlardadır.

### Ayar kayıtları (özet)
`Software\Coraspirin\AutoWriter` altına yeni REG_SZ değerler: `theme_mode` (`light|dark|system`),
`palette` (`coral|ocean|forest|violet|graphite`), `editor_font` (`small|normal|large`),
`custom_layouts`, `speed_limit`, `language`. Hepsi okunurken doğrulanır; bozuk değer varsayılana düşer.
Mevcut testlerin biçimi (`load_from`/`save_to`, test anahtarı) genişletilir.

## Testler
- `settings.rs`: yeni değerlerin gidiş-dönüşü; bozuk değerler; `cps`'in `speed_limit`'e göre kırpılması;
  silinmiş özel düzeni gösteren `target_layout`'un "auto"ya düşmesi; `custom_layouts` ayrıştırma
  (boş, tek, bozuk girdi, `;`/`=` içeren ad — ad içinde ayırıcıyı kaçış veya atla).
- Tahmin fonksiyonu: bilinen metinler için beklenen süre; `cps` çok yüksekken `key_hold`'un baskın olması.
- i18n: her `Lang` için her anahtarın boş olmayan metni (tüm anahtarlar iki dilde de tanımlı).
- Var olmayan bir KLID (ör. `DEADBEEF`) ile `ActiveLayout::acquire` hata döner; yazma hiç tuş göndermez.
- Düzen listesi okuma: en az US (00000409) ve TR-Q (0000041F) dönüyor; adlar boş değil.
- Elle: panel açma/kapama, tema geçişleri, koyu modda okunabilirlik, klavye ekle → ana listede
  görünme → seçip RDP'ye yazma, dil geçişi, ilerleme kartı metni.

## Kurucuya bırakılanlar
- Palet ton değerleri (Mercan açık modda bugünkü değerlerle birebir aynı kalmalı).
- `Palette`'in egui'ye nasıl taşındığı (Context data, global veya parametre).
- i18n anahtarlarının biçimi.
- Klavye listesinin ne zaman okunduğu (modal açılınca bir kez yeterli).
- Dişli ikonunun çizimi (`icons.rs` mevcut ikon stilinde).
