# Auto Writer

Girilen metni, odaktaki pencereye klavyeden yazılıyormuş gibi gönderen Windows masaüstü uygulaması. Rust ile yazılmıştır (egui/eframe); tek bir `.exe` olarak çalışır.

## Davranış

- Varsayılan olarak pencereyi kapatmak uygulamayı kapatır. Ayarlar'da **Kapatınca: Tepsiye küçült** seçilirse uygulama sistem tepsisinde çalışmaya devam eder; kısayollar çalışır. Tepsi simgesine tıklayınca pencere açılır, sağ tık menüsünde *Göster*, *Panodan yaz* ve *Çıkış* bulunur.
- Uygulama tek örnek çalışır. İkinci kez açılırsa var olan pencere öne getirilir ve yeni örnek sessizce kapanır.
- **Çalıştır** düğmesine basınca 4 saniyelik geri sayım başlar (sağ alt köşede gösterilir). Süre dolunca o an odakta olan alana yazılmaya başlanır.
- **F10** yazmayı her yerden durdurur (pencere simge durumunda olsa bile).
- **Ctrl+Shift+F8** panodaki metni geri sayım olmadan, odaktaki pencereye hemen yazar.
- Kısayollar (durdur, duraklat/devam, panodan yaz) Ayarlar > Kısayollar bölümünden değiştirilebilir: düğmeye tıklayıp yeni tuşa basın. F1–F24 tek başına; harf, rakam ve Insert/Home/End/PageUp/PageDown Ctrl veya Alt ile kullanılabilir.
- **F9** yazmayı duraklatır / devam ettirir. Devam edilince 4 saniyelik geri sayımın ardından kalınan karakterden sürer. Duraklatılmışken sağ alttaki kart "Duraklatıldı" olarak ekranda kalır.
- Yazma sürerken hedef pencere odağı kaybederse ya da kullanıcı gerçek bir tuşa basar / tıklarsa yazma otomatik duraklatılır; böylece kullanıcının tuşları (ör. basılı Ctrl) yazılan metne karışmaz.
- Metin alanının sağ üst köşesindeki süpürge simgesi metni temizler; temizlendikten sonra 5 saniye boyunca aynı yerde **Geri al** düğmesi görünür.
- **Bitince bildir** (Ayarlar, varsayılan açık): 10 saniyeden uzun süren bir yazma bitince sesli Windows bildirimi gösterilir; bildirime tıklayınca pencere açılır.
- **Tab → boşluk** (Ayarlar): açıkken metindeki Tab'lar 4 sütunluk hizaya göre boşluğa çevrilir; kapalıyken Tab tuşu gönderilir ve girintiyi hedef editör belirler.
- **Hedef klavye**: yazılacak uygulamanın klavye düzenine göre karakterler gönderilir (otomatik algılama veya elle seçim).
- **Otomatik girinti temizleme**: hedef editör satır başında kendiliğinden girinti ekliyorsa, bu girintiler temizlenerek metnin aslına uygun yazılması sağlanır. Ayarlardan kapatılabilir.
- **Ayarlar**: yazma hızı, hedef klavye ve girinti temizleme ayarları kullanıcı profilinde saklanır.
- **Güncellemeler**: açılışta GitHub Releases'teki son sürüm denetlenir. Yeni sürüm varsa **Güncelle** düğmesi çıkar; exe indirilir (SHA-256 ile doğrulanır), mevcut exe'nin yerine konur ve uygulama yeni sürümle yeniden açılır.

## Not

Windows, yönetici olarak çalışan uygulamalara normal yetkideki uygulamalardan klavye girdisi göndermeyi engelleyebilir. Hedef uygulama yönetici olarak çalışıyorsa bu uygulamayı da aynı yetkiyle çalıştırmanız gerekebilir.

## Derleme

```powershell
cargo build --release
```

Çıktı: `target\release\autowriter.exe`

## Yeni sürüm yayınlama

1. `Cargo.toml` içindeki `version` değerini artırın (ör. `2.4.1`).
2. Derleyin:
   ```powershell
   cargo build --release
   ```
3. Değişiklikleri commit/push edin, sonra release oluşturun (etiket `v` + sürüm olmalı; asset adı `AutoWriter.exe` kalmalı):
   ```powershell
   New-Item -ItemType Directory -Force dist | Out-Null
   Copy-Item target\release\autowriter.exe dist\AutoWriter.exe
   gh release create v2.4.1 dist\AutoWriter.exe --title "v2.4.1" --notes "Değişiklikler..."
   ```
