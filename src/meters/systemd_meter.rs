//! Systemd Meters
//!
//! Displays Systemd state (Linux-specific).

use super::{Meter, MeterMode};
use crate::core::{Machine, Settings};
use crate::ui::{ColorElement, Crt};

/// Systemd Meter - displays Systemd system state and unit overview
#[derive(Debug, Default)]
pub struct SystemdMeter {
    mode: MeterMode,
}

impl SystemdMeter {
    pub fn new() -> Self {
        Self {
            mode: MeterMode::Text,
        }
    }
}

impl Meter for SystemdMeter {
    fn name(&self) -> &'static str {
        "Systemd"
    }

    fn caption(&self) -> &str {
        "Systemd: "
    }

    fn supported_modes(&self) -> u32 {
        1 << MeterMode::Text as u32
    }

    fn default_mode(&self) -> MeterMode {
        MeterMode::Text
    }

    fn update(&mut self, _machine: &Machine) {
        // Not yet implemented
    }

    fn draw(
        &mut self,
        crt: &mut Crt,
        _machine: &Machine,
        _settings: &Settings,
        x: i32,
        y: i32,
        _width: i32,
    ) {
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

/// SystemdUser Meter - displays Systemd user state and unit overview
#[derive(Debug, Default)]
pub struct SystemdUserMeter {
    mode: MeterMode,
}

impl SystemdUserMeter {
    pub fn new() -> Self {
        Self {
            mode: MeterMode::Text,
        }
    }
}

impl Meter for SystemdUserMeter {
    fn name(&self) -> &'static str {
        "SystemdUser"
    }

    fn caption(&self) -> &str {
        "Systemd User: "
    }

    fn supported_modes(&self) -> u32 {
        1 << MeterMode::Text as u32
    }

    fn default_mode(&self) -> MeterMode {
        MeterMode::Text
    }

    fn update(&mut self, _machine: &Machine) {
        // Not yet implemented
    }

    fn draw(
        &mut self,
        crt: &mut Crt,
        _machine: &Machine,
        _settings: &Settings,
        x: i32,
        y: i32,
        _width: i32,
    ) {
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

    // SystemdMeter tests
    #[test]
    fn test_systemd_meter_new() {
        let meter = SystemdMeter::new();
        assert_eq!(meter.mode, MeterMode::Text);
    }

    #[test]
    fn test_systemd_meter_default() {
        let meter = SystemdMeter::default();
        // MeterMode::default() is Bar
        assert_eq!(meter.mode, MeterMode::Bar);
    }

    #[test]
    fn test_systemd_meter_name() {
        let meter = SystemdMeter::new();
        assert_eq!(meter.name(), "Systemd");
    }

    #[test]
    fn test_systemd_meter_caption() {
        let meter = SystemdMeter::new();
        assert_eq!(meter.caption(), "Systemd: ");
    }

    #[test]
    fn test_systemd_meter_default_mode() {
        let meter = SystemdMeter::new();
        assert_eq!(meter.default_mode(), MeterMode::Text);
    }

    #[test]
    fn test_systemd_meter_supported_modes() {
        let meter = SystemdMeter::new();
        let modes = meter.supported_modes();
        // Should support only Text mode
        assert!(modes & (1 << MeterMode::Text as u32) != 0);
        // Should not support Led, Bar or Graph modes
        assert!(modes & (1 << MeterMode::Led as u32) == 0);
        assert!(modes & (1 << MeterMode::Bar as u32) == 0);
        assert!(modes & (1 << MeterMode::Graph as u32) == 0);
    }

    #[test]
    fn test_systemd_meter_mode() {
        let mut meter = SystemdMeter::new();
        assert_eq!(meter.mode(), MeterMode::Text);

        meter.set_mode(MeterMode::Bar);
        assert_eq!(meter.mode(), MeterMode::Bar);
    }

    #[test]
    fn test_systemd_meter_update_does_nothing() {
        let mut meter = SystemdMeter::new();
        let machine = Machine::default();
        // Update is not yet implemented but should not panic
        meter.update(&machine);
    }

    // SystemdUserMeter tests
    #[test]
    fn test_systemd_user_meter_new() {
        let meter = SystemdUserMeter::new();
        assert_eq!(meter.mode, MeterMode::Text);
    }

    #[test]
    fn test_systemd_user_meter_default() {
        let meter = SystemdUserMeter::default();
        // MeterMode::default() is Bar
        assert_eq!(meter.mode, MeterMode::Bar);
    }

    #[test]
    fn test_systemd_user_meter_name() {
        let meter = SystemdUserMeter::new();
        assert_eq!(meter.name(), "SystemdUser");
    }

    #[test]
    fn test_systemd_user_meter_caption() {
        let meter = SystemdUserMeter::new();
        assert_eq!(meter.caption(), "Systemd User: ");
    }

    #[test]
    fn test_systemd_user_meter_default_mode() {
        let meter = SystemdUserMeter::new();
        assert_eq!(meter.default_mode(), MeterMode::Text);
    }

    #[test]
    fn test_systemd_user_meter_supported_modes() {
        let meter = SystemdUserMeter::new();
        let modes = meter.supported_modes();
        // Should support only Text mode
        assert!(modes & (1 << MeterMode::Text as u32) != 0);
        // Should not support Led, Bar or Graph modes
        assert!(modes & (1 << MeterMode::Led as u32) == 0);
        assert!(modes & (1 << MeterMode::Bar as u32) == 0);
        assert!(modes & (1 << MeterMode::Graph as u32) == 0);
    }

    #[test]
    fn test_systemd_user_meter_mode() {
        let mut meter = SystemdUserMeter::new();
        assert_eq!(meter.mode(), MeterMode::Text);

        meter.set_mode(MeterMode::Bar);
        assert_eq!(meter.mode(), MeterMode::Bar);
    }

    #[test]
    fn test_systemd_user_meter_update_does_nothing() {
        let mut meter = SystemdUserMeter::new();
        let machine = Machine::default();
        // Update is not yet implemented but should not panic
        meter.update(&machine);
    }
}
