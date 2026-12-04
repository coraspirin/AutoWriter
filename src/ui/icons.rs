//! `egui::Painter` ile çizilen vektör ikonlar (emoji/simge glifi kullanılmaz).

use eframe::egui::{vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};

fn stroke(rect: Rect, color: Color32) -> Stroke {
    Stroke::new((rect.width() / 11.0).max(1.4), color)
}

/// Dolu durum noktası.
pub fn dot(painter: &Painter, rect: Rect, color: Color32) {
    painter.circle_filled(rect.center(), rect.width().min(rect.height()) / 2.0, color);
}

/// Onay işareti.
pub fn check(painter: &Painter, rect: Rect, color: Color32) {
    let p = |x: f32, y: f32| rect.min + vec2(rect.width() * x, rect.height() * y);
    painter.add(Shape::line(
        vec![p(0.15, 0.55), p(0.40, 0.78), p(0.85, 0.25)],
        stroke(rect, color),
    ));
}

/// Yenile: ok başlı dairesel ok.
pub fn refresh(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.36;
    let st = stroke(rect, color);
    // Saat yönünde ~290 derecelik yay; 0 derece = sağ, y aşağı.
    let (start, end) = (-0.35_f32, 4.75_f32);
    let steps = 24;
    let pts: Vec<Pos2> = (0..=steps)
        .map(|i| {
            let a = start + (end - start) * i as f32 / steps as f32;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    painter.add(Shape::line(pts, st));
    // Yayın ucundaki ok başı.
    let tip = c + vec2(end.cos(), end.sin()) * r;
    let tangent = vec2(-end.sin(), end.cos());
    let normal = vec2(end.cos(), end.sin());
    let len = r * 0.8;
    let back = tip - tangent * len * 0.2;
    painter.add(Shape::line(
        vec![
            back + normal * len * 0.55 - tangent * len * 0.2,
            tip + tangent * len * 0.45,
            back - normal * len * 0.55 - tangent * len * 0.2,
        ],
        st,
    ));
}

/// İndir: tepsiye inen ok.
pub fn download(painter: &Painter, rect: Rect, color: Color32) {
    let p = |x: f32, y: f32| rect.min + vec2(rect.width() * x, rect.height() * y);
    let st = stroke(rect, color);
    painter.line_segment([p(0.5, 0.08), p(0.5, 0.64)], st);
    painter.add(Shape::line(
        vec![p(0.25, 0.42), p(0.5, 0.67), p(0.75, 0.42)],
        st,
    ));
    painter.add(Shape::line(
        vec![p(0.12, 0.66), p(0.12, 0.90), p(0.88, 0.90), p(0.88, 0.66)],
        st,
    ));
}

/// Ayarlar: 8 dişli çark ve ortasında delik.
pub fn gear(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let w = rect.width().min(rect.height());
    let (outer, inner) = (w * 0.47, w * 0.34);
    let st = stroke(rect, color);
    let teeth = 8;
    let step = std::f32::consts::TAU / teeth as f32;
    let (half_top, flank) = (step * 0.20, step * 0.12);
    let at = |a: f32, r: f32| c + vec2(a.cos(), a.sin()) * r;
    let mut pts = Vec::with_capacity(teeth * 4);
    for i in 0..teeth {
        let a = i as f32 * step;
        pts.push(at(a - half_top - flank, inner));
        pts.push(at(a - half_top, outer));
        pts.push(at(a + half_top, outer));
        pts.push(at(a + half_top + flank, inner));
    }
    painter.add(Shape::closed_line(pts, st));
    painter.circle_stroke(c, w * 0.14, st);
}

/// Hakkında: daire içinde "i".
pub fn info(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let w = rect.width().min(rect.height());
    let st = stroke(rect, color);
    painter.circle_stroke(c, w * 0.46, st);
    painter.circle_filled(c + vec2(0.0, -w * 0.22), st.width * 0.8, color);
    painter.line_segment([c + vec2(0.0, -w * 0.06), c + vec2(0.0, w * 0.25)], st);
}

/// Kapat / kaldır: çarpı.
pub fn close(painter: &Painter, rect: Rect, color: Color32) {
    let p = |x: f32, y: f32| rect.min + vec2(rect.width() * x, rect.height() * y);
    let st = stroke(rect, color);
    painter.line_segment([p(0.2, 0.2), p(0.8, 0.8)], st);
    painter.line_segment([p(0.8, 0.2), p(0.2, 0.8)], st);
}

/// Uyarı: ünlemli üçgen.
pub fn warning(painter: &Painter, rect: Rect, color: Color32) {
    let p = |x: f32, y: f32| rect.min + vec2(rect.width() * x, rect.height() * y);
    let st = stroke(rect, color);
    painter.add(Shape::closed_line(
        vec![p(0.5, 0.08), p(0.95, 0.90), p(0.05, 0.90)],
        st,
    ));
    painter.line_segment([p(0.5, 0.38), p(0.5, 0.62)], st);
    painter.circle_filled(p(0.5, 0.76), st.width * 0.7, color);
}

/// Temizle: süpürge (çapraz sap, bağ ve sol alta açılan çalı kısmı).
pub fn broom(painter: &Painter, rect: Rect, color: Color32) {
    let p = |x: f32, y: f32| rect.min + vec2(rect.width() * x, rect.height() * y);
    let st = stroke(rect, color);
    // Sap: sağ üstten bağa.
    painter.line_segment([p(0.90, 0.10), p(0.55, 0.45)], st);
    // Çalı kısmı: bağdan sol alta genişleyen yamuk.
    painter.add(Shape::closed_line(
        vec![p(0.44, 0.38), p(0.62, 0.56), p(0.42, 0.92), p(0.08, 0.58)],
        st,
    ));
    // Bağ (çalının üstündeki şerit).
    painter.line_segment([p(0.36, 0.50), p(0.50, 0.64)], st);
    // Çalı telleri.
    painter.line_segment([p(0.37, 0.62), p(0.25, 0.80)], st);
    painter.line_segment([p(0.30, 0.56), p(0.16, 0.70)], st);
}

/// Geri al: sola dönen kıvrık ok.
pub fn undo(painter: &Painter, rect: Rect, color: Color32) {
    let p = |x: f32, y: f32| rect.min + vec2(rect.width() * x, rect.height() * y);
    let st = stroke(rect, color);
    // Sağ alttan yukarı çıkıp sola kıvrılan gövde (çeyrek daireye yakın).
    let center = p(0.55, 0.62);
    let r = rect.width() * 0.32;
    let mut pts = vec![p(0.87, 0.92)];
    for i in 0..=8 {
        let a = std::f32::consts::FRAC_PI_2 * i as f32 / 8.0;
        pts.push(center + vec2(r * a.cos(), -r * a.sin()));
    }
    pts.push(p(0.18, 0.30));
    painter.add(Shape::line(pts, st));
    // Ok ucu.
    painter.line_segment([p(0.18, 0.30), p(0.36, 0.12)], st);
    painter.line_segment([p(0.18, 0.30), p(0.36, 0.48)], st);
}

/// Verilen merkezde `size` kenarlı kare.
pub fn square(center: Pos2, size: f32) -> Rect {
    Rect::from_center_size(center, vec2(size, size))
}
