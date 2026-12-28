//! Linux-specific background scanner for expensive /proc reads
//!
//! This module provides Linux-specific expensive process data collection
//! using the generic BackgroundScanner framework and rayon's thread pool.
//! Results are collected in the background and merged on the next scan cycle.

use rayon::prelude::*;
use std::collections::HashMap;

use super::bg_scanner::BackgroundScanner;
use super::linux::{filter_cgroup_name, filter_container, read_maps_info};
use crate::core::ScanFlags;

/// Data collected from expensive /proc reads for a single process
#[derive(Default, Clone, Debug)]
pub struct LinuxExpensiveData {
    /// Shared memory in KiB (from statm)
    pub m_share: Option<i64>,
    /// Code size in KiB (from statm)
    pub m_text: Option<i64>,
    /// Data size in KiB (from statm)
    pub m_data: Option<i64>,
    /// CGroup path
    pub cgroup: Option<String>,
    /// Compressed cgroup name
    pub cgroup_short: Option<String>,
    /// Container short name
    pub container_short: Option<String>,
    /// OOM score
    pub oom_score: Option<i32>,
    /// PSS memory (from smaps_rollup)
    pub m_pss: Option<i64>,
    /// Swap memory (from smaps_rollup)
    pub m_swap: Option<i64>,
    /// SwapPss memory (from smaps_rollup)
    pub m_psswp: Option<i64>,
    /// Autogroup ID
    pub autogroup_id: Option<i64>,
    /// Autogroup nice value
    pub autogroup_nice: Option<i32>,
    /// Security attribute
    pub secattr: Option<String>,
    /// Library size in KB (LIB / M_LRS column)
    pub m_lib: Option<i64>,
    /// Uses deleted library
    pub uses_deleted_lib: Option<bool>,
}

impl LinuxExpensiveData {
    /// Check if any data was collected
    pub fn has_data(&self) -> bool {
        self.m_share.is_some()
            || self.cgroup.is_some()
            || self.oom_score.is_some()
            || self.m_pss.is_some()
            || self.autogroup_id.is_some()
            || self.secattr.is_some()
            || self.m_lib.is_some()
            || self.uses_deleted_lib.is_some()
    }
}

/// Type alias for the Linux background scanner
pub type LinuxBackgroundScanner = BackgroundScanner<LinuxExpensiveData>;

/// Result from background scanner - maps PID to collected data
pub type LinuxExpensiveDataMap = HashMap<i32, LinuxExpensiveData>;

/// Parameters for background data collection
#[derive(Clone)]
pub struct LinuxScanParams {
    pub pids: Vec<i32>,
    pub flags: ScanFlags,
    pub check_deleted_libs: bool,
    pub page_size_kb: i64,
}

/// Start a background scan for the given PIDs using Linux-specific collection
pub fn start_linux_bg_scan(scanner: &mut LinuxBackgroundScanner, params: LinuxScanParams) {
    let LinuxScanParams {
        pids,
        flags,
        check_deleted_libs,
        page_size_kb,
    } = params;

    scanner
        .start_scan(move || collect_expensive_data(&pids, flags, check_deleted_libs, page_size_kb));
}

/// Collect expensive data for all PIDs using rayon parallel iterator
fn collect_expensive_data(
    pids: &[i32],
    flags: ScanFlags,
    should_check_deleted_libs: bool,
    page_size_kb: i64,
) -> LinuxExpensiveDataMap {
    pids.par_iter()
        .filter_map(|&pid| {
            let data = collect_for_pid(pid, flags, should_check_deleted_libs, page_size_kb);
            // Only include if we got some data
            if data.has_data() {
                Some((pid, data))
            } else {
                None
            }
        })
        .collect()
}

/// statm counts pages; process sizes are kept in KiB
fn pages_to_kib(pages: u64, page_size_kb: i64) -> i64 {
    pages as i64 * page_size_kb
}

/// Collect expensive data for a single PID
fn collect_for_pid(
    pid: i32,
    flags: ScanFlags,
    should_check_deleted_libs: bool,
    page_size_kb: i64,
) -> LinuxExpensiveData {
    let mut data = LinuxExpensiveData::default();

    let proc = match procfs::process::Process::new(pid) {
        Ok(p) => p,
        Err(_) => return data,
    };

    // STATM - memory details
    if flags.contains(ScanFlags::STATM)
        && let Ok(statm) = proc.statm()
    {
        data.m_share = Some(pages_to_kib(statm.shared, page_size_kb));
        data.m_text = Some(pages_to_kib(statm.text, page_size_kb));
        data.m_data = Some(pages_to_kib(statm.data, page_size_kb));
    }

    // CGROUP
    if flags.contains(ScanFlags::CGROUP)
        && let Ok(cgroups) = proc.cgroups()
        && let Some(cgroup) = cgroups.0.first()
    {
        let cgroup_path = cgroup.pathname.clone();
        data.cgroup_short = Some(filter_cgroup_name(&cgroup_path));
        data.container_short = filter_container(&cgroup_path);
        data.cgroup = Some(cgroup_path);
    }

    // OOM score
    if flags.contains(ScanFlags::OOM)
        && let Ok(oom) = std::fs::read_to_string(format!("/proc/{pid}/oom_score"))
        && let Ok(score) = oom.trim().parse::<i32>()
    {
        data.oom_score = Some(score);
    }

    // SMAPS (PSS, Swap, SwapPss)
    if flags.contains(ScanFlags::SMAPS)
        && let Ok(content) = std::fs::read_to_string(format!("/proc/{pid}/smaps_rollup"))
    {
        for line in content.lines() {
            if let Some(rest) = line.strip_prefix("Pss:") {
                if let Some(kb) = parse_kb_value(rest) {
                    data.m_pss = Some(kb * 1024);
                }
            } else if let Some(rest) = line.strip_prefix("Swap:") {
                if let Some(kb) = parse_kb_value(rest) {
                    data.m_swap = Some(kb * 1024);
                }
            } else if let Some(rest) = line.strip_prefix("SwapPss:")
                && let Some(kb) = parse_kb_value(rest)
            {
                data.m_psswp = Some(kb * 1024);
            }
        }
    }

    // Autogroup
    if flags.contains(ScanFlags::AUTOGROUP)
        && let Ok(content) = std::fs::read_to_string(format!("/proc/{pid}/autogroup"))
    {
        // Format: "/autogroup-ID nice NICE"
        let parts: Vec<&str> = content.split_whitespace().collect();
        if parts.len() >= 3 {
            // Parse ID from "/autogroup-123"
            if let Some(id_str) = parts[0].strip_prefix("/autogroup-")
                && let Ok(id) = id_str.parse::<i64>()
            {
                data.autogroup_id = Some(id);
            }
            // Parse nice value
            if let Ok(nice) = parts[2].parse::<i32>() {
                data.autogroup_nice = Some(nice);
            }
        }
    }

    // Security attribute
    if flags.contains(ScanFlags::SEC_ATTR)
        && let Ok(attr) = std::fs::read_to_string(format!("/proc/{pid}/attr/current"))
    {
        let attr = attr.trim().trim_end_matches('\0').to_string();
        if !attr.is_empty() {
            data.secattr = Some(attr);
        }
    }

    // /proc/PID/maps (expensive), read once for the LIB column and the
    // deleted-library check
    let want_lib_size = flags.contains(ScanFlags::LRS_FIX);
    if want_lib_size || should_check_deleted_libs {
        let maps = read_maps_info(&proc, want_lib_size);
        if want_lib_size {
            // A failed read shows 0 rather than leaving a stale size
            data.m_lib = Some(maps.as_ref().map_or(0, |m| m.lib_size_kb));
        }
        if should_check_deleted_libs {
            data.uses_deleted_lib = Some(maps.as_ref().is_some_and(|m| m.uses_deleted_lib));
        }
    }

    data
}

/// Parse a value like "  12345 kB" -> Some(12345)
fn parse_kb_value(s: &str) -> Option<i64> {
    s.trim()
        .strip_suffix("kB")
        .or_else(|| s.trim().strip_suffix(" kB"))
        .and_then(|v| v.trim().parse().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn statm_pages_convert_to_kib() {
        // 4 KiB pages (x86) and 64 KiB pages (ppc64le)
        assert_eq!(pages_to_kib(148, 4), 592);
        assert_eq!(pages_to_kib(148, 64), 9472);
    }

    #[test]
    fn test_parse_kb_value() {
        assert_eq!(parse_kb_value("  12345 kB"), Some(12345));
        assert_eq!(parse_kb_value("0 kB"), Some(0));
        assert_eq!(parse_kb_value("invalid"), None);
    }
}
