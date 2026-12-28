//! Linux platform implementation
//!
//! This module provides Linux-specific implementations for reading
//! process, CPU, and memory information from /proc filesystem.

use anyhow::Result;
use procfs::{CpuTime, Current, CurrentSI, KernelStats, Meminfo};
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use crate::core::{CpuData, Machine, Process, ProcessList, ProcessState, ScanFlags};
use rayon::prelude::*;

use super::linux_bg_scanner::{
    LinuxBackgroundScanner, LinuxExpensiveData, LinuxScanParams, start_linux_bg_scan,
};

// IO Priority constants (from linux/ioprio.h)
pub const IOPRIO_CLASS_NONE: i32 = 0;
pub const IOPRIO_CLASS_RT: i32 = 1; // Real-time
pub const IOPRIO_CLASS_BE: i32 = 2; // Best-effort
pub const IOPRIO_CLASS_IDLE: i32 = 3; // Idle

const IOPRIO_CLASS_SHIFT: i32 = 13;
const IOPRIO_PRIO_MASK: i32 = (1 << IOPRIO_CLASS_SHIFT) - 1;

/// IOPRIO_WHO_PROCESS: get/set IO priority for a process
const IOPRIO_WHO_PROCESS: i32 = 1;

/// Build an ioprio value from a class and a level
#[inline]
pub fn ioprio_tuple(class: i32, data: i32) -> i32 {
    (class << IOPRIO_CLASS_SHIFT) | (data & IOPRIO_PRIO_MASK)
}

/// Extract the IO priority class from an ioprio value
#[inline]
pub fn ioprio_class(ioprio: i32) -> i32 {
    ioprio >> IOPRIO_CLASS_SHIFT
}

/// Extract the IO priority data (level within class) from an ioprio value
#[inline]
pub fn ioprio_data(ioprio: i32) -> i32 {
    ioprio & IOPRIO_PRIO_MASK
}

/// Get IO priority for a process using ioprio_get syscall
/// Returns the IO priority value, or -1 on error
pub fn get_io_priority(pid: i32) -> i32 {
    #[cfg(target_os = "linux")]
    {
        // libc carries the syscall number for every Linux architecture
        // SAFETY: ioprio_get takes two plain integer arguments and touches no memory
        let result = unsafe {
            libc::syscall(
                libc::SYS_ioprio_get,
                IOPRIO_WHO_PROCESS as libc::c_int,
                pid as libc::c_int,
            )
        };
        if result < 0 { -1 } else { result as i32 }
    }
    #[cfg(not(target_os = "linux"))]
    {
        // Not available on non-Linux
        let _ = pid;
        -1
    }
}

/// Previous CPU times for calculating deltas
static PREV_CPU_TIMES: Mutex<Option<Vec<CpuTime>>> = Mutex::new(None);
static PREV_TOTAL_CPU: Mutex<Option<CpuTime>> = Mutex::new(None);

/// Initialize Linux platform
pub fn init() -> Result<()> {
    Ok(())
}

/// Cleanup Linux platform
pub fn done() {
    if let Ok(mut guard) = PREV_CPU_TIMES.lock() {
        *guard = None;
    }
    if let Ok(mut guard) = PREV_TOTAL_CPU.lock() {
        *guard = None;
    }
}

/// Get system information
pub fn get_system_info(machine: &mut Machine) {
    // Get hostname
    if let Ok(hostname) = std::fs::read_to_string("/proc/sys/kernel/hostname") {
        machine.hostname = hostname.trim().to_string();
    }

    // Get kernel version
    if let Ok(version) = std::fs::read_to_string("/proc/sys/kernel/osrelease") {
        machine.kernel_version = format!("Linux {}", version.trim());
    }

    // Get uptime
    if let Ok(uptime) = procfs::Uptime::current() {
        machine.uptime = Duration::from_secs_f64(uptime.uptime);
    }

    // Get boot time
    if let Ok(stat) = procfs::KernelStats::current() {
        machine.boot_time = stat.btime as i64;
    }

    // Get load averages
    if let Ok(loadavg) = procfs::LoadAverage::current() {
        machine.load_average = [
            loadavg.one as f64,
            loadavg.five as f64,
            loadavg.fifteen as f64,
        ];
    }
}

/// Convert Linux process state character to our ProcessState
fn convert_process_state(state: char) -> ProcessState {
    match state {
        'R' => ProcessState::Running,
        'S' => ProcessState::Sleeping,
        'D' => ProcessState::UninterruptibleWait,
        'Z' => ProcessState::Zombie,
        'T' => ProcessState::Stopped,
        't' => ProcessState::Traced,
        'W' => ProcessState::Paging,
        'X' | 'x' => ProcessState::Defunct,
        'K' => ProcessState::Idle, // Wakekill
        'P' => ProcessState::Idle, // Parked
        'I' => ProcessState::Idle,
        _ => ProcessState::Unknown,
    }
}

/// Scan CPU statistics
pub fn scan_cpu(machine: &mut Machine) {
    let kernel_stats = match KernelStats::current() {
        Ok(stats) => stats,
        Err(_) => return,
    };

    // Get number of CPUs
    let cpu_count = kernel_stats.cpu_time.len();

    // Initialize CPU data if needed
    let count_changed = machine.cpus.len() != cpu_count;
    if count_changed {
        machine.cpus.clear();
        for _ in 0..cpu_count {
            machine.cpus.push(CpuData::new());
        }
    }

    machine.active_cpus = cpu_count as u32;
    machine.existing_cpus = cpu_count as u32;

    // Update total/average CPU
    let total = &kernel_stats.total;
    {
        let prev_total = PREV_TOTAL_CPU.lock().ok();
        let prev_ref = prev_total.as_ref().and_then(|g| g.as_ref());
        update_cpu_data(&mut machine.avg_cpu, total, prev_ref);
    }
    if let Ok(mut guard) = PREV_TOTAL_CPU.lock() {
        *guard = Some(total.clone());
    }

    // Update per-CPU data. /proc/stat lists online CPUs in order, so after a
    // count change a position may be another CPU: skip one sample rather than
    // diffing against that CPU's counters.
    let prev_times = PREV_CPU_TIMES
        .lock()
        .ok()
        .and_then(|mut g| g.take())
        .filter(|_| !count_changed);
    let prev_map: HashMap<usize, &CpuTime> = prev_times
        .as_ref()
        .map(|v| v.iter().enumerate().collect())
        .unwrap_or_default();

    for (i, cpu_time) in kernel_stats.cpu_time.iter().enumerate() {
        if i < machine.cpus.len() {
            update_cpu_data(&mut machine.cpus[i], cpu_time, prev_map.get(&i).copied());
        }
    }

    if let Ok(mut guard) = PREV_CPU_TIMES.lock() {
        *guard = Some(kernel_stats.cpu_time.clone());
    }

    // Set running tasks from /proc/stat procs_running (like C htop does)
    // This is more accurate than counting processes with state 'R'
    if let Some(procs_running) = kernel_stats.procs_running {
        machine.running_tasks = procs_running;
    }
}

/// Update CPU data from procfs CpuTime
fn update_cpu_data(cpu: &mut CpuData, current: &CpuTime, prev: Option<&CpuTime>) {
    // Store previous values
    cpu.prev_user = cpu.user_time;
    cpu.prev_nice = cpu.nice_time;
    cpu.prev_system = cpu.system_time;
    cpu.prev_idle = cpu.idle_time;
    cpu.prev_iowait = cpu.iowait_time;
    cpu.prev_irq = cpu.irq_time;
    cpu.prev_softirq = cpu.softirq_time;
    cpu.prev_steal = cpu.steal_time;
    cpu.prev_guest = cpu.guest_time;
    cpu.prev_guest_nice = cpu.guest_nice_time;

    // Update current values
    cpu.user_time = current.user;
    cpu.nice_time = current.nice;
    cpu.system_time = current.system;
    cpu.idle_time = current.idle;
    cpu.iowait_time = current.iowait.unwrap_or(0);
    cpu.irq_time = current.irq.unwrap_or(0);
    cpu.softirq_time = current.softirq.unwrap_or(0);
    cpu.steal_time = current.steal.unwrap_or(0);
    cpu.guest_time = current.guest.unwrap_or(0);
    cpu.guest_nice_time = current.guest_nice.unwrap_or(0);

    // Calculate percentages if we have previous values
    if let Some(prev) = prev {
        let prev_total = prev.user
            + prev.nice
            + prev.system
            + prev.idle
            + prev.iowait.unwrap_or(0)
            + prev.irq.unwrap_or(0)
            + prev.softirq.unwrap_or(0)
            + prev.steal.unwrap_or(0);

        let curr_total = current.user
            + current.nice
            + current.system
            + current.idle
            + current.iowait.unwrap_or(0)
            + current.irq.unwrap_or(0)
            + current.softirq.unwrap_or(0)
            + current.steal.unwrap_or(0);

        // Counters only grow; saturate in case one went backwards
        let delta = |current: u64, prev: u64| current.saturating_sub(prev) as f64;
        let total_delta = delta(curr_total, prev_total);

        if total_delta > 0.0 {
            let percent = |current: Option<u64>, prev: Option<u64>| {
                delta(current.unwrap_or(0), prev.unwrap_or(0)) / total_delta * 100.0
            };
            cpu.user_percent = delta(current.user, prev.user) / total_delta * 100.0;
            cpu.nice_percent = delta(current.nice, prev.nice) / total_delta * 100.0;
            cpu.system_percent = delta(current.system, prev.system) / total_delta * 100.0;
            cpu.irq_percent = percent(current.irq, prev.irq);
            cpu.softirq_percent = percent(current.softirq, prev.softirq);
            cpu.steal_percent = percent(current.steal, prev.steal);
            cpu.guest_percent = percent(current.guest, prev.guest);
            cpu.iowait_percent = percent(current.iowait, prev.iowait);
            cpu.total_percent = 100.0 - delta(current.idle, prev.idle) / total_delta * 100.0;
        }
    }

    cpu.online = true;
}

/// Scan memory statistics
pub fn scan_memory(machine: &mut Machine) {
    let meminfo = match Meminfo::current() {
        Ok(info) => info,
        Err(_) => return,
    };

    // All values from procfs are in bytes, convert to KB
    machine.total_mem = meminfo.mem_total / 1024;

    // Calculate used memory
    // Used = Total - Free - Buffers - Cached - SReclaimable
    let free = meminfo.mem_free / 1024;
    machine.buffers_mem = meminfo.buffers / 1024;
    machine.cached_mem = meminfo.cached / 1024;
    let sreclaimable = meminfo.s_reclaimable.unwrap_or(0) / 1024;

    machine.used_mem = machine
        .total_mem
        .saturating_sub(free)
        .saturating_sub(machine.buffers_mem)
        .saturating_sub(machine.cached_mem)
        .saturating_sub(sreclaimable);

    machine.available_mem = meminfo
        .mem_available
        .map(|v| (v / 1024) as i64)
        .unwrap_or(-1);
    machine.shared_mem = meminfo.shmem.map(|v| (v / 1024) as i64).unwrap_or(-1);

    // Swap
    machine.total_swap = meminfo.swap_total / 1024;
    let swap_free = meminfo.swap_free / 1024;
    machine.used_swap = machine.total_swap.saturating_sub(swap_free);
    machine.cached_swap = meminfo.swap_cached / 1024;
}

/// Merge expensive data from background scanner into a process
fn merge_expensive_data(process: &mut Process, data: &LinuxExpensiveData) {
    if let Some(ref v) = data.cgroup {
        process.cgroup = Some(v.clone());
    }
    if let Some(ref v) = data.cgroup_short {
        process.cgroup_short = Some(v.clone());
    }
    if let Some(ref v) = data.container_short {
        process.container_short = Some(v.clone());
    }
    if let Some(v) = data.oom_score {
        process.oom_score = v;
    }
    if let Some(v) = data.m_pss {
        process.m_pss = v;
    }
    if let Some(v) = data.m_swap {
        process.m_swap = v;
    }
    if let Some(v) = data.m_psswp {
        process.m_psswp = v;
    }
    if let Some(v) = data.autogroup_id {
        process.autogroup_id = v;
    }
    if let Some(v) = data.autogroup_nice {
        process.autogroup_nice = v;
    }
    if let Some(ref v) = data.secattr {
        process.sec_attr = Some(v.clone());
    }
    if let Some(v) = data.m_lib {
        process.m_lib = v;
    }
    if let Some(v) = data.uses_deleted_lib {
        process.uses_deleted_lib = v;
    }
}

/// Flags that should be handled by background scanner (expensive reads)
const BG_SCAN_FLAGS: ScanFlags = ScanFlags::from_bits_truncate(
    ScanFlags::CGROUP.bits()
        | ScanFlags::OOM.bits()
        | ScanFlags::SMAPS.bits()
        | ScanFlags::AUTOGROUP.bits()
        | ScanFlags::SEC_ATTR.bits()
        | ScanFlags::LRS_FIX.bits(),
);

/// statm counts pages; process sizes are kept in KiB
fn pages_to_kib(pages: u64, page_size_kb: i64) -> i64 {
    pages as i64 * page_size_kb
}

/// A process's memory sizes in KiB, from /proc/PID/statm
#[derive(Debug, Clone, Copy, Default)]
struct Memory {
    virt: i64,
    resident: i64,
    share: i64,
    text: i64,
    data: i64,
}

impl Memory {
    fn from_statm(statm: &procfs::process::StatM, page_size_kb: i64) -> Self {
        Self {
            virt: pages_to_kib(statm.size, page_size_kb),
            resident: pages_to_kib(statm.resident, page_size_kb),
            share: pages_to_kib(statm.shared, page_size_kb),
            text: pages_to_kib(statm.text, page_size_kb),
            data: pages_to_kib(statm.data, page_size_kb),
        }
    }

    /// Store the sizes, and MEM% of `total_mem_kb`, in a process
    fn apply(&self, process: &mut Process, total_mem_kb: f64) {
        process.m_virt = self.virt;
        process.m_resident = self.resident;
        process.m_share = self.share;
        process.m_text = self.text;
        process.m_data = self.data;
        if total_mem_kb > 0.0 {
            process.percent_mem = ((self.resident as f64 / total_mem_kb) * 100.0) as f32;
        }
    }
}

/// When a scan happens, so a difference is taken only between readings of
/// consecutive scans: a column that was hidden, or a process not sampled
/// last time, has no previous reading to compare with
#[derive(Clone, Copy)]
struct ScanTime {
    /// Monotonic time of this scan and the previous one (0 before the first)
    now_ms: u64,
    prev_ms: u64,
}

impl ScanTime {
    /// Whether a reading taken at `read_ms` came from the previous scan
    fn is_previous(&self, read_ms: u64) -> bool {
        read_ms != 0 && read_ms == self.prev_ms && self.now_ms > self.prev_ms
    }

    fn seconds(&self) -> f64 {
        self.now_ms.saturating_sub(self.prev_ms) as f64 / 1000.0
    }
}

/// I/O and context switches of a process or thread. Each is None when its
/// columns are hidden, and Some(None) when it could not be read.
#[derive(Default)]
struct ActivitySample {
    io: Option<Option<procfs::process::Io>>,
    ctxt: Option<Option<u64>>,
}

impl ActivitySample {
    /// Read what `plan` asks for from a /proc/PID or /proc/PID/task/TID
    /// directory
    fn read(dir: &str, plan: &SamplePlan) -> Self {
        use procfs::FromRead;
        Self {
            io: plan
                .flags
                .contains(ScanFlags::IO)
                .then(|| procfs::process::Io::from_file(format!("{dir}/io")).ok()),
            ctxt: plan
                .flags
                .contains(ScanFlags::CTXT)
                .then(|| read_context_switches(&format!("{dir}/status"))),
        }
    }

    /// Store the readings. Values whose columns were hidden are forgotten,
    /// so they show as unknown, not stale, when the columns return.
    fn apply(self, process: &mut Process, time: ScanTime) {
        match self.io {
            Some(io) => apply_io(process, io, time),
            None if process.io_scan_ms != 0 => {
                apply_io(process, None, time);
                process.io_scan_ms = 0;
            }
            None => {}
        }
        match self.ctxt {
            Some(Some(total)) => apply_ctxt(process, total, time),
            Some(None) | None => {
                process.ctxt_switches = 0;
                process.ctxt_scan_ms = 0;
            }
        }
    }
}

/// A process or thread whose start time changed is a new one with a reused
/// ID: its earlier readings must not be compared with the new ones
fn forget_readings_if_restarted(process: &mut Process, starttime_ctime: i64) {
    if process.starttime_ctime != starttime_ctime {
        process.io_scan_ms = 0;
        process.ctxt_scan_ms = 0;
    }
    process.starttime_ctime = starttime_ctime;
}

/// Store /proc/PID/io, or mark every I/O column N/A when it could not be
/// read (another user's process, without privileges). Rates need a reading
/// from the previous scan; until then, or after an unreadable one, they are
/// unknown.
fn apply_io(process: &mut Process, io: Option<procfs::process::Io>, time: ScanTime) {
    let has_previous = time.is_previous(process.io_scan_ms);
    process.io_scan_ms = time.now_ms;
    let Some(io) = io else {
        process.io_rchar = u64::MAX;
        process.io_wchar = u64::MAX;
        process.io_syscr = u64::MAX;
        process.io_syscw = u64::MAX;
        process.io_read_bytes = u64::MAX;
        process.io_write_bytes = u64::MAX;
        process.io_cancelled_write_bytes = u64::MAX;
        process.io_rate_read_bps = f64::NAN;
        process.io_rate_write_bps = f64::NAN;
        return;
    };
    let rate = |now: u64, before: u64| {
        if has_previous && before != u64::MAX {
            now.saturating_sub(before) as f64 / time.seconds()
        } else {
            f64::NAN
        }
    };
    process.io_rate_read_bps = rate(io.read_bytes, process.io_read_bytes);
    process.io_rate_write_bps = rate(io.write_bytes, process.io_write_bytes);
    process.io_rchar = io.rchar;
    process.io_wchar = io.wchar;
    process.io_syscr = io.syscr;
    process.io_syscw = io.syscw;
    process.io_read_bytes = io.read_bytes;
    process.io_write_bytes = io.write_bytes;
    process.io_cancelled_write_bytes = io.cancelled_write_bytes;
}

/// Voluntary plus involuntary context switches from a status file. Only
/// those two lines are looked at, as C htop's LinuxProcessTable_readCtxtData.
fn read_context_switches(status_path: &str) -> Option<u64> {
    parse_context_switches(&std::fs::read_to_string(status_path).ok()?)
}

fn parse_context_switches(status: &str) -> Option<u64> {
    let count = |key: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .and_then(|rest| rest.trim().parse::<u64>().ok())
    };
    Some(count("voluntary_ctxt_switches:")? + count("nonvoluntary_ctxt_switches:")?)
}

/// CTXT shows the switches since the previous scan, as C htop; 0 until
/// there is a reading from the previous scan to compare with
fn apply_ctxt(process: &mut Process, total: u64, time: ScanTime) {
    process.ctxt_switches = if time.is_previous(process.ctxt_scan_ms) {
        total.saturating_sub(process.ctxt_total)
    } else {
        0
    };
    process.ctxt_total = total;
    process.ctxt_scan_ms = time.now_ms;
}

/// Names of controlling terminals, from their device numbers, as C htop's
/// LinuxProcessTable_updateTtyDevice
#[derive(Default)]
struct TtyNames {
    /// /proc/tty/drivers, read on first use and again before a retry
    drivers: Option<Vec<TtyDriver>>,
    names: HashMap<u64, String>,
    /// Terminals no driver path matched, and when they were last tried
    misses: HashMap<u64, std::time::Instant>,
}

/// How long a terminal that could not be named waits before another try
const TTY_RETRY: std::time::Duration = std::time::Duration::from_secs(10);

/// One line of /proc/tty/drivers: a device path, its major number and the
/// range of minor numbers it covers
struct TtyDriver {
    path: String,
    major: u32,
    minors: std::ops::RangeInclusive<u32>,
}

static TTY_NAMES: std::sync::LazyLock<std::sync::Mutex<TtyNames>> =
    std::sync::LazyLock::new(Default::default);

/// Major and minor numbers of a device number
fn split_dev(dev: u64) -> (u32, u32) {
    (libc::major(dev), libc::minor(dev))
}

fn parse_tty_drivers(text: &str) -> Vec<TtyDriver> {
    text.lines()
        .filter_map(|line| {
            let mut fields = line.split_whitespace();
            let path = fields.nth(1)?.to_string();
            let major = fields.next()?.parse().ok()?;
            let minors = fields.next()?;
            let (first, last) = minors.split_once('-').unwrap_or((minors, minors));
            Some(TtyDriver {
                path,
                major,
                minors: first.parse().ok()?..=last.parse().ok()?,
            })
        })
        .collect()
}

impl TtyNames {
    /// The device path of a controlling terminal, None without one. A
    /// device no driver path matches is shown as /dev/MAJOR:MINOR.
    fn lookup(&mut self, tty_nr: u64) -> Option<String> {
        if tty_nr == 0 {
            return None;
        }
        if let Some(name) = self.names.get(&tty_nr) {
            return Some(name.clone());
        }
        let (major, minor) = split_dev(tty_nr);
        let fallback = || Some(format!("/dev/{major}:{minor}"));
        let retrying = match self.misses.get(&tty_nr) {
            Some(tried) if tried.elapsed() < TTY_RETRY => return fallback(),
            Some(_) => true,
            None => false,
        };
        // A driver loaded since the last read (a USB serial adapter, say)
        // is only seen by reading the list again
        if retrying || self.drivers.is_none() {
            self.drivers = Some(
                std::fs::read_to_string("/proc/tty/drivers")
                    .map(|text| parse_tty_drivers(&text))
                    .unwrap_or_default(),
            );
        }
        let drivers = self.drivers.as_deref().unwrap_or_default();
        let is_device = |path: &str| {
            use std::os::unix::fs::MetadataExt;
            std::fs::metadata(path).is_ok_and(|m| split_dev(m.rdev()) == (major, minor))
        };
        let found = drivers
            .iter()
            .filter(|d| d.major == major && d.minors.contains(&minor))
            .find_map(|d| {
                // A directory of numbered nodes (/dev/pts/3), numbered
                // nodes (/dev/ttyS1), or a single node (/dev/console).
                // Nodes are numbered from the range start or, like the
                // consoles (/dev/tty1 is minor 1 of 1-63), by minor number.
                let from_start = minor - d.minors.start();
                std::iter::once(from_start)
                    .chain((from_start != minor).then_some(minor))
                    .flat_map(|index| [format!("{}/{index}", d.path), format!("{}{index}", d.path)])
                    .chain([d.path.clone()])
                    .find(|path| is_device(path))
            });
        match found {
            Some(name) => {
                self.misses.remove(&tty_nr);
                self.names.insert(tty_nr, name.clone());
                Some(name)
            }
            // The node may appear later: try again after TTY_RETRY
            None => {
                self.misses.insert(tty_nr, std::time::Instant::now());
                fallback()
            }
        }
    }

    /// Whether a terminal is shown as MAJOR:MINOR for want of a name, so
    /// its processes should look it up again
    fn is_unresolved(&self, tty_nr: u64) -> bool {
        self.misses.contains_key(&tty_nr)
    }
}

/// Which optional reads the sampling phase should perform
struct SamplePlan {
    flags: ScanFlags,
    update_process_names: bool,
    scan_threads: bool,
    /// Thread rows are visible, so a process row's own I/O and context
    /// switches are its main thread's
    threads_shown: bool,
    page_size_kb: i64,
}

/// Command line and executable path of a process, read only when needed
struct NameSample {
    /// Joined command line and the length of its first argument
    cmdline: Option<(String, usize)>,
    /// Executable path with any " (deleted)" suffix removed, and whether it had one
    exe: Option<(String, bool)>,
}

/// Everything read from /proc for one thread of a process
struct ThreadSample {
    tid: i32,
    stat: procfs::process::Stat,
    io_priority: Option<i32>,
    /// The thread's own memory, read only when its process's main thread
    /// has exited; otherwise it shares the process's
    memory: Option<Memory>,
    activity: ActivitySample,
}

/// Everything read from /proc for one process.
///
/// Samples are gathered in parallel and then applied to the process list
/// sequentially, so the reads, which dominate the scan, use every core while
/// the bookkeeping stays single-threaded and simple.
struct ProcessSample {
    stat: procfs::process::Stat,
    uid: Option<u32>,
    names: Option<NameSample>,
    cwd: Option<String>,
    activity: ActivitySample,
    io_priority: Option<i32>,
    memory: Memory,
    threads: Vec<ThreadSample>,
}

/// Read the command line and executable path of a process
fn read_names(proc: &procfs::process::Process) -> NameSample {
    let cmdline = proc
        .cmdline()
        .ok()
        .filter(|c| !c.is_empty())
        .map(|cmdline| {
            // basename_end is the length of the first argument
            let basename_end = cmdline.first().map(String::len).unwrap_or(0);
            (cmdline.join(" "), basename_end)
        });
    // Linux marks deleted executables with a " (deleted)" suffix in /proc/PID/exe
    let exe = proc.exe().ok().map(|exe| {
        let exe_str = exe.to_string_lossy();
        match exe_str.strip_suffix(" (deleted)") {
            Some(clean) => (clean.to_string(), true),
            None => (exe_str.to_string(), false),
        }
    });
    NameSample { cmdline, exe }
}

/// Read everything the scan needs for one process. Returns None when the
/// process vanished before it could be read.
fn sample_process(
    proc: &procfs::process::Process,
    known: &ProcessList,
    plan: &SamplePlan,
) -> Option<ProcessSample> {
    let stat = proc.stat().ok()?;
    let pid = stat.pid;
    let is_new = !known.contains(pid);
    let is_zombie = convert_process_state(stat.state) == ProcessState::Zombie;

    // Names are only re-read when requested; zombies have no command line anyway
    let names = if is_new || (plan.update_process_names && !is_zombie) {
        Some(read_names(proc))
    } else {
        None
    };
    let cwd = if plan.flags.contains(ScanFlags::CWD) {
        proc.cwd().ok().map(|c| c.to_string_lossy().to_string())
    } else {
        None
    };
    let io_priority = plan
        .flags
        .contains(ScanFlags::IO_PRIORITY)
        .then(|| get_io_priority(pid));

    // Kernel threads (children of kthreadd, PID 2) have no userland tasks
    // and no memory. Memory comes from statm, as C htop: the RSS in stat is
    // an approximate per-CPU counter, which statm sums exactly since Linux
    // 6.16. A process whose statm can't be read has gone, as in C htop.
    let is_kernel_thread = stat.ppid == 2 || pid == 2;
    let memory = if is_kernel_thread {
        Memory::default()
    } else {
        Memory::from_statm(&proc.statm().ok()?, plan.page_size_kb)
    };
    // With thread rows shown, a process row's own I/O and context switches
    // are its main thread's, as C htop, so threads are not counted twice
    let activity_dir = if plan.threads_shown && !is_kernel_thread {
        format!("/proc/{pid}/task/{pid}")
    } else {
        format!("/proc/{pid}")
    };
    let activity = ActivitySample::read(&activity_dir, plan);
    let threads = if plan.scan_threads && !is_kernel_thread {
        proc.tasks()
            .map(|tasks| {
                tasks
                    .filter_map(Result::ok)
                    .filter(|task| task.tid != pid)
                    .filter_map(|task| {
                        Some(ThreadSample {
                            tid: task.tid,
                            stat: task.stat().ok()?,
                            activity: ActivitySample::read(
                                &format!("/proc/{pid}/task/{}", task.tid),
                                plan,
                            ),
                            io_priority: plan
                                .flags
                                .contains(ScanFlags::IO_PRIORITY)
                                .then(|| get_io_priority(task.tid)),
                            // A zombie main thread reports no memory
                            memory: is_zombie
                                .then(|| task.read("statm").ok())
                                .flatten()
                                .map(|statm| Memory::from_statm(&statm, plan.page_size_kb)),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default()
    } else {
        Vec::new()
    };

    Some(ProcessSample {
        stat,
        // fstat() on the already-open directory, far cheaper than /proc/PID/status
        uid: proc.uid().ok(),
        names,
        cwd,
        activity,
        io_priority,
        memory,
        threads,
    })
}

pub fn scan_processes(machine: &mut Machine) {
    // Timing instrumentation (enabled via HTOP_DEBUG_TIMING=1 env var)
    let debug_timing = std::env::var("HTOP_DEBUG_TIMING")
        .map(|v| v == "1")
        .unwrap_or(false);
    let scan_start = if debug_timing {
        Some(std::time::Instant::now())
    } else {
        None
    };

    // Get scan flags for conditional expensive reads
    let flags = machine.scan_flags;

    // Check which expensive flags are requested - these will be handled by background scanner
    let bg_flags = flags & BG_SCAN_FLAGS;
    let has_bg_work = !bg_flags.is_empty() || machine.check_deleted_libs;

    // Merge any completed background scan results into processes
    // This applies data from the previous frame's background scan
    if let Some(ref mut scanner) = machine.bg_scanner
        && let Some(bg_results) = scanner.try_take_results()
    {
        if debug_timing {
            eprintln!("[SCAN] Merging {} background results", bg_results.len());
        }
        for (pid, data) in bg_results.iter() {
            if let Some(process) = machine.processes.get_mut(*pid) {
                merge_expensive_data(process, data);
            }
        }
    }

    // Reset auto-width fields at start of scan (matches C htop Row_resetFieldWidths)
    // This allows widths to shrink back when there are no longer processes with wide values
    machine.field_widths.reset_auto_widths();

    // Task counts accumulated during the scan
    // Note: running_tasks is set from /proc/stat procs_running in scan_cpu()
    let mut total_tasks: u32 = 0;
    let mut userland_threads: u32 = 0;
    let mut kernel_threads: u32 = 0;

    // Get system values needed for calculations
    let ticks_per_second = procfs::ticks_per_second() as f64;
    let time_delta = machine.time_delta_ms() as f64 / 1000.0;
    let scan_time = ScanTime {
        now_ms: machine.monotonic_ms,
        prev_ms: machine.prev_monotonic_ms,
    };
    let total_mem_kb = machine.total_mem as f64;
    let boot_time = machine.boot_time;
    let page_size = (procfs::page_size() / 1024) as i64;
    // Track max values for dynamic column widths
    let mut max_pid: i32 = 0;
    let mut max_uid: u32 = 0;
    let mut max_percent_cpu: f32 = 0.0;

    let monotonic_ms = machine.monotonic_ms;
    let active_cpus = machine.active_cpus;
    let hide_userland_threads = machine.hide_userland_threads;

    // Phase 1: read /proc for every process in parallel. Threads are always
    // scanned at least once so they exist in the list when the user shows
    // them; after that, hidden threads are skipped.
    let plan = SamplePlan {
        flags,
        update_process_names: machine.update_process_names,
        scan_threads: !hide_userland_threads || !machine.threads_discovered,
        threads_shown: !hide_userland_threads,
        page_size_kb: page_size,
    };
    let samples: Vec<ProcessSample> = match procfs::process::all_processes() {
        Ok(all_procs) => {
            let known: &ProcessList = &machine.processes;
            // par_bridge pulls processes from the iterator as workers free up,
            // so only a few /proc directory descriptors are open at a time
            all_procs
                .par_bridge()
                .filter_map(Result::ok)
                .filter_map(|proc| sample_process(&proc, known, &plan))
                .collect()
        }
        Err(_) => return,
    };
    let sample_phase_done = scan_start.map(|_| std::time::Instant::now());

    let mut tty_names = TTY_NAMES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    // Phase 2: apply the samples to the process list, sequentially.
    // Borrow the process list and the username cache separately so each
    // process can be updated in place while its owner is resolved.
    let Machine {
        processes,
        users_table,
        ..
    } = &mut *machine;

    for sample in samples {
        let stat = sample.stat;
        let pid = stat.pid;

        // Update the existing entry in place, or start a fresh one
        let (process, is_new) = processes.get_or_insert(pid, monotonic_ms);
        let prev_time = process.time;

        // Basic info from stat
        process.pid = pid;
        process.ppid = stat.ppid;
        process.pgrp = stat.pgrp;
        process.session = stat.session;
        // tty_nr is a 32-bit device number; do not sign-extend it
        let tty_nr = stat.tty_nr as u32 as u64;
        if is_new || process.tty_nr != tty_nr || tty_names.is_unresolved(tty_nr) {
            process.tty_name = tty_names.lookup(tty_nr);
        }
        process.tty_nr = tty_nr;
        process.tpgid = stat.tpgid;
        process.priority = stat.priority;
        process.nice = stat.nice;
        process.nlwp = stat.num_threads;
        process.processor = stat.processor.unwrap_or(-1);
        process.minflt = stat.minflt;
        process.majflt = stat.majflt;

        // Process state
        process.state = convert_process_state(stat.state);

        // CPU time (convert from ticks to centiseconds)
        let utime = stat.utime;
        let stime = stat.stime;
        let total_ticks = utime + stime;
        process.time = ((total_ticks as f64 / ticks_per_second) * 100.0) as u64;

        // Store individual time fields (convert from ticks to centiseconds)
        process.utime = ((utime as f64 / ticks_per_second) * 100.0) as u64;
        process.stime = ((stime as f64 / ticks_per_second) * 100.0) as u64;
        process.cutime = ((stat.cutime as f64 / ticks_per_second) * 100.0) as u64;
        process.cstime = ((stat.cstime as f64 / ticks_per_second) * 100.0) as u64;

        // Children's page fault counters
        process.cminflt = stat.cminflt;
        process.cmajflt = stat.cmajflt;

        // Calculate CPU percentage
        if !is_new && time_delta > 0.0 && process.time > prev_time {
            let time_diff = (process.time - prev_time) as f64;
            // time_diff is in centiseconds, time_delta is in seconds
            process.percent_cpu = ((time_diff / 100.0) / time_delta * 100.0) as f32;
            process.percent_cpu = process.percent_cpu.min(100.0 * active_cpus as f32);
        }

        // Start time
        forget_readings_if_restarted(
            process,
            boot_time + (stat.starttime as i64 / ticks_per_second as i64),
        );

        sample.memory.apply(process, total_mem_kb);

        // Names were read when the process is new or update_process_names is on
        if let Some(names) = sample.names {
            // Command name from stat (moved, not cloned)
            process.comm = Some(stat.comm);
            if let Some((joined, basename_end)) = names.cmdline {
                process.update_cmdline(joined, basename_end);
            }
            if let Some((clean_path, deleted)) = names.exe {
                // Compute exe_basename_offset (position of basename in exe path)
                process.exe_basename_offset = clean_path.rfind('/').map(|p| p + 1).unwrap_or(0);
                process.exe = Some(clean_path);
                process.exe_deleted = deleted;
            }
        }

        // cwd is only read when the CWD column is displayed
        if let Some(cwd) = sample.cwd {
            process.cwd = Some(cwd);
        }

        if let Some(uid) = sample.uid {
            process.uid = uid;
            process.update_user(users_table);
        }

        // Check for kernel thread (ppid == 2 is kthreadd)
        process.is_kernel_thread = process.ppid == 2 || pid == 2;

        // For main processes (enumerated from /proc/), TGID always equals PID
        // Threads are only found in /proc/PID/task/, not at the top /proc/ level
        process.tgid = pid;
        process.is_userland_thread = false;

        // IO statistics are only read when IO columns are displayed
        sample.activity.apply(process, scan_time);

        // NOTE: deleted libraries, OOM score, cgroup, smaps and autogroup data are
        // handled by the background scanner because they are expensive to read

        // IO priority is only read when the IO_PRIORITY column is displayed
        if let Some(io_priority) = sample.io_priority {
            process.io_priority = io_priority;
        }

        // Track max values for dynamic column widths
        if pid > max_pid {
            max_pid = pid;
        }
        if process.uid > max_uid {
            max_uid = process.uid;
        }
        if process.percent_cpu > max_percent_cpu {
            max_percent_cpu = process.percent_cpu;
        }

        process.updated = true;

        // Count task statistics
        // Note: running_tasks comes from /proc/stat procs_running (set in scan_cpu)
        total_tasks += 1;
        if process.is_kernel_thread {
            kernel_threads += 1;
        }

        // Store main process info for thread inheritance
        let main_uid = process.uid;
        let main_user = process.user.clone();
        let main_cmdline = process.cmdline.clone();
        let main_cmdline_basename_start = process.cmdline_basename_start;
        let main_cmdline_basename_end = process.cmdline_basename_end;
        let main_exe = process.exe.clone();
        let main_exe_basename_offset = process.exe_basename_offset;
        let main_exe_deleted = process.exe_deleted;
        let main_cwd = process.cwd.clone();
        let main_tty_nr = process.tty_nr;
        let main_tty_name = process.tty_name.clone();
        let main_cgroup = process.cgroup.clone();
        let main_cgroup_short = process.cgroup_short.clone();
        let main_container_short = process.container_short.clone();
        let main_m_lib = process.m_lib;
        let main_memory = sample.memory;
        let main_uses_deleted_lib = process.uses_deleted_lib;

        for thread_sample in sample.threads {
            let tid = thread_sample.tid;
            let task_stat = thread_sample.stat;

            // Update the existing thread entry in place, or start a fresh one
            let (thread, thread_is_new) = processes.get_or_insert(tid, monotonic_ms);
            let thread_prev_time = thread.time;

            // Basic info from task stat
            thread.pid = tid;
            thread.ppid = pid; // Thread's parent is the main process
            thread.tgid = pid; // Thread group ID is the main process PID
            thread.pgrp = task_stat.pgrp;
            thread.session = task_stat.session;
            thread.tty_nr = main_tty_nr;
            inherit(&mut thread.tty_name, &main_tty_name);
            thread.tpgid = task_stat.tpgid;
            thread.priority = task_stat.priority;
            thread.nice = task_stat.nice;
            thread.nlwp = 1; // Threads show as 1
            thread.processor = task_stat.processor.unwrap_or(-1);
            thread.minflt = task_stat.minflt;
            thread.majflt = task_stat.majflt;

            // Process state
            thread.state = convert_process_state(task_stat.state);

            // CPU time
            let thread_utime = task_stat.utime;
            let thread_stime = task_stat.stime;
            let thread_total_ticks = thread_utime + thread_stime;
            thread.time = ((thread_total_ticks as f64 / ticks_per_second) * 100.0) as u64;
            thread.utime = ((thread_utime as f64 / ticks_per_second) * 100.0) as u64;
            thread.stime = ((thread_stime as f64 / ticks_per_second) * 100.0) as u64;

            // Calculate CPU percentage
            if !thread_is_new && time_delta > 0.0 && thread.time > thread_prev_time {
                let time_diff = (thread.time - thread_prev_time) as f64;
                thread.percent_cpu = ((time_diff / 100.0) / time_delta * 100.0) as f32;
                thread.percent_cpu = thread.percent_cpu.min(100.0 * active_cpus as f32);
            }

            // Start time
            forget_readings_if_restarted(
                thread,
                boot_time + (task_stat.starttime as i64 / ticks_per_second as i64),
            );

            // Threads share their process's address space and memory
            thread_sample
                .memory
                .unwrap_or(main_memory)
                .apply(thread, total_mem_kb);

            // Inherit shared data from main process; the thread keeps its own comm
            thread.uid = main_uid;
            inherit(&mut thread.user, &main_user);
            thread.comm = Some(task_stat.comm);
            inherit(&mut thread.cmdline, &main_cmdline);
            thread.cmdline_basename_start = main_cmdline_basename_start;
            thread.cmdline_basename_end = main_cmdline_basename_end;
            inherit(&mut thread.exe, &main_exe);
            thread.exe_basename_offset = main_exe_basename_offset;
            thread.exe_deleted = main_exe_deleted;
            inherit(&mut thread.cwd, &main_cwd);
            inherit(&mut thread.cgroup, &main_cgroup);
            inherit(&mut thread.cgroup_short, &main_cgroup_short);
            inherit(&mut thread.container_short, &main_container_short);
            thread.m_lib = main_m_lib;
            thread.uses_deleted_lib = main_uses_deleted_lib;

            // Mark as userland thread
            thread.is_userland_thread = true;
            thread.is_kernel_thread = false;

            // IO priority is only read when the IO_PRIORITY column is displayed
            if let Some(io_priority) = thread_sample.io_priority {
                thread.io_priority = io_priority;
            }
            thread_sample.activity.apply(thread, scan_time);

            // Track max values
            if tid > max_pid {
                max_pid = tid;
            }
            if thread.percent_cpu > max_percent_cpu {
                max_percent_cpu = thread.percent_cpu;
            }

            thread.updated = true;

            // Count userland thread statistics
            // Note: running_tasks comes from /proc/stat procs_running (set in scan_cpu)
            total_tasks += 1;
            userland_threads += 1;
        }
    }

    machine.total_tasks = total_tasks;
    machine.userland_threads = userland_threads;
    machine.kernel_threads = kernel_threads;

    // When hide_userland_threads is enabled, we skip scanning threads but they still
    // exist in the process list from previous scans. We need to mark them as updated
    // so they don't get pruned by cleanup(). This matches C htop's behavior where
    // pre-existing hidden threads are marked as updated but expensive reads are skipped.
    if machine.hide_userland_threads {
        for process in &mut machine.processes.processes {
            if process.is_userland_thread {
                process.updated = true;
            }
        }
    }

    // Mark that we've done at least one thread scan
    machine.threads_discovered = true;

    // Update dynamic field widths based on scan results
    machine.max_pid = max_pid;
    machine.max_user_id = max_uid;
    machine.field_widths.set_pid_width(max_pid);
    machine.field_widths.set_uid_width(max_uid);
    machine
        .field_widths
        .update_percent_cpu_width(max_percent_cpu);

    // Start background scan for expensive data if there's work to do
    // This collects PIDs of all main processes (not threads) for parallel processing
    if has_bg_work {
        // Collect PIDs for background scan (only main processes, not threads)
        let pids: Vec<i32> = machine
            .processes
            .processes
            .iter()
            .filter(|p| !p.is_userland_thread && p.updated)
            .map(|p| p.pid)
            .collect();

        // Initialize background scanner if needed
        if machine.bg_scanner.is_none() {
            machine.bg_scanner = Some(LinuxBackgroundScanner::new());
        }

        // Start background scan
        if let Some(ref mut scanner) = machine.bg_scanner {
            start_linux_bg_scan(
                scanner,
                LinuxScanParams {
                    pids,
                    flags: bg_flags,
                    check_deleted_libs: machine.check_deleted_libs,
                },
            );
        }
    }

    // Output timing if debug enabled
    if let Some(start) = scan_start {
        let elapsed = start.elapsed();
        let sample_ms = sample_phase_done
            .map(|t| (t - start).as_secs_f64() * 1000.0)
            .unwrap_or(0.0);
        eprintln!(
            "[SCAN] {:>8.2}ms (read {:.2}ms in parallel, {} processes, flags={:?})",
            elapsed.as_secs_f64() * 1000.0,
            sample_ms,
            machine.processes.len(),
            flags
        );
    }
}

/// Copy an inherited string from the main process to a thread only when it changed,
/// so unchanged threads keep their existing allocation
fn inherit(dst: &mut Option<String>, src: &Option<String>) {
    if dst != src {
        dst.clone_from(src);
    }
}

/// Scan CPU frequency from sysfs (preferred method)
/// Returns the number of CPUs with frequency info found, or -1 on error/timeout
fn scan_cpu_frequency_from_sysfs(machine: &mut Machine) -> i32 {
    use std::time::Instant;

    // Timeout mechanism: if reading CPU 0 takes too long (>500us), bail out
    // and use fallback. This matches C htop behavior for slow AMD/Intel CPUs.
    static TIMEOUT_COUNTER: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

    let timeout = TIMEOUT_COUNTER.load(std::sync::atomic::Ordering::Relaxed);
    if timeout > 0 {
        TIMEOUT_COUNTER.store(timeout - 1, std::sync::atomic::Ordering::Relaxed);
        return -1;
    }

    let mut num_cpus_with_frequency = 0;
    let mut total_frequency: f64 = 0.0;

    for i in 0..machine.existing_cpus as usize {
        if i >= machine.cpus.len() || !machine.cpus[i].online {
            continue;
        }

        let path = format!("/sys/devices/system/cpu/cpu{i}/cpufreq/scaling_cur_freq");

        let start = if i == 0 { Some(Instant::now()) } else { None };

        match std::fs::read_to_string(&path) {
            Ok(content) => {
                if let Ok(freq_khz) = content.trim().parse::<u64>() {
                    // Convert kHz to MHz
                    let freq_mhz = freq_khz as f64 / 1000.0;
                    machine.cpus[i].frequency = freq_mhz;
                    num_cpus_with_frequency += 1;
                    total_frequency += freq_mhz;
                }
            }
            Err(_) => {
                // File doesn't exist or can't be read
                return -1;
            }
        }

        // Check timing on first CPU
        if let Some(start_time) = start {
            let elapsed_us = start_time.elapsed().as_micros();
            if elapsed_us > 500 {
                // Too slow, set timeout for next 30 scans
                TIMEOUT_COUNTER.store(30, std::sync::atomic::Ordering::Relaxed);
                return -1;
            }
        }
    }

    // Set average frequency
    if num_cpus_with_frequency > 0 {
        machine.avg_cpu.frequency = total_frequency / num_cpus_with_frequency as f64;
    }

    num_cpus_with_frequency
}

/// Scan CPU frequency from /proc/cpuinfo (fallback method)
fn scan_cpu_frequency_from_cpuinfo(machine: &mut Machine) {
    let content = match std::fs::read_to_string("/proc/cpuinfo") {
        Ok(c) => c,
        Err(_) => return,
    };

    let mut num_cpus_with_frequency = 0;
    let mut total_frequency: f64 = 0.0;
    let mut current_cpu: Option<usize> = None;

    for line in content.lines() {
        let line = line.trim();

        if line.is_empty() {
            current_cpu = None;
            continue;
        }

        // Parse processor number
        if line.starts_with("processor") {
            if let Some(value) = line.split(':').nth(1)
                && let Ok(cpu_id) = value.trim().parse::<usize>()
            {
                current_cpu = Some(cpu_id);
            }
            continue;
        }

        // Parse cpu MHz (various formats for different architectures)
        let frequency: Option<f64> = if line.starts_with("cpu MHz") {
            // Standard x86: "cpu MHz : 3400.000"
            line.split(':').nth(1).and_then(|v| v.trim().parse().ok())
        } else if line.starts_with("CPU MHz") {
            // LoongArch: "CPU MHz : 2500.000"
            line.split(':').nth(1).and_then(|v| v.trim().parse().ok())
        } else if line.starts_with("cpu MHz dynamic") {
            // s390: "cpu MHz dynamic : 5200"
            line.split(':').nth(1).and_then(|v| v.trim().parse().ok())
        } else if line.starts_with("clock") && line.contains("MHz") {
            // PowerPC: "clock : 3000.000MHz"
            line.split(':').nth(1).and_then(|v| {
                let v = v.trim();
                v.strip_suffix("MHz").unwrap_or(v).parse().ok()
            })
        } else {
            None
        };

        if let (Some(freq), Some(cpu_id)) = (frequency, current_cpu)
            && cpu_id < machine.cpus.len()
        {
            // Only set if not already set by sysfs (sysfs takes precedence)
            if machine.cpus[cpu_id].frequency <= 0.0 {
                machine.cpus[cpu_id].frequency = freq;
            }
            num_cpus_with_frequency += 1;
            total_frequency += freq;
        }
    }

    // Set average frequency if not already set
    if num_cpus_with_frequency > 0 && machine.avg_cpu.frequency <= 0.0 {
        machine.avg_cpu.frequency = total_frequency / num_cpus_with_frequency as f64;
    }
}

/// Scan CPU frequency (main entry point)
/// This matches C htop's LinuxMachine_scanCPUFrequency behavior:
/// 1. Reset all frequencies to NaN (we use 0.0)
/// 2. Try sysfs first (faster, more accurate)
/// 3. Fall back to /proc/cpuinfo if sysfs fails
pub fn scan_cpu_frequency(machine: &mut Machine) {
    // Reset all frequencies
    for cpu in &mut machine.cpus {
        cpu.frequency = 0.0;
    }
    machine.avg_cpu.frequency = 0.0;

    // Try sysfs first
    if scan_cpu_frequency_from_sysfs(machine) >= 0 {
        return;
    }

    // Fall back to /proc/cpuinfo
    scan_cpu_frequency_from_cpuinfo(machine);
}

/// Minimum time between disk IO cache updates (in milliseconds)
const DISK_IO_CACHE_DELAY_MS: u64 = 500;

/// Scan disk IO statistics using procfs crate
/// This matches C htop's Platform_getDiskIO behavior
pub fn scan_disk_io(machine: &mut Machine) {
    // Rate limiting: only update every DISK_IO_CACHE_DELAY_MS
    let now_ms = machine.realtime_ms;
    if machine.disk_io_last_update > 0
        && now_ms < machine.disk_io_last_update + DISK_IO_CACHE_DELAY_MS
    {
        return;
    }

    let stats = match procfs::diskstats() {
        Ok(s) => s,
        Err(_) => return,
    };

    let mut last_top_disk = String::new();
    let mut read_sum: u64 = 0;
    let mut write_sum: u64 = 0;
    let mut time_spend_sum: u64 = 0;
    let mut num_disks: u64 = 0;

    for stat in stats {
        let diskname = &stat.name;

        // Skip dm-*, loop*, md*, zram* devices (like C htop)
        if diskname.starts_with("dm-")
            || diskname.starts_with("loop")
            || diskname.starts_with("md")
            || diskname.starts_with("zram")
        {
            continue;
        }

        // Only count root disks - don't count IO from sda and sda1 twice
        // This assumes disks are listed directly before any of their partitions
        if !last_top_disk.is_empty() && diskname.starts_with(&last_top_disk) {
            continue;
        }

        // Update last top disk
        last_top_disk = diskname.clone();

        read_sum += stat.sectors_read;
        write_sum += stat.sectors_written;
        time_spend_sum += stat.time_in_progress;
        num_disks += 1;
    }

    // Multiply sectors by 512 to get bytes (standard sector size)
    let total_bytes_read = read_sum * 512;
    let total_bytes_written = write_sum * 512;

    // Calculate rates if we have previous data
    if machine.disk_io_last_update > 0 {
        let elapsed_ms = now_ms.saturating_sub(machine.disk_io_last_update);
        if elapsed_ms > 0 {
            // Calculate read/write rates in bytes per second
            let read_delta = total_bytes_read.saturating_sub(machine.disk_io_read_bytes);
            let write_delta = total_bytes_written.saturating_sub(machine.disk_io_write_bytes);
            let time_delta = time_spend_sum.saturating_sub(machine.disk_io_ms_time_spend);

            // Rate = bytes_delta * 1000 / elapsed_ms (to get bytes/second)
            machine.disk_io_read_rate = (read_delta as f64) * 1000.0 / (elapsed_ms as f64);
            machine.disk_io_write_rate = (write_delta as f64) * 1000.0 / (elapsed_ms as f64);

            // Utilization = 100 * ms_io_delta / elapsed_ms
            // But we normalize by number of disks since utilization can exceed 100%
            // when multiple disks are busy
            machine.disk_io_utilization = (time_delta as f64) * 100.0 / (elapsed_ms as f64);
        }
    }

    // Store current values for next iteration
    machine.disk_io_read_bytes = total_bytes_read;
    machine.disk_io_write_bytes = total_bytes_written;
    machine.disk_io_ms_time_spend = time_spend_sum;
    machine.disk_io_num_disks = num_disks;
    machine.disk_io_last_update = now_ms;
}

/// Minimum time between network IO cache updates (in milliseconds)
const NETWORK_IO_CACHE_DELAY_MS: u64 = 500;

/// Scan network IO statistics using procfs crate
/// This matches C htop's Platform_getNetworkIO behavior
pub fn scan_network_io(machine: &mut Machine) {
    // Rate limiting: only update every NETWORK_IO_CACHE_DELAY_MS
    let now_ms = machine.realtime_ms;
    if machine.net_io_last_update > 0
        && now_ms < machine.net_io_last_update + NETWORK_IO_CACHE_DELAY_MS
    {
        return;
    }

    let dev_stats = match procfs::net::dev_status() {
        Ok(stats) => stats,
        Err(_) => return,
    };

    let mut bytes_received: u64 = 0;
    let mut packets_received: u64 = 0;
    let mut bytes_transmitted: u64 = 0;
    let mut packets_transmitted: u64 = 0;

    for (interface, status) in dev_stats {
        // Skip loopback interface (like C htop)
        if interface == "lo" {
            continue;
        }

        bytes_received += status.recv_bytes;
        packets_received += status.recv_packets;
        bytes_transmitted += status.sent_bytes;
        packets_transmitted += status.sent_packets;
    }

    // Calculate rates if we have previous data
    if machine.net_io_last_update > 0 {
        let elapsed_ms = now_ms.saturating_sub(machine.net_io_last_update);
        if elapsed_ms > 0 {
            // Calculate byte rates in bytes per second
            let rx_bytes_delta = bytes_received.saturating_sub(machine.net_io_bytes_received);
            let tx_bytes_delta = bytes_transmitted.saturating_sub(machine.net_io_bytes_transmitted);

            // Calculate packet rates in packets per second
            let rx_packets_delta = packets_received.saturating_sub(machine.net_io_packets_received);
            let tx_packets_delta =
                packets_transmitted.saturating_sub(machine.net_io_packets_transmitted);

            // Rate = delta * 1000 / elapsed_ms (to get per-second rate)
            machine.net_io_receive_rate = (rx_bytes_delta as f64) * 1000.0 / (elapsed_ms as f64);
            machine.net_io_transmit_rate = (tx_bytes_delta as f64) * 1000.0 / (elapsed_ms as f64);
            machine.net_io_receive_packets =
                ((rx_packets_delta as f64) * 1000.0 / (elapsed_ms as f64)) as u64;
            machine.net_io_transmit_packets =
                ((tx_packets_delta as f64) * 1000.0 / (elapsed_ms as f64)) as u64;
        }
    }

    // Store current values for next iteration
    machine.net_io_bytes_received = bytes_received;
    machine.net_io_bytes_transmitted = bytes_transmitted;
    machine.net_io_packets_received = packets_received;
    machine.net_io_packets_transmitted = packets_transmitted;
    machine.net_io_last_update = now_ms;
}

/// Scan file descriptor statistics using procfs crate
/// This matches C htop's Platform_getFileDescriptors behavior
pub fn scan_file_descriptors(machine: &mut Machine) {
    match procfs::sys::fs::file_nr() {
        Ok(state) => {
            machine.fd_used = Some(state.allocated);
            machine.fd_max = Some(state.max);
        }
        Err(_) => {
            machine.fd_used = None;
            machine.fd_max = Some(65536); // Default fallback
        }
    }
}

/// What /proc/PID/maps says about a process's libraries.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct MapsInfo {
    /// Library size in KB (the LIB / M_LRS column): the total size of the
    /// file-backed mappings of every file that is mapped executable, counting
    /// each file (inode) once, as C htop's LinuxProcessTable_readMaps.
    pub lib_size_kb: i64,
    /// An executable mapping of a deleted file, i.e. the process still runs an
    /// old copy of an upgraded library (with C htop's memfd and /dev/zero
    /// exceptions)
    pub uses_deleted_lib: bool,
}

/// Read /proc/PID/maps through the open process handle.
pub fn read_maps_info(proc: &procfs::process::Process, want_lib_size: bool) -> Option<MapsInfo> {
    let file = proc.open_relative("maps").ok()?;
    Some(parse_maps(std::io::BufReader::new(file), want_lib_size))
}

/// Parse a maps file line by line from raw bytes. A line that is not UTF-8
/// or not well formed is skipped rather than losing the whole file (procfs's
/// own parser fails the file there, and panics on short /SYSV paths). Without
/// `want_lib_size`, parsing stops at the first deleted library.
pub fn parse_maps(mut reader: impl std::io::BufRead, want_lib_size: bool) -> MapsInfo {
    use std::collections::HashMap;

    let mut info = MapsInfo::default();
    // inode -> (total mapped size, mapped executable anywhere)
    let mut libs: HashMap<u64, (u64, bool)> = HashMap::new();
    let mut line = Vec::new();
    loop {
        line.clear();
        match reader.read_until(b'\n', &mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        // address perms offset dev inode [pathname, which may contain spaces]
        let mut fields = line.splitn(6, |&b| b == b' ');
        let (Some(address), Some(perms), Some(_offset), Some(dev), Some(inode)) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            continue;
        };
        let path = fields.next().unwrap_or_default().trim_ascii();
        if !path.starts_with(b"/") {
            continue;
        }
        let executable = perms.get(2) == Some(&b'x');

        if executable
            && path.ends_with(b" (deleted)")
            && !path.starts_with(b"/memfd:")
            && path != b"/dev/zero (deleted)"
        {
            info.uses_deleted_lib = true;
            if !want_lib_size {
                break;
            }
        }

        if want_lib_size {
            let number = |bytes: &[u8], radix| {
                std::str::from_utf8(bytes)
                    .ok()
                    .and_then(|s| u64::from_str_radix(s, radix).ok())
            };
            let mut bounds = address.splitn(2, |&b| b == b'-');
            let (Some(start), Some(end)) = (
                bounds.next().and_then(|b| number(b, 16)),
                bounds.next().and_then(|b| number(b, 16)),
            ) else {
                continue;
            };
            let Some(inode) = number(inode, 10).filter(|&i| i != 0) else {
                continue;
            };
            if dev == b"00:00" {
                continue;
            }
            let entry = libs.entry(inode).or_insert((0, false));
            entry.0 += end.saturating_sub(start);
            entry.1 |= executable;
        }
    }

    let total: u64 = libs
        .values()
        .filter(|(_, exec)| *exec)
        .map(|(size, _)| size)
        .sum();
    info.lib_size_kb = i64::try_from(total / 1024).unwrap_or(i64::MAX);
    info
}

/// Filter and compress cgroup path for display
/// This matches C htop's CGroup_filterName behavior
pub fn filter_cgroup_name(cgroup: &str) -> String {
    // Remove common prefixes and compress the path
    // Remove leading /, then the common patterns to compress
    // (from C htop CGroupUtils.c): "system.slice/" and "user.slice/" prefixes
    let s = cgroup.strip_prefix('/').unwrap_or(cgroup);
    let s = s.strip_prefix("system.slice/").unwrap_or(s);
    let s = s.strip_prefix("user.slice/").unwrap_or(s);
    let mut result = s.to_string();

    // Truncate .service suffix
    if let Some(pos) = result.find(".service") {
        result.truncate(pos);
    }

    // Truncate .scope suffix
    if let Some(pos) = result.find(".scope") {
        result.truncate(pos);
    }

    result
}

/// Detect container name from cgroup path
/// This matches C htop's CGroup_filterContainer behavior
pub fn filter_container(cgroup: &str) -> Option<String> {
    // Docker container detection
    // Pattern: /docker/<container_id> or /system.slice/docker-<id>.scope
    if cgroup.contains("/docker/")
        && let Some(id_start) = cgroup.rfind("/docker/")
    {
        let id = &cgroup[id_start + 8..];
        // Truncate to first 12 chars like docker does
        let short_id = if id.len() > 12 { &id[..12] } else { id };
        return Some(format!("docker:{short_id}"));
    }

    // Docker with systemd cgroup driver
    // Pattern: docker-<id>.scope
    if cgroup.contains("docker-")
        && let Some(start) = cgroup.find("docker-")
    {
        let rest = &cgroup[start + 7..];
        if let Some(end) = rest.find('.') {
            let id = &rest[..end];
            let short_id = if id.len() > 12 { &id[..12] } else { id };
            return Some(format!("docker:{short_id}"));
        }
    }

    // Podman container detection
    if cgroup.contains("/libpod-")
        && let Some(start) = cgroup.find("/libpod-")
    {
        let id = &cgroup[start + 8..];
        let short_id = if id.len() > 12 { &id[..12] } else { id };
        return Some(format!("podman:{short_id}"));
    }

    // LXC container detection
    // Pattern: /lxc/<name> or /lxc.payload.<name>
    if cgroup.contains("/lxc/")
        && let Some(start) = cgroup.rfind("/lxc/")
    {
        let name = &cgroup[start + 5..];
        let name = name.split('/').next().unwrap_or(name);
        return Some(format!("lxc:{name}"));
    }

    if cgroup.contains("/lxc.payload.")
        && let Some(start) = cgroup.find("/lxc.payload.")
    {
        let name = &cgroup[start + 13..];
        let name = name.split('/').next().unwrap_or(name);
        return Some(format!("lxc:{name}"));
    }

    // systemd-nspawn container detection
    // Pattern: /machine.slice/machine-<name>.scope
    if cgroup.contains("/machine.slice/machine-")
        && let Some(start) = cgroup.find("/machine.slice/machine-")
    {
        let name = &cgroup[start + 23..];
        if let Some(end) = name.find('.') {
            return Some(format!("nspawn:{}", &name[..end]));
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tty_drivers_parse_single_minors_and_ranges() {
        let drivers = parse_tty_drivers(
            "/dev/tty             /dev/tty        5       0 system:/dev/tty\n\
             pty_slave            /dev/pts      136 0-1048575 pty:slave\n",
        );
        assert_eq!(drivers.len(), 2);
        assert_eq!(
            (drivers[0].path.as_str(), drivers[0].major),
            ("/dev/tty", 5)
        );
        assert_eq!(drivers[0].minors, 0..=0);
        assert_eq!(drivers[1].minors, 0..=1_048_575);
    }

    #[test]
    fn device_numbers_split_into_major_and_minor() {
        // /proc/PID/stat tty_nr for /dev/pts/3 and /dev/pts/300
        assert_eq!(split_dev((136 << 8) | 3), (136, 3));
        assert_eq!(
            split_dev((136 << 8) | (300 & 0xff) | ((300 & !0xff) << 12)),
            (136, 300)
        );
        assert_eq!(TtyNames::default().lookup(0), None);
    }

    /// Scans one second apart: the first at 1000 ms
    fn scan(n: u64) -> ScanTime {
        ScanTime {
            now_ms: 1000 * n,
            prev_ms: 1000 * (n - 1),
        }
    }

    #[test]
    fn hidden_or_unreadable_activity_is_forgotten_not_kept_stale() {
        let io = procfs::process::Io {
            rchar: 1,
            wchar: 2,
            syscr: 3,
            syscw: 4,
            read_bytes: 5,
            write_bytes: 6,
            cancelled_write_bytes: 7,
        };
        let mut p = Process::new(1);
        let shown = |io| ActivitySample {
            io: Some(Some(io)),
            ctxt: Some(Some(40)),
        };
        shown(io).apply(&mut p, scan(1));
        ActivitySample {
            io: Some(Some(io)),
            ctxt: Some(Some(70)),
        }
        .apply(&mut p, scan(2));
        assert_eq!(p.ctxt_switches, 30);

        // Columns hidden: shown again later as unknown, not as old values
        ActivitySample::default().apply(&mut p, scan(3));
        assert_eq!((p.io_rchar, p.ctxt_switches), (u64::MAX, 0));
        assert!(p.io_rate_read_bps.is_nan());

        // A status file that could not be read resets CTXT
        ActivitySample {
            io: None,
            ctxt: Some(Some(90)),
        }
        .apply(&mut p, scan(4));
        ActivitySample {
            io: None,
            ctxt: Some(None),
        }
        .apply(&mut p, scan(5));
        assert_eq!((p.ctxt_switches, p.ctxt_scan_ms), (0, 0));
    }

    #[test]
    fn a_reused_id_is_not_compared_with_the_old_process() {
        let mut p = Process::new(1);
        forget_readings_if_restarted(&mut p, 100);
        apply_ctxt(&mut p, 50, scan(1));
        // Same PID, new process started at 105, already at 900 switches
        forget_readings_if_restarted(&mut p, 105);
        apply_ctxt(&mut p, 900, scan(2));
        assert_eq!(p.ctxt_switches, 0);
    }

    #[test]
    fn ctxt_counts_switches_between_consecutive_scans() {
        assert_eq!(
            parse_context_switches(
                "Name:\tx\nvoluntary_ctxt_switches:\t7\nnonvoluntary_ctxt_switches:\t3\n"
            ),
            Some(10)
        );
        let mut p = Process::new(1);
        apply_ctxt(&mut p, 100, scan(1));
        assert_eq!(p.ctxt_switches, 0, "no previous reading");
        apply_ctxt(&mut p, 130, scan(2));
        assert_eq!(p.ctxt_switches, 30);
        // Hidden for scans 3 to 9: no burst when shown again
        apply_ctxt(&mut p, 900, scan(10));
        assert_eq!(p.ctxt_switches, 0);
    }

    #[test]
    fn io_fills_every_counter_and_rates_need_the_previous_scan() {
        let io = |read_bytes| procfs::process::Io {
            rchar: 1,
            wchar: 2,
            syscr: 3,
            syscw: 4,
            read_bytes,
            write_bytes: 0,
            cancelled_write_bytes: 5,
        };
        let mut p = Process::new(1);
        apply_io(&mut p, Some(io(1000)), scan(1));
        assert!(p.io_rate_read_bps.is_nan());
        assert_eq!(
            (p.io_rchar, p.io_syscw, p.io_cancelled_write_bytes),
            (1, 4, 5)
        );
        apply_io(&mut p, Some(io(3000)), scan(2));
        assert_eq!(p.io_rate_read_bps, 2000.0);

        // I/O columns hidden for a while: no rate over the whole gap
        apply_io(&mut p, Some(io(90_000)), scan(9));
        assert!(p.io_rate_read_bps.is_nan());

        // Unreadable: every column N/A, and the next rate unknown
        apply_io(&mut p, None, scan(10));
        assert_eq!((p.io_rchar, p.io_read_bytes), (u64::MAX, u64::MAX));
        assert!(p.io_rate_write_bps.is_nan());
        apply_io(&mut p, Some(io(95_000)), scan(11));
        assert!(p.io_rate_read_bps.is_nan());
    }

    #[test]
    fn statm_pages_convert_to_kib() {
        // 4 KiB pages (x86) and 64 KiB pages (ppc64le)
        assert_eq!(pages_to_kib(148, 4), 592);
        assert_eq!(pages_to_kib(148, 64), 9472);
    }

    fn parse(text: &[u8], want_lib_size: bool) -> MapsInfo {
        parse_maps(text, want_lib_size)
    }

    #[test]
    fn lib_size_counts_executable_file_mappings_once_per_file() {
        let maps = b"\
00400000-00452000 r-xp 00000000 08:02 173521                     /usr/bin/prog
7f0000000000-7f0000100000 r-xp 00000000 08:02 1234     /usr/lib/libc.so.6
7f0000100000-7f0000200000 r--p 00100000 08:02 1234     /usr/lib/libc.so.6
7f0000300000-7f0000301000 rw-p 00000000 08:02 5678     /usr/share/data.bin
7f0000400000-7f0000500000 rw-p 00000000 00:00 0
7ffc00000000-7ffc00021000 rw-p 00000000 00:00 0                          [stack]
";
        // prog: 0x52000 bytes; libc: 2 x 0x100000 bytes (same inode, one
        // mapping executable); data.bin is not executable; anonymous maps
        // don't count
        let info = parse(maps, true);
        assert_eq!(info.lib_size_kb, (0x0005_2000 + 0x0020_0000) / 1024);
        assert!(!info.uses_deleted_lib);
    }

    #[test]
    fn deleted_library_is_detected_only_when_executable() {
        let line = |perms: &str, path: &str| {
            format!("7f0000000000-7f0000100000 {perms} 00000000 08:02 1234 {path}\n")
        };
        let deleted = line("r-xp", "/usr/lib/libssl.so.3 (deleted)");
        assert!(parse(deleted.as_bytes(), false).uses_deleted_lib);
        let data = line("rw-p", "/tmp/cache (deleted)");
        assert!(!parse(data.as_bytes(), false).uses_deleted_lib);
        let memfd = line("r-xp", "/memfd:jit (deleted)");
        assert!(!parse(memfd.as_bytes(), false).uses_deleted_lib);
    }

    #[test]
    fn maps_parsing_survives_odd_lines() {
        // A non-UTF-8 path, a short /SYSV path (which panics procfs's parser)
        // and a malformed line, followed by a deleted library
        let mut maps =
            b"7f0000000000-7f0000001000 r-xp 00000000 08:02 1 /opt/caf\xe9/lib.so\n".to_vec();
        maps.extend_from_slice(b"7f0000002000-7f0000003000 r-xp 00000000 00:05 2 /SYSVx\n");
        maps.extend_from_slice(b"garbage\n");
        maps.extend_from_slice(
            b"7f0000004000-7f0000005000 r-xp 00000000 08:02 3 /usr/lib/libssl.so.3 (deleted)\n",
        );
        let info = parse(&maps, true);
        assert!(info.uses_deleted_lib);
        assert_eq!(info.lib_size_kb, 3 * 4); // three 4 KB executable files
    }

    #[test]
    fn own_process_maps_have_a_library_size() {
        let own = procfs::process::Process::myself().unwrap();
        let info = read_maps_info(&own, true).expect("own maps");
        assert!(info.lib_size_kb > 0);
    }
}
