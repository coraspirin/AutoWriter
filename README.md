# Auto Writer

Girilen metni, odaktaki pencereye klavyeden yazılıyormuş gibi gönderen Windows masaüstü uygulaması. Rust ile yazılmıştır (egui/eframe); tek bir `.exe` olarak çalışır.

## Davranış

- Sistem tepsisi yoktur: pencereyi kapatmak uygulamayı kapatır.
- Uygulama tek örnek çalışır. İkinci kez açılırsa var olan pencere öne getirilir ve yeni örnek sessizce kapanır.
- **Çalıştır** düğmesine basınca 4 saniyelik geri sayım başlar (sağ alt köşede gösterilir). Süre dolunca o an odakta olan alana yazılmaya başlanır.
- **F10** yazmayı her yerden durdurur (pencere simge durumunda olsa bile).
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

1. `Cargo.toml` içindeki `version` değerini artırın (ör. `2.3.0`).
2. Derleyin:
   ```powershell
   cargo build --release
   ```
3. Değişiklikleri commit/push edin, sonra release oluşturun (etiket `v` + sürüm olmalı; asset adı `AutoWriter.exe` kalmalı):
   ```powershell
   New-Item -ItemType Directory -Force dist | Out-Null
   Copy-Item target\release\autowriter.exe dist\AutoWriter.exe
   gh release create v2.3.0 dist\AutoWriter.exe --title "v2.3.0" --notes "Değişiklikler..."
   ```
