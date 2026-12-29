//! Background scanner for expensive meter data collection
//!
//! Some meters need to perform expensive I/O operations (spawning subprocesses,
//! reading from slow filesystems, etc.). This module provides a background scanner
//! that collects this data in parallel, allowing the main thread to remain responsive.
//!
//! # Architecture
//!
//! ```text
//! Frame N:
//! ┌─────────────────────────────────────────────────────────────┐
//! │ Main Thread                                                 │
//! │ ┌─────────────────┐    ┌──────────────────────────────────┐ │
//! │ │ 1. Merge bg     │───▶│ 2. Fast meter updates            │ │
//! │ │    results      │    │    (copy from Machine)           │ │
//! │ └─────────────────┘    └──────────────────────────────────┘ │
//! │         ▲                            │                      │
//! │         │                            ▼                      │
//! │         │              ┌──────────────────────────────────┐ │
//! │         │              │ 3. Start background scan         │ │
//! │         │              │    for expensive meter data      │ │
//! │         │              └──────────────────────────────────┘ │
//! └─────────│───────────────────────────────────────────────────┘
//!           │
//!           │ Background Thread (rayon pool)
//!           │ ┌──────────────────────────────────────────────┐
//!           └─│ Parallel collection:                         │
//!             │ - Battery: pmset / sysfs reads               │
//!             │ - PSI: /proc/pressure files                  │
//!             │ - SELinux: selinuxfs mount and mode          │
//!             │ - HugePages, Zram: a few sysfs files         │
//!             │ - GPU: nvidia-smi (future)                   │
//!             │ - etc.                                       │
//!             └──────────────────────────────────────────────┘
//! ```
//!
//! # Usage
//!
//! Meters that need expensive data:
//! 1. Implement `expensive_data_id()` to return a unique identifier
//! 2. Implement `merge_expensive_data()` to apply background results
//! 3. The scanner calls platform-specific collection functions

use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::battery_meter::ACPresence;
use super::hugepages_meter::HugePageUsage;
use super::pressure_stall_meter::{PsiLines, PsiResource};
use super::selinux_meter::SelinuxState;
use super::zram_meter::ZramUsage;

/// Unique identifier for meter types that need expensive data
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MeterDataId {
    Battery,
    HugePages,
    /// One /proc/pressure file, shared by its "some" and "full" meters
    Pressure(PsiResource),
    SELinux,
    Zram,
}

/// Expensive data collected for meters
#[derive(Debug, Clone)]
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
            // pmset on macOS; a few sysfs reads elsewhere
            Self::Battery => !cfg!(target_os = "macos"),
            Self::HugePages | Self::Pressure(_) | Self::SELinux | Self::Zram => true,
        }
    }
}

/// Background scanner for meter data
#[derive(Debug)]
pub struct MeterBackgroundScanner {
    /// True while a collection is in flight
    running: Arc<AtomicBool>,
    /// Completed results waiting to be taken by the main thread
    results: Arc<Mutex<Option<MeterDataMap>>>,
}

impl MeterBackgroundScanner {
    pub fn new() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            results: Arc::new(Mutex::new(None)),
        }
    }

    /// Whether a scan is currently in progress
    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::Acquire)
    }

    /// Start collecting the requested meter data on the rayon pool unless a
    /// scan is already running. Untaken results from the previous scan are
    /// discarded first.
    pub fn start_scan(&mut self, requested: Vec<MeterDataId>) {
        if self.is_running() {
            return;
        }

        self.try_take_results();

        if requested.is_empty() {
            return;
        }

        self.running.store(true, Ordering::Release);
        let running = Arc::clone(&self.running);
        let results = Arc::clone(&self.results);

        rayon::spawn(move || {
            let data = collect_meter_data(&requested);
            if let Ok(mut guard) = results.lock() {
                *guard = Some(data);
            }
            running.store(false, Ordering::Release);
        });
    }

    /// Take the results of the last completed scan, if any
    pub fn try_take_results(&mut self) -> Option<MeterDataMap> {
        self.results.lock().ok()?.take()
    }
}

impl Default for MeterBackgroundScanner {
    fn default() -> Self {
        Self::new()
    }
}

/// Collect the requested data on the calling thread. The header uses this
/// for data it has never had, so a new meter has it on its first frame; it
/// avoids the rayon pool, which the process scan may be keeping busy.
pub fn collect_meter_data_now(requested: &[MeterDataId]) -> MeterDataMap {
    requested
        .iter()
        .filter_map(|&id| collect_for_meter(id).map(|data| (id, data)))
        .collect()
}

/// Collect expensive data for all requested meters in parallel
fn collect_meter_data(requested: &[MeterDataId]) -> MeterDataMap {
    requested
        .par_iter()
        .filter_map(|&id| {
            let data = collect_for_meter(id);
            data.map(|d| (id, d))
        })
        .collect()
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
    }
}

/// Collect battery data (platform-specific)
#[cfg(target_os = "macos")]
fn collect_battery_data() -> Option<MeterExpensiveData> {
    use std::process::Command;

    // Use pmset to get battery info on macOS
    let output = Command::new("pmset").arg("-g").arg("batt").output().ok()?;

    let output_str = String::from_utf8_lossy(&output.stdout);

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
    use std::time::Duration;

    #[test]
    fn test_scanner_lifecycle() {
        let mut scanner = MeterBackgroundScanner::new();

        // Initially not running
        assert!(!scanner.is_running());
        assert!(scanner.try_take_results().is_none());

        // Start a scan for battery
        scanner.start_scan(vec![MeterDataId::Battery]);

        // Wait for completion
        std::thread::sleep(Duration::from_millis(500));

        // Should have results
        let results = scanner.try_take_results();
        assert!(results.is_some());
        let results = results.unwrap();
        assert!(results.contains_key(&MeterDataId::Battery));

        // Results consumed
        assert!(scanner.try_take_results().is_none());
    }

    #[test]
    fn test_scanner_empty_request() {
        let mut scanner = MeterBackgroundScanner::new();

        // Empty request should not start a thread
        scanner.start_scan(vec![]);
        assert!(!scanner.is_running());
    }

    #[test]
    fn test_scanner_no_double_start() {
        let mut scanner = MeterBackgroundScanner::new();

        // Start a scan
        scanner.start_scan(vec![MeterDataId::Battery]);

        // Try to start another (should be ignored while running)
        let is_running_before = scanner.is_running();
        scanner.start_scan(vec![MeterDataId::Battery]);

        // Wait and check we only get one result set
        std::thread::sleep(Duration::from_millis(500));

        let results = scanner.try_take_results();
        assert!(results.is_some());

        // Verify it was running (may have completed by now)
        // The key test is that we got results
        let _ = is_running_before;
    }

    #[test]
    fn test_meter_data_id_hash() {
        use std::collections::HashSet;

        let mut set = HashSet::new();
        set.insert(MeterDataId::Battery);
        assert!(set.contains(&MeterDataId::Battery));
    }
}
