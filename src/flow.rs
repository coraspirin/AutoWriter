//! Arayüzden bağımsız yazma akışı: geri sayım, yazma, durdurma, kapatma.

use crate::config::{COUNTDOWN_SECONDS, HOTKEY_STOP_LABEL};
use crate::i18n::{t, K};
use crate::text::prepare_text;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Countdown { remaining: u32 },
    Typing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    StartCountdown,
    ShowCountdown(u32),
    HideOverlay,
    StartTyping(String),
    Cancel,
    Quit,
}

pub struct Flow {
    pub phase: Phase,
    pub status: String,
    pending_exit: bool,
    pending_text: String,
}

impl Flow {
    pub fn new() -> Self {
        Self {
            phase: Phase::Idle,
            status: t(K::Ready).to_string(),
            pending_exit: false,
            pending_text: String::new(),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.phase != Phase::Idle
    }

    pub fn run(&mut self, raw: &str) -> Vec<Effect> {
        if self.is_busy() {
            self.status = t(K::AlreadyRunning).to_string();
            return Vec::new();
        }
        let prepared = prepare_text(raw);
        if prepared.is_empty() {
            self.status = t(K::EnterTextFirst).to_string();
            return Vec::new();
        }
        self.pending_text = prepared;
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
        self.phase = Phase::Typing;
        self.status = format!(
            "{}... ({HOTKEY_STOP_LABEL} {})",
            t(K::Typing),
            t(K::StopLower)
        );
        vec![
            Effect::HideOverlay,
            Effect::StartTyping(std::mem::take(&mut self.pending_text)),
        ]
    }

    pub fn stop(&mut self) -> Vec<Effect> {
        match self.phase {
            Phase::Countdown { .. } => {
                self.cancel_countdown();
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
            Phase::Countdown { .. } => {
                self.cancel_countdown();
                vec![Effect::HideOverlay, Effect::Quit]
            }
            Phase::Idle => vec![Effect::Quit],
        }
    }

    /// Yazma iş parçacığı bitti (başarı, iptal ya da hata).
    pub fn finished(&mut self, ok: bool, msg: String, cancelled: bool) -> Vec<Effect> {
        self.phase = Phase::Idle;
        self.pending_text.clear();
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

    fn enter_countdown(&mut self, remaining: u32) {
        self.phase = Phase::Countdown { remaining };
        self.status = format!("{}: {remaining} {}", t(K::CountdownStatus), t(K::UnitSec));
    }

    fn cancel_countdown(&mut self) {
        self.phase = Phase::Idle;
        self.pending_text.clear();
    }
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
        assert!(f.run("").is_empty());
        assert_eq!(f.status, "Enter the text to type first.");
    }

    fn typing_flow() -> Flow {
        let mut f = Flow::new();
        f.run("a\tb");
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
        assert!(f.run("").is_empty());
        assert_eq!(f.status, t(K::EnterTextFirst));
        assert_eq!(f.phase, Phase::Idle);
    }

    #[test]
    fn run_starts_countdown() {
        let _g = lock();
        let mut f = Flow::new();
        assert_eq!(
            f.run("a\tb"),
            vec![Effect::StartCountdown, Effect::ShowCountdown(4)]
        );
        assert_eq!(f.phase, Phase::Countdown { remaining: 4 });
        assert!(f.is_busy());
    }

    #[test]
    fn four_ticks_start_typing_with_prepared_text() {
        let _g = lock();
        let mut f = Flow::new();
        f.run("a\tb");
        assert_eq!(f.tick(), vec![Effect::ShowCountdown(3)]);
        assert_eq!(f.tick(), vec![Effect::ShowCountdown(2)]);
        assert_eq!(f.tick(), vec![Effect::ShowCountdown(1)]);
        assert_eq!(
            f.tick(),
            vec![
                Effect::HideOverlay,
                Effect::StartTyping("a   b".to_string())
            ]
        );
        assert_eq!(f.phase, Phase::Typing);
        assert_eq!(f.status, "Yazılıyor... (F10 durdur)");
    }

    #[test]
    fn stop_during_countdown_returns_to_idle() {
        let _g = lock();
        let mut f = Flow::new();
        f.run("abc");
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
        f.run("abc");
        assert!(f.run("xyz").is_empty());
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
}
