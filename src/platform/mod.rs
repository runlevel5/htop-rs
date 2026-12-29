//! Platform-specific system information
//!
//! This module provides platform-specific implementations for reading
//! process, CPU, and memory information from the operating system.

use anyhow::Result;

use crate::core::Machine;

#[cfg(target_os = "linux")]
pub mod linux;

#[cfg(target_os = "linux")]
pub mod linux_bg_scanner;

#[cfg(target_os = "macos")]
mod darwin;

#[cfg(target_os = "macos")]
pub mod darwin_bg_scanner;

#[cfg(target_os = "aix")]
mod aix;

// Background scanner framework shared by the Linux and macOS scanners
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub mod bg_scanner;

/// Initialize platform-specific resources
pub fn init() -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        linux::init()
    }
    #[cfg(target_os = "macos")]
    {
        darwin::init()
    }
    #[cfg(target_os = "aix")]
    {
        aix::init()
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "aix")))]
    {
        Ok(())
    }
}

/// Cleanup platform-specific resources
pub fn done() {
    #[cfg(target_os = "linux")]
    {
        linux::done();
    }
    #[cfg(target_os = "macos")]
    {
        darwin::done();
    }
    #[cfg(target_os = "aix")]
    {
        aix::done();
    }
}

/// Get UID for a username
pub fn get_uid_for_username(name: &str) -> Option<u32> {
    #[cfg(unix)]
    {
        nix::unistd::User::from_name(name)
            .ok()
            .flatten()
            .map(|u| u.uid.as_raw())
    }
    #[cfg(not(unix))]
    {
        let _ = name;
        None
    }
}

/// Scan all processes and update the machine state
pub fn scan_processes(machine: &mut Machine) {
    #[cfg(target_os = "linux")]
    {
        linux::scan_processes(machine);
    }
    #[cfg(target_os = "macos")]
    {
        darwin::scan_processes_with_settings(machine, machine.update_process_names);
    }
    #[cfg(target_os = "aix")]
    {
        aix::scan_processes(machine);
    }
}

/// Scan memory statistics
pub fn scan_memory(machine: &mut Machine) {
    #[cfg(target_os = "linux")]
    {
        linux::scan_memory(machine);
    }
    #[cfg(target_os = "macos")]
    {
        darwin::scan_memory(machine);
    }
    #[cfg(target_os = "aix")]
    {
        aix::scan_memory(machine);
    }
}

/// Scan CPU statistics
pub fn scan_cpu(machine: &mut Machine) {
    #[cfg(target_os = "linux")]
    {
        linux::scan_cpu(machine);
    }
    #[cfg(target_os = "macos")]
    {
        darwin::scan_cpu(machine);
    }
    #[cfg(target_os = "aix")]
    {
        aix::scan_cpu(machine);
    }
}

/// Scan CPU frequency (conditionally based on settings)
pub fn scan_cpu_frequency(machine: &mut Machine) {
    if !machine.show_cpu_frequency {
        return;
    }
    #[cfg(target_os = "linux")]
    {
        linux::scan_cpu_frequency(machine);
    }
    #[cfg(target_os = "macos")]
    {
        // macOS doesn't provide per-CPU frequency info
        // Frequency is set to 0.0 (N/A) in darwin.rs
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = machine;
    }
}

/// Scan disk IO statistics
pub fn scan_disk_io(machine: &mut Machine) {
    #[cfg(target_os = "linux")]
    {
        linux::scan_disk_io(machine);
    }
    #[cfg(target_os = "macos")]
    {
        // TODO: macOS disk IO statistics; until then the meters say "no data"
        machine.mark_disk_io_unavailable();
    }
    #[cfg(target_os = "aix")]
    {
        aix::scan_disk_io(machine);
    }
}

/// Scan network IO statistics
pub fn scan_network_io(machine: &mut Machine) {
    #[cfg(target_os = "linux")]
    {
        linux::scan_network_io(machine);
    }
    #[cfg(target_os = "macos")]
    {
        // TODO: macOS network IO statistics; until then the meter says "no data"
        machine.mark_net_io_unavailable();
    }
    #[cfg(target_os = "aix")]
    {
        aix::scan_network_io(machine);
    }
}

/// Scan file descriptor statistics
pub fn scan_file_descriptors(machine: &mut Machine) {
    #[cfg(target_os = "linux")]
    {
        linux::scan_file_descriptors(machine);
    }
    #[cfg(target_os = "macos")]
    {
        darwin::scan_file_descriptors(machine);
    }
    #[cfg(target_os = "aix")]
    {
        aix::scan_file_descriptors(machine);
    }
}

/// Get system information (hostname, kernel version, etc.)
pub fn get_system_info(machine: &mut Machine) {
    #[cfg(target_os = "linux")]
    {
        linux::get_system_info(machine);
    }
    #[cfg(target_os = "macos")]
    {
        darwin::get_system_info(machine);
    }
    #[cfg(target_os = "aix")]
    {
        aix::get_system_info(machine);
    }
}

/// Scan system-wide metrics used by the header meters.
///
/// This runs on every refresh cycle, even while process updates are paused,
/// so the meters keep refreshing independently of the process table.
pub fn scan_system(machine: &mut Machine) {
    // Update timing first: the disk and network IO meters compute rates from it
    machine.scan();

    scan_cpu(machine);
    scan_cpu_frequency(machine);
    scan_memory(machine);
    scan_disk_io(machine);
    scan_network_io(machine);
    scan_file_descriptors(machine);
    get_system_info(machine);
}

/// Scan the process table.
///
/// Must be called after `scan_system` so CPU count and memory totals are current.
/// Skipped while paused.
pub fn scan_tables(machine: &mut Machine) {
    machine.scan_tables_prepare();
    scan_processes(machine);
    // Note: update_processes() is called by the UI layer after this
    // so it can pass CommandStrParams for building merged command strings
}

/// Perform a full scan of both system metrics and the process table
pub fn scan(machine: &mut Machine) {
    scan_system(machine);
    scan_tables(machine);
}
