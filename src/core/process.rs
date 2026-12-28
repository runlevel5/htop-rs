//! Process representation
//!
//! This module contains the Process struct and related types that represent
//! a single process in the system.

#![allow(clippy::too_many_arguments)] // Tree building functions have many parameters

use std::cmp::{Ordering, Reverse};

/// Process state enum - core states shared by all platforms
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ProcessState {
    #[default]
    Unknown,
    Runnable,
    Running,
    Queued,
    Waiting,
    UninterruptibleWait,
    Blocked,
    Paging,
    Stopped,
    Traced,
    Zombie,
    Defunct,
    Idle,
    Sleeping,
}

impl ProcessState {
    /// Convert process state to a single character representation
    pub fn to_char(self) -> char {
        match self {
            Self::Unknown => '?',
            Self::Runnable => 'R',
            Self::Running => 'R',
            Self::Queued => 'Q',
            Self::Waiting => 'S',
            Self::UninterruptibleWait => 'D',
            Self::Blocked => 'D',
            Self::Paging => 'W',
            Self::Stopped => 'T',
            Self::Traced => 't',
            Self::Zombie => 'Z',
            Self::Defunct => 'X',
            Self::Idle => 'I',
            Self::Sleeping => 'S',
        }
    }

    /// Get a description of the process state
    pub fn description(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Runnable => "Runnable",
            Self::Running => "Running",
            Self::Queued => "Queued",
            Self::Waiting => "Waiting",
            Self::UninterruptibleWait => "Uninterruptible Wait",
            Self::Blocked => "Blocked",
            Self::Paging => "Paging",
            Self::Stopped => "Stopped",
            Self::Traced => "Traced",
            Self::Zombie => "Zombie",
            Self::Defunct => "Defunct",
            Self::Idle => "Idle",
            Self::Sleeping => "Sleeping",
        }
    }
}

/// Tristate for optional boolean values
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tristate {
    #[default]
    Initial,
    Off,
    On,
}

// Scan flags indicating which expensive /proc reads are needed.
// These flags match C htop's PROCESS_FLAG_* constants.
// Used to skip expensive reads when the corresponding columns aren't displayed.
#[cfg(target_os = "linux")]
bitflags::bitflags! {
    #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
    pub struct ScanFlags: u32 {
        /// Read /proc/[pid]/io for IO statistics
        const IO           = 0x0000_0001;
        /// Read /proc/[pid]/cwd for current working directory
        const CWD          = 0x0000_0002;
        /// Get scheduler policy via sched_getscheduler
        const SCHED_POLICY = 0x0000_0004;
        /// Get IO priority via ioprio_get syscall
        const IO_PRIORITY  = 0x0000_0100;
        /// Read /proc/[pid]/cgroup for cgroup info
        const CGROUP       = 0x0000_0800;
        /// Read /proc/[pid]/oom_score for OOM score
        const OOM          = 0x0000_1000;
        /// Read /proc/[pid]/smaps_rollup for PSS/swap info
        const SMAPS        = 0x0000_2000;
        /// Read /proc/[pid]/status for context switches
        const CTXT         = 0x0000_4000;
        /// Read /proc/[pid]/attr/current for security attributes
        const SEC_ATTR     = 0x0000_8000;
        /// Read /proc/[pid]/maps for library size calculation
        const LRS_FIX      = 0x0001_0000;
        /// Read delay accounting via netlink
        const DELAY_ACCT   = 0x0004_0000;
        /// Read /proc/[pid]/autogroup for autogroup info
        const AUTOGROUP    = 0x0008_0000;
        /// Read GPU-specific data
        const GPU          = 0x0010_0000;
        /// Check if process is running in a container
        const CONTAINER    = 0x0020_0000;
    }
}

#[cfg(target_os = "linux")]
impl ScanFlags {
    /// Compute scan flags from a list of process fields.
    /// This ORs together the flags required by each field.
    pub fn from_fields(fields: &[ProcessField]) -> Self {
        let mut flags = Self::empty();
        for field in fields {
            flags |= field.flags();
        }
        flags
    }
}

/// Process fields for display and sorting
///
/// Field numbers match C htop's RowField.h for compatibility.
/// Platform-specific fields are conditionally compiled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
#[derive(Default)]
pub enum ProcessField {
    // === Common fields (all platforms) - from RowField.h ===
    Pid = 1,
    Command = 2,
    State = 3,
    Ppid = 4,
    Pgrp = 5,
    Session = 6,
    Tty = 7,
    Tpgid = 8,
    Minflt = 10,
    Majflt = 12,
    Priority = 18,
    Nice = 19,
    Starttime = 21,
    Processor = 38,
    MSize = 39,     // M_VIRT
    MResident = 40, // M_RESIDENT
    StUid = 46,
    #[default]
    PercentCpu = 47,
    PercentMem = 48,
    User = 49,
    Time = 50,
    Nlwp = 51,
    Tgid = 52,
    PercentNormCpu = 53,
    Elapsed = 54,
    SchedulerPolicy = 55,
    ProcComm = 124,
    ProcExe = 125,
    Cwd = 126,

    // === Linux-specific fields - from linux/ProcessField.h ===
    #[cfg(target_os = "linux")]
    Cminflt = 11,
    #[cfg(target_os = "linux")]
    Cmajflt = 13,
    #[cfg(target_os = "linux")]
    Utime = 14,
    #[cfg(target_os = "linux")]
    Stime = 15,
    #[cfg(target_os = "linux")]
    Cutime = 16,
    #[cfg(target_os = "linux")]
    Cstime = 17,
    #[cfg(target_os = "linux")]
    MShare = 41,
    #[cfg(target_os = "linux")]
    MText = 42, // M_TRS (CODE)
    #[cfg(target_os = "linux")]
    MData = 43, // M_DRS (DATA)
    #[cfg(target_os = "linux")]
    MLib = 44, // M_LRS (LIB)
    #[cfg(target_os = "linux")]
    Rchar = 103,
    #[cfg(target_os = "linux")]
    Wchar = 104,
    #[cfg(target_os = "linux")]
    Syscr = 105,
    #[cfg(target_os = "linux")]
    Syscw = 106,
    #[cfg(target_os = "linux")]
    Rbytes = 107,
    #[cfg(target_os = "linux")]
    Wbytes = 108,
    #[cfg(target_os = "linux")]
    Cnclwb = 109,
    #[cfg(target_os = "linux")]
    IOReadRate = 110,
    #[cfg(target_os = "linux")]
    IOWriteRate = 111,
    #[cfg(target_os = "linux")]
    IORate = 112,
    #[cfg(target_os = "linux")]
    CGroup = 113,
    #[cfg(target_os = "linux")]
    Oom = 114,
    #[cfg(target_os = "linux")]
    IOPriority = 115,
    #[cfg(target_os = "linux")]
    PercentCpuDelay = 116,
    #[cfg(target_os = "linux")]
    PercentIODelay = 117,
    #[cfg(target_os = "linux")]
    PercentSwapDelay = 118,
    #[cfg(target_os = "linux")]
    MPss = 119,
    #[cfg(target_os = "linux")]
    MSwap = 120,
    #[cfg(target_os = "linux")]
    MPsswp = 121,
    #[cfg(target_os = "linux")]
    Ctxt = 122,
    #[cfg(target_os = "linux")]
    SecAttr = 123,
    #[cfg(target_os = "linux")]
    AutogroupId = 127,
    #[cfg(target_os = "linux")]
    AutogroupNice = 128,
    #[cfg(target_os = "linux")]
    CCGroup = 129,
    #[cfg(target_os = "linux")]
    Container = 130,
    #[cfg(target_os = "linux")]
    MPriv = 131,
    #[cfg(target_os = "linux")]
    GpuTime = 132,
    #[cfg(target_os = "linux")]
    GpuPercent = 133,
    #[cfg(target_os = "linux")]
    IsContainer = 134,

    // === macOS-specific fields - from darwin/ProcessField.h ===
    #[cfg(target_os = "macos")]
    Translated = 100,
}

impl ProcessField {
    /// Get all process fields for the current platform
    pub fn all() -> Vec<Self> {
        #[allow(unused_mut)] // only extended on platforms with extra fields
        let mut fields = vec![
            // Common fields (all platforms)
            Self::Pid,
            Self::Command,
            Self::State,
            Self::Ppid,
            Self::Pgrp,
            Self::Session,
            Self::Tty,
            Self::Tpgid,
            Self::Minflt,
            Self::Majflt,
            Self::Priority,
            Self::Nice,
            Self::Starttime,
            Self::Processor,
            Self::MSize,
            Self::MResident,
            Self::StUid,
            Self::PercentCpu,
            Self::PercentMem,
            Self::User,
            Self::Time,
            Self::Nlwp,
            Self::Tgid,
            Self::PercentNormCpu,
            Self::Elapsed,
            Self::SchedulerPolicy,
            Self::ProcComm,
            Self::ProcExe,
            Self::Cwd,
        ];

        // Linux-specific fields
        #[cfg(target_os = "linux")]
        {
            fields.extend([
                Self::Cminflt,
                Self::Cmajflt,
                Self::Utime,
                Self::Stime,
                Self::Cutime,
                Self::Cstime,
                Self::MShare,
                Self::MText,
                Self::MData,
                Self::MLib,
                Self::Rchar,
                Self::Wchar,
                Self::Syscr,
                Self::Syscw,
                Self::Rbytes,
                Self::Wbytes,
                Self::Cnclwb,
                Self::IOReadRate,
                Self::IOWriteRate,
                Self::IORate,
                Self::CGroup,
                Self::Oom,
                Self::IOPriority,
                Self::PercentCpuDelay,
                Self::PercentIODelay,
                Self::PercentSwapDelay,
                Self::MPss,
                Self::MSwap,
                Self::MPsswp,
                Self::Ctxt,
                Self::SecAttr,
                Self::AutogroupId,
                Self::AutogroupNice,
                Self::CCGroup,
                Self::Container,
                Self::MPriv,
                Self::GpuTime,
                Self::GpuPercent,
                Self::IsContainer,
            ]);
        }

        // macOS-specific fields
        #[cfg(target_os = "macos")]
        {
            fields.push(Self::Translated);
        }

        fields
    }

    /// Get the name of a process field (matches C htop naming convention)
    pub fn name(self) -> &'static str {
        match self {
            // Common fields
            Self::Pid => "PID",
            Self::Command => "Command",
            Self::State => "STATE",
            Self::Ppid => "PPID",
            Self::Pgrp => "PGRP",
            Self::Session => "SESSION",
            Self::Tty => "TTY",
            Self::Tpgid => "TPGID",
            Self::Minflt => "MINFLT",
            Self::Majflt => "MAJFLT",
            Self::Priority => "PRIORITY",
            Self::Nice => "NICE",
            Self::Starttime => "STARTTIME",
            Self::Processor => "PROCESSOR",
            Self::MSize => "M_VIRT",
            Self::MResident => "M_RESIDENT",
            Self::StUid => "ST_UID",
            Self::PercentCpu => "PERCENT_CPU",
            Self::PercentMem => "PERCENT_MEM",
            Self::User => "USER",
            Self::Time => "TIME",
            Self::Nlwp => "NLWP",
            Self::Tgid => "TGID",
            Self::PercentNormCpu => "PERCENT_NORM_CPU",
            Self::Elapsed => "ELAPSED",
            Self::SchedulerPolicy => "SCHEDULERPOLICY",
            Self::ProcComm => "COMM",
            Self::ProcExe => "EXE",
            Self::Cwd => "CWD",

            // Linux-specific fields
            #[cfg(target_os = "linux")]
            Self::Cminflt => "CMINFLT",
            #[cfg(target_os = "linux")]
            Self::Cmajflt => "CMAJFLT",
            #[cfg(target_os = "linux")]
            Self::Utime => "UTIME",
            #[cfg(target_os = "linux")]
            Self::Stime => "STIME",
            #[cfg(target_os = "linux")]
            Self::Cutime => "CUTIME",
            #[cfg(target_os = "linux")]
            Self::Cstime => "CSTIME",
            #[cfg(target_os = "linux")]
            Self::MShare => "M_SHARE",
            #[cfg(target_os = "linux")]
            Self::MText => "M_TRS",
            #[cfg(target_os = "linux")]
            Self::MData => "M_DRS",
            #[cfg(target_os = "linux")]
            Self::MLib => "M_LRS",
            #[cfg(target_os = "linux")]
            Self::Rchar => "RCHAR",
            #[cfg(target_os = "linux")]
            Self::Wchar => "WCHAR",
            #[cfg(target_os = "linux")]
            Self::Syscr => "SYSCR",
            #[cfg(target_os = "linux")]
            Self::Syscw => "SYSCW",
            #[cfg(target_os = "linux")]
            Self::Rbytes => "RBYTES",
            #[cfg(target_os = "linux")]
            Self::Wbytes => "WBYTES",
            #[cfg(target_os = "linux")]
            Self::Cnclwb => "CNCLWB",
            #[cfg(target_os = "linux")]
            Self::IOReadRate => "IO_READ_RATE",
            #[cfg(target_os = "linux")]
            Self::IOWriteRate => "IO_WRITE_RATE",
            #[cfg(target_os = "linux")]
            Self::IORate => "IO_RATE",
            #[cfg(target_os = "linux")]
            Self::CGroup => "CGROUP",
            #[cfg(target_os = "linux")]
            Self::Oom => "OOM",
            #[cfg(target_os = "linux")]
            Self::IOPriority => "IO_PRIORITY",
            #[cfg(target_os = "linux")]
            Self::PercentCpuDelay => "PERCENT_CPU_DELAY",
            #[cfg(target_os = "linux")]
            Self::PercentIODelay => "PERCENT_IO_DELAY",
            #[cfg(target_os = "linux")]
            Self::PercentSwapDelay => "PERCENT_SWAP_DELAY",
            #[cfg(target_os = "linux")]
            Self::MPss => "M_PSS",
            #[cfg(target_os = "linux")]
            Self::MSwap => "M_SWAP",
            #[cfg(target_os = "linux")]
            Self::MPsswp => "M_PSSWP",
            #[cfg(target_os = "linux")]
            Self::Ctxt => "CTXT",
            #[cfg(target_os = "linux")]
            Self::SecAttr => "SECATTR",
            #[cfg(target_os = "linux")]
            Self::AutogroupId => "AUTOGROUP_ID",
            #[cfg(target_os = "linux")]
            Self::AutogroupNice => "AUTOGROUP_NICE",
            #[cfg(target_os = "linux")]
            Self::CCGroup => "CCGROUP",
            #[cfg(target_os = "linux")]
            Self::Container => "CONTAINER",
            #[cfg(target_os = "linux")]
            Self::MPriv => "M_PRIV",
            #[cfg(target_os = "linux")]
            Self::GpuTime => "GPU_TIME",
            #[cfg(target_os = "linux")]
            Self::GpuPercent => "GPU_PERCENT",
            #[cfg(target_os = "linux")]
            Self::IsContainer => "ISCONTAINER",

            // macOS-specific fields
            #[cfg(target_os = "macos")]
            Self::Translated => "TRANSLATED",
        }
    }

    /// Get the base title (without padding) for dynamic-width columns
    /// This is used by FieldWidths to create properly padded titles
    pub fn base_title(self) -> &'static str {
        match self {
            // PID columns - base title without padding
            Self::Pid => "PID",
            Self::Ppid => "PPID",
            Self::Pgrp => "PGRP",
            Self::Session => "SID",
            Self::Tpgid => "TPGID",
            Self::Tgid => "TGID",
            // UID column
            Self::StUid => "UID",
            // Auto-width columns
            Self::PercentCpu => "CPU%",
            Self::PercentNormCpu => "NCPU%",
            // All other fields use their regular title
            _ => self.title(),
        }
    }

    /// Get the title (column header) for a process field
    /// NOTE: For dynamic-width columns (PID, UID, PERCENT_CPU, etc.),
    /// use FieldWidths::get_title() instead for proper padding.
    pub fn title(self) -> &'static str {
        match self {
            // Common fields
            // PID columns use 5 digits + 1 space = 6 chars (matching C htop's ROW_MIN_PID_DIGITS=5)
            Self::Pid => "  PID ",
            Self::Command => "Command ",
            Self::State => "S ",
            Self::Ppid => " PPID ",
            Self::Pgrp => " PGRP ",
            Self::Session => "  SID ",
            Self::Tty => "TTY      ",
            Self::Tpgid => "TPGID ",
            Self::Minflt => "     MINFLT ",
            Self::Majflt => "     MAJFLT ",
            Self::Priority => "PRI ",
            Self::Nice => " NI ",
            Self::Starttime => "START ",
            Self::Processor => "CPU ",
            Self::MSize => " VIRT ",
            Self::MResident => "  RES ",
            Self::StUid => "  UID ",
            Self::PercentCpu => " CPU%",
            Self::PercentMem => "MEM% ",
            Self::User => "USER       ",
            Self::Time => "  TIME+  ",
            Self::Nlwp => "NLWP ",
            Self::Tgid => " TGID ",
            Self::PercentNormCpu => "NCPU%",
            Self::Elapsed => "ELAPSED  ",
            Self::SchedulerPolicy => "SCHED ",
            Self::ProcComm => "COMM            ",
            Self::ProcExe => "EXE             ",
            Self::Cwd => "CWD                       ",

            // Linux-specific fields
            #[cfg(target_os = "linux")]
            Self::Cminflt => "    CMINFLT ",
            #[cfg(target_os = "linux")]
            Self::Cmajflt => "    CMAJFLT ",
            #[cfg(target_os = "linux")]
            Self::Utime => " UTIME+  ",
            #[cfg(target_os = "linux")]
            Self::Stime => " STIME+  ",
            #[cfg(target_os = "linux")]
            Self::Cutime => " CUTIME+ ",
            #[cfg(target_os = "linux")]
            Self::Cstime => " CSTIME+ ",
            #[cfg(target_os = "linux")]
            Self::MShare => "  SHR ",
            #[cfg(target_os = "linux")]
            Self::MText => " CODE ",
            #[cfg(target_os = "linux")]
            Self::MData => " DATA ",
            #[cfg(target_os = "linux")]
            Self::MLib => "  LIB ",
            #[cfg(target_os = "linux")]
            Self::Rchar => "RCHAR ",
            #[cfg(target_os = "linux")]
            Self::Wchar => "WCHAR ",
            #[cfg(target_os = "linux")]
            Self::Syscr => "  READ_SYSC ",
            #[cfg(target_os = "linux")]
            Self::Syscw => " WRITE_SYSC ",
            #[cfg(target_os = "linux")]
            Self::Rbytes => " IO_R ",
            #[cfg(target_os = "linux")]
            Self::Wbytes => " IO_W ",
            #[cfg(target_os = "linux")]
            Self::Cnclwb => " IO_C ",
            #[cfg(target_os = "linux")]
            Self::IOReadRate => "  DISK READ ",
            #[cfg(target_os = "linux")]
            Self::IOWriteRate => " DISK WRITE ",
            #[cfg(target_os = "linux")]
            Self::IORate => "   DISK R/W ",
            #[cfg(target_os = "linux")]
            Self::CGroup => "CGROUP (raw)",
            #[cfg(target_os = "linux")]
            Self::Oom => " OOM ",
            #[cfg(target_os = "linux")]
            Self::IOPriority => "IO ",
            #[cfg(target_os = "linux")]
            Self::PercentCpuDelay => "CPUD% ",
            #[cfg(target_os = "linux")]
            Self::PercentIODelay => " IOD% ",
            #[cfg(target_os = "linux")]
            Self::PercentSwapDelay => "SWPD% ",
            #[cfg(target_os = "linux")]
            Self::MPss => "  PSS ",
            #[cfg(target_os = "linux")]
            Self::MSwap => " SWAP ",
            #[cfg(target_os = "linux")]
            Self::MPsswp => " PSSWP ",
            #[cfg(target_os = "linux")]
            Self::Ctxt => " CTXT ",
            #[cfg(target_os = "linux")]
            Self::SecAttr => "Security Attribute",
            #[cfg(target_os = "linux")]
            Self::AutogroupId => "AGRP",
            #[cfg(target_os = "linux")]
            Self::AutogroupNice => " ANI",
            #[cfg(target_os = "linux")]
            Self::CCGroup => "CGROUP (compressed)",
            #[cfg(target_os = "linux")]
            Self::Container => "CONTAINER",
            #[cfg(target_os = "linux")]
            Self::MPriv => " PRIV ",
            #[cfg(target_os = "linux")]
            Self::GpuTime => "GPU_TIME ",
            #[cfg(target_os = "linux")]
            Self::GpuPercent => " GPU% ",
            #[cfg(target_os = "linux")]
            Self::IsContainer => "CONT ",

            // macOS-specific fields
            #[cfg(target_os = "macos")]
            Self::Translated => "T ",
        }
    }

    /// Get the description for a process field
    pub fn description(self) -> &'static str {
        match self {
            // Common fields
            Self::Pid => "Process/thread ID",
            Self::Command => "Command line (insert as last column only)",
            Self::State => {
                "Process state (S sleeping, R running, D disk, Z zombie, T traced, W paging)"
            }
            Self::Ppid => "Parent process ID",
            Self::Pgrp => "Process group ID",
            Self::Session => "Process's session ID",
            Self::Tty => "Controlling terminal",
            Self::Tpgid => "Process ID of the fg process group of the controlling terminal",
            Self::Minflt => {
                "Number of minor faults which have not required loading a memory page from disk"
            }
            Self::Majflt => {
                "Number of major faults which have required loading a memory page from disk"
            }
            Self::Priority => "Kernel's internal priority for the process",
            Self::Nice => {
                "Nice value (the higher the value, the more it lets other processes take priority)"
            }
            Self::Starttime => "Time the process was started",
            Self::Processor => "Id of the CPU the process last executed on",
            Self::MSize => "Total program size in virtual memory",
            Self::MResident => {
                "Resident set size, size of the text and data sections, plus stack usage"
            }
            Self::StUid => "User ID of the process owner",
            Self::PercentCpu => "Percentage of the CPU time the process used in the last sampling",
            Self::PercentMem => {
                "Percentage of the memory the process is using, based on resident memory size"
            }
            Self::User => "Username of the process owner (or user ID if name cannot be determined)",
            Self::Time => "Total time the process has spent in user and system time",
            Self::Nlwp => "Number of threads in the process",
            Self::Tgid => "Thread group ID (i.e. process ID)",
            Self::PercentNormCpu => {
                "Normalized percentage of the CPU time the process used in the last sampling (normalized by cpu count)"
            }
            Self::Elapsed => "Time since the process was started",
            Self::SchedulerPolicy => "Current scheduling policy of the process",
            Self::ProcComm => "comm string of the process from /proc/[pid]/comm",
            Self::ProcExe => "Basename of exe of the process from /proc/[pid]/exe",
            Self::Cwd => "The current working directory of the process",

            // Linux-specific fields
            #[cfg(target_os = "linux")]
            Self::Cminflt => "Children processes' minor faults",
            #[cfg(target_os = "linux")]
            Self::Cmajflt => "Children processes' major faults",
            #[cfg(target_os = "linux")]
            Self::Utime => "User CPU time - time the process spent executing in user mode",
            #[cfg(target_os = "linux")]
            Self::Stime => {
                "System CPU time - time the kernel spent running system calls for this process"
            }
            #[cfg(target_os = "linux")]
            Self::Cutime => "Children processes' user CPU time",
            #[cfg(target_os = "linux")]
            Self::Cstime => "Children processes' system CPU time",
            #[cfg(target_os = "linux")]
            Self::MShare => "Size of the process's shared pages",
            #[cfg(target_os = "linux")]
            Self::MText => "Size of the .text segment of the process (CODE)",
            #[cfg(target_os = "linux")]
            Self::MData => "Size of the .data segment plus stack usage of the process (DATA)",
            #[cfg(target_os = "linux")]
            Self::MLib => "The library size of the process (calculated from memory maps)",
            #[cfg(target_os = "linux")]
            Self::Rchar => "Number of bytes the process has read",
            #[cfg(target_os = "linux")]
            Self::Wchar => "Number of bytes the process has written",
            #[cfg(target_os = "linux")]
            Self::Syscr => "Number of read(2) syscalls for the process",
            #[cfg(target_os = "linux")]
            Self::Syscw => "Number of write(2) syscalls for the process",
            #[cfg(target_os = "linux")]
            Self::Rbytes => "Bytes of read(2) I/O for the process",
            #[cfg(target_os = "linux")]
            Self::Wbytes => "Bytes of write(2) I/O for the process",
            #[cfg(target_os = "linux")]
            Self::Cnclwb => "Bytes of cancelled write(2) I/O",
            #[cfg(target_os = "linux")]
            Self::IOReadRate => "The I/O rate of read(2) in bytes per second for the process",
            #[cfg(target_os = "linux")]
            Self::IOWriteRate => "The I/O rate of write(2) in bytes per second for the process",
            #[cfg(target_os = "linux")]
            Self::IORate => "Total I/O rate in bytes per second",
            #[cfg(target_os = "linux")]
            Self::CGroup => "Which cgroup the process is in",
            #[cfg(target_os = "linux")]
            Self::Oom => "OOM (Out-of-Memory) killer score",
            #[cfg(target_os = "linux")]
            Self::IOPriority => "I/O priority",
            #[cfg(target_os = "linux")]
            Self::PercentCpuDelay => "CPU delay %",
            #[cfg(target_os = "linux")]
            Self::PercentIODelay => "Block I/O delay %",
            #[cfg(target_os = "linux")]
            Self::PercentSwapDelay => "Swapin delay %",
            #[cfg(target_os = "linux")]
            Self::MPss => {
                "proportional set size, same as M_RESIDENT but each page is divided by the number of processes sharing it"
            }
            #[cfg(target_os = "linux")]
            Self::MSwap => "Size of the process's swapped pages",
            #[cfg(target_os = "linux")]
            Self::MPsswp => {
                "shows proportional swap share of this mapping, unlike \"Swap\", this does not take into account swapped out page of underlying shmem objects"
            }
            #[cfg(target_os = "linux")]
            Self::Ctxt => {
                "Context switches (incremental sum of voluntary_ctxt_switches and nonvoluntary_ctxt_switches)"
            }
            #[cfg(target_os = "linux")]
            Self::SecAttr => "Security attribute of the process (e.g. SELinux or AppArmor)",
            #[cfg(target_os = "linux")]
            Self::AutogroupId => "The autogroup identifier of the process",
            #[cfg(target_os = "linux")]
            Self::AutogroupNice => {
                "Nice value (the higher the value, the more other processes take priority) associated with the process autogroup"
            }
            #[cfg(target_os = "linux")]
            Self::CCGroup => "Which cgroup the process is in (condensed to essentials)",
            #[cfg(target_os = "linux")]
            Self::Container => "Name of the container the process is in (guessed by heuristics)",
            #[cfg(target_os = "linux")]
            Self::MPriv => {
                "The private memory size of the process - resident set size minus shared memory"
            }
            #[cfg(target_os = "linux")]
            Self::GpuTime => "Total GPU time",
            #[cfg(target_os = "linux")]
            Self::GpuPercent => "Percentage of the GPU time the process used in the last sampling",
            #[cfg(target_os = "linux")]
            Self::IsContainer => "Whether the process is running inside a child container",

            // macOS-specific fields
            #[cfg(target_os = "macos")]
            Self::Translated => "Translation info (T translated, N native)",
        }
    }

    /// Get the scan flags required for this process field.
    /// These flags indicate which expensive /proc reads are needed.
    #[cfg(target_os = "linux")]
    pub fn flags(self) -> ScanFlags {
        match self {
            // IO fields require reading /proc/[pid]/io
            Self::Rchar
            | Self::Wchar
            | Self::Syscr
            | Self::Syscw
            | Self::Rbytes
            | Self::Wbytes
            | Self::Cnclwb
            | Self::IOReadRate
            | Self::IOWriteRate
            | Self::IORate => ScanFlags::IO,

            // CWD field requires reading /proc/[pid]/cwd
            Self::Cwd => ScanFlags::CWD,

            // Scheduler policy requires sched_getscheduler syscall
            Self::SchedulerPolicy => ScanFlags::SCHED_POLICY,

            // IO Priority requires ioprio_get syscall
            Self::IOPriority => ScanFlags::IO_PRIORITY,

            // CGroup fields require reading /proc/[pid]/cgroup
            Self::CGroup | Self::CCGroup | Self::Container => ScanFlags::CGROUP,

            // OOM score requires reading /proc/[pid]/oom_score
            Self::Oom => ScanFlags::OOM,

            // Delay accounting fields require netlink
            Self::PercentCpuDelay | Self::PercentIODelay | Self::PercentSwapDelay => {
                ScanFlags::DELAY_ACCT
            }

            // SMAPS fields require reading /proc/[pid]/smaps_rollup
            Self::MPss | Self::MSwap | Self::MPsswp => ScanFlags::SMAPS,

            // Context switches require reading /proc/[pid]/status
            Self::Ctxt => ScanFlags::CTXT,

            // Security attributes require reading /proc/[pid]/attr/current
            Self::SecAttr => ScanFlags::SEC_ATTR,

            // Autogroup fields require reading /proc/[pid]/autogroup
            Self::AutogroupId | Self::AutogroupNice => ScanFlags::AUTOGROUP,

            // LRS (library size) requires reading /proc/[pid]/maps
            Self::MLib => ScanFlags::LRS_FIX,

            // Container detection uses cgroup info
            Self::IsContainer => ScanFlags::CONTAINER,

            // GPU fields require reading GPU-specific data
            Self::GpuTime | Self::GpuPercent => ScanFlags::GPU,

            // All other fields have no special flags (cheap to read)
            _ => ScanFlags::empty(),
        }
    }

    /// Create a process field from a name string
    pub fn from_name(name: &str) -> Option<Self> {
        let name_upper = name.to_uppercase();
        match name_upper.as_str() {
            // Common fields
            "PID" => Some(Self::Pid),
            "COMMAND" => Some(Self::Command),
            "S" | "STATE" => Some(Self::State),
            "PPID" => Some(Self::Ppid),
            "PGRP" => Some(Self::Pgrp),
            "SID" | "SESSION" => Some(Self::Session),
            "TTY" => Some(Self::Tty),
            "TPGID" => Some(Self::Tpgid),
            "MINFLT" => Some(Self::Minflt),
            "MAJFLT" => Some(Self::Majflt),
            "PRI" | "PRIORITY" => Some(Self::Priority),
            "NI" | "NICE" => Some(Self::Nice),
            "START" | "STARTTIME" => Some(Self::Starttime),
            "CPU" | "PROCESSOR" => Some(Self::Processor),
            "VIRT" | "M_VIRT" => Some(Self::MSize),
            "RES" | "M_RESIDENT" => Some(Self::MResident),
            "UID" | "ST_UID" => Some(Self::StUid),
            "CPU%" | "PERCENT_CPU" => Some(Self::PercentCpu),
            "MEM%" | "PERCENT_MEM" => Some(Self::PercentMem),
            "USER" => Some(Self::User),
            "TIME" | "TIME+" => Some(Self::Time),
            "NLWP" => Some(Self::Nlwp),
            "TGID" => Some(Self::Tgid),
            "NCPU%" | "PERCENT_NORM_CPU" => Some(Self::PercentNormCpu),
            "ELAPSED" => Some(Self::Elapsed),
            "SCHED" | "SCHEDULERPOLICY" => Some(Self::SchedulerPolicy),
            "COMM" => Some(Self::ProcComm),
            "EXE" => Some(Self::ProcExe),
            "CWD" => Some(Self::Cwd),

            // Linux-specific fields
            #[cfg(target_os = "linux")]
            "CMINFLT" => Some(Self::Cminflt),
            #[cfg(target_os = "linux")]
            "CMAJFLT" => Some(Self::Cmajflt),
            #[cfg(target_os = "linux")]
            "UTIME" => Some(Self::Utime),
            #[cfg(target_os = "linux")]
            "STIME" => Some(Self::Stime),
            #[cfg(target_os = "linux")]
            "CUTIME" => Some(Self::Cutime),
            #[cfg(target_os = "linux")]
            "CSTIME" => Some(Self::Cstime),
            #[cfg(target_os = "linux")]
            "SHR" | "M_SHARE" => Some(Self::MShare),
            #[cfg(target_os = "linux")]
            "CODE" | "M_TRS" => Some(Self::MText),
            #[cfg(target_os = "linux")]
            "DATA" | "M_DRS" => Some(Self::MData),
            #[cfg(target_os = "linux")]
            "LIB" | "M_LRS" => Some(Self::MLib),
            #[cfg(target_os = "linux")]
            "RCHAR" => Some(Self::Rchar),
            #[cfg(target_os = "linux")]
            "WCHAR" => Some(Self::Wchar),
            #[cfg(target_os = "linux")]
            "SYSCR" | "READ_SYSC" => Some(Self::Syscr),
            #[cfg(target_os = "linux")]
            "SYSCW" | "WRITE_SYSC" => Some(Self::Syscw),
            #[cfg(target_os = "linux")]
            "RBYTES" | "IO_R" => Some(Self::Rbytes),
            #[cfg(target_os = "linux")]
            "WBYTES" | "IO_W" => Some(Self::Wbytes),
            #[cfg(target_os = "linux")]
            "CNCLWB" | "IO_C" => Some(Self::Cnclwb),
            #[cfg(target_os = "linux")]
            "IO_READ_RATE" | "DISK_READ" => Some(Self::IOReadRate),
            #[cfg(target_os = "linux")]
            "IO_WRITE_RATE" | "DISK_WRITE" => Some(Self::IOWriteRate),
            #[cfg(target_os = "linux")]
            "IO_RATE" | "DISK_R/W" => Some(Self::IORate),
            #[cfg(target_os = "linux")]
            "CGROUP" => Some(Self::CGroup),
            #[cfg(target_os = "linux")]
            "OOM" => Some(Self::Oom),
            #[cfg(target_os = "linux")]
            "IO" | "IO_PRIORITY" => Some(Self::IOPriority),
            #[cfg(target_os = "linux")]
            "CPUD%" | "PERCENT_CPU_DELAY" => Some(Self::PercentCpuDelay),
            #[cfg(target_os = "linux")]
            "IOD%" | "PERCENT_IO_DELAY" => Some(Self::PercentIODelay),
            #[cfg(target_os = "linux")]
            "SWPD%" | "PERCENT_SWAP_DELAY" => Some(Self::PercentSwapDelay),
            #[cfg(target_os = "linux")]
            "PSS" | "M_PSS" => Some(Self::MPss),
            #[cfg(target_os = "linux")]
            "SWAP" | "M_SWAP" => Some(Self::MSwap),
            #[cfg(target_os = "linux")]
            "PSSWP" | "M_PSSWP" => Some(Self::MPsswp),
            #[cfg(target_os = "linux")]
            "CTXT" => Some(Self::Ctxt),
            #[cfg(target_os = "linux")]
            "SECATTR" => Some(Self::SecAttr),
            #[cfg(target_os = "linux")]
            "AGRP" | "AUTOGROUP_ID" => Some(Self::AutogroupId),
            #[cfg(target_os = "linux")]
            "ANI" | "AUTOGROUP_NICE" => Some(Self::AutogroupNice),
            #[cfg(target_os = "linux")]
            "CCGROUP" => Some(Self::CCGroup),
            #[cfg(target_os = "linux")]
            "CONTAINER" => Some(Self::Container),
            #[cfg(target_os = "linux")]
            "PRIV" | "M_PRIV" => Some(Self::MPriv),
            #[cfg(target_os = "linux")]
            "GPU_TIME" => Some(Self::GpuTime),
            #[cfg(target_os = "linux")]
            "GPU%" | "GPU_PERCENT" => Some(Self::GpuPercent),
            #[cfg(target_os = "linux")]
            "CONT" | "ISCONTAINER" => Some(Self::IsContainer),

            // macOS-specific fields
            #[cfg(target_os = "macos")]
            "T" | "TRANSLATED" => Some(Self::Translated),

            _ => None,
        }
    }

    /// Should this field sort in descending order by default?
    pub fn default_sort_desc(self) -> bool {
        match self {
            // Common fields that sort descending
            Self::PercentCpu
            | Self::PercentMem
            | Self::MSize
            | Self::MResident
            | Self::Time
            | Self::Minflt
            | Self::Majflt
            | Self::Nlwp
            | Self::PercentNormCpu => true,

            // Linux-specific fields that sort descending
            #[cfg(target_os = "linux")]
            Self::Cminflt
            | Self::Cmajflt
            | Self::Utime
            | Self::Stime
            | Self::Cutime
            | Self::Cstime
            | Self::MShare
            | Self::MText
            | Self::MData
            | Self::MLib
            | Self::Rchar
            | Self::Wchar
            | Self::Syscr
            | Self::Syscw
            | Self::Rbytes
            | Self::Wbytes
            | Self::Cnclwb
            | Self::IOReadRate
            | Self::IOWriteRate
            | Self::IORate
            | Self::Oom
            | Self::PercentCpuDelay
            | Self::PercentIODelay
            | Self::PercentSwapDelay
            | Self::MPss
            | Self::MSwap
            | Self::MPsswp
            | Self::Ctxt
            | Self::MPriv
            | Self::GpuTime
            | Self::GpuPercent => true,

            _ => false,
        }
    }

    /// Check if this field is a PID column (should use PID width formatting)
    pub fn is_pid_column(self) -> bool {
        matches!(
            self,
            Self::Pid | Self::Ppid | Self::Pgrp | Self::Session | Self::Tpgid | Self::Tgid
        )
    }

    /// Create a ProcessField from its numeric ID (matches C htop field IDs)
    pub fn from_id(id: u32) -> Option<Self> {
        match id {
            // Common fields
            1 => Some(Self::Command),
            2 => Some(Self::State),
            3 => Some(Self::Ppid),
            4 => Some(Self::Pgrp),
            5 => Some(Self::Session),
            6 => Some(Self::Tty),
            7 => Some(Self::Tpgid),
            9 => Some(Self::Minflt),
            10 => Some(Self::Majflt),
            18 => Some(Self::Priority),
            19 => Some(Self::Nice),
            21 => Some(Self::Starttime),
            38 => Some(Self::Processor),
            39 => Some(Self::MSize),
            40 => Some(Self::MResident),
            46 => Some(Self::StUid),
            47 => Some(Self::PercentCpu),
            48 => Some(Self::PercentMem),
            49 => Some(Self::User),
            50 => Some(Self::Time),
            51 => Some(Self::Nlwp),
            52 => Some(Self::Tgid),
            53 => Some(Self::PercentNormCpu),
            54 => Some(Self::Elapsed),
            55 => Some(Self::SchedulerPolicy),
            124 => Some(Self::ProcComm),
            125 => Some(Self::ProcExe),
            126 => Some(Self::Cwd),

            // Linux-specific fields
            #[cfg(target_os = "linux")]
            11 => Some(Self::Cminflt),
            #[cfg(target_os = "linux")]
            13 => Some(Self::Cmajflt),
            #[cfg(target_os = "linux")]
            14 => Some(Self::Utime),
            #[cfg(target_os = "linux")]
            15 => Some(Self::Stime),
            #[cfg(target_os = "linux")]
            16 => Some(Self::Cutime),
            #[cfg(target_os = "linux")]
            17 => Some(Self::Cstime),
            #[cfg(target_os = "linux")]
            41 => Some(Self::MShare),
            #[cfg(target_os = "linux")]
            42 => Some(Self::MText),
            #[cfg(target_os = "linux")]
            43 => Some(Self::MData),
            #[cfg(target_os = "linux")]
            44 => Some(Self::MLib),
            #[cfg(target_os = "linux")]
            103 => Some(Self::Rchar),
            #[cfg(target_os = "linux")]
            104 => Some(Self::Wchar),
            #[cfg(target_os = "linux")]
            105 => Some(Self::Syscr),
            #[cfg(target_os = "linux")]
            106 => Some(Self::Syscw),
            #[cfg(target_os = "linux")]
            107 => Some(Self::Rbytes),
            #[cfg(target_os = "linux")]
            108 => Some(Self::Wbytes),
            #[cfg(target_os = "linux")]
            109 => Some(Self::Cnclwb),
            #[cfg(target_os = "linux")]
            110 => Some(Self::IOReadRate),
            #[cfg(target_os = "linux")]
            111 => Some(Self::IOWriteRate),
            #[cfg(target_os = "linux")]
            112 => Some(Self::IORate),
            #[cfg(target_os = "linux")]
            113 => Some(Self::CGroup),
            #[cfg(target_os = "linux")]
            114 => Some(Self::Oom),
            #[cfg(target_os = "linux")]
            115 => Some(Self::IOPriority),
            #[cfg(target_os = "linux")]
            116 => Some(Self::PercentCpuDelay),
            #[cfg(target_os = "linux")]
            117 => Some(Self::PercentIODelay),
            #[cfg(target_os = "linux")]
            118 => Some(Self::PercentSwapDelay),
            #[cfg(target_os = "linux")]
            119 => Some(Self::MPss),
            #[cfg(target_os = "linux")]
            120 => Some(Self::MSwap),
            #[cfg(target_os = "linux")]
            121 => Some(Self::MPsswp),
            #[cfg(target_os = "linux")]
            122 => Some(Self::Ctxt),
            #[cfg(target_os = "linux")]
            123 => Some(Self::SecAttr),
            #[cfg(target_os = "linux")]
            127 => Some(Self::AutogroupId),
            #[cfg(target_os = "linux")]
            128 => Some(Self::AutogroupNice),
            #[cfg(target_os = "linux")]
            129 => Some(Self::CCGroup),
            #[cfg(target_os = "linux")]
            130 => Some(Self::Container),
            #[cfg(target_os = "linux")]
            131 => Some(Self::MPriv),
            #[cfg(target_os = "linux")]
            132 => Some(Self::GpuTime),
            #[cfg(target_os = "linux")]
            133 => Some(Self::GpuPercent),
            #[cfg(target_os = "linux")]
            134 => Some(Self::IsContainer),

            // macOS-specific fields
            #[cfg(target_os = "macos")]
            100 => Some(Self::Translated),

            _ => None,
        }
    }

    /// Get the numeric ID of this field (matches C htop field IDs)
    pub fn to_id(self) -> u32 {
        match self {
            // Common fields
            Self::Pid => 0, // 0 is special (terminator)
            Self::Command => 1,
            Self::State => 2,
            Self::Ppid => 3,
            Self::Pgrp => 4,
            Self::Session => 5,
            Self::Tty => 6,
            Self::Tpgid => 7,
            Self::Minflt => 9,
            Self::Majflt => 10,
            Self::Priority => 18,
            Self::Nice => 19,
            Self::Starttime => 21,
            Self::Processor => 38,
            Self::MSize => 39,
            Self::MResident => 40,
            Self::StUid => 46,
            Self::PercentCpu => 47,
            Self::PercentMem => 48,
            Self::User => 49,
            Self::Time => 50,
            Self::Nlwp => 51,
            Self::Tgid => 52,
            Self::PercentNormCpu => 53,
            Self::Elapsed => 54,
            Self::SchedulerPolicy => 55,
            Self::ProcComm => 124,
            Self::ProcExe => 125,
            Self::Cwd => 126,

            // Linux-specific fields
            #[cfg(target_os = "linux")]
            Self::Cminflt => 11,
            #[cfg(target_os = "linux")]
            Self::Cmajflt => 13,
            #[cfg(target_os = "linux")]
            Self::Utime => 14,
            #[cfg(target_os = "linux")]
            Self::Stime => 15,
            #[cfg(target_os = "linux")]
            Self::Cutime => 16,
            #[cfg(target_os = "linux")]
            Self::Cstime => 17,
            #[cfg(target_os = "linux")]
            Self::MShare => 41,
            #[cfg(target_os = "linux")]
            Self::MText => 42,
            #[cfg(target_os = "linux")]
            Self::MData => 43,
            #[cfg(target_os = "linux")]
            Self::MLib => 44,
            #[cfg(target_os = "linux")]
            Self::Rchar => 103,
            #[cfg(target_os = "linux")]
            Self::Wchar => 104,
            #[cfg(target_os = "linux")]
            Self::Syscr => 105,
            #[cfg(target_os = "linux")]
            Self::Syscw => 106,
            #[cfg(target_os = "linux")]
            Self::Rbytes => 107,
            #[cfg(target_os = "linux")]
            Self::Wbytes => 108,
            #[cfg(target_os = "linux")]
            Self::Cnclwb => 109,
            #[cfg(target_os = "linux")]
            Self::IOReadRate => 110,
            #[cfg(target_os = "linux")]
            Self::IOWriteRate => 111,
            #[cfg(target_os = "linux")]
            Self::IORate => 112,
            #[cfg(target_os = "linux")]
            Self::CGroup => 113,
            #[cfg(target_os = "linux")]
            Self::Oom => 114,
            #[cfg(target_os = "linux")]
            Self::IOPriority => 115,
            #[cfg(target_os = "linux")]
            Self::PercentCpuDelay => 116,
            #[cfg(target_os = "linux")]
            Self::PercentIODelay => 117,
            #[cfg(target_os = "linux")]
            Self::PercentSwapDelay => 118,
            #[cfg(target_os = "linux")]
            Self::MPss => 119,
            #[cfg(target_os = "linux")]
            Self::MSwap => 120,
            #[cfg(target_os = "linux")]
            Self::MPsswp => 121,
            #[cfg(target_os = "linux")]
            Self::Ctxt => 122,
            #[cfg(target_os = "linux")]
            Self::SecAttr => 123,
            #[cfg(target_os = "linux")]
            Self::AutogroupId => 127,
            #[cfg(target_os = "linux")]
            Self::AutogroupNice => 128,
            #[cfg(target_os = "linux")]
            Self::CCGroup => 129,
            #[cfg(target_os = "linux")]
            Self::Container => 130,
            #[cfg(target_os = "linux")]
            Self::MPriv => 131,
            #[cfg(target_os = "linux")]
            Self::GpuTime => 132,
            #[cfg(target_os = "linux")]
            Self::GpuPercent => 133,
            #[cfg(target_os = "linux")]
            Self::IsContainer => 134,

            // macOS-specific fields
            #[cfg(target_os = "macos")]
            Self::Translated => 100,
        }
    }
}

/// Command line highlight flags - matches C htop's CMDLINE_HIGHLIGHT_FLAG_* constants
pub mod highlight_flags {
    pub const SEPARATOR: u32 = 0x0000_0001;
    pub const BASENAME: u32 = 0x0000_0002;
    pub const COMM: u32 = 0x0000_0004;
    pub const DELETED: u32 = 0x0000_0008;
    pub const PREFIXDIR: u32 = 0x0000_0010;
}

/// Command line highlight information
#[derive(Debug, Clone, Default)]
pub struct CmdlineHighlight {
    pub offset: usize,
    pub length: usize,
    pub attr: u32,
    pub flags: u32,
}

/// Merged command string with highlight information
#[derive(Debug, Clone, Default)]
pub struct MergedCommand {
    /// Fingerprint of the inputs `str_value` was last built from, so the
    /// string is only rebuilt when the command line, paths or settings change
    pub input_hash: u64,
    pub str_value: Option<String>,
    pub highlights: Vec<CmdlineHighlight>,
}

/// Order two real numbers with NaN (unknown) lowest, so rows that could not
/// be read sort after real values in a descending list (C htop's
/// compareRealNumbers). A total order, as sorting requires.
fn compare_real(a: f64, b: f64) -> Ordering {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => a.total_cmp(&b),
    }
}

/// Order two counters where u64::MAX means unread, which sorts lowest
#[cfg(target_os = "linux")]
fn compare_counter(a: u64, b: u64) -> Ordering {
    let known = |v: u64| (v != u64::MAX).then_some(v);
    known(a).cmp(&known(b))
}

/// Order two optional strings with a missing one as empty
fn compare_text(a: &Option<String>, b: &Option<String>) -> Ordering {
    a.as_deref().unwrap_or("").cmp(b.as_deref().unwrap_or(""))
}

/// Represents a single process
#[derive(Debug, Clone)]
pub struct Process {
    // Basic identification
    pub pid: i32,
    pub ppid: i32,
    pub tgid: i32, // Thread group ID (equals PID for main process, main thread's PID for threads)
    pub pgrp: i32,
    pub session: i32,
    pub tpgid: i32,
    pub tty_nr: u64,
    pub tty_name: Option<String>,

    // User information
    pub uid: u32,
    pub user: Option<String>,

    // Process type flags
    pub is_kernel_thread: bool,
    pub is_userland_thread: bool,
    pub is_running_in_container: Tristate,
    pub elevated_priv: Tristate,

    // Command information
    pub cmdline: Option<String>,
    pub cmdline_basename_start: usize,
    pub cmdline_basename_end: usize,
    pub comm: Option<String>,
    pub exe: Option<String>,
    pub exe_basename_offset: usize,
    pub exe_deleted: bool,
    pub uses_deleted_lib: bool,
    pub last_deleted_lib_check_ms: u64, // Timestamp of last check (for throttling)
    pub cwd: Option<String>,

    // CPU information
    pub processor: i32,
    pub percent_cpu: f32,
    pub percent_mem: f32,

    // Scheduling
    pub priority: i64,
    pub nice: i64,
    pub scheduling_policy: i32,

    // Time information
    pub time: u64,            // in hundredths of a second
    pub starttime_ctime: i64, // epoch seconds
    pub starttime_show: String,

    // Linux-specific time fields (in hundredths of a second)
    // These are only populated on Linux
    pub utime: u64,  // User CPU time
    pub stime: u64,  // System CPU time
    pub cutime: u64, // Children's user CPU time
    pub cstime: u64, // Children's system CPU time

    // Linux-specific children's page fault counters
    pub cminflt: u64, // Children's minor page faults
    pub cmajflt: u64, // Children's major page faults

    // Memory information (in KB)
    pub m_virt: i64,
    pub m_resident: i64,
    pub m_share: i64,
    pub m_text: i64,
    pub m_lib: i64,
    pub m_data: i64,
    pub m_dirty: i64,

    // Fault counters
    pub minflt: u64,
    pub majflt: u64,

    // Process state
    pub state: ProcessState,
    pub nlwp: i64, // number of threads

    // Tree display state
    pub tree_depth: i32,
    pub indent: i32, // Indentation bits for tree drawing (negative = last child)
    pub show_children: bool,
    pub is_visible: bool,
    pub is_root: bool, // True if this is a root process in the tree

    // I/O statistics (from /proc/[pid]/io on Linux)
    pub io_rchar: u64,                 // Characters read (includes cached)
    pub io_wchar: u64,                 // Characters written (includes cached)
    pub io_syscr: u64,                 // Read syscalls
    pub io_syscw: u64,                 // Write syscalls
    pub io_read_bytes: u64,            // Bytes read from storage
    pub io_write_bytes: u64,           // Bytes written to storage
    pub io_cancelled_write_bytes: u64, // Cancelled write bytes
    pub io_rate_read_bps: f64,         // Read rate in bytes/sec
    pub io_rate_write_bps: f64,        // Write rate in bytes/sec

    // Delay accounting (Linux-specific, requires CONFIG_TASKSTATS)
    pub cpu_delay_percent: f32,    // CPU delay %
    pub blkio_delay_percent: f32,  // Block I/O delay %
    pub swapin_delay_percent: f32, // Swapin delay %

    // Context switches
    /// Context switches since the previous refresh (CTXT)
    pub ctxt_switches: u64,
    /// Context switches since the process started, for the next difference
    pub ctxt_total: u64,
    /// Monotonic time of the scans that last read CTXT and /proc/PID/io
    pub ctxt_scan_ms: u64,
    pub io_scan_ms: u64,

    // CGroup
    pub cgroup: Option<String>,
    pub cgroup_short: Option<String>,    // Compressed cgroup path
    pub container_short: Option<String>, // Container name (from cgroup heuristics)

    // OOM
    pub oom_score: i32,

    // IO Priority (Linux-specific, from ioprio_get syscall)
    pub io_priority: i32,

    // Memory (from /proc/[pid]/smaps_rollup on Linux)
    pub m_pss: i64,   // Proportional Set Size (KB)
    pub m_swap: i64,  // Swap usage (KB)
    pub m_psswp: i64, // Proportional swap share (KB)

    // Autogroup (from /proc/[pid]/autogroup on Linux)
    pub autogroup_id: i64,   // Autogroup ID (-1 = N/A)
    pub autogroup_nice: i32, // Autogroup nice value

    // macOS-specific
    pub translated: bool, // Running under Rosetta 2 translation

    // Security
    pub sec_attr: Option<String>,

    // For display
    pub merged_command: MergedCommand,

    // Update tracking
    pub updated: bool,
    pub was_shown: bool,
    pub seen_stamp_ms: u64, // monotonic timestamp when process was first seen
    pub tomb_stamp_ms: u64, // monotonic timestamp when process will be removed (0 = not tombed)

    // Tagging
    pub tagged: bool,
}

impl Process {
    /// Create a new process with the given PID
    pub fn new(pid: i32) -> Self {
        Self {
            pid,
            ppid: 0,
            tgid: pid, // Default to pid (main process); will be updated for threads
            pgrp: 0,
            session: 0,
            tpgid: 0,
            tty_nr: 0,
            tty_name: None,
            uid: 0,
            user: None,
            is_kernel_thread: false,
            is_userland_thread: false,
            is_running_in_container: Tristate::Initial,
            elevated_priv: Tristate::Initial,
            cmdline: None,
            cmdline_basename_start: 0,
            cmdline_basename_end: 0,
            comm: None,
            exe: None,
            exe_basename_offset: 0,
            exe_deleted: false,
            uses_deleted_lib: false,
            last_deleted_lib_check_ms: 0,
            cwd: None,
            processor: -1,
            percent_cpu: 0.0,
            percent_mem: 0.0,
            priority: 0,
            nice: 0,
            scheduling_policy: 0,
            time: 0,
            starttime_ctime: 0,
            starttime_show: String::new(),
            utime: 0,
            stime: 0,
            cutime: 0,
            cstime: 0,
            cminflt: 0,
            cmajflt: 0,
            m_virt: 0,
            m_resident: 0,
            m_share: 0,
            m_text: 0,
            m_lib: 0,
            m_data: 0,
            m_dirty: 0,
            minflt: 0,
            majflt: 0,
            state: ProcessState::Unknown,
            nlwp: 1,
            tree_depth: 0,
            indent: 0,
            show_children: true,
            is_visible: true,
            is_root: false,
            io_rchar: 0,
            io_wchar: 0,
            io_syscr: 0,
            io_syscw: 0,
            io_read_bytes: 0,
            io_write_bytes: 0,
            io_cancelled_write_bytes: 0,
            io_rate_read_bps: f64::NAN,
            io_rate_write_bps: f64::NAN,
            cpu_delay_percent: f32::NAN,
            blkio_delay_percent: f32::NAN,
            swapin_delay_percent: f32::NAN,
            ctxt_switches: 0,
            ctxt_total: 0,
            ctxt_scan_ms: 0,
            io_scan_ms: 0,
            cgroup: None,
            cgroup_short: None,
            container_short: None,
            oom_score: 0,
            io_priority: -1,  // -1 indicates not yet read
            m_pss: -1,        // -1 indicates not yet read
            m_swap: -1,       // -1 indicates not yet read
            m_psswp: -1,      // -1 indicates not yet read
            autogroup_id: -1, // -1 indicates not available
            autogroup_nice: 0,
            translated: false,
            sec_attr: None,
            merged_command: MergedCommand::default(),
            updated: false,
            was_shown: false,
            seen_stamp_ms: 0, // Will be set when process is added to Machine
            tomb_stamp_ms: 0, // 0 = not tombed
            tagged: false,
        }
    }

    /// Check if this process is "new" (recently appeared)
    /// A process is new if:
    /// 1. The initial scan/draw cycle is complete (initial_scan_done == true)
    /// 2. It has NOT been shown before (was_shown == false)
    /// 3. It was seen within highlight_delay_secs
    ///
    /// This prevents all processes from being highlighted as "new" on startup.
    pub fn is_new(
        &self,
        monotonic_ms: u64,
        highlight_delay_secs: i32,
        initial_scan_done: bool,
    ) -> bool {
        // Don't highlight anything as new until the initial scan/draw is complete
        if !initial_scan_done {
            return false;
        }
        // was_shown means the process has been displayed at least once
        // So if was_shown is true, this is not a "new" process anymore
        if self.was_shown {
            return false;
        }
        if monotonic_ms < self.seen_stamp_ms {
            return false;
        }
        monotonic_ms - self.seen_stamp_ms <= 1000 * highlight_delay_secs as u64
    }

    /// Check if this process is a "tomb" (about to be removed)
    /// A tombed process has a non-zero tomb_stamp_ms
    pub fn is_tomb(&self) -> bool {
        self.tomb_stamp_ms > 0
    }

    /// Check if this is any kind of thread
    pub fn is_thread(&self) -> bool {
        self.is_kernel_thread || self.is_userland_thread
    }

    /// Get the group or parent ID for sorting purposes
    /// This matches C htop's Row_getGroupOrParent():
    /// - For threads (tgid != pid): returns tgid (thread group leader's PID)
    /// - For main processes (tgid == pid): returns ppid (parent process)
    ///
    /// This causes threads to be grouped with their main process during sorting
    pub fn get_group_or_parent(&self) -> i32 {
        if self.tgid != self.pid {
            self.tgid
        } else {
            self.ppid
        }
    }

    /// Get the display command string
    pub fn get_command(&self) -> &str {
        if let Some(ref merged) = self.merged_command.str_value {
            merged.as_str()
        } else if let Some(ref cmdline) = self.cmdline {
            cmdline.as_str()
        } else if let Some(ref comm) = self.comm {
            comm.as_str()
        } else {
            "<unknown>"
        }
    }

    /// Get the command starting from the basename (basename + arguments)
    /// This is used when showProgramPath is false - matches C htop behavior
    /// which shows cmdline[cmdlineBasenameStart..] (not just the basename)
    pub fn get_command_from_basename(&self) -> &str {
        if let Some(cmdline) = self.cmdline.as_deref() {
            let (start, _) = self.cmdline_basename();
            if start < cmdline.len() {
                return &cmdline[start..];
            }
        }
        // Fallback to get_command behavior
        self.get_command()
    }

    /// Set the owner's username from the cache, keeping the existing string when unchanged
    pub fn update_user(&mut self, users_table: &mut crate::core::UsersTable) {
        let name = users_table.get_username(self.uid);
        if self.user.as_deref() != Some(name) {
            self.user = Some(name.to_string());
        }
    }

    /// Update the cmdline and compute basename indices
    /// This matches C htop's Process_updateCmdline behavior
    /// - cmdline: the full command line string
    /// - basename_end: position of end of first argument (before first space), or 0 to auto-detect
    pub fn update_cmdline(&mut self, cmdline: String, basename_end: usize) {
        let end = if basename_end == 0 {
            // Auto-detect: find first space or end of string
            cmdline.find(' ').unwrap_or(cmdline.len())
        } else {
            basename_end.min(cmdline.len())
        };

        // Compute basename_start by finding last '/' before end
        // This matches C htop's skipPotentialPath logic
        let start = if cmdline.starts_with('/') {
            Self::skip_potential_path(&cmdline, end)
        } else {
            0
        };

        self.cmdline_basename_start = start;
        self.cmdline_basename_end = end;
        self.cmdline = Some(cmdline);
    }

    /// Skip potential path prefix - find position after last '/' before end
    /// This matches C htop's skipPotentialPath function
    fn skip_potential_path(cmdline: &str, end: usize) -> usize {
        if !cmdline.starts_with('/') {
            return 0;
        }

        let bytes = cmdline.as_bytes();
        let mut slash = 0;
        let mut i = 1;

        while i < end && i < bytes.len() {
            let c = bytes[i];

            if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] != 0 {
                slash = i + 1;
                i += 1;
                continue;
            }

            // Space not preceded by backslash ends the search
            if c == b' ' && (i == 0 || bytes[i - 1] != b'\\') {
                return slash;
            }

            // Colon followed by space ends the search
            if c == b':' && i + 1 < bytes.len() && bytes[i + 1] == b' ' {
                return slash;
            }

            i += 1;
        }

        slash
    }

    /// Compare two processes by a specific field
    /// Private memory in KiB: resident less shared. The two are read at
    /// different moments, so shared can briefly exceed resident.
    pub fn m_priv(&self) -> i64 {
        (self.m_resident - self.m_share).max(0)
    }

    /// The process a row belongs to: a userland thread's parent, else itself
    pub fn thread_group(&self) -> i32 {
        if self.is_userland_thread {
            self.ppid
        } else {
            self.pid
        }
    }

    /// Whether the cgroup heuristics found a container
    pub fn is_in_container(&self) -> bool {
        self.container_short
            .as_deref()
            .is_some_and(|s| !s.is_empty() && s != "/")
    }

    /// Name for the COMM and EXE sorts when there is none, as C htop
    fn name_or_kthread<'a>(&self, name: Option<&'a str>) -> &'a str {
        name.unwrap_or(if self.is_kernel_thread { "KTHREAD" } else { "" })
    }

    /// The executable's file name, as the EXE column shows it (from the
    /// offset set_exe chose, as C htop)
    pub fn exe_basename(&self) -> Option<&str> {
        self.exe
            .as_deref()
            .map(|exe| exe.get(self.exe_basename_offset..).unwrap_or(exe))
    }

    /// Read plus write rate. A side that could not be read is left out;
    /// unknown (NaN) only when neither could, as C htop's totalIORate.
    #[cfg(target_os = "linux")]
    pub fn total_io_rate(&self) -> f64 {
        match (self.io_rate_read_bps, self.io_rate_write_bps) {
            (r, w) if r.is_nan() => w,
            (r, w) if w.is_nan() => r,
            (r, w) => r + w,
        }
    }

    /// Order by one column, as C htop's Process_compareByKey. Every column
    /// is listed so that a new one cannot silently sort by PID.
    pub fn compare_by_field(&self, other: &Self, field: ProcessField) -> Ordering {
        let (a, b) = (self, other);
        match field {
            ProcessField::Pid => a.pid.cmp(&b.pid),
            ProcessField::Ppid => a.ppid.cmp(&b.ppid),
            ProcessField::Pgrp => a.pgrp.cmp(&b.pgrp),
            ProcessField::Session => a.session.cmp(&b.session),
            ProcessField::Tpgid => a.tpgid.cmp(&b.tpgid),
            ProcessField::Tgid => a.thread_group().cmp(&b.thread_group()),
            ProcessField::User => a.user.cmp(&b.user),
            ProcessField::StUid => a.uid.cmp(&b.uid),
            ProcessField::State => (a.state as i32).cmp(&(b.state as i32)),
            ProcessField::Priority => a.priority.cmp(&b.priority),
            ProcessField::Nice => a.nice.cmp(&b.nice),
            ProcessField::Processor => a.processor.cmp(&b.processor),
            ProcessField::SchedulerPolicy => a.scheduling_policy.cmp(&b.scheduling_policy),
            ProcessField::Nlwp => a.nlwp.cmp(&b.nlwp),
            // NCPU% is CPU% scaled by one shared factor, so the same order
            ProcessField::PercentCpu | ProcessField::PercentNormCpu => {
                compare_real(a.percent_cpu.into(), b.percent_cpu.into())
            }
            // By resident size, as C htop: MEM% is that over a shared total
            ProcessField::PercentMem => a.m_resident.cmp(&b.m_resident),
            ProcessField::Time => a.time.cmp(&b.time),
            ProcessField::Starttime => a.starttime_ctime.cmp(&b.starttime_ctime),
            // Time running, the reverse of start time; an unknown start
            // (shown as N/A) sorts lowest
            ProcessField::Elapsed => {
                let running =
                    |p: &Self| (p.starttime_ctime > 0).then_some(Reverse(p.starttime_ctime));
                running(a).cmp(&running(b))
            }
            ProcessField::MSize => a.m_virt.cmp(&b.m_virt),
            ProcessField::MResident => a.m_resident.cmp(&b.m_resident),
            ProcessField::Minflt => a.minflt.cmp(&b.minflt),
            ProcessField::Majflt => a.majflt.cmp(&b.majflt),
            ProcessField::Command => a.get_command().cmp(b.get_command()),
            ProcessField::ProcComm => a
                .name_or_kthread(a.comm.as_deref())
                .cmp(b.name_or_kthread(b.comm.as_deref())),
            ProcessField::ProcExe => a
                .name_or_kthread(a.exe_basename())
                .cmp(b.name_or_kthread(b.exe_basename())),
            ProcessField::Cwd => compare_text(&a.cwd, &b.cwd),
            // No terminal sorts last
            ProcessField::Tty => {
                const NO_TTY: &str = "\x7F";
                let tty_a = a.tty_name.as_deref().unwrap_or(NO_TTY);
                tty_a.cmp(b.tty_name.as_deref().unwrap_or(NO_TTY))
            }

            #[cfg(target_os = "linux")]
            ProcessField::Cminflt => a.cminflt.cmp(&b.cminflt),
            #[cfg(target_os = "linux")]
            ProcessField::Cmajflt => a.cmajflt.cmp(&b.cmajflt),
            #[cfg(target_os = "linux")]
            ProcessField::Utime => a.utime.cmp(&b.utime),
            #[cfg(target_os = "linux")]
            ProcessField::Stime => a.stime.cmp(&b.stime),
            #[cfg(target_os = "linux")]
            ProcessField::Cutime => a.cutime.cmp(&b.cutime),
            #[cfg(target_os = "linux")]
            ProcessField::Cstime => a.cstime.cmp(&b.cstime),
            // Unread sizes are negative (or 0 for LIB) and sort lowest
            #[cfg(target_os = "linux")]
            ProcessField::MShare => a.m_share.cmp(&b.m_share),
            #[cfg(target_os = "linux")]
            ProcessField::MText => a.m_text.cmp(&b.m_text),
            #[cfg(target_os = "linux")]
            ProcessField::MData => a.m_data.cmp(&b.m_data),
            #[cfg(target_os = "linux")]
            ProcessField::MLib => a.m_lib.cmp(&b.m_lib),
            #[cfg(target_os = "linux")]
            ProcessField::MPriv => a.m_priv().cmp(&b.m_priv()),
            #[cfg(target_os = "linux")]
            ProcessField::MPss => a.m_pss.cmp(&b.m_pss),
            #[cfg(target_os = "linux")]
            ProcessField::MSwap => a.m_swap.cmp(&b.m_swap),
            #[cfg(target_os = "linux")]
            ProcessField::MPsswp => a.m_psswp.cmp(&b.m_psswp),
            #[cfg(target_os = "linux")]
            ProcessField::Rchar => compare_counter(a.io_rchar, b.io_rchar),
            #[cfg(target_os = "linux")]
            ProcessField::Wchar => compare_counter(a.io_wchar, b.io_wchar),
            #[cfg(target_os = "linux")]
            ProcessField::Syscr => compare_counter(a.io_syscr, b.io_syscr),
            #[cfg(target_os = "linux")]
            ProcessField::Syscw => compare_counter(a.io_syscw, b.io_syscw),
            #[cfg(target_os = "linux")]
            ProcessField::Rbytes => compare_counter(a.io_read_bytes, b.io_read_bytes),
            #[cfg(target_os = "linux")]
            ProcessField::Wbytes => compare_counter(a.io_write_bytes, b.io_write_bytes),
            #[cfg(target_os = "linux")]
            ProcessField::Cnclwb => {
                compare_counter(a.io_cancelled_write_bytes, b.io_cancelled_write_bytes)
            }
            #[cfg(target_os = "linux")]
            ProcessField::IORate => compare_real(a.total_io_rate(), b.total_io_rate()),
            #[cfg(target_os = "linux")]
            ProcessField::IOReadRate => compare_real(a.io_rate_read_bps, b.io_rate_read_bps),
            #[cfg(target_os = "linux")]
            ProcessField::IOWriteRate => compare_real(a.io_rate_write_bps, b.io_rate_write_bps),
            #[cfg(target_os = "linux")]
            ProcessField::IOPriority => a.effective_io_priority().cmp(&b.effective_io_priority()),
            #[cfg(target_os = "linux")]
            ProcessField::PercentCpuDelay => {
                compare_real(a.cpu_delay_percent.into(), b.cpu_delay_percent.into())
            }
            #[cfg(target_os = "linux")]
            ProcessField::PercentIODelay => {
                compare_real(a.blkio_delay_percent.into(), b.blkio_delay_percent.into())
            }
            #[cfg(target_os = "linux")]
            ProcessField::PercentSwapDelay => {
                compare_real(a.swapin_delay_percent.into(), b.swapin_delay_percent.into())
            }
            #[cfg(target_os = "linux")]
            ProcessField::Ctxt => a.ctxt_switches.cmp(&b.ctxt_switches),
            #[cfg(target_os = "linux")]
            ProcessField::Oom => a.oom_score.cmp(&b.oom_score),
            #[cfg(target_os = "linux")]
            ProcessField::AutogroupId => a.autogroup_id.cmp(&b.autogroup_id),
            #[cfg(target_os = "linux")]
            // Rows without an autogroup (shown as N/A) sort lowest
            ProcessField::AutogroupNice => {
                let nice = |p: &Self| (p.autogroup_id != -1).then_some(p.autogroup_nice);
                nice(a).cmp(&nice(b))
            }
            #[cfg(target_os = "linux")]
            ProcessField::CGroup => compare_text(&a.cgroup, &b.cgroup),
            #[cfg(target_os = "linux")]
            ProcessField::CCGroup => compare_text(&a.cgroup_short, &b.cgroup_short),
            #[cfg(target_os = "linux")]
            // No container is shown as "/"
            ProcessField::Container => {
                let name = |p: &Self| p.container_short.clone().unwrap_or_else(|| "/".into());
                name(a).cmp(&name(b))
            }
            #[cfg(target_os = "linux")]
            ProcessField::IsContainer => a.is_in_container().cmp(&b.is_in_container()),
            #[cfg(target_os = "linux")]
            ProcessField::SecAttr => compare_text(&a.sec_attr, &b.sec_attr),
            // Not collected yet: every row is N/A
            #[cfg(target_os = "linux")]
            ProcessField::GpuTime | ProcessField::GpuPercent => Ordering::Equal,

            #[cfg(target_os = "macos")]
            ProcessField::Translated => a.translated.cmp(&b.translated),
        }
    }

    /// Order for sorting by `field`, ties broken by ascending PID whatever
    /// the direction (C htop's Process_compare), so equal rows keep a
    /// stable place
    pub fn sort_order(&self, other: &Self, field: ProcessField, ascending: bool) -> Ordering {
        let order = self.compare_by_field(other, field);
        let order = if ascending { order } else { order.reverse() };
        order.then_with(|| self.pid.cmp(&other.pid))
    }

    /// The IO priority the kernel actually applies: a process with no explicit
    /// class runs as best-effort at a level derived from its nice value. An
    /// unreadable priority (-1, shown as ??) stays -1 and sorts lowest, as C
    /// htop's LinuxProcess_effectiveIOPriority.
    #[cfg(target_os = "linux")]
    fn effective_io_priority(&self) -> i32 {
        use crate::platform::linux::{
            IOPRIO_CLASS_BE, IOPRIO_CLASS_NONE, ioprio_class, ioprio_tuple,
        };
        if self.io_priority >= 0 && ioprio_class(self.io_priority) == IOPRIO_CLASS_NONE {
            ioprio_tuple(IOPRIO_CLASS_BE, ((self.nice + 20) / 5) as i32)
        } else {
            self.io_priority
        }
    }

    /// Format a field value as a string for display
    pub fn format_field(&self, field: ProcessField, width: usize) -> String {
        match field {
            ProcessField::Pid => format!("{:>width$}", self.pid, width = width),
            ProcessField::Ppid => format!("{:>width$}", self.ppid, width = width),
            ProcessField::User => {
                let user = self.user.as_deref().unwrap_or("?");
                if user.len() > width {
                    format!("{user:.width$}")
                } else {
                    format!("{user:<width$}")
                }
            }
            ProcessField::State => format!("{}", self.state.to_char()),
            ProcessField::Priority => format!("{:>3}", self.priority),
            ProcessField::Nice => format!("{:>3}", self.nice),
            ProcessField::PercentCpu => {
                if self.percent_cpu < 10.0 {
                    format!("{:>4.1}", self.percent_cpu)
                } else {
                    format!("{:>4.0}", self.percent_cpu)
                }
            }
            ProcessField::PercentMem => format!("{:>4.1}", self.percent_mem),
            ProcessField::MSize => Self::format_memory(self.m_virt),
            ProcessField::MResident => Self::format_memory(self.m_resident),
            #[cfg(target_os = "linux")]
            ProcessField::MShare => Self::format_memory(self.m_share),
            ProcessField::Time => Self::format_time(self.time),
            ProcessField::Command => self.get_command().to_string(),
            ProcessField::Nlwp => format!("{:>4}", self.nlwp),
            ProcessField::Processor => format!("{:>3}", self.processor),
            ProcessField::Tty => self.tty_name.as_deref().unwrap_or("?").to_string(),
            _ => "?".to_string(),
        }
    }

    /// Format memory value with human-readable units
    pub fn format_memory(kb: i64) -> String {
        if kb < 1000 {
            format!("{kb:>5}K")
        } else if kb < 1000 * 1024 {
            format!("{:>5.1}M", kb as f64 / 1024.0)
        } else {
            format!("{:>5.2}G", kb as f64 / 1024.0 / 1024.0)
        }
    }

    /// Format time in htop format (h:mm:ss or m:ss.ss)
    pub fn format_time(hundredths: u64) -> String {
        let total_seconds = hundredths / 100;
        let hours = total_seconds / 3600;
        let minutes = (total_seconds % 3600) / 60;
        let seconds = total_seconds % 60;
        let centiseconds = hundredths % 100;

        if hours > 0 {
            format!("{hours}:{minutes:02}:{seconds:02}")
        } else {
            format!("{minutes}:{seconds:02}.{centiseconds:02}")
        }
    }

    /// Fingerprint of everything `make_command_str` reads
    fn command_str_input_hash(&self, params: &CommandStrParams, tree_separator: &str) -> u64 {
        use std::hash::{DefaultHasher, Hash, Hasher};

        let mut hasher = DefaultHasher::new();
        self.cmdline.hash(&mut hasher);
        self.comm.hash(&mut hasher);
        self.exe.hash(&mut hasher);
        self.cmdline_basename_start.hash(&mut hasher);
        self.cmdline_basename_end.hash(&mut hasher);
        self.exe_basename_offset.hash(&mut hasher);
        (self.state == ProcessState::Zombie).hash(&mut hasher);
        self.is_userland_thread.hash(&mut hasher);
        self.is_kernel_thread.hash(&mut hasher);
        self.uses_deleted_lib.hash(&mut hasher);
        self.exe_deleted.hash(&mut hasher);
        params.hash(&mut hasher);
        tree_separator.hash(&mut hasher);
        hasher.finish()
    }

    /// Build the merged command string and highlights
    /// This matches C htop's Process_makeCommandStr() function
    ///
    /// The merged command format depends on settings:
    /// - When showMergedCommand is true and we have exe: exe│comm│cmdline (with separators)
    /// - When showMergedCommand is false: just cmdline with optional comm prefix
    pub fn make_command_str(&mut self, params: &CommandStrParams, tree_separator: &str) {
        // Skip kernel threads
        if self.is_kernel_thread {
            return;
        }
        // Skip zombies that we haven't seen before
        if self.state == ProcessState::Zombie && self.merged_command.str_value.is_none() {
            return;
        }

        // The merged string depends only on these inputs, which rarely change
        // between scans, so skip the rebuild (and its allocations) when they
        // are the same as last time.
        let input_hash = self.command_str_input_hash(params, tree_separator);
        if self.merged_command.str_value.is_some() && self.merged_command.input_hash == input_hash {
            return;
        }
        self.merged_command.input_hash = input_hash;

        let cmdline = self.cmdline.as_deref().unwrap_or("(zombie)");
        let capacity = cmdline.len()
            + self.comm.as_deref().map_or(0, str::len)
            + self.exe.as_deref().map_or(0, str::len)
            + 2 * tree_separator.len()
            + 1;
        let mut builder = CommandBuilder::new(capacity, tree_separator, params.separator_attr);
        match (
            params.show_merged_command,
            self.exe.as_deref(),
            self.comm.as_deref(),
        ) {
            (true, Some(exe), Some(comm)) => {
                self.build_merged_command(&mut builder, params, exe, comm)
            }
            _ => self.build_plain_command(&mut builder, params),
        }
        (
            self.merged_command.str_value,
            self.merged_command.highlights,
        ) = builder.finish();
    }

    /// The program name's byte range (start, length) in the command line,
    /// kept within it and on character boundaries; empty without a command
    /// line, as C htop
    pub fn cmdline_basename(&self) -> (usize, usize) {
        let Some(cmdline) = self.cmdline.as_deref() else {
            return (0, 0);
        };
        let start = floor_char_boundary(cmdline, self.cmdline_basename_start);
        let end = floor_char_boundary(cmdline, self.cmdline_basename_end.max(start));
        (start, end - start)
    }

    /// The program name's range as characters (start, length), for the
    /// display, which counts characters
    pub fn cmdline_basename_chars(&self) -> (usize, usize) {
        let (start, len) = self.cmdline_basename();
        let cmdline = self.cmdline.as_deref().unwrap_or("");
        (
            cmdline[..start].chars().count(),
            cmdline[start..start + len].chars().count(),
        )
    }

    /// Store the executable path and where its file name starts, as C
    /// htop's Process_updateExe: no name offset when the only slash leads
    /// (/init) or ends the path
    pub fn set_exe(&mut self, path: String) {
        self.exe_basename_offset = match path.rfind('/') {
            Some(slash) if slash > 0 && slash + 1 < path.len() => slash + 1,
            _ => 0,
        };
        self.exe = Some(path);
    }

    /// Basename and command-name colours, thread-specific for threads (as C htop)
    fn command_attrs(&self, params: &CommandStrParams) -> (u32, u32) {
        if self.is_thread() {
            (params.thread_base_attr, params.thread_comm_attr)
        } else {
            (params.base_attr, params.comm_attr)
        }
    }

    /// Highlight a program name `offset` bytes ahead: as the basename, and
    /// as deleted when the executable or a library it uses was deleted
    fn mark_program_name(
        &self,
        builder: &mut CommandBuilder,
        params: &CommandStrParams,
        offset: usize,
        length: usize,
    ) {
        let (base_attr, _) = self.command_attrs(params);
        builder.mark(offset, length, base_attr, highlight_flags::BASENAME);
        if self.exe_deleted {
            builder.mark(
                offset,
                length,
                params.del_exe_attr,
                highlight_flags::DELETED,
            );
        } else if self.uses_deleted_lib {
            builder.mark(
                offset,
                length,
                params.del_lib_attr,
                highlight_flags::DELETED,
            );
        }
    }

    /// Shadow the distribution path prefix (/usr/bin/ and the like) of a
    /// path about to be appended, when that setting is on
    fn mark_dist_path_prefix(builder: &mut CommandBuilder, params: &CommandStrParams, path: &str) {
        if params.shadow_dist_path_prefix
            && let Some(prefix_len) = Self::get_dist_path_prefix_len(path)
        {
            builder.mark(
                0,
                prefix_len,
                params.shadow_attr,
                highlight_flags::PREFIXDIR,
            );
        }
    }

    /// The command line alone, used when the merged command is off or the
    /// exe or comm is unknown. The command name goes first when it differs
    /// from the command line's program name; when the merged command is
    /// off, that name (a renamed thread's, say) is all that is shown.
    fn build_plain_command(&self, builder: &mut CommandBuilder, params: &CommandStrParams) {
        let cmdline = self.cmdline.as_deref().unwrap_or("(zombie)");
        let (basename_start, basename_len) = self.cmdline_basename();
        let (_, comm_attr) = self.command_attrs(params);

        if let Some(comm) = self.comm.as_deref()
            && (params.show_merged_command || (self.is_userland_thread && params.show_thread_names))
            && !comm.is_empty()
            && !cmdline[basename_start..].starts_with(comm_prefix(comm))
        {
            builder.mark(0, comm.len(), comm_attr, highlight_flags::COMM);
            builder.push(comm);
            if !params.show_merged_command {
                return;
            }
            builder.separator();
        }

        if params.show_program_path {
            Self::mark_dist_path_prefix(builder, params, cmdline);
        }
        let offset = if params.show_program_path {
            basename_start
        } else {
            0
        };
        if basename_len > 0 {
            self.mark_program_name(builder, params, offset, basename_len);
        }
        builder.push_cmdline(if params.show_program_path {
            cmdline
        } else {
            &cmdline[basename_start..]
        });
    }

    /// exe│comm│cmdline, leaving out the parts already shown: comm when it
    /// is the exe's name or found in the command line, and the command
    /// line's own copy of the exe when strip_exe_from_cmdline is on
    fn build_merged_command(
        &self,
        builder: &mut CommandBuilder,
        params: &CommandStrParams,
        exe: &str,
        comm: &str,
    ) {
        let cmdline = self.cmdline.as_deref().unwrap_or("(zombie)");
        let (basename_start, _) = self.cmdline_basename();
        let exe_basename_offset = self.exe_basename_offset;
        let exe_basename = &exe[exe_basename_offset..];
        let (_, comm_attr) = self.command_attrs(params);
        let names_shown = !self.is_userland_thread || params.show_thread_names;

        let mut comm_in_exe = names_shown && exe_basename.starts_with(comm_prefix(comm));
        let mut comm_len_in_exe = if comm_in_exe { exe_basename.len() } else { 0 };
        let mut comm_in_cmdline = None;
        if !comm_in_exe && self.cmdline.is_some() && params.find_comm_in_cmdline && names_shown {
            comm_in_cmdline = Self::find_comm_in_cmdline(comm, cmdline, basename_start);
        }

        // How much of the command line repeats the exe, or a /proc alias
        // of it, and is left out
        let strip_len = match self.cmdline.as_deref() {
            Some(cl) if params.strip_exe_from_cmdline => {
                match Self::match_cmdline_prefix_with_exe_suffix(
                    cl,
                    basename_start,
                    exe,
                    exe_basename_offset,
                    exe_basename.len(),
                ) {
                    0 => proc_exe_alias_len(cl),
                    len => len,
                }
            }
            _ => 0,
        };
        let cmdline_rest = if strip_len > 0 {
            match comm_in_cmdline {
                // comm was the stripped program name, now shown in the exe;
                // it keeps the length found in the command line, as C htop
                Some((start, len)) if start == basename_start => {
                    comm_in_exe = true;
                    comm_len_in_exe = len;
                    comm_in_cmdline = None;
                }
                Some((ref mut start, _)) if *start >= strip_len => *start -= strip_len,
                _ => {}
            }
            &cmdline[strip_len..]
        } else {
            cmdline
        };

        // The exe, whole or by name
        let name_offset = if params.show_program_path {
            Self::mark_dist_path_prefix(builder, params, exe);
            exe_basename_offset
        } else {
            0
        };
        if comm_in_exe {
            builder.mark(
                name_offset,
                comm_len_in_exe,
                comm_attr,
                highlight_flags::COMM,
            );
        }
        self.mark_program_name(builder, params, name_offset, exe_basename.len());
        builder.push(if params.show_program_path {
            exe
        } else {
            exe_basename
        });

        // comm as its own field when shown nowhere else
        let comm_field = !comm_in_exe && comm_in_cmdline.is_none() && names_shown;
        if comm_field {
            builder.separator();
            builder.mark(0, comm.len(), comm_attr, highlight_flags::COMM);
            builder.push(comm);
        }

        if strip_len == 0 || (comm_field && !cmdline_rest.is_empty()) {
            builder.separator();
        }
        Self::mark_dist_path_prefix(builder, params, cmdline_rest);
        // Only Some when comm is in neither the exe nor its own field
        if let Some((start, len)) = comm_in_cmdline {
            builder.mark(start, len, comm_attr, highlight_flags::COMM);
        }
        builder.push_cmdline(cmdline_rest);
    }

    /// Match cmdline prefix with exe suffix to determine how much to strip
    /// Returns the number of bytes to strip from cmdline if they match, 0 otherwise
    fn match_cmdline_prefix_with_exe_suffix(
        cmdline: &str,
        cmdline_basename_start: usize,
        exe: &str,
        exe_base_offset: usize,
        exe_base_len: usize,
    ) -> usize {
        if cmdline.is_empty() || exe.is_empty() {
            return 0;
        }

        // Case 1: cmdline prefix is an absolute path - must match whole exe
        if cmdline.starts_with('/') {
            let match_len = exe_base_len + exe_base_offset;
            if cmdline.starts_with(exe) && ends_argument(cmdline, match_len) {
                return match_len;
            }
            return 0;
        }

        // Case 2: cmdline prefix is a relative path
        let exe_basename = &exe[exe_base_offset..];
        let mut cmdline_base_offset = cmdline_basename_start;
        let mut delim_found = true;

        while delim_found {
            // Match basename
            let match_len = exe_base_len + cmdline_base_offset;
            // Compared as bytes: the offsets need not fall on characters
            if cmdline_base_offset < exe_base_offset
                && cmdline.as_bytes().get(cmdline_base_offset..match_len)
                    == Some(exe_basename.as_bytes())
                && ends_argument(cmdline, match_len)
            {
                // Reverse match the cmdline prefix with exe suffix
                let mut i = cmdline_base_offset;
                let mut j = exe_base_offset;
                let cmdline_bytes = cmdline.as_bytes();
                let exe_bytes = exe.as_bytes();

                while i >= 1 && j >= 1 && cmdline_bytes[i - 1] == exe_bytes[j - 1] {
                    i -= 1;
                    j -= 1;
                }

                // Full match with exe suffix being a valid relative path
                if i < 1 && j >= 1 && exe_bytes[j - 1] == b'/' {
                    return match_len;
                }
            }

            // Try to find previous potential cmdlineBaseOffset
            delim_found = false;
            if cmdline_base_offset <= 2 {
                return 0;
            }

            let cmdline_bytes = cmdline.as_bytes();
            cmdline_base_offset -= 2;
            while cmdline_base_offset > 0 {
                if delim_found {
                    if cmdline_bytes[cmdline_base_offset - 1] == b'/' {
                        break;
                    }
                } else if cmdline_bytes[cmdline_base_offset] == b' '
                    || cmdline_bytes[cmdline_base_offset] == b'\n'
                {
                    delim_found = true;
                }
                cmdline_base_offset -= 1;
            }
        }

        0
    }

    /// Try to find comm within cmdline arguments
    /// Returns Some((start_offset, length)) if found, None otherwise
    fn find_comm_in_cmdline(
        comm: &str,
        cmdline: &str,
        cmdline_basename_start: usize,
    ) -> Option<(usize, usize)> {
        let (comm, truncated) = comparable_comm(comm);
        let comm_len = comm.len();
        if comm_len == 0 || cmdline_basename_start >= cmdline.len() {
            return None;
        }

        let search_area = &cmdline[cmdline_basename_start..];
        let mut pos = cmdline_basename_start;

        // Iterate through tokens (space-separated, treating newlines as separators too)
        for token in search_area.split([' ', '\n']) {
            if token.is_empty() {
                pos += 1; // Account for the separator
                continue;
            }

            // Find basename of this token
            let token_basename = if let Some(slash_pos) = token.rfind('/') {
                &token[slash_pos + 1..]
            } else {
                token
            };

            let token_len = token_basename.len();
            let basename_offset = token.len() - token_basename.len();

            // Check if this token matches comm
            let matches = if token_len == comm_len {
                token_basename == comm
            } else if token_len > comm_len && truncated {
                token_basename.starts_with(comm)
            } else {
                false
            };

            if matches {
                return Some((pos + basename_offset, token_len));
            }

            pos += token.len() + 1; // +1 for separator
        }

        None
    }

    /// Get distribution path prefix length for shadowing
    /// Returns the length of common distribution paths like /usr/bin/, /lib/, etc.
    fn get_dist_path_prefix_len(path: &str) -> Option<usize> {
        if !path.starts_with('/') {
            return None;
        }

        const PREFIXES: &[&str] = &[
            "/bin/",
            "/lib/",
            "/lib32/",
            "/lib64/",
            "/libx32/",
            "/sbin/",
            "/usr/bin/",
            "/usr/libexec/",
            "/usr/lib/",
            "/usr/lib32/",
            "/usr/lib64/",
            "/usr/libx32/",
            "/usr/local/bin/",
            "/usr/local/lib/",
            "/usr/local/sbin/",
            "/usr/sbin/",
            "/run/current-system/",
        ];

        for prefix in PREFIXES {
            if path.starts_with(prefix) {
                return Some(prefix.len());
            }
        }

        // Special case for NixOS store paths
        if let Some(rest) = path.strip_prefix("/nix/store/")
            && let Some(pos) = rest.find('/')
        {
            return Some("/nix/store/".len() + pos + 1);
        }

        None
    }
}

/// Linux TASK_COMM_LEN is 16, so comm is truncated to 15 chars + NUL
const TASK_COMM_LEN: usize = 16;

/// `comm` ready to compare with command-line arguments, and whether the
/// kernel truncated it. The kernel keeps TASK_COMM_LEN - 1 bytes and cuts
/// bytes, not characters, so a character cut in half decodes to a trailing
/// replacement character: the name is then exactly 15 bytes, or longer once
/// that character's 3 bytes are counted. It is dropped so the rest still
/// matches. A longer name that does not end that way (macOS keeps 16 bytes)
/// is left as it is.
fn comparable_comm(comm: &str) -> (&str, bool) {
    let limit = TASK_COMM_LEN - 1;
    let cut = comm.len() == limit || (comm.len() > limit && comm.ends_with('\u{FFFD}'));
    if cut {
        (comm.trim_end_matches('\u{FFFD}'), true)
    } else {
        (comm, false)
    }
}

/// Whether an argument ends at byte `pos` of a command line: at its end, or
/// a space or newline
fn ends_argument(cmdline: &str, pos: usize) -> bool {
    matches!(cmdline.as_bytes().get(pos), None | Some(b' ' | b'\n'))
}

/// Length of a /proc/self/exe or /proc/thread-self/exe first argument
/// (programs that re-exec themselves), which C htop strips like the exe
fn proc_exe_alias_len(cmdline: &str) -> usize {
    ["/proc/self/exe", "/proc/thread-self/exe"]
        .into_iter()
        .find(|alias| cmdline.starts_with(alias) && ends_argument(cmdline, alias.len()))
        .map_or(0, str::len)
}

/// The part of `comm` to look for at the start of a basename: the comparable
/// name, at most TASK_COMM_LEN - 1 bytes, shortened to a character boundary
/// so slicing cannot panic.
fn comm_prefix(comm: &str) -> &str {
    let comm = comparable_comm(comm).0;
    &comm[..floor_char_boundary(comm, TASK_COMM_LEN - 1)]
}

/// The largest character boundary of `text` at or before byte `pos` (what
/// str::floor_char_boundary does, which needs a newer Rust than our minimum)
fn floor_char_boundary(text: &str, pos: usize) -> usize {
    let mut pos = pos.min(text.len());
    while !text.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

/// Builds a merged command string and its highlights. Highlights are
/// recorded as byte ranges of the text and turned into the character ranges
/// the display uses when the text is complete.
struct CommandBuilder<'a> {
    text: String,
    highlights: Vec<CmdlineHighlight>,
    separator: &'a str,
    separator_attr: u32,
}

impl<'a> CommandBuilder<'a> {
    fn new(capacity: usize, separator: &'a str, separator_attr: u32) -> Self {
        Self {
            text: String::with_capacity(capacity),
            highlights: Vec::new(),
            separator,
            separator_attr,
        }
    }

    /// Highlight `length` bytes starting `offset` bytes after the text so far
    fn mark(&mut self, offset: usize, length: usize, attr: u32, flags: u32) {
        self.highlights.push(CmdlineHighlight {
            offset: self.text.len() + offset,
            length,
            attr,
            flags,
        });
    }

    fn push(&mut self, text: &str) {
        self.text.push_str(text);
    }

    fn separator(&mut self) {
        let length = self.separator.len();
        self.mark(0, length, self.separator_attr, highlight_flags::SEPARATOR);
        self.text.push_str(self.separator);
    }

    /// Append a command line with its newlines shown as spaces
    fn push_cmdline(&mut self, cmdline: &str) {
        self.text
            .extend(cmdline.chars().map(|c| if c == '\n' { ' ' } else { c }));
    }

    /// The text, and its highlights as character ranges. A position inside
    /// a character counts from that character's start, like the rest of the
    /// command code.
    fn finish(mut self) -> (Option<String>, Vec<CmdlineHighlight>) {
        let text = &self.text;
        let chars_before = |pos: usize| text[..floor_char_boundary(text, pos)].chars().count();
        for hl in &mut self.highlights {
            let start = chars_before(hl.offset);
            hl.length = chars_before(hl.offset + hl.length) - start;
            hl.offset = start;
        }
        (Some(self.text), self.highlights)
    }
}

/// Parameters for building the command string
/// This avoids circular dependencies with Settings
#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct CommandStrParams {
    pub show_merged_command: bool,
    pub show_program_path: bool,
    pub find_comm_in_cmdline: bool,
    pub strip_exe_from_cmdline: bool,
    pub show_thread_names: bool,
    pub shadow_dist_path_prefix: bool,
    pub base_attr: u32,
    pub comm_attr: u32,
    pub thread_base_attr: u32,
    pub thread_comm_attr: u32,
    pub del_exe_attr: u32,
    pub del_lib_attr: u32,
    pub separator_attr: u32,
    pub shadow_attr: u32,
}

impl Default for Process {
    fn default() -> Self {
        Self::new(0)
    }
}

/// Process list that manages a collection of processes
#[derive(Debug, Default, Clone)]
pub struct ProcessList {
    pub processes: Vec<Process>,
    /// Maps each PID to its index in `processes`.
    /// Rebuilt by `reindex` whenever the vector is reordered or compacted.
    by_pid: std::collections::HashMap<i32, usize>,
    pub tree_display_order: Vec<i32>, // PIDs in tree display order
}

impl ProcessList {
    pub fn new() -> Self {
        Self {
            processes: Vec::new(),
            by_pid: std::collections::HashMap::new(),
            tree_display_order: Vec::new(),
        }
    }

    /// Rebuild the PID index after `processes` has been reordered or compacted
    fn reindex(&mut self) {
        self.by_pid.clear();
        self.by_pid.reserve(self.processes.len());
        for (idx, process) in self.processes.iter().enumerate() {
            self.by_pid.insert(process.pid, idx);
        }
    }

    /// Whether a process with this PID is in the list
    pub fn contains(&self, pid: i32) -> bool {
        self.by_pid.contains_key(&pid)
    }

    /// Index of the process with this PID in `processes`
    pub fn index_of(&self, pid: i32) -> Option<usize> {
        self.by_pid.get(&pid).copied()
    }

    /// Add or update a process
    /// monotonic_ms is used to set the seen_stamp_ms for new processes (for highlight_changes)
    pub fn add(&mut self, mut process: Process, monotonic_ms: u64) {
        let pid = process.pid;
        match self.index_of(pid) {
            Some(idx) => {
                let existing = &mut self.processes[idx];
                // Preserve highlight tracking fields from existing process
                process.was_shown = existing.was_shown;
                process.seen_stamp_ms = existing.seen_stamp_ms;
                process.tomb_stamp_ms = existing.tomb_stamp_ms;
                *existing = process;
            }
            None => {
                // New process - set seen_stamp_ms for highlight_changes feature
                process.seen_stamp_ms = monotonic_ms;
                self.by_pid.insert(pid, self.processes.len());
                self.processes.push(process);
            }
        }
    }

    /// Get the process with this PID, inserting a fresh one if it is not in the list yet.
    /// Returns the process and whether it was newly inserted, so scanners can update
    /// processes in place instead of cloning and re-adding them.
    pub fn get_or_insert(&mut self, pid: i32, monotonic_ms: u64) -> (&mut Process, bool) {
        let (idx, is_new) = match self.index_of(pid) {
            Some(idx) => (idx, false),
            None => {
                let mut process = Process::new(pid);
                process.seen_stamp_ms = monotonic_ms;
                let idx = self.processes.len();
                self.by_pid.insert(pid, idx);
                self.processes.push(process);
                (idx, true)
            }
        };
        (&mut self.processes[idx], is_new)
    }

    /// Put the processes in the same order as `previous`, with processes that
    /// are not in `previous` appended in their current order.
    ///
    /// This is the order an in-place scan would have produced: existing rows
    /// stay where they are and new ones go to the end. The UI relies on it so
    /// that a deferred sort does not let rows jump while the user is navigating.
    pub fn reorder_like(&mut self, previous: &Self) {
        let mut slots: Vec<Option<Process>> = std::mem::take(&mut self.processes)
            .into_iter()
            .map(Some)
            .collect();
        let mut ordered = Vec::with_capacity(slots.len());
        for old in previous.iter() {
            if let Some(idx) = self.index_of(old.pid)
                && let Some(process) = slots[idx].take()
            {
                ordered.push(process);
            }
        }
        ordered.extend(slots.into_iter().flatten());
        self.processes = ordered;
        self.reindex();
    }

    /// Get a process by PID
    pub fn get(&self, pid: i32) -> Option<&Process> {
        let process = self.processes.get(self.index_of(pid)?)?;
        debug_assert_eq!(process.pid, pid, "PID index out of date");
        Some(process)
    }

    /// Get a mutable reference to a process by PID
    pub fn get_mut(&mut self, pid: i32) -> Option<&mut Process> {
        let idx = self.index_of(pid)?;
        let process = self.processes.get_mut(idx)?;
        debug_assert_eq!(process.pid, pid, "PID index out of date");
        Some(process)
    }

    /// Remove processes that weren't updated in the last scan
    /// Also builds command strings for each process if params are provided
    ///
    /// If highlight_changes is enabled, processes that were shown but are no longer
    /// updated will be "tombed" (shown in red) for highlight_delay_secs before removal.
    pub fn cleanup(
        &mut self,
        cmd_params: Option<&CommandStrParams>,
        tree_separator: &str,
        highlight_changes: bool,
        highlight_delay_secs: i32,
        monotonic_ms: u64,
    ) {
        self.processes.retain_mut(|p| {
            if p.tomb_stamp_ms > 0 {
                // Process is tombed - check if it's time to remove
                if monotonic_ms >= p.tomb_stamp_ms {
                    return false; // Remove
                }
                // Keep tombed process for now
                true
            } else if !p.updated {
                // Process no longer exists
                if highlight_changes && p.was_shown {
                    // Mark as tombed - will be removed after delay
                    p.tomb_stamp_ms = monotonic_ms + 1000 * highlight_delay_secs as u64;
                    true // Keep for now
                } else {
                    // Immediately remove
                    false
                }
            } else {
                // Process still exists
                true
            }
        });

        // Indices shifted after removal
        self.reindex();
        // Build command strings and mark as not updated for next scan
        for process in &mut self.processes {
            if let Some(params) = cmd_params {
                process.make_command_str(params, tree_separator);
            }
            process.updated = false;
        }
    }

    /// Sort processes by a field.
    ///
    /// The standard sort is stable and adaptive, so a list that is already
    /// nearly in order between scans costs little, and the comparison key is
    /// evaluated through `compare_by_field` just as before.
    pub fn sort_by(&mut self, field: ProcessField, ascending: bool) {
        if self.processes.len() <= 1 {
            return;
        }

        self.processes
            .sort_by(|a, b| a.sort_order(b, field, ascending));
        self.reindex();
    }

    /// Get the number of processes
    pub fn len(&self) -> usize {
        self.processes.len()
    }

    /// Check if the list is empty
    pub fn is_empty(&self) -> bool {
        self.processes.is_empty()
    }

    /// Iterator over all processes
    pub fn iter(&self) -> impl Iterator<Item = &Process> {
        self.processes.iter()
    }

    /// Mutable iterator over all processes
    pub fn iter_mut(&mut self) -> impl Iterator<Item = &mut Process> {
        self.processes.iter_mut()
    }

    /// Iterator over processes in tree display order (only visible ones)
    pub fn iter_tree(&self) -> impl Iterator<Item = &Process> {
        self.tree_display_order
            .iter()
            .filter_map(move |pid| self.get(*pid))
            .filter(|p| p.is_visible)
    }

    /// Build tree structure - sets indent and tree_depth for each process
    /// Also stores the display order in tree_display_order
    /// sort_key: field to sort sibling processes by
    /// ascending: if true, sort ascending; if false, sort descending
    pub fn build_tree(&mut self, sort_key: ProcessField, ascending: bool) {
        // First, mark root processes and set all as visible
        let pids: std::collections::HashSet<i32> = self.processes.iter().map(|p| p.pid).collect();

        for process in &mut self.processes {
            // A process is a root if:
            // 1. ppid == 0 (truly root), OR
            // 2. ppid == pid (self-parented), OR
            // 3. ppid doesn't exist AND ppid != 1 (orphan, but not if parent is init/launchd)
            // Note: On macOS, we may not have permission to see PID 1 (launchd),
            // but we know it exists, so treat ppid=1 processes as children of an implicit root
            let is_orphan = !pids.contains(&process.ppid) && process.ppid != 1;
            process.is_root = process.ppid == 0 || process.ppid == process.pid || is_orphan;
            process.indent = 0;
            process.tree_depth = 0;
            process.is_visible = true; // Reset visibility
        }

        // Sort by parent, then by sort_key (roots first)
        self.processes.sort_by(|a, b| {
            let a_parent = if a.is_root { 0 } else { a.ppid };
            let b_parent = if b.is_root { 0 } else { b.ppid };
            match a_parent.cmp(&b_parent) {
                std::cmp::Ordering::Equal => a.sort_order(b, sort_key, ascending),
                other => other,
            }
        });
        self.reindex();

        // Build display list in tree order
        let mut display_list: Vec<i32> = Vec::new();

        // Check if PID 1 exists in our process list
        let has_pid_1 = pids.contains(&1);

        // Process root nodes
        let root_indices: Vec<usize> = self
            .processes
            .iter()
            .enumerate()
            .filter(|(_, p)| p.is_root)
            .map(|(i, _)| i)
            .collect();

        for idx in root_indices {
            let pid = self.processes[idx].pid;
            self.processes[idx].indent = 0;
            self.processes[idx].tree_depth = 0;
            self.processes[idx].is_visible = true; // Root processes are always visible
            display_list.push(pid);

            let show_children = self.processes[idx].show_children;
            self.build_tree_branch(
                pid,
                0,
                0,
                show_children,
                sort_key,
                ascending,
                &mut display_list,
            );
        }

        // If PID 1 is not in our list, handle its children specially
        // These processes have ppid=1 but aren't marked as roots (they're children of the implicit init)
        if !has_pid_1 {
            // Process children of PID 1 as top-level entries (like roots but with tree connectors)
            let pid_1_children: Vec<(usize, i32)> = self
                .processes
                .iter()
                .enumerate()
                .filter(|(_, p)| p.ppid == 1 && !p.is_root)
                .map(|(i, p)| (i, p.pid))
                .collect();

            if !pid_1_children.is_empty() {
                let last_idx = pid_1_children.len() - 1;

                for (i, (idx, pid)) in pid_1_children.iter().enumerate() {
                    let is_last = i == last_idx;

                    // Add to display list
                    display_list.push(*pid);

                    // Set indent for PID 1 children (depth 1)
                    let next_indent = 1; // 1 << 0 = 1
                    let process = &mut self.processes[*idx];
                    if is_last {
                        process.indent = -next_indent;
                    } else {
                        process.indent = next_indent;
                    }
                    process.tree_depth = 1;
                    process.is_visible = true;

                    // Recursively process children
                    let child_indent = if is_last { 0 } else { next_indent };
                    let child_show = process.show_children;
                    self.build_tree_branch(
                        *pid,
                        1,
                        child_indent,
                        child_show,
                        sort_key,
                        ascending,
                        &mut display_list,
                    );
                }
            }
        }

        // Store the display order
        self.tree_display_order = display_list;
    }

    /// Recursively build tree branch
    fn build_tree_branch(
        &mut self,
        parent_id: i32,
        level: u32,
        indent: i32,
        show: bool,
        sort_key: ProcessField,
        ascending: bool,
        display_list: &mut Vec<i32>,
    ) {
        // Find all children of this parent (matching C htop Row_isChildOf check)
        let mut children: Vec<(usize, i32)> = self
            .processes
            .iter()
            .enumerate()
            .filter(|(_, p)| p.ppid == parent_id && p.pid != parent_id)
            .map(|(i, p)| (i, p.pid))
            .collect();

        if children.is_empty() {
            return;
        }

        // Sort children by the sort key
        // Since we're sorting children which are already in self.processes,
        // we need to compare by looking up the processes by index
        children.sort_by(|(idx_a, _), (idx_b, _)| {
            let a = &self.processes[*idx_a];
            let b = &self.processes[*idx_b];
            a.sort_order(b, sort_key, ascending)
        });

        let last_idx = children.len() - 1;

        for (i, (idx, pid)) in children.iter().enumerate() {
            let is_last = i == last_idx;

            // A parent comes before its children in the display list
            display_list.push(*pid);

            // This level's bit; descendants get it only when this process has
            // later siblings, so a vertical line continues past it
            let next_indent = indent | (1i32 << std::cmp::min(level, 30));

            // Recurse: a last child's descendants get no line at this level
            let child_indent = if is_last { indent } else { next_indent };
            let process = &self.processes[*idx];
            let child_show = show && process.show_children;
            self.build_tree_branch(
                *pid,
                level + 1,
                child_indent,
                child_show,
                sort_key,
                ascending,
                display_list,
            );

            // Then set this process's own indent; negative marks a last child
            let process = &mut self.processes[*idx];
            if is_last {
                process.indent = -next_indent; // Negative indicates last child
            } else {
                process.indent = next_indent;
            }

            process.tree_depth = (level + 1) as i32;
            process.is_visible = show;
        }
    }

    /// Expand all tree branches
    pub fn expand_all(&mut self) {
        for process in &mut self.processes {
            process.show_children = true;
        }
    }

    /// Collapse all tree branches (except roots)
    pub fn collapse_all(&mut self) {
        for process in &mut self.processes {
            if process.tree_depth > 0 && process.pid > 1 {
                process.show_children = false;
            }
        }
    }

    /// Toggle tag on a process
    pub fn toggle_tag(&mut self, pid: i32) {
        if let Some(process) = self.get_mut(pid) {
            process.tagged = !process.tagged;
        }
    }

    /// Tag a process and all its descendants
    pub fn tag_with_children(&mut self, pid: i32) {
        // First tag the process itself
        if let Some(process) = self.get_mut(pid) {
            process.tagged = true;
        }

        // Collect all descendant PIDs
        let descendants: Vec<i32> = self.collect_descendants(pid);

        // Tag all descendants
        for desc_pid in descendants {
            if let Some(process) = self.get_mut(desc_pid) {
                process.tagged = true;
            }
        }
    }

    /// Collect all descendant PIDs of a process
    fn collect_descendants(&self, pid: i32) -> Vec<i32> {
        let mut descendants = Vec::new();
        let mut to_visit: Vec<i32> = self
            .processes
            .iter()
            .filter(|p| p.ppid == pid && p.pid != pid)
            .map(|p| p.pid)
            .collect();

        while let Some(current) = to_visit.pop() {
            descendants.push(current);
            // Add children of current
            for p in &self.processes {
                if p.ppid == current && p.pid != current {
                    to_visit.push(p.pid);
                }
            }
        }

        descendants
    }

    /// Untag all processes
    pub fn untag_all(&mut self) {
        for process in &mut self.processes {
            process.tagged = false;
        }
    }

    /// Get all tagged PIDs
    pub fn get_tagged(&self) -> Vec<i32> {
        self.processes
            .iter()
            .filter(|p| p.tagged)
            .map(|p| p.pid)
            .collect()
    }

    /// Expand a specific tree node
    pub fn expand_tree(&mut self, pid: i32) {
        if let Some(process) = self.get_mut(pid) {
            process.show_children = true;
        }
    }

    /// Collapse a specific tree node
    pub fn collapse_tree(&mut self, pid: i32) {
        if let Some(process) = self.get_mut(pid) {
            process.show_children = false;
        }
    }

    /// Toggle all tree nodes (if any collapsed, expand all; otherwise collapse all)
    pub fn toggle_all_tree(&mut self) {
        // Check if any non-root process has show_children = false
        let any_collapsed = self
            .processes
            .iter()
            .any(|p| p.tree_depth >= 0 && !p.show_children);

        if any_collapsed {
            self.expand_all();
        } else {
            self.collapse_all();
        }
    }

    /// Sort processes by field
    pub fn sort(&mut self, field: ProcessField, descending: bool) {
        self.sort_by(field, !descending);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Build the command string for a process with the given exe, comm and
    /// command line; `settings` are CommandStrParams's six switches in order
    fn command_str(
        exe: Option<&str>,
        comm: &str,
        cmdline: &str,
        thread: bool,
        settings: [bool; 6],
    ) -> (String, Vec<(usize, usize, u32, u32)>) {
        let [merged, path, find_comm, strip, thread_names, shadow_prefix] = settings;
        let params = CommandStrParams {
            show_merged_command: merged,
            show_program_path: path,
            find_comm_in_cmdline: find_comm,
            strip_exe_from_cmdline: strip,
            show_thread_names: thread_names,
            shadow_dist_path_prefix: shadow_prefix,
            base_attr: 1,
            comm_attr: 2,
            thread_base_attr: 3,
            thread_comm_attr: 4,
            del_exe_attr: 5,
            del_lib_attr: 6,
            separator_attr: 7,
            shadow_attr: 8,
        };
        let mut p = Process::new(10);
        if let Some(exe) = exe {
            p.set_exe(exe.into());
        }
        p.comm = Some(comm.into());
        p.update_cmdline(cmdline.into(), cmdline.find(' ').unwrap_or(cmdline.len()));
        if thread {
            p.is_userland_thread = true;
            p.ppid = 9;
        }
        p.make_command_str(&params, "\u{2502}");
        let highlights = p.merged_command.highlights.iter();
        (
            p.merged_command.str_value.unwrap(),
            highlights
                .map(|h| (h.offset, h.length, h.attr, h.flags))
                .collect(),
        )
    }

    use highlight_flags::{BASENAME, COMM, PREFIXDIR, SEPARATOR};

    #[test]
    fn merged_command_strips_the_exe_from_the_command_line() {
        let got = command_str(
            Some("/usr/bin/python3.12"),
            "python3",
            "/usr/bin/python3.12 script.py --flag",
            false,
            [true, true, true, true, false, true],
        );
        let want = [(0, 9, 8, PREFIXDIR), (9, 10, 2, COMM), (9, 10, 1, BASENAME)];
        assert_eq!(
            got,
            ("/usr/bin/python3.12 script.py --flag".into(), want.to_vec())
        );
    }

    #[test]
    fn merged_command_separates_exe_and_command_line() {
        // Without stripping, the separator is one column though 3 bytes long
        let got = command_str(
            Some("/usr/bin/python3.12"),
            "python3",
            "python3 -m http.server",
            false,
            [true, true, true, false, false, false],
        );
        let want = [
            (9, 10, 2, COMM),
            (9, 10, 1, BASENAME),
            (19, 1, 7, SEPARATOR),
        ];
        assert_eq!(
            got,
            (
                "/usr/bin/python3.12\u{2502}python3 -m http.server".into(),
                want.to_vec()
            )
        );
    }

    #[test]
    fn plain_command_shows_the_program_name_without_its_path() {
        let got = command_str(
            Some("/usr/lib/firefox/firefox"),
            "Web Content",
            "/usr/lib/firefox/firefox -contentproc",
            true,
            [false; 6],
        );
        assert_eq!(
            got,
            ("firefox -contentproc".into(), vec![(0, 7, 3, BASENAME)])
        );
    }

    const MERGED_STRIPPED: [bool; 6] = [true, true, true, true, false, false];

    #[test]
    fn a_non_ascii_command_line_cannot_crash_the_exe_strip() {
        // "a" then a 2-byte character: byte 2 is inside it
        let (text, _) = command_str(
            Some("/usr/bin/ab"),
            "ab",
            "a\u{e9} x",
            false,
            MERGED_STRIPPED,
        );
        assert!(text.ends_with("a\u{e9} x"), "{text}");
    }

    #[test]
    fn non_ascii_paths_are_stripped_and_highlighted_by_character() {
        let (text, highlights) = command_str(
            Some("/home/zo\u{eb}/bin/app"),
            "app",
            "/home/zo\u{eb}/bin/app --x",
            false,
            MERGED_STRIPPED,
        );
        assert_eq!(text, "/home/zo\u{eb}/bin/app --x");
        // "app" is characters 14 to 16, though bytes 15 to 17
        assert!(highlights.contains(&(14, 3, 1, BASENAME)), "{highlights:?}");
    }

    #[test]
    fn a_proc_self_exe_first_argument_is_stripped() {
        let (text, _) = command_str(
            Some("/opt/chrome/chrome"),
            "chrome",
            "/proc/self/exe --type=renderer",
            false,
            [true, false, true, true, false, false],
        );
        assert_eq!(text, "chrome --type=renderer");
    }

    #[test]
    fn highlights_become_character_ranges() {
        let mut builder = CommandBuilder::new(16, "\u{2502}", 7);
        builder.push("\u{e9}");
        builder.separator();
        builder.mark(0, 3, 1, BASENAME);
        builder.push("abc");
        builder.mark(0, 0, 2, COMM); // empty, at the end
        let (text, hl) = builder.finish();
        assert_eq!(text.as_deref(), Some("\u{e9}\u{2502}abc"));
        let ranges: Vec<_> = hl.iter().map(|h| (h.offset, h.length)).collect();
        // Separator after the 2-byte é; "abc" after the 3-byte separator
        assert_eq!(ranges, [(1, 1), (2, 3), (5, 0)]);

        // A position inside a character counts from its start: bytes 1..3
        // of "éx" (half of é, then x) cover both characters
        let mut builder = CommandBuilder::new(4, "|", 7);
        builder.mark(1, 2, 1, BASENAME);
        builder.push("\u{e9}x");
        let (_, hl) = builder.finish();
        assert_eq!((hl[0].offset, hl[0].length), (0, 2));
    }

    #[test]
    fn the_exe_column_uses_the_same_name_offset() {
        let mut p = Process::new(1);
        p.set_exe("/usr/bin/app".into());
        assert_eq!(p.exe_basename(), Some("app"));
        p.set_exe("/init".into());
        assert_eq!(p.exe_basename(), Some("/init"));
    }

    #[test]
    fn exe_name_offset_follows_c_htop() {
        let offset = |path: &str| {
            let mut p = Process::new(1);
            p.set_exe(path.into());
            p.exe_basename_offset
        };
        assert_eq!(offset("/usr/bin/app"), 9);
        // A leading slash only, or a trailing one: no name offset
        assert_eq!(offset("/init"), 0);
        assert_eq!(offset("/opt/dir/"), 0);
    }

    #[test]
    fn a_program_name_past_the_command_line_is_ignored() {
        let mut p = Process::new(10);
        p.comm = Some("x".into());
        p.cmdline_basename_end = 5; // left from a command line now gone
        p.make_command_str(
            &CommandStrParams {
                show_merged_command: false,
                show_program_path: false,
                find_comm_in_cmdline: false,
                strip_exe_from_cmdline: false,
                show_thread_names: false,
                shadow_dist_path_prefix: false,
                base_attr: 1,
                comm_attr: 2,
                thread_base_attr: 3,
                thread_comm_attr: 4,
                del_exe_attr: 5,
                del_lib_attr: 6,
                separator_attr: 7,
                shadow_attr: 8,
            },
            "\u{2502}",
        );
        assert_eq!(p.merged_command.str_value.as_deref(), Some("(zombie)"));
        assert!(p.merged_command.highlights.is_empty());
    }

    #[test]
    fn a_renamed_thread_shows_only_its_name_when_not_merged() {
        let got = command_str(
            None,
            "Web Content",
            "python3 -m http.server",
            true,
            [false, false, false, false, true, false],
        );
        assert_eq!(got, ("Web Content".into(), vec![(0, 11, 4, COMM)]));
    }

    /// A process whose `field` grows with `rank`
    fn ranked(field: ProcessField, rank: i64) -> Process {
        let mut p = Process::new(1000);
        let text = |prefix: &str| Some(format!("{prefix}{rank}"));
        let n = rank as i32;
        let u = rank as u64;
        let f = rank as f32;
        match field {
            ProcessField::Pid => p.pid = 1000 + n,
            ProcessField::Ppid => p.ppid = n,
            ProcessField::Pgrp => p.pgrp = n,
            ProcessField::Session => p.session = n,
            ProcessField::Tpgid => p.tpgid = n,
            ProcessField::Tgid => {
                p.is_userland_thread = true;
                p.ppid = n;
            }
            ProcessField::User => p.user = text("user"),
            ProcessField::StUid => p.uid = rank as u32,
            ProcessField::State => {
                p.state = [ProcessState::Running, ProcessState::Sleeping][rank as usize];
            }
            ProcessField::Priority => p.priority = rank,
            ProcessField::Nice => p.nice = rank,
            ProcessField::Processor => p.processor = n,
            ProcessField::SchedulerPolicy => p.scheduling_policy = n,
            ProcessField::Nlwp => p.nlwp = rank,
            ProcessField::PercentCpu | ProcessField::PercentNormCpu => p.percent_cpu = f,
            ProcessField::PercentMem => p.m_resident = rank,
            ProcessField::Time => p.time = u,
            ProcessField::Starttime => p.starttime_ctime = rank,
            ProcessField::Elapsed => p.starttime_ctime = 100 - rank,
            ProcessField::MSize => p.m_virt = rank,
            ProcessField::MResident => p.m_resident = rank,
            ProcessField::Minflt => p.minflt = u,
            ProcessField::Majflt => p.majflt = u,
            ProcessField::Command => p.cmdline = text("/bin/cmd"),
            ProcessField::ProcComm => p.comm = text("comm"),
            ProcessField::ProcExe => p.exe = text("/bin/exe"),
            ProcessField::Cwd => p.cwd = text("/home/"),
            ProcessField::Tty => p.tty_name = text("pts/"),
            #[cfg(target_os = "linux")]
            ProcessField::Cminflt => p.cminflt = u,
            #[cfg(target_os = "linux")]
            ProcessField::Cmajflt => p.cmajflt = u,
            #[cfg(target_os = "linux")]
            ProcessField::Utime => p.utime = u,
            #[cfg(target_os = "linux")]
            ProcessField::Stime => p.stime = u,
            #[cfg(target_os = "linux")]
            ProcessField::Cutime => p.cutime = u,
            #[cfg(target_os = "linux")]
            ProcessField::Cstime => p.cstime = u,
            #[cfg(target_os = "linux")]
            ProcessField::MShare => p.m_share = rank,
            #[cfg(target_os = "linux")]
            ProcessField::MText => p.m_text = rank,
            #[cfg(target_os = "linux")]
            ProcessField::MData => p.m_data = rank,
            #[cfg(target_os = "linux")]
            ProcessField::MLib => p.m_lib = rank,
            #[cfg(target_os = "linux")]
            ProcessField::MPriv => p.m_resident = rank,
            #[cfg(target_os = "linux")]
            ProcessField::MPss => p.m_pss = rank,
            #[cfg(target_os = "linux")]
            ProcessField::MSwap => p.m_swap = rank,
            #[cfg(target_os = "linux")]
            ProcessField::MPsswp => p.m_psswp = rank,
            #[cfg(target_os = "linux")]
            ProcessField::Rchar => p.io_rchar = u,
            #[cfg(target_os = "linux")]
            ProcessField::Wchar => p.io_wchar = u,
            #[cfg(target_os = "linux")]
            ProcessField::Syscr => p.io_syscr = u,
            #[cfg(target_os = "linux")]
            ProcessField::Syscw => p.io_syscw = u,
            #[cfg(target_os = "linux")]
            ProcessField::Rbytes => p.io_read_bytes = u,
            #[cfg(target_os = "linux")]
            ProcessField::Wbytes => p.io_write_bytes = u,
            #[cfg(target_os = "linux")]
            ProcessField::Cnclwb => p.io_cancelled_write_bytes = u,
            #[cfg(target_os = "linux")]
            ProcessField::IORate => {
                // Unknown rates are NaN, so set both halves of the total
                p.io_rate_read_bps = rank as f64;
                p.io_rate_write_bps = 0.0;
            }
            #[cfg(target_os = "linux")]
            ProcessField::IOReadRate => p.io_rate_read_bps = rank as f64,
            #[cfg(target_os = "linux")]
            ProcessField::IOWriteRate => p.io_rate_write_bps = rank as f64,
            #[cfg(target_os = "linux")]
            ProcessField::IOPriority => p.io_priority = (2 << 13) | n,
            #[cfg(target_os = "linux")]
            ProcessField::PercentCpuDelay => p.cpu_delay_percent = f,
            #[cfg(target_os = "linux")]
            ProcessField::PercentIODelay => p.blkio_delay_percent = f,
            #[cfg(target_os = "linux")]
            ProcessField::PercentSwapDelay => p.swapin_delay_percent = f,
            #[cfg(target_os = "linux")]
            ProcessField::Ctxt => p.ctxt_switches = u,
            #[cfg(target_os = "linux")]
            ProcessField::Oom => p.oom_score = n,
            #[cfg(target_os = "linux")]
            ProcessField::AutogroupId => p.autogroup_id = rank,
            #[cfg(target_os = "linux")]
            ProcessField::AutogroupNice => {
                p.autogroup_id = 1; // without an autogroup the column is N/A
                p.autogroup_nice = n;
            }
            #[cfg(target_os = "linux")]
            ProcessField::CGroup => p.cgroup = text("/a"),
            #[cfg(target_os = "linux")]
            ProcessField::CCGroup => p.cgroup_short = text("/a"),
            #[cfg(target_os = "linux")]
            ProcessField::Container => p.container_short = text("pod"),
            #[cfg(target_os = "linux")]
            ProcessField::IsContainer => p.container_short = (rank > 0).then(|| "pod".into()),
            #[cfg(target_os = "linux")]
            ProcessField::SecAttr => p.sec_attr = text("label"),
            #[cfg(target_os = "linux")]
            ProcessField::GpuTime | ProcessField::GpuPercent => {}
            #[cfg(target_os = "macos")]
            ProcessField::Translated => p.translated = rank > 0,
        }
        p
    }

    #[test]
    fn every_column_sorts_by_its_own_value() {
        for field in ProcessField::all() {
            if field == ProcessField::Pid {
                continue;
            }
            // The smaller value has the larger PID, so a PID fallback fails
            let mut small = ranked(field, 0);
            let mut large = ranked(field, 1);
            small.pid = 2;
            large.pid = 1;
            let expected = if cfg!(target_os = "linux")
                && matches!(field.name(), "GPU_TIME" | "GPU_PERCENT")
            {
                Ordering::Equal // not collected: every row is N/A
            } else {
                Ordering::Less
            };
            assert_eq!(small.compare_by_field(&large, field), expected, "{field:?}");
        }
    }

    #[test]
    fn ties_sort_by_ascending_pid_in_either_direction() {
        let mut a = Process::new(1);
        let mut b = Process::new(2);
        a.time = 5;
        b.time = 5;
        for ascending in [true, false] {
            assert_eq!(
                a.sort_order(&b, ProcessField::Time, ascending),
                Ordering::Less
            );
        }
        b.time = 9;
        assert_eq!(
            a.sort_order(&b, ProcessField::Time, false),
            Ordering::Greater
        );
    }

    #[test]
    fn unknown_values_sort_lowest() {
        assert_eq!(compare_real(f64::NAN, -1.0), Ordering::Less);
        assert_eq!(compare_real(f64::NAN, f64::NAN), Ordering::Equal);
        #[cfg(target_os = "linux")]
        {
            assert_eq!(compare_counter(u64::MAX, 0), Ordering::Less);
            assert_eq!(compare_counter(7, 3), Ordering::Greater);
        }
    }

    #[test]
    fn processes_without_a_tty_sort_last() {
        let mut with_tty = Process::new(1);
        with_tty.tty_name = Some("pts/9".into());
        let without = Process::new(2);
        assert_eq!(
            with_tty.compare_by_field(&without, ProcessField::Tty),
            Ordering::Less
        );
    }

    #[test]
    fn comm_sorts_by_process_name_not_command_line() {
        let mut a = Process::new(1);
        a.comm = Some("zsh".into());
        a.cmdline = Some("/bin/a".into());
        let mut b = Process::new(2);
        b.comm = Some("bash".into());
        b.cmdline = Some("/bin/b".into());
        assert_eq!(
            a.compare_by_field(&b, ProcessField::ProcComm),
            Ordering::Greater
        );
    }

    #[test]
    fn sorting_with_unknown_floats_is_total() {
        let mut list = ProcessList::new();
        for (pid, cpu) in [(1, f32::NAN), (2, 3.0), (3, f32::NAN), (4, 1.0)] {
            let mut p = Process::new(pid);
            p.percent_cpu = cpu;
            list.add(p, 0);
        }
        list.sort_by(ProcessField::PercentCpu, false);
        let pids: Vec<i32> = list.iter().map(|p| p.pid).collect();
        assert_eq!(pids, [2, 4, 1, 3]);
    }

    #[test]
    fn comm_cut_mid_character_still_matches_the_cmdline() {
        let comm = "abcdefghijklmn\u{FFFD}";
        let cmdline = "/usr/bin/abcdefghijklmn\u{e9}xyz --flag";
        let found = Process::find_comm_in_cmdline(comm, cmdline, 9);
        assert_eq!(found, Some((9, "abcdefghijklmn\u{e9}xyz".len())));
    }

    #[test]
    fn comparable_comm_detects_only_kernel_cuts() {
        // Cut mid-character: 14 bytes + U+FFFD, or 12 bytes + U+FFFD
        assert_eq!(
            comparable_comm("abcdefghijklmn\u{FFFD}"),
            ("abcdefghijklmn", true)
        );
        assert_eq!(
            comparable_comm("abcdefghijkl\u{FFFD}"),
            ("abcdefghijkl", true)
        );
        // Cut on a character boundary
        assert_eq!(
            comparable_comm("abcdefghijklmno"),
            ("abcdefghijklmno", true)
        );
        // Short, or a 16-byte macOS name: not truncated by the kernel
        assert_eq!(comparable_comm("bash"), ("bash", false));
        assert_eq!(
            comparable_comm("abcdefghijklmnop"),
            ("abcdefghijklmnop", false)
        );
    }

    #[test]
    fn comm_prefix_stops_at_a_character_boundary() {
        // 14 ASCII bytes and a 3-byte replacement character, as a name cut
        // mid-character by the kernel decodes to
        assert_eq!(comm_prefix("abcdefghijklmn\u{FFFD}"), "abcdefghijklmn");
        // A 4-byte character cut after 3 bytes decodes to exactly 15 bytes
        assert_eq!(comm_prefix("abcdefghijkl\u{FFFD}"), "abcdefghijkl");
        assert_eq!(comm_prefix("abcdefghijklmnopq"), "abcdefghijklmno");
        assert_eq!(comm_prefix("短い名前"), "短い名前");
    }

    // ==================== Command string caching tests ====================

    fn command_params() -> CommandStrParams {
        CommandStrParams {
            show_merged_command: true,
            show_program_path: true,
            find_comm_in_cmdline: true,
            strip_exe_from_cmdline: true,
            show_thread_names: false,
            shadow_dist_path_prefix: false,
            base_attr: 1,
            comm_attr: 2,
            thread_base_attr: 3,
            thread_comm_attr: 4,
            del_exe_attr: 5,
            del_lib_attr: 6,
            separator_attr: 7,
            shadow_attr: 8,
        }
    }

    #[test]
    fn test_make_command_str_skips_rebuild_when_inputs_unchanged() {
        let mut p = Process::new(10);
        p.comm = Some("bash".to_string());
        p.update_cmdline("/bin/bash -l".to_string(), 0);
        let params = command_params();

        p.make_command_str(&params, "|");
        let first = p.merged_command.str_value.clone();
        let hash = p.merged_command.input_hash;
        assert!(first.is_some());

        // Poke the cached string so a rebuild would be visible
        p.merged_command.str_value = Some("cached".to_string());
        p.make_command_str(&params, "|");
        assert_eq!(p.merged_command.str_value.as_deref(), Some("cached"));
        assert_eq!(p.merged_command.input_hash, hash);
    }

    #[test]
    fn test_make_command_str_rebuilds_when_inputs_change() {
        let mut p = Process::new(10);
        p.comm = Some("bash".to_string());
        p.update_cmdline("/bin/bash -l".to_string(), 0);
        let params = command_params();
        p.make_command_str(&params, "|");
        let first = p.merged_command.str_value.clone();

        p.update_cmdline("/bin/zsh -i".to_string(), 0);
        p.make_command_str(&params, "|");
        assert_ne!(p.merged_command.str_value, first);

        // A settings change also triggers a rebuild
        let before = p.merged_command.input_hash;
        let mut changed = command_params();
        changed.show_program_path = false;
        p.make_command_str(&changed, "|");
        assert_ne!(p.merged_command.input_hash, before);
    }

    #[test]
    fn test_sort_by_is_stable_and_orders_by_field() {
        let mut pl = ProcessList::new();
        for (pid, cpu) in [(1, 5.0), (2, 1.0), (3, 5.0), (4, 9.0)] {
            let mut p = Process::new(pid);
            p.percent_cpu = cpu;
            pl.add(p, 0);
        }
        pl.sort_by(ProcessField::PercentCpu, false);
        let pids: Vec<i32> = pl.iter().map(|p| p.pid).collect();
        // Equal CPU values keep their insertion order
        assert_eq!(pids, vec![4, 1, 3, 2]);
        assert_eq!(pl.index_of(2), Some(3));
    }

    // ==================== I/O column sorting tests ====================

    #[cfg(target_os = "linux")]
    #[test]
    fn test_io_priority_sorts_by_effective_level() {
        use crate::platform::linux::{IOPRIO_CLASS_BE, IOPRIO_CLASS_IDLE, ioprio_tuple};
        // No explicit class: level derives from nice, so nice -5 (B3) ranks before nice 0 (B4)
        let mut quiet = Process::new(1);
        quiet.io_priority = 0;
        quiet.nice = 0;
        let mut eager = Process::new(2);
        eager.io_priority = 0;
        eager.nice = -5;
        assert_eq!(
            eager.compare_by_field(&quiet, ProcessField::IOPriority),
            Ordering::Less
        );

        // An explicit class wins over the nice-derived one
        let mut idle = Process::new(3);
        idle.io_priority = ioprio_tuple(IOPRIO_CLASS_IDLE, 0);
        let mut be2 = Process::new(4);
        be2.io_priority = ioprio_tuple(IOPRIO_CLASS_BE, 2);
        assert_eq!(
            be2.compare_by_field(&idle, ProcessField::IOPriority),
            Ordering::Less
        );
        // An unreadable priority (-1, shown as ??) sorts lowest
        let mut unknown = Process::new(5);
        unknown.io_priority = -1;
        unknown.nice = 0;
        assert_eq!(
            unknown.compare_by_field(&quiet, ProcessField::IOPriority),
            Ordering::Less
        );
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn test_io_rates_sort_with_unknown_last() {
        let mut fast = Process::new(1);
        fast.io_rate_read_bps = 4096.0;
        fast.io_rate_write_bps = 0.0;
        let mut slow = Process::new(2);
        slow.io_rate_read_bps = 10.0;
        slow.io_rate_write_bps = 10.0;
        let mut unknown = Process::new(3);
        unknown.io_rate_read_bps = f64::NAN;
        unknown.io_rate_write_bps = f64::NAN;

        assert_eq!(
            fast.compare_by_field(&slow, ProcessField::IORate),
            Ordering::Greater
        );
        assert_eq!(
            slow.compare_by_field(&fast, ProcessField::IOReadRate),
            Ordering::Less
        );
        assert_eq!(
            fast.compare_by_field(&slow, ProcessField::IOWriteRate),
            Ordering::Less
        );
        assert_eq!(
            unknown.compare_by_field(&slow, ProcessField::IORate),
            Ordering::Less
        );
        assert_eq!(
            unknown.compare_by_field(&unknown, ProcessField::IORate),
            Ordering::Equal
        );
    }

    // ==================== ProcessList index tests ====================

    fn list_with_pids(pids: &[i32]) -> ProcessList {
        let mut pl = ProcessList::new();
        for &pid in pids {
            pl.add(Process::new(pid), 100);
        }
        pl
    }

    #[test]
    fn test_process_list_get_or_insert_reports_new_once() {
        let mut pl = ProcessList::new();
        let (p, is_new) = pl.get_or_insert(42, 500);
        assert!(is_new);
        assert_eq!(p.pid, 42);
        assert_eq!(p.seen_stamp_ms, 500);
        p.time = 7;

        let (p, is_new) = pl.get_or_insert(42, 900);
        assert!(!is_new);
        assert_eq!(p.time, 7, "existing process must be returned in place");
        assert_eq!(p.seen_stamp_ms, 500, "seen stamp must not be reset");
        assert_eq!(pl.len(), 1);
    }

    #[test]
    fn test_process_list_index_survives_sort() {
        let mut pl = list_with_pids(&[30, 10, 20]);
        pl.sort_by(ProcessField::Pid, true);

        let pids: Vec<i32> = pl.iter().map(|p| p.pid).collect();
        assert_eq!(pids, vec![10, 20, 30]);
        for (idx, &pid) in pids.iter().enumerate() {
            assert_eq!(pl.index_of(pid), Some(idx));
            assert_eq!(pl.get(pid).map(|p| p.pid), Some(pid));
        }
        assert!(pl.get_mut(20).is_some());
        assert!(!pl.contains(99));
    }

    #[test]
    fn test_process_list_index_survives_cleanup() {
        let mut pl = list_with_pids(&[1, 2, 3]);
        // Only PIDs 1 and 3 were seen in the "scan"
        pl.get_mut(1).unwrap().updated = true;
        pl.get_mut(3).unwrap().updated = true;
        pl.cleanup(None, "|", false, 0, 1000);

        assert_eq!(pl.len(), 2);
        assert!(!pl.contains(2));
        assert_eq!(pl.index_of(3), Some(1));
        assert_eq!(pl.get(3).map(|p| p.pid), Some(3));
    }

    #[test]
    fn test_reorder_like_keeps_previous_order_and_appends_new() {
        let previous = list_with_pids(&[1, 20, 7, 3]);
        // The fresh scan arrived in a different order, lost 20 and gained 9 and 5
        let mut fresh = list_with_pids(&[9, 3, 1, 5, 7]);
        fresh.reorder_like(&previous);

        let pids: Vec<i32> = fresh.iter().map(|p| p.pid).collect();
        assert_eq!(pids, vec![1, 7, 3, 9, 5]);
        for (idx, &pid) in pids.iter().enumerate() {
            assert_eq!(
                fresh.index_of(pid),
                Some(idx),
                "index must follow the new order"
            );
        }
    }

    #[test]
    fn test_process_list_index_survives_build_tree() {
        let mut pl = list_with_pids(&[300, 200, 100]);
        pl.get_mut(200).unwrap().ppid = 100;
        pl.get_mut(300).unwrap().ppid = 200;
        pl.build_tree(ProcessField::Pid, true);

        for p in pl.iter() {
            assert_eq!(pl.get(p.pid).map(|q| q.pid), Some(p.pid));
        }
        assert_eq!(pl.tree_display_order, vec![100, 200, 300]);
    }

    // ==================== ProcessField Tests ====================

    #[test]
    fn test_process_field_all_returns_common_fields() {
        let fields = ProcessField::all();

        // Common fields that should exist on all platforms
        let common_fields = [
            ProcessField::Pid,
            ProcessField::Command,
            ProcessField::State,
            ProcessField::Ppid,
            ProcessField::Pgrp,
            ProcessField::Session,
            ProcessField::Tty,
            ProcessField::Tpgid,
            ProcessField::Minflt,
            ProcessField::Majflt,
            ProcessField::Priority,
            ProcessField::Nice,
            ProcessField::Starttime,
            ProcessField::Processor,
            ProcessField::MSize,
            ProcessField::MResident,
            ProcessField::StUid,
            ProcessField::PercentCpu,
            ProcessField::PercentMem,
            ProcessField::User,
            ProcessField::Time,
            ProcessField::Nlwp,
            ProcessField::Tgid,
            ProcessField::PercentNormCpu,
            ProcessField::Elapsed,
            ProcessField::SchedulerPolicy,
            ProcessField::ProcComm,
            ProcessField::ProcExe,
            ProcessField::Cwd,
        ];

        for field in common_fields {
            assert!(
                fields.contains(&field),
                "ProcessField::all() should contain {field:?}"
            );
        }
    }

    #[test]
    fn test_process_field_all_no_duplicates() {
        let fields = ProcessField::all();
        let mut seen = std::collections::HashSet::new();

        for field in &fields {
            assert!(
                seen.insert(field),
                "ProcessField::all() contains duplicate: {field:?}"
            );
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn test_process_field_all_contains_linux_fields() {
        let fields = ProcessField::all();

        let linux_fields = [
            ProcessField::Cminflt,
            ProcessField::Cmajflt,
            ProcessField::MShare,
            ProcessField::IORate,
            ProcessField::CGroup,
            ProcessField::Oom,
            ProcessField::IOPriority,
        ];

        for field in linux_fields {
            assert!(
                fields.contains(&field),
                "ProcessField::all() should contain Linux field {field:?}"
            );
        }
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn test_process_field_all_contains_macos_fields() {
        let fields = ProcessField::all();
        assert!(
            fields.contains(&ProcessField::Translated),
            "ProcessField::all() should contain macOS Translated field"
        );
    }

    #[test]
    fn test_process_field_name_common_fields() {
        assert_eq!(ProcessField::Pid.name(), "PID");
        assert_eq!(ProcessField::Command.name(), "Command");
        assert_eq!(ProcessField::State.name(), "STATE");
        assert_eq!(ProcessField::Ppid.name(), "PPID");
        assert_eq!(ProcessField::Nice.name(), "NICE");
        assert_eq!(ProcessField::PercentCpu.name(), "PERCENT_CPU");
        assert_eq!(ProcessField::PercentMem.name(), "PERCENT_MEM");
        assert_eq!(ProcessField::User.name(), "USER");
        assert_eq!(ProcessField::Time.name(), "TIME");
        assert_eq!(ProcessField::MSize.name(), "M_VIRT");
        assert_eq!(ProcessField::MResident.name(), "M_RESIDENT");
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn test_process_field_name_linux_fields() {
        assert_eq!(ProcessField::MShare.name(), "M_SHARE");
        assert_eq!(ProcessField::IORate.name(), "IO_RATE");
        assert_eq!(ProcessField::CGroup.name(), "CGROUP");
        assert_eq!(ProcessField::Oom.name(), "OOM");
        assert_eq!(ProcessField::IOPriority.name(), "IO_PRIORITY");
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn test_process_field_name_macos_fields() {
        assert_eq!(ProcessField::Translated.name(), "TRANSLATED");
    }

    #[test]
    fn test_process_field_title_common_fields() {
        // Title includes padding for column alignment
        assert_eq!(ProcessField::Pid.title(), "  PID ");
        assert_eq!(ProcessField::Command.title(), "Command ");
        assert_eq!(ProcessField::State.title(), "S ");
        assert_eq!(ProcessField::Nice.title(), " NI ");
        assert_eq!(ProcessField::PercentCpu.title(), " CPU%");
        assert_eq!(ProcessField::PercentMem.title(), "MEM% ");
        assert_eq!(ProcessField::User.title(), "USER       ");
        assert_eq!(ProcessField::Time.title(), "  TIME+  ");
    }

    #[test]
    fn test_process_field_base_title_pid_columns() {
        // PID columns have special base titles (without padding)
        assert_eq!(ProcessField::Pid.base_title(), "PID");
        assert_eq!(ProcessField::Ppid.base_title(), "PPID");
        assert_eq!(ProcessField::Pgrp.base_title(), "PGRP");
        assert_eq!(ProcessField::Session.base_title(), "SID");
        assert_eq!(ProcessField::Tpgid.base_title(), "TPGID");
        assert_eq!(ProcessField::Tgid.base_title(), "TGID");
    }

    #[test]
    fn test_process_field_base_title_special_columns() {
        assert_eq!(ProcessField::StUid.base_title(), "UID");
        assert_eq!(ProcessField::PercentCpu.base_title(), "CPU%");
        assert_eq!(ProcessField::PercentNormCpu.base_title(), "NCPU%");
    }

    #[test]
    fn test_process_field_base_title_falls_back_to_title() {
        // Non-special fields should return their title
        assert_eq!(
            ProcessField::Command.base_title(),
            ProcessField::Command.title()
        );
        assert_eq!(
            ProcessField::State.base_title(),
            ProcessField::State.title()
        );
        assert_eq!(ProcessField::Nice.base_title(), ProcessField::Nice.title());
    }

    #[test]
    fn test_process_field_description_not_empty() {
        // All fields should have non-empty descriptions
        for field in ProcessField::all() {
            let desc = field.description();
            assert!(
                !desc.is_empty(),
                "ProcessField::{field:?} should have a non-empty description"
            );
        }
    }

    #[test]
    fn test_process_field_description_common_fields() {
        assert!(ProcessField::Pid.description().contains("Process"));
        assert!(ProcessField::Command.description().contains("Command"));
        assert!(ProcessField::Nice.description().contains("Nice"));
        assert!(ProcessField::PercentCpu.description().contains("CPU"));
        assert!(ProcessField::PercentMem.description().contains("memory"));
    }

    #[test]
    fn test_process_field_from_name_common_fields() {
        // Primary names
        assert_eq!(ProcessField::from_name("PID"), Some(ProcessField::Pid));
        assert_eq!(
            ProcessField::from_name("COMMAND"),
            Some(ProcessField::Command)
        );
        assert_eq!(ProcessField::from_name("STATE"), Some(ProcessField::State));
        assert_eq!(ProcessField::from_name("NICE"), Some(ProcessField::Nice));
        assert_eq!(ProcessField::from_name("USER"), Some(ProcessField::User));
        assert_eq!(ProcessField::from_name("TIME"), Some(ProcessField::Time));
    }

    #[test]
    fn test_process_field_from_name_aliases() {
        // Alias names should also work
        assert_eq!(ProcessField::from_name("S"), Some(ProcessField::State));
        assert_eq!(ProcessField::from_name("NI"), Some(ProcessField::Nice));
        assert_eq!(ProcessField::from_name("PRI"), Some(ProcessField::Priority));
        assert_eq!(ProcessField::from_name("VIRT"), Some(ProcessField::MSize));
        assert_eq!(
            ProcessField::from_name("RES"),
            Some(ProcessField::MResident)
        );
        assert_eq!(
            ProcessField::from_name("CPU%"),
            Some(ProcessField::PercentCpu)
        );
        assert_eq!(
            ProcessField::from_name("MEM%"),
            Some(ProcessField::PercentMem)
        );
        assert_eq!(ProcessField::from_name("TIME+"), Some(ProcessField::Time));
        assert_eq!(ProcessField::from_name("UID"), Some(ProcessField::StUid));
        assert_eq!(ProcessField::from_name("SID"), Some(ProcessField::Session));
        assert_eq!(
            ProcessField::from_name("START"),
            Some(ProcessField::Starttime)
        );
        assert_eq!(
            ProcessField::from_name("CPU"),
            Some(ProcessField::Processor)
        );
        assert_eq!(
            ProcessField::from_name("SCHED"),
            Some(ProcessField::SchedulerPolicy)
        );
    }

    #[test]
    fn test_process_field_from_name_case_insensitive() {
        assert_eq!(ProcessField::from_name("pid"), Some(ProcessField::Pid));
        assert_eq!(ProcessField::from_name("Pid"), Some(ProcessField::Pid));
        assert_eq!(
            ProcessField::from_name("command"),
            Some(ProcessField::Command)
        );
        assert_eq!(
            ProcessField::from_name("COMMAND"),
            Some(ProcessField::Command)
        );
        assert_eq!(
            ProcessField::from_name("Command"),
            Some(ProcessField::Command)
        );
    }

    #[test]
    fn test_process_field_from_name_invalid() {
        assert_eq!(ProcessField::from_name("INVALID"), None);
        assert_eq!(ProcessField::from_name(""), None);
        assert_eq!(ProcessField::from_name("NONEXISTENT"), None);
        assert_eq!(ProcessField::from_name("123"), None);
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn test_process_field_from_name_linux_fields() {
        assert_eq!(
            ProcessField::from_name("M_SHARE"),
            Some(ProcessField::MShare)
        );
        assert_eq!(ProcessField::from_name("SHR"), Some(ProcessField::MShare));
        assert_eq!(
            ProcessField::from_name("CGROUP"),
            Some(ProcessField::CGroup)
        );
        assert_eq!(ProcessField::from_name("OOM"), Some(ProcessField::Oom));
        assert_eq!(
            ProcessField::from_name("IO_PRIORITY"),
            Some(ProcessField::IOPriority)
        );
        assert_eq!(
            ProcessField::from_name("IO"),
            Some(ProcessField::IOPriority)
        );
        assert_eq!(
            ProcessField::from_name("IO_RATE"),
            Some(ProcessField::IORate)
        );
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn test_process_field_from_name_macos_fields() {
        assert_eq!(
            ProcessField::from_name("TRANSLATED"),
            Some(ProcessField::Translated)
        );
        assert_eq!(ProcessField::from_name("T"), Some(ProcessField::Translated));
    }

    #[test]
    fn test_process_field_from_id_common_fields() {
        // Note: PID is ID 0 but from_id doesn't return it (0 is terminator in C htop)
        assert_eq!(ProcessField::from_id(1), Some(ProcessField::Command));
        assert_eq!(ProcessField::from_id(2), Some(ProcessField::State));
        assert_eq!(ProcessField::from_id(3), Some(ProcessField::Ppid));
        assert_eq!(ProcessField::from_id(18), Some(ProcessField::Priority));
        assert_eq!(ProcessField::from_id(19), Some(ProcessField::Nice));
        assert_eq!(ProcessField::from_id(47), Some(ProcessField::PercentCpu));
        assert_eq!(ProcessField::from_id(48), Some(ProcessField::PercentMem));
        assert_eq!(ProcessField::from_id(49), Some(ProcessField::User));
        assert_eq!(ProcessField::from_id(50), Some(ProcessField::Time));
    }

    #[test]
    fn test_process_field_from_id_invalid() {
        assert_eq!(ProcessField::from_id(0), None); // 0 is PID terminator
        assert_eq!(ProcessField::from_id(999), None);
        assert_eq!(ProcessField::from_id(u32::MAX), None);
    }

    #[test]
    fn test_process_field_to_id_common_fields() {
        assert_eq!(ProcessField::Pid.to_id(), 0); // Special: terminator
        assert_eq!(ProcessField::Command.to_id(), 1);
        assert_eq!(ProcessField::State.to_id(), 2);
        assert_eq!(ProcessField::Ppid.to_id(), 3);
        assert_eq!(ProcessField::Priority.to_id(), 18);
        assert_eq!(ProcessField::Nice.to_id(), 19);
        assert_eq!(ProcessField::PercentCpu.to_id(), 47);
        assert_eq!(ProcessField::PercentMem.to_id(), 48);
        assert_eq!(ProcessField::User.to_id(), 49);
        assert_eq!(ProcessField::Time.to_id(), 50);
    }

    #[test]
    fn test_process_field_id_roundtrip() {
        // Test that from_id(to_id(field)) == field for all fields except PID
        for field in ProcessField::all() {
            if field == ProcessField::Pid {
                // PID is special (id=0, which is terminator)
                continue;
            }
            let id = field.to_id();
            let recovered = ProcessField::from_id(id);
            assert_eq!(
                recovered,
                Some(field),
                "ID roundtrip failed for {field:?} (id={id})"
            );
        }
    }

    #[test]
    fn test_process_field_default_sort_desc_cpu_mem_fields() {
        // CPU and memory fields should sort descending (highest first)
        assert!(ProcessField::PercentCpu.default_sort_desc());
        assert!(ProcessField::PercentMem.default_sort_desc());
        assert!(ProcessField::PercentNormCpu.default_sort_desc());
        assert!(ProcessField::MSize.default_sort_desc());
        assert!(ProcessField::MResident.default_sort_desc());
        assert!(ProcessField::Time.default_sort_desc());
        assert!(ProcessField::Minflt.default_sort_desc());
        assert!(ProcessField::Majflt.default_sort_desc());
        assert!(ProcessField::Nlwp.default_sort_desc());
    }

    #[test]
    fn test_process_field_default_sort_desc_ascending_fields() {
        // PID-like fields should sort ascending
        assert!(!ProcessField::Pid.default_sort_desc());
        assert!(!ProcessField::Ppid.default_sort_desc());
        assert!(!ProcessField::Pgrp.default_sort_desc());
        assert!(!ProcessField::Session.default_sort_desc());
        assert!(!ProcessField::Tpgid.default_sort_desc());
        assert!(!ProcessField::Tgid.default_sort_desc());

        // Name/text fields should sort ascending
        assert!(!ProcessField::Command.default_sort_desc());
        assert!(!ProcessField::User.default_sort_desc());
        assert!(!ProcessField::State.default_sort_desc());
        assert!(!ProcessField::Nice.default_sort_desc());
        assert!(!ProcessField::Priority.default_sort_desc());
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn test_process_field_default_sort_desc_linux_fields() {
        // I/O and memory fields should sort descending
        assert!(ProcessField::IORate.default_sort_desc());
        assert!(ProcessField::IOReadRate.default_sort_desc());
        assert!(ProcessField::IOWriteRate.default_sort_desc());
        assert!(ProcessField::MShare.default_sort_desc());
        assert!(ProcessField::Oom.default_sort_desc());
        assert!(ProcessField::Ctxt.default_sort_desc());
    }

    #[test]
    fn test_process_field_is_pid_column() {
        // These are PID columns
        assert!(ProcessField::Pid.is_pid_column());
        assert!(ProcessField::Ppid.is_pid_column());
        assert!(ProcessField::Pgrp.is_pid_column());
        assert!(ProcessField::Session.is_pid_column());
        assert!(ProcessField::Tpgid.is_pid_column());
        assert!(ProcessField::Tgid.is_pid_column());

        // These are NOT PID columns
        assert!(!ProcessField::Command.is_pid_column());
        assert!(!ProcessField::User.is_pid_column());
        assert!(!ProcessField::PercentCpu.is_pid_column());
        assert!(!ProcessField::PercentMem.is_pid_column());
        assert!(!ProcessField::Nice.is_pid_column());
        assert!(!ProcessField::Time.is_pid_column());
        assert!(!ProcessField::StUid.is_pid_column());
    }

    #[test]
    fn test_process_field_default() {
        // Default should be PercentCpu
        let default: ProcessField = Default::default();
        assert_eq!(default, ProcessField::PercentCpu);
    }

    #[test]
    fn test_process_field_clone_copy() {
        let field = ProcessField::Pid;
        let cloned = field;
        let copied = field;
        assert_eq!(field, cloned);
        assert_eq!(field, copied);
    }

    #[test]
    fn test_process_field_debug() {
        let debug_str = format!("{:?}", ProcessField::Pid);
        assert_eq!(debug_str, "Pid");

        let debug_str = format!("{:?}", ProcessField::PercentCpu);
        assert_eq!(debug_str, "PercentCpu");
    }

    #[test]
    fn test_process_field_hash() {
        use std::collections::HashSet;

        let mut set = HashSet::new();
        set.insert(ProcessField::Pid);
        set.insert(ProcessField::Command);
        set.insert(ProcessField::Pid); // Duplicate

        assert_eq!(set.len(), 2);
        assert!(set.contains(&ProcessField::Pid));
        assert!(set.contains(&ProcessField::Command));
    }

    // ==================== Tree Building Tests ====================

    #[test]
    fn test_tree_building() {
        let mut pl = ProcessList::new();

        // Create a simple tree: 1 (root) -> 2, 5; 2 -> 3, 4
        let mut p1 = Process::new(1);
        p1.ppid = 0;
        p1.comm = Some("root".to_string());
        pl.add(p1, 0);

        let mut p2 = Process::new(2);
        p2.ppid = 1;
        p2.comm = Some("child1".to_string());
        pl.add(p2, 0);

        let mut p3 = Process::new(3);
        p3.ppid = 2;
        p3.comm = Some("grandchild1".to_string());
        pl.add(p3, 0);

        let mut p4 = Process::new(4);
        p4.ppid = 2;
        p4.comm = Some("grandchild2".to_string());
        pl.add(p4, 0);

        let mut p5 = Process::new(5);
        p5.ppid = 1;
        p5.comm = Some("child2".to_string());
        pl.add(p5, 0);

        pl.build_tree(ProcessField::Pid, true);

        println!("tree_display_order: {:?}", pl.tree_display_order);
        for pid in &pl.tree_display_order {
            let p = pl.get(*pid).unwrap();
            println!(
                "  PID {} (ppid={}) indent={} depth={} is_root={} is_visible={}",
                p.pid, p.ppid, p.indent, p.tree_depth, p.is_root, p.is_visible
            );
        }

        // Expected tree structure:
        // 1 (root, indent=0, depth=0)
        //   2 (child, indent=1, depth=1)
        //     3 (grandchild, indent=3, depth=2)
        //     4 (last grandchild, indent=-3, depth=2)
        //   5 (last child, indent=-1, depth=1)

        assert_eq!(pl.tree_display_order, vec![1, 2, 3, 4, 5]);

        // Check root
        let p1 = pl.get(1).unwrap();
        assert_eq!(p1.indent, 0);
        assert_eq!(p1.tree_depth, 0);
        assert!(p1.is_root);

        // Check first child (not last)
        let p2 = pl.get(2).unwrap();
        assert_eq!(p2.indent, 1);
        assert_eq!(p2.tree_depth, 1);

        // Check grandchild (not last)
        let p3 = pl.get(3).unwrap();
        assert_eq!(p3.indent, 3); // 1 | (1 << 1) = 3
        assert_eq!(p3.tree_depth, 2);

        // Check last grandchild
        let p4 = pl.get(4).unwrap();
        assert_eq!(p4.indent, -3); // negative indicates last
        assert_eq!(p4.tree_depth, 2);

        // Check last child
        let p5 = pl.get(5).unwrap();
        assert_eq!(p5.indent, -1); // negative indicates last
        assert_eq!(p5.tree_depth, 1);
    }

    #[test]
    fn test_macos_like_tree() {
        // Simulate macOS-like scenario:
        // 1 (launchd, ppid=0) -> many direct children, some with their own children
        let mut pl = ProcessList::new();

        // launchd (PID 1)
        let mut p1 = Process::new(1);
        p1.ppid = 0;
        p1.comm = Some("launchd".to_string());
        pl.add(p1, 0);

        // Direct children of launchd
        let mut p100 = Process::new(100);
        p100.ppid = 1;
        p100.comm = Some("logd".to_string());
        pl.add(p100, 0);

        // Slack main (direct child of launchd)
        let mut p5259 = Process::new(5259);
        p5259.ppid = 1;
        p5259.comm = Some("Slack".to_string());
        pl.add(p5259, 0);

        // Slack helpers (children of Slack main)
        let mut p5268 = Process::new(5268);
        p5268.ppid = 5259;
        p5268.comm = Some("Slack Helper (GPU)".to_string());
        pl.add(p5268, 0);

        let mut p5269 = Process::new(5269);
        p5269.ppid = 5259;
        p5269.comm = Some("Slack Helper".to_string());
        pl.add(p5269, 0);

        let mut p5270 = Process::new(5270);
        p5270.ppid = 5259;
        p5270.comm = Some("Slack Helper (Renderer)".to_string());
        pl.add(p5270, 0);

        // Another direct child of launchd (after Slack in PID order)
        let mut p6000 = Process::new(6000);
        p6000.ppid = 1;
        p6000.comm = Some("other".to_string());
        pl.add(p6000, 0);

        pl.build_tree(ProcessField::Pid, true);

        println!("\nMacOS-like tree:");
        println!("tree_display_order: {:?}", pl.tree_display_order);
        for pid in &pl.tree_display_order {
            let p = pl.get(*pid).unwrap();
            let indent_str = "  ".repeat(p.tree_depth as usize);
            println!(
                "{}PID {} ({}) indent={} depth={} is_root={}",
                indent_str,
                p.pid,
                p.comm.as_deref().unwrap_or("?"),
                p.indent,
                p.tree_depth,
                p.is_root
            );
        }

        // Verify tree structure
        // launchd should be root
        let launchd = pl.get(1).unwrap();
        assert!(launchd.is_root);
        assert_eq!(launchd.indent, 0);

        // Slack main should be a child of launchd (depth 1)
        let slack = pl.get(5259).unwrap();
        assert!(!slack.is_root);
        assert_eq!(slack.tree_depth, 1);
        assert!(
            slack.indent != 0,
            "Slack main should have indent != 0, got {}",
            slack.indent
        );

        // Slack helpers should be children of Slack (depth 2)
        let helper_gpu = pl.get(5268).unwrap();
        assert_eq!(helper_gpu.tree_depth, 2);
        assert!(
            helper_gpu.indent != 0,
            "Slack Helper GPU should have indent != 0"
        );

        let helper = pl.get(5269).unwrap();
        assert_eq!(helper.tree_depth, 2);

        let helper_renderer = pl.get(5270).unwrap();
        assert_eq!(helper_renderer.tree_depth, 2);
        // Last child should have negative indent
        assert!(
            helper_renderer.indent < 0,
            "Last Slack helper should have negative indent"
        );
    }

    #[test]
    fn test_tree_without_pid_1() {
        // Simulate macOS scenario where we can't see PID 1 (launchd)
        // but processes have ppid = 1
        let mut pl = ProcessList::new();

        // NO PID 1 - we don't have permission to see it

        // Direct children of launchd (ppid=1)
        let mut p100 = Process::new(100);
        p100.ppid = 1;
        p100.comm = Some("logd".to_string());
        pl.add(p100, 0);

        let mut p200 = Process::new(200);
        p200.ppid = 1;
        p200.comm = Some("configd".to_string());
        pl.add(p200, 0);

        // Process with child
        let mut p5259 = Process::new(5259);
        p5259.ppid = 1;
        p5259.comm = Some("Slack".to_string());
        pl.add(p5259, 0);

        // Slack's children
        let mut p5268 = Process::new(5268);
        p5268.ppid = 5259;
        p5268.comm = Some("Slack Helper".to_string());
        pl.add(p5268, 0);

        let mut p5269 = Process::new(5269);
        p5269.ppid = 5259;
        p5269.comm = Some("Slack Helper 2".to_string());
        pl.add(p5269, 0);

        pl.build_tree(ProcessField::Pid, true);

        println!("\nTree without PID 1:");
        println!("tree_display_order: {:?}", pl.tree_display_order);
        for pid in &pl.tree_display_order {
            let p = pl.get(*pid).unwrap();
            let indent_str = "  ".repeat(p.tree_depth as usize);
            println!(
                "{}PID {} ({}) indent={} depth={} is_root={}",
                indent_str,
                p.pid,
                p.comm.as_deref().unwrap_or("?"),
                p.indent,
                p.tree_depth,
                p.is_root
            );
        }

        // Processes with ppid=1 should be treated as top-level children (depth 1)
        // since PID 1 doesn't exist in our list
        let logd = pl.get(100).unwrap();
        assert!(!logd.is_root, "logd should NOT be marked as root");
        assert_eq!(logd.tree_depth, 1, "logd should be at depth 1");
        assert!(logd.indent != 0, "logd should have non-zero indent");

        let slack = pl.get(5259).unwrap();
        assert!(!slack.is_root, "Slack should NOT be marked as root");
        assert_eq!(slack.tree_depth, 1, "Slack should be at depth 1");
        assert!(slack.indent != 0, "Slack should have non-zero indent");

        // Slack's children should be at depth 2
        let helper = pl.get(5268).unwrap();
        assert_eq!(helper.tree_depth, 2, "Slack helper should be at depth 2");
        assert!(
            helper.indent != 0,
            "Slack helper should have non-zero indent"
        );
    }
}
