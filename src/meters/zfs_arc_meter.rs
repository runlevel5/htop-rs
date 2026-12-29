//! ZFS ARC Meters
//!
//! Displays ZFS ARC statistics (available where ZFS is supported).

use super::{Meter, MeterArea, MeterMode};
use crate::core::{Machine, Settings};
use crate::ui::{ColorElement, Crt};

/// ZFS ARC Meter - displays ZFS Adaptive Replacement Cache statistics
#[derive(Debug)]
pub struct ZfsArcMeter {
    mode: MeterMode,
}

impl Default for ZfsArcMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl ZfsArcMeter {
    pub fn new() -> Self {
        Self {
            mode: MeterMode::Text, // as C htop
        }
    }
}

impl Meter for ZfsArcMeter {
    fn name(&self) -> &'static str {
        "ZFSARC"
    }

    fn caption(&self) -> &str {
        "ARC: "
    }

    fn update(&mut self, _machine: &Machine) {
        // Not yet implemented
    }

    fn draw(&mut self, crt: &mut Crt, _machine: &Machine, _settings: &Settings, area: MeterArea) {
        let MeterArea { x, y, .. } = area;
        let caption_attr = crt.color(ColorElement::MeterText);
        let text_attr = crt.color(ColorElement::MeterValueError);
        let reset_attr = crt.color(ColorElement::ResetColor);
        let caption = self.caption();

        crt.with_window(|win| {
            let _ = win.mv(y, x);
            let _ = win.attrset(caption_attr);
            let _ = win.addstr(caption);
            let _ = win.attrset(text_attr);
            let _ = win.addstr("Not implemented");
            let _ = win.attrset(reset_attr);
        });
    }

    fn mode(&self) -> MeterMode {
        self.mode
    }

    fn set_mode(&mut self, mode: MeterMode) {
        self.mode = mode;
    }
}

/// ZFS Compressed ARC Meter - displays ZFS Compressed ARC statistics
#[derive(Debug)]
pub struct ZfsCompressedArcMeter {
    mode: MeterMode,
}

impl Default for ZfsCompressedArcMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl ZfsCompressedArcMeter {
    pub fn new() -> Self {
        Self {
            mode: MeterMode::Text, // as C htop
        }
    }
}

impl Meter for ZfsCompressedArcMeter {
    fn name(&self) -> &'static str {
        "ZFSCARC"
    }

    fn caption(&self) -> &str {
        "ARC: "
    }

    fn update(&mut self, _machine: &Machine) {
        // Not yet implemented
    }

    fn draw(&mut self, crt: &mut Crt, _machine: &Machine, _settings: &Settings, area: MeterArea) {
        let MeterArea { x, y, .. } = area;
        let caption_attr = crt.color(ColorElement::MeterText);
        let text_attr = crt.color(ColorElement::MeterValueError);
        let reset_attr = crt.color(ColorElement::ResetColor);
        let caption = self.caption();

        crt.with_window(|win| {
            let _ = win.mv(y, x);
            let _ = win.attrset(caption_attr);
            let _ = win.addstr(caption);
            let _ = win.attrset(text_attr);
            let _ = win.addstr("Not implemented");
            let _ = win.attrset(reset_attr);
        });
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

    // ZfsArcMeter tests
    #[test]
    fn test_zfs_arc_meter_new() {
        let meter = ZfsArcMeter::new();
        assert_eq!(meter.mode, MeterMode::Text);
    }

    #[test]
    fn test_zfs_arc_meter_default() {
        let meter = ZfsArcMeter::default();
        assert_eq!(meter.mode, MeterMode::Text);
    }

    #[test]
    fn test_zfs_arc_meter_name() {
        let meter = ZfsArcMeter::new();
        assert_eq!(meter.name(), "ZFSARC");
    }

    #[test]
    fn test_zfs_arc_meter_caption() {
        let meter = ZfsArcMeter::new();
        assert_eq!(meter.caption(), "ARC: ");
    }

    #[test]
    fn test_zfs_arc_meter_mode() {
        let mut meter = ZfsArcMeter::new();
        assert_eq!(meter.mode(), MeterMode::Text);

        meter.set_mode(MeterMode::Bar);
        assert_eq!(meter.mode(), MeterMode::Bar);
    }

    #[test]
    fn test_zfs_arc_meter_update_does_nothing() {
        let mut meter = ZfsArcMeter::new();
        let machine = Machine::default();
        // Update is not yet implemented but should not panic
        meter.update(&machine);
    }

    // ZfsCompressedArcMeter tests
    #[test]
    fn test_zfs_compressed_arc_meter_new() {
        let meter = ZfsCompressedArcMeter::new();
        assert_eq!(meter.mode, MeterMode::Text);
    }

    #[test]
    fn test_zfs_compressed_arc_meter_default() {
        let meter = ZfsCompressedArcMeter::default();
        assert_eq!(meter.mode, MeterMode::Text);
    }

    #[test]
    fn test_zfs_compressed_arc_meter_name() {
        let meter = ZfsCompressedArcMeter::new();
        assert_eq!(meter.name(), "ZFSCARC");
    }

    #[test]
    fn test_zfs_compressed_arc_meter_caption() {
        let meter = ZfsCompressedArcMeter::new();
        assert_eq!(meter.caption(), "ARC: ");
    }

    #[test]
    fn test_zfs_compressed_arc_meter_mode() {
        let mut meter = ZfsCompressedArcMeter::new();
        assert_eq!(meter.mode(), MeterMode::Text);

        meter.set_mode(MeterMode::Bar);
        assert_eq!(meter.mode(), MeterMode::Bar);
    }

    #[test]
    fn test_zfs_compressed_arc_meter_update_does_nothing() {
        let mut meter = ZfsCompressedArcMeter::new();
        let machine = Machine::default();
        // Update is not yet implemented but should not panic
        meter.update(&machine);
    }
}
