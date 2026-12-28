//! SELinux Meter
//!
//! Displays whether SELinux is enabled and its enforcing mode (Linux), as C
//! htop's SELinuxMeter.

use super::meter_bg_scanner::{MeterDataId, MeterExpensiveData};
use super::{Meter, MeterArea, MeterMode, TextSegment, draw_text_segments};
use crate::core::{Machine, Settings};
use crate::ui::{ColorElement, Crt};

/// SELinux's state, as C htop's EnforcingMode
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelinuxState {
    Permissive,
    Enforcing,
    Unknown,
    Disabled,
}

impl SelinuxState {
    fn text(self) -> &'static str {
        match self {
            Self::Permissive => "enabled; mode: permissive",
            Self::Enforcing => "enabled; mode: enforcing",
            Self::Unknown => "enabled; mode: unknown",
            Self::Disabled => "disabled",
        }
    }

    /// The mode from the contents of /sys/fs/selinux/enforce, or from the
    /// error reading it
    fn from_enforce_file(read: std::io::Result<String>) -> Self {
        match read {
            Ok(text) => match text.trim().parse::<i64>() {
                Ok(0) => Self::Permissive,
                Ok(_) => Self::Enforcing,
                Err(_) => Self::Unknown,
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::Disabled,
            Err(_) => Self::Unknown,
        }
    }

    /// Check the mount and the mode; run by the meter background scanner
    pub fn current() -> Self {
        if !has_selinux_mount() {
            return Self::Disabled;
        }
        Self::from_enforce_file(std::fs::read_to_string("/sys/fs/selinux/enforce"))
    }
}

/// Whether /sys/fs/selinux is a writable selinuxfs mount, which is what
/// SELinux being enabled means here (as C htop and libselinux)
#[cfg(target_os = "linux")]
fn has_selinux_mount() -> bool {
    const SELINUX_MAGIC: u32 = 0xf97c_ff8c;
    let path = c"/sys/fs/selinux";
    // SAFETY: the path is a valid C string and the structs are written by
    // the calls before they are read
    unsafe {
        let mut fs: libc::statfs = std::mem::zeroed();
        if libc::statfs(path.as_ptr(), &mut fs) != 0 || fs.f_type as u32 != SELINUX_MAGIC {
            return false;
        }
        let mut vfs: libc::statvfs = std::mem::zeroed();
        libc::statvfs(path.as_ptr(), &mut vfs) == 0 && vfs.f_flag & libc::ST_RDONLY == 0
    }
}

#[cfg(not(target_os = "linux"))]
fn has_selinux_mount() -> bool {
    false
}

/// SELinux Meter - displays SELinux state overview
#[derive(Debug)]
pub struct SELinuxMeter {
    mode: MeterMode,
    /// None until the background scanner first reports
    state: Option<SelinuxState>,
}

impl Default for SELinuxMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl SELinuxMeter {
    pub fn new() -> Self {
        Self {
            mode: MeterMode::Text,
            state: None,
        }
    }
}

impl Meter for SELinuxMeter {
    fn name(&self) -> &'static str {
        "SELinux"
    }

    fn caption(&self) -> &str {
        "SELinux: "
    }

    fn supported_modes(&self) -> u32 {
        1 << MeterMode::Text as u32
    }

    fn default_mode(&self) -> MeterMode {
        MeterMode::Text
    }

    fn update(&mut self, _machine: &Machine) {
        // The state is read by the meter background scanner
    }

    fn expensive_data_id(&self) -> Option<MeterDataId> {
        Some(MeterDataId::SELinux)
    }

    fn merge_expensive_data(&mut self, data: &MeterExpensiveData) {
        if let MeterExpensiveData::SELinux(state) = data {
            self.state = Some(*state);
        }
    }

    fn draw(&mut self, crt: &mut Crt, _machine: &Machine, _settings: &Settings, area: MeterArea) {
        // Caption and state both in the meter text colour, as C htop
        let attr = crt.color(ColorElement::MeterText);
        let state = self.state.map_or("", SelinuxState::text);
        let segments = [
            TextSegment {
                text: self.caption(),
                attr,
            },
            TextSegment { text: state, attr },
        ];
        draw_text_segments(crt, area.x, area.y, &segments);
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
    fn test_selinux_meter_new() {
        let meter = SELinuxMeter::new();
        assert_eq!(meter.mode, MeterMode::Text);
    }

    #[test]
    fn test_selinux_meter_default() {
        let meter = SELinuxMeter::default();
        assert_eq!(meter.mode, MeterMode::Text);
    }

    #[test]
    fn the_enforce_file_gives_the_mode() {
        let mode = |text: &str| SelinuxState::from_enforce_file(Ok(text.into()));
        assert_eq!(mode("1\n"), SelinuxState::Enforcing);
        assert_eq!(mode("0"), SelinuxState::Permissive);
        assert_eq!(mode("x"), SelinuxState::Unknown);
        let missing = std::io::Error::from(std::io::ErrorKind::NotFound);
        assert_eq!(
            SelinuxState::from_enforce_file(Err(missing)),
            SelinuxState::Disabled
        );
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert_eq!(
            SelinuxState::from_enforce_file(Err(denied)),
            SelinuxState::Unknown
        );
        assert_eq!(SelinuxState::Enforcing.text(), "enabled; mode: enforcing");
    }

    #[test]
    fn test_selinux_meter_name() {
        let meter = SELinuxMeter::new();
        assert_eq!(meter.name(), "SELinux");
    }

    #[test]
    fn test_selinux_meter_caption() {
        let meter = SELinuxMeter::new();
        assert_eq!(meter.caption(), "SELinux: ");
    }

    #[test]
    fn test_selinux_meter_default_mode() {
        let meter = SELinuxMeter::new();
        assert_eq!(meter.default_mode(), MeterMode::Text);
    }

    #[test]
    fn test_selinux_meter_supported_modes() {
        let meter = SELinuxMeter::new();
        let modes = meter.supported_modes();
        // Should support only Text mode
        assert!(modes & (1 << MeterMode::Text as u32) != 0);
        // Should not support Led, Bar or Graph modes
        assert!(modes & (1 << MeterMode::Led as u32) == 0);
        assert!(modes & (1 << MeterMode::Bar as u32) == 0);
        assert!(modes & (1 << MeterMode::Graph as u32) == 0);
    }

    #[test]
    fn test_selinux_meter_mode() {
        let mut meter = SELinuxMeter::new();
        assert_eq!(meter.mode(), MeterMode::Text);

        meter.set_mode(MeterMode::Bar);
        assert_eq!(meter.mode(), MeterMode::Bar);
    }

    #[test]
    fn test_selinux_meter_update_does_not_panic() {
        let mut meter = SELinuxMeter::new();
        meter.update(&Machine::default());
    }
}
