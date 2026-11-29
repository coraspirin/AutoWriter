//! Arayüzden bağımsız yazma akışı: geri sayım, yazma, durdurma, kapatma.

use crate::config::{COUNTDOWN_SECONDS, HOTKEY_STOP_LABEL};
use crate::text::prepare_text;

const MSG_READY: &str = "Hazır";
const MSG_STOPPED: &str = "İşlem durduruldu.";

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
            status: MSG_READY.to_string(),
            pending_exit: false,
            pending_text: String::new(),
        }
    }

    pub fn is_busy(&self) -> bool {
        self.phase != Phase::Idle
    }

    pub fn run(&mut self, raw: &str) -> Vec<Effect> {
        if self.is_busy() {
            self.status = "Bir yazma işlemi zaten devam ediyor.".to_string();
            return Vec::new();
        }
        let prepared = prepare_text(raw);
        if prepared.is_empty() {
            self.status = "Önce yazılacak metni girin.".to_string();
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
        self.status = format!("Yazılıyor... ({HOTKEY_STOP_LABEL} durdur)");
        vec![
            Effect::HideOverlay,
            Effect::StartTyping(std::mem::take(&mut self.pending_text)),
        ]
    }

    pub fn stop(&mut self) -> Vec<Effect> {
        match self.phase {
            Phase::Countdown { .. } => {
                self.cancel_countdown();
                self.status = MSG_STOPPED.to_string();
                vec![Effect::HideOverlay]
            }
            Phase::Typing => {
                self.status = "Durduruluyor...".to_string();
                vec![Effect::Cancel]
            }
            Phase::Idle => {
                self.status = MSG_READY.to_string();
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
                self.status = "Kapatılıyor...".to_string();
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
            format!("Yazma hatası: {msg}")
        };
        Vec::new()
    }

    fn enter_countdown(&mut self, remaining: u32) {
        self.phase = Phase::Countdown { remaining };
        self.status = format!("Geri sayım: {remaining} sn");
    }

    fn cancel_countdown(&mut self) {
        self.phase = Phase::Idle;
        self.pending_text.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        let mut f = Flow::new();
        assert!(f.run("").is_empty());
        assert_eq!(f.status, "Önce yazılacak metni girin.");
        assert_eq!(f.phase, Phase::Idle);
    }

    #[test]
    fn run_starts_countdown() {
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
        let mut f = Flow::new();
        f.run("abc");
        f.tick();
        assert_eq!(f.stop(), vec![Effect::HideOverlay]);
        assert_eq!(f.phase, Phase::Idle);
        assert_eq!(f.status, "İşlem durduruldu.");
        assert!(f.tick().is_empty());
    }

    #[test]
    fn stop_while_typing_cancels() {
        let mut f = typing_flow();
        assert_eq!(f.stop(), vec![Effect::Cancel]);
        assert_eq!(f.status, "Durduruluyor...");
    }

    #[test]
    fn stop_while_idle_reports_ready() {
        let mut f = Flow::new();
        assert!(f.stop().is_empty());
        assert_eq!(f.status, "Hazır");
    }

    #[test]
    fn close_while_typing_quits_after_finish() {
        let mut f = typing_flow();
        assert_eq!(f.close(), vec![Effect::Cancel]);
        assert_eq!(f.status, "Kapatılıyor...");
        assert_eq!(
            f.finished(false, "İşlem durduruldu.".to_string(), true),
            vec![Effect::Quit]
        );
    }

    #[test]
    fn close_while_idle_quits() {
        let mut f = Flow::new();
        assert_eq!(f.close(), vec![Effect::Quit]);
    }

    #[test]
    fn run_while_countdown_is_refused() {
        let mut f = Flow::new();
        f.run("abc");
        assert!(f.run("xyz").is_empty());
        assert_eq!(f.status, "Bir yazma işlemi zaten devam ediyor.");
        assert_eq!(f.phase, Phase::Countdown { remaining: 4 });
    }

    #[test]
    fn finished_with_error_reports_message() {
        let mut f = typing_flow();
        assert!(f.finished(false, "x".to_string(), false).is_empty());
        assert_eq!(f.status, "Yazma hatası: x");
        assert_eq!(f.phase, Phase::Idle);
        assert!(!f.is_busy());
    }

    #[test]
    fn finished_ok_or_cancelled_shows_message() {
        let mut f = typing_flow();
        f.finished(true, "Yazma işlemi tamamlandı".to_string(), false);
        assert_eq!(f.status, "Yazma işlemi tamamlandı");
        let mut f = typing_flow();
        f.finished(false, "İşlem durduruldu.".to_string(), true);
        assert_eq!(f.status, "İşlem durduruldu.");
    }
}
