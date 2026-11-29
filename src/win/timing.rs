use std::time::{Duration, Instant};

use windows::Win32::Media::{timeBeginPeriod, timeEndPeriod};

/// Sleep Windows'ta varsayılan ~15.6 ms çözünürlükle uyur; bu karakter aralıklarını
/// düzensizleştirir ve RDP'de kayba yol açar. Yaşadığı sürece sistem zamanlayıcı
/// çözünürlüğünü 1 ms'e çeker.
#[allow(dead_code)] // Task 4 kullanacak
pub struct TimerResolution;

impl TimerResolution {
    #[allow(dead_code)] // Task 4 kullanacak
    pub fn new() -> Self {
        // SAFETY: yan etkisi yalnızca sistem zamanlayıcısıdır; Drop'ta eşlenir.
        unsafe {
            timeBeginPeriod(1);
        }
        TimerResolution
    }
}

impl Drop for TimerResolution {
    fn drop(&mut self) {
        // SAFETY: new() içindeki timeBeginPeriod(1) ile eşleşir.
        unsafe {
            timeEndPeriod(1);
        }
    }
}

/// Son ~1.5 ms kalana dek uyur, kalanını `Instant` üzerinde bekleyerek tamamlar.
pub fn precise_sleep(d: Duration) {
    if d.is_zero() {
        return;
    }
    let deadline = Instant::now() + d;
    loop {
        let now = Instant::now();
        if now >= deadline {
            return;
        }
        let remaining = deadline - now;
        if remaining > Duration::from_micros(1500) {
            std::thread::sleep(remaining - Duration::from_millis(1));
            continue;
        }
        while Instant::now() < deadline {
            std::hint::spin_loop();
        }
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precise_sleep_is_accurate_under_timer_resolution() {
        let _t = TimerResolution::new();
        let start = Instant::now();
        precise_sleep(Duration::from_millis(5));
        let e = start.elapsed();
        assert!(e >= Duration::from_millis(5), "{e:?}");
        assert!(e < Duration::from_millis(8), "{e:?}");
    }

    #[test]
    fn zero_duration_returns_immediately() {
        let start = Instant::now();
        precise_sleep(Duration::ZERO);
        assert!(start.elapsed() < Duration::from_millis(2));
    }
}
