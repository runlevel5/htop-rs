//! Blank Meter (placeholder/spacer)

use super::{Meter, MeterArea, MeterMode};
use crate::core::{Machine, Settings};
use crate::ui::Crt;

/// Blank Meter - just empty space
#[derive(Debug)]
pub struct BlankMeter {
    mode: MeterMode,
}

impl Default for BlankMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl BlankMeter {
    pub fn new() -> Self {
        Self {
            mode: MeterMode::Text, // as C htop
        }
    }
}

impl Meter for BlankMeter {
    fn name(&self) -> &'static str {
        "Blank"
    }

    fn caption(&self) -> &str {
        ""
    }

    fn update(&mut self, _machine: &Machine) {
        // Nothing to update
    }

    fn draw(&mut self, _crt: &mut Crt, _machine: &Machine, _settings: &Settings, _area: MeterArea) {
        // Draw nothing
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

    #[test]
    fn test_blank_meter_new() {
        let meter = BlankMeter::new();
        assert_eq!(meter.mode, MeterMode::Text);
    }

    #[test]
    fn test_blank_meter_default() {
        let meter = BlankMeter::default();
        assert_eq!(meter.mode, MeterMode::Text);
    }

    #[test]
    fn test_blank_meter_name() {
        let meter = BlankMeter::new();
        assert_eq!(meter.name(), "Blank");
    }

    #[test]
    fn test_blank_meter_caption() {
        let meter = BlankMeter::new();
        assert_eq!(meter.caption(), "");
    }

    #[test]
    fn test_blank_meter_mode() {
        let mut meter = BlankMeter::new();
        assert_eq!(meter.mode(), MeterMode::Text);

        meter.set_mode(MeterMode::Bar);
        assert_eq!(meter.mode(), MeterMode::Bar);

        meter.set_mode(MeterMode::Graph);
        assert_eq!(meter.mode(), MeterMode::Graph);
    }

    #[test]
    fn test_blank_meter_update_does_nothing() {
        let mut meter = BlankMeter::new();
        let machine = Machine::default();
        // Update should not panic and should not change state
        meter.update(&machine);
        assert_eq!(meter.mode(), MeterMode::Text);
    }
}
