//! Yazma motoru: mutlak zaman çizelgesi, girinti temizleme, ölü tuş, iptal/odak denetimi.

use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_ABOVE_NORMAL,
};

use crate::config::{TypingProfile, PROGRESS_EMIT_INTERVAL};
use crate::i18n::{t, K};
use crate::win::input::{
    held_modifiers, release_injected_modifiers, release_modifier_keys, resolve_char,
    send_keystroke, send_scancode, send_unicode, InputError, SC_DELETE, SC_HOME, SC_RETURN,
    SC_SPACE, SC_TAB,
};
use crate::win::layout::{detect_dead_keys, ActiveLayout};
use crate::win::timing::{precise_sleep, TimerResolution};

const MODIFIER_RELEASE_TIMEOUT: Duration = Duration::from_secs(2);
const CANCEL_POLL: Duration = Duration::from_millis(20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Special {
    Enter,
    Tab,
    Space,
    ShiftHome,
    Delete,
}

pub trait KeyOutput {
    fn special(&mut self, k: Special, hold: Duration) -> Result<(), InputError>;
    /// `false` = karakter düzende yok (Unicode'a düşülmeli).
    fn scancode_char(&mut self, ch: char, hold: Duration) -> Result<bool, InputError>;
    fn unicode_char(&mut self, ch: char, hold: Duration) -> Result<(), InputError>;
    fn release_injected(&mut self);
}

pub struct Win32Output {
    layout: ActiveLayout,
}

impl KeyOutput for Win32Output {
    fn special(&mut self, k: Special, hold: Duration) -> Result<(), InputError> {
        match k {
            Special::Enter => send_scancode(SC_RETURN, false, false, hold),
            Special::Tab => send_scancode(SC_TAB, false, false, hold),
            Special::Space => send_scancode(SC_SPACE, false, false, hold),
            Special::ShiftHome => send_scancode(SC_HOME, true, true, hold),
            Special::Delete => send_scancode(SC_DELETE, true, false, hold),
        }
    }

    fn scancode_char(&mut self, ch: char, hold: Duration) -> Result<bool, InputError> {
        match resolve_char(ch, self.layout.hkl) {
            Some(stroke) => send_keystroke(stroke, hold).map(|()| true),
            None => Ok(false),
        }
    }

    fn unicode_char(&mut self, ch: char, hold: Duration) -> Result<(), InputError> {
        send_unicode(ch, hold)
    }

    fn release_injected(&mut self) {
        release_injected_modifiers();
    }
}

#[derive(Debug, Clone, Copy)]
pub struct TypingOptions {
    pub cps: u32,
    pub clear_auto_indent: bool,
    pub profile: TypingProfile,
}

/// Yazmanın neden duraklatıldığı.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseReason {
    /// F9 ya da arayüzdeki düğme.
    Request,
    /// Kullanıcı yazma sırasında gerçek klavye/fare girdisi verdi.
    UserInput,
    /// Hedef pencere odağı kaybetti.
    FocusLost,
}

impl PauseReason {
    /// Paylaşılan duraklatma bayrağındaki değer; 0 = duraklatma isteği yok.
    pub const fn code(self) -> u8 {
        match self {
            PauseReason::Request => 1,
            PauseReason::UserInput => 2,
            PauseReason::FocusLost => 3,
        }
    }

    pub fn from_code(c: u8) -> Option<Self> {
        match c {
            1 => Some(PauseReason::Request),
            2 => Some(PauseReason::UserInput),
            3 => Some(PauseReason::FocusLost),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypingError {
    Cancelled(String),
    /// `done`: bu çalıştırmada eksiksiz gönderilen karakter sayısı.
    Paused {
        done: usize,
        reason: PauseReason,
    },
    Failed(String),
}

impl From<InputError> for TypingError {
    fn from(e: InputError) -> Self {
        TypingError::Failed(e.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypingEvent {
    Progress {
        done: usize,
        total: usize,
        remaining: Duration,
    },
    Finished {
        ok: bool,
        message: String,
        cancelled: bool,
    },
    /// Yazma duraklatıldı; iş parçacığı bitti. `done` bu çalıştırmaya göredir.
    Paused { done: usize, reason: PauseReason },
}

/// Tahmini kalan süre tablosu: `type_loop` çizelgesini taklit eder.
/// Uzunluk `n+1`; `table[i]` = `i` karakter yazılmışken kalan süre, `table[n]` = 0.
pub fn remaining_table(
    text: &str,
    cps: u32,
    profile: &TypingProfile,
    clear_auto_indent: bool,
    dead_keys: &HashSet<char>,
) -> Vec<Duration> {
    let interval = Duration::from_nanos(1_000_000_000 / u64::from(cps.max(1)));
    let hold = profile.key_hold;
    let n = text.chars().count();
    let mut costs = Vec::with_capacity(n);
    let mut prev: Option<char> = None;
    for (i, ch) in text.chars().enumerate() {
        let index = i + 1;
        let prev_word = prev.is_some_and(|p| !p.is_whitespace());
        let pre = if ch == '\n' && prev_word {
            profile.word_break_extra
        } else {
            Duration::ZERO
        };
        let keys: u32 = match ch {
            '\n' if clear_auto_indent => 3,
            '\n' => 1,
            c if dead_keys.contains(&c) => 2,
            _ => 1,
        };
        let inline = if ch == '\n' && clear_auto_indent {
            profile.word_break_extra
        } else {
            Duration::ZERO
        };
        let mut extra = Duration::ZERO;
        if ch == '\n' {
            extra += profile.line_break_extra;
        }
        if profile.burst_size != 0 && index % profile.burst_size == 0 {
            extra += profile.burst_pause;
        }
        if ch == ' ' && prev_word {
            extra += profile.word_break_extra;
        }
        costs.push(pre + interval.max(hold * keys + inline) + extra);
        prev = Some(ch);
    }
    let mut table = vec![Duration::ZERO; n + 1];
    for i in (0..n).rev() {
        table[i] = table[i + 1] + costs[i];
    }
    table
}

/// Mutlak zaman çizelgesi: geride kalındıysa kaybedilen süre yığılarak telafi
/// edilmez, `now`'dan devam edilir. `max(prev+interval, now) + extra`.
pub fn next_deadline(prev: Instant, interval: Duration, now: Instant, extra: Duration) -> Instant {
    (prev + interval).max(now) + extra
}

fn check_cancel(cancel: &AtomicBool) -> Result<(), TypingError> {
    if cancel.load(Ordering::Relaxed) {
        Err(TypingError::Cancelled(t(K::Cancelled).to_string()))
    } else {
        Ok(())
    }
}

/// İptal önceliklidir; ardından bekleyen duraklatma isteği.
fn check_interrupt(cancel: &AtomicBool, pause: &AtomicU8, done: usize) -> Result<(), TypingError> {
    check_cancel(cancel)?;
    match PauseReason::from_code(pause.load(Ordering::Relaxed)) {
        Some(reason) => Err(TypingError::Paused { done, reason }),
        None => Ok(()),
    }
}

fn wait_until(
    deadline: Instant,
    cancel: &AtomicBool,
    pause: &AtomicU8,
    done: usize,
) -> Result<(), TypingError> {
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Ok(());
        }
        if remaining > Duration::from_micros(1500) {
            check_interrupt(cancel, pause, done)?;
            std::thread::sleep((remaining - Duration::from_millis(1)).min(CANCEL_POLL));
            continue;
        }
        precise_sleep(remaining);
        return Ok(());
    }
}

/// Tek karakteri gönderir; ardından beklenecek ek süreyi döndürür.
fn send_char(
    out: &mut dyn KeyOutput,
    ch: char,
    dead_keys: &HashSet<char>,
    opts: &TypingOptions,
) -> Result<Duration, TypingError> {
    let hold = opts.profile.key_hold;
    match ch {
        '\n' => {
            out.special(Special::Enter, hold)?;
            if opts.clear_auto_indent {
                // Enter da kelime sonudur: editörün otomatik düzeltmesi bitmeden
                // Shift+Home/Delete gelirse satır bozulabilir.
                std::thread::sleep(opts.profile.word_break_extra);
                // Editörün otomatik girintisini seç ve sil; merdiven etkisi oluşmasın.
                out.special(Special::ShiftHome, hold)?;
                out.special(Special::Delete, hold)?;
            }
            Ok(opts.profile.line_break_extra)
        }
        '\t' => {
            out.special(Special::Tab, hold)?;
            Ok(Duration::ZERO)
        }
        _ => {
            if out.scancode_char(ch, hold)? {
                // Ölü tuş: commit boşluğu, aksan tek başına çözülsün.
                if dead_keys.contains(&ch) {
                    out.special(Special::Space, hold)?;
                }
            } else {
                out.unicode_char(ch, hold)?;
            }
            Ok(Duration::ZERO)
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn type_loop(
    out: &mut dyn KeyOutput,
    text: &str,
    dead_keys: &HashSet<char>,
    opts: &TypingOptions,
    cancel: &AtomicBool,
    pause: &AtomicU8,
    focus_ok: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(), TypingError> {
    let total = text.chars().count();
    let interval = Duration::from_secs_f64(1.0 / f64::from(opts.cps.max(1)));
    let burst = opts.profile.burst_size;
    let mut last_emit: Option<Instant> = None;
    let mut next_send = Instant::now();
    let mut prev: Option<char> = None;

    for (i, ch) in text.chars().enumerate() {
        let index = i + 1;
        check_interrupt(cancel, pause, i)?;
        if !focus_ok() {
            return Err(TypingError::Paused {
                done: i,
                reason: PauseReason::FocusLost,
            });
        }
        if ch == '\n' && prev.is_some_and(|p| !p.is_whitespace()) {
            // Kelimeyi bitiren Enter: son harf editörde işlenmeden Enter gelirse
            // (Notepad'in yazım denetimi meşgulken) harf yeni satıra kayabiliyor.
            next_send += opts.profile.word_break_extra;
        }
        wait_until(next_send, cancel, pause, i)?;

        let mut extra = send_char(out, ch, dead_keys, opts)?;
        if burst != 0 && index % burst == 0 {
            extra += opts.profile.burst_pause;
        }
        if ch == ' ' && prev.is_some_and(|p| !p.is_whitespace()) {
            extra += opts.profile.word_break_extra;
        }
        prev = Some(ch);

        let now = Instant::now();
        if index == total
            || last_emit.is_none_or(|t| now.duration_since(t) >= PROGRESS_EMIT_INTERVAL)
        {
            progress(index, total);
            last_emit = Some(now);
        }
        next_send = next_deadline(next_send, interval, now, extra);
    }
    Ok(())
}

/// Metni yazar. Hata/iptal dahil her çıkışta `release_injected` bir kez çağrılır.
#[allow(clippy::too_many_arguments)]
pub fn type_text(
    out: &mut dyn KeyOutput,
    text: &str,
    dead_keys: &HashSet<char>,
    opts: &TypingOptions,
    cancel: &AtomicBool,
    pause: &AtomicU8,
    focus_ok: &dyn Fn() -> bool,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<(), TypingError> {
    let result = type_loop(
        out, text, dead_keys, opts, cancel, pause, focus_ok, progress,
    );
    out.release_injected();
    result
}

/// run_typing'in tamamını sarar: ne olursa olsun (panik dahil) bizim bastığımız
/// Shift/AltGr basılı kalmasın.
struct ReleaseGuard;

impl Drop for ReleaseGuard {
    fn drop(&mut self) {
        release_injected_modifiers();
    }
}

fn wait_for_modifier_release(cancel: &AtomicBool, pause: &AtomicU8) -> Result<(), TypingError> {
    let deadline = Instant::now() + MODIFIER_RELEASE_TIMEOUT;
    while !held_modifiers().is_empty() {
        check_interrupt(cancel, pause, 0)?;
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(CANCEL_POLL);
    }
    release_modifier_keys()?;
    Ok(())
}

fn run_inner(
    text: &str,
    layout_klid: Option<&str>,
    opts: &TypingOptions,
    cancel: &AtomicBool,
    pause: &AtomicU8,
    focus_ok: &dyn Fn() -> bool,
    tx: &Sender<TypingEvent>,
) -> Result<(), TypingError> {
    let _timer = TimerResolution::new();
    // Düzen yüklenemezse hiç tuş gönderilmeden hata verilir.
    let layout = ActiveLayout::acquire(layout_klid).map_err(|_| {
        TypingError::Failed(crate::i18n::t(crate::i18n::K::LayoutLoadFailed).to_string())
    })?;
    let dead_keys = detect_dead_keys(text.chars(), layout.hkl);
    wait_for_modifier_release(cancel, pause)?;
    let mut out = Win32Output { layout };
    let table = remaining_table(
        text,
        opts.cps,
        &opts.profile,
        opts.clear_auto_indent,
        &dead_keys,
    );
    let mut progress = |done: usize, total: usize| {
        let remaining = table.get(done).copied().unwrap_or(Duration::ZERO);
        let _ = tx.send(TypingEvent::Progress {
            done,
            total,
            remaining,
        });
    };
    type_text(
        &mut out,
        text,
        &dead_keys,
        opts,
        cancel,
        pause,
        focus_ok,
        &mut progress,
    )
}

/// İş parçacığı girişi. ActiveLayout !Send olduğundan burada, yazma iş parçacığında alınır.
pub fn run_typing(
    text: String,
    layout_klid: Option<String>,
    opts: TypingOptions,
    cancel: Arc<AtomicBool>,
    pause: Arc<AtomicU8>,
    focus_ok: Arc<dyn Fn() -> bool + Send + Sync>,
    tx: Sender<TypingEvent>,
) {
    // SAFETY: yalnızca geçerli sahte thread tanıtıcısı üzerinde öncelik ayarı.
    unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_ABOVE_NORMAL);
    }
    let _guard = ReleaseGuard;
    let result = if text.is_empty() {
        Ok(())
    } else {
        run_inner(
            &text,
            layout_klid.as_deref(),
            &opts,
            &cancel,
            &pause,
            focus_ok.as_ref(),
            &tx,
        )
    };
    let event = match result {
        Ok(()) => TypingEvent::Finished {
            ok: true,
            message: t(K::Done).to_string(),
            cancelled: false,
        },
        Err(TypingError::Paused { done, reason }) => TypingEvent::Paused { done, reason },
        Err(TypingError::Cancelled(message)) => TypingEvent::Finished {
            ok: false,
            message,
            cancelled: true,
        },
        Err(TypingError::Failed(message)) => TypingEvent::Finished {
            ok: false,
            message,
            cancelled: false,
        },
    };
    let _ = tx.send(event);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::SAFE_PROFILE;
    use std::cell::RefCell;

    #[derive(Debug, PartialEq, Eq, Clone)]
    enum Ev {
        Char(char),
        Unicode(char),
        Enter,
        Tab,
        Space,
        ShiftHome,
        Delete,
    }

    struct Recorder<'a> {
        log: Vec<Ev>,
        releases: usize,
        missing: HashSet<char>,
        cancel_after: Option<(usize, &'a AtomicBool)>,
        pause_after: Option<(usize, &'a AtomicU8)>,
    }

    impl Recorder<'_> {
        fn new() -> Self {
            Recorder {
                log: vec![],
                releases: 0,
                missing: HashSet::new(),
                cancel_after: None,
                pause_after: None,
            }
        }
        fn chars_sent(&self) -> usize {
            self.log.iter().filter(|e| matches!(e, Ev::Char(_))).count()
        }
    }

    impl KeyOutput for Recorder<'_> {
        fn special(&mut self, k: Special, _: Duration) -> Result<(), InputError> {
            self.log.push(match k {
                Special::Enter => Ev::Enter,
                Special::Tab => Ev::Tab,
                Special::Space => Ev::Space,
                Special::ShiftHome => Ev::ShiftHome,
                Special::Delete => Ev::Delete,
            });
            Ok(())
        }
        fn scancode_char(&mut self, ch: char, _: Duration) -> Result<bool, InputError> {
            if self.missing.contains(&ch) {
                return Ok(false);
            }
            self.log.push(Ev::Char(ch));
            if let Some((n, flag)) = self.cancel_after {
                if self.chars_sent() == n {
                    flag.store(true, Ordering::Relaxed);
                }
            }
            if let Some((n, flag)) = self.pause_after {
                if self.chars_sent() == n {
                    flag.store(PauseReason::UserInput.code(), Ordering::Relaxed);
                }
            }
            Ok(true)
        }
        fn unicode_char(&mut self, ch: char, _: Duration) -> Result<(), InputError> {
            self.log.push(Ev::Unicode(ch));
            Ok(())
        }
        fn release_injected(&mut self) {
            self.releases += 1;
        }
    }

    fn opts(clear: bool) -> TypingOptions {
        TypingOptions {
            cps: 1000,
            clear_auto_indent: clear,
            profile: TypingProfile {
                burst_size: 0,
                line_break_extra: Duration::ZERO,
                word_break_extra: Duration::ZERO,
                key_hold: Duration::ZERO,
                ..SAFE_PROFILE
            },
        }
    }

    type Progress = Vec<(usize, usize)>;

    fn run(
        rec: &mut Recorder,
        text: &str,
        dead: &[char],
        o: &TypingOptions,
        cancel: &AtomicBool,
        focus: &dyn Fn() -> bool,
    ) -> (Result<(), TypingError>, Progress) {
        let prog = RefCell::new(vec![]);
        let dead: HashSet<char> = dead.iter().copied().collect();
        let never = AtomicU8::new(0);
        let r = type_text(rec, text, &dead, o, cancel, &never, focus, &mut |a, b| {
            prog.borrow_mut().push((a, b))
        });
        (r, prog.into_inner())
    }

    #[test]
    fn newline_clears_auto_indent() {
        let mut r = Recorder::new();
        let c = AtomicBool::new(false);
        let (res, _) = run(&mut r, "a\nb", &[], &opts(true), &c, &|| true);
        assert!(res.is_ok());
        assert_eq!(
            r.log,
            [
                Ev::Char('a'),
                Ev::Enter,
                Ev::ShiftHome,
                Ev::Delete,
                Ev::Char('b')
            ]
        );
        assert_eq!(r.releases, 1);
    }

    #[test]
    fn newline_without_clear() {
        let mut r = Recorder::new();
        let c = AtomicBool::new(false);
        run(&mut r, "a\nb", &[], &opts(false), &c, &|| true)
            .0
            .unwrap();
        assert_eq!(r.log, [Ev::Char('a'), Ev::Enter, Ev::Char('b')]);
    }

    #[test]
    fn tab_is_special() {
        let mut r = Recorder::new();
        let c = AtomicBool::new(false);
        run(&mut r, "\t", &[], &opts(true), &c, &|| true).0.unwrap();
        assert_eq!(r.log, [Ev::Tab]);
    }

    #[test]
    fn missing_char_falls_back_to_unicode() {
        let mut r = Recorder::new();
        r.missing.insert('😀');
        let c = AtomicBool::new(false);
        run(&mut r, "😀", &[], &opts(true), &c, &|| true).0.unwrap();
        assert_eq!(r.log, [Ev::Unicode('😀')]);
    }

    #[test]
    fn dead_key_gets_commit_space() {
        let mut r = Recorder::new();
        let c = AtomicBool::new(false);
        run(&mut r, "^ ", &['^'], &opts(true), &c, &|| true)
            .0
            .unwrap();
        assert_eq!(r.log, [Ev::Char('^'), Ev::Space, Ev::Char(' ')]);
    }

    #[test]
    fn cancel_mid_text_releases_and_stops() {
        let _g = crate::i18n::tests::LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let c = AtomicBool::new(false);
        let mut r = Recorder::new();
        r.cancel_after = Some((2, &c));
        let (res, _) = run(&mut r, "abcd", &[], &opts(true), &c, &|| true);
        assert_eq!(res, Err(TypingError::Cancelled("İşlem durduruldu.".into())));
        assert_eq!(r.chars_sent(), 2);
        assert_eq!(r.releases, 1);
    }

    #[test]
    fn focus_lost_pauses_before_any_char() {
        let mut r = Recorder::new();
        let c = AtomicBool::new(false);
        let (res, _) = run(&mut r, "abc", &[], &opts(true), &c, &|| false);
        assert_eq!(
            res,
            Err(TypingError::Paused {
                done: 0,
                reason: PauseReason::FocusLost
            })
        );
        assert_eq!(r.chars_sent(), 0);
        assert_eq!(r.releases, 1);
    }

    #[test]
    fn focus_lost_mid_text_reports_chars_done() {
        let mut r = Recorder::new();
        let c = AtomicBool::new(false);
        let calls = std::cell::Cell::new(0);
        let focus = || {
            calls.set(calls.get() + 1);
            calls.get() <= 3
        };
        let (res, _) = run(&mut r, "abcdef", &[], &opts(true), &c, &focus);
        assert_eq!(
            res,
            Err(TypingError::Paused {
                done: 3,
                reason: PauseReason::FocusLost
            })
        );
        assert_eq!(r.log, [Ev::Char('a'), Ev::Char('b'), Ev::Char('c')]);
    }

    #[test]
    fn pause_request_mid_text_reports_chars_done() {
        let c = AtomicBool::new(false);
        let p = AtomicU8::new(0);
        let mut r = Recorder::new();
        r.pause_after = Some((2, &p));
        let res = type_text(
            &mut r,
            "abcd",
            &HashSet::new(),
            &opts(true),
            &c,
            &p,
            &|| true,
            &mut |_, _| {},
        );
        assert_eq!(
            res,
            Err(TypingError::Paused {
                done: 2,
                reason: PauseReason::UserInput
            })
        );
        assert_eq!(r.chars_sent(), 2);
        assert_eq!(r.releases, 1);
    }

    #[test]
    fn cancel_wins_over_pause() {
        let _g = crate::i18n::tests::LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::i18n::set_lang(crate::i18n::Lang::Tr);
        let c = AtomicBool::new(true);
        let p = AtomicU8::new(PauseReason::Request.code());
        let mut r = Recorder::new();
        let res = type_text(
            &mut r,
            "ab",
            &HashSet::new(),
            &opts(true),
            &c,
            &p,
            &|| true,
            &mut |_, _| {},
        );
        assert_eq!(res, Err(TypingError::Cancelled("İşlem durduruldu.".into())));
    }

    #[test]
    fn pause_reason_codes_round_trip() {
        for r in [
            PauseReason::Request,
            PauseReason::UserInput,
            PauseReason::FocusLost,
        ] {
            assert_eq!(PauseReason::from_code(r.code()), Some(r));
        }
        assert_eq!(PauseReason::from_code(0), None);
    }

    #[test]
    fn progress_ends_with_total() {
        let mut r = Recorder::new();
        let c = AtomicBool::new(false);
        let (_, p) = run(&mut r, "hello", &[], &opts(true), &c, &|| true);
        assert_eq!(p.last(), Some(&(5, 5)));
    }

    #[test]
    fn word_break_extra_only_after_word_ending_space() {
        let mut o = opts(false);
        o.profile.word_break_extra = Duration::from_millis(40);
        let c = AtomicBool::new(false);

        // İki kelime sonu boşluğu ("a ", "b ") -> en az 80 ms.
        let mut r = Recorder::new();
        let start = Instant::now();
        run(&mut r, "a b c", &[], &o, &c, &|| true).0.unwrap();
        assert!(start.elapsed() >= Duration::from_millis(80));

        // Hizalama boşlukları: yalnızca ilk boşluk bekletir -> 200 ms'den çok az.
        let mut r = Recorder::new();
        let start = Instant::now();
        run(&mut r, "x        y", &[], &o, &c, &|| true).0.unwrap();
        let took = start.elapsed();
        assert!(took >= Duration::from_millis(40));
        assert!(took < Duration::from_millis(200), "{took:?}");
    }

    #[test]
    fn burst_pause_adds_extra_delay() {
        let mut o = opts(false);
        o.profile.burst_size = 2;
        o.profile.burst_pause = Duration::from_millis(60);
        let mut r = Recorder::new();
        let c = AtomicBool::new(false);
        let start = Instant::now();
        run(&mut r, "abc", &[], &o, &c, &|| true).0.unwrap();
        assert!(start.elapsed() >= Duration::from_millis(60));
    }

    #[test]
    fn next_deadline_behind_and_ahead() {
        let t0 = Instant::now();
        let iv = Duration::from_millis(10);
        let ex = Duration::from_millis(5);
        let now_late = t0 + Duration::from_millis(50);
        assert_eq!(next_deadline(t0, iv, now_late, ex), now_late + ex);
        let now_early = t0 + Duration::from_millis(2);
        assert_eq!(next_deadline(t0, iv, now_early, ex), t0 + iv + ex);
    }

    fn table_profile() -> TypingProfile {
        TypingProfile {
            burst_size: 0,
            line_break_extra: Duration::ZERO,
            word_break_extra: Duration::ZERO,
            key_hold: Duration::ZERO,
            ..SAFE_PROFILE
        }
    }

    #[test]
    fn remaining_table_plain_text() {
        let t = remaining_table("abc", 10, &table_profile(), false, &HashSet::new());
        let ms = |v: u64| Duration::from_millis(v);
        assert_eq!(t, vec![ms(300), ms(200), ms(100), Duration::ZERO]);
    }

    #[test]
    fn remaining_table_key_hold_dominates() {
        let none = HashSet::new();
        let t = remaining_table("aaaa", 80, &SAFE_PROFILE, false, &none);
        assert_eq!(t[0], Duration::from_millis(50));
        let t = remaining_table("aaaa", 200, &SAFE_PROFILE, false, &none);
        assert_eq!(t[0], Duration::from_millis(48));
    }

    #[test]
    fn remaining_table_counts_pauses() {
        // cps=40 -> aralik 25 ms; SAFE: hold 12, line 150, word 80, burst 50/100.
        // a=25, b=25, ' '(kelime sonu)=25+80=105, c=25, d=25,
        // Enter: pre 80 + max(25, 3*12 + inline 80 = 116) + 150 = 346, x=25.
        // Toplam = 25+25+105+25+25+346+25 = 576 ms.
        let t = remaining_table("ab cd\nx", 40, &SAFE_PROFILE, true, &HashSet::new());
        assert_eq!(t.len(), 8);
        assert_eq!(t[0], Duration::from_millis(576));
        assert_eq!(t[7], Duration::ZERO);
        assert_eq!(t[6], Duration::from_millis(25));
    }

    #[test]
    fn remaining_table_burst() {
        // 50 karakter, aralik 100 ms, burst 50: son karaktere 100 ms mola eklenir.
        let text = "a".repeat(50);
        let mut p = table_profile();
        p.burst_size = 50;
        p.burst_pause = Duration::from_millis(100);
        let t = remaining_table(&text, 10, &p, false, &HashSet::new());
        assert_eq!(t[49], Duration::from_millis(200));
        assert_eq!(t[0], Duration::from_millis(5100));
    }

    #[test]
    fn messages_follow_language() {
        let _g = crate::i18n::tests::LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::i18n::set_lang(crate::i18n::Lang::En);
        let c = AtomicBool::new(true);
        let mut r = Recorder::new();
        let (res, _) = run(&mut r, "abc", &[], &opts(true), &c, &|| true);
        crate::i18n::set_lang(crate::i18n::Lang::Tr);
        assert_eq!(res, Err(TypingError::Cancelled("Stopped.".into())));
    }

    #[test]
    fn layout_failure_sends_no_keys() {
        let _g = crate::i18n::tests::LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        crate::i18n::set_lang(crate::i18n::Lang::Tr);
        let (tx, rx) = std::sync::mpsc::channel();
        run_typing(
            "abc".to_string(),
            Some("DEADBEEF".to_string()),
            opts(true),
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicU8::new(0)),
            Arc::new(|| true),
            tx,
        );
        let events: Vec<TypingEvent> = rx.try_iter().collect();
        assert_eq!(
            events,
            vec![TypingEvent::Finished {
                ok: false,
                message: crate::i18n::t(crate::i18n::K::LayoutLoadFailed).to_string(),
                cancelled: false,
            }]
        );
    }
}
