//! Zram Meter
//!
//! Shows how much of the zram devices' capacity holds data, and how well it
//! compresses, from /sys/block/zram* (Linux), as C htop's ZramMeter.

use std::path::Path;

use super::human_unit;
use super::meter_bg_scanner::{MeterDataId, MeterExpensiveData};
use super::{BarSegment, GraphData, Meter, MeterArea, MeterMode, TextSegment};
use super::{draw_bar_with_text, draw_graph, draw_led, draw_no_data, draw_text_segments};
use crate::core::{Machine, Settings};
use crate::ui::{ColorElement, Crt};

/// Zram use over all devices, in KiB
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ZramUsage {
    /// The devices' capacity (disksize)
    pub total: u64,
    /// Memory the stored data takes, compressed
    pub compressed: u64,
    /// The stored data's own size
    pub original: u64,
}

impl ZramUsage {
    /// Read /sys/block/zram*; run by the meter background scanner. None on
    /// other systems (an htoprc copied from Linux can still list the meter);
    /// on Linux without zram devices there is none.
    pub fn read() -> Option<Self> {
        cfg!(target_os = "linux").then(|| Self::read_from(Path::new("/sys/block")))
    }

    /// Sum the zramN devices of a block directory: disksize, and the first
    /// two fields of mm_stat (original and compressed data size), in bytes
    fn read_from(dir: &Path) -> Self {
        let (mut total, mut compressed, mut original) = (0u64, 0u64, 0u64);
        let Ok(entries) = std::fs::read_dir(dir) else {
            return Self::default();
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let is_zram = name
                .to_str()
                .and_then(|name| name.strip_prefix("zram"))
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
            if !is_zram {
                continue;
            }
            let path = entry.path();
            let disksize = std::fs::read_to_string(path.join("disksize"));
            let mm_stat = std::fs::read_to_string(path.join("mm_stat"));
            let (Ok(disksize), Ok(mm_stat)) = (disksize, mm_stat) else {
                continue;
            };
            let mut fields = mm_stat.split_whitespace().map(str::parse::<u64>);
            if let (Ok(size), Some(Ok(orig)), Some(Ok(compr))) =
                (disksize.trim().parse::<u64>(), fields.next(), fields.next())
            {
                total += size;
                original += orig;
                compressed += compr;
            }
        }
        Self {
            total: total / 1024,
            // Compressed data never shows as larger than the data (C htop)
            compressed: compressed.min(original) / 1024,
            original: original / 1024,
        }
    }
}

/// Zram Meter - displays zram compressed memory usage
#[derive(Debug)]
pub struct ZramMeter {
    mode: MeterMode,
    /// None where the system has no zram to read (not Linux)
    usage: Option<ZramUsage>,
    graph_data: GraphData,
}

impl Default for ZramMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl ZramMeter {
    pub fn new() -> Self {
        Self {
            mode: MeterMode::Bar,
            usage: Some(ZramUsage::default()),
            graph_data: GraphData::new(),
        }
    }

    /// The text bars show: compressed(original)/total
    fn short_text(&self) -> String {
        let u = self.usage.unwrap_or_default();
        format!(
            "{}({})/{}",
            human_unit(u.compressed as f64),
            human_unit(u.original as f64),
            human_unit(u.total as f64)
        )
    }
}

impl Meter for ZramMeter {
    fn name(&self) -> &'static str {
        "Zram"
    }

    fn caption(&self) -> &str {
        "zrm"
    }

    fn update(&mut self, _machine: &Machine) {
        // The devices are read by the meter background scanner
    }

    fn expensive_data_id(&self) -> Option<MeterDataId> {
        Some(MeterDataId::Zram)
    }

    fn merge_expensive_data(&mut self, data: &MeterExpensiveData) {
        if let MeterExpensiveData::Zram(usage) = data {
            self.usage = *usage;
        }
    }

    fn draw(&mut self, crt: &mut Crt, _machine: &Machine, settings: &Settings, area: MeterArea) {
        let Some(u) = self.usage else {
            draw_no_data(crt, area, self.mode, self.caption());
            return;
        };
        let total = u.total as f64;
        let compressed = u.compressed as f64;
        let original = u.original as f64;
        match self.mode {
            MeterMode::Bar => {
                let segments = [
                    BarSegment {
                        value: compressed,
                        attr: crt.color(ColorElement::ZramCompressed),
                    },
                    // The rest of the original size: what compression saved
                    BarSegment {
                        value: original - compressed,
                        attr: crt.color(ColorElement::ZramUncompressed),
                    },
                ];
                let text = self.short_text();
                draw_bar_with_text(crt, area, "zrm", &segments, total, &text);
            }
            MeterMode::Text => {
                // "zrm:TOTAL used:COMPRESSED uncompressed:ORIGINAL"
                let label = crt.color(ColorElement::MeterText);
                let value = crt.color(ColorElement::MeterValue);
                let total_text = human_unit(total);
                let used_text = human_unit(compressed);
                let original_text = human_unit(original);
                let segment = |text, attr| TextSegment { text, attr };
                let segments = [
                    segment("zrm:", label),
                    segment(&total_text, value),
                    segment(" used:", label),
                    segment(&used_text, value),
                    segment(" uncompressed:", label),
                    segment(&original_text, value),
                ];
                draw_text_segments(crt, area.x, area.y, &segments);
            }
            MeterMode::Graph | MeterMode::StackedGraph => {
                let used = if total > 0.0 { original / total } else { 0.0 };
                self.graph_data.record(used, settings.delay * 100);
                draw_graph(crt, area, &self.graph_data, "zrm");
            }
            MeterMode::Led => {
                let text = format!(
                    ":{} used:{} uncompressed:{}",
                    human_unit(total),
                    human_unit(compressed),
                    human_unit(original)
                );
                draw_led(crt, area, "zrm", &text);
            }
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

    /// A block directory with the given (name, disksize, mm_stat)
    fn sysfs(devices: &[(&str, &str, &str)]) -> crate::meters::TestDir {
        let dir = crate::meters::TestDir::new();
        for &(name, disksize, mm_stat) in devices {
            let sub = dir.path().join(name);
            std::fs::create_dir(&sub).unwrap();
            std::fs::write(sub.join("disksize"), disksize).unwrap();
            std::fs::write(sub.join("mm_stat"), mm_stat).unwrap();
        }
        dir
    }

    #[test]
    fn sums_the_zram_devices() {
        let dir = sysfs(&[
            // 4 GiB device holding 1 GiB in 256 MiB
            (
                "zram0",
                "4294967296\n",
                "1073741824 268435456 280000000 0 300000000 10 0 0 0\n",
            ),
            // 1 GiB device holding 512 MiB in 128 MiB
            ("zram1", "1073741824\n", "536870912 134217728 1 2 3\n"),
            // Not zram devices
            ("sda", "1\n", "1 1\n"),
            ("zramx", "1\n", "1 1\n"),
        ]);
        let usage = ZramUsage::read_from(dir.path());
        assert_eq!(usage.total, 5 * 1024 * 1024);
        assert_eq!(usage.original, 1536 * 1024);
        assert_eq!(usage.compressed, 384 * 1024);
    }

    #[test]
    fn compressed_never_exceeds_the_data() {
        let dir = sysfs(&[("zram0", "1048576\n", "4096 8192\n")]);
        let usage = ZramUsage::read_from(dir.path());
        assert_eq!((usage.original, usage.compressed), (4, 4));
    }

    #[test]
    fn no_devices_means_none() {
        assert_eq!(
            ZramUsage::read_from(Path::new("/nonexistent")),
            ZramUsage::default()
        );
        let dir = sysfs(&[("zram0", "garbage", "")]);
        assert_eq!(ZramUsage::read_from(dir.path()), ZramUsage::default());
    }

    #[test]
    fn bar_text_shows_compressed_original_and_total() {
        let mut meter = ZramMeter::new();
        assert_eq!(meter.short_text(), "0K(0K)/0K");
        meter.merge_expensive_data(&MeterExpensiveData::Zram(Some(ZramUsage {
            total: 4 * 1024 * 1024,
            compressed: 256 * 1024,
            original: 1024 * 1024,
        })));
        assert_eq!(meter.short_text(), "256M(1.00G)/4.00G");
        meter.merge_expensive_data(&MeterExpensiveData::Zram(None));
        assert_eq!(meter.usage, None);
    }

    #[test]
    fn names_and_modes() {
        let meter = ZramMeter::new();
        assert_eq!(meter.name(), "Zram");
        assert_eq!(meter.caption(), "zrm");
        assert_eq!(meter.mode(), MeterMode::Bar);
        assert_eq!(meter.expensive_data_id(), Some(MeterDataId::Zram));
    }
}
