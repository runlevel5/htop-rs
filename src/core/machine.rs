//! Machine - System state representation
//!
//! This module contains the Machine struct which holds system-wide state
//! including CPU, memory, and process information.

use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::field_widths::FieldWidths;
use super::io_rate_clock::{IoRateClock, system_clock_ms};
#[cfg(target_os = "linux")]
use super::process::ScanFlags;
use super::process::{CommandStrParams, Process, ProcessField, ProcessList};

/// Memory type alias (in KB, unsigned for values that are always present)
pub type Memory = u64;

/// Optional memory type alias (in KB, -1 means not available on this platform)
pub type OptionalMemory = i64;

/// Constant for "not available" optional memory value
pub const MEMORY_NOT_AVAILABLE: OptionalMemory = -1;

/// CPU time data for a single CPU core
#[derive(Debug, Clone, Default)]
pub struct CpuData {
    pub user_time: u64,
    pub nice_time: u64,
    pub system_time: u64,
    pub idle_time: u64,
    pub iowait_time: u64,
    pub irq_time: u64,
    pub softirq_time: u64,
    pub steal_time: u64,
    pub guest_time: u64,
    pub guest_nice_time: u64,

    // Previous values for calculating deltas
    pub prev_user: u64,
    pub prev_nice: u64,
    pub prev_system: u64,
    pub prev_idle: u64,
    pub prev_iowait: u64,
    pub prev_irq: u64,
    pub prev_softirq: u64,
    pub prev_steal: u64,
    pub prev_guest: u64,
    pub prev_guest_nice: u64,

    // Calculated percentages
    pub user_percent: f64,
    pub nice_percent: f64,
    pub system_percent: f64,
    pub irq_percent: f64,
    pub softirq_percent: f64,
    pub steal_percent: f64,
    pub guest_percent: f64,
    pub iowait_percent: f64,
    pub total_percent: f64,

    pub online: bool,
    pub frequency: f64,           // in MHz
    pub temperature: Option<f32>, // in Celsius
}

impl CpuData {
    pub fn new() -> Self {
        Self {
            online: true,
            ..Default::default()
        }
    }

    /// Store current values as previous and update percentages
    pub fn update(&mut self) {
        let prev_total = self.prev_user
            + self.prev_nice
            + self.prev_system
            + self.prev_idle
            + self.prev_iowait
            + self.prev_irq
            + self.prev_softirq
            + self.prev_steal;

        let curr_total = self.user_time
            + self.nice_time
            + self.system_time
            + self.idle_time
            + self.iowait_time
            + self.irq_time
            + self.softirq_time
            + self.steal_time;

        let total_delta = (curr_total - prev_total) as f64;

        if total_delta > 0.0 {
            self.user_percent = ((self.user_time - self.prev_user) as f64 / total_delta) * 100.0;
            self.nice_percent = ((self.nice_time - self.prev_nice) as f64 / total_delta) * 100.0;
            self.system_percent =
                ((self.system_time - self.prev_system) as f64 / total_delta) * 100.0;
            self.irq_percent = ((self.irq_time - self.prev_irq) as f64 / total_delta) * 100.0;
            self.softirq_percent =
                ((self.softirq_time - self.prev_softirq) as f64 / total_delta) * 100.0;
            self.steal_percent = ((self.steal_time - self.prev_steal) as f64 / total_delta) * 100.0;
            self.guest_percent = ((self.guest_time - self.prev_guest) as f64 / total_delta) * 100.0;
            self.iowait_percent =
                ((self.iowait_time - self.prev_iowait) as f64 / total_delta) * 100.0;

            self.total_percent =
                100.0 - ((self.idle_time - self.prev_idle) as f64 / total_delta) * 100.0;
        }

        // Store current as previous
        self.prev_user = self.user_time;
        self.prev_nice = self.nice_time;
        self.prev_system = self.system_time;
        self.prev_idle = self.idle_time;
        self.prev_iowait = self.iowait_time;
        self.prev_irq = self.irq_time;
        self.prev_softirq = self.softirq_time;
        self.prev_steal = self.steal_time;
        self.prev_guest = self.guest_time;
        self.prev_guest_nice = self.guest_nice_time;
    }
}

/// Users table for caching UID -> username mappings
#[derive(Debug, Default)]
pub struct UsersTable {
    users: HashMap<u32, String>,
}

impl UsersTable {
    pub fn new() -> Self {
        Self {
            users: HashMap::new(),
        }
    }

    /// Get username for a UID, caching the result
    pub fn get_username(&mut self, uid: u32) -> &str {
        self.users.entry(uid).or_insert_with(|| {
            // Try to look up the username
            #[cfg(unix)]
            {
                if let Ok(Some(user)) = nix::unistd::User::from_uid(nix::unistd::Uid::from_raw(uid))
                {
                    return user.name;
                }
            }
            // Fall back to UID as string
            uid.to_string()
        })
    }
}

/// Main system state container
#[derive(Debug)]
pub struct Machine {
    // Timing
    pub realtime: SystemTime,
    pub realtime_ms: u64,
    /// Time of the last system-metric scan (every tick, paused or not) on a
    /// clock that counts through suspend, for the disk and network I/O rates
    pub system_scan_ms: u64,
    pub monotonic_ms: u64,
    pub prev_monotonic_ms: u64,
    pub last_scan: Instant,
    /// Fixed origin for the cumulative monotonic_ms clock
    pub monotonic_origin: Instant,

    // Iteration control
    pub iterations_remaining: i64,

    // Memory statistics (in KB)
    pub total_mem: Memory,
    pub used_mem: Memory,
    pub buffers_mem: Memory,
    pub cached_mem: Memory,
    pub shared_mem: OptionalMemory, // -1 if not available (e.g., macOS)
    pub available_mem: OptionalMemory, // -1 if not available
    pub compressed_mem: OptionalMemory, // -1 if not available (only macOS has this)

    // Swap statistics (in KB)
    pub total_swap: Memory,
    pub used_swap: Memory,
    pub cached_swap: Memory,

    // CPU information
    pub active_cpus: u32,
    pub existing_cpus: u32,
    pub cpus: Vec<CpuData>,
    pub avg_cpu: CpuData, // Average/combined CPU stats

    // Disk IO statistics
    pub disk_io_read_bytes: u64,    // Total bytes read (cumulative)
    pub disk_io_write_bytes: u64,   // Total bytes written (cumulative)
    pub disk_io_ms_time_spend: u64, // Total ms spent on IO (cumulative)
    pub disk_io_num_disks: u64,     // Number of disks
    pub disk_io_read_rate: f64,     // Bytes per second
    pub disk_io_write_rate: f64,    // Bytes per second
    pub disk_io_utilization: f64,   // Percentage utilization (across all disks)
    /// When the disks were read
    pub disk_io_clock: IoRateClock,

    // Network IO statistics
    pub net_io_bytes_received: u64, // Total bytes received (cumulative)
    pub net_io_bytes_transmitted: u64, // Total bytes transmitted (cumulative)
    pub net_io_packets_received: u64, // Total packets received (cumulative)
    pub net_io_packets_transmitted: u64, // Total packets transmitted (cumulative)
    pub net_io_receive_rate: f64,   // Bytes per second
    pub net_io_transmit_rate: f64,  // Bytes per second
    pub net_io_receive_packets: u64, // Packets per second (rate)
    pub net_io_transmit_packets: u64, // Packets per second (rate)
    /// When the network was read
    pub net_io_clock: IoRateClock,

    // Users
    pub users_table: UsersTable,
    pub htop_user_id: u32,
    pub max_user_id: u32,
    pub filter_user_id: Option<u32>,

    // Processes
    pub processes: ProcessList,
    pub max_pid: i32,
    pub pid_filter: Option<HashSet<u32>>,

    // Sorting
    pub sort_key: ProcessField,
    pub sort_descending: bool,
    pub needs_sort: bool, // Flag to defer sorting until render time

    // Running/thread counts
    pub running_tasks: u32,
    pub total_tasks: u32,
    pub userland_threads: u32,
    pub kernel_threads: u32,

    // System information
    pub hostname: String,
    pub kernel_version: String,
    pub uptime: Duration,
    pub load_average: [f64; 3],

    // Boot time
    pub boot_time: i64,

    // File descriptors
    pub fd_used: Option<u64>, // Number of allocated file descriptors (None if unknown)
    pub fd_max: Option<u64>,  // Maximum file descriptors (None if unlimited/unknown)

    // Settings copied from Settings for platform access
    pub update_process_names: bool,
    pub show_cpu_frequency: bool,
    pub hide_userland_threads: bool,

    /// Whether to check for deleted libraries (highlight_deleted_exe setting)
    /// When false, skips expensive /proc/PID/maps scanning
    pub check_deleted_libs: bool,

    // Scan flags for conditional /proc reads (computed from current screen's fields)
    #[cfg(target_os = "linux")]
    pub scan_flags: ScanFlags,

    // Track if we've done at least one thread scan (for initial discovery)
    pub threads_discovered: bool,

    // Track if initial scan/draw cycle is complete (for highlight_changes feature)
    // This prevents all processes from being highlighted as "new" on startup
    pub initial_scan_done: bool,

    // Dynamic field widths for columns
    pub field_widths: FieldWidths,

    // Background scanner for expensive /proc reads (Linux only)
    #[cfg(target_os = "linux")]
    pub bg_scanner: Option<crate::platform::linux_bg_scanner::LinuxBackgroundScanner>,

    // Background scanner for expensive syscalls (macOS only)
    #[cfg(target_os = "macos")]
    pub bg_scanner: Option<crate::platform::darwin_bg_scanner::DarwinBackgroundScanner>,
}

impl Machine {
    pub fn new(filter_user_id: Option<u32>) -> Self {
        let htop_user_id = unsafe { libc::geteuid() };

        Self {
            realtime: SystemTime::now(),
            realtime_ms: 0,
            system_scan_ms: 0,
            monotonic_ms: 0,
            prev_monotonic_ms: 0,
            last_scan: Instant::now(),
            monotonic_origin: Instant::now(),
            iterations_remaining: -1,
            total_mem: 0,
            used_mem: 0,
            buffers_mem: 0,
            cached_mem: 0,
            shared_mem: MEMORY_NOT_AVAILABLE,
            available_mem: MEMORY_NOT_AVAILABLE,
            compressed_mem: MEMORY_NOT_AVAILABLE,
            total_swap: 0,
            used_swap: 0,
            cached_swap: 0,
            active_cpus: 1,
            existing_cpus: 1,
            cpus: Vec::new(),
            avg_cpu: CpuData::new(),
            disk_io_read_bytes: 0,
            disk_io_write_bytes: 0,
            disk_io_ms_time_spend: 0,
            disk_io_num_disks: 0,
            disk_io_read_rate: 0.0,
            disk_io_write_rate: 0.0,
            disk_io_utilization: 0.0,
            disk_io_clock: IoRateClock::default(),
            net_io_bytes_received: 0,
            net_io_bytes_transmitted: 0,
            net_io_packets_received: 0,
            net_io_packets_transmitted: 0,
            net_io_receive_rate: 0.0,
            net_io_transmit_rate: 0.0,
            net_io_receive_packets: 0,
            net_io_transmit_packets: 0,
            net_io_clock: IoRateClock::default(),
            users_table: UsersTable::new(),
            htop_user_id,
            max_user_id: 0,
            filter_user_id,
            processes: ProcessList::new(),
            max_pid: 32768,
            pid_filter: None,
            sort_key: ProcessField::PercentCpu,
            sort_descending: true,
            needs_sort: true,
            running_tasks: 0,
            total_tasks: 0,
            userland_threads: 0,
            kernel_threads: 0,
            hostname: String::new(),
            kernel_version: String::new(),
            uptime: Duration::ZERO,
            load_average: [0.0, 0.0, 0.0],
            boot_time: 0,
            fd_used: None,
            fd_max: None,
            update_process_names: false,
            show_cpu_frequency: false,
            hide_userland_threads: false,
            check_deleted_libs: true, // Default to true, matches highlight_deleted_exe default
            #[cfg(target_os = "linux")]
            scan_flags: ScanFlags::empty(),
            threads_discovered: false,
            initial_scan_done: false,
            field_widths: FieldWidths::new(),
            #[cfg(target_os = "linux")]
            bg_scanner: None,
            #[cfg(target_os = "macos")]
            bg_scanner: None,
        }
    }

    /// Set PID filter for showing only specific PIDs
    pub fn set_pid_filter(&mut self, pids: Vec<u32>) {
        self.pid_filter = Some(pids.into_iter().collect());
    }

    /// Check if a process should be shown based on filters
    pub fn should_show_process(&self, process: &Process) -> bool {
        // Check PID filter by thread group, like C htop, so the threads of a
        // listed process are shown too
        if let Some(ref filter) = self.pid_filter
            && !filter.contains(&(process.tgid as u32))
        {
            return false;
        }

        // Check user filter
        if let Some(uid) = self.filter_user_id
            && process.uid != uid
        {
            return false;
        }

        true
    }

    /// Perform a full system scan
    pub fn scan(&mut self) {
        // Timestamps for a system-metric scan, which runs every tick even
        // while paused. The disk and network I/O rates use system_scan_ms,
        // a monotonic clock that counts through suspend (not monotonic_ms,
        // which only the table scans advance)
        self.system_scan_ms = system_clock_ms();
        self.realtime = SystemTime::now();
        self.realtime_ms = self
            .realtime
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);

        // Platform-specific scanning is done in the platform module
        // This just updates timestamps
    }

    /// Update the monotonic timestamps before a process table scan.
    ///
    /// Per-process CPU percentages, IO rates and highlight timing are derived
    /// from the interval between two table scans, so this clock must only
    /// advance when the process table is actually scanned - not when only the
    /// system metrics are sampled (e.g. while paused).
    pub fn scan_tables_prepare(&mut self) {
        self.prev_monotonic_ms = self.monotonic_ms;
        self.monotonic_ms = (self.monotonic_origin.elapsed().as_millis() as u64).max(1);
        self.last_scan = Instant::now();
    }

    /// Update the process list after scanning
    pub fn update_processes(
        &mut self,
        cmd_params: Option<&CommandStrParams>,
        tree_separator: &str,
        highlight_changes: bool,
        highlight_delay_secs: i32,
    ) {
        // Clean up processes that no longer exist and build command strings
        self.processes.cleanup(
            cmd_params,
            tree_separator,
            highlight_changes,
            highlight_delay_secs,
            self.monotonic_ms,
        );

        // Note: Task counts (total_tasks, running_tasks, userland_threads, kernel_threads)
        // are set by the platform-specific scan_processes() function, not here.
        // This matches C htop where DarwinProcessTable_scan() accumulates these values
        // during process iteration rather than after.

        // Sort processes only if needed (deferred sorting like C htop)
        self.sort_if_needed();
    }

    /// Sort the process list if a sort was requested
    pub fn sort_if_needed(&mut self) {
        if self.needs_sort {
            let ascending = !self.sort_descending;
            self.processes.sort_by(self.sort_key, ascending);
            self.needs_sort = false;
        }
    }

    /// Replace the process table with a fresh scan from the table scanner.
    ///
    /// The scanner's copy has no knowledge of what the UI did to the rows in
    /// the meantime, so the state only the UI changes (tags, collapsed tree
    /// nodes, which rows were shown) is carried over by PID.
    pub fn apply_table_snapshot(&mut self, snapshot: crate::core::TableSnapshot) {
        let previous = std::mem::replace(&mut self.processes, snapshot.processes);
        // Keep the order the user was looking at; a deferred sort will tidy up later
        self.processes.reorder_like(&previous);
        for old in previous.iter() {
            if let Some(process) = self.processes.get_mut(old.pid) {
                process.tagged = old.tagged;
                process.show_children = old.show_children;
                process.was_shown |= old.was_shown;
            }
        }
        self.field_widths = snapshot.field_widths;
        self.total_tasks = snapshot.total_tasks;
        self.running_tasks = snapshot.running_tasks;
        self.userland_threads = snapshot.userland_threads;
        self.kernel_threads = snapshot.kernel_threads;
        self.max_pid = snapshot.max_pid;
        self.max_user_id = snapshot.max_user_id;
        self.monotonic_ms = snapshot.monotonic_ms;
        self.prev_monotonic_ms = snapshot.prev_monotonic_ms;
    }

    /// Request a sort on next update (deferred sorting)
    pub fn request_sort(&mut self) {
        self.needs_sort = true;
    }

    /// Whether the disks are due to be read again (rate limited to give
    /// rates a sane span)
    pub fn disk_io_read_due(&self) -> bool {
        self.disk_io_clock.due(self.system_scan_ms)
    }

    /// Store a successful disk reading (cumulative totals) taken now, with
    /// the rates and busy time since the previous one
    pub fn record_disk_io_sample(
        &mut self,
        bytes_read: u64,
        bytes_written: u64,
        busy_ms: u64,
        num_disks: u64,
    ) {
        if let Some(interval_ms) = self.disk_io_clock.read(self.system_scan_ms)
            && interval_ms > 0
        {
            let per_second = 1000.0 / interval_ms as f64;
            let delta = |now: u64, before: u64| now.saturating_sub(before) as f64;
            self.disk_io_read_rate = delta(bytes_read, self.disk_io_read_bytes) * per_second;
            self.disk_io_write_rate = delta(bytes_written, self.disk_io_write_bytes) * per_second;
            // Summed over the disks, so over 100 when several are busy
            self.disk_io_utilization =
                delta(busy_ms, self.disk_io_ms_time_spend) * 100.0 / interval_ms as f64;
        }
        self.disk_io_read_bytes = bytes_read;
        self.disk_io_write_bytes = bytes_written;
        self.disk_io_ms_time_spend = busy_ms;
        self.disk_io_num_disks = num_disks;
    }

    /// Note that disk statistics could not be read
    pub fn mark_disk_io_unavailable(&mut self) {
        self.disk_io_clock.failed(self.system_scan_ms);
    }

    /// Whether the network is due to be read again
    pub fn net_io_read_due(&self) -> bool {
        self.net_io_clock.due(self.system_scan_ms)
    }

    /// Store a successful network reading (cumulative totals over the
    /// interfaces, loopback excluded) taken now, with the rates since the
    /// previous one
    pub fn record_net_io_sample(
        &mut self,
        bytes_received: u64,
        bytes_transmitted: u64,
        packets_received: u64,
        packets_transmitted: u64,
    ) {
        if let Some(interval_ms) = self.net_io_clock.read(self.system_scan_ms)
            && interval_ms > 0
        {
            let rate = |now: u64, before: u64| {
                now.saturating_sub(before) as f64 * 1000.0 / interval_ms as f64
            };
            self.net_io_receive_rate = rate(bytes_received, self.net_io_bytes_received);
            self.net_io_transmit_rate = rate(bytes_transmitted, self.net_io_bytes_transmitted);
            // Whole packets per second, as C htop
            self.net_io_receive_packets =
                rate(packets_received, self.net_io_packets_received) as u64;
            self.net_io_transmit_packets =
                rate(packets_transmitted, self.net_io_packets_transmitted) as u64;
        }
        self.net_io_bytes_received = bytes_received;
        self.net_io_bytes_transmitted = bytes_transmitted;
        self.net_io_packets_received = packets_received;
        self.net_io_packets_transmitted = packets_transmitted;
    }

    /// Note that network statistics could not be read
    pub fn mark_net_io_unavailable(&mut self) {
        self.net_io_clock.failed(self.system_scan_ms);
    }

    /// Get time delta in milliseconds since last scan
    pub fn time_delta_ms(&self) -> u64 {
        if self.prev_monotonic_ms > 0 {
            self.monotonic_ms.saturating_sub(self.prev_monotonic_ms)
        } else {
            1000 // Assume 1 second for first scan
        }
    }

    /// Check if a CPU is online
    pub fn is_cpu_online(&self, id: usize) -> bool {
        self.cpus.get(id).map(|c| c.online).unwrap_or(false)
    }

    /// Get memory usage percentage
    pub fn memory_percentage(&self) -> f64 {
        if self.total_mem > 0 {
            (self.used_mem as f64 / self.total_mem as f64) * 100.0
        } else {
            0.0
        }
    }

    /// Get swap usage percentage
    pub fn swap_percentage(&self) -> f64 {
        if self.total_swap > 0 {
            (self.used_swap as f64 / self.total_swap as f64) * 100.0
        } else {
            0.0
        }
    }

    /// Format memory value with human-readable units
    pub fn format_memory(kb: Memory) -> String {
        if kb < 1024 {
            format!("{kb}K")
        } else if kb < 1024 * 1024 {
            format!("{:.1}M", kb as f64 / 1024.0)
        } else if kb < 1024 * 1024 * 1024 {
            format!("{:.2}G", kb as f64 / 1024.0 / 1024.0)
        } else {
            format!("{:.2}T", kb as f64 / 1024.0 / 1024.0 / 1024.0)
        }
    }
}

impl Default for Machine {
    fn default() -> Self {
        Self::new(None)
    }
}

#[cfg(test)]
mod scan_timing_tests {
    use super::Machine;
    use std::thread::sleep;
    use std::time::Duration;

    #[test]
    fn table_scan_clock_is_cumulative() {
        let mut m = Machine::default();
        m.scan_tables_prepare();
        let first = m.monotonic_ms;
        sleep(Duration::from_millis(30));
        m.scan_tables_prepare();
        sleep(Duration::from_millis(30));
        m.scan_tables_prepare();

        assert!(m.monotonic_ms > m.prev_monotonic_ms);
        assert!(m.prev_monotonic_ms > first);
        // Interval between the last two table scans, not a difference of intervals
        assert!(m.time_delta_ms() >= 30, "delta was {}", m.time_delta_ms());
    }

    #[test]
    fn system_scan_does_not_advance_table_clock() {
        let mut m = Machine::default();
        m.scan_tables_prepare();
        sleep(Duration::from_millis(10));
        m.scan_tables_prepare();
        let (mono, prev) = (m.monotonic_ms, m.prev_monotonic_ms);

        sleep(Duration::from_millis(10));
        m.scan();

        assert_eq!(m.monotonic_ms, mono);
        assert_eq!(m.prev_monotonic_ms, prev);
        assert!(m.realtime_ms > 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn process(pid: i32, tgid: i32, uid: u32) -> Process {
        let mut p = Process::new(pid);
        p.tgid = tgid;
        p.uid = uid;
        p
    }

    #[test]
    fn pid_filter_shows_listed_processes_and_their_threads() {
        let mut machine = Machine::new(None);
        machine.set_pid_filter(vec![100, 200]);
        assert!(machine.should_show_process(&process(100, 100, 0)));
        assert!(machine.should_show_process(&process(200, 200, 0)));
        // A thread of a listed process
        assert!(machine.should_show_process(&process(101, 100, 0)));
        assert!(!machine.should_show_process(&process(300, 300, 0)));
    }

    #[test]
    fn pid_and_user_filters_both_apply() {
        let mut machine = Machine::new(Some(1000));
        machine.set_pid_filter(vec![100, 200]);
        assert!(machine.should_show_process(&process(100, 100, 1000)));
        assert!(!machine.should_show_process(&process(200, 200, 0)));
        assert!(!machine.should_show_process(&process(300, 300, 1000)));
    }

    #[test]
    fn no_filters_show_everything() {
        let machine = Machine::new(None);
        assert!(machine.should_show_process(&process(1, 1, 0)));
    }
}
