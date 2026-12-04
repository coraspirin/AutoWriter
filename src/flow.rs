//! Arayüzden bağımsız yazma akışı: geri sayım, yazma, duraklatma, durdurma, kapatma.

use crate::config::COUNTDOWN_SECONDS;
use crate::i18n::{t, K};
use crate::shortcuts::{label, HotkeyAction};
use crate::text::prepare_text;
use crate::typing::PauseReason;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Countdown {
        remaining: u32,
    },
    Typing,
    /// Yazma duraklatıldı; kalan metin bekliyor.
    Paused,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    StartCountdown,
    ShowCountdown(u32),
    HideOverlay,
    /// `text`: işin `offset`. karakterinden sonrası; `total`: işin tamamı.
    StartTyping {
        text: String,
        offset: usize,
        total: usize,
    },
    /// Yazma iş parçacığından duraklamasını iste.
    RequestPause,
    /// Duraklatılmış kartı göster (geri sayımı durdurur).
    ShowPaused {
        done: usize,
        total: usize,
    },
    Cancel,
    Quit,
}

pub struct Flow {
    pub phase: Phase,
    pub status: String,
    pending_exit: bool,
    /// Hazırlanmış metnin tamamı; iş bitene kadar tutulur.
    job: String,
    job_total: usize,
    /// İşin şimdiye dek yazılmış karakter sayısı.
    offset: usize,
}

impl Flow {
    pub fn new() -> Self {
        Self {
            phase: Phase::Idle,
            status: t(K::Ready).to_string(),
            pending_exit: false,
            job: String::new(),
            job_total: 0,
            offset: 0,
        }
    }

    pub fn is_busy(&self) -> bool {
        self.phase != Phase::Idle
    }

    pub fn is_paused(&self) -> bool {
        self.phase == Phase::Paused
    }

    /// `expand_tabs`: tab'lar boşluğa çevrilsin mi (ayar).
    pub fn run(&mut self, raw: &str, expand_tabs: bool) -> Vec<Effect> {
        if self.is_busy() {
            self.status = t(K::AlreadyRunning).to_string();
            return Vec::new();
        }
        let prepared = prepare_text(raw, expand_tabs);
        if prepared.is_empty() {
            self.status = t(K::EnterTextFirst).to_string();
            return Vec::new();
        }
        self.job_total = prepared.chars().count();
        self.job = prepared;
        self.offset = 0;
        self.enter_countdown(COUNTDOWN_SECONDS);
        vec![
            Effect::StartCountdown,
            Effect::ShowCountdown(COUNTDOWN_SECONDS),
        ]
    }

    /// Saniyede bir çağrılır.
    pub fn tick(&mut self) -> Vec<Effect> {
        let Phase::Countdown { remaining } = self.phase else {
            return Vec::new();
        };
        let remaining = remaining.saturating_sub(1);
        if remaining > 0 {
            self.enter_countdown(remaining);
            return vec![Effect::ShowCountdown(remaining)];
        }
        vec![Effect::HideOverlay, self.start_typing()]
    }

    /// Panodan yaz: geri sayım olmadan hemen başlar (kullanıcı zaten hedef
    /// pencerede kısayola bastı).
    pub fn run_now(&mut self, raw: &str, expand_tabs: bool) -> Vec<Effect> {
        if self.is_busy() {
            self.status = t(K::AlreadyRunning).to_string();
            return Vec::new();
        }
        let prepared = prepare_text(raw, expand_tabs);
        if prepared.is_empty() {
            self.status = t(K::ClipboardEmpty).to_string();
            return Vec::new();
        }
        self.job_total = prepared.chars().count();
        self.job = prepared;
        self.offset = 0;
        vec![self.start_typing()]
    }

    fn start_typing(&mut self) -> Effect {
        self.phase = Phase::Typing;
        self.status = format!(
            "{}... ({})",
            t(K::Typing),
            crate::i18n::keys_hint(
                false,
                &label(HotkeyAction::Pause),
                &label(HotkeyAction::Stop)
            )
        );
        Effect::StartTyping {
            text: self.job.chars().skip(self.offset).collect(),
            offset: self.offset,
            total: self.job_total,
        }
    }

    /// F9: duraklatılmışsa devam, değilse duraklat.
    pub fn toggle_pause(&mut self) -> Vec<Effect> {
        if self.is_paused() {
            self.resume()
        } else {
            self.pause()
        }
    }

    /// Duraklat düğmesi. Zaten duraklatılmışsa bir şey yapmaz (düğmeye basan
    /// fare tıklaması yazmayı çoktan duraklatmış olabilir).
    pub fn pause(&mut self) -> Vec<Effect> {
        match self.phase {
            Phase::Idle | Phase::Paused => Vec::new(),
            Phase::Typing => vec![Effect::RequestPause],
            Phase::Countdown { .. } => {
                self.phase = Phase::Paused;
                self.status = paused_status(PauseReason::Request);
                vec![self.show_paused()]
            }
        }
    }

    /// Devam: geri sayımın ardından kalan metin yazılır.
    pub fn resume(&mut self) -> Vec<Effect> {
        if !self.is_paused() {
            return Vec::new();
        }
        self.enter_countdown(COUNTDOWN_SECONDS);
        vec![
            Effect::StartCountdown,
            Effect::ShowCountdown(COUNTDOWN_SECONDS),
        ]
    }

    /// Yazma iş parçacığı duraklayıp bitti; `done` o çalıştırmaya göredir.
    pub fn paused(&mut self, done: usize, reason: PauseReason) -> Vec<Effect> {
        if self.phase != Phase::Typing {
            return Vec::new();
        }
        self.offset = (self.offset + done).min(self.job_total);
        if self.pending_exit {
            self.clear_job();
            return vec![Effect::Quit];
        }
        self.phase = Phase::Paused;
        self.status = paused_status(reason);
        vec![self.show_paused()]
    }

    pub fn stop(&mut self) -> Vec<Effect> {
        match self.phase {
            Phase::Countdown { .. } | Phase::Paused => {
                self.clear_job();
                self.status = t(K::Cancelled).to_string();
                vec![Effect::HideOverlay]
            }
            Phase::Typing => {
                self.status = t(K::Stopping).to_string();
                vec![Effect::Cancel]
            }
            Phase::Idle => {
                self.status = t(K::Ready).to_string();
                Vec::new()
            }
        }
    }

    /// Pencere kapatılmak istendi. Yazma sürüyorsa önce iptal edilir;
    /// `finished` geldiğinde çıkılır.
    pub fn close(&mut self) -> Vec<Effect> {
        match self.phase {
            Phase::Typing => {
                self.pending_exit = true;
                self.status = t(K::Closing).to_string();
                vec![Effect::Cancel]
            }
            Phase::Countdown { .. } | Phase::Paused => {
                self.clear_job();
                vec![Effect::HideOverlay, Effect::Quit]
            }
            Phase::Idle => vec![Effect::Quit],
        }
    }

    /// Yazma iş parçacığı bitti (başarı, iptal ya da hata).
    pub fn finished(&mut self, ok: bool, msg: String, cancelled: bool) -> Vec<Effect> {
        self.clear_job();
        if self.pending_exit {
            return vec![Effect::Quit];
        }
        self.status = if ok || cancelled {
            msg
        } else {
            format!("{}: {msg}", t(K::TypingError))
        };
        Vec::new()
    }

    fn show_paused(&self) -> Effect {
        Effect::ShowPaused {
            done: self.offset,
            total: self.job_total,
        }
    }

    fn enter_countdown(&mut self, remaining: u32) {
        self.phase = Phase::Countdown { remaining };
        self.status = format!("{}: {remaining} {}", t(K::CountdownStatus), t(K::UnitSec));
    }

    fn clear_job(&mut self) {
        self.phase = Phase::Idle;
        self.job.clear();
        self.job_total = 0;
        self.offset = 0;
    }
}

fn paused_status(reason: PauseReason) -> String {
    let base = t(match reason {
        PauseReason::Request => K::PausedByRequest,
        PauseReason::UserInput => K::PausedByInput,
        PauseReason::FocusLost => K::PausedByFocus,
    });
    format!(
        "{base} {}",
        crate::i18n::resume_hint(&label(HotkeyAction::Pause))
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{self, Lang};

    /// Dil genel olduğundan metin karşılaştıran testler kilit altında çalışır.
    fn lock() -> std::sync::MutexGuard<'static, ()> {
        i18n::tests::LOCK.lock().unwrap_or_else(|e| e.into_inner())
    }

    #[test]
    fn english_status_texts() {
        let _g = lock();
        struct Reset;
        impl Drop for Reset {
            fn drop(&mut self) {
                i18n::set_lang(Lang::Tr);
            }
        }
        let _r = Reset;
        i18n::set_lang(Lang::En);
        let mut f = Flow::new();
        assert_eq!(f.status, "Ready");
        assert!(f.run("", true).is_empty());
        assert_eq!(f.status, "Enter the text to type first.");
    }

    fn typing_flow() -> Flow {
        let mut f = Flow::new();
        f.run("a\tb", true);
        for _ in 0..4 {
            f.tick();
        }
        assert_eq!(f.phase, Phase::Typing);
        f
    }

    #[test]
    fn run_empty_sets_status_without_effects() {
        let _g = lock();
        let mut f = Flow::new();
        assert!(f.run("", true).is_empty());
        assert_eq!(f.status, t(K::EnterTextFirst));
        assert_eq!(f.phase, Phase::Idle);
    }

    #[test]
    fn run_starts_countdown() {
        let _g = lock();
        let mut f = Flow::new();
        assert_eq!(
            f.run("a\tb", true),
            vec![Effect::StartCountdown, Effect::ShowCountdown(4)]
        );
        assert_eq!(f.phase, Phase::Countdown { remaining: 4 });
        assert!(f.is_busy());
    }

    #[test]
    fn four_ticks_start_typing_with_prepared_text() {
        let _g = lock();
        let mut f = Flow::new();
        f.run("a\tb", true);
        assert_eq!(f.tick(), vec![Effect::ShowCountdown(3)]);
        assert_eq!(f.tick(), vec![Effect::ShowCountdown(2)]);
        assert_eq!(f.tick(), vec![Effect::ShowCountdown(1)]);
        assert_eq!(
            f.tick(),
            vec![
                Effect::HideOverlay,
                Effect::StartTyping {
                    text: "a   b".to_string(),
                    offset: 0,
                    total: 5
                }
            ]
        );
        assert_eq!(f.phase, Phase::Typing);
        assert_eq!(f.status, "Yazılıyor... (F9 duraklat · F10 durdur)");
    }

    #[test]
    fn stop_during_countdown_returns_to_idle() {
        let _g = lock();
        let mut f = Flow::new();
        f.run("abc", true);
        f.tick();
        assert_eq!(f.stop(), vec![Effect::HideOverlay]);
        assert_eq!(f.phase, Phase::Idle);
        assert_eq!(f.status, t(K::Cancelled));
        assert!(f.tick().is_empty());
    }

    #[test]
    fn stop_while_typing_cancels() {
        let _g = lock();
        let mut f = typing_flow();
        assert_eq!(f.stop(), vec![Effect::Cancel]);
        assert_eq!(f.status, t(K::Stopping));
    }

    #[test]
    fn stop_while_idle_reports_ready() {
        let _g = lock();
        let mut f = Flow::new();
        assert!(f.stop().is_empty());
        assert_eq!(f.status, t(K::Ready));
    }

    #[test]
    fn close_while_typing_quits_after_finish() {
        let _g = lock();
        let mut f = typing_flow();
        assert_eq!(f.close(), vec![Effect::Cancel]);
        assert_eq!(f.status, t(K::Closing));
        assert_eq!(
            f.finished(false, "İşlem durduruldu.".to_string(), true),
            vec![Effect::Quit]
        );
    }

    #[test]
    fn close_while_idle_quits() {
        let _g = lock();
        let mut f = Flow::new();
        assert_eq!(f.close(), vec![Effect::Quit]);
    }

    #[test]
    fn run_while_countdown_is_refused() {
        let _g = lock();
        let mut f = Flow::new();
        f.run("abc", true);
        assert!(f.run("xyz", true).is_empty());
        assert_eq!(f.status, t(K::AlreadyRunning));
        assert_eq!(f.phase, Phase::Countdown { remaining: 4 });
    }

    #[test]
    fn finished_with_error_reports_message() {
        let _g = lock();
        let mut f = typing_flow();
        assert!(f.finished(false, "x".to_string(), false).is_empty());
        assert_eq!(f.status, format!("{}: x", t(K::TypingError)));
        assert_eq!(f.phase, Phase::Idle);
        assert!(!f.is_busy());
    }

    #[test]
    fn finished_ok_or_cancelled_shows_message() {
        let _g = lock();
        let mut f = typing_flow();
        f.finished(true, "Yazma işlemi tamamlandı".to_string(), false);
        assert_eq!(f.status, "Yazma işlemi tamamlandı");
        let mut f = typing_flow();
        f.finished(false, "İşlem durduruldu.".to_string(), true);
        assert_eq!(f.status, "İşlem durduruldu.");
    }

    fn ticks(f: &mut Flow) -> Vec<Effect> {
        let mut last = Vec::new();
        for _ in 0..COUNTDOWN_SECONDS {
            last = f.tick();
        }
        last
    }

    #[test]
    fn pause_then_resume_continues_from_offset() {
        let _g = lock();
        let mut f = Flow::new();
        f.run("abcdef", true);
        ticks(&mut f);
        assert_eq!(f.toggle_pause(), vec![Effect::RequestPause]);
        assert_eq!(f.phase, Phase::Typing);
        assert_eq!(
            f.paused(2, PauseReason::Request),
            vec![Effect::ShowPaused { done: 2, total: 6 }]
        );
        assert!(f.is_paused());
        assert!(f.is_busy());
        assert_eq!(f.status, "Duraklatıldı. Devam için F9.");
        assert_eq!(
            f.toggle_pause(),
            vec![
                Effect::StartCountdown,
                Effect::ShowCountdown(COUNTDOWN_SECONDS)
            ]
        );
        assert_eq!(
            ticks(&mut f),
            vec![
                Effect::HideOverlay,
                Effect::StartTyping {
                    text: "cdef".into(),
                    offset: 2,
                    total: 6
                }
            ]
        );
        // İkinci duraklatma ofseti biriktirir.
        f.paused(3, PauseReason::FocusLost);
        assert_eq!(f.status, paused_status(PauseReason::FocusLost));
        f.toggle_pause();
        assert_eq!(
            ticks(&mut f)[1],
            Effect::StartTyping {
                text: "f".into(),
                offset: 5,
                total: 6
            }
        );
    }

    #[test]
    fn pause_during_countdown_holds_then_resumes() {
        let _g = lock();
        let mut f = Flow::new();
        f.run("abc", true);
        f.tick();
        assert_eq!(
            f.toggle_pause(),
            vec![Effect::ShowPaused { done: 0, total: 3 }]
        );
        assert!(f.tick().is_empty());
        f.toggle_pause();
        assert_eq!(f.phase, Phase::Countdown { remaining: 4 });
    }

    #[test]
    fn stop_while_paused_returns_to_idle() {
        let _g = lock();
        let mut f = typing_flow();
        f.paused(1, PauseReason::UserInput);
        assert_eq!(f.status, paused_status(PauseReason::UserInput));
        assert_eq!(f.stop(), vec![Effect::HideOverlay]);
        assert_eq!(f.phase, Phase::Idle);
        assert_eq!(f.status, t(K::Cancelled));
        assert!(f.toggle_pause().is_empty());
    }

    #[test]
    fn close_while_paused_quits() {
        let _g = lock();
        let mut f = typing_flow();
        f.paused(1, PauseReason::Request);
        assert_eq!(f.close(), vec![Effect::HideOverlay, Effect::Quit]);
    }

    #[test]
    fn pause_arriving_after_close_request_quits() {
        let _g = lock();
        let mut f = typing_flow();
        f.close();
        assert_eq!(f.paused(1, PauseReason::Request), vec![Effect::Quit]);
    }

    #[test]
    fn stale_pause_event_is_ignored_when_not_typing() {
        let _g = lock();
        let mut f = Flow::new();
        assert!(f.paused(3, PauseReason::Request).is_empty());
        assert_eq!(f.phase, Phase::Idle);
    }

    #[test]
    fn pause_and_resume_buttons_are_idempotent() {
        let _g = lock();
        let mut f = typing_flow();
        assert!(f.resume().is_empty());
        f.paused(1, PauseReason::UserInput);
        // Tıklama yazmayı zaten duraklattı; "Duraklat" düğmesi devam ettirmemeli.
        assert!(f.pause().is_empty());
        assert!(f.is_paused());
        assert_eq!(f.resume()[0], Effect::StartCountdown);
        assert!(f.resume().is_empty());
    }

    #[test]
    fn run_now_starts_typing_without_countdown() {
        let _g = lock();
        let mut f = Flow::new();
        assert_eq!(
            f.run_now("x\ty", false),
            vec![Effect::StartTyping {
                text: "x\ty".into(),
                offset: 0,
                total: 3
            }]
        );
        assert_eq!(f.phase, Phase::Typing);
        assert!(f.run_now("z", true).is_empty());
        assert_eq!(f.status, t(K::AlreadyRunning));
    }

    #[test]
    fn run_now_with_empty_clipboard_reports() {
        let _g = lock();
        let mut f = Flow::new();
        assert!(f.run_now("\u{8}", true).is_empty());
        assert_eq!(f.status, t(K::ClipboardEmpty));
        assert!(!f.is_busy());
    }
}
