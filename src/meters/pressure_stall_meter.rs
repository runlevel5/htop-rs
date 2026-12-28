//! Pressure Stall Information meters
//!
//! Show the share of time tasks were stalled on a resource, averaged over
//! 10, 60 and 300 seconds, from /proc/pressure (Linux 4.20+, CONFIG_PSI), as
//! C htop's PressureStallMeter.

use super::meter_bg_scanner::{MeterDataId, MeterExpensiveData};
use super::{BarSegment, GraphData, Meter, MeterArea, MeterMode, TextSegment};
use super::{draw_bar_with_text, draw_graph, draw_led, draw_text_segments};
use crate::core::{Machine, Settings};
use crate::ui::{ColorElement, Crt};

/// A resource with a /proc/pressure file
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PsiResource {
    Cpu,
    Io,
    Irq,
    Memory,
}

impl PsiResource {
    fn file(self) -> &'static str {
        match self {
            Self::Cpu => "cpu",
            Self::Io => "io",
            Self::Irq => "irq",
            Self::Memory => "memory",
        }
    }
}

/// The averages of one line of a pressure file, in percent
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PsiAverages {
    ten: f64,
    sixty: f64,
    three_hundred: f64,
}

/// Both lines of a pressure file, each None when absent (the irq file has
/// no "some" line) or when the file cannot be read
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PsiLines {
    some: Option<PsiAverages>,
    full: Option<PsiAverages>,
}

impl PsiLines {
    /// Read /proc/pressure/<resource>; run by the meter background scanner.
    /// Other systems have no such file (a meter can still come from an
    /// htoprc copied from Linux), so nothing is read there.
    pub fn read(resource: PsiResource) -> Self {
        let text = if cfg!(target_os = "linux") {
            std::fs::read_to_string(format!("/proc/pressure/{}", resource.file()))
        } else {
            Err(std::io::ErrorKind::Unsupported.into())
        };
        let text = text.as_deref().unwrap_or("");
        Self {
            some: parse_pressure(text, false),
            full: parse_pressure(text, true),
        }
    }
}

/// Parse the "some" or "full" line of a pressure file, e.g.
/// `some avg10=0.12 avg60=0.05 avg300=0.01 total=12345`
fn parse_pressure(text: &str, full: bool) -> Option<PsiAverages> {
    let kind = if full { "full " } else { "some " };
    let line = text.lines().find_map(|line| line.strip_prefix(kind))?;
    let field = |name: &str| {
        line.split_whitespace()
            .find_map(|f| f.strip_prefix(name))
            .and_then(|v| v.parse().ok())
    };
    Some(PsiAverages {
        ten: field("avg10=")?,
        sixty: field("avg60=")?,
        three_hundred: field("avg300=")?,
    })
}

/// One of the PSI meters C htop offers
#[derive(Debug)]
struct PsiMeterInfo {
    name: &'static str,
    /// Padded to one width, as C htop
    caption: &'static str,
    resource: PsiResource,
    /// The "full" line (every task stalled) rather than "some" (at least one)
    full: bool,
}

const PSI_METERS: [PsiMeterInfo; 6] = [
    PsiMeterInfo {
        name: "PressureStallCPUSome",
        caption: "PSI some CPU:    ",
        resource: PsiResource::Cpu,
        full: false,
    },
    PsiMeterInfo {
        name: "PressureStallIOSome",
        caption: "PSI some IO:     ",
        resource: PsiResource::Io,
        full: false,
    },
    PsiMeterInfo {
        name: "PressureStallIOFull",
        caption: "PSI full IO:     ",
        resource: PsiResource::Io,
        full: true,
    },
    PsiMeterInfo {
        name: "PressureStallIRQFull",
        caption: "PSI full IRQ:    ",
        resource: PsiResource::Irq,
        full: true,
    },
    PsiMeterInfo {
        name: "PressureStallMemorySome",
        caption: "PSI some memory: ",
        resource: PsiResource::Memory,
        full: false,
    },
    PsiMeterInfo {
        name: "PressureStallMemoryFull",
        caption: "PSI full memory: ",
        resource: PsiResource::Memory,
        full: true,
    },
];

/// One PSI meter
#[derive(Debug)]
pub struct PressureStallMeter {
    info: &'static PsiMeterInfo,
    mode: MeterMode,
    /// None until the background scanner first reports; then None inside
    /// when the file is missing or unreadable (shown as "no data", where C
    /// htop prints "nan%")
    averages: Option<Option<PsiAverages>>,
    graph_data: GraphData,
}

impl PressureStallMeter {
    /// The meter with this name, if it is one of the PSI meters
    pub fn named(name: &str) -> Option<Self> {
        let info = PSI_METERS.iter().find(|info| info.name == name)?;
        Some(Self {
            info,
            mode: MeterMode::Text,
            averages: None,
            graph_data: GraphData::new(),
        })
    }

    /// The short text bars and LEDs show (C htop's txtBuffer)
    fn short_text(&self) -> String {
        match self.averages {
            Some(Some(a)) => format!(
                "{} {} {:5.2}% {:5.2}% {:5.2}%",
                if self.info.full { "full" } else { "some" },
                self.info.resource.file(),
                a.ten,
                a.sixty,
                a.three_hundred
            ),
            Some(None) => "no data".into(),
            None => "init".into(),
        }
    }

    /// Text mode: the three averages in their own colours
    fn draw_text(&self, crt: &mut Crt, area: MeterArea) {
        let segment = |text, attr| TextSegment { text, attr };
        let label = crt.color(ColorElement::MeterText);
        let mut texts = Vec::new();
        let mut segments = vec![segment(self.caption(), label)];
        match self.averages {
            Some(Some(a)) => {
                let colors = [
                    ColorElement::PressureStallTen,
                    ColorElement::PressureStallSixty,
                    ColorElement::PressureStallThreeHundred,
                ];
                for (value, color) in [a.ten, a.sixty, a.three_hundred].into_iter().zip(colors) {
                    texts.push((format!("{value:5.2}% "), crt.color(color)));
                }
                segments.extend(texts.iter().map(|(text, attr)| segment(text, *attr)));
            }
            Some(None) => {
                segments.push(segment("no data", crt.color(ColorElement::MeterValueError)));
            }
            None => segments.push(segment(
                "initializing...",
                crt.color(ColorElement::MeterValue),
            )),
        }
        draw_text_segments(crt, area.x, area.y, &segments);
    }
}

impl Meter for PressureStallMeter {
    fn name(&self) -> &'static str {
        self.info.name
    }

    fn caption(&self) -> &str {
        self.info.caption
    }

    fn update(&mut self, _machine: &Machine) {
        // The file is read by the meter background scanner
    }

    fn expensive_data_id(&self) -> Option<MeterDataId> {
        Some(MeterDataId::Pressure(self.info.resource))
    }

    fn merge_expensive_data(&mut self, data: &MeterExpensiveData) {
        if let MeterExpensiveData::Pressure(lines) = data {
            self.averages = Some(if self.info.full {
                lines.full
            } else {
                lines.some
            });
        }
    }

    fn draw(&mut self, crt: &mut Crt, _machine: &Machine, settings: &Settings, area: MeterArea) {
        // Only the 10 second average is drawn as a bar or graph: summing
        // the three would mean nothing (C htop)
        let ten = self.averages.flatten().map_or(0.0, |a| a.ten);
        match self.mode {
            MeterMode::Bar => {
                let segment = BarSegment {
                    value: ten,
                    attr: crt.color(ColorElement::PressureStallTen),
                };
                // Bar captions are 3 characters, as C htop
                let text = self.short_text();
                draw_bar_with_text(crt, area, "PSI", &[segment], 100.0, &text);
            }
            MeterMode::Text => self.draw_text(crt, area),
            MeterMode::Graph | MeterMode::StackedGraph => {
                if self.averages.flatten().is_some() {
                    self.graph_data.record(ten / 100.0, settings.delay * 100);
                }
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

    const CPU: &str = "some avg10=1.25 avg60=0.50 avg300=0.10 total=425462370\n\
                       full avg10=0.00 avg60=0.00 avg300=0.00 total=0\n";
    const IRQ: &str = "full avg10=2.00 avg60=1.00 avg300=0.50 total=176496304\n";

    #[test]
    fn parses_the_some_and_full_lines() {
        let some = parse_pressure(CPU, false).unwrap();
        assert_eq!((some.ten, some.sixty, some.three_hundred), (1.25, 0.5, 0.1));
        assert_eq!(parse_pressure(CPU, true).unwrap().ten, 0.0);
        // The IRQ file has only a "full" line
        assert_eq!(parse_pressure(IRQ, true).unwrap().sixty, 1.0);
        assert_eq!(parse_pressure(IRQ, false), None);
        assert_eq!(parse_pressure("garbage", false), None);
    }

    #[test]
    fn names_and_captions_match_c_htop() {
        let meter = PressureStallMeter::named("PressureStallMemoryFull").unwrap();
        assert_eq!(meter.name(), "PressureStallMemoryFull");
        assert_eq!(meter.caption(), "PSI full memory: ");
        assert_eq!(meter.mode(), MeterMode::Text);
        // Every caption is the same width; C htop has no CPU full meter
        assert!(PSI_METERS.iter().all(|info| info.caption.len() == 17));
        assert!(PressureStallMeter::named("PressureStallCPUFull").is_none());
    }

    #[test]
    fn short_text_shows_all_three_averages() {
        let mut meter = PressureStallMeter::named("PressureStallCPUSome").unwrap();
        assert_eq!(meter.short_text(), "init");
        let lines = PsiLines {
            some: parse_pressure(CPU, false),
            full: parse_pressure(CPU, true),
        };
        meter.merge_expensive_data(&MeterExpensiveData::Pressure(lines));
        assert_eq!(meter.short_text(), "some cpu  1.25%  0.50%  0.10%");
        // A file that could not be read
        let missing = PsiLines {
            some: None,
            full: None,
        };
        meter.merge_expensive_data(&MeterExpensiveData::Pressure(missing));
        assert_eq!(meter.short_text(), "no data");
    }
}
