//! IBM AIX platform implementation
//!
//! Process data comes from `getprocs64()`, `getthrds64()` and `getargs()`
//! (`<procinfo.h>`). System-wide CPU, memory, disk and network counters come
//! from libperfstat (`<libperfstat.h>`).
//!
//! The `libc` crate has no bindings for either API, so the structures are
//! declared here. Their layouts follow the AIX 7.3 headers as laid out by the
//! C compiler in 64-bit mode (`tools/aix_layout.c` prints them), and the
//! compile-time assertions below pin every field that is read. Fields that
//! are never read are kept as opaque padding.

use std::collections::HashMap;
use std::mem::{offset_of, size_of};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::ptr;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime};

use anyhow::Result;
use libc::{c_char, c_int, c_void, pid_t};

use crate::core::{CpuData, Machine, ProcessState};

// ---------------------------------------------------------------------------
// procinfo.h
// ---------------------------------------------------------------------------

/// `struct timeval64` as used inside `struct trusage64`.
///
/// For `getprocs64()` and `getthrds64()` the second field holds nanoseconds,
/// not microseconds.
#[repr(C)]
#[allow(dead_code)] // mirrors the C layout
#[derive(Clone, Copy)]
struct Timeval64 {
    tv_sec: i64,
    tv_nsec: i32,
    _pad: i32,
}

impl Timeval64 {
    fn centiseconds(&self) -> u64 {
        (self.tv_sec.max(0) as u64) * 100 + (self.tv_nsec.max(0) as u64) / 10_000_000
    }
}

/// `struct trusage64` (only the CPU times are read).
#[repr(C)]
#[allow(dead_code)] // mirrors the C layout
#[derive(Clone, Copy)]
struct Trusage64 {
    ru_utime: Timeval64,
    ru_stime: Timeval64,
    _rest: [u8; 112],
}

/// `struct procentry64`, one entry per process from `getprocs64()`.
#[repr(C)]
#[allow(dead_code)] // mirrors the C layout
#[derive(Clone, Copy)]
struct ProcEntry64 {
    pi_pid: i32,
    pi_ppid: i32,
    pi_sid: i32,
    pi_pgrp: i32,
    pi_uid: u32,
    pi_suid: u32,
    pi_ttyp: i32,
    _pad0: u32,
    pi_ttyd: u64,
    pi_ttympx: i64,
    pi_nice: u32,
    pi_state: u32,
    pi_flags: u32,
    pi_flags2: u32,
    pi_thcount: u32,
    pi_cpu: u32,
    pi_pri: u32,
    pi_maxofile: u32,
    pi_cdir: u64,
    pi_rdir: u64,
    pi_cmask: i16,
    _pad1: i16,
    pi_comm: [u8; 33],
    pi_adspace: u64,
    pi_majflt: i64,
    pi_minflt: i64,
    pi_repage: i64,
    /// Image size in 4 KB pages
    pi_size: i64,
    pi_utime: i64,
    pi_stime: i64,
    _pi_cred: [u8; 1024],
    pi_ru: Trusage64,
    _pi_cru: Trusage64,
    pi_ioch: i64,
    pi_irss: i64,
    /// Start time, seconds since the epoch
    pi_start: i64,
    _pi_rlimit: [u8; 160],
    /// Data resident set size in 4 KB pages
    pi_drss: u64,
    /// Text resident set size in 4 KB pages
    pi_trss: u64,
    pi_dvm: u64,
    pi_prm: u64,
    pi_tsize: u64,
    pi_dsize: u64,
    pi_sdsize: u64,
    /// pi_signal through pi_chk_ctime
    _pi_signals_wlm: [u8; 3184],
    pi_policy: u32,
    pi_ppri: u32,
    _pi_rest: [u8; 88],
}

/// `struct thrdentry64`, one entry per kernel thread from `getthrds64()`.
#[repr(C)]
#[allow(dead_code)] // mirrors the C layout
#[derive(Clone, Copy)]
struct ThrdEntry64 {
    ti_tid: u64,
    ti_pid: i32,
    ti_pri: u32,
    ti_policy: u32,
    ti_state: u32,
    ti_flag: u32,
    ti_scount: u32,
    ti_wtype: u32,
    ti_cpu: u32,
    /// Processor the thread is bound to, -1 if unbound
    ti_cpuid: i16,
    /// Processor the thread last ran on
    ti_affinity: i16,
    _rest: [u8; 380],
}

const _: () = {
    assert!(size_of::<Timeval64>() == 16);
    assert!(size_of::<Trusage64>() == 144);

    assert!(size_of::<ProcEntry64>() == 5024);
    assert!(offset_of!(ProcEntry64, pi_uid) == 16);
    assert!(offset_of!(ProcEntry64, pi_ttyp) == 24);
    assert!(offset_of!(ProcEntry64, pi_ttyd) == 32);
    assert!(offset_of!(ProcEntry64, pi_nice) == 48);
    assert!(offset_of!(ProcEntry64, pi_state) == 52);
    assert!(offset_of!(ProcEntry64, pi_flags) == 56);
    assert!(offset_of!(ProcEntry64, pi_thcount) == 64);
    assert!(offset_of!(ProcEntry64, pi_pri) == 72);
    assert!(offset_of!(ProcEntry64, pi_comm) == 100);
    assert!(offset_of!(ProcEntry64, pi_majflt) == 144);
    assert!(offset_of!(ProcEntry64, pi_minflt) == 152);
    assert!(offset_of!(ProcEntry64, pi_size) == 168);
    assert!(offset_of!(ProcEntry64, pi_ru) == 1216);
    assert!(offset_of!(ProcEntry64, pi_start) == 1520);
    assert!(offset_of!(ProcEntry64, pi_drss) == 1688);
    assert!(offset_of!(ProcEntry64, pi_trss) == 1696);
    assert!(offset_of!(ProcEntry64, pi_policy) == 4928);

    assert!(size_of::<ThrdEntry64>() == 424);
    assert!(offset_of!(ThrdEntry64, ti_pid) == 8);
    assert!(offset_of!(ThrdEntry64, ti_state) == 20);
    assert!(offset_of!(ThrdEntry64, ti_affinity) == 42);
};

// Process states, pi_state (sys/proc.h)
const SIDL: u32 = 4;
const SZOMB: u32 = 5;
const SSTOP: u32 = 6;
const SACTIVE: u32 = 7;
const SSWAP: u32 = 8;

/// Fixed-priority process flag, pi_flags (sys/proc.h); its nice value is unused
const SFIXPRI: u32 = 0x100;
/// Kernel process flag, pi_flags (sys/proc.h)
const SKPROC: u32 = 0x200;

/// Runnable thread state, ti_state (sys/thread.h)
const TSRUN: u32 = 2;

/// Nice values are reported with this bias (sys/param.h)
const NZERO: i64 = 20;

/// Page size used by procinfo and perfstat page counts
const PAGE_KB: u64 = 4;

unsafe extern "C" {
    fn getprocs64(
        procsinfo: *mut c_void,
        sizproc: c_int,
        fdsinfo: *mut c_void,
        sizfd: c_int,
        index: *mut pid_t,
        count: c_int,
    ) -> c_int;

    fn getthrds64(
        pid: pid_t,
        thrdsinfo: *mut c_void,
        sizthrd: c_int,
        index: *mut u64,
        count: c_int,
    ) -> c_int;

    fn getargs(procsinfo: *mut c_void, plen: c_int, args: *mut c_char, alen: c_int) -> c_int;
}

// ---------------------------------------------------------------------------
// libperfstat.h
// ---------------------------------------------------------------------------

/// `perfstat_id_t`; an empty name means "start from the first item".
#[repr(C)]
#[allow(dead_code)] // mirrors the C layout
struct PerfstatId {
    name: [c_char; 64],
}

/// `perfstat_cpu_total_t`
#[repr(C)]
#[allow(dead_code)] // mirrors the C layout
#[derive(Clone, Copy)]
struct PerfstatCpuTotal {
    ncpus: i32,
    ncpus_cfg: i32,
    description: [u8; 64],
    processor_hz: u64,
    user: u64,
    sys: u64,
    idle: u64,
    wait: u64,
    /// pswitch through softintrs
    _counters: [u64; 10],
    /// Clock ticks since boot
    lbolt: i64,
    /// Load averages scaled by 1 << SBITS
    loadavg: [u64; 3],
    _rest: [u8; 472],
}

/// `perfstat_cpu_t`, per logical CPU. Times are clock ticks.
#[repr(C)]
#[allow(dead_code)] // mirrors the C layout
#[derive(Clone, Copy)]
struct PerfstatCpu {
    name: [u8; 64],
    user: u64,
    sys: u64,
    idle: u64,
    wait: u64,
    _rest: [u8; 544],
}

/// `perfstat_memory_total_t`; sizes are 4 KB pages.
#[repr(C)]
#[allow(dead_code)] // mirrors the C layout
#[derive(Clone, Copy)]
struct PerfstatMemoryTotal {
    virt_total: u64,
    real_total: u64,
    real_free: u64,
    real_pinned: u64,
    real_inuse: u64,
    /// pgbad through pgsteals
    _paging: [u64; 9],
    /// Frames used for file pages
    numperm: u64,
    pgsp_total: u64,
    pgsp_free: u64,
    pgsp_rsvd: u64,
    real_system: u64,
    real_user: u64,
    real_process: u64,
    /// virt_active through the fields before real_avail
    _more: [u64; 20],
    real_avail: u64,
    _rest: [u8; 16],
}

/// `perfstat_disk_total_t`, summed over every disk.
#[repr(C)]
#[allow(dead_code)] // mirrors the C layout
#[derive(Clone, Copy)]
struct PerfstatDiskTotal {
    number: i32,
    size: u64,
    free: u64,
    xrate: u64,
    xfers: u64,
    /// 512-byte blocks written
    wblks: u64,
    /// 512-byte blocks read
    rblks: u64,
    /// Clock ticks during which a disk was busy
    time: u64,
    _rest: [u8; 128],
}

/// `perfstat_netinterface_t`
#[repr(C)]
#[allow(dead_code)] // mirrors the C layout
#[derive(Clone, Copy)]
struct PerfstatNetInterface {
    name: [u8; 64],
    description: [u8; 64],
    if_type: u8,
    mtu: u64,
    ipackets: u64,
    ibytes: u64,
    ierrors: u64,
    opackets: u64,
    obytes: u64,
    _rest: [u8; 56],
}

const _: () = {
    assert!(size_of::<PerfstatId>() == 64);

    assert!(size_of::<PerfstatCpuTotal>() == 696);
    assert!(offset_of!(PerfstatCpuTotal, user) == 80);
    assert!(offset_of!(PerfstatCpuTotal, wait) == 104);
    assert!(offset_of!(PerfstatCpuTotal, lbolt) == 192);
    assert!(offset_of!(PerfstatCpuTotal, loadavg) == 200);

    assert!(size_of::<PerfstatCpu>() == 640);
    assert!(offset_of!(PerfstatCpu, user) == 64);
    assert!(offset_of!(PerfstatCpu, wait) == 88);

    assert!(size_of::<PerfstatMemoryTotal>() == 352);
    assert!(offset_of!(PerfstatMemoryTotal, real_total) == 8);
    assert!(offset_of!(PerfstatMemoryTotal, real_free) == 16);
    assert!(offset_of!(PerfstatMemoryTotal, numperm) == 112);
    assert!(offset_of!(PerfstatMemoryTotal, pgsp_total) == 120);
    assert!(offset_of!(PerfstatMemoryTotal, pgsp_free) == 128);
    assert!(offset_of!(PerfstatMemoryTotal, real_avail) == 328);

    assert!(size_of::<PerfstatDiskTotal>() == 192);
    assert!(offset_of!(PerfstatDiskTotal, wblks) == 40);
    assert!(offset_of!(PerfstatDiskTotal, rblks) == 48);
    assert!(offset_of!(PerfstatDiskTotal, time) == 56);

    assert!(size_of::<PerfstatNetInterface>() == 240);
    assert!(offset_of!(PerfstatNetInterface, ipackets) == 144);
    assert!(offset_of!(PerfstatNetInterface, ibytes) == 152);
    assert!(offset_of!(PerfstatNetInterface, opackets) == 168);
    assert!(offset_of!(PerfstatNetInterface, obytes) == 176);
};

/// Load averages are fixed point with this many fraction bits (sys/proc.h)
const SBITS: u32 = 16;

#[link(name = "perfstat")]
unsafe extern "C" {
    fn perfstat_cpu_total(
        name: *mut PerfstatId,
        buf: *mut PerfstatCpuTotal,
        size: c_int,
        count: c_int,
    ) -> c_int;
    fn perfstat_cpu(
        name: *mut PerfstatId,
        buf: *mut PerfstatCpu,
        size: c_int,
        count: c_int,
    ) -> c_int;
    fn perfstat_memory_total(
        name: *mut PerfstatId,
        buf: *mut PerfstatMemoryTotal,
        size: c_int,
        count: c_int,
    ) -> c_int;
    fn perfstat_disk_total(
        name: *mut PerfstatId,
        buf: *mut PerfstatDiskTotal,
        size: c_int,
        count: c_int,
    ) -> c_int;
    fn perfstat_netinterface(
        name: *mut PerfstatId,
        buf: *mut PerfstatNetInterface,
        size: c_int,
        count: c_int,
    ) -> c_int;
}

type PerfstatFn<T> = unsafe extern "C" fn(*mut PerfstatId, *mut T, c_int, c_int) -> c_int;

/// Fetch a single system-wide perfstat structure.
fn perfstat_total<T: Copy>(f: PerfstatFn<T>) -> Option<T> {
    // SAFETY: T is a plain-old-data perfstat structure; all zeroes is valid.
    let mut buf: T = unsafe { std::mem::zeroed() };
    // SAFETY: a null name asks for the system total; buf holds one T.
    let rc = unsafe { f(ptr::null_mut(), &mut buf, size_of::<T>() as c_int, 1) };
    (rc == 1).then_some(buf)
}

/// Fetch every item of a per-component perfstat structure (CPUs, interfaces).
fn perfstat_list<T: Copy>(f: PerfstatFn<T>) -> Vec<T> {
    // SAFETY: with null name and buffer, perfstat returns the item count.
    let count = unsafe { f(ptr::null_mut(), ptr::null_mut(), size_of::<T>() as c_int, 0) };
    if count <= 0 {
        return Vec::new();
    }
    // SAFETY: T is a plain-old-data perfstat structure; all zeroes is valid.
    let mut buf: Vec<T> = vec![unsafe { std::mem::zeroed() }; count as usize];
    let mut first = PerfstatId { name: [0; 64] };
    // SAFETY: buf holds `count` items of T.
    let got = unsafe { f(&mut first, buf.as_mut_ptr(), size_of::<T>() as c_int, count) };
    buf.truncate(got.max(0) as usize);
    buf
}

/// A NUL-padded C string field as text.
fn c_str_field(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

fn clock_ticks_per_sec() -> u64 {
    // SAFETY: sysconf has no preconditions.
    let hz = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    if hz > 0 { hz as u64 } else { 100 }
}

// ---------------------------------------------------------------------------
// Platform entry points
// ---------------------------------------------------------------------------

/// Initialize AIX platform
pub fn init() -> Result<()> {
    Ok(())
}

/// Cleanup AIX platform
pub fn done() {}

/// Get system information: hostname, OS version, uptime and load averages
pub fn get_system_info(machine: &mut Machine) {
    // SAFETY: utsname is plain old data; uname fills it in.
    let mut uts: libc::utsname = unsafe { std::mem::zeroed() };
    if unsafe { libc::uname(&mut uts) } >= 0 {
        let field = |f: &[c_char]| c_str_field(&f.iter().map(|&c| c as u8).collect::<Vec<_>>());
        machine.hostname = field(&uts.nodename);
        // AIX reports the major version in `version` and the minor in `release`
        machine.kernel_version = format!(
            "{} {}.{}",
            field(&uts.sysname),
            field(&uts.version),
            field(&uts.release)
        );
    }

    if let Some(cpu) = perfstat_total(perfstat_cpu_total) {
        let uptime_secs = (cpu.lbolt.max(0) as u64) / clock_ticks_per_sec();
        machine.uptime = Duration::from_secs(uptime_secs);
        // Boot time is fixed; deriving it again each refresh would jitter by
        // a second from the truncation of both clocks
        if machine.boot_time == 0 {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default();
            machine.boot_time = now.as_secs().saturating_sub(uptime_secs) as i64;
        }

        let scale = (1u64 << SBITS) as f64;
        for (avg, raw) in machine.load_average.iter_mut().zip(cpu.loadavg) {
            *avg = raw as f64 / scale;
        }
    }
}

/// Scan CPU statistics from perfstat (clock ticks per logical CPU)
pub fn scan_cpu(machine: &mut Machine) {
    let cpus = perfstat_list(perfstat_cpu);
    if cpus.is_empty() {
        return;
    }

    if machine.cpus.len() != cpus.len() {
        machine.cpus = (0..cpus.len()).map(|_| CpuData::new()).collect();
    }
    machine.active_cpus = cpus.len() as u32;
    machine.existing_cpus = perfstat_total(perfstat_cpu_total)
        .map(|t| t.ncpus_cfg.max(t.ncpus) as u32)
        .unwrap_or(machine.active_cpus);

    let (mut user, mut sys, mut idle, mut wait) = (0u64, 0u64, 0u64, 0u64);
    for (data, raw) in machine.cpus.iter_mut().zip(&cpus) {
        record_cpu_ticks(data, raw.user, raw.sys, raw.idle, raw.wait);
        user += raw.user;
        sys += raw.sys;
        idle += raw.idle;
        wait += raw.wait;
    }
    record_cpu_ticks(&mut machine.avg_cpu, user, sys, idle, wait);
}

/// Store a new sample of clock ticks and update the percentages.
///
/// A counter that went backwards means the slot now describes another
/// processor (a DLPAR change can swap CPUs without changing their count), so
/// its history is dropped instead of producing a negative delta.
fn record_cpu_ticks(data: &mut CpuData, user: u64, sys: u64, idle: u64, wait: u64) {
    if user < data.user_time
        || sys < data.system_time
        || idle < data.idle_time
        || wait < data.iowait_time
    {
        *data = CpuData::new();
    }
    data.user_time = user;
    data.system_time = sys;
    data.idle_time = idle;
    data.iowait_time = wait;
    data.update();
}

/// Scan memory statistics from perfstat
pub fn scan_memory(machine: &mut Machine) {
    let Some(mem) = perfstat_total(perfstat_memory_total) else {
        return;
    };

    machine.total_mem = mem.real_total * PAGE_KB;
    // File pages (numperm) are the AIX equivalent of the page cache; the rest
    // of the in-use memory is process and kernel memory.
    machine.cached_mem = mem.numperm * PAGE_KB;
    machine.used_mem = mem
        .real_total
        .saturating_sub(mem.real_free)
        .saturating_sub(mem.numperm)
        * PAGE_KB;
    machine.buffers_mem = 0;
    machine.available_mem = (mem.real_avail * PAGE_KB) as i64;

    machine.total_swap = mem.pgsp_total * PAGE_KB;
    machine.used_swap = mem.pgsp_total.saturating_sub(mem.pgsp_free) * PAGE_KB;
}

/// Minimum time between disk and network IO updates (in milliseconds)
const IO_CACHE_DELAY_MS: u64 = 500;

/// Scan disk IO statistics from perfstat
pub fn scan_disk_io(machine: &mut Machine) {
    let now_ms = machine.realtime_ms;
    if machine.disk_io_last_update > 0 && now_ms < machine.disk_io_last_update + IO_CACHE_DELAY_MS {
        return;
    }

    let Some(disk) = perfstat_total(perfstat_disk_total) else {
        return;
    };

    let read_bytes = disk.rblks * 512;
    let write_bytes = disk.wblks * 512;
    let busy_ms = disk.time * 1000 / clock_ticks_per_sec();

    if machine.disk_io_last_update > 0 {
        let elapsed_ms = now_ms.saturating_sub(machine.disk_io_last_update);
        if elapsed_ms > 0 {
            let elapsed = elapsed_ms as f64;
            let read_delta = read_bytes.saturating_sub(machine.disk_io_read_bytes);
            let write_delta = write_bytes.saturating_sub(machine.disk_io_write_bytes);
            let busy_delta = busy_ms.saturating_sub(machine.disk_io_ms_time_spend);
            machine.disk_io_read_rate = read_delta as f64 * 1000.0 / elapsed;
            machine.disk_io_write_rate = write_delta as f64 * 1000.0 / elapsed;
            machine.disk_io_utilization = busy_delta as f64 * 100.0 / elapsed;
        }
    }

    machine.disk_io_read_bytes = read_bytes;
    machine.disk_io_write_bytes = write_bytes;
    machine.disk_io_ms_time_spend = busy_ms;
    machine.disk_io_num_disks = disk.number.max(0) as u64;
    machine.disk_io_last_update = now_ms;
}

/// Scan network IO statistics from perfstat, excluding loopback interfaces
pub fn scan_network_io(machine: &mut Machine) {
    let now_ms = machine.realtime_ms;
    if machine.net_io_last_update > 0 && now_ms < machine.net_io_last_update + IO_CACHE_DELAY_MS {
        return;
    }

    let interfaces = perfstat_list(perfstat_netinterface);
    if interfaces.is_empty() {
        return;
    }

    let (mut rx_bytes, mut rx_packets, mut tx_bytes, mut tx_packets) = (0u64, 0u64, 0u64, 0u64);
    for iface in &interfaces {
        if c_str_field(&iface.name).starts_with("lo") {
            continue;
        }
        rx_bytes += iface.ibytes;
        rx_packets += iface.ipackets;
        tx_bytes += iface.obytes;
        tx_packets += iface.opackets;
    }

    if machine.net_io_last_update > 0 {
        let elapsed_ms = now_ms.saturating_sub(machine.net_io_last_update);
        if elapsed_ms > 0 {
            let rate =
                |now: u64, prev: u64| now.saturating_sub(prev) as f64 * 1000.0 / elapsed_ms as f64;
            machine.net_io_receive_rate = rate(rx_bytes, machine.net_io_bytes_received);
            machine.net_io_transmit_rate = rate(tx_bytes, machine.net_io_bytes_transmitted);
            machine.net_io_receive_packets =
                rate(rx_packets, machine.net_io_packets_received) as u64;
            machine.net_io_transmit_packets =
                rate(tx_packets, machine.net_io_packets_transmitted) as u64;
        }
    }

    machine.net_io_bytes_received = rx_bytes;
    machine.net_io_bytes_transmitted = tx_bytes;
    machine.net_io_packets_received = rx_packets;
    machine.net_io_packets_transmitted = tx_packets;
    machine.net_io_last_update = now_ms;
}

/// AIX has no system-wide open file count, so the meter shows N/A
pub fn scan_file_descriptors(machine: &mut Machine) {
    machine.fd_used = None;
    machine.fd_max = None;
}

// ---------------------------------------------------------------------------
// Processes
// ---------------------------------------------------------------------------

/// Read the whole process table.
fn list_processes() -> Vec<ProcEntry64> {
    const CHUNK: usize = 256;
    // SAFETY: ProcEntry64 is plain old data; all zeroes is valid.
    let zeroed: ProcEntry64 = unsafe { std::mem::zeroed() };
    let mut procs: Vec<ProcEntry64> = Vec::new();
    let mut index: pid_t = 0;
    loop {
        let len = procs.len();
        procs.resize(len + CHUNK, zeroed);
        // SAFETY: the tail of `procs` has room for CHUNK entries.
        let n = unsafe {
            getprocs64(
                procs[len..].as_mut_ptr().cast(),
                size_of::<ProcEntry64>() as c_int,
                ptr::null_mut(),
                0,
                &mut index,
                CHUNK as c_int,
            )
        };
        let n = n.max(0) as usize;
        procs.truncate(len + n);
        if n < CHUNK {
            break;
        }
    }
    procs
}

/// What the threads of one process say about it.
#[derive(Default)]
struct ThreadSummary {
    /// Threads that are runnable
    running: u32,
    /// Processor the process last ran on (a running thread's, if any)
    processor: i32,
}

/// Read every thread in the system, summarised per process.
fn thread_summaries() -> HashMap<i32, ThreadSummary> {
    const CHUNK: usize = 1024;
    // SAFETY: ThrdEntry64 is plain old data; all zeroes is valid.
    let zeroed: ThrdEntry64 = unsafe { std::mem::zeroed() };
    let mut buf = vec![zeroed; CHUNK];
    let mut summaries: HashMap<i32, ThreadSummary> = HashMap::new();
    let mut index: u64 = 0;
    loop {
        // SAFETY: buf has room for CHUNK entries; pid -1 selects all threads.
        let n = unsafe {
            getthrds64(
                -1,
                buf.as_mut_ptr().cast(),
                size_of::<ThrdEntry64>() as c_int,
                &mut index,
                CHUNK as c_int,
            )
        };
        let n = n.max(0) as usize;
        for thread in &buf[..n] {
            let summary = summaries
                .entry(thread.ti_pid)
                .or_insert_with(|| ThreadSummary {
                    running: 0,
                    processor: thread.ti_affinity as i32,
                });
            if thread.ti_state == TSRUN {
                if summary.running == 0 {
                    summary.processor = thread.ti_affinity as i32;
                }
                summary.running += 1;
            }
        }
        if n < CHUNK {
            break;
        }
    }
    summaries
}

/// The command line of a process, with the length of its first argument.
fn process_args(entry: &mut ProcEntry64) -> Option<(String, usize)> {
    // AIX caps the argument area (ncargs) at 4 MB
    const MAX_LEN: usize = 4 << 20;
    let mut len = 4096;
    loop {
        let mut buf = vec![0u8; len];
        // SAFETY: getargs reads pi_pid from the entry and fills at most `len` bytes.
        let rc = unsafe {
            getargs(
                (entry as *mut ProcEntry64).cast(),
                size_of::<ProcEntry64>() as c_int,
                buf.as_mut_ptr().cast(),
                len as c_int,
            )
        };
        if rc != 0 {
            return None;
        }
        // A complete list ends in two NULs; without them the buffer was too
        // small. Past the cap, show what fits.
        if !buf.ends_with(&[0, 0]) && len < MAX_LEN {
            len *= 4;
            continue;
        }
        return parse_args(&buf);
    }
}

/// Split a getargs buffer into a command line and the length of its first
/// argument.
///
/// getargs writes the arguments NUL-separated, adds one more NUL and writes
/// nothing after it. An empty argument also shows up as two NULs, so the list
/// is taken to end at the last byte written (the buffer starts zeroed); empty
/// arguments in the middle are kept, as on Linux.
fn parse_args(buf: &[u8]) -> Option<(String, usize)> {
    let end = buf.iter().rposition(|&b| b != 0)? + 1;
    let args: Vec<String> = buf[..end]
        .split(|&b| b == 0)
        .map(|a| String::from_utf8_lossy(a).into_owned())
        .collect();
    // Measured after decoding, so the length indexes the joined string
    let basename_end = args[0].len();
    Some((args.join(" "), basename_end))
}

/// Terminal device paths by device number, for naming controlling terminals.
static TTY_NAMES: LazyLock<Mutex<TtyNames>> = LazyLock::new(Default::default);

/// Directories searched for terminal devices.
const TTY_DIRS: [&str; 2] = ["/dev/pts", "/dev"];

#[derive(Default)]
struct TtyNames {
    names: HashMap<u64, String>,
    /// Modification times of TTY_DIRS when `names` was built
    dir_mtimes: Option<[Option<SystemTime>; 2]>,
}

impl TtyNames {
    /// The device path of a controlling terminal.
    ///
    /// An unknown terminal rescans /dev only if one of TTY_DIRS changed
    /// since the last scan, so a device with no node there (a freed pty
    /// kept by a background job, say) is not looked for on every refresh.
    fn lookup(&mut self, dev: u64) -> Option<String> {
        if !self.names.contains_key(&dev) {
            let mtimes = TTY_DIRS.map(|d| std::fs::metadata(d).and_then(|m| m.modified()).ok());
            if self.dir_mtimes != Some(mtimes) {
                self.names = scan_tty_names();
                self.dir_mtimes = Some(mtimes);
            }
        }
        self.names.get(&dev).cloned()
    }
}

fn scan_tty_names() -> HashMap<u64, String> {
    let mut names = HashMap::new();
    let mut add_dir = |dir: &str, keep: &dyn Fn(&str) -> bool| {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !keep(&name) {
                continue;
            }
            let path = format!("{dir}/{name}");
            if let Ok(meta) = std::fs::metadata(&path)
                && meta.file_type().is_char_device()
            {
                names.entry(meta.rdev()).or_insert(path);
            }
        }
    };
    add_dir(TTY_DIRS[0], &|_| true);
    add_dir(TTY_DIRS[1], &|n| {
        n.starts_with("tty") || n == "console" || n.starts_with("vty")
    });
    names
}

fn process_state(pi_state: u32, running_threads: u32) -> ProcessState {
    match pi_state {
        SZOMB => ProcessState::Zombie,
        SSTOP => ProcessState::Stopped,
        SIDL => ProcessState::Idle,
        SSWAP => ProcessState::Paging,
        SACTIVE if running_threads > 0 => ProcessState::Running,
        SACTIVE => ProcessState::Sleeping,
        _ => ProcessState::Unknown,
    }
}

/// Scan all processes
pub fn scan_processes(machine: &mut Machine) {
    let update_process_names = machine.update_process_names;
    let mut procs = list_processes();
    if procs.is_empty() {
        return;
    }
    let threads = thread_summaries();

    machine.field_widths.reset_auto_widths();

    let time_delta = machine.time_delta_ms() as f64 / 1000.0;
    let total_mem_kb = machine.total_mem as f64;
    let monotonic_ms = machine.monotonic_ms;
    let max_cpu_percent = 100.0 * machine.active_cpus as f32;

    let mut total_tasks: u32 = 0;
    let mut running_tasks: u32 = 0;
    let mut userland_threads: u32 = 0;
    let mut kernel_threads: u32 = 0;
    let mut max_pid: i32 = 0;
    let mut max_uid: u32 = 0;
    let mut max_percent_cpu: f32 = 0.0;

    let mut tty_names = TTY_NAMES.lock().unwrap_or_else(|e| e.into_inner());

    let Machine {
        processes,
        users_table,
        ..
    } = &mut *machine;

    for entry in &mut procs {
        let pid = entry.pi_pid;
        let is_kernel = entry.pi_flags & SKPROC != 0;
        let comm = c_str_field(&entry.pi_comm);
        let summary = threads.get(&pid);
        let running = summary.map_or(0, |s| s.running);

        let (process, is_new) = processes.get_or_insert(pid, monotonic_ms);
        let prev_time = process.time;

        process.ppid = entry.pi_ppid;
        process.pgrp = entry.pi_pgrp;
        process.session = entry.pi_sid;
        process.uid = entry.pi_uid;
        process.update_user(users_table);
        process.is_kernel_thread = is_kernel;
        process.state = process_state(entry.pi_state, running);
        // `ps` shows "--" for fixed-priority processes; 0 is the closest number
        process.nice = if entry.pi_flags & SFIXPRI != 0 {
            0
        } else {
            entry.pi_nice as i64 - NZERO
        };
        process.priority = entry.pi_pri as i64;
        process.scheduling_policy = entry.pi_policy as i32;
        process.starttime_ctime = entry.pi_start;
        process.nlwp = entry.pi_thcount as i64;
        process.minflt = entry.pi_minflt.max(0) as u64;
        process.majflt = entry.pi_majflt.max(0) as u64;
        if let Some(s) = summary {
            process.processor = s.processor;
        }

        if entry.pi_ttyp != 0 {
            process.tty_nr = entry.pi_ttyd;
            process.tty_name = tty_names.lookup(entry.pi_ttyd);
        } else {
            process.tty_nr = 0;
            process.tty_name = None;
        }

        // Memory: pages of 4 KB
        process.m_virt = (entry.pi_size.max(0) as u64 * PAGE_KB) as i64;
        process.m_resident = ((entry.pi_drss + entry.pi_trss) * PAGE_KB) as i64;
        process.percent_mem = if total_mem_kb > 0.0 {
            (process.m_resident as f64 / total_mem_kb * 100.0) as f32
        } else {
            0.0
        };

        // CPU time in hundredths of a second
        process.time = entry.pi_ru.ru_utime.centiseconds() + entry.pi_ru.ru_stime.centiseconds();
        process.percent_cpu = if !is_new && time_delta > 0.0 {
            let used = process.time.saturating_sub(prev_time) as f64 / 100.0;
            ((used / time_delta * 100.0) as f32).min(max_cpu_percent)
        } else {
            0.0
        };

        if is_new || update_process_names {
            process.comm = Some(comm.clone());
            // Kernel processes have no arguments; show their name
            let args = if is_kernel { None } else { process_args(entry) };
            match args {
                Some((cmdline, basename_end)) => process.update_cmdline(cmdline, basename_end),
                None => {
                    let len = comm.len();
                    process.update_cmdline(comm.clone(), len);
                }
            }
        }

        // Task counts follow Linux: kernel processes count each of their
        // threads as a kernel thread; user processes count their extra
        // threads as userland threads.
        let thread_count = entry.pi_thcount.max(1);
        total_tasks += thread_count;
        if is_kernel {
            kernel_threads += thread_count;
        } else {
            userland_threads += thread_count - 1;
        }
        // The per-CPU `wait` kernel processes are the idle loops
        if !(is_kernel && comm == "wait") {
            running_tasks += running;
        }

        max_pid = max_pid.max(pid);
        max_uid = max_uid.max(process.uid);
        max_percent_cpu = max_percent_cpu.max(process.percent_cpu);

        process.updated = true;
    }
    drop(tty_names);

    machine.total_tasks = total_tasks;
    machine.running_tasks = running_tasks;
    machine.userland_threads = userland_threads;
    machine.kernel_threads = kernel_threads;

    machine.max_pid = max_pid;
    machine.max_user_id = max_uid;
    machine.field_widths.set_pid_width(max_pid);
    machine.field_widths.set_uid_width(max_uid);
    machine
        .field_widths
        .update_percent_cpu_width(max_percent_cpu);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timeval64_holds_nanoseconds() {
        let tv = Timeval64 {
            tv_sec: 3,
            tv_nsec: 510_803_203,
            _pad: 0,
        };
        assert_eq!(tv.centiseconds(), 351);
    }

    #[test]
    fn args_keep_empty_arguments_in_the_middle() {
        let mut buf = b"/usr/bin/sh\0-c\0x\0\0--config\0/etc/x.conf\0\0".to_vec();
        buf.resize(64, 0);
        let (cmdline, basename_end) = parse_args(&buf).unwrap();
        assert_eq!(cmdline, "/usr/bin/sh -c x  --config /etc/x.conf");
        assert_eq!(&cmdline[..basename_end], "/usr/bin/sh");
    }

    #[test]
    fn args_basename_end_indexes_the_decoded_command_line() {
        // ISO 8859-1 bytes become three-byte replacement characters
        let buf = b"ab\xe9\xe9\0arg\0\0";
        let (cmdline, basename_end) = parse_args(buf).unwrap();
        assert_eq!(&cmdline[..basename_end], "ab\u{FFFD}\u{FFFD}");
        assert!(cmdline.ends_with(" arg"));
    }

    #[test]
    fn args_from_a_full_buffer_show_what_fits() {
        let (cmdline, _) = parse_args(b"/usr/bin/sh\0-").unwrap();
        assert_eq!(cmdline, "/usr/bin/sh -");
        assert!(parse_args(&[0; 8]).is_none());
    }

    #[test]
    fn cpu_history_resets_when_counters_go_backwards() {
        let mut cpu = CpuData::new();
        record_cpu_ticks(&mut cpu, 100, 100, 800, 0);
        record_cpu_ticks(&mut cpu, 150, 100, 850, 0);
        assert!((cpu.user_percent - 50.0).abs() < 1e-9);
        // Another processor now reports in this slot
        record_cpu_ticks(&mut cpu, 10, 10, 80, 0);
        assert!((0.0..=100.0).contains(&cpu.total_percent));
    }

    #[test]
    fn active_process_state_depends_on_running_threads() {
        assert_eq!(process_state(SACTIVE, 1), ProcessState::Running);
        assert_eq!(process_state(SACTIVE, 0), ProcessState::Sleeping);
        assert_eq!(process_state(SZOMB, 0), ProcessState::Zombie);
        assert_eq!(process_state(SSTOP, 0), ProcessState::Stopped);
    }

    #[test]
    fn process_table_includes_init_and_self() {
        let procs = list_processes();
        assert!(procs.iter().any(|p| p.pi_pid == 1));
        let me = std::process::id() as i32;
        let mut entry = *procs.iter().find(|p| p.pi_pid == me).expect("own pid");
        let (cmdline, basename_end) = process_args(&mut entry).expect("own args");
        assert!(basename_end > 0 && basename_end <= cmdline.len());
    }

    #[test]
    fn own_process_has_a_thread() {
        let threads = thread_summaries();
        assert!(threads.contains_key(&(std::process::id() as i32)));
    }

    #[test]
    fn perfstat_reports_cpus_and_memory() {
        assert!(!perfstat_list(perfstat_cpu).is_empty());
        let mem = perfstat_total(perfstat_memory_total).expect("memory");
        assert!(mem.real_total > 0 && mem.real_free <= mem.real_total);
    }
}
