//! Disk IO Meter
//!
//! Displays disk read/write rates and utilization, matching C htop's DiskIOMeter.

use super::{
    BarSegment, GraphData, Meter, MeterArea, MeterMode, draw_bar_with_text, draw_graph, draw_led,
};
use crate::core::{Machine, Settings};
use crate::ui::ColorElement;
use crate::ui::Crt;

/// Rate status for the disk IO meters
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RateStatus {
    Init,   // Initializing, no previous data
    Data,   // Have valid rate data
    Stale,  // Data is stale (> 30 seconds old)
    NoData, // No data available (read failed)
}

impl RateStatus {
    /// Whether the machine's disk figures are usable, as C htop's
    /// DiskIOUpdateCache: no data when they cannot be read, initialising
    /// until a second reading gives rates, stale when those rates span over
    /// 30 seconds (after a suspend, or a run of failed reads)
    pub(super) fn of(machine: &Machine) -> Self {
        if machine.disk_io_unavailable {
            Self::NoData
        } else if machine.disk_io_samples < 2 {
            Self::Init
        } else if machine.disk_io_interval_ms > 30_000 {
            Self::Stale
        } else {
            Self::Data
        }
    }
}

/// Busy time above this percentage is highlighted, as C htop
pub(super) const BUSY_NOTICE_PERCENT: f64 = 40.0;

/// Busy time per disk, 0 to 1, for bars and graphs: the summed percentage
/// over the disks, capped (C htop's cached_utilisation_norm)
pub(super) fn busy_fraction(busy_percent: f64, num_disks: u64) -> f64 {
    if num_disks == 0 {
        return 0.0;
    }
    (busy_percent / 100.0 / num_disks as f64).min(1.0)
}

/// Disk IO Meter
///
/// Displays disk read/write rates and utilization.
/// In bar mode, shows two half-width bars: one for rate, one for utilization.
/// In text mode, shows "read: XiB/s write: YiB/s; Z% busy (N disks)".
#[derive(Debug)]
pub struct DiskIOMeter {
    mode: MeterMode,
    status: RateStatus,
    /// Cached read rate in bytes per second
    read_rate: f64,
    /// Cached write rate in bytes per second
    write_rate: f64,
    /// Disk utilization as percentage (0-100)
    utilization: f64,
    /// Normalized utilization (0-1) for bar display
    utilization_norm: f64,
    /// Number of disks
    num_disks: u64,
    /// Graph data for historical display
    graph_data: GraphData,
}

impl Default for DiskIOMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl DiskIOMeter {
    pub fn new() -> Self {
        Self {
            mode: MeterMode::Text, // Default to text mode like C htop
            status: RateStatus::Init,
            read_rate: 0.0,
            write_rate: 0.0,
            utilization: 0.0,
            utilization_norm: 0.0,
            num_disks: 0,
            graph_data: GraphData::new(),
        }
    }

    /// Format a rate value using human-readable units (like C htop's Meter_humanUnit)
    pub(crate) fn human_unit(bytes_per_sec: f64) -> String {
        const UNIT_PREFIXES: [char; 5] = ['K', 'M', 'G', 'T', 'P'];
        // Convert to KiB/s first (divide by 1024)
        let mut val = bytes_per_sec / 1024.0;
        let mut i = 0;

        while val >= 1000.0 && i < UNIT_PREFIXES.len() - 1 {
            val /= 1024.0;
            i += 1;
        }

        if val < 10.0 {
            format!("{:.2}{}", val, UNIT_PREFIXES[i])
        } else if val < 100.0 {
            format!("{:.1}{}", val, UNIT_PREFIXES[i])
        } else {
            format!("{:.0}{}", val, UNIT_PREFIXES[i])
        }
    }
}

impl Meter for DiskIOMeter {
    fn name(&self) -> &'static str {
        "DiskIO"
    }

    fn caption(&self) -> &str {
        "Disk IO"
    }

    fn update(&mut self, machine: &Machine) {
        // Rates may be 0 when the disks are idle; that is still data
        self.status = RateStatus::of(machine);
        if self.status != RateStatus::Data {
            return;
        }
        self.read_rate = machine.disk_io_read_rate;
        self.write_rate = machine.disk_io_write_rate;
        self.utilization = machine.disk_io_utilization;
        self.num_disks = machine.disk_io_num_disks;

        self.utilization_norm = busy_fraction(self.utilization, self.num_disks);
    }

    fn draw(&mut self, crt: &mut Crt, _machine: &Machine, settings: &Settings, area: MeterArea) {
        let MeterArea { x, y, .. } = area;
        match self.mode {
            MeterMode::Bar => {
                // C htop style: single bar with text inside
                // Format: "Disk IO[|||||      r: 0KiB/s w: 0KiB/s 0.0%]"

                // Handle non-data states
                let text = if self.status != RateStatus::Data {
                    match self.status {
                        RateStatus::Init => "init".to_string(),
                        RateStatus::Stale => "stale".to_string(),
                        RateStatus::NoData => "no data".to_string(),
                        RateStatus::Data => unreachable!(),
                    }
                } else {
                    // Format: "r: <rate>iB/s w: <rate>iB/s <util>%"
                    let read_str = Self::human_unit(self.read_rate);
                    let write_str = Self::human_unit(self.write_rate);
                    format!(
                        "r:{}iB/s w:{}iB/s {:.1}%",
                        read_str, write_str, self.utilization
                    )
                };

                // Bar segments: read rate + write rate (stacked)
                // Normalize rates for display - use a logarithmic scale or fixed max
                const MAX_RATE: f64 = 1024.0 * 1024.0 * 1024.0; // 1 GB/s
                let read_norm = (self.read_rate / MAX_RATE).min(1.0);
                let write_norm = (self.write_rate / MAX_RATE).min(1.0);

                let segments = [
                    BarSegment {
                        value: read_norm,
                        attr: crt.color(ColorElement::MeterValueIORead),
                    },
                    BarSegment {
                        value: write_norm,
                        attr: crt.color(ColorElement::MeterValueIOWrite),
                    },
                ];

                draw_bar_with_text(crt, area, self.caption(), &segments, 1.0, &text);
            }
            MeterMode::Text => {
                let caption_attr = crt.color(ColorElement::MeterText);
                let reset_attr = crt.color(ColorElement::ResetColor);

                crt.with_window(|win| {
                    let _ = win.mv(y, x);
                    let _ = win.attrset(caption_attr);
                    let _ = win.addstr(self.caption());
                    let _ = win.addstr(": ");
                });

                // Handle non-data states
                if self.status != RateStatus::Data {
                    let (text, color) = match self.status {
                        RateStatus::Init => ("initializing...", ColorElement::MeterValue),
                        RateStatus::Stale => ("stale data", ColorElement::MeterValueWarn),
                        RateStatus::NoData => ("no data", ColorElement::MeterValueError),
                        RateStatus::Data => unreachable!(),
                    };
                    let attr = crt.color(color);
                    crt.with_window(|win| {
                        let _ = win.attrset(attr);
                        let _ = win.addstr(text);
                        let _ = win.attrset(reset_attr);
                    });
                    return;
                }

                let text_attr = crt.color(ColorElement::MeterText);
                let read_attr = crt.color(ColorElement::MeterValueIORead);
                let write_attr = crt.color(ColorElement::MeterValueIOWrite);
                let value_attr = crt.color(ColorElement::MeterValue);

                // Utilization - highlight if > 40%
                let util_color = if self.utilization > BUSY_NOTICE_PERCENT {
                    crt.color(ColorElement::MeterValueNotice)
                } else {
                    value_attr
                };

                let read_str = Self::human_unit(self.read_rate);
                let write_str = Self::human_unit(self.write_rate);
                let util_str = format!("{:.1}%", self.utilization);

                // Format: "Disk IO: <util>% read: <rate>KiB/s write: <rate>KiB/s"
                crt.with_window(|win| {
                    let _ = win.attrset(util_color);
                    let _ = win.addstr(&util_str);

                    let _ = win.attrset(text_attr);
                    let _ = win.addstr(" read: ");

                    let _ = win.attrset(read_attr);
                    let _ = win.addstr(&read_str);
                    let _ = win.addstr("iB/s");

                    let _ = win.attrset(text_attr);
                    let _ = win.addstr(" write: ");

                    let _ = win.attrset(write_attr);
                    let _ = win.addstr(&write_str);
                    let _ = win.addstr("iB/s");

                    let _ = win.attrset(reset_attr);
                });
            }
            MeterMode::Graph => {
                // For graph mode, use combined read+write rate as percentage of max
                // This is a simplified approach - C htop doesn't support graph mode for DiskIO
                if self.status == RateStatus::Data {
                    const MAX_RATE: f64 = 1024.0 * 1024.0 * 1024.0; // 1 GB/s
                    let combined = self.read_rate + self.write_rate;
                    let normalized = (combined / MAX_RATE).min(1.0);

                    self.graph_data.record(normalized, settings.delay * 100);
                }

                draw_graph(crt, area, &self.graph_data, self.caption());
            }
            MeterMode::Led => {
                // Format rate values for LED display
                let caption = format!("{}: ", self.caption());
                if self.status != RateStatus::Data {
                    let text = match self.status {
                        RateStatus::Init => "----",
                        RateStatus::Stale => "OLD",
                        RateStatus::NoData => "N/A",
                        RateStatus::Data => unreachable!(),
                    };
                    draw_led(crt, area, &caption, text);
                } else {
                    // Same format as Text mode: "<util>% read: <rate>iB/s write: <rate>iB/s"
                    let text = format!(
                        "{:.1}% read: {}iB/s write: {}iB/s",
                        self.utilization,
                        Self::human_unit(self.read_rate),
                        Self::human_unit(self.write_rate)
                    );
                    draw_led(crt, area, &caption, &text);
                }
            }
            MeterMode::StackedGraph => {
                // StackedGraph not supported for DiskIO meter
            }
        }
    }

    fn height(&self) -> i32 {
        self.mode.default_height()
    }

    fn mode(&self) -> MeterMode {
        self.mode
    }

    fn set_mode(&mut self, mode: MeterMode) {
        self.mode = mode;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::Machine;

    #[test]
    fn disk_status_follows_c_htop() {
        let mut machine = Machine::default();
        let read_at = |machine: &mut Machine, ms: u64, read: u64, busy: u64| {
            machine.system_scan_ms = ms;
            machine.record_disk_io_sample(read, 0, busy, 2);
        };
        read_at(&mut machine, 9_000, 0, 0);
        // One reading gives no rates yet
        assert_eq!(RateStatus::of(&machine), RateStatus::Init);
        read_at(&mut machine, 10_000, 4096, 500);
        assert_eq!(RateStatus::of(&machine), RateStatus::Data);
        // 4 KiB and 500 ms busy over one second
        assert_eq!(machine.disk_io_read_rate, 4096.0);
        assert_eq!(machine.disk_io_utilization, 50.0);
        assert_eq!(busy_fraction(machine.disk_io_utilization, 2), 0.25);
        // No disks counted is still data (0% busy)
        assert_eq!(busy_fraction(50.0, 0), 0.0);
        // Rates over a long gap (a suspend) are stale, however recent
        read_at(&mut machine, 45_000, 4096, 500);
        assert_eq!(RateStatus::of(&machine), RateStatus::Stale);
        read_at(&mut machine, 46_000, 4096, 500);
        assert_eq!(RateStatus::of(&machine), RateStatus::Data);
        machine.mark_disk_io_unavailable();
        assert_eq!(RateStatus::of(&machine), RateStatus::NoData);
    }

    // ==================== Constructor Tests ====================

    #[test]
    fn test_diskio_meter_new() {
        let meter = DiskIOMeter::new();
        assert_eq!(meter.mode, MeterMode::Text);
        assert_eq!(meter.status, RateStatus::Init);
        assert_eq!(meter.read_rate, 0.0);
        assert_eq!(meter.write_rate, 0.0);
        assert_eq!(meter.utilization, 0.0);
        assert_eq!(meter.num_disks, 0);
    }

    #[test]
    fn test_diskio_meter_default() {
        let meter = DiskIOMeter::default();
        assert_eq!(meter.mode, MeterMode::Text);
        assert_eq!(meter.status, RateStatus::Init);
    }

    // ==================== human_unit Tests ====================
    // DiskIO human_unit converts bytes/sec to KiB/s first, then scales

    #[test]
    fn test_human_unit_bytes_to_kilobytes() {
        // 0 bytes/sec = 0 KiB/s
        assert_eq!(DiskIOMeter::human_unit(0.0), "0.00K");

        // 1024 bytes/sec = 1.00 KiB/s
        assert_eq!(DiskIOMeter::human_unit(1024.0), "1.00K");

        // 5120 bytes/sec = 5.00 KiB/s
        assert_eq!(DiskIOMeter::human_unit(5120.0), "5.00K");
    }

    #[test]
    fn test_human_unit_kilobytes_precision() {
        // Values < 10 get 2 decimal places
        assert_eq!(DiskIOMeter::human_unit(1024.0), "1.00K");
        assert_eq!(DiskIOMeter::human_unit(9.0 * 1024.0), "9.00K");

        // Values 10-99 get 1 decimal place
        assert_eq!(DiskIOMeter::human_unit(10.0 * 1024.0), "10.0K");
        assert_eq!(DiskIOMeter::human_unit(99.0 * 1024.0), "99.0K");

        // Values >= 100 get 0 decimal places
        assert_eq!(DiskIOMeter::human_unit(100.0 * 1024.0), "100K");
        assert_eq!(DiskIOMeter::human_unit(999.0 * 1024.0), "999K");
    }

    #[test]
    fn test_human_unit_megabytes() {
        // 1000 KiB/s = 1000K, which becomes ~0.98M (scales at 1000, not 1024)
        // Actually the scaling happens when val >= 1000

        // 1 MiB/s = 1024 * 1024 bytes/sec
        let mib = 1024.0 * 1024.0;
        assert_eq!(DiskIOMeter::human_unit(mib), "1.00M");

        // 10 MiB/s
        assert_eq!(DiskIOMeter::human_unit(10.0 * mib), "10.0M");

        // 100 MiB/s
        assert_eq!(DiskIOMeter::human_unit(100.0 * mib), "100M");
    }

    #[test]
    fn test_human_unit_gigabytes() {
        // 1 GiB/s = 1024 * 1024 * 1024 bytes/sec
        let gib = 1024.0 * 1024.0 * 1024.0;
        assert_eq!(DiskIOMeter::human_unit(gib), "1.00G");

        // 5 GiB/s
        assert_eq!(DiskIOMeter::human_unit(5.0 * gib), "5.00G");
    }

    #[test]
    fn test_human_unit_typical_disk_rates() {
        // Typical HDD sequential: ~150 MB/s
        let hdd_rate = 150.0 * 1024.0 * 1024.0;
        assert_eq!(DiskIOMeter::human_unit(hdd_rate), "150M");

        // Typical SSD: ~500 MB/s
        let ssd_rate = 500.0 * 1024.0 * 1024.0;
        assert_eq!(DiskIOMeter::human_unit(ssd_rate), "500M");

        // NVMe SSD: ~3 GB/s
        let nvme_rate = 3.0 * 1024.0 * 1024.0 * 1024.0;
        assert_eq!(DiskIOMeter::human_unit(nvme_rate), "3.00G");
    }

    // ==================== Update Tests ====================

    #[test]
    fn test_diskio_meter_update_init() {
        let mut meter = DiskIOMeter::new();
        let machine = Machine::default();

        // No previous data -> Init status
        meter.update(&machine);
        assert_eq!(meter.status, RateStatus::Init);
    }

    #[test]
    fn test_diskio_meter_update_with_data() {
        let mut meter = DiskIOMeter::new();
        let machine = Machine {
            disk_io_last_update: 1000,
            disk_io_samples: 2,
            disk_io_read_rate: 1024.0 * 1024.0, // 1 MiB/s
            disk_io_write_rate: 512.0 * 1024.0, // 512 KiB/s
            disk_io_utilization: 50.0,
            disk_io_num_disks: 2,
            ..Default::default()
        };
        meter.update(&machine);

        assert_eq!(meter.status, RateStatus::Data);
        assert_eq!(meter.read_rate, 1024.0 * 1024.0);
        assert_eq!(meter.write_rate, 512.0 * 1024.0);
        assert_eq!(meter.utilization, 50.0);
        assert_eq!(meter.num_disks, 2);
    }

    #[test]
    fn test_diskio_meter_update_stale() {
        let mut meter = DiskIOMeter::new();
        let machine = Machine {
            disk_io_last_update: 1000,
            disk_io_samples: 2,
            disk_io_num_disks: 1,        // Need disks to not be Init
            disk_io_interval_ms: 31_000, // rates over > 30 s are stale
            ..Default::default()
        };
        meter.update(&machine);
        assert_eq!(meter.status, RateStatus::Stale);
    }

    // ==================== Meter Trait Tests ====================

    #[test]
    fn test_diskio_meter_name() {
        let meter = DiskIOMeter::new();
        assert_eq!(meter.name(), "DiskIO");
    }

    #[test]
    fn test_diskio_meter_caption() {
        let meter = DiskIOMeter::new();
        assert_eq!(meter.caption(), "Disk IO");
    }

    #[test]
    fn test_diskio_meter_mode() {
        let mut meter = DiskIOMeter::new();
        assert_eq!(meter.mode(), MeterMode::Text);

        meter.set_mode(MeterMode::Bar);
        assert_eq!(meter.mode(), MeterMode::Bar);

        meter.set_mode(MeterMode::Graph);
        assert_eq!(meter.mode(), MeterMode::Graph);

        meter.set_mode(MeterMode::Led);
        assert_eq!(meter.mode(), MeterMode::Led);
    }

    #[test]
    fn test_diskio_meter_height() {
        let mut meter = DiskIOMeter::new();

        meter.set_mode(MeterMode::Bar);
        assert_eq!(meter.height(), 1);

        meter.set_mode(MeterMode::Text);
        assert_eq!(meter.height(), 1);

        meter.set_mode(MeterMode::Graph);
        assert_eq!(meter.height(), 4);

        meter.set_mode(MeterMode::Led);
        assert_eq!(meter.height(), 3);
    }
}
