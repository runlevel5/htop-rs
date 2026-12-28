//! Writes one process field into a row of the process list, coloured as C
//! htop's Process_writeField and the platform writeField functions do

use super::{RowContext, format_start_time};
use crate::core::{Process, ProcessField, ProcessState, highlight_flags};
#[cfg(target_os = "linux")]
use crate::platform::linux::{
    IOPRIO_CLASS_BE, IOPRIO_CLASS_IDLE, IOPRIO_CLASS_NONE, IOPRIO_CLASS_RT, ioprio_class,
    ioprio_data,
};
use crate::ui::Crt;
use crate::ui::crt::ColorElement;
use crate::ui::rich_string::RichString;
#[cfg(target_os = "linux")]
use crate::ui::row_print::{print_bytes, print_rate};
use crate::ui::row_print::{
    print_count, print_kbytes, print_left_aligned, print_percentage, print_time,
};

/// Appends a process's fields to its row. Like C htop, fields are written
/// in their own colours whatever the row; the caller recolours whole rows
/// (selected, tagged, new or dying, or other users' in the shadow colour).
pub(super) struct FieldWriter<'r, 'c> {
    str: &'r mut RichString,
    crt: &'r Crt,
    ctx: &'r RowContext<'c>,
    process: &'r Process,
    /// Colour of plain values
    base: u32,
    shadow: u32,
    /// Whether large numbers are coloured by magnitude
    coloring: bool,
}

impl<'r, 'c> FieldWriter<'r, 'c> {
    pub(super) fn new(
        str: &'r mut RichString,
        crt: &'r Crt,
        ctx: &'r RowContext<'c>,
        process: &'r Process,
    ) -> Self {
        Self {
            str,
            crt,
            ctx,
            process,
            base: ctx.process_color,
            shadow: ctx.shadow_color,
            coloring: ctx.settings.highlight_megabytes,
        }
    }

    /// Write one field, or N/A when this platform does not have it
    pub(super) fn write(&mut self, field: ProcessField) {
        let written = self.write_id(field)
            || self.write_scheduling(field)
            || self.write_memory(field)
            || self.write_cpu_and_time(field)
            || self.write_io(field)
            || self.write_text(field);
        if !written {
            self.dim("N/A ");
        }
    }

    // ---- Shared formats ----------------------------------------------------

    fn append(&mut self, text: &str, attr: u32) {
        self.str.append(text, attr);
    }

    /// Text in the shadow colour, used for N/A and other empty values
    fn dim(&mut self, text: &str) {
        self.str.append(text, self.shadow);
    }

    fn plain(&mut self, text: &str) {
        self.str.append(text, self.base);
    }

    fn right(&mut self, value: impl std::fmt::Display, width: usize) {
        self.plain(&format!("{value:>width$} "));
    }

    /// A process, group or session id, as wide as the largest PID
    fn id(&mut self, id: i32) {
        self.right(id, self.ctx.field_widths.pid_digits);
    }

    fn left(&mut self, text: &str, width: usize) {
        print_left_aligned(self.str, self.base, text, width);
    }

    fn kbytes(&mut self, kb: i64) {
        print_kbytes(self.str, kb as u64, self.coloring, self.crt);
    }

    /// Size in KiB, with N/A for negative (unread) sizes
    #[cfg(target_os = "linux")]
    fn kbytes_or_na(&mut self, kb: i64) {
        if kb < 0 {
            self.dim("  N/A ");
        } else {
            self.kbytes(kb);
        }
    }

    /// CPU time in hundredths of a second
    fn time(&mut self, hundredths: u64) {
        print_time(self.str, hundredths, self.coloring, self.crt);
    }

    fn percent(&mut self, value: f32, width: usize) {
        print_percentage(self.str, value, width, self.crt);
    }

    fn count(&mut self, count: u64) {
        print_count(self.str, count, self.coloring, self.crt);
    }

    #[cfg(target_os = "linux")]
    fn bytes_or_na(&mut self, bytes: u64) {
        if bytes == u64::MAX {
            self.dim("  N/A ");
        } else {
            print_bytes(self.str, bytes, self.coloring, self.crt);
        }
    }

    #[cfg(target_os = "linux")]
    fn rate(&mut self, bytes_per_second: f64) {
        print_rate(self.str, bytes_per_second, self.coloring, self.crt);
    }

    /// High priority for negative nice values, low for positive
    fn nice_color(&self, nice: i64) -> u32 {
        match nice {
            n if n < 0 => self.crt.color(ColorElement::ProcessHighPriority),
            n if n > 0 => self.crt.color(ColorElement::ProcessLowPriority),
            _ => self.shadow,
        }
    }

    // ---- Field groups ------------------------------------------------------
    // Each returns false for a field outside its group.

    fn write_id(&mut self, field: ProcessField) -> bool {
        let p = self.process;
        match field {
            ProcessField::Pid => self.id(p.pid),
            ProcessField::Ppid => self.id(p.ppid),
            ProcessField::Pgrp => self.id(p.pgrp),
            ProcessField::Session => self.id(p.session),
            ProcessField::Tpgid => self.id(p.tpgid),
            // A userland thread's group is its main process, its parent
            ProcessField::Tgid => self.id(if p.is_userland_thread { p.ppid } else { p.pid }),
            ProcessField::StUid => self.right(p.uid, self.ctx.field_widths.uid_digits),
            _ => return false,
        }
        true
    }

    fn write_scheduling(&mut self, field: ProcessField) -> bool {
        let p = self.process;
        match field {
            ProcessField::State => {
                let attr = match p.state {
                    ProcessState::Running | ProcessState::Runnable | ProcessState::Traced => {
                        self.crt.color(ColorElement::ProcessRunState)
                    }
                    ProcessState::Blocked
                    | ProcessState::Defunct
                    | ProcessState::Stopped
                    | ProcessState::UninterruptibleWait
                    | ProcessState::Zombie => self.crt.color(ColorElement::ProcessDState),
                    ProcessState::Queued
                    | ProcessState::Waiting
                    | ProcessState::Idle
                    | ProcessState::Sleeping => self.shadow,
                    _ => self.base,
                };
                self.append(&format!("{} ", p.state.to_char()), attr);
            }
            ProcessField::Priority => {
                if p.priority <= -100 {
                    self.plain(" RT ");
                } else {
                    self.right(p.priority, 3);
                }
            }
            ProcessField::Nice => {
                let attr = self.nice_color(p.nice);
                self.append(&format!("{:>3} ", p.nice), attr);
            }
            ProcessField::Nlwp => {
                // Dim when single-threaded
                let attr = if p.nlwp == 1 { self.shadow } else { self.base };
                self.append(&format!("{:>4} ", p.nlwp), attr);
            }
            ProcessField::Processor => self.right(p.processor, 3),
            ProcessField::SchedulerPolicy => {
                self.plain(&format!(
                    "{:<5} ",
                    scheduler_policy_name(p.scheduling_policy)
                ));
            }
            #[cfg(target_os = "linux")]
            ProcessField::IOPriority => self.write_io_priority(),
            #[cfg(target_os = "linux")]
            ProcessField::Oom => self.right(p.oom_score, 5),
            #[cfg(target_os = "linux")]
            ProcessField::AutogroupId => {
                if p.autogroup_id == -1 {
                    self.dim(" N/A ");
                } else {
                    self.right(p.autogroup_id, 4);
                }
            }
            #[cfg(target_os = "linux")]
            ProcessField::AutogroupNice => {
                if p.autogroup_id == -1 {
                    self.dim("N/A ");
                } else {
                    let attr = self.nice_color(p.autogroup_nice.into());
                    self.append(&format!("{:>3} ", p.autogroup_nice), attr);
                }
            }
            _ => return false,
        }
        true
    }

    /// Class and level: Bn (best effort), Rn (realtime) or id (idle).
    /// Without a class the kernel uses best effort level (nice + 20) / 5.
    #[cfg(target_os = "linux")]
    fn write_io_priority(&mut self) {
        let p = self.process;
        let ioprio = p.io_priority;
        if ioprio < 0 {
            // Unreadable (permission denied or error)
            self.dim("?? ");
            return;
        }
        match ioprio_class(ioprio) {
            IOPRIO_CLASS_NONE => self.plain(&format!("B{} ", (p.nice + 20) / 5)),
            IOPRIO_CLASS_BE => self.plain(&format!("B{} ", ioprio_data(ioprio))),
            IOPRIO_CLASS_RT => {
                let attr = self.crt.color(ColorElement::ProcessHighPriority);
                self.append(&format!("R{} ", ioprio_data(ioprio)), attr);
            }
            IOPRIO_CLASS_IDLE => {
                let attr = self.crt.color(ColorElement::ProcessLowPriority);
                self.append("id ", attr);
            }
            _ => self.dim("?? "),
        }
    }

    fn write_memory(&mut self, field: ProcessField) -> bool {
        let p = self.process;
        match field {
            ProcessField::MSize => self.kbytes(p.m_virt),
            ProcessField::MResident => self.kbytes(p.m_resident),
            #[cfg(target_os = "linux")]
            ProcessField::MShare => self.kbytes(p.m_share),
            ProcessField::PercentMem => self.percent(p.percent_mem, 4),
            #[cfg(target_os = "linux")]
            ProcessField::MText => self.kbytes(p.m_text),
            #[cfg(target_os = "linux")]
            ProcessField::MData => self.kbytes(p.m_data),
            #[cfg(target_os = "linux")]
            ProcessField::MLib => {
                // 0 when /proc/PID/maps was not read
                if p.m_lib == 0 {
                    self.dim("  N/A ");
                } else {
                    self.kbytes(p.m_lib);
                }
            }
            #[cfg(target_os = "linux")]
            ProcessField::MPss => self.kbytes_or_na(p.m_pss),
            #[cfg(target_os = "linux")]
            ProcessField::MSwap => self.kbytes_or_na(p.m_swap),
            #[cfg(target_os = "linux")]
            ProcessField::MPsswp => self.kbytes_or_na(p.m_psswp),
            #[cfg(target_os = "linux")]
            ProcessField::MPriv => {
                // Shared can exceed resident when read at different moments
                self.kbytes((p.m_resident - p.m_share).max(0));
            }
            _ => return false,
        }
        true
    }

    fn write_cpu_and_time(&mut self, field: ProcessField) -> bool {
        let p = self.process;
        let ctx = self.ctx;
        match field {
            ProcessField::PercentCpu => {
                self.percent(p.percent_cpu, ctx.field_widths.percent_cpu_width);
            }
            ProcessField::PercentNormCpu => {
                // CPU% divided by the number of active CPUs
                let norm_cpu = if ctx.active_cpus > 0 {
                    p.percent_cpu / ctx.active_cpus as f32
                } else {
                    p.percent_cpu
                };
                self.percent(norm_cpu, ctx.field_widths.percent_norm_cpu_width);
            }
            ProcessField::Time => {
                print_time(self.str, p.time, self.coloring, self.crt);
            }
            ProcessField::Starttime => {
                // HH:MM today, MmmDD within a year, otherwise the year
                let now = (ctx.realtime_ms / 1000) as i64;
                match (p.starttime_ctime > 0)
                    .then(|| format_start_time(p.starttime_ctime, now, &ctx.local_tz))
                    .flatten()
                {
                    Some(formatted) => self.plain(&formatted),
                    None => self.dim("  N/A "),
                }
            }
            ProcessField::Elapsed => {
                if p.starttime_ctime <= 0 {
                    self.dim("     N/A ");
                } else {
                    let start_ms = (p.starttime_ctime as u64).saturating_mul(1000);
                    let elapsed_ms = ctx.realtime_ms.saturating_sub(start_ms);
                    self.time(elapsed_ms / 10);
                }
            }
            #[cfg(target_os = "linux")]
            ProcessField::Utime => self.time(p.utime),
            #[cfg(target_os = "linux")]
            ProcessField::Stime => self.time(p.stime),
            #[cfg(target_os = "linux")]
            ProcessField::Cutime => self.time(p.cutime),
            #[cfg(target_os = "linux")]
            ProcessField::Cstime => self.time(p.cstime),
            #[cfg(target_os = "linux")]
            ProcessField::PercentCpuDelay => {
                // NaN until taskstats delay accounting provides it
                if p.cpu_delay_percent.is_nan() {
                    self.dim("  N/A ");
                } else {
                    self.plain(&format!("{:>5.1} ", p.cpu_delay_percent));
                }
            }
            #[cfg(target_os = "linux")]
            ProcessField::Ctxt => {
                if p.ctxt_switches == 0 {
                    self.dim("     0 ");
                } else {
                    self.right(p.ctxt_switches, 6);
                }
            }
            // GPU columns need DRM support
            #[cfg(target_os = "linux")]
            ProcessField::GpuTime => self.dim("     N/A "),
            #[cfg(target_os = "linux")]
            ProcessField::GpuPercent => self.dim("  N/A "),
            _ => return false,
        }
        true
    }

    fn write_io(&mut self, field: ProcessField) -> bool {
        let p = self.process;
        match field {
            ProcessField::Minflt => self.count(p.minflt),
            ProcessField::Majflt => self.count(p.majflt),
            #[cfg(target_os = "linux")]
            ProcessField::Cminflt => self.count(p.cminflt),
            #[cfg(target_os = "linux")]
            ProcessField::Cmajflt => self.count(p.cmajflt),
            // A side that could not be read is NaN, so the sum shows N/A too
            #[cfg(target_os = "linux")]
            ProcessField::IORate => self.rate(p.io_rate_read_bps + p.io_rate_write_bps),
            #[cfg(target_os = "linux")]
            ProcessField::IOReadRate => self.rate(p.io_rate_read_bps),
            #[cfg(target_os = "linux")]
            ProcessField::IOWriteRate => self.rate(p.io_rate_write_bps),
            #[cfg(target_os = "linux")]
            ProcessField::Rbytes => self.bytes_or_na(p.io_read_bytes),
            #[cfg(target_os = "linux")]
            ProcessField::Wbytes => self.bytes_or_na(p.io_write_bytes),
            #[cfg(target_os = "linux")]
            ProcessField::Rchar => self.bytes_or_na(p.io_rchar),
            #[cfg(target_os = "linux")]
            ProcessField::Wchar => self.bytes_or_na(p.io_wchar),
            #[cfg(target_os = "linux")]
            ProcessField::Cnclwb => self.bytes_or_na(p.io_cancelled_write_bytes),
            // print_count shows u64::MAX (unread) as N/A
            #[cfg(target_os = "linux")]
            ProcessField::Syscr => self.count(p.io_syscr),
            #[cfg(target_os = "linux")]
            ProcessField::Syscw => self.count(p.io_syscw),
            #[cfg(target_os = "linux")]
            ProcessField::PercentIODelay => self.percent(p.blkio_delay_percent, 5),
            #[cfg(target_os = "linux")]
            ProcessField::PercentSwapDelay => self.percent(p.swapin_delay_percent, 5),
            _ => return false,
        }
        true
    }

    fn write_text(&mut self, field: ProcessField) -> bool {
        let p = self.process;
        match field {
            ProcessField::Command => self.write_command(),
            ProcessField::User => self.left(p.user.as_deref().unwrap_or("?"), 10),
            ProcessField::Tty => match p.tty_name.as_deref() {
                Some(tty) => self.left(tty.strip_prefix("/dev/").unwrap_or(tty), 8),
                None => self.dim("(no tty) "),
            },
            // The kernel's TASK_COMM_LEN - 1
            ProcessField::ProcComm => self.left(p.comm.as_deref().unwrap_or("?"), 15),
            ProcessField::ProcExe => match p.exe.as_deref() {
                Some(exe) => {
                    let basename = exe.rsplit('/').next().unwrap_or(exe);
                    print_left_aligned(self.str, self.ctx.basename_color, basename, 15);
                }
                None => {
                    let text = if p.is_kernel_thread { "kernel" } else { "N/A" };
                    print_left_aligned(self.str, self.shadow, text, 15);
                }
            },
            ProcessField::Cwd => match p.cwd.as_deref() {
                // The main thread's cwd link dangles once it exits
                Some(cwd) if cwd.starts_with("/proc/") && cwd.contains(" (deleted)") => {
                    print_left_aligned(self.str, self.shadow, "main thread terminated", 25);
                }
                Some(cwd) => self.left(cwd, 25),
                None => print_left_aligned(self.str, self.shadow, "N/A", 25),
            },
            #[cfg(target_os = "linux")]
            ProcessField::CGroup => self.left(p.cgroup.as_deref().unwrap_or("?"), 20),
            #[cfg(target_os = "linux")]
            ProcessField::CCGroup => {
                let compressed = p.cgroup_short.as_deref().or(p.cgroup.as_deref());
                self.left(compressed.unwrap_or("?"), 19);
            }
            #[cfg(target_os = "linux")]
            ProcessField::Container => self.left(p.container_short.as_deref().unwrap_or("/"), 9),
            #[cfg(target_os = "linux")]
            ProcessField::IsContainer => {
                if p.container_short
                    .as_deref()
                    .is_some_and(|s| !s.is_empty() && s != "/")
                {
                    self.plain("YES  ");
                } else {
                    self.dim("NO   ");
                }
            }
            #[cfg(target_os = "linux")]
            ProcessField::SecAttr => self.left(p.sec_attr.as_deref().unwrap_or("?"), 18),
            // Rosetta 2: T for translated, N for native
            #[cfg(target_os = "macos")]
            ProcessField::Translated => {
                if p.translated {
                    self.plain("T ");
                } else {
                    self.dim("N ");
                }
            }
            _ => return false,
        }
        true
    }

    // ---- Command -----------------------------------------------------------

    /// The tree branches (in tree view) followed by the command
    fn write_command(&mut self) {
        let p = self.process;
        let settings = self.ctx.settings;
        if self.ctx.tree_view && p.indent != 0 {
            self.write_tree_prefix();
        }

        let (attr, basename_attr) = if p.is_thread() && settings.highlight_threads {
            (
                self.crt.color(ColorElement::ProcessThread),
                self.crt.color(ColorElement::ProcessThreadBasename),
            )
        } else {
            (self.ctx.process_color, self.ctx.basename_color)
        };

        let start = self.str.len();
        if let Some(command) = p.merged_command.str_value.as_deref() {
            self.write_merged_command(command, attr, start);
        } else {
            self.write_plain_command(attr, basename_attr, start);
        }
        self.str.append_char(' ', attr);
    }

    /// One `│  ` per ancestor with later siblings, then `├` or `└` and the
    /// expand indicator. The indent bits mark those ancestors; a negative
    /// indent marks a last child.
    fn write_tree_prefix(&mut self) {
        let p = self.process;
        let tree = &self.crt.tree_str;
        let attr = self.crt.color(ColorElement::ProcessTree);
        let is_last = p.indent < 0;
        let mut indent_bits = p.indent.abs();
        while indent_bits > 1 {
            if indent_bits & 1 != 0 {
                self.str.append(tree.vert, attr);
                self.str.append("  ", attr);
            } else {
                self.str.append("   ", attr);
            }
            indent_bits >>= 1;
        }
        self.str
            .append(if is_last { tree.bend } else { tree.rtee }, attr);
        self.str.append(
            if p.show_children {
                tree.shut
            } else {
                tree.open
            },
            attr,
        );
        self.str.append(" ", attr);
    }

    /// The precomputed command (Process_writeCommand), with the highlights
    /// the settings turn on
    fn write_merged_command(&mut self, command: &str, attr: u32, start: usize) {
        let settings = self.ctx.settings;
        self.str.append(command, attr);
        for hl in &self.process.merged_command.highlights {
            if hl.length == 0 {
                continue;
            }
            let enabled = if hl.flags & highlight_flags::SEPARATOR != 0 {
                true
            } else if hl.flags & highlight_flags::BASENAME != 0 {
                settings.highlight_base_name
            } else if hl.flags & highlight_flags::DELETED != 0 {
                settings.highlight_deleted_exe
            } else if hl.flags & highlight_flags::PREFIXDIR != 0 {
                settings.shadow_dist_path_prefix
            } else {
                // COMM and anything else
                true
            };
            if enabled {
                let hl_start = start + hl.offset;
                self.str.set_attr(hl_start, hl_start + hl.length, hl.attr);
            }
        }
    }

    /// Without a precomputed command: cmdline, else comm (kernel threads),
    /// else `<unknown>`, with the basename highlighted
    fn write_plain_command(&mut self, attr: u32, basename_attr: u32, start: usize) {
        let p = self.process;
        let settings = self.ctx.settings;
        let command = if settings.show_program_path {
            p.get_command()
        } else {
            p.get_command_from_basename()
        };
        self.str.append(command, attr);
        if !settings.highlight_base_name {
            return;
        }
        if p.cmdline.is_some() {
            let basename_len = p
                .cmdline_basename_end
                .saturating_sub(p.cmdline_basename_start);
            if basename_len > 0 {
                let offset = if settings.show_program_path {
                    p.cmdline_basename_start
                } else {
                    0
                };
                let hl_start = start + offset;
                self.str
                    .set_attr(hl_start, hl_start + basename_len, basename_attr);
            }
        } else {
            // No cmdline (kernel thread): the whole command is the name
            self.str
                .set_attr(start, start + command.len(), basename_attr);
        }
    }
}

/// Short name of a scheduling policy (sched.h)
fn scheduler_policy_name(policy: i32) -> &'static str {
    #[cfg(target_os = "aix")]
    let name = match policy {
        0 => "OTHER",
        1 => "FIFO",
        2 => "RR",
        3 => "LOCAL",
        4 => "GLOBL",
        5 => "FIFO2",
        6 => "FIFO3",
        7 => "FIFO4",
        -1 => "N/A",
        _ => "???",
    };
    #[cfg(not(target_os = "aix"))]
    let name = match policy {
        0 => "OTHER", // SCHED_OTHER (SCHED_NORMAL)
        1 => "FIFO",
        2 => "RR",
        3 => "BATCH",
        5 => "IDLE",
        6 => "EDF", // SCHED_DEADLINE
        -1 => "N/A",
        _ => "???",
    };
    name
}
