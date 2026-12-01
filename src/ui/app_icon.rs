//! Pencere ikonu: palet rengine göre kodla çizilir (zemin degradesi palet rengi,
//! sayfa/çizgiler/kalem sabit). Çizim 256 birimlik bir tuvalde işaretli uzaklık
//! fonksiyonlarıyla yapılır; kenarlar piksel boyutunda yumuşatılır.
//!
//! Not: exe'ye gömülü `assets/app.ico` (Gezgin, kısayol, sabitlenmiş görev çubuğu)
//! derlemede sabittir; bu ikon yalnızca çalışan pencereye (başlık, Alt+Tab) uygulanır.

use eframe::egui::{Color32, IconData};

/// Çizim tuvalinin birim boyutu; tüm koordinatlar bu ölçektedir.
const CANVAS: f32 = 256.0;
/// Üretilen ikonun piksel boyutu.
pub const ICON_PX: u32 = 256;

const PAGE: [u8; 3] = [0xF8, 0xFA, 0xFC];
const FOLD: [u8; 3] = [0xCB, 0xD5, 0xE1];
const INK: [u8; 3] = [0x0F, 0x17, 0x2A];
const PEN: [u8; 3] = [0xF9, 0x73, 0x16];

/// `primary` zeminli ikonu `size`×`size` RGBA olarak üretir.
pub fn render(primary: Color32, size: u32) -> IconData {
    let px = CANVAS / size as f32; // bir pikselin tuval birimi
    let light = mix(primary, [255, 255, 255], 0.18);
    let dark = mix(primary, [0, 0, 0], 0.12);
    let mut rgba = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let p = ((x as f32 + 0.5) * px, (y as f32 + 0.5) * px);
            let mut out = [0.0f32; 4]; // önceden çarpılmış alfa

            // Zemin: sol üstten sağ alta degrade.
            let t = ((p.0 + p.1) / (2.0 * CANVAS)).clamp(0.0, 1.0);
            let bg = lerp3(light, dark, t);
            over(
                &mut out,
                bg,
                cover(rounded_box(p, (128.0, 128.0), 112.0, 52.0), px),
            );

            // Sayfa (sağ üst köşesi kesik) ve kıvrık köşe.
            let page_box = rect(p, 76.0, 56.0, 188.0, 196.0);
            let cut = ((p.0 - p.1) - 104.0) / std::f32::consts::SQRT_2;
            over(&mut out, PAGE, cover(page_box.max(cut), px));
            let fold = (160.0 - p.0)
                .max(p.1 - 84.0)
                .max(((p.0 - p.1) - 104.0) / std::f32::consts::SQRT_2);
            over(&mut out, FOLD, cover(fold, px));

            // Metin çizgileri.
            for (x0, x1, y) in [
                (92.0, 170.0, 105.0),
                (92.0, 170.0, 130.0),
                (92.0, 148.0, 155.0),
            ] {
                over(&mut out, INK, cover(capsule(p, (x0, y), (x1, y), 5.0), px));
            }

            // Kalem (çizgilerin üstünde).
            over(
                &mut out,
                PEN,
                cover(capsule(p, (60.0, 180.0), (98.0, 144.0), 9.0), px),
            );

            // Önceden çarpılmış alfadan düz RGBA'ya.
            let a = out[3];
            let un = |v: f32| {
                if a > 0.0 {
                    (v / a).round().clamp(0.0, 255.0) as u8
                } else {
                    0
                }
            };
            rgba.extend_from_slice(&[
                un(out[0]),
                un(out[1]),
                un(out[2]),
                (a * 255.0).round() as u8,
            ]);
        }
    }
    IconData {
        rgba,
        width: size,
        height: size,
    }
}

/// İşaretli uzaklıktan kenar örtüsü (bir piksel genişliğinde yumuşatma).
fn cover(d: f32, px: f32) -> f32 {
    (0.5 - d / px).clamp(0.0, 1.0)
}

/// Önceden çarpılmış alfa ile `color`'ı `a` örtüsüyle üstüne bindirir.
fn over(dst: &mut [f32; 4], color: [u8; 3], a: f32) {
    if a <= 0.0 {
        return;
    }
    let k = 1.0 - a;
    for i in 0..3 {
        dst[i] = color[i] as f32 * a + dst[i] * k;
    }
    dst[3] = a + dst[3] * k;
}

/// Merkezi `c`, yarı kenarı `half`, köşe yarıçapı `r` olan yuvarlak kare.
fn rounded_box(p: (f32, f32), c: (f32, f32), half: f32, r: f32) -> f32 {
    let qx = (p.0 - c.0).abs() - (half - r);
    let qy = (p.1 - c.1).abs() - (half - r);
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

/// Eksen hizalı dikdörtgen (köşeler keskin).
fn rect(p: (f32, f32), x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    (x0 - p.0).max(p.0 - x1).max(y0 - p.1).max(p.1 - y1)
}

/// `a`–`b` doğru parçası çevresinde `r` yarıçaplı kapsül.
fn capsule(p: (f32, f32), a: (f32, f32), b: (f32, f32), r: f32) -> f32 {
    let (pax, pay) = (p.0 - a.0, p.1 - a.1);
    let (bax, bay) = (b.0 - a.0, b.1 - a.1);
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay)).clamp(0.0, 1.0);
    ((pax - bax * h).powi(2) + (pay - bay * h).powi(2)).sqrt() - r
}

fn mix(c: Color32, to: [u8; 3], t: f32) -> [u8; 3] {
    lerp3([c.r(), c.g(), c.b()], to, t)
}

fn lerp3(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    [l(a[0], b[0]), l(a[1], b[1]), l(a[2], b[2])]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_size_and_transparent_corner() {
        let icon = render(Color32::from_rgb(200, 60, 40), 64);
        assert_eq!(icon.rgba.len(), 64 * 64 * 4);
        // Sol üst köşe yuvarlak zeminin dışında: saydam.
        assert_eq!(icon.rgba[3], 0);
        // Merkez sayfanın üstünde: opak.
        let mid = ((32 * 64 + 32) * 4) as usize;
        assert_eq!(icon.rgba[mid + 3], 255);
    }

    #[test]
    fn background_follows_primary() {
        let a = render(Color32::from_rgb(200, 60, 40), 64);
        let b = render(Color32::from_rgb(40, 60, 200), 64);
        // Zemin noktası (sol orta kenara yakın, sayfanın dışında).
        let i = ((32 * 64 + 8) * 4) as usize;
        assert!(a.rgba[i] > a.rgba[i + 2]);
        assert!(b.rgba[i + 2] > b.rgba[i]);
    }
}
