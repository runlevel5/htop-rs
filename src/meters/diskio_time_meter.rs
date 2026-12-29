//! DiskIO Time Meter
//!
//! Displays the percentage of time the disks were busy, as C htop's
//! DiskIOTimeMeter.

use super::RateStatus;
use super::diskio_meter::{BUSY_NOTICE_PERCENT, busy_fraction};
use super::{BarSegment, GraphData, Meter, MeterArea, MeterMode, TextSegment};
use super::{draw_bar_with_text, draw_graph, draw_led, draw_text_segments};
use crate::core::{Machine, Settings};
use crate::ui::{ColorElement, Crt};

/// DiskIO Time Meter - displays disk percent time busy
#[derive(Debug)]
pub struct DiskIOTimeMeter {
    mode: MeterMode,
    status: RateStatus,
    /// Time spent on I/O as a percentage of the interval, summed over the
    /// disks, so it can exceed 100 with several busy disks
    busy_percent: f64,
    /// Busy time per disk, 0 to 1, for bars and graphs
    busy_fraction: f64,
    num_disks: u64,
    graph_data: GraphData,
}

impl Default for DiskIOTimeMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl DiskIOTimeMeter {
    pub fn new() -> Self {
        Self {
            mode: MeterMode::Text,
            status: RateStatus::Init,
            busy_percent: 0.0,
            busy_fraction: 0.0,
            num_disks: 0,
            graph_data: GraphData::new(),
        }
    }

    /// Whether to name the number of disks: when there are several (C htop)
    fn shows_disk_count(&self) -> bool {
        (2..1000).contains(&self.num_disks)
    }

    /// " (Ndisks)" when there are several, as C htop's short text
    fn disks_suffix(&self) -> String {
        if self.shows_disk_count() {
            format!(" ({}disks)", self.num_disks)
        } else {
            String::new()
        }
    }

    /// The short text bars and LEDs show (C htop's txtBuffer)
    fn short_text(&self) -> String {
        match self.status {
            RateStatus::Init => "init".into(),
            RateStatus::Stale => "stale".into(),
            RateStatus::NoData => "no data".into(),
            RateStatus::Data => format!("{:.1}%{}", self.busy_percent, self.disks_suffix()),
        }
    }

    /// Text mode: "12.3% busy (2 disks)", or the status
    fn draw_text(&self, crt: &mut Crt, area: MeterArea) {
        let label = crt.color(ColorElement::MeterText);
        let value = crt.color(ColorElement::MeterValue);
        let busy_attr = if self.busy_percent > BUSY_NOTICE_PERCENT {
            crt.color(ColorElement::MeterValueNotice)
        } else {
            value
        };
        let busy = format!("{:.1}%", self.busy_percent);
        let disks = self.num_disks.to_string();
        let segment = |text, attr| TextSegment { text, attr };
        let mut segments = vec![segment(self.caption(), label)];
        match self.status {
            RateStatus::Init => segments.push(segment("initializing...", value)),
            RateStatus::Stale => {
                segments.push(segment(
                    "stale data",
                    crt.color(ColorElement::MeterValueWarn),
                ));
            }
            RateStatus::NoData => {
                segments.push(segment("no data", crt.color(ColorElement::MeterValueError)));
            }
            RateStatus::Data => {
                segments.extend([segment(&busy, busy_attr), segment(" busy", label)]);
                if self.shows_disk_count() {
                    segments.extend([
                        segment(" (", label),
                        segment(&disks, value),
                        segment(" disks)", label),
                    ]);
                }
            }
        }
        draw_text_segments(crt, area.x, area.y, &segments);
    }
}

impl Meter for DiskIOTimeMeter {
    fn name(&self) -> &'static str {
        "DiskIOTime"
    }

    fn caption(&self) -> &str {
        "Dsk: "
    }

    fn update(&mut self, machine: &Machine) {
        self.status = RateStatus::of(&machine.disk_io_clock);
        if self.status != RateStatus::Data {
            return;
        }
        self.busy_percent = machine.disk_io_utilization;
        self.num_disks = machine.disk_io_num_disks;
        self.busy_fraction = busy_fraction(self.busy_percent, self.num_disks);
    }

    fn draw(&mut self, crt: &mut Crt, _machine: &Machine, settings: &Settings, area: MeterArea) {
        match self.mode {
            MeterMode::Bar => {
                let segment = BarSegment {
                    value: self.busy_fraction,
                    attr: crt.color(ColorElement::MeterValueNotice),
                };
                // Bar captions are 3 characters, as C htop
                draw_bar_with_text(crt, area, "Dsk", &[segment], 1.0, &self.short_text());
            }
            MeterMode::Text => self.draw_text(crt, area),
            MeterMode::Graph | MeterMode::StackedGraph => {
                // Recorded every update, holding the last value while there
                // is no fresh data, so the graph keeps scrolling (C htop)
                self.graph_data
                    .record(self.busy_fraction, settings.delay * 100);
                draw_graph(crt, area, &self.graph_data, self.caption());
            }
            MeterMode::Led => draw_led(crt, area, self.caption(), &self.short_text()),
        }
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

    /// A machine with two disk readings a second apart
    fn machine_with(utilization: f64, num_disks: u64) -> Machine {
        Machine {
            disk_io_clock: crate::core::IoRateClock {
                samples: 2,
                interval_ms: 1_000,
                ..Default::default()
            },
            disk_io_num_disks: num_disks,
            disk_io_utilization: utilization,
            ..Default::default()
        }
    }

    #[test]
    fn test_diskio_time_meter_identity() {
        let meter = DiskIOTimeMeter::default();
        assert_eq!(meter.name(), "DiskIOTime");
        assert_eq!(meter.caption(), "Dsk: ");
        assert_eq!(meter.mode(), MeterMode::Text);
    }

    #[test]
    fn waits_for_the_first_scan() {
        let mut meter = DiskIOTimeMeter::new();
        meter.update(&Machine::default());
        assert_eq!(meter.short_text(), "init");
    }

    #[test]
    fn busy_time_is_shown_per_interval_and_per_disk() {
        let mut meter = DiskIOTimeMeter::new();
        meter.update(&machine_with(150.0, 3));
        assert_eq!(meter.short_text(), "150.0% (3disks)");
        assert_eq!(meter.busy_fraction, 0.5);

        meter.update(&machine_with(42.5, 1));
        assert_eq!(meter.short_text(), "42.5%");
        assert_eq!(meter.busy_fraction, 0.425);
    }

    #[test]
    fn old_figures_are_stale() {
        let mut meter = DiskIOTimeMeter::new();
        let mut machine = machine_with(10.0, 1);
        // Rates averaged over a minute-long gap between readings
        machine.disk_io_clock.interval_ms = 60_000;
        meter.update(&machine);
        assert_eq!(meter.short_text(), "stale");
    }
}
