//! Expensive meter data: what a meter needs beyond the Machine's scan.
//!
//! The cheap kinds (a few small /proc or /sys reads: PSI, HugePages, Zram,
//! SELinux) are read on the main thread at each refresh, by the header. The
//! slow kinds, which run a command or may block (systemctl, pmset, battery
//! reads that go through ACPI), run in the background: each on a thread of
//! its own, once at a time, reporting as soon as it finishes, so a slow one
//! only delays its own meter. The main loop polls for their results (see
//! [`MeterBackgroundScanner::poll_interval`]) rather than waiting a whole
//! refresh.
//!
//! A meter that needs such data implements `expensive_data_id()` and
//! `merge_expensive_data()`; `collect_for_meter` reads each kind.

use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::battery_meter::ACPresence;
use super::hugepages_meter::HugePageUsage;
use super::pressure_stall_meter::{PsiLines, PsiResource};
use super::selinux_meter::SelinuxState;
use super::systemd_meter::{SystemdManager, SystemdState};
use super::zram_meter::ZramUsage;

/// Unique identifier for meter types that need expensive data
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MeterDataId {
    Battery,
    HugePages,
    /// One /proc/pressure file, shared by its "some" and "full" meters
    Pressure(PsiResource),
    SELinux,
    Systemd(SystemdManager),
    Zram,
}

/// Expensive data collected for meters
#[derive(Debug, Clone, PartialEq)]
pub enum MeterExpensiveData {
    /// Battery meter data
    Battery {
        percent: f64,
        ac_presence: ACPresence,
        available: bool,
    },
    /// None where the system has no huge pages to read
    HugePages(Option<HugePageUsage>),
    /// Both lines of a /proc/pressure file
    Pressure(PsiLines),
    SELinux(SelinuxState),
    Systemd(SystemdState),
    /// None where the system has no zram to read
    Zram(Option<ZramUsage>),
}

/// Result map from background collection
pub type MeterDataMap = HashMap<MeterDataId, MeterExpensiveData>;

impl MeterDataId {
    /// Whether collecting this is a few small file reads, cheap enough for
    /// the UI thread when a meter first needs it (no subprocess)
    pub fn is_cheap(self) -> bool {
        match self {
            // pmset on macOS; on Linux a capacity read can be an ACPI call,
            // which C htop also treats as slow; elsewhere it is a constant
            Self::Battery => !cfg!(any(target_os = "linux", target_os = "macos")),
            Self::HugePages | Self::Pressure(_) | Self::SELinux | Self::Zram => true,
            // Runs systemctl, except where it would not run at all
            Self::Systemd(_) => !SystemdState::can_run(),
        }
    }
}

/// The latest result of each collector that finished since the last take:
/// Some data, or None when the collector had nothing (a battery that went
/// away), so the old data is dropped
pub type MeterDataUpdates = HashMap<MeterDataId, Option<MeterExpensiveData>>;

/// Background scanner for the slow kinds of meter data (a subprocess); the
/// cheap kinds are read on the main thread at each refresh. Each collector
/// runs once at a time, on a thread of its own, and reports as soon as it
/// finishes, so a slow one only delays its own meter and never holds a
/// rayon worker the process scan needs.
#[derive(Debug, Default)]
pub struct MeterBackgroundScanner {
    /// Which collectors are running, and how the last ones went
    state: Arc<Mutex<CollectorState>>,
    /// Results waiting to be taken by the main thread
    results: Arc<Mutex<MeterDataUpdates>>,
}

/// The collectors' bookkeeping, under one lock
#[derive(Debug, Default)]
struct CollectorState {
    /// Collectors running now, and when each started
    in_flight: HashMap<MeterDataId, Instant>,
    /// Collectors whose last run took longer than PROMPT_WAIT
    slow_last: HashSet<MeterDataId>,
}

/// How long a running collector is polled for closely. One that takes
/// longer, or took longer last time (a manager not answering, say), is
/// polled for only every SLOW_POLL: still shown well before a long refresh
/// delay ends, without waking often for a collector that keeps timing out.
const PROMPT_WAIT: Duration = Duration::from_secs(1);

/// How often to look for a result while a collector is in its prompt wait
const PROMPT_POLL: Duration = Duration::from_millis(50);

/// How often to look for a result from a slow collector
const SLOW_POLL: Duration = Duration::from_secs(1);

/// How long a command run for meter data may take (it runs in the
/// background, and its meter keeps its last reading meanwhile)
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(2);

/// The most output taken from such a command
const MAX_COMMAND_OUTPUT: usize = 64 * 1024;

/// Takes a collector out of the running set when its thread ends, even by
/// panicking, so its meter is never left waiting for good
struct EndCollector {
    state: Arc<Mutex<CollectorState>>,
    id: MeterDataId,
}

impl Drop for EndCollector {
    fn drop(&mut self) {
        let mut state = lock(&self.state);
        if let Some(start) = state.in_flight.remove(&self.id) {
            if start.elapsed() >= PROMPT_WAIT {
                state.slow_last.insert(self.id);
            } else {
                state.slow_last.remove(&self.id);
            }
        }
    }
}

/// Lock, recovering the data if a collector panicked holding the lock
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl MeterBackgroundScanner {
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether any collector is running
    #[cfg(test)]
    pub fn is_running(&self) -> bool {
        !lock(&self.state).in_flight.is_empty()
    }

    /// How often the main loop should look for results: closely while a
    /// collector started recently, and quick last time, is running; now and
    /// then while only slow ones are; not at all while none is
    pub fn poll_interval(&self) -> Option<Duration> {
        // The collectors are looked at before the results: a collector stores
        // its result and only then leaves the running set, so one finishing
        // between the two looks is seen in one or the other
        let running = {
            let state = lock(&self.state);
            let prompt = state
                .in_flight
                .iter()
                .any(|(id, start)| start.elapsed() < PROMPT_WAIT && !state.slow_last.contains(id));
            if prompt {
                Some(PROMPT_POLL)
            } else if !state.in_flight.is_empty() {
                Some(SLOW_POLL)
            } else {
                None
            }
        };
        // A result that arrived since the last take is wanted at once
        if !lock(&self.results).is_empty() {
            return Some(PROMPT_POLL);
        }
        running
    }

    /// Start the requested collectors that are not running already, each on
    /// a thread of its own
    pub fn start_scan(&mut self, requested: Vec<MeterDataId>) {
        for id in requested {
            if let Entry::Vacant(start) = lock(&self.state).in_flight.entry(id) {
                start.insert(Instant::now());
            } else {
                continue;
            }
            let end = EndCollector {
                state: Arc::clone(&self.state),
                id,
            };
            let results = Arc::clone(&self.results);
            // On failure the closure, and with it the guard, is dropped
            let _ = std::thread::Builder::new()
                .name("meter-data".into())
                .spawn(move || {
                    let _end = end;
                    let data = collect_for_meter(id);
                    lock(&results).insert(id, data);
                });
        }
    }

    /// Hand the main thread a result, as a finished collector would
    #[cfg(test)]
    pub(crate) fn push_result(&self, id: MeterDataId, data: Option<MeterExpensiveData>) {
        lock(&self.results).insert(id, data);
    }

    /// Take the results that arrived since the last take, if any
    pub fn try_take_results(&mut self) -> Option<MeterDataUpdates> {
        let mut results = lock(&self.results);
        (!results.is_empty()).then(|| std::mem::take(&mut *results))
    }
}

/// Collect the requested (cheap) kinds on the calling thread: at each
/// refresh, and for a meter just added, so it has its data on its first
/// frame. Each gets Some data, or None when there is none (a battery that
/// went away).
pub fn collect_meter_data_now(requested: &[MeterDataId]) -> MeterDataUpdates {
    requested
        .iter()
        .map(|&id| (id, collect_for_meter(id)))
        .collect()
}

/// Run a command for meter data and return its output, if it succeeded
/// within COMMAND_TIMEOUT with at most MAX_COMMAND_OUTPUT of it (more ends
/// the command). On Linux the command is ended if htop quits while it runs.
/// Nothing is run with --readonly.
pub fn run_command(command: &mut Command) -> Option<String> {
    if crate::core::readonly_mode() {
        return None;
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // SAFETY: getpid is called before forking; in the child, prctl and
        // getppid are async-signal-safe
        let parent = unsafe { libc::getpid() };
        // End the child with the thread waiting for it; if htop exited
        // before that was armed, do not start at all
        unsafe {
            command.pre_exec(move || {
                libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL);
                if libc::getppid() != parent {
                    return Err(std::io::Error::from_raw_os_error(libc::ESRCH));
                }
                Ok(())
            });
        }
    }
    let mut child = command.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    // Read without blocking, so neither a hung command nor a grandchild left
    // holding the pipe can keep this thread past the deadline
    {
        use std::os::unix::io::AsRawFd;
        let fd = stdout.as_raw_fd();
        // SAFETY: fcntl on a descriptor this function owns
        unsafe {
            let flags = libc::fcntl(fd, libc::F_GETFL);
            libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK);
        }
    }
    let deadline = Instant::now() + COMMAND_TIMEOUT;
    let mut output = Vec::new();
    let mut buf = [0u8; 4096];
    let mut status = None;
    loop {
        // Take what the pipe has, but no more than a meter could want, and
        // not past the deadline
        loop {
            match std::io::Read::read(&mut stdout, &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => output.extend_from_slice(&buf[..n]),
            }
            if output.len() > MAX_COMMAND_OUTPUT || Instant::now() >= deadline {
                break;
            }
        }
        if status.is_some() {
            break;
        }
        let too_much = output.len() > MAX_COMMAND_OUTPUT;
        match child.try_wait() {
            // Exited: one last read for what it wrote before exiting
            Ok(Some(exited)) if !too_much => status = Some(exited),
            Ok(None) if !too_much && Instant::now() < deadline => {
                std::thread::sleep(Duration::from_millis(10));
            }
            // Timed out, too much output, or cannot be waited for: never
            // leave it running. It is reaped on a thread of its own, which
            // no meter waits for (one stuck in the kernel may take a while).
            _ => {
                let _ = child.kill();
                let _ = std::thread::Builder::new()
                    .name("meter-reap".into())
                    .spawn(move || {
                        let _ = child.wait();
                    });
                return None;
            }
        }
    }
    let status = status?;
    status
        .success()
        .then(|| String::from_utf8_lossy(&output).into_owned())
}

/// Collect expensive data for a single meter type
fn collect_for_meter(id: MeterDataId) -> Option<MeterExpensiveData> {
    match id {
        MeterDataId::Battery => collect_battery_data(),
        MeterDataId::Pressure(resource) => {
            Some(MeterExpensiveData::Pressure(PsiLines::read(resource)))
        }
        MeterDataId::SELinux => Some(MeterExpensiveData::SELinux(SelinuxState::current())),
        MeterDataId::HugePages => Some(MeterExpensiveData::HugePages(HugePageUsage::read())),
        MeterDataId::Zram => Some(MeterExpensiveData::Zram(ZramUsage::read())),
        MeterDataId::Systemd(manager) => {
            Some(MeterExpensiveData::Systemd(SystemdState::read(manager)))
        }
    }
}

/// Collect battery data (platform-specific)
#[cfg(target_os = "macos")]
fn collect_battery_data() -> Option<MeterExpensiveData> {
    use std::process::Command;

    // Use pmset to get battery info on macOS
    let mut pmset = Command::new("pmset");
    pmset.args(["-g", "batt"]);
    let output_str = run_command(&mut pmset)?;

    let mut percent = None;
    let mut ac_presence = ACPresence::Unknown;

    for line in output_str.lines() {
        if line.contains("AC Power") {
            ac_presence = ACPresence::Online;
        } else if line.contains("Battery Power") {
            ac_presence = ACPresence::Offline;
        }

        // Look for percentage like "100%"
        if let Some(pct_pos) = line.find('%') {
            let before = &line[..pct_pos];
            if let Some(num_start) = before.rfind(|c: char| !c.is_ascii_digit() && c != '.') {
                if let Ok(pct) = before[num_start + 1..].trim().parse::<f64>() {
                    percent = Some(pct);
                }
            } else if let Ok(pct) = before.trim().parse::<f64>() {
                percent = Some(pct);
            }
        }
    }

    Some(MeterExpensiveData::Battery {
        percent: percent.unwrap_or(0.0),
        ac_presence,
        available: percent.is_some(),
    })
}

#[cfg(target_os = "linux")]
fn collect_battery_data() -> Option<MeterExpensiveData> {
    use std::fs;
    use std::path::Path;

    let power_supply_path = Path::new("/sys/class/power_supply");

    if !power_supply_path.exists() {
        return Some(MeterExpensiveData::Battery {
            percent: 0.0,
            ac_presence: ACPresence::Unknown,
            available: false,
        });
    }

    let mut total_capacity = 0.0;
    let mut battery_count = 0;
    let mut ac_presence = ACPresence::Unknown;

    if let Ok(entries) = fs::read_dir(power_supply_path) {
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let name = entry.file_name();
            let name_str = name.to_string_lossy();

            // Check for AC adapter
            if name_str.starts_with("AC")
                || name_str.starts_with("ACAD")
                || name_str.contains("ADP")
            {
                let online_path = path.join("online");
                if let Ok(content) = fs::read_to_string(&online_path) {
                    ac_presence = if content.trim() == "1" {
                        ACPresence::Online
                    } else {
                        ACPresence::Offline
                    };
                }
            }

            // Check for battery
            if name_str.starts_with("BAT") {
                let capacity_path = path.join("capacity");
                if let Ok(content) = fs::read_to_string(&capacity_path)
                    && let Ok(cap) = content.trim().parse::<f64>()
                {
                    total_capacity += cap;
                    battery_count += 1;
                }
            }
        }
    }

    if battery_count > 0 {
        Some(MeterExpensiveData::Battery {
            percent: total_capacity / battery_count as f64,
            ac_presence,
            available: true,
        })
    } else {
        Some(MeterExpensiveData::Battery {
            percent: 0.0,
            ac_presence,
            available: false,
        })
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
fn collect_battery_data() -> Option<MeterExpensiveData> {
    Some(MeterExpensiveData::Battery {
        percent: 0.0,
        ac_presence: ACPresence::Unknown,
        available: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_collector_reports_and_its_result_is_taken_once() {
        let mut scanner = MeterBackgroundScanner::new();
        assert!(scanner.try_take_results().is_none());
        scanner.start_scan(vec![MeterDataId::SELinux]);
        for _ in 0..500 {
            if !scanner.is_running() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let results = scanner.try_take_results().unwrap_or_default();
        assert!(results.contains_key(&MeterDataId::SELinux));
        assert!(scanner.try_take_results().is_none());
    }

    #[test]
    fn a_running_collector_is_not_started_twice() {
        let mut scanner = MeterBackgroundScanner::new();
        lock(&scanner.state)
            .in_flight
            .insert(MeterDataId::SELinux, Instant::now());
        scanner.start_scan(vec![MeterDataId::SELinux]);
        // Nothing new ran, so nothing finished it
        std::thread::sleep(Duration::from_millis(50));
        assert!(scanner.try_take_results().is_none());
        assert!(scanner.is_running());
    }

    #[test]
    fn a_recent_quick_collector_is_polled_for_closely() {
        let scanner = MeterBackgroundScanner::new();
        let id = MeterDataId::Systemd(SystemdManager::System);
        lock(&scanner.state).in_flight.insert(id, Instant::now());
        assert_eq!(scanner.poll_interval(), Some(PROMPT_POLL));
        // Slow last time (a manager not answering): only now and then
        lock(&scanner.state).slow_last.insert(id);
        assert_eq!(scanner.poll_interval(), Some(SLOW_POLL));
        // Running for longer than the prompt wait: only now and then too
        let mut state = lock(&scanner.state);
        state.slow_last.clear();
        state.in_flight.insert(id, Instant::now() - PROMPT_WAIT);
        drop(state);
        assert_eq!(scanner.poll_interval(), Some(SLOW_POLL));
        lock(&scanner.state).in_flight.clear();
        assert_eq!(scanner.poll_interval(), None);
    }

    #[test]
    fn a_finished_collector_remembers_whether_it_was_slow() {
        let state = Arc::new(Mutex::new(CollectorState::default()));
        let id = MeterDataId::Systemd(SystemdManager::User);
        lock(&state)
            .in_flight
            .insert(id, Instant::now() - PROMPT_WAIT);
        drop(EndCollector {
            state: Arc::clone(&state),
            id,
        });
        assert!(lock(&state).slow_last.contains(&id));
        assert!(lock(&state).in_flight.is_empty());
        lock(&state).in_flight.insert(id, Instant::now());
        drop(EndCollector {
            state: Arc::clone(&state),
            id,
        });
        assert!(!lock(&state).slow_last.contains(&id));
    }

    #[test]
    fn a_command_gives_its_output_only_when_it_succeeds() {
        assert_eq!(
            run_command(Command::new("echo").arg("hi")).as_deref(),
            Some("hi\n")
        );
        assert_eq!(run_command(&mut Command::new("false")), None);
        assert_eq!(run_command(&mut Command::new("/nonexistent/command")), None);
    }

    #[test]
    fn a_grandchild_holding_the_pipe_does_not_hold_up_the_read() {
        let start = Instant::now();
        let output = run_command(Command::new("sh").args(["-c", "sleep 5 & echo hi"]));
        assert_eq!(output.as_deref(), Some("hi\n"));
        assert!(
            start.elapsed() < COMMAND_TIMEOUT,
            "took {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn a_command_that_writes_without_end_is_stopped() {
        let start = Instant::now();
        assert_eq!(run_command(&mut Command::new("yes")), None);
        assert!(
            start.elapsed() < COMMAND_TIMEOUT,
            "took {:?}",
            start.elapsed()
        );
    }

    #[test]
    fn a_pending_result_is_polled_for_at_once() {
        let scanner = MeterBackgroundScanner::new();
        assert_eq!(scanner.poll_interval(), None);
        scanner.push_result(MeterDataId::SELinux, None);
        assert_eq!(scanner.poll_interval(), Some(PROMPT_POLL));
    }

    #[test]
    fn test_meter_data_id_hash() {
        use std::collections::HashSet;

        let mut set = HashSet::new();
        set.insert(MeterDataId::Battery);
        assert!(set.contains(&MeterDataId::Battery));
    }
}
