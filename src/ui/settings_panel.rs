//! Ayarlar paneli ve "Klavye ekle" iletişim kutusu. Her değişiklik anında
//! `settings`'e yazılır; kaydetme ve yeniden uygulama çağıranın işidir.

use eframe::egui::{
    self, text::LayoutJob, Align, Button, Color32, ComboBox, CornerRadius, FontId, Frame, Id,
    Layout, Margin, Modal, Response, RichText, ScrollArea, Sense, Stroke, TextEdit, TextFormat, Ui,
};

use super::{icons, theme};
use crate::i18n::{self, t, Lang, K};
use crate::settings::{CustomLayout, FontSize, PaletteId, Settings, SpeedLimit, ThemeMode};
use crate::shortcuts::{self, HotkeyAction, Shortcut, Shortcuts};

const PANEL_WIDTH: f32 = 440.0;
const ADD_WIDTH: f32 = 380.0;
const CHIP_HEIGHT: f32 = 28.0;

/// Panelin kareler arası durumu.
#[derive(Default)]
pub struct PanelState {
    add_open: bool,
    query: String,
    /// Windows düzen listesi; "Klavye ekle" ilk açıldığında bir kez okunur.
    layouts: Option<Vec<CustomLayout>>,
    /// Listede tek tıkla seçilen KLID.
    picked: Option<String>,
    /// Yeni tuşu beklenen kısayol.
    capturing: Option<HotkeyAction>,
    /// Yakalama sırasında reddedilen tuşun nedeni.
    capture_error: Option<String>,
}

#[derive(Default, Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelResult {
    /// Ayarlar değişti: kaydedilmeli ve yeniden uygulanmalı.
    pub changed: bool,
    /// Panel kapatılmak istendi (✕, Esc veya dışarı tıklama).
    pub close: bool,
    /// Bir kısayol yakalanıyor: genel kısayollar askıya alınmalı.
    pub capturing: bool,
}

/// Arama için katlama: küçük harf, Türkçe harfler ASCII karşılığına (İ/I/ı → i, ü → u ...).
fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            'İ' | 'I' | 'ı' => out.push('i'),
            '\u{307}' => {} // birleşik üst nokta
            other => {
                for lc in other.to_lowercase() {
                    out.push(match lc {
                        'ç' => 'c',
                        'ğ' => 'g',
                        'ö' => 'o',
                        'ş' => 's',
                        'ü' => 'u',
                        '\u{307}' => continue,
                        x => x,
                    });
                }
            }
        }
    }
    out
}

/// Ad ve KLID içinde, Türkçe karakter ve büyük/küçük harf duyarsız arar;
/// `exclude` içindeki KLID'ler (sabitler + eklenmişler) elenir.
pub fn filter_layouts<'a>(
    all: &'a [CustomLayout],
    query: &str,
    exclude: &[String],
) -> Vec<&'a CustomLayout> {
    let q = fold(query.trim());
    all.iter()
        .filter(|l| !exclude.iter().any(|e| e.eq_ignore_ascii_case(&l.klid)))
        .filter(|l| q.is_empty() || fold(&l.name).contains(&q) || fold(&l.klid).contains(&q))
        .collect()
}

fn mode_label(m: ThemeMode) -> &'static str {
    match m {
        ThemeMode::Light => t(K::ModeLight),
        ThemeMode::Dark => t(K::ModeDark),
        ThemeMode::System => t(K::ModeSystem),
    }
}

fn palette_label(p: PaletteId) -> &'static str {
    match p {
        PaletteId::Coral => t(K::PaletteCoral),
        PaletteId::Crimson => t(K::PaletteCrimson),
        PaletteId::Rose => t(K::PaletteRose),
        PaletteId::Plum => t(K::PalettePlum),
        PaletteId::Violet => t(K::PaletteViolet),
        PaletteId::Indigo => t(K::PaletteIndigo),
        PaletteId::Navy => t(K::PaletteNavy),
        PaletteId::Ocean => t(K::PaletteOcean),
        PaletteId::Sky => t(K::PaletteSky),
        PaletteId::Teal => t(K::PaletteTeal),
        PaletteId::Forest => t(K::PaletteForest),
        PaletteId::Olive => t(K::PaletteOlive),
        PaletteId::Amber => t(K::PaletteAmber),
        PaletteId::Brown => t(K::PaletteBrown),
        PaletteId::Graphite => t(K::PaletteGraphite),
    }
}

fn font_label(f: FontSize) -> &'static str {
    match f {
        FontSize::Small => t(K::FontSmall),
        FontSize::Normal => t(K::FontNormal),
        FontSize::Large => t(K::FontLarge),
    }
}

fn speed_label(s: SpeedLimit) -> String {
    let name = match s {
        SpeedLimit::Slow => t(K::SpeedSlow),
        SpeedLimit::Safe => t(K::SpeedSafe),
        SpeedLimit::Fast => t(K::SpeedFast),
        SpeedLimit::Turbo => t(K::SpeedTurbo),
    };
    format!("{name} {}", s.max_cps())
}

/// Listedeki düzenlerin KLID'leri (ekleme listesinden elenir).
fn taken_klids(settings: &Settings) -> Vec<String> {
    settings
        .custom_layouts
        .iter()
        .map(|l| l.klid.clone())
        .collect()
}

pub(super) fn panel_frame(ctx: &egui::Context) -> Frame {
    let c = theme::colors(ctx);
    Frame::NONE
        .fill(c.card)
        .stroke(Stroke::new(1.0, c.card_border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(18))
}

/// Ayarlar panelini çizer. `missing`: kaydedilemeyen kısayollar (uyarı simgesi).
pub fn show(
    ctx: &egui::Context,
    settings: &mut Settings,
    state: &mut PanelState,
    missing: &[HotkeyAction],
) -> PanelResult {
    let mut res = PanelResult::default();
    // Yakalama sırasında basılan Esc yalnızca yakalamayı iptal eder, paneli kapatmaz.
    let was_capturing = state.capturing.is_some();
    let frame = panel_frame(ctx);
    // Panelin dışında, üstte ve altta bırakılan boşluk.
    const OUTER_GAP: f32 = 24.0;
    let modal = Modal::new(Id::unique("settings_panel"))
        .frame(frame)
        .show(ctx, |ui| {
            ui.set_width(PANEL_WIDTH);
            let top = ui.cursor().top();
            if title_row(ui, t(K::Settings)) {
                res.close = true;
            }
            ui.add_space(4.0);
            // Panel içeriğe göre büyür; pencereye sığmadığında kaydırmaya geçer. Kaydırma
            // alanına kalan: pencere − dış boşluklar − çerçeve (dolgu + kenar) − başlık
            // kısmı. Başlık kısmı ölçülür (konumdan bağımsız), tahmin edilmez.
            let header_h = ui.cursor().top() - top;
            let chrome = frame.total_margin().sum().y;
            let max_scroll =
                (ctx.content_rect().height() - 2.0 * OUTER_GAP - chrome - header_h).max(160.0);
            // Modal'ın Area'sı içeriği bir önceki karenin boyutuyla sınırlar (kapatıp
            // açınca da hatırlanır); `min_scrolled_height` ile kaydırma alanı önce tam
            // `max_scroll`'a açılır, ardından auto_shrink içerik yüksekliğine indirir.
            // Böylece yeni satır eklenince panel büyür, pencereyi aşınca kaydırır.
            ScrollArea::vertical()
                .max_height(max_scroll)
                .min_scrolled_height(max_scroll)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 8.0;
                    res.changed |= general_section(ui, settings);
                    ui.separator();
                    res.changed |= shortcuts_section(ui, settings, state, missing);
                    ui.separator();
                    res.changed |= keyboards_section(ui, settings, state);
                    // Son düğmenin çerçeve çizgisi kaydırma alanının kenarında kırpılmasın.
                    ui.add_space(2.0);
                });
        });
    if modal.should_close() && !was_capturing {
        res.close = true;
    }
    res.capturing = state.capturing.is_some();
    if state.add_open {
        res.changed |= add_dialog(ctx, settings, state);
    }
    res
}

/// Başlık ve sağda ✕; ✕ tıklanırsa true.
pub(super) fn title_row(ui: &mut Ui, title: &str) -> bool {
    let c = theme::colors(ui.ctx());
    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(title)
                .font(theme::semibold(17.0))
                .color(c.text),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            close = small_icon_button(ui, icons::close)
                .on_hover_text(t(K::Close))
                .clicked();
        });
    });
    close
}

fn section_title(ui: &mut Ui, text: &str) {
    let c = theme::colors(ui.ctx());
    ui.label(
        RichText::new(text)
            .font(theme::semibold(12.0))
            .color(c.muted),
    );
}

/// Çerçevesiz küçük ikon düğmesi (✕ gibi).
fn small_icon_button(ui: &mut Ui, icon: fn(&egui::Painter, egui::Rect, Color32)) -> Response {
    let c = theme::colors(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::click());
    let hovered = response.hovered();
    if hovered {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(6), c.primary_tint);
    }
    let color = if hovered { c.primary } else { c.muted };
    icon(ui.painter(), icons::square(rect.center(), 12.0), color);
    response
}

/// Satır içi boşluk: düğmeler ve açılır liste arasında.
const GAP: f32 = 6.0;
/// Etiket sütunu ile düğmeler arasındaki boşluk.
const LABEL_GAP: f32 = 12.0;

/// Sabit genişlikli, metni ortalanmış seçili-düğme grubu öğesi.
fn chip(ui: &mut Ui, selected: bool, text: &str, width: f32, font_pt: f32) -> Response {
    let c = theme::colors(ui.ctx());
    let color = if selected { c.primary } else { c.dark_text };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), FontId::proportional(font_pt), color);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, CHIP_HEIGHT), Sense::click());
    let hovered = response.hovered();
    let fill = if selected || hovered {
        c.primary_tint
    } else {
        c.card
    };
    let border = if selected || hovered {
        Stroke::new(if selected { 1.5 } else { 1.0 }, c.primary)
    } else {
        Stroke::new(1.0, c.border)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    painter.rect_stroke(
        rect,
        CornerRadius::same(8),
        border,
        egui::StrokeKind::Inside,
    );
    painter.galley(rect.center() - galley.size() / 2.0, galley, color);
    response
}

/// Satırı `width` genişliğinde eşit düğmelere böler; seçim değişirse true.
/// Her satır aynı toplam genişliği kullandığından 2'li, 3'lü ve 4'lü satırların
/// kenarları alt alta hizalanır.
fn chip_row<T: Copy + PartialEq>(
    ui: &mut Ui,
    current: &mut T,
    all: &[T],
    width: f32,
    text: impl Fn(T) -> String,
) -> bool {
    chip_row_sized(ui, current, all, width, text, |_| 13.0)
}

/// `chip_row` gibi; her düğmenin metin boyutu `font_pt` ile seçilir.
fn chip_row_sized<T: Copy + PartialEq>(
    ui: &mut Ui,
    current: &mut T,
    all: &[T],
    width: f32,
    text: impl Fn(T) -> String,
    font_pt: impl Fn(T) -> f32,
) -> bool {
    let n = all.len().max(1) as f32;
    let w = ((width - GAP * (n - 1.0)) / n).floor();
    let before = *current;
    for &v in all {
        if chip(ui, *current == v, &text(v), w, font_pt(v)).clicked() {
            *current = v;
        }
    }
    *current != before
}

/// Renk dairesinin düğme kenarlarından (üst/alt/sol) boşluğu.
const DOT_INSET: f32 = 4.0;
/// Daire ile metin arası boşluk.
const DOT_TEXT_GAP: f32 = 8.0;

/// Yüksekliği `rect`'i üstten ve alttan `DOT_INSET` boşlukla dolduran, sola yaslı daire.
fn paint_dot(ui: &Ui, rect: egui::Rect, color: Color32) {
    let r = (rect.height() / 2.0 - DOT_INSET).max(2.0);
    let center = egui::pos2(rect.left() + DOT_INSET + r, rect.center().y);
    ui.painter().circle_filled(center, r, color);
}

/// `width` genişliğinde açılır liste; seçim değişirse true. Satırlar düğmelerle aynı
/// yükseklikte. `dot` verilirse her seçeneğin başına satır yüksekliğini dolduran bir
/// renk dairesi çizilir (metin karakteri değil çizim).
fn dropdown<T: Copy + PartialEq>(
    ui: &mut Ui,
    id: &str,
    current: &mut T,
    all: &[T],
    width: f32,
    label: impl Fn(T) -> &'static str,
    dot: Option<&dyn Fn(T) -> Color32>,
) -> bool {
    let c = theme::colors(ui.ctx());
    let before = *current;
    // Açılır liste düğmeleriyle aynı yükseklikte olsun.
    ui.spacing_mut().interact_size.y = CHIP_HEIGHT;
    let pad = ui.spacing().button_padding.x;
    let text_x = match dot {
        Some(_) => DOT_INSET + (CHIP_HEIGHT - 2.0 * DOT_INSET) + DOT_TEXT_GAP,
        None => pad,
    };
    // Seçili metin dairenin sağından başlasın (düğmenin kendi sol dolgusu düşülür).
    let lead = (text_x - pad).max(0.0);
    let mut job = LayoutJob::default();
    // PLACEHOLDER: metin, widget'ın kendi (seçili/üzerinde) rengiyle çizilir.
    job.append(
        label(*current),
        lead,
        TextFormat::simple(FontId::proportional(13.0), Color32::PLACEHOLDER),
    );
    let response = ComboBox::from_id_salt(id)
        .selected_text(job)
        .width(width) // dış genişlik
        .height(360.0)
        .show_ui(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            let row_w = ui.available_width();
            for &v in all {
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(row_w, CHIP_HEIGHT), Sense::click());
                let selected = *current == v;
                if selected || resp.hovered() {
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(6), c.primary_tint);
                }
                if let Some(dot) = dot {
                    paint_dot(ui, rect, dot(v));
                }
                let color = if selected { c.primary } else { c.dark_text };
                let galley = ui.painter().layout_no_wrap(
                    label(v).to_owned(),
                    FontId::proportional(13.0),
                    color,
                );
                let pos = egui::pos2(
                    rect.left() + text_x,
                    rect.center().y - galley.size().y / 2.0,
                );
                ui.painter().galley(pos, galley, color);
                if resp.clicked() {
                    *current = v;
                    ui.close();
                }
            }
        })
        .response;
    if let Some(dot) = dot {
        paint_dot(ui, response.rect, dot(*current));
    }
    *current != before
}

/// Dil, tema ve hız sınırı tek bölümde: soldaki etiketler ortak genişlikte,
/// sağdaki düğmeler hepsi aynı toplam genişlikte.
fn general_section(ui: &mut Ui, settings: &mut Settings) -> bool {
    let c = theme::colors(ui.ctx());
    let mut changed = false;
    let dark = ui.ctx().theme() == egui::Theme::Dark;
    section_title(ui, t(K::SecGeneral));

    let labels = [
        t(K::LanguageLabel),
        t(K::ModeLabel),
        t(K::PaletteLabel),
        t(K::FontLabel),
        t(K::SpeedLimitLabel),
        t(K::TabsLabel),
        t(K::CloseLabel),
        t(K::NotifyLabel),
    ];
    let label_w = labels
        .iter()
        .map(|l| {
            ui.painter()
                .layout_no_wrap(l.to_string(), FontId::proportional(13.0), c.dark_text)
                .size()
                .x
        })
        .fold(0.0, f32::max)
        .ceil();
    let content_w = (ui.available_width() - label_w - LABEL_GAP).floor();

    let row = |ui: &mut Ui, label: &str, content: &mut dyn FnMut(&mut Ui)| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            ui.allocate_ui_with_layout(
                egui::vec2(label_w + LABEL_GAP, CHIP_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_width(label_w + LABEL_GAP);
                    ui.label(RichText::new(label).size(13.0).color(c.dark_text));
                },
            );
            content(ui);
        });
    };

    row(ui, labels[0], &mut |ui| {
        // Dil adları her dilde kendi yazımıyla gösterilir. Genişlik renk listesiyle aynı.
        let w = ((content_w - GAP) / 2.0).floor();
        changed |= dropdown(
            ui,
            "language",
            &mut settings.language,
            &[Lang::Tr, Lang::En],
            w,
            |l| match l {
                Lang::Tr => "Türkçe",
                Lang::En => "English",
            },
            None,
        );
    });
    row(ui, labels[1], &mut |ui| {
        changed |= chip_row(
            ui,
            &mut settings.theme_mode,
            ThemeMode::ALL,
            content_w,
            |m| mode_label(m).to_string(),
        );
    });
    row(ui, labels[2], &mut |ui| {
        // İki düğme genişliği: 4'lü satırın ilk iki düğmesiyle hizalı.
        let w = ((content_w - GAP) / 2.0).floor();
        changed |= dropdown(
            ui,
            "palette",
            &mut settings.palette,
            PaletteId::ALL,
            w,
            palette_label,
            Some(&|p| theme::colors_for(p, dark).primary),
        );
    });
    row(ui, labels[3], &mut |ui| {
        // Her düğme kendi yazı boyutunun önizlemesi olarak çizilir.
        changed |= chip_row_sized(
            ui,
            &mut settings.editor_font,
            FontSize::ALL,
            content_w,
            |f| font_label(f).to_string(),
            FontSize::points,
        );
    });
    let mut limit = settings.speed_limit;
    row(ui, labels[4], &mut |ui| {
        if chip_row(ui, &mut limit, SpeedLimit::ALL, content_w, speed_label) {
            changed = true;
        }
    });
    if limit != settings.speed_limit {
        settings.set_speed_limit(limit);
    }
    row(ui, labels[5], &mut |ui| {
        // Hız satırındaki 4'lü düğmelerin ilk ikisiyle aynı genişlik.
        let w = ((content_w - GAP) / 2.0).floor();
        let inner = ui.scope(|ui| {
            chip_row(ui, &mut settings.expand_tabs, &[true, false], w, |on| {
                t(if on { K::TabsOn } else { K::TabsOff }).to_string()
            })
        });
        changed |= inner.inner;
        inner.response.on_hover_text(t(K::TabsTooltip));
    });
    row(ui, labels[6], &mut |ui| {
        let w = ((content_w - GAP) / 2.0).floor();
        let inner = ui.scope(|ui| {
            chip_row(ui, &mut settings.close_to_tray, &[false, true], w, |tray| {
                t(if tray { K::CloseTray } else { K::CloseQuit }).to_string()
            })
        });
        changed |= inner.inner;
        inner.response.on_hover_text(t(K::CloseTooltip));
    });
    row(ui, labels[7], &mut |ui| {
        let w = ((content_w - GAP) / 2.0).floor();
        let inner = ui.scope(|ui| {
            chip_row(ui, &mut settings.notify_done, &[true, false], w, |on| {
                t(if on { K::TabsOn } else { K::TabsOff }).to_string()
            })
        });
        changed |= inner.inner;
        inner.response.on_hover_text(t(K::NotifyTooltip));
    });

    if matches!(settings.speed_limit, SpeedLimit::Fast | SpeedLimit::Turbo) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
            icons::warning(ui.painter(), rect, c.warning);
            ui.label(
                RichText::new(t(K::SpeedWarning))
                    .size(12.5)
                    .color(c.warning),
            );
        });
    }
    changed
}

fn action_label(a: HotkeyAction) -> &'static str {
    match a {
        HotkeyAction::Stop => t(K::ShortcutStop),
        HotkeyAction::Pause => t(K::ShortcutPause),
        HotkeyAction::Clipboard => t(K::ShortcutClipboard),
    }
}

/// Yakalama sırasında basılan tuşu değerlendirir. `Ok(None)`: henüz uygun tuş
/// yok (ör. yalnız değiştirici); `Err`: reddedildi (neden metniyle).
fn captured_shortcut(
    key: egui::Key,
    mods: egui::Modifiers,
    action: HotkeyAction,
    current: &Shortcuts,
) -> Result<Option<Shortcut>, String> {
    let Some(vk) = shortcuts::vk_from_name(key.name()) else {
        return Ok(None);
    };
    let sc = Shortcut {
        ctrl: mods.ctrl,
        alt: mods.alt,
        shift: mods.shift,
        vk,
    };
    if !sc.is_valid() {
        return Err(t(K::ShortcutNeedsMod).to_string());
    }
    if let Some(other) = current.conflict(action, sc) {
        return Err(i18n::shortcut_taken(action_label(other)));
    }
    Ok(Some(sc))
}

/// Durdur, duraklat/devam ve panodan yaz kısayolları. Düğmeye tıklanınca bir
/// sonraki tuş basışı yakalanır.
fn shortcuts_section(
    ui: &mut Ui,
    settings: &mut Settings,
    state: &mut PanelState,
    missing: &[HotkeyAction],
) -> bool {
    let c = theme::colors(ui.ctx());
    let mut changed = false;

    // Yakalama: Esc iptal eder; uygun tuş kaydedilir.
    if let Some(action) = state.capturing {
        let presses: Vec<(egui::Key, egui::Modifiers)> = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        repeat: false,
                        modifiers,
                        ..
                    } => Some((*key, *modifiers)),
                    _ => None,
                })
                .collect()
        });
        for (key, mods) in presses {
            if key == egui::Key::Escape {
                state.capturing = None;
                state.capture_error = None;
                break;
            }
            match captured_shortcut(key, mods, action, &settings.shortcuts) {
                Ok(Some(sc)) => {
                    if settings.shortcuts.get(action) != sc {
                        settings.shortcuts.set(action, sc);
                        changed = true;
                    }
                    state.capturing = None;
                    state.capture_error = None;
                    break;
                }
                Ok(None) => {}
                Err(e) => state.capture_error = Some(e),
            }
        }
    }

    ui.horizontal(|ui| {
        section_title(ui, t(K::SecShortcuts));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let defaults = Shortcuts::default();
            let reset = ui.add_enabled(
                settings.shortcuts != defaults,
                Button::new(RichText::new(t(K::ResetShortcuts)).size(12.0)).small(),
            );
            if reset.clicked() {
                settings.shortcuts = defaults;
                state.capturing = None;
                state.capture_error = None;
                changed = true;
            }
        });
    });

    let label_w = HotkeyAction::ALL
        .iter()
        .map(|&a| {
            ui.painter()
                .layout_no_wrap(
                    action_label(a).to_string(),
                    FontId::proportional(13.0),
                    c.dark_text,
                )
                .size()
                .x
        })
        .fold(0.0, f32::max)
        .ceil();
    let content_w = (ui.available_width() - label_w - LABEL_GAP).floor();
    // Hız satırındaki 4'lü düğmelerin ilk ikisiyle aynı genişlik.
    let chip_w = ((content_w - GAP) / 2.0).floor();

    for action in HotkeyAction::ALL {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            ui.allocate_ui_with_layout(
                egui::vec2(label_w + LABEL_GAP, CHIP_HEIGHT),
                Layout::left_to_right(Align::Center),
                |ui| {
                    ui.set_min_width(label_w + LABEL_GAP);
                    ui.label(
                        RichText::new(action_label(action))
                            .size(13.0)
                            .color(c.dark_text),
                    );
                },
            );
            let active = state.capturing == Some(action);
            let text = if active {
                t(K::PressKey).to_string()
            } else {
                settings.shortcuts.get(action).label()
            };
            let width = if active { content_w } else { chip_w };
            let response = chip(ui, active, &text, width, 13.0).on_hover_text(t(K::ShortcutTip));
            if response.clicked() {
                state.capture_error = None;
                state.capturing = if active { None } else { Some(action) };
            }
            if !active && missing.contains(&action) {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), Sense::hover());
                icons::warning(ui.painter(), rect, c.warning);
                resp.on_hover_text(i18n::hotkey_in_use(&settings.shortcuts.get(action).label()));
            }
        });
    }
    if let (Some(_), Some(err)) = (state.capturing, &state.capture_error) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let (rect, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), Sense::hover());
            icons::warning(ui.painter(), rect, c.warning);
            ui.label(RichText::new(err).size(12.0).color(c.warning));
        });
    }
    changed
}

fn keyboards_section(ui: &mut Ui, settings: &mut Settings, state: &mut PanelState) -> bool {
    let c = theme::colors(ui.ctx());
    section_title(ui, t(K::SecKeyboards));
    let can_remove = settings.can_remove_layout();
    let mut remove = None;
    for l in &settings.custom_layouts {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&l.name).size(13.0).color(c.text))
                .on_hover_text(&l.klid);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if can_remove {
                    if small_icon_button(ui, icons::close)
                        .on_hover_text(t(K::RemoveLayout))
                        .clicked()
                    {
                        remove = Some(l.klid.clone());
                    }
                } else {
                    // Son klavye: ✕ soluk ve tıklanamaz; nedeni ipucunda.
                    let (rect, response) =
                        ui.allocate_exact_size(egui::vec2(24.0, 24.0), Sense::hover());
                    icons::close(ui.painter(), icons::square(rect.center(), 12.0), c.border);
                    response.on_hover_text(t(K::LastLayout));
                }
            });
        });
    }
    let add = Button::new(RichText::new(format!("+ {}", t(K::AddKeyboard))).size(13.0))
        .corner_radius(CornerRadius::same(8));
    if ui.add(add).clicked() {
        state.add_open = true;
        state.query.clear();
        state.picked = None;
        if state.layouts.is_none() {
            state.layouts = Some(crate::win::layout::available_layouts());
        }
        ui.data_mut(|d| d.insert_temp(search_focus_id(), true));
    }
    match remove {
        Some(klid) => {
            settings.remove_layout(&klid);
            true
        }
        None => false,
    }
}

fn search_focus_id() -> Id {
    Id::unique("add_layout_search_focus")
}

/// "Klavye ekle" iletişim kutusu; düzen eklenirse true.
fn add_dialog(ctx: &egui::Context, settings: &mut Settings, state: &mut PanelState) -> bool {
    let c = theme::colors(ctx);
    let taken = taken_klids(settings);
    let mut add: Option<CustomLayout> = None;
    let mut close = false;
    let modal = Modal::new(Id::unique("add_layout_dialog"))
        .frame(panel_frame(ctx))
        .show(ctx, |ui| {
            ui.set_width(ADD_WIDTH);
            if title_row(ui, t(K::AddKeyboard)) {
                close = true;
            }
            let search = ui.add(
                TextEdit::singleline(&mut state.query)
                    .hint_text(t(K::SearchLayouts))
                    .desired_width(f32::INFINITY),
            );
            if ui
                .data_mut(|d| d.remove_temp::<bool>(search_focus_id()))
                .is_some()
            {
                search.request_focus();
            }
            let all = state.layouts.as_deref().unwrap_or(&[]);
            let list = filter_layouts(all, &state.query, &taken);
            Frame::NONE
                .stroke(Stroke::new(1.0, c.border))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::same(4))
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .max_height(260.0)
                        .min_scrolled_height(260.0)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            if list.is_empty() {
                                ui.label(
                                    RichText::new(t(K::NoLayoutMatch)).size(13.0).color(c.muted),
                                );
                            }
                            for l in list {
                                let picked = state.picked.as_deref() == Some(l.klid.as_str());
                                let item =
                                    Button::selectable(picked, RichText::new(&l.name).size(13.0))
                                        .right_text(
                                            RichText::new(&l.klid).size(11.5).color(c.muted),
                                        )
                                        .min_size(egui::vec2(ui.available_width(), 26.0));
                                let r = ui.add(item);
                                if r.clicked() {
                                    state.picked = Some(l.klid.clone());
                                }
                                if r.double_clicked() {
                                    add = Some(l.clone());
                                }
                            }
                        });
                });
            ui.add_space(4.0);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let can_add = state.picked.is_some();
                let ok = Button::new(
                    RichText::new(t(K::Add))
                        .font(theme::semibold(13.5))
                        .color(c.on_primary),
                )
                .fill(c.primary)
                .stroke(Stroke::new(1.0, c.primary))
                .corner_radius(CornerRadius::same(8))
                .min_size(egui::vec2(84.0, 30.0));
                if ui.add_enabled(can_add, ok).clicked() {
                    add = state.picked.as_ref().and_then(|k| {
                        all.iter()
                            .find(|l| &l.klid == k && !taken.contains(&l.klid))
                            .cloned()
                    });
                }
                let cancel = Button::new(RichText::new(t(K::Cancel)).size(13.5))
                    .corner_radius(CornerRadius::same(8))
                    .min_size(egui::vec2(84.0, 30.0));
                if ui.add(cancel).clicked() {
                    close = true;
                }
            });
        });
    if modal.should_close() {
        close = true;
    }
    let added = add.is_some();
    if let Some(l) = add {
        settings.custom_layouts.push(l);
        close = true;
    }
    if close {
        state.add_open = false;
        state.query.clear();
        state.picked = None;
    }
    added
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(klid: &str, name: &str) -> CustomLayout {
        CustomLayout {
            klid: klid.to_string(),
            name: name.to_string(),
        }
    }

    fn sample() -> Vec<CustomLayout> {
        vec![
            l("00000409", "ABD"),
            l("00000407", "Almanca"),
            l("00000807", "İsviçre Almancası"),
            l("0001041F", "Türkçe F"),
            l("0000041F", "Türkçe Q"),
        ]
    }

    fn names(v: Vec<&CustomLayout>) -> Vec<&str> {
        v.into_iter().map(|l| l.name.as_str()).collect()
    }

    #[test]
    fn settings_panel_filter_by_name_case_insensitive() {
        let all = sample();
        assert_eq!(
            names(filter_layouts(&all, "alm", &[])),
            ["Almanca", "İsviçre Almancası"]
        );
        assert_eq!(
            names(filter_layouts(&all, "ALM", &[])),
            ["Almanca", "İsviçre Almancası"]
        );
    }

    #[test]
    fn settings_panel_filter_folds_turkish_letters() {
        let all = sample();
        assert_eq!(
            names(filter_layouts(&all, "turk", &[])),
            ["Türkçe F", "Türkçe Q"]
        );
        assert_eq!(
            names(filter_layouts(&all, "isvic", &[])),
            ["İsviçre Almancası"]
        );
        assert_eq!(names(filter_layouts(&all, "TÜRKÇE F", &[])), ["Türkçe F"]);
    }

    #[test]
    fn settings_panel_filter_by_klid() {
        let all = sample();
        assert_eq!(names(filter_layouts(&all, "0407", &[])), ["Almanca"]);
        assert_eq!(names(filter_layouts(&all, "1041f", &[])), ["Türkçe F"]);
    }

    #[test]
    fn settings_panel_filter_excludes_klids() {
        let all = sample();
        let exclude = vec!["0000041F".to_string(), "00000407".to_string()];
        assert_eq!(
            names(filter_layouts(&all, "", &exclude)),
            ["ABD", "İsviçre Almancası", "Türkçe F"]
        );
        // Küçük harfli KLID de elenir.
        let exclude = vec!["0001041f".to_string()];
        assert_eq!(names(filter_layouts(&all, "turk", &exclude)), ["Türkçe Q"]);
    }

    #[test]
    fn settings_panel_empty_query_lists_all() {
        let all = sample();
        assert_eq!(filter_layouts(&all, "  ", &[]).len(), all.len());
    }

    #[test]
    fn settings_panel_taken_lists_all_layouts() {
        let s = Settings {
            custom_layouts: vec![l("0000041F", "TR-Q"), l("00000407", "Almanca")],
            ..Settings::default()
        };
        assert_eq!(taken_klids(&s), ["0000041F", "00000407"]);
    }
}
