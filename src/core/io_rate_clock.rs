//! When cumulative I/O counters (disk, network) were read, so rates can be
//! taken between readings, as C htop's rate meters do

/// Milliseconds on a monotonic clock for the I/O rates. On Linux
/// (CLOCK_BOOTTIME) and macOS (CLOCK_MONOTONIC) it keeps counting while the
/// system is suspended, so rates across a suspend are averaged over the
/// real time and reported stale; on AIX that is not verified. Never 0,
/// which marks "never" in [`IoRateClock`].
pub fn system_clock_ms() -> u64 {
    #[cfg(target_os = "linux")]
    let clock = libc::CLOCK_BOOTTIME;
    #[cfg(not(target_os = "linux"))]
    let clock = libc::CLOCK_MONOTONIC;
    // SAFETY: an all-zero timespec is valid, and clock_gettime writes it
    let mut ts: libc::timespec = unsafe { std::mem::zeroed() };
    if unsafe { libc::clock_gettime(clock, &mut ts) } == 0 {
        return (ts.tv_sec as u64 * 1000 + ts.tv_nsec as u64 / 1_000_000).max(1);
    }
    // Unavailable (a sandbox, say): a process-local clock still moves on
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    (START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_millis() as u64)
        .max(1)
}

/// The reading history of one cumulative counter source
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct IoRateClock {
    /// Time of the last attempt, successful or not, for the rate limit
    pub last_attempt_ms: u64,
    /// Time of the last successful reading
    pub last_reading_ms: u64,
    /// Successful readings so far (saturating); rates need two
    pub samples: u32,
    /// Time between the last two successful readings
    pub interval_ms: u64,
    /// The last attempt failed, or this platform has no such data
    pub unavailable: bool,
}

impl IoRateClock {
    /// Readings are taken more than this far apart, so rates have a sane
    /// span (C htop)
    pub const MIN_INTERVAL_MS: u64 = 500;
    /// Rates over a longer gap than this are stale (C htop)
    pub const STALE_AFTER_MS: u64 = 30_000;

    /// Whether to read now: never tried yet, or more than MIN_INTERVAL_MS
    /// after the last attempt
    pub fn due(&self, now_ms: u64) -> bool {
        self.last_attempt_ms == 0
            || now_ms.saturating_sub(self.last_attempt_ms) > Self::MIN_INTERVAL_MS
    }

    /// Whether the latest rates span a long gap (a suspend, or a run of
    /// failed reads)
    pub fn is_stale(&self) -> bool {
        self.interval_ms > Self::STALE_AFTER_MS
    }

    /// Note an attempt that could not read the counters
    pub fn failed(&mut self, now_ms: u64) {
        self.last_attempt_ms = now_ms;
        self.unavailable = true;
    }

    /// Note a successful reading. Returns the time since the previous one,
    /// to take rates over, or None for the first.
    pub fn read(&mut self, now_ms: u64) -> Option<u64> {
        if self.samples > 0 && now_ms <= self.last_reading_ms {
            // No time has passed: nothing to take a rate over
            return None;
        }
        let interval = (self.samples > 0).then(|| now_ms - self.last_reading_ms);
        if let Some(interval) = interval {
            self.interval_ms = interval;
        }
        self.last_attempt_ms = now_ms;
        self.last_reading_ms = now_ms;
        self.samples = self.samples.saturating_add(1);
        self.unavailable = false;
        interval
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_are_spaced_and_give_intervals() {
        let mut clock = IoRateClock::default();
        assert!(clock.due(5));
        assert_eq!(clock.read(1_000), None);
        // More than 500 ms is needed, as C htop
        assert!(!clock.due(1_500));
        assert!(clock.due(1_501));
        assert_eq!(clock.read(2_000), Some(1_000));
        assert_eq!((clock.samples, clock.interval_ms), (2, 1_000));
        // A reading at the same instant is not a new sample
        assert_eq!(clock.read(2_000), None);
        assert_eq!(clock.samples, 2);
        assert!(!clock.is_stale());
        clock.read(40_000);
        assert!(clock.is_stale());
    }

    #[test]
    fn failed_attempts_are_rate_limited_too() {
        let mut clock = IoRateClock::default();
        clock.read(1_000);
        clock.failed(2_000);
        assert!(clock.unavailable);
        assert!(!clock.due(2_300));
        // The next rate spans back to the last good reading
        assert_eq!(clock.read(9_000), Some(8_000));
        assert!(!clock.unavailable);
    }

    #[test]
    fn the_system_clock_moves_forward() {
        let a = system_clock_ms();
        assert!(a > 0);
        assert!(system_clock_ms() >= a);
    }
}
