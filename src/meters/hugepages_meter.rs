//! HugePages Meter
//!
//! Shows how much of the configured huge page memory is in use, per page
//! size, from /sys/kernel/mm/hugepages (Linux), as C htop's HugePageMeter.

use std::path::Path;

use super::human_unit;
use super::meter_bg_scanner::{MeterDataId, MeterExpensiveData};
use super::{BarSegment, GraphData, Meter, MeterArea, MeterMode, TextSegment};
use super::{draw_bar_with_text, draw_graph, draw_led, draw_no_data, draw_text_segments};
use crate::core::{Machine, Settings};
use crate::ui::{ColorElement, Crt};

/// Page sizes shown at most, each with its own colour (C htop)
const MAX_PAGE_SIZES: usize = 4;

const COLORS: [ColorElement; MAX_PAGE_SIZES] = [
    ColorElement::HugePage1,
    ColorElement::HugePage2,
    ColorElement::HugePage3,
    ColorElement::HugePage4,
];

/// One page size's use, in KiB
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PageSizeUse {
    pub page_size: u64,
    pub used: u64,
}

/// Huge page memory, in KiB
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HugePageUsage {
    /// All configured huge pages, of every size
    pub total: u64,
    /// The smallest page sizes with pages configured (C htop shows four),
    /// smallest first; the first `count` are filled
    pub sizes: [PageSizeUse; MAX_PAGE_SIZES],
    pub count: usize,
}

impl HugePageUsage {
    /// Read /sys/kernel/mm/hugepages; run by the meter background scanner.
    /// None on other systems (an htoprc copied from Linux can still list
    /// the meter); on Linux without huge page support there are none.
    pub fn read() -> Option<Self> {
        cfg!(target_os = "linux").then(|| Self::read_from(Path::new("/sys/kernel/mm/hugepages")))
    }

    /// Read a hugepages directory: one hugepages-<size>kB directory per page
    /// size, with nr_hugepages and free_hugepages
    fn read_from(dir: &Path) -> Self {
        let mut total = 0;
        let mut found = Vec::new();
        let read_count = |path: &Path| -> Option<u64> {
            std::fs::read_to_string(path).ok()?.trim().parse().ok()
        };
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let Some(page_size) = name
                .to_str()
                .and_then(|name| name.strip_prefix("hugepages-"))
                .and_then(|rest| rest.strip_suffix("kB"))
                .and_then(|size| size.parse::<u64>().ok())
            else {
                continue;
            };
            let path = entry.path();
            let Some(pages) = read_count(&path.join("nr_hugepages")).filter(|&n| n > 0) else {
                continue;
            };
            let Some(free) = read_count(&path.join("free_hugepages")) else {
                continue;
            };
            total += pages * page_size;
            found.push(PageSizeUse {
                page_size,
                used: pages.saturating_sub(free) * page_size,
            });
        }
        found.sort_unstable_by_key(|size| size.page_size);
        let mut usage = Self {
            total,
            ..Self::default()
        };
        for (slot, size) in usage.sizes.iter_mut().zip(found) {
            *slot = size;
            usage.count += 1;
        }
        usage
    }

    /// The page sizes the meter shows
    fn shown(&self) -> &[PageSizeUse] {
        &self.sizes[..self.count.min(MAX_PAGE_SIZES)]
    }
}

/// A page size as C htop labels it: " 2M:", " 1G:", " 64K:"
fn size_label(size_kb: u64) -> String {
    let (value, unit) = if size_kb >= 1 << 20 {
        (size_kb >> 20, 'G')
    } else if size_kb >= 1 << 10 {
        (size_kb >> 10, 'M')
    } else {
        (size_kb, 'K')
    };
    format!(" {value}{unit}:")
}

/// HugePages Meter - displays HugePages usage
#[derive(Debug)]
pub struct HugePagesMeter {
    mode: MeterMode,
    /// None where the system has no huge pages to read (not Linux)
    usage: Option<HugePageUsage>,
    graph_data: GraphData,
}

impl Default for HugePagesMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl HugePagesMeter {
    pub fn new() -> Self {
        Self {
            mode: MeterMode::Bar,
            usage: Some(HugePageUsage::default()),
            graph_data: GraphData::new(),
        }
    }

    /// The last reading (none used where there is none)
    fn usage(&self) -> HugePageUsage {
        self.usage.unwrap_or_default()
    }

    /// Memory used in the page sizes shown
    fn used_total(&self) -> u64 {
        self.usage().shown().iter().map(|size| size.used).sum()
    }

    /// The text bars show: used/total
    fn short_text(&self) -> String {
        format!(
            "{}/{}",
            human_unit(self.used_total() as f64),
            human_unit(self.usage().total as f64)
        )
    }

    /// The labels and values text mode and LEDs show after the total: each
    /// page size's use, or " used:0K" with none configured
    fn parts(&self) -> Vec<(String, String)> {
        let usage = self.usage();
        let shown = usage.shown();
        if shown.is_empty() {
            return vec![(" used:".into(), human_unit(0.0))];
        }
        shown
            .iter()
            .map(|size| (size_label(size.page_size), human_unit(size.used as f64)))
            .collect()
    }
}

impl Meter for HugePagesMeter {
    fn name(&self) -> &'static str {
        "HugePages"
    }

    fn caption(&self) -> &str {
        "HP"
    }

    fn update(&mut self, _machine: &Machine) {
        // The pages are counted by the meter background scanner
    }

    fn expensive_data_id(&self) -> Option<MeterDataId> {
        Some(MeterDataId::HugePages)
    }

    fn merge_expensive_data(&mut self, data: &MeterExpensiveData) {
        if let MeterExpensiveData::HugePages(usage) = data {
            self.usage = *usage;
        }
    }

    fn draw(&mut self, crt: &mut Crt, _machine: &Machine, settings: &Settings, area: MeterArea) {
        let Some(usage) = self.usage else {
            draw_no_data(crt, area, self.mode, self.caption());
            return;
        };
        let total = usage.total as f64;
        match self.mode {
            MeterMode::Bar => {
                let segments: Vec<BarSegment> = usage
                    .shown()
                    .iter()
                    .zip(COLORS)
                    .map(|(size, color)| BarSegment {
                        value: size.used as f64,
                        attr: crt.color(color),
                    })
                    .collect();
                let text = self.short_text();
                // Bar captions are 3 characters wide (C htop)
                draw_bar_with_text(crt, area, "HP ", &segments, total, &text);
            }
            MeterMode::Text => {
                // "HP:TOTAL 2M:USED 1G:USED", each page size in its colour
                let label = crt.color(ColorElement::MeterText);
                let value = crt.color(ColorElement::MeterValue);
                let total_text = human_unit(total);
                let parts = self.parts();
                let colors = COLORS.map(|color| crt.color(color));
                let mut segments = vec![
                    TextSegment {
                        text: "HP:",
                        attr: label,
                    },
                    TextSegment {
                        text: &total_text,
                        attr: value,
                    },
                ];
                for ((part_label, part_value), attr) in parts.iter().zip(colors) {
                    segments.push(TextSegment {
                        text: part_label,
                        attr: label,
                    });
                    segments.push(TextSegment {
                        text: part_value,
                        attr,
                    });
                }
                draw_text_segments(crt, area.x, area.y, &segments);
            }
            MeterMode::Graph | MeterMode::StackedGraph => {
                let used = if total > 0.0 {
                    self.used_total() as f64 / total
                } else {
                    0.0
                };
                self.graph_data.record(used, settings.delay * 100);
                draw_graph(crt, area, &self.graph_data, "HP");
            }
            MeterMode::Led => {
                let mut text = format!(":{}", human_unit(total));
                for (part_label, part_value) in self.parts() {
                    text.push_str(&part_label);
                    text.push_str(&part_value);
                }
                draw_led(crt, area, "HP", &text);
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

    const G: u64 = 1 << 20;

    /// A hugepages directory with the given (page size KiB, total, free)
    fn sysfs(pages: &[(u64, &str, &str)]) -> crate::meters::TestDir {
        let dir = crate::meters::TestDir::new();
        for &(size, total, free) in pages {
            let sub = dir.path().join(format!("hugepages-{size}kB"));
            std::fs::create_dir(&sub).unwrap();
            std::fs::write(sub.join("nr_hugepages"), total).unwrap();
            std::fs::write(sub.join("free_hugepages"), free).unwrap();
        }
        std::fs::create_dir(dir.path().join("not-hugepages")).unwrap();
        dir
    }

    fn size(page_size: u64, used: u64) -> PageSizeUse {
        PageSizeUse { page_size, used }
    }

    #[test]
    fn reads_each_configured_page_size() {
        // 2M: 512 pages, 100 free; 1G: 2 pages, 1 free; 32M: none configured
        let dir = sysfs(&[
            (G, "2\n", "1\n"),
            (2048, "512\n", "100\n"),
            (32768, "0\n", "0\n"),
        ]);
        let usage = HugePageUsage::read_from(dir.path());
        assert_eq!(usage.total, 512 * 2048 + 2 * G);
        assert_eq!(usage.shown(), [size(2048, 412 * 2048), size(G, G)]);
    }

    #[test]
    fn no_hugepages_directory_means_none() {
        let usage = HugePageUsage::read_from(Path::new("/nonexistent/hugepages"));
        assert_eq!(usage, HugePageUsage::default());
    }

    #[test]
    fn at_most_the_four_smallest_page_sizes_are_kept() {
        let dir = sysfs(&[
            (4096, "1", "0"),
            (64, "1", "0"),
            (2048, "1", "0"),
            (1024, "1", "0"),
            (512, "1", "0"),
        ]);
        let usage = HugePageUsage::read_from(dir.path());
        let kept: Vec<u64> = usage.shown().iter().map(|s| s.page_size).collect();
        assert_eq!(kept, [64, 512, 1024, 2048]);
        // The total still counts every size
        assert_eq!(usage.total, 64 + 512 + 1024 + 2048 + 4096);
    }

    #[test]
    fn labels_match_c_htop() {
        assert_eq!(size_label(64), " 64K:");
        assert_eq!(size_label(2048), " 2M:");
        assert_eq!(size_label(G), " 1G:");
    }

    #[test]
    fn texts_show_used_and_total() {
        let mut meter = HugePagesMeter::new();
        assert_eq!(meter.short_text(), "0K/0K");
        assert_eq!(meter.parts(), vec![(" used:".into(), "0K".into())]);
        let mut usage = HugePageUsage {
            total: 2 * G,
            count: 2,
            ..HugePageUsage::default()
        };
        usage.sizes[0] = size(2048, 1024 * 512);
        usage.sizes[1] = size(G, G);
        meter.merge_expensive_data(&MeterExpensiveData::HugePages(Some(usage)));
        assert_eq!(meter.short_text(), "1.50G/2.00G");
        assert_eq!(
            meter.parts(),
            vec![
                (" 2M:".into(), "512M".into()),
                (" 1G:".into(), "1.00G".into())
            ]
        );
        meter.merge_expensive_data(&MeterExpensiveData::HugePages(None));
        assert_eq!(meter.usage, None);
        assert_eq!(meter.short_text(), "0K/0K");
    }

    #[test]
    fn names_and_modes() {
        let meter = HugePagesMeter::new();
        assert_eq!(meter.name(), "HugePages");
        assert_eq!(meter.caption(), "HP");
        assert_eq!(meter.mode(), MeterMode::Bar);
        assert_eq!(meter.expensive_data_id(), Some(MeterDataId::HugePages));
    }
}
