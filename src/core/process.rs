//! Process representation
//!
//! This module contains the Process struct and related types that represent
//! a single process in the system.

#![allow(clippy::too_many_arguments)] // Tree building functions have many parameters

use std::cmp::Ordering;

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
            ProcessState::Unknown => '?',
            ProcessState::Runnable => 'R',
            ProcessState::Running => 'R',
            ProcessState::Queued => 'Q',
            ProcessState::Waiting => 'S',
            ProcessState::UninterruptibleWait => 'D',
            ProcessState::Blocked => 'D',
            ProcessState::Paging => 'W',
            ProcessState::Stopped => 'T',
            ProcessState::Traced => 't',
            ProcessState::Zombie => 'Z',
            ProcessState::Defunct => 'X',
            ProcessState::Idle => 'I',
            ProcessState::Sleeping => 'S',
        }
    }

    /// Get a description of the process state
    pub fn description(self) -> &'static str {
        match self {
            ProcessState::Unknown => "Unknown",
            ProcessState::Runnable => "Runnable",
            ProcessState::Running => "Running",
            ProcessState::Queued => "Queued",
            ProcessState::Waiting => "Waiting",
            ProcessState::UninterruptibleWait => "Uninterruptible Wait",
            ProcessState::Blocked => "Blocked",
            ProcessState::Paging => "Paging",
            ProcessState::Stopped => "Stopped",
            ProcessState::Traced => "Traced",
            ProcessState::Zombie => "Zombie",
            ProcessState::Defunct => "Defunct",
            ProcessState::Idle => "Idle",
            ProcessState::Sleeping => "Sleeping",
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
        /// Read /proc/[pid]/statm for shared/text/data memory
        const STATM        = 0x0040_0000;
    }
}

#[cfg(target_os = "linux")]
impl ScanFlags {
    /// Compute scan flags from a list of process fields.
    /// This ORs together the flags required by each field.
    pub fn from_fields(fields: &[ProcessField]) -> Self {
        let mut flags = ScanFlags::empty();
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
    pub fn all() -> Vec<ProcessField> {
        #[allow(unused_mut)] // only extended on platforms with extra fields
        let mut fields = vec![
            // Common fields (all platforms)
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

        // Linux-specific fields
        #[cfg(target_os = "linux")]
        {
            fields.extend([
                ProcessField::Cminflt,
                ProcessField::Cmajflt,
                ProcessField::Utime,
                ProcessField::Stime,
                ProcessField::Cutime,
                ProcessField::Cstime,
                ProcessField::MShare,
                ProcessField::MText,
                ProcessField::MData,
                ProcessField::MLib,
                ProcessField::Rchar,
                ProcessField::Wchar,
                ProcessField::Syscr,
                ProcessField::Syscw,
                ProcessField::Rbytes,
                ProcessField::Wbytes,
                ProcessField::Cnclwb,
                ProcessField::IOReadRate,
                ProcessField::IOWriteRate,
                ProcessField::IORate,
                ProcessField::CGroup,
                ProcessField::Oom,
                ProcessField::IOPriority,
                ProcessField::PercentCpuDelay,
                ProcessField::PercentIODelay,
                ProcessField::PercentSwapDelay,
                ProcessField::MPss,
                ProcessField::MSwap,
                ProcessField::MPsswp,
                ProcessField::Ctxt,
                ProcessField::SecAttr,
                ProcessField::AutogroupId,
                ProcessField::AutogroupNice,
                ProcessField::CCGroup,
                ProcessField::Container,
                ProcessField::MPriv,
                ProcessField::GpuTime,
                ProcessField::GpuPercent,
                ProcessField::IsContainer,
            ]);
        }

        // macOS-specific fields
        #[cfg(target_os = "macos")]
        {
            fields.push(ProcessField::Translated);
        }

        fields
    }

    /// Get the name of a process field (matches C htop naming convention)
    pub fn name(self) -> &'static str {
        match self {
            // Common fields
            ProcessField::Pid => "PID",
            ProcessField::Command => "Command",
            ProcessField::State => "STATE",
            ProcessField::Ppid => "PPID",
            ProcessField::Pgrp => "PGRP",
            ProcessField::Session => "SESSION",
            ProcessField::Tty => "TTY",
            ProcessField::Tpgid => "TPGID",
            ProcessField::Minflt => "MINFLT",
            ProcessField::Majflt => "MAJFLT",
            ProcessField::Priority => "PRIORITY",
            ProcessField::Nice => "NICE",
            ProcessField::Starttime => "STARTTIME",
            ProcessField::Processor => "PROCESSOR",
            ProcessField::MSize => "M_VIRT",
            ProcessField::MResident => "M_RESIDENT",
            ProcessField::StUid => "ST_UID",
            ProcessField::PercentCpu => "PERCENT_CPU",
            ProcessField::PercentMem => "PERCENT_MEM",
            ProcessField::User => "USER",
            ProcessField::Time => "TIME",
            ProcessField::Nlwp => "NLWP",
            ProcessField::Tgid => "TGID",
            ProcessField::PercentNormCpu => "PERCENT_NORM_CPU",
            ProcessField::Elapsed => "ELAPSED",
            ProcessField::SchedulerPolicy => "SCHEDULERPOLICY",
            ProcessField::ProcComm => "COMM",
            ProcessField::ProcExe => "EXE",
            ProcessField::Cwd => "CWD",

            // Linux-specific fields
            #[cfg(target_os = "linux")]
            ProcessField::Cminflt => "CMINFLT",
            #[cfg(target_os = "linux")]
            ProcessField::Cmajflt => "CMAJFLT",
            #[cfg(target_os = "linux")]
            ProcessField::Utime => "UTIME",
            #[cfg(target_os = "linux")]
            ProcessField::Stime => "STIME",
            #[cfg(target_os = "linux")]
            ProcessField::Cutime => "CUTIME",
            #[cfg(target_os = "linux")]
            ProcessField::Cstime => "CSTIME",
            #[cfg(target_os = "linux")]
            ProcessField::MShare => "M_SHARE",
            #[cfg(target_os = "linux")]
            ProcessField::MText => "M_TRS",
            #[cfg(target_os = "linux")]
            ProcessField::MData => "M_DRS",
            #[cfg(target_os = "linux")]
            ProcessField::MLib => "M_LRS",
            #[cfg(target_os = "linux")]
            ProcessField::Rchar => "RCHAR",
            #[cfg(target_os = "linux")]
            ProcessField::Wchar => "WCHAR",
            #[cfg(target_os = "linux")]
            ProcessField::Syscr => "SYSCR",
            #[cfg(target_os = "linux")]
            ProcessField::Syscw => "SYSCW",
            #[cfg(target_os = "linux")]
            ProcessField::Rbytes => "RBYTES",
            #[cfg(target_os = "linux")]
            ProcessField::Wbytes => "WBYTES",
            #[cfg(target_os = "linux")]
            ProcessField::Cnclwb => "CNCLWB",
            #[cfg(target_os = "linux")]
            ProcessField::IOReadRate => "IO_READ_RATE",
            #[cfg(target_os = "linux")]
            ProcessField::IOWriteRate => "IO_WRITE_RATE",
            #[cfg(target_os = "linux")]
            ProcessField::IORate => "IO_RATE",
            #[cfg(target_os = "linux")]
            ProcessField::CGroup => "CGROUP",
            #[cfg(target_os = "linux")]
            ProcessField::Oom => "OOM",
            #[cfg(target_os = "linux")]
            ProcessField::IOPriority => "IO_PRIORITY",
            #[cfg(target_os = "linux")]
            ProcessField::PercentCpuDelay => "PERCENT_CPU_DELAY",
            #[cfg(target_os = "linux")]
            ProcessField::PercentIODelay => "PERCENT_IO_DELAY",
            #[cfg(target_os = "linux")]
            ProcessField::PercentSwapDelay => "PERCENT_SWAP_DELAY",
            #[cfg(target_os = "linux")]
            ProcessField::MPss => "M_PSS",
            #[cfg(target_os = "linux")]
            ProcessField::MSwap => "M_SWAP",
            #[cfg(target_os = "linux")]
            ProcessField::MPsswp => "M_PSSWP",
            #[cfg(target_os = "linux")]
            ProcessField::Ctxt => "CTXT",
            #[cfg(target_os = "linux")]
            ProcessField::SecAttr => "SECATTR",
            #[cfg(target_os = "linux")]
            ProcessField::AutogroupId => "AUTOGROUP_ID",
            #[cfg(target_os = "linux")]
            ProcessField::AutogroupNice => "AUTOGROUP_NICE",
            #[cfg(target_os = "linux")]
            ProcessField::CCGroup => "CCGROUP",
            #[cfg(target_os = "linux")]
            ProcessField::Container => "CONTAINER",
            #[cfg(target_os = "linux")]
            ProcessField::MPriv => "M_PRIV",
            #[cfg(target_os = "linux")]
            ProcessField::GpuTime => "GPU_TIME",
            #[cfg(target_os = "linux")]
            ProcessField::GpuPercent => "GPU_PERCENT",
            #[cfg(target_os = "linux")]
            ProcessField::IsContainer => "ISCONTAINER",

            // macOS-specific fields
            #[cfg(target_os = "macos")]
            ProcessField::Translated => "TRANSLATED",
        }
    }

    /// Get the base title (without padding) for dynamic-width columns
    /// This is used by FieldWidths to create properly padded titles
    pub fn base_title(self) -> &'static str {
        match self {
            // PID columns - base title without padding
            ProcessField::Pid => "PID",
            ProcessField::Ppid => "PPID",
            ProcessField::Pgrp => "PGRP",
            ProcessField::Session => "SID",
            ProcessField::Tpgid => "TPGID",
            ProcessField::Tgid => "TGID",
            // UID column
            ProcessField::StUid => "UID",
            // Auto-width columns
            ProcessField::PercentCpu => "CPU%",
            ProcessField::PercentNormCpu => "NCPU%",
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
            ProcessField::Pid => "  PID ",
            ProcessField::Command => "Command ",
            ProcessField::State => "S ",
            ProcessField::Ppid => " PPID ",
            ProcessField::Pgrp => " PGRP ",
            ProcessField::Session => "  SID ",
            ProcessField::Tty => "TTY      ",
            ProcessField::Tpgid => "TPGID ",
            ProcessField::Minflt => "     MINFLT ",
            ProcessField::Majflt => "     MAJFLT ",
            ProcessField::Priority => "PRI ",
            ProcessField::Nice => " NI ",
            ProcessField::Starttime => "START ",
            ProcessField::Processor => "CPU ",
            ProcessField::MSize => " VIRT ",
            ProcessField::MResident => "  RES ",
            ProcessField::StUid => "  UID ",
            ProcessField::PercentCpu => " CPU%",
            ProcessField::PercentMem => "MEM% ",
            ProcessField::User => "USER       ",
            ProcessField::Time => "  TIME+  ",
            ProcessField::Nlwp => "NLWP ",
            ProcessField::Tgid => " TGID ",
            ProcessField::PercentNormCpu => "NCPU%",
            ProcessField::Elapsed => "ELAPSED  ",
            ProcessField::SchedulerPolicy => "SCHED ",
            ProcessField::ProcComm => "COMM            ",
            ProcessField::ProcExe => "EXE             ",
            ProcessField::Cwd => "CWD                       ",

            // Linux-specific fields
            #[cfg(target_os = "linux")]
            ProcessField::Cminflt => "    CMINFLT ",
            #[cfg(target_os = "linux")]
            ProcessField::Cmajflt => "    CMAJFLT ",
            #[cfg(target_os = "linux")]
            ProcessField::Utime => " UTIME+  ",
            #[cfg(target_os = "linux")]
            ProcessField::Stime => " STIME+  ",
            #[cfg(target_os = "linux")]
            ProcessField::Cutime => " CUTIME+ ",
            #[cfg(target_os = "linux")]
            ProcessField::Cstime => " CSTIME+ ",
            #[cfg(target_os = "linux")]
            ProcessField::MShare => "  SHR ",
            #[cfg(target_os = "linux")]
            ProcessField::MText => " CODE ",
            #[cfg(target_os = "linux")]
            ProcessField::MData => " DATA ",
            #[cfg(target_os = "linux")]
            ProcessField::MLib => "  LIB ",
            #[cfg(target_os = "linux")]
            ProcessField::Rchar => "RCHAR ",
            #[cfg(target_os = "linux")]
            ProcessField::Wchar => "WCHAR ",
            #[cfg(target_os = "linux")]
            ProcessField::Syscr => "  READ_SYSC ",
            #[cfg(target_os = "linux")]
            ProcessField::Syscw => " WRITE_SYSC ",
            #[cfg(target_os = "linux")]
            ProcessField::Rbytes => " IO_R ",
            #[cfg(target_os = "linux")]
            ProcessField::Wbytes => " IO_W ",
            #[cfg(target_os = "linux")]
            ProcessField::Cnclwb => " IO_C ",
            #[cfg(target_os = "linux")]
            ProcessField::IOReadRate => "  DISK READ ",
            #[cfg(target_os = "linux")]
            ProcessField::IOWriteRate => " DISK WRITE ",
            #[cfg(target_os = "linux")]
            ProcessField::IORate => "   DISK R/W ",
            #[cfg(target_os = "linux")]
            ProcessField::CGroup => "CGROUP (raw)",
            #[cfg(target_os = "linux")]
            ProcessField::Oom => " OOM ",
            #[cfg(target_os = "linux")]
            ProcessField::IOPriority => "IO ",
            #[cfg(target_os = "linux")]
            ProcessField::PercentCpuDelay => "CPUD% ",
            #[cfg(target_os = "linux")]
            ProcessField::PercentIODelay => " IOD% ",
            #[cfg(target_os = "linux")]
            ProcessField::PercentSwapDelay => "SWPD% ",
            #[cfg(target_os = "linux")]
            ProcessField::MPss => "  PSS ",
            #[cfg(target_os = "linux")]
            ProcessField::MSwap => " SWAP ",
            #[cfg(target_os = "linux")]
            ProcessField::MPsswp => " PSSWP ",
            #[cfg(target_os = "linux")]
            ProcessField::Ctxt => " CTXT ",
            #[cfg(target_os = "linux")]
            ProcessField::SecAttr => "Security Attribute",
            #[cfg(target_os = "linux")]
            ProcessField::AutogroupId => "AGRP",
            #[cfg(target_os = "linux")]
            ProcessField::AutogroupNice => " ANI",
            #[cfg(target_os = "linux")]
            ProcessField::CCGroup => "CGROUP (compressed)",
            #[cfg(target_os = "linux")]
            ProcessField::Container => "CONTAINER",
            #[cfg(target_os = "linux")]
            ProcessField::MPriv => " PRIV ",
            #[cfg(target_os = "linux")]
            ProcessField::GpuTime => "GPU_TIME ",
            #[cfg(target_os = "linux")]
            ProcessField::GpuPercent => " GPU% ",
            #[cfg(target_os = "linux")]
            ProcessField::IsContainer => "CONT ",

            // macOS-specific fields
            #[cfg(target_os = "macos")]
            ProcessField::Translated => "T ",
        }
    }

    /// Get the description for a process field
    pub fn description(self) -> &'static str {
        match self {
            // Common fields
            ProcessField::Pid => "Process/thread ID",
            ProcessField::Command => "Command line (insert as last column only)",
            ProcessField::State => {
                "Process state (S sleeping, R running, D disk, Z zombie, T traced, W paging)"
            }
            ProcessField::Ppid => "Parent process ID",
            ProcessField::Pgrp => "Process group ID",
            ProcessField::Session => "Process's session ID",
            ProcessField::Tty => "Controlling terminal",
            ProcessField::Tpgid => "Process ID of the fg process group of the controlling terminal",
            ProcessField::Minflt => {
                "Number of minor faults which have not required loading a memory page from disk"
            }
            ProcessField::Majflt => {
                "Number of major faults which have required loading a memory page from disk"
            }
            ProcessField::Priority => "Kernel's internal priority for the process",
            ProcessField::Nice => {
                "Nice value (the higher the value, the more it lets other processes take priority)"
            }
            ProcessField::Starttime => "Time the process was started",
            ProcessField::Processor => "Id of the CPU the process last executed on",
            ProcessField::MSize => "Total program size in virtual memory",
            ProcessField::MResident => {
                "Resident set size, size of the text and data sections, plus stack usage"
            }
            ProcessField::StUid => "User ID of the process owner",
            ProcessField::PercentCpu => {
                "Percentage of the CPU time the process used in the last sampling"
            }
            ProcessField::PercentMem => {
                "Percentage of the memory the process is using, based on resident memory size"
            }
            ProcessField::User => {
                "Username of the process owner (or user ID if name cannot be determined)"
            }
            ProcessField::Time => "Total time the process has spent in user and system time",
            ProcessField::Nlwp => "Number of threads in the process",
            ProcessField::Tgid => "Thread group ID (i.e. process ID)",
            ProcessField::PercentNormCpu => {
                "Normalized percentage of the CPU time the process used in the last sampling (normalized by cpu count)"
            }
            ProcessField::Elapsed => "Time since the process was started",
            ProcessField::SchedulerPolicy => "Current scheduling policy of the process",
            ProcessField::ProcComm => "comm string of the process from /proc/[pid]/comm",
            ProcessField::ProcExe => "Basename of exe of the process from /proc/[pid]/exe",
            ProcessField::Cwd => "The current working directory of the process",

            // Linux-specific fields
            #[cfg(target_os = "linux")]
            ProcessField::Cminflt => "Children processes' minor faults",
            #[cfg(target_os = "linux")]
            ProcessField::Cmajflt => "Children processes' major faults",
            #[cfg(target_os = "linux")]
            ProcessField::Utime => "User CPU time - time the process spent executing in user mode",
            #[cfg(target_os = "linux")]
            ProcessField::Stime => {
                "System CPU time - time the kernel spent running system calls for this process"
            }
            #[cfg(target_os = "linux")]
            ProcessField::Cutime => "Children processes' user CPU time",
            #[cfg(target_os = "linux")]
            ProcessField::Cstime => "Children processes' system CPU time",
            #[cfg(target_os = "linux")]
            ProcessField::MShare => "Size of the process's shared pages",
            #[cfg(target_os = "linux")]
            ProcessField::MText => "Size of the .text segment of the process (CODE)",
            #[cfg(target_os = "linux")]
            ProcessField::MData => {
                "Size of the .data segment plus stack usage of the process (DATA)"
            }
            #[cfg(target_os = "linux")]
            ProcessField::MLib => "The library size of the process (calculated from memory maps)",
            #[cfg(target_os = "linux")]
            ProcessField::Rchar => "Number of bytes the process has read",
            #[cfg(target_os = "linux")]
            ProcessField::Wchar => "Number of bytes the process has written",
            #[cfg(target_os = "linux")]
            ProcessField::Syscr => "Number of read(2) syscalls for the process",
            #[cfg(target_os = "linux")]
            ProcessField::Syscw => "Number of write(2) syscalls for the process",
            #[cfg(target_os = "linux")]
            ProcessField::Rbytes => "Bytes of read(2) I/O for the process",
            #[cfg(target_os = "linux")]
            ProcessField::Wbytes => "Bytes of write(2) I/O for the process",
            #[cfg(target_os = "linux")]
            ProcessField::Cnclwb => "Bytes of cancelled write(2) I/O",
            #[cfg(target_os = "linux")]
            ProcessField::IOReadRate => {
                "The I/O rate of read(2) in bytes per second for the process"
            }
            #[cfg(target_os = "linux")]
            ProcessField::IOWriteRate => {
                "The I/O rate of write(2) in bytes per second for the process"
            }
            #[cfg(target_os = "linux")]
            ProcessField::IORate => "Total I/O rate in bytes per second",
            #[cfg(target_os = "linux")]
            ProcessField::CGroup => "Which cgroup the process is in",
            #[cfg(target_os = "linux")]
            ProcessField::Oom => "OOM (Out-of-Memory) killer score",
            #[cfg(target_os = "linux")]
            ProcessField::IOPriority => "I/O priority",
            #[cfg(target_os = "linux")]
            ProcessField::PercentCpuDelay => "CPU delay %",
            #[cfg(target_os = "linux")]
            ProcessField::PercentIODelay => "Block I/O delay %",
            #[cfg(target_os = "linux")]
            ProcessField::PercentSwapDelay => "Swapin delay %",
            #[cfg(target_os = "linux")]
            ProcessField::MPss => {
                "proportional set size, same as M_RESIDENT but each page is divided by the number of processes sharing it"
            }
            #[cfg(target_os = "linux")]
            ProcessField::MSwap => "Size of the process's swapped pages",
            #[cfg(target_os = "linux")]
            ProcessField::MPsswp => {
                "shows proportional swap share of this mapping, unlike \"Swap\", this does not take into account swapped out page of underlying shmem objects"
            }
            #[cfg(target_os = "linux")]
            ProcessField::Ctxt => {
                "Context switches (incremental sum of voluntary_ctxt_switches and nonvoluntary_ctxt_switches)"
            }
            #[cfg(target_os = "linux")]
            ProcessField::SecAttr => "Security attribute of the process (e.g. SELinux or AppArmor)",
            #[cfg(target_os = "linux")]
            ProcessField::AutogroupId => "The autogroup identifier of the process",
            #[cfg(target_os = "linux")]
            ProcessField::AutogroupNice => {
                "Nice value (the higher the value, the more other processes take priority) associated with the process autogroup"
            }
            #[cfg(target_os = "linux")]
            ProcessField::CCGroup => "Which cgroup the process is in (condensed to essentials)",
            #[cfg(target_os = "linux")]
            ProcessField::Container => {
                "Name of the container the process is in (guessed by heuristics)"
            }
            #[cfg(target_os = "linux")]
            ProcessField::MPriv => {
                "The private memory size of the process - resident set size minus shared memory"
            }
            #[cfg(target_os = "linux")]
            ProcessField::GpuTime => "Total GPU time",
            #[cfg(target_os = "linux")]
            ProcessField::GpuPercent => {
                "Percentage of the GPU time the process used in the last sampling"
            }
            #[cfg(target_os = "linux")]
            ProcessField::IsContainer => "Whether the process is running inside a child container",

            // macOS-specific fields
            #[cfg(target_os = "macos")]
            ProcessField::Translated => "Translation info (T translated, N native)",
        }
    }

    /// Get the scan flags required for this process field.
    /// These flags indicate which expensive /proc reads are needed.
    #[cfg(target_os = "linux")]
    pub fn flags(self) -> ScanFlags {
        match self {
            // IO fields require reading /proc/[pid]/io
            ProcessField::Rchar
            | ProcessField::Wchar
            | ProcessField::Syscr
            | ProcessField::Syscw
            | ProcessField::Rbytes
            | ProcessField::Wbytes
            | ProcessField::Cnclwb
            | ProcessField::IOReadRate
            | ProcessField::IOWriteRate
            | ProcessField::IORate => ScanFlags::IO,

            // CWD field requires reading /proc/[pid]/cwd
            ProcessField::Cwd => ScanFlags::CWD,

            // Scheduler policy requires sched_getscheduler syscall
            ProcessField::SchedulerPolicy => ScanFlags::SCHED_POLICY,

            // IO Priority requires ioprio_get syscall
            ProcessField::IOPriority => ScanFlags::IO_PRIORITY,

            // CGroup fields require reading /proc/[pid]/cgroup
            ProcessField::CGroup | ProcessField::CCGroup | ProcessField::Container => {
                ScanFlags::CGROUP
            }

            // OOM score requires reading /proc/[pid]/oom_score
            ProcessField::Oom => ScanFlags::OOM,

            // Delay accounting fields require netlink
            ProcessField::PercentCpuDelay
            | ProcessField::PercentIODelay
            | ProcessField::PercentSwapDelay => ScanFlags::DELAY_ACCT,

            // SMAPS fields require reading /proc/[pid]/smaps_rollup
            ProcessField::MPss | ProcessField::MSwap | ProcessField::MPsswp => ScanFlags::SMAPS,

            // Context switches require reading /proc/[pid]/status
            ProcessField::Ctxt => ScanFlags::CTXT,

            // Security attributes require reading /proc/[pid]/attr/current
            ProcessField::SecAttr => ScanFlags::SEC_ATTR,

            // Autogroup fields require reading /proc/[pid]/autogroup
            ProcessField::AutogroupId | ProcessField::AutogroupNice => ScanFlags::AUTOGROUP,

            // LRS (library size) requires reading /proc/[pid]/maps
            ProcessField::MLib => ScanFlags::LRS_FIX,

            // Container detection uses cgroup info
            ProcessField::IsContainer => ScanFlags::CONTAINER,

            // GPU fields require reading GPU-specific data
            ProcessField::GpuTime | ProcessField::GpuPercent => ScanFlags::GPU,

            // STATM fields require reading /proc/[pid]/statm
            ProcessField::MShare | ProcessField::MText | ProcessField::MData => ScanFlags::STATM,

            // All other fields have no special flags (cheap to read)
            _ => ScanFlags::empty(),
        }
    }

    /// Create a process field from a name string
    pub fn from_name(name: &str) -> Option<ProcessField> {
        let name_upper = name.to_uppercase();
        match name_upper.as_str() {
            // Common fields
            "PID" => Some(ProcessField::Pid),
            "COMMAND" => Some(ProcessField::Command),
            "S" | "STATE" => Some(ProcessField::State),
            "PPID" => Some(ProcessField::Ppid),
            "PGRP" => Some(ProcessField::Pgrp),
            "SID" | "SESSION" => Some(ProcessField::Session),
            "TTY" => Some(ProcessField::Tty),
            "TPGID" => Some(ProcessField::Tpgid),
            "MINFLT" => Some(ProcessField::Minflt),
            "MAJFLT" => Some(ProcessField::Majflt),
            "PRI" | "PRIORITY" => Some(ProcessField::Priority),
            "NI" | "NICE" => Some(ProcessField::Nice),
            "START" | "STARTTIME" => Some(ProcessField::Starttime),
            "CPU" | "PROCESSOR" => Some(ProcessField::Processor),
            "VIRT" | "M_VIRT" => Some(ProcessField::MSize),
            "RES" | "M_RESIDENT" => Some(ProcessField::MResident),
            "UID" | "ST_UID" => Some(ProcessField::StUid),
            "CPU%" | "PERCENT_CPU" => Some(ProcessField::PercentCpu),
            "MEM%" | "PERCENT_MEM" => Some(ProcessField::PercentMem),
            "USER" => Some(ProcessField::User),
            "TIME" | "TIME+" => Some(ProcessField::Time),
            "NLWP" => Some(ProcessField::Nlwp),
            "TGID" => Some(ProcessField::Tgid),
            "NCPU%" | "PERCENT_NORM_CPU" => Some(ProcessField::PercentNormCpu),
            "ELAPSED" => Some(ProcessField::Elapsed),
            "SCHED" | "SCHEDULERPOLICY" => Some(ProcessField::SchedulerPolicy),
            "COMM" => Some(ProcessField::ProcComm),
            "EXE" => Some(ProcessField::ProcExe),
            "CWD" => Some(ProcessField::Cwd),

            // Linux-specific fields
            #[cfg(target_os = "linux")]
            "CMINFLT" => Some(ProcessField::Cminflt),
            #[cfg(target_os = "linux")]
            "CMAJFLT" => Some(ProcessField::Cmajflt),
            #[cfg(target_os = "linux")]
            "UTIME" => Some(ProcessField::Utime),
            #[cfg(target_os = "linux")]
            "STIME" => Some(ProcessField::Stime),
            #[cfg(target_os = "linux")]
            "CUTIME" => Some(ProcessField::Cutime),
            #[cfg(target_os = "linux")]
            "CSTIME" => Some(ProcessField::Cstime),
            #[cfg(target_os = "linux")]
            "SHR" | "M_SHARE" => Some(ProcessField::MShare),
            #[cfg(target_os = "linux")]
            "CODE" | "M_TRS" => Some(ProcessField::MText),
            #[cfg(target_os = "linux")]
            "DATA" | "M_DRS" => Some(ProcessField::MData),
            #[cfg(target_os = "linux")]
            "LIB" | "M_LRS" => Some(ProcessField::MLib),
            #[cfg(target_os = "linux")]
            "RCHAR" => Some(ProcessField::Rchar),
            #[cfg(target_os = "linux")]
            "WCHAR" => Some(ProcessField::Wchar),
            #[cfg(target_os = "linux")]
            "SYSCR" | "READ_SYSC" => Some(ProcessField::Syscr),
            #[cfg(target_os = "linux")]
            "SYSCW" | "WRITE_SYSC" => Some(ProcessField::Syscw),
            #[cfg(target_os = "linux")]
            "RBYTES" | "IO_R" => Some(ProcessField::Rbytes),
            #[cfg(target_os = "linux")]
            "WBYTES" | "IO_W" => Some(ProcessField::Wbytes),
            #[cfg(target_os = "linux")]
            "CNCLWB" | "IO_C" => Some(ProcessField::Cnclwb),
            #[cfg(target_os = "linux")]
            "IO_READ_RATE" | "DISK_READ" => Some(ProcessField::IOReadRate),
            #[cfg(target_os = "linux")]
            "IO_WRITE_RATE" | "DISK_WRITE" => Some(ProcessField::IOWriteRate),
            #[cfg(target_os = "linux")]
            "IO_RATE" | "DISK_R/W" => Some(ProcessField::IORate),
            #[cfg(target_os = "linux")]
            "CGROUP" => Some(ProcessField::CGroup),
            #[cfg(target_os = "linux")]
            "OOM" => Some(ProcessField::Oom),
            #[cfg(target_os = "linux")]
            "IO" | "IO_PRIORITY" => Some(ProcessField::IOPriority),
            #[cfg(target_os = "linux")]
            "CPUD%" | "PERCENT_CPU_DELAY" => Some(ProcessField::PercentCpuDelay),
            #[cfg(target_os = "linux")]
            "IOD%" | "PERCENT_IO_DELAY" => Some(ProcessField::PercentIODelay),
            #[cfg(target_os = "linux")]
            "SWPD%" | "PERCENT_SWAP_DELAY" => Some(ProcessField::PercentSwapDelay),
            #[cfg(target_os = "linux")]
            "PSS" | "M_PSS" => Some(ProcessField::MPss),
            #[cfg(target_os = "linux")]
            "SWAP" | "M_SWAP" => Some(ProcessField::MSwap),
            #[cfg(target_os = "linux")]
            "PSSWP" | "M_PSSWP" => Some(ProcessField::MPsswp),
            #[cfg(target_os = "linux")]
            "CTXT" => Some(ProcessField::Ctxt),
            #[cfg(target_os = "linux")]
            "SECATTR" => Some(ProcessField::SecAttr),
            #[cfg(target_os = "linux")]
            "AGRP" | "AUTOGROUP_ID" => Some(ProcessField::AutogroupId),
            #[cfg(target_os = "linux")]
            "ANI" | "AUTOGROUP_NICE" => Some(ProcessField::AutogroupNice),
            #[cfg(target_os = "linux")]
            "CCGROUP" => Some(ProcessField::CCGroup),
            #[cfg(target_os = "linux")]
            "CONTAINER" => Some(ProcessField::Container),
            #[cfg(target_os = "linux")]
            "PRIV" | "M_PRIV" => Some(ProcessField::MPriv),
            #[cfg(target_os = "linux")]
            "GPU_TIME" => Some(ProcessField::GpuTime),
            #[cfg(target_os = "linux")]
            "GPU%" | "GPU_PERCENT" => Some(ProcessField::GpuPercent),
            #[cfg(target_os = "linux")]
            "CONT" | "ISCONTAINER" => Some(ProcessField::IsContainer),

            // macOS-specific fields
            #[cfg(target_os = "macos")]
            "T" | "TRANSLATED" => Some(ProcessField::Translated),

            _ => None,
        }
    }

    /// Should this field sort in descending order by default?
    pub fn default_sort_desc(self) -> bool {
        match self {
            // Common fields that sort descending
            ProcessField::PercentCpu
            | ProcessField::PercentMem
            | ProcessField::MSize
            | ProcessField::MResident
            | ProcessField::Time
            | ProcessField::Minflt
            | ProcessField::Majflt
            | ProcessField::Nlwp
            | ProcessField::PercentNormCpu => true,

            // Linux-specific fields that sort descending
            #[cfg(target_os = "linux")]
            ProcessField::Cminflt
            | ProcessField::Cmajflt
            | ProcessField::Utime
            | ProcessField::Stime
            | ProcessField::Cutime
            | ProcessField::Cstime
            | ProcessField::MShare
            | ProcessField::MText
            | ProcessField::MData
            | ProcessField::MLib
            | ProcessField::Rchar
            | ProcessField::Wchar
            | ProcessField::Syscr
            | ProcessField::Syscw
            | ProcessField::Rbytes
            | ProcessField::Wbytes
            | ProcessField::Cnclwb
            | ProcessField::IOReadRate
            | ProcessField::IOWriteRate
            | ProcessField::IORate
            | ProcessField::Oom
            | ProcessField::PercentCpuDelay
            | ProcessField::PercentIODelay
            | ProcessField::PercentSwapDelay
            | ProcessField::MPss
            | ProcessField::MSwap
            | ProcessField::MPsswp
            | ProcessField::Ctxt
            | ProcessField::MPriv
            | ProcessField::GpuTime
            | ProcessField::GpuPercent => true,

            _ => false,
        }
    }

    /// Check if this field is a PID column (should use PID width formatting)
    pub fn is_pid_column(self) -> bool {
        matches!(
            self,
            ProcessField::Pid
                | ProcessField::Ppid
                | ProcessField::Pgrp
                | ProcessField::Session
                | ProcessField::Tpgid
                | ProcessField::Tgid
        )
    }

    /// Create a ProcessField from its numeric ID (matches C htop field IDs)
    pub fn from_id(id: u32) -> Option<ProcessField> {
        match id {
            // Common fields
            1 => Some(ProcessField::Command),
            2 => Some(ProcessField::State),
            3 => Some(ProcessField::Ppid),
            4 => Some(ProcessField::Pgrp),
            5 => Some(ProcessField::Session),
            6 => Some(ProcessField::Tty),
            7 => Some(ProcessField::Tpgid),
            9 => Some(ProcessField::Minflt),
            10 => Some(ProcessField::Majflt),
            18 => Some(ProcessField::Priority),
            19 => Some(ProcessField::Nice),
            21 => Some(ProcessField::Starttime),
            38 => Some(ProcessField::Processor),
            39 => Some(ProcessField::MSize),
            40 => Some(ProcessField::MResident),
            46 => Some(ProcessField::StUid),
            47 => Some(ProcessField::PercentCpu),
            48 => Some(ProcessField::PercentMem),
            49 => Some(ProcessField::User),
            50 => Some(ProcessField::Time),
            51 => Some(ProcessField::Nlwp),
            52 => Some(ProcessField::Tgid),
            53 => Some(ProcessField::PercentNormCpu),
            54 => Some(ProcessField::Elapsed),
            55 => Some(ProcessField::SchedulerPolicy),
            124 => Some(ProcessField::ProcComm),
            125 => Some(ProcessField::ProcExe),
            126 => Some(ProcessField::Cwd),

            // Linux-specific fields
            #[cfg(target_os = "linux")]
            11 => Some(ProcessField::Cminflt),
            #[cfg(target_os = "linux")]
            13 => Some(ProcessField::Cmajflt),
            #[cfg(target_os = "linux")]
            14 => Some(ProcessField::Utime),
            #[cfg(target_os = "linux")]
            15 => Some(ProcessField::Stime),
            #[cfg(target_os = "linux")]
            16 => Some(ProcessField::Cutime),
            #[cfg(target_os = "linux")]
            17 => Some(ProcessField::Cstime),
            #[cfg(target_os = "linux")]
            41 => Some(ProcessField::MShare),
            #[cfg(target_os = "linux")]
            42 => Some(ProcessField::MText),
            #[cfg(target_os = "linux")]
            43 => Some(ProcessField::MData),
            #[cfg(target_os = "linux")]
            44 => Some(ProcessField::MLib),
            #[cfg(target_os = "linux")]
            103 => Some(ProcessField::Rchar),
            #[cfg(target_os = "linux")]
            104 => Some(ProcessField::Wchar),
            #[cfg(target_os = "linux")]
            105 => Some(ProcessField::Syscr),
            #[cfg(target_os = "linux")]
            106 => Some(ProcessField::Syscw),
            #[cfg(target_os = "linux")]
            107 => Some(ProcessField::Rbytes),
            #[cfg(target_os = "linux")]
            108 => Some(ProcessField::Wbytes),
            #[cfg(target_os = "linux")]
            109 => Some(ProcessField::Cnclwb),
            #[cfg(target_os = "linux")]
            110 => Some(ProcessField::IOReadRate),
            #[cfg(target_os = "linux")]
            111 => Some(ProcessField::IOWriteRate),
            #[cfg(target_os = "linux")]
            112 => Some(ProcessField::IORate),
            #[cfg(target_os = "linux")]
            113 => Some(ProcessField::CGroup),
            #[cfg(target_os = "linux")]
            114 => Some(ProcessField::Oom),
            #[cfg(target_os = "linux")]
            115 => Some(ProcessField::IOPriority),
            #[cfg(target_os = "linux")]
            116 => Some(ProcessField::PercentCpuDelay),
            #[cfg(target_os = "linux")]
            117 => Some(ProcessField::PercentIODelay),
            #[cfg(target_os = "linux")]
            118 => Some(ProcessField::PercentSwapDelay),
            #[cfg(target_os = "linux")]
            119 => Some(ProcessField::MPss),
            #[cfg(target_os = "linux")]
            120 => Some(ProcessField::MSwap),
            #[cfg(target_os = "linux")]
            121 => Some(ProcessField::MPsswp),
            #[cfg(target_os = "linux")]
            122 => Some(ProcessField::Ctxt),
            #[cfg(target_os = "linux")]
            123 => Some(ProcessField::SecAttr),
            #[cfg(target_os = "linux")]
            127 => Some(ProcessField::AutogroupId),
            #[cfg(target_os = "linux")]
            128 => Some(ProcessField::AutogroupNice),
            #[cfg(target_os = "linux")]
            129 => Some(ProcessField::CCGroup),
            #[cfg(target_os = "linux")]
            130 => Some(ProcessField::Container),
            #[cfg(target_os = "linux")]
            131 => Some(ProcessField::MPriv),
            #[cfg(target_os = "linux")]
            132 => Some(ProcessField::GpuTime),
            #[cfg(target_os = "linux")]
            133 => Some(ProcessField::GpuPercent),
            #[cfg(target_os = "linux")]
            134 => Some(ProcessField::IsContainer),

            // macOS-specific fields
            #[cfg(target_os = "macos")]
            100 => Some(ProcessField::Translated),

            _ => None,
        }
    }

    /// Get the numeric ID of this field (matches C htop field IDs)
    pub fn to_id(self) -> u32 {
        match self {
            // Common fields
            ProcessField::Pid => 0, // 0 is special (terminator)
            ProcessField::Command => 1,
            ProcessField::State => 2,
            ProcessField::Ppid => 3,
            ProcessField::Pgrp => 4,
            ProcessField::Session => 5,
            ProcessField::Tty => 6,
            ProcessField::Tpgid => 7,
            ProcessField::Minflt => 9,
            ProcessField::Majflt => 10,
            ProcessField::Priority => 18,
            ProcessField::Nice => 19,
            ProcessField::Starttime => 21,
            ProcessField::Processor => 38,
            ProcessField::MSize => 39,
            ProcessField::MResident => 40,
            ProcessField::StUid => 46,
            ProcessField::PercentCpu => 47,
            ProcessField::PercentMem => 48,
            ProcessField::User => 49,
            ProcessField::Time => 50,
            ProcessField::Nlwp => 51,
            ProcessField::Tgid => 52,
            ProcessField::PercentNormCpu => 53,
            ProcessField::Elapsed => 54,
            ProcessField::SchedulerPolicy => 55,
            ProcessField::ProcComm => 124,
            ProcessField::ProcExe => 125,
            ProcessField::Cwd => 126,

            // Linux-specific fields
            #[cfg(target_os = "linux")]
            ProcessField::Cminflt => 11,
            #[cfg(target_os = "linux")]
            ProcessField::Cmajflt => 13,
            #[cfg(target_os = "linux")]
            ProcessField::Utime => 14,
            #[cfg(target_os = "linux")]
            ProcessField::Stime => 15,
            #[cfg(target_os = "linux")]
            ProcessField::Cutime => 16,
            #[cfg(target_os = "linux")]
            ProcessField::Cstime => 17,
            #[cfg(target_os = "linux")]
            ProcessField::MShare => 41,
            #[cfg(target_os = "linux")]
            ProcessField::MText => 42,
            #[cfg(target_os = "linux")]
            ProcessField::MData => 43,
            #[cfg(target_os = "linux")]
            ProcessField::MLib => 44,
            #[cfg(target_os = "linux")]
            ProcessField::Rchar => 103,
            #[cfg(target_os = "linux")]
            ProcessField::Wchar => 104,
            #[cfg(target_os = "linux")]
            ProcessField::Syscr => 105,
            #[cfg(target_os = "linux")]
            ProcessField::Syscw => 106,
            #[cfg(target_os = "linux")]
            ProcessField::Rbytes => 107,
            #[cfg(target_os = "linux")]
            ProcessField::Wbytes => 108,
            #[cfg(target_os = "linux")]
            ProcessField::Cnclwb => 109,
            #[cfg(target_os = "linux")]
            ProcessField::IOReadRate => 110,
            #[cfg(target_os = "linux")]
            ProcessField::IOWriteRate => 111,
            #[cfg(target_os = "linux")]
            ProcessField::IORate => 112,
            #[cfg(target_os = "linux")]
            ProcessField::CGroup => 113,
            #[cfg(target_os = "linux")]
            ProcessField::Oom => 114,
            #[cfg(target_os = "linux")]
            ProcessField::IOPriority => 115,
            #[cfg(target_os = "linux")]
            ProcessField::PercentCpuDelay => 116,
            #[cfg(target_os = "linux")]
            ProcessField::PercentIODelay => 117,
            #[cfg(target_os = "linux")]
            ProcessField::PercentSwapDelay => 118,
            #[cfg(target_os = "linux")]
            ProcessField::MPss => 119,
            #[cfg(target_os = "linux")]
            ProcessField::MSwap => 120,
            #[cfg(target_os = "linux")]
            ProcessField::MPsswp => 121,
            #[cfg(target_os = "linux")]
            ProcessField::Ctxt => 122,
            #[cfg(target_os = "linux")]
            ProcessField::SecAttr => 123,
            #[cfg(target_os = "linux")]
            ProcessField::AutogroupId => 127,
            #[cfg(target_os = "linux")]
            ProcessField::AutogroupNice => 128,
            #[cfg(target_os = "linux")]
            ProcessField::CCGroup => 129,
            #[cfg(target_os = "linux")]
            ProcessField::Container => 130,
            #[cfg(target_os = "linux")]
            ProcessField::MPriv => 131,
            #[cfg(target_os = "linux")]
            ProcessField::GpuTime => 132,
            #[cfg(target_os = "linux")]
            ProcessField::GpuPercent => 133,
            #[cfg(target_os = "linux")]
            ProcessField::IsContainer => 134,

            // macOS-specific fields
            #[cfg(target_os = "macos")]
            ProcessField::Translated => 100,
        }
    }
}

/// Command line highlight flags - matches C htop's CMDLINE_HIGHLIGHT_FLAG_* constants
pub mod highlight_flags {
    pub const SEPARATOR: u32 = 0x00000001;
    pub const BASENAME: u32 = 0x00000002;
    pub const COMM: u32 = 0x00000004;
    pub const DELETED: u32 = 0x00000008;
    pub const PREFIXDIR: u32 = 0x00000010;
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

/// Order two rates, treating an unknown rate (NaN) as the lowest value so
/// rows that could not be read sort after real values in a descending list
#[cfg(target_os = "linux")]
fn compare_rate(a: f64, b: f64) -> Ordering {
    match (a.is_nan(), b.is_nan()) {
        (true, true) => Ordering::Equal,
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        (false, false) => a.partial_cmp(&b).unwrap_or(Ordering::Equal),
    }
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
    pub io_last_scan_time_ms: u64,     // Last scan time for rate calculation
    // Legacy aliases for compatibility
    pub io_read_rate: f64,
    pub io_write_rate: f64,

    // Delay accounting (Linux-specific, requires CONFIG_TASKSTATS)
    pub cpu_delay_percent: f32,    // CPU delay %
    pub blkio_delay_percent: f32,  // Block I/O delay %
    pub swapin_delay_percent: f32, // Swapin delay %

    // Context switches
    pub ctxt_switches: u64,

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
        Process {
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
            io_last_scan_time_ms: 0,
            io_read_rate: 0.0,
            io_write_rate: 0.0,
            cpu_delay_percent: f32::NAN,
            blkio_delay_percent: f32::NAN,
            swapin_delay_percent: f32::NAN,
            ctxt_switches: 0,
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

    /// Get the basename of the command
    pub fn get_basename(&self) -> &str {
        if let Some(ref cmdline) = self.cmdline
            && self.cmdline_basename_end > self.cmdline_basename_start
        {
            return &cmdline[self.cmdline_basename_start..self.cmdline_basename_end];
        }
        if let Some(ref comm) = self.comm {
            return comm.as_str();
        }
        "<unknown>"
    }

    /// Get the command starting from the basename (basename + arguments)
    /// This is used when showProgramPath is false - matches C htop behavior
    /// which shows cmdline[cmdlineBasenameStart..] (not just the basename)
    pub fn get_command_from_basename(&self) -> &str {
        if let Some(ref cmdline) = self.cmdline
            && self.cmdline_basename_start < cmdline.len()
        {
            return &cmdline[self.cmdline_basename_start..];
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
    pub fn compare_by_field(&self, other: &Process, field: ProcessField) -> Ordering {
        match field {
            ProcessField::Pid => self.pid.cmp(&other.pid),
            ProcessField::Ppid => self.ppid.cmp(&other.ppid),
            ProcessField::Pgrp => self.pgrp.cmp(&other.pgrp),
            ProcessField::Session => self.session.cmp(&other.session),
            ProcessField::User => self.user.cmp(&other.user),
            ProcessField::StUid => self.uid.cmp(&other.uid),
            ProcessField::State => (self.state as i32).cmp(&(other.state as i32)),
            ProcessField::Priority => self.priority.cmp(&other.priority),
            ProcessField::Nice => self.nice.cmp(&other.nice),
            ProcessField::Processor => self.processor.cmp(&other.processor),
            ProcessField::PercentCpu => self
                .percent_cpu
                .partial_cmp(&other.percent_cpu)
                .unwrap_or(Ordering::Equal),
            ProcessField::PercentMem => self
                .percent_mem
                .partial_cmp(&other.percent_mem)
                .unwrap_or(Ordering::Equal),
            ProcessField::Time => self.time.cmp(&other.time),
            ProcessField::MSize => self.m_virt.cmp(&other.m_virt),
            ProcessField::MResident => self.m_resident.cmp(&other.m_resident),
            #[cfg(target_os = "linux")]
            ProcessField::MShare => self.m_share.cmp(&other.m_share),
            ProcessField::Minflt => self.minflt.cmp(&other.minflt),
            ProcessField::Majflt => self.majflt.cmp(&other.majflt),
            ProcessField::Nlwp => self.nlwp.cmp(&other.nlwp),
            ProcessField::Starttime => self.starttime_ctime.cmp(&other.starttime_ctime),
            ProcessField::Command | ProcessField::ProcComm => {
                self.get_command().cmp(other.get_command())
            }
            #[cfg(target_os = "linux")]
            ProcessField::IOPriority => self
                .effective_io_priority()
                .cmp(&other.effective_io_priority()),
            #[cfg(target_os = "linux")]
            ProcessField::IORate => compare_rate(
                self.io_rate_read_bps + self.io_rate_write_bps,
                other.io_rate_read_bps + other.io_rate_write_bps,
            ),
            #[cfg(target_os = "linux")]
            ProcessField::IOReadRate => compare_rate(self.io_rate_read_bps, other.io_rate_read_bps),
            #[cfg(target_os = "linux")]
            ProcessField::IOWriteRate => {
                compare_rate(self.io_rate_write_bps, other.io_rate_write_bps)
            }
            _ => self.pid.cmp(&other.pid),
        }
    }

    /// The IO priority the kernel actually applies: a process with no explicit
    /// class runs as best-effort at a level derived from its nice value
    #[cfg(target_os = "linux")]
    fn effective_io_priority(&self) -> i32 {
        use crate::platform::linux::{
            IOPRIO_CLASS_BE, IOPRIO_CLASS_NONE, ioprio_class, ioprio_tuple,
        };
        if self.io_priority < 0 || ioprio_class(self.io_priority) == IOPRIO_CLASS_NONE {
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
                    format!("{:.width$}", user, width = width)
                } else {
                    format!("{:<width$}", user, width = width)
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
            format!("{:>5}K", kb)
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
            format!("{}:{:02}:{:02}", hours, minutes, seconds)
        } else {
            format!("{}:{:02}.{:02}", minutes, seconds, centiseconds)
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

        // Select thread-specific colors if this is a thread (matches C htop behavior)
        let base_attr = if self.is_thread() {
            params.thread_base_attr
        } else {
            params.base_attr
        };
        let comm_attr = if self.is_thread() {
            params.thread_comm_attr
        } else {
            params.comm_attr
        };

        // Reset highlights
        self.merged_command.highlights.clear();

        let cmdline = self.cmdline.as_deref().unwrap_or("(zombie)");
        let proc_comm = self.comm.as_deref();
        let proc_exe = self.exe.as_deref();

        let cmdline_basename_start = self.cmdline_basename_start;
        let cmdline_basename_len = self
            .cmdline_basename_end
            .saturating_sub(self.cmdline_basename_start);

        let exe_basename_offset = self.exe_basename_offset;
        let exe_basename_len = proc_exe.map(|e| e.len() - exe_basename_offset).unwrap_or(0);

        // Calculate match length for stripping exe from cmdline
        let mut match_len = if let (Some(exe), Some(cl)) = (proc_exe, self.cmdline.as_deref()) {
            Self::match_cmdline_prefix_with_exe_suffix(
                cl,
                cmdline_basename_start,
                exe,
                exe_basename_offset,
                exe_basename_len,
            )
        } else {
            0
        };

        // Build the command string
        let mut result = String::with_capacity(
            cmdline.len()
                + proc_comm.map(|c| c.len()).unwrap_or(0)
                + proc_exe.map(|e| e.len()).unwrap_or(0)
                + 2 * tree_separator.len()
                + 1,
        );

        // Track multi-byte character offset mismatch (separator is multi-byte but counts as 1 char for highlighting)
        let separator_len = tree_separator.len();
        let mut mb_mismatch: usize = 0;

        // Macro-like closure to add a highlight
        let add_highlight = |highlights: &mut Vec<CmdlineHighlight>,
                             str_pos: usize,
                             offset: usize,
                             length: usize,
                             attr: u32,
                             flags: u32,
                             mb_mismatch: usize| {
            highlights.push(CmdlineHighlight {
                offset: str_pos + offset - mb_mismatch,
                length,
                attr,
                flags,
            });
        };

        // Case 1: Fallback to cmdline (no merged command or missing exe/comm)
        if !params.show_merged_command || proc_exe.is_none() || proc_comm.is_none() {
            // Check if we should show comm as prefix
            if let Some(comm) = proc_comm
                && (params.show_merged_command
                    || (self.is_userland_thread && params.show_thread_names))
                && !comm.is_empty()
            {
                let cmdline_base = &cmdline[cmdline_basename_start..];
                if !cmdline_base.starts_with(comm_prefix(comm)) {
                    // comm differs from cmdline basename - show comm prefix
                    add_highlight(
                        &mut self.merged_command.highlights,
                        result.len(),
                        0,
                        comm.len(),
                        comm_attr,
                        highlight_flags::COMM,
                        mb_mismatch,
                    );
                    result.push_str(comm);

                    if !params.show_merged_command {
                        // Not showing merged command, just comm prefix
                        self.merged_command.str_value = Some(result);
                        return;
                    }

                    // Add separator
                    add_highlight(
                        &mut self.merged_command.highlights,
                        result.len(),
                        0,
                        1,
                        params.separator_attr,
                        highlight_flags::SEPARATOR,
                        mb_mismatch,
                    );
                    mb_mismatch += separator_len - 1;
                    result.push_str(tree_separator);
                }
            }

            // Add dist path prefix shadow if enabled
            if params.shadow_dist_path_prefix
                && params.show_program_path
                && let Some(prefix_len) = Self::get_dist_path_prefix_len(cmdline)
            {
                add_highlight(
                    &mut self.merged_command.highlights,
                    result.len(),
                    0,
                    prefix_len,
                    params.shadow_attr,
                    highlight_flags::PREFIXDIR,
                    mb_mismatch,
                );
            }

            // Add basename highlight
            if cmdline_basename_len > 0 {
                let hl_offset = if params.show_program_path {
                    cmdline_basename_start
                } else {
                    0
                };
                add_highlight(
                    &mut self.merged_command.highlights,
                    result.len(),
                    hl_offset,
                    cmdline_basename_len,
                    base_attr,
                    highlight_flags::BASENAME,
                    mb_mismatch,
                );

                // Add deleted exe highlight
                if self.exe_deleted {
                    add_highlight(
                        &mut self.merged_command.highlights,
                        result.len(),
                        hl_offset,
                        cmdline_basename_len,
                        params.del_exe_attr,
                        highlight_flags::DELETED,
                        mb_mismatch,
                    );
                } else if self.uses_deleted_lib {
                    add_highlight(
                        &mut self.merged_command.highlights,
                        result.len(),
                        hl_offset,
                        cmdline_basename_len,
                        params.del_lib_attr,
                        highlight_flags::DELETED,
                        mb_mismatch,
                    );
                }
            }

            // Append cmdline (from basename start if not showing path)
            let cmdline_to_append = if params.show_program_path {
                cmdline
            } else {
                &cmdline[cmdline_basename_start.min(cmdline.len())..]
            };
            // Convert newlines to spaces
            for c in cmdline_to_append.chars() {
                result.push(if c == '\n' { ' ' } else { c });
            }

            self.merged_command.str_value = Some(result);
            return;
        }

        // Case 2: Full merged command with exe (Case 1 returned without either)
        let (Some(exe), Some(comm)) = (proc_exe, proc_comm) else {
            return;
        };

        // Check if comm is in exe basename
        let mut have_comm_in_exe = false;
        if !self.is_userland_thread || params.show_thread_names {
            let exe_basename = &exe[exe_basename_offset..];
            have_comm_in_exe = exe_basename.starts_with(comm_prefix(comm));
        }

        let comm_len = if have_comm_in_exe {
            exe_basename_len
        } else {
            0
        };

        // Check if comm is in cmdline
        let mut have_comm_in_cmdline = false;
        let mut comm_start: usize = 0;
        let mut comm_len_cmdline: usize = 0;

        if !have_comm_in_exe
            && self.cmdline.is_some()
            && params.find_comm_in_cmdline
            && (!self.is_userland_thread || params.show_thread_names)
            && let Some((start, len)) =
                Self::find_comm_in_cmdline(comm, cmdline, cmdline_basename_start)
        {
            have_comm_in_cmdline = true;
            comm_start = start;
            comm_len_cmdline = len;
        }

        // Strip exe from cmdline if enabled
        if !params.strip_exe_from_cmdline {
            match_len = 0;
        }

        let cmdline_remainder = if match_len > 0 {
            // Adjust comm_start if we're stripping
            if have_comm_in_cmdline {
                if comm_start == cmdline_basename_start {
                    have_comm_in_exe = true;
                    have_comm_in_cmdline = false;
                } else if comm_start >= match_len {
                    comm_start -= match_len;
                }
            }
            &cmdline[match_len..]
        } else {
            cmdline
        };

        // Start with copying exe
        if params.show_program_path {
            // Add dist path prefix shadow
            if params.shadow_dist_path_prefix
                && let Some(prefix_len) = Self::get_dist_path_prefix_len(exe)
            {
                add_highlight(
                    &mut self.merged_command.highlights,
                    result.len(),
                    0,
                    prefix_len,
                    params.shadow_attr,
                    highlight_flags::PREFIXDIR,
                    mb_mismatch,
                );
            }
            // Comm highlight in exe
            if have_comm_in_exe {
                add_highlight(
                    &mut self.merged_command.highlights,
                    result.len(),
                    exe_basename_offset,
                    comm_len,
                    comm_attr,
                    highlight_flags::COMM,
                    mb_mismatch,
                );
            }
            // Basename highlight
            add_highlight(
                &mut self.merged_command.highlights,
                result.len(),
                exe_basename_offset,
                exe_basename_len,
                base_attr,
                highlight_flags::BASENAME,
                mb_mismatch,
            );
            // Deleted highlight
            if self.exe_deleted {
                add_highlight(
                    &mut self.merged_command.highlights,
                    result.len(),
                    exe_basename_offset,
                    exe_basename_len,
                    params.del_exe_attr,
                    highlight_flags::DELETED,
                    mb_mismatch,
                );
            } else if self.uses_deleted_lib {
                add_highlight(
                    &mut self.merged_command.highlights,
                    result.len(),
                    exe_basename_offset,
                    exe_basename_len,
                    params.del_lib_attr,
                    highlight_flags::DELETED,
                    mb_mismatch,
                );
            }
            result.push_str(exe);
        } else {
            // Just basename
            let exe_basename = &exe[exe_basename_offset..];
            if have_comm_in_exe {
                add_highlight(
                    &mut self.merged_command.highlights,
                    result.len(),
                    0,
                    comm_len,
                    comm_attr,
                    highlight_flags::COMM,
                    mb_mismatch,
                );
            }
            add_highlight(
                &mut self.merged_command.highlights,
                result.len(),
                0,
                exe_basename_len,
                base_attr,
                highlight_flags::BASENAME,
                mb_mismatch,
            );
            if self.exe_deleted {
                add_highlight(
                    &mut self.merged_command.highlights,
                    result.len(),
                    0,
                    exe_basename_len,
                    params.del_exe_attr,
                    highlight_flags::DELETED,
                    mb_mismatch,
                );
            } else if self.uses_deleted_lib {
                add_highlight(
                    &mut self.merged_command.highlights,
                    result.len(),
                    0,
                    exe_basename_len,
                    params.del_lib_attr,
                    highlight_flags::DELETED,
                    mb_mismatch,
                );
            }
            result.push_str(exe_basename);
        }

        // Add comm as separate field if not found in exe or cmdline
        let mut have_comm_field = false;
        if !have_comm_in_exe
            && !have_comm_in_cmdline
            && (!self.is_userland_thread || params.show_thread_names)
        {
            // Add separator
            add_highlight(
                &mut self.merged_command.highlights,
                result.len(),
                0,
                1,
                params.separator_attr,
                highlight_flags::SEPARATOR,
                mb_mismatch,
            );
            mb_mismatch += separator_len - 1;
            result.push_str(tree_separator);

            // Add comm highlight
            add_highlight(
                &mut self.merged_command.highlights,
                result.len(),
                0,
                comm.len(),
                comm_attr,
                highlight_flags::COMM,
                mb_mismatch,
            );
            result.push_str(comm);
            have_comm_field = true;
        }

        // Add separator before cmdline if needed
        if match_len == 0 || (have_comm_field && !cmdline_remainder.is_empty()) {
            add_highlight(
                &mut self.merged_command.highlights,
                result.len(),
                0,
                1,
                params.separator_attr,
                highlight_flags::SEPARATOR,
                mb_mismatch,
            );
            mb_mismatch += separator_len - 1;
            result.push_str(tree_separator);
        }

        // Add dist path prefix shadow for cmdline
        if params.shadow_dist_path_prefix
            && let Some(prefix_len) = Self::get_dist_path_prefix_len(cmdline_remainder)
        {
            add_highlight(
                &mut self.merged_command.highlights,
                result.len(),
                0,
                prefix_len,
                params.shadow_attr,
                highlight_flags::PREFIXDIR,
                mb_mismatch,
            );
        }

        // Add comm highlight in cmdline if found there
        if !have_comm_in_exe
            && have_comm_in_cmdline
            && !have_comm_field
            && (!self.is_userland_thread || params.show_thread_names)
        {
            add_highlight(
                &mut self.merged_command.highlights,
                result.len(),
                comm_start,
                comm_len_cmdline,
                comm_attr,
                highlight_flags::COMM,
                mb_mismatch,
            );
        }

        // Append remaining cmdline
        if !cmdline_remainder.is_empty() {
            for c in cmdline_remainder.chars() {
                result.push(if c == '\n' { ' ' } else { c });
            }
        }

        self.merged_command.str_value = Some(result);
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
            if cmdline.len() >= match_len && cmdline.starts_with(exe) {
                let delim = cmdline.chars().nth(match_len).unwrap_or('\0');
                if delim == '\0' || delim == '\n' || delim == ' ' {
                    return match_len;
                }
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
            if cmdline_base_offset < exe_base_offset
                && cmdline.len() >= cmdline_base_offset + exe_base_len
            {
                let cmdline_segment =
                    &cmdline[cmdline_base_offset..cmdline_base_offset + exe_base_len];
                if cmdline_segment == exe_basename {
                    let delim = cmdline.chars().nth(match_len).unwrap_or('\0');
                    if delim == '\0' || delim == '\n' || delim == ' ' {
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

/// The part of `comm` to look for at the start of a basename: the comparable
/// name, at most TASK_COMM_LEN - 1 bytes, shortened to a character boundary
/// so slicing cannot panic.
fn comm_prefix(comm: &str) -> &str {
    let comm = comparable_comm(comm).0;
    let mut end = comm.len().min(TASK_COMM_LEN - 1);
    while !comm.is_char_boundary(end) {
        end -= 1;
    }
    &comm[..end]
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
        Process::new(0)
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
        ProcessList {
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
    pub fn reorder_like(&mut self, previous: &ProcessList) {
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

        self.processes.sort_by(|a, b| {
            let cmp = a.compare_by_field(b, field);
            if ascending { cmp } else { cmp.reverse() }
        });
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
                std::cmp::Ordering::Equal => {
                    let cmp = a.compare_by_field(b, sort_key);
                    if ascending { cmp } else { cmp.reverse() }
                }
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
            let cmp = a.compare_by_field(b, sort_key);
            if ascending { cmp } else { cmp.reverse() }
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
        // An unreadable priority (-1) falls back to the nice-derived level
        let mut unknown = Process::new(5);
        unknown.io_priority = -1;
        unknown.nice = 0;
        assert_eq!(
            unknown.compare_by_field(&quiet, ProcessField::IOPriority),
            Ordering::Equal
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
                "ProcessField::all() should contain {:?}",
                field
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
                "ProcessField::all() contains duplicate: {:?}",
                field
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
                "ProcessField::all() should contain Linux field {:?}",
                field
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
                "ProcessField::{:?} should have a non-empty description",
                field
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
                "ID roundtrip failed for {:?} (id={})",
                field,
                id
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
