use crate::config::FOCUS_POLL;
use crate::win::window;
use std::collections::HashSet;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::{Arc, Mutex, Weak};

/// Hedef pencere kararı: öndeki pencere bizim değilse o, değilse son dış pencere.
pub fn decide_target(
    foreground: isize,
    own: &HashSet<isize>,
    last_external: Option<isize>,
) -> Option<isize> {
    if foreground != 0 && !own.contains(&foreground) {
        Some(foreground)
    } else {
        last_external
    }
}

#[derive(Default)]
struct Inner {
    own: Mutex<HashSet<isize>>,
    /// 0 = yok.
    last_external: AtomicIsize,
    /// 0 = kilitli hedef yok.
    target: AtomicIsize,
}

impl Inner {
    fn last_external(&self) -> Option<isize> {
        Some(self.last_external.load(Ordering::Relaxed)).filter(|&h| h != 0)
    }

    fn decide(&self, foreground: isize) -> Option<isize> {
        let own = self.own.lock().unwrap_or_else(|e| e.into_inner());
        decide_target(foreground, &own, self.last_external())
    }

    fn capture(&self, foreground: isize) {
        let own = self.own.lock().unwrap_or_else(|e| e.into_inner());
        if foreground != 0 && !own.contains(&foreground) {
            self.last_external.store(foreground, Ordering::Relaxed);
        }
    }
}

/// Yazmanın gideceği pencereyi izler. Ucuz klonlanır; son klon düşünce
/// yoklama iş parçacığı en geç bir yoklama aralığı içinde biter.
#[derive(Clone)]
#[allow(dead_code)] // Task 8 bağlayacak
pub struct FocusTracker {
    inner: Arc<Inner>,
}

#[allow(dead_code)] // Task 8 bağlayacak
impl FocusTracker {
    pub fn new() -> Self {
        let inner = Arc::new(Inner::default());
        let weak: Weak<Inner> = Arc::downgrade(&inner);
        std::thread::spawn(move || {
            while let Some(i) = weak.upgrade() {
                i.capture(window::foreground());
                // Uyurken güçlü referans tutma: son klon düşünce hemen serbest kalsın.
                drop(i);
                std::thread::sleep(FOCUS_POLL);
            }
        });
        Self { inner }
    }

    pub fn register_own(&self, hwnd: isize) {
        self.inner
            .own
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(hwnd);
    }

    /// Yazma başlarken hedefi sabitler; sabitlenen pencereyi döner.
    pub fn lock_target(&self) -> Option<isize> {
        let target = self.inner.decide(window::foreground());
        self.inner
            .target
            .store(target.unwrap_or(0), Ordering::Relaxed);
        target
    }

    pub fn release_target(&self) {
        self.inner.target.store(0, Ordering::Relaxed);
    }

    /// Hedef kilitli değilse true.
    pub fn is_target_focused(&self) -> bool {
        match self.inner.target.load(Ordering::Relaxed) {
            0 => true,
            t => window::foreground() == t,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own() -> HashSet<isize> {
        HashSet::from([10])
    }

    #[test]
    fn external_foreground_wins() {
        assert_eq!(decide_target(5, &own(), Some(7)), Some(5));
    }

    #[test]
    fn own_foreground_falls_back_to_last_external() {
        assert_eq!(decide_target(10, &own(), Some(7)), Some(7));
        assert_eq!(decide_target(10, &own(), None), None);
    }

    #[test]
    fn zero_foreground_falls_back_to_last_external() {
        assert_eq!(decide_target(0, &own(), Some(7)), Some(7));
    }

    #[test]
    fn unlocked_tracker_is_always_focused() {
        let t = FocusTracker::new();
        assert!(t.is_target_focused());
        t.release_target();
        assert!(t.is_target_focused());
    }

    #[test]
    fn poll_thread_stops_after_last_clone_dropped() {
        let t = FocusTracker::new();
        let weak = Arc::downgrade(&t.inner);
        let t2 = t.clone();
        drop(t);
        assert!(weak.upgrade().is_some());
        drop(t2);
        std::thread::sleep(FOCUS_POLL * 3);
        assert!(weak.upgrade().is_none());
    }
}
