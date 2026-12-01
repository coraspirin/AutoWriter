//! Uygulama: akışı, ayarları, odak takibini, F10 kısayolunu, geri sayım kartını,
//! yazma ve güncelleme iş parçacıklarını egui arayüzüne bağlar.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, ViewportCommand};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, IDYES, MB_DEFBUTTON1, MB_ICONERROR, MB_ICONQUESTION, MB_ICONWARNING, MB_OK,
    MB_YESNO, MESSAGEBOX_STYLE, SW_SHOWNORMAL,
};

use crate::config::{
    APP_NAME, APP_VERSION, HOTKEY_STOP_LABEL, SAFE_PROFILE, UPDATE_CHECK_DELAY,
    UPDATE_CHECK_INTERVAL, WINDOW_TITLE,
};
use crate::flow::{Effect, Flow, Phase};
use crate::focus::FocusTracker;
use crate::hotkey::{spawn_stop_hotkey, HotkeyHandle};
use crate::i18n;
use crate::settings::{self, PaletteId, Settings, SETTINGS_PATH};
use crate::typing::{run_typing, TypingEvent, TypingOptions};
use crate::ui::editor::{self, Action, EditorView, StatusTone, UpdateView};
use crate::ui::overlay::Overlay;
use crate::ui::settings_panel::{self, PanelState};
use crate::ui::theme;
use crate::ui::{about, app_icon};
use crate::updater::{self, ReleaseInfo};
use crate::win::window;

const TICK: Duration = Duration::from_secs(1);
const TYPING_POLL: Duration = Duration::from_millis(100);
const RELEASE_NOTES_MAX_CHARS: usize = 800;

/// Arka plan iş parçacıklarından UI'ya gelen iletiler.
enum AppMsg {
    Stop,
    CheckDone(Result<Option<ReleaseInfo>, String>),
    DownloadPercent(u64),
    Downloaded(Result<PathBuf, String>),
}

/// Typing iş parçacığı bitince (panik dahil) UI'yı uyandırır.
struct RepaintOnDrop(egui::Context);

impl Drop for RepaintOnDrop {
    fn drop(&mut self) {
        self.0.request_repaint();
    }
}

#[derive(Default)]
struct UpdateState {
    view: UpdateView,
    release: Option<ReleaseInfo>,
    checking: bool,
    downloading: bool,
    /// İndirilen exe; "Kuruluyor…" çizildikten sonraki karede kurulur.
    pending_install: Option<PathBuf>,
    install_armed: bool,
}

pub struct AutoWriterApp {
    ctx: egui::Context,
    flow: Flow,
    /// Hata olarak işaretlenen durum metni; metin değişince ton Idle'a döner.
    error_status: Option<String>,
    settings: Settings,
    text: String,
    focus: FocusTracker,
    overlay: Overlay,
    /// Uygulama yaşadıkça kısayol kayıtlı kalır; düşünce kaydı kaldırılır.
    hotkey: Option<HotkeyHandle>,
    cancel: Arc<AtomicBool>,
    own_hwnd: isize,
    msg_tx: Sender<AppMsg>,
    msg_rx: Receiver<AppMsg>,
    typing_rx: Option<Receiver<TypingEvent>>,
    next_tick: Option<Instant>,
    update_check_at: Option<Instant>,
    update: UpdateState,
    allow_close: bool,
    /// Ayarlar paneli açık mı; yazma/geri sayım başlayınca kapanır.
    settings_open: bool,
    /// Hakkında penceresi açık mı.
    about_open: bool,
    panel: PanelState,
}

impl AutoWriterApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        let settings = settings::load_from(SETTINGS_PATH);
        let focus = FocusTracker::new();
        let overlay = Overlay::new();
        apply_appearance(&ctx, &settings, &overlay);
        // Ana pencere tutamacı eframe'in raw-window-handle'ından alınır.
        let own_hwnd = match cc.window_handle().map(|h| h.as_raw()) {
            Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(),
            // Yedek: aksi halde kendi penceremiz hedef sanılabilir.
            _ => window::find_by_title(WINDOW_TITLE),
        };
        if own_hwnd != 0 {
            focus.register_own(own_hwnd);
            // İlk açılışta pencere çalışma alanı yüksekliğine yayılır (genişlik aynı).
            window::fit_height_to_work_area(own_hwnd);
        }
        if overlay.hwnd() != 0 {
            focus.register_own(overlay.hwnd());
        }

        let cancel = Arc::new(AtomicBool::new(false));
        let (msg_tx, msg_rx) = mpsc::channel();
        let mut flow = Flow::new();

        let hotkey = {
            let cancel = Arc::clone(&cancel);
            let tx = msg_tx.clone();
            let ctx = ctx.clone();
            // Yalnızca bayrak + ileti + uyandırma: tutamaca dokunma (kendini join).
            spawn_stop_hotkey(move || {
                cancel.store(true, Ordering::Relaxed);
                let _ = tx.send(AppMsg::Stop);
                ctx.request_repaint();
            })
            .ok()
        };
        let mut error_status = None;
        if hotkey.is_none() {
            flow.status = i18n::hotkey_in_use(HOTKEY_STOP_LABEL);
            error_status = Some(flow.status.clone());
        }

        Self {
            ctx,
            flow,
            error_status,
            settings,
            text: String::new(),
            focus,
            overlay,
            hotkey,
            cancel,
            own_hwnd,
            msg_tx,
            msg_rx,
            typing_rx: None,
            next_tick: None,
            update_check_at: Some(Instant::now() + UPDATE_CHECK_DELAY),
            update: UpdateState::default(),
            allow_close: false,
            settings_open: false,
            about_open: false,
            panel: PanelState::default(),
        }
    }

    // --- Akış -------------------------------------------------------------

    fn apply(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::StartCountdown => {
                    self.cancel.store(false, Ordering::Relaxed);
                    self.next_tick = Some(Instant::now() + TICK);
                }
                Effect::ShowCountdown(n) => self.overlay.show(n),
                Effect::HideOverlay => {
                    self.overlay.hide();
                    self.next_tick = None;
                }
                Effect::StartTyping(text) => self.start_typing(text),
                Effect::Cancel => self.cancel.store(true, Ordering::Relaxed),
                Effect::Quit => self.quit(),
            }
        }
    }

    fn start_typing(&mut self, text: String) {
        if let Some(h) = &self.hotkey {
            h.arm();
        }
        self.cancel.store(false, Ordering::Relaxed);
        self.focus.lock_target();
        let total = text.chars().count();
        // İlk kart için kaba tahmin; gerçek tablo yazma iş parçacığından gelir.
        let rough = Duration::from_secs_f64(total as f64 / f64::from(self.settings.cps.max(1)));
        self.set_progress(0, total, rough);

        let layout_klid = self.settings.klid_for(&self.settings.target_layout);
        let opts = TypingOptions {
            cps: self.settings.cps,
            clear_auto_indent: self.settings.clear_auto_indent,
            profile: SAFE_PROFILE,
        };
        let focus = self.focus.clone();
        let focus_ok: Arc<dyn Fn() -> bool + Send + Sync> =
            Arc::new(move || focus.is_target_focused());
        let cancel = Arc::clone(&self.cancel);
        let (tx, rx) = mpsc::channel();
        let wake = RepaintOnDrop(self.ctx.clone());
        std::thread::spawn(move || {
            let _wake = wake;
            run_typing(text, layout_klid, opts, cancel, focus_ok, tx);
        });
        self.typing_rx = Some(rx);
    }

    fn set_progress(&mut self, done: usize, total: usize, remaining: Duration) {
        if total == 0 {
            return;
        }
        // Sayaç ve kalan süre ekrandaki kartta; durum satırı kısa kalır.
        self.overlay.show_progress(done, total, remaining);
        // Durdurma/kapatma isteğinden sonra "Durduruluyor..." yazısı ezilmesin.
        if !self.cancel.load(Ordering::Relaxed) {
            self.flow.status = format!("{}…", i18n::t(i18n::K::Typing));
        }
    }

    fn poll_typing(&mut self) {
        let Some(rx) = &self.typing_rx else {
            return;
        };
        let mut finished = None;
        let mut latest = None;
        loop {
            match rx.try_recv() {
                Ok(TypingEvent::Progress {
                    done,
                    total,
                    remaining,
                }) => latest = Some((done, total, remaining)),
                Ok(TypingEvent::Finished {
                    ok,
                    message,
                    cancelled,
                }) => {
                    finished = Some((ok, message, cancelled));
                    break;
                }
                Err(TryRecvError::Empty) => break,
                // Finished gelmeden kanal kapandı: yazma iş parçacığı panikledi.
                Err(TryRecvError::Disconnected) => {
                    finished = Some((false, i18n::t(i18n::K::Unexpected).to_string(), false));
                    break;
                }
            }
        }
        if let Some((done, total, remaining)) = latest {
            self.set_progress(done, total, remaining);
        }
        if let Some((ok, message, cancelled)) = finished {
            self.finish_typing(ok, message, cancelled);
        }
    }

    fn finish_typing(&mut self, ok: bool, message: String, cancelled: bool) {
        if let Some(h) = &self.hotkey {
            h.disarm();
        }
        self.typing_rx = None;
        self.overlay.hide();
        self.cancel.store(false, Ordering::Relaxed);
        self.focus.release_target();
        let effects = self.flow.finished(ok, message.clone(), cancelled);
        let quitting = effects.contains(&Effect::Quit);
        if !quitting && !ok && !cancelled {
            self.error_status = Some(self.flow.status.clone());
        }
        self.apply(effects);
        if !quitting && !ok && !cancelled {
            self.message_box(APP_NAME, &message, MB_OK | MB_ICONERROR);
        }
    }

    fn quit(&mut self) {
        self.overlay.hide();
        self.next_tick = None;
        self.allow_close = true;
        self.ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn handle_close_request(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            let effects = self.flow.close();
            self.apply(effects);
        }
    }

    fn advance_countdown(&mut self, ctx: &egui::Context) {
        let Some(at) = self.next_tick else {
            return;
        };
        let now = Instant::now();
        if now >= at {
            self.next_tick = Some(at + TICK);
            let effects = self.flow.tick();
            self.apply(effects);
        }
        if let Some(at) = self.next_tick {
            ctx.request_repaint_after(at.saturating_duration_since(Instant::now()));
        }
    }

    // --- Güncelleme -------------------------------------------------------

    fn check_updates(&mut self) {
        // İndirilen sürüm kurulmayı beklerken denetim görünümü bozmasın.
        if self.update.checking || self.update.downloading || self.update.pending_install.is_some()
        {
            return;
        }
        // Bir sonraki otomatik denetim bundan bir aralık sonra (elle denetim de sıfırlar).
        self.update_check_at = Some(Instant::now() + UPDATE_CHECK_INTERVAL);
        self.update.checking = true;
        self.update.view = UpdateView::Checking;
        let tx = self.msg_tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(AppMsg::CheckDone(updater::check_for_update()));
            ctx.request_repaint();
        });
    }

    fn on_check_done(&mut self, result: Result<Option<ReleaseInfo>, String>) {
        self.update.checking = false;
        self.update.view = match result {
            Ok(None) => {
                self.update.release = None;
                UpdateView::UpToDate
            }
            Ok(Some(release)) => {
                let view = UpdateView::Available(release.version.clone());
                self.update.release = Some(release);
                view
            }
            // Daha önce yeni sürüm bulunduysa onu göstermeye devam et.
            Err(_) => match &self.update.release {
                Some(r) => UpdateView::Available(r.version.clone()),
                None => UpdateView::Failed,
            },
        };
    }

    fn request_update(&mut self) {
        let Some(release) = self.update.release.clone() else {
            return;
        };
        if self.update.downloading {
            return;
        }
        if self.flow.is_busy() {
            self.flow.status = i18n::t(i18n::K::WaitTypingUpdate).into();
            return;
        }
        if !updater::can_self_install() {
            // Geliştirme derlemesi: exe değiştirilemez, sürüm sayfasını aç.
            open_url(&release.page_url);
            return;
        }

        let mut notes = release.notes.clone();
        if notes.chars().count() > RELEASE_NOTES_MAX_CHARS {
            notes = notes
                .chars()
                .take(RELEASE_NOTES_MAX_CHARS)
                .collect::<String>();
            notes = format!("{}…", notes.trim_end());
        }
        let mut message = format!(
            "{}: v{}\n{}: v{APP_VERSION}\n\n",
            i18n::t(i18n::K::NewVersion),
            release.version,
            i18n::t(i18n::K::CurrentVersion)
        );
        if !notes.is_empty() {
            message.push_str(&format!("{notes}\n\n"));
        }
        message.push_str(i18n::t(i18n::K::InstallQuestion));
        let answer = self.message_box(
            &format!("{APP_NAME} – {}", i18n::t(i18n::K::UpdateTitle)),
            &message,
            MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON1,
        );
        if answer != IDYES.0 {
            return;
        }

        self.update.downloading = true;
        self.update.view = UpdateView::Working(Self::downloading_text(0));
        let tx = self.msg_tx.clone();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            // Geri çağrı her okumada gelir; yalnızca tam yüzde değişince bildir.
            let mut last_percent = None;
            let result = updater::download(&release, |received, total| {
                if total == 0 {
                    return;
                }
                let percent = received * 100 / total;
                if last_percent != Some(percent) {
                    last_percent = Some(percent);
                    let _ = tx.send(AppMsg::DownloadPercent(percent));
                    ctx.request_repaint();
                }
            });
            let _ = tx.send(AppMsg::Downloaded(result));
            ctx.request_repaint();
        });
    }

    fn downloading_text(p: u64) -> String {
        format!("{}… {}", i18n::t(i18n::K::Downloading), i18n::percent(p))
    }

    fn on_downloaded(&mut self, result: Result<PathBuf, String>) {
        match result {
            Ok(path) => {
                self.update.view = UpdateView::Working(i18n::installing_text());
                self.update.pending_install = Some(path);
            }
            Err(e) => self.on_update_failed(&e),
        }
    }

    fn install(&mut self, path: PathBuf) {
        match updater::install_and_restart(&path) {
            Ok(()) => self.quit(),
            Err(e) => self.on_update_failed(&e),
        }
    }

    fn on_update_failed(&mut self, message: &str) {
        self.update.downloading = false;
        let page = match &self.update.release {
            Some(r) => {
                self.update.view = UpdateView::Available(r.version.clone());
                r.page_url.clone()
            }
            None => String::new(),
        };
        self.message_box(
            &format!("{APP_NAME} – {}", i18n::t(i18n::K::UpdateTitle)),
            &format!("{message}\n\n{}\n{page}", i18n::t(i18n::K::ManualDownload)),
            MB_OK | MB_ICONWARNING,
        );
    }

    // --- Yardımcılar ------------------------------------------------------

    fn poll_messages(&mut self) {
        while let Ok(msg) = self.msg_rx.try_recv() {
            match msg {
                AppMsg::Stop => {
                    let effects = self.flow.stop();
                    self.apply(effects);
                }
                AppMsg::CheckDone(result) => self.on_check_done(result),
                AppMsg::DownloadPercent(p) => {
                    self.update.view = UpdateView::Working(Self::downloading_text(p));
                }
                AppMsg::Downloaded(result) => self.on_downloaded(result),
            }
        }
    }

    fn handle_action(&mut self, action: Action) {
        match action {
            Action::Run => {
                let effects = self.flow.run(&self.text);
                self.apply(effects);
            }
            Action::Stop => {
                let effects = self.flow.stop();
                self.apply(effects);
            }
            // Ana ekrandaki değişiklikler yalnızca kaydedilir; görünüm değişmez.
            Action::SettingsChanged => settings::save_to(SETTINGS_PATH, &self.settings),
            Action::OpenSettings => {
                if !self.flow.is_busy() {
                    self.settings_open = true;
                }
            }
            Action::OpenAbout => {
                if !self.flow.is_busy() {
                    self.about_open = true;
                }
            }
            Action::CheckUpdates => self.check_updates(),
            Action::Update => self.request_update(),
        }
    }

    fn close_settings(&mut self) {
        self.settings_open = false;
        self.panel = PanelState::default();
    }

    /// Ana pencereye bağlı yerel ileti kutusu; basılan düğmenin kimliğini döner.
    fn message_box(&self, title: &str, text: &str, style: MESSAGEBOX_STYLE) -> i32 {
        let owner = (self.own_hwnd != 0).then_some(HWND(self.own_hwnd as *mut _));
        // SAFETY: HSTRING'ler çağrı boyunca canlı ve NUL sonlandırılmış.
        unsafe { MessageBoxW(owner, &HSTRING::from(text), &HSTRING::from(title), style).0 }
    }
}

/// Tema, dil ve ilerleme kartı vurgusunu ayarlara göre uygular.
fn apply_appearance(ctx: &egui::Context, settings: &Settings, overlay: &Overlay) {
    theme::apply(ctx, settings.theme_mode, settings.palette);
    i18n::set_lang(settings.language);
    overlay.set_accent(theme::accent_rgb(settings.palette));
    set_window_icon(ctx, settings.palette);
    ctx.request_repaint();
}

/// Pencere ikonunu paletin rengiyle yeniden çizer; palet değişmediyse dokunmaz.
fn set_window_icon(ctx: &egui::Context, palette: PaletteId) {
    let id = egui::Id::unique("window_icon_palette");
    if ctx.data(|d| d.get_temp::<PaletteId>(id)) == Some(palette) {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(id, palette));
    let primary = theme::colors_for(palette, false).primary;
    let icon = app_icon::render(primary, app_icon::ICON_PX);
    ctx.send_viewport_cmd(ViewportCommand::Icon(Some(Arc::new(icon))));
}

/// Boşta durum satırını geçerli dilde yeniden kurar; (durum, hata işareti) döner.
/// Kısayol kaydı başarısızsa uyarı, değilse "Hazır" gösterilir; eski duruma eşit
/// bayat hata işareti temizlenir.
fn refresh_idle_status(
    hotkey_missing: bool,
    status: &str,
    error: Option<String>,
) -> (String, Option<String>) {
    if hotkey_missing && error.as_deref() == Some(status) {
        let warn = i18n::hotkey_in_use(HOTKEY_STOP_LABEL);
        return (warn.clone(), Some(warn));
    }
    let error = error.filter(|e| e != status);
    (i18n::t(i18n::K::Ready).to_string(), error)
}

fn open_url(url: &str) {
    // SAFETY: HSTRING'ler çağrı boyunca canlı; sonuç yalnızca bilgi amaçlı.
    unsafe {
        ShellExecuteW(
            None,
            &HSTRING::from("open"),
            &HSTRING::from(url),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

impl eframe::App for AutoWriterApp {
    /// Pencere simge durumundayken de çağrılır: yazma bitişi, F10 ve
    /// güncelleme iletileri arayüz gizliyken de işlenir.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.handle_close_request(ctx);
        self.poll_messages();
        self.poll_typing();
        self.advance_countdown(ctx);

        if let Some(at) = self.update_check_at {
            if Instant::now() >= at {
                self.update_check_at = None;
                self.check_updates();
            } else {
                ctx.request_repaint_after(at.saturating_duration_since(Instant::now()));
            }
        }
        if self.update.pending_install.is_some() && self.flow.is_busy() {
            // Geri sayım/yazma sürerken kurulum bekler; Idle olunca devam eder.
            self.update.view = UpdateView::Working(i18n::t(i18n::K::InstallingAfterTyping).into());
        } else if self.update.install_armed {
            self.update.install_armed = false;
            if let Some(path) = self.update.pending_install.take() {
                self.update.view = UpdateView::Working(i18n::installing_text());
                self.install(path);
            }
        }
        if self.flow.phase == Phase::Typing {
            ctx.request_repaint_after(TYPING_POLL);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let actions = editor::show(
            ui,
            EditorView {
                text: &mut self.text,
                settings: &mut self.settings,
                status: &self.flow.status,
                busy: self.flow.is_busy(),
                tone: if self.error_status.as_deref() == Some(self.flow.status.as_str()) {
                    StatusTone::Error
                } else if self.flow.is_busy() {
                    StatusTone::Busy
                } else {
                    StatusTone::Idle
                },
                update: &self.update.view,
            },
        );
        for action in actions {
            self.handle_action(action);
        }
        // Geri sayım yalnız Idle'dan başlar; yine de meşgulken panel açık kalmaz.
        if self.flow.is_busy() {
            self.close_settings();
            self.about_open = false;
        }
        if self.about_open && about::show(ui.ctx()) {
            self.about_open = false;
        }
        if self.settings_open {
            let old_lang = self.settings.language;
            let result = settings_panel::show(ui.ctx(), &mut self.settings, &mut self.panel);
            if result.changed {
                self.handle_action(Action::SettingsChanged);
                // Görünüm (tema/dil/vurgu) yalnızca ayarlar panelinden değişir.
                apply_appearance(&self.ctx, &self.settings, &self.overlay);
                if old_lang != self.settings.language && !self.flow.is_busy() {
                    // Bekleyen durum satırını yeni dilde yeniden kur.
                    let (status, error) = refresh_idle_status(
                        self.hotkey.is_none(),
                        &self.flow.status,
                        self.error_status.take(),
                    );
                    self.flow.status = status;
                    self.error_status = error;
                }
            }
            if result.close {
                self.close_settings();
            }
        }
        if self.update.pending_install.is_some() {
            // "Kuruluyor…" bu karede çizildi; kurulum bir sonraki karede.
            self.update.install_armed = true;
            if !self.flow.is_busy() {
                ui.ctx().request_repaint();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refresh_status_rebuilds_ready_and_clears_stale_error() {
        let (st, err) = refresh_idle_status(false, "eski", Some("eski".into()));
        assert_eq!(st, i18n::t(i18n::K::Ready));
        assert_eq!(err, None);
        let (_, err) = refresh_idle_status(false, "x", Some("başka".into()));
        assert_eq!(err.as_deref(), Some("başka"));
    }

    #[test]
    fn refresh_status_rebuilds_hotkey_warning() {
        let (st, err) = refresh_idle_status(true, "eski", Some("eski".into()));
        assert_eq!(st, i18n::hotkey_in_use(HOTKEY_STOP_LABEL));
        assert_eq!(err, Some(st));
    }
}
