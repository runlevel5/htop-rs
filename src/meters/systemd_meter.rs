//! Systemd Meters
//!
//! Show the state of the systemd system or user manager, with its failed
//! units and queued jobs, as C htop's SystemdMeter. The values come from
//! `systemctl show`, C htop's fallback when libsystemd is not available.

use std::process::Command;

use super::meter_bg_scanner::{MeterDataId, MeterExpensiveData, run_command};
use super::{Meter, MeterArea, MeterMode, TextSegment, draw_text_segments_clipped};
use crate::core::{Machine, Settings};
use crate::ui::{ColorElement, Crt};

/// Which systemd manager a meter shows
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SystemdManager {
    System,
    User,
}

/// What the manager reports; None where a value could not be read
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemdState {
    /// "running", "degraded", "starting"...
    pub system_state: Option<String>,
    pub failed_units: Option<u32>,
    /// Units loaded
    pub names: Option<u32>,
    /// Jobs queued
    pub jobs: Option<u32>,
    /// Jobs run since boot
    pub installed_jobs: Option<u32>,
}

impl SystemdState {
    /// Ask systemctl; run by the meter background scanner, on a thread of
    /// its own. Nothing is run in --readonly mode (as C htop's exec path)
    /// or where there is no systemd; a run that fails or times out gives
    /// the unknown state.
    pub fn read(manager: SystemdManager) -> Self {
        if !Self::can_run() {
            return Self::default();
        }
        run_systemctl(manager)
            .map(|output| Self::parse(&output))
            .unwrap_or_default()
    }

    /// Whether systemctl may be run: on Linux booted with systemd (as
    /// sd_booted checks), and not with --readonly (as C htop's exec path)
    pub fn can_run() -> bool {
        static BOOTED_WITH_SYSTEMD: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        cfg!(target_os = "linux")
            && !crate::core::readonly_mode()
            && *BOOTED_WITH_SYSTEMD
                .get_or_init(|| std::path::Path::new("/run/systemd/system").is_dir())
    }

    /// Parse `systemctl show --property=...` output, one KEY=value per line
    fn parse(output: &str) -> Self {
        let mut state = Self::default();
        for line in output.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let number = || value.parse::<u32>().ok();
            match key {
                "SystemState" => state.system_state = Some(value.to_string()),
                "NFailedUnits" => state.failed_units = number(),
                "NNames" => state.names = number(),
                "NJobs" => state.jobs = number(),
                "NInstalledJobs" => state.installed_jobs = number(),
                _ => {}
            }
        }
        state
    }
}

/// Run `systemctl show` for the manager's properties
fn run_systemctl(manager: SystemdManager) -> Option<String> {
    let mut command = Command::new("systemctl");
    command
        .arg("show")
        .arg(match manager {
            SystemdManager::System => "--system",
            SystemdManager::User => "--user",
        })
        .args([
            "--property=SystemState",
            "--property=NFailedUnits",
            "--property=NNames",
            "--property=NJobs",
            "--property=NInstalledJobs",
        ]);
    run_command(&mut command)
}

/// Systemd Meter - the system or user manager's state and unit overview
#[derive(Debug)]
pub struct SystemdMeter {
    manager: SystemdManager,
    mode: MeterMode,
    /// None until the background scanner first reports
    state: Option<SystemdState>,
}

impl Default for SystemdMeter {
    fn default() -> Self {
        Self::new()
    }
}

impl SystemdMeter {
    /// The system manager's meter ("Systemd")
    pub fn new() -> Self {
        Self::for_manager(SystemdManager::System)
    }

    /// The user manager's meter ("SystemdUser")
    pub fn user() -> Self {
        Self::for_manager(SystemdManager::User)
    }

    fn for_manager(manager: SystemdManager) -> Self {
        Self {
            manager,
            mode: MeterMode::Text,
            state: None,
        }
    }
}

/// A count as C htop shows it: "?" when unknown
fn count_text(value: Option<u32>) -> String {
    value.map_or_else(|| "?".into(), |v| v.to_string())
}

/// The colour of a count that should be zero (failed units, queued jobs):
/// plain when zero, a notice otherwise (C htop's zeroDigitColor)
fn zero_count_color(value: Option<u32>) -> ColorElement {
    match value {
        Some(0) => ColorElement::MeterValue,
        Some(_) => ColorElement::MeterValueNotice,
        None => ColorElement::MeterValueError,
    }
}

/// The colour of a count that should not be zero (units, jobs run): a
/// notice when zero (C htop's valueDigitColor)
fn value_count_color(value: Option<u32>) -> ColorElement {
    match value {
        Some(0) => ColorElement::MeterValueNotice,
        Some(_) => ColorElement::MeterValue,
        None => ColorElement::MeterValueError,
    }
}

/// The state, and its colour: running is good, degraded bad, anything else
/// (starting, stopping, maintenance...) a warning
fn state_text(state: Option<&str>) -> (&str, ColorElement) {
    match state {
        Some(s @ "running") => (s, ColorElement::MeterValueOk),
        Some(s @ "degraded") => (s, ColorElement::MeterValueError),
        Some(s) => (s, ColorElement::MeterValueWarn),
        None => ("N/A", ColorElement::MeterValueError),
    }
}

impl Meter for SystemdMeter {
    fn name(&self) -> &'static str {
        match self.manager {
            SystemdManager::System => "Systemd",
            SystemdManager::User => "SystemdUser",
        }
    }

    fn caption(&self) -> &str {
        match self.manager {
            SystemdManager::System => "Systemd: ",
            SystemdManager::User => "Systemd User: ",
        }
    }

    fn supported_modes(&self) -> u32 {
        1 << MeterMode::Text as u32
    }

    fn default_mode(&self) -> MeterMode {
        MeterMode::Text
    }

    fn update(&mut self, _machine: &Machine) {
        // systemctl is run by the meter background scanner
    }

    fn expensive_data_id(&self) -> Option<MeterDataId> {
        Some(MeterDataId::Systemd(self.manager))
    }

    fn merge_expensive_data(&mut self, data: &MeterExpensiveData) {
        if let MeterExpensiveData::Systemd(state) = data
            && self.state.as_ref() != Some(state)
        {
            self.state = Some(state.clone());
        }
    }

    fn draw(&mut self, crt: &mut Crt, _machine: &Machine, _settings: &Settings, area: MeterArea) {
        let label = crt.color(ColorElement::MeterText);
        let Some(s) = &self.state else {
            // Before systemctl first answers
            let segments = [
                TextSegment {
                    text: self.caption(),
                    attr: label,
                },
                TextSegment {
                    text: "initializing...",
                    attr: crt.color(ColorElement::MeterValue),
                },
            ];
            draw_text_segments_clipped(crt, area, &segments);
            return;
        };
        // "Systemd: running (0/250 failed) (0/1234 jobs)", as C htop
        let (state, state_color) = state_text(s.system_state.as_deref());
        type Colour = fn(Option<u32>) -> ColorElement;
        let counts: [(&str, Option<u32>, Colour); 4] = [
            (" (", s.failed_units, zero_count_color),
            ("/", s.names, value_count_color),
            (" failed) (", s.jobs, zero_count_color),
            ("/", s.installed_jobs, value_count_color),
        ];
        let texts = counts.map(|(_, value, _)| count_text(value));
        let mut segments = vec![
            TextSegment {
                text: self.caption(),
                attr: label,
            },
            TextSegment {
                text: state,
                attr: crt.color(state_color),
            },
        ];
        for ((text, value, color), count) in counts.into_iter().zip(&texts) {
            segments.push(TextSegment { text, attr: label });
            segments.push(TextSegment {
                text: count,
                attr: crt.color(color(value)),
            });
        }
        segments.push(TextSegment {
            text: " jobs)",
            attr: label,
        });
        draw_text_segments_clipped(crt, area, &segments);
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
    fn parses_systemctl_show() {
        let state = SystemdState::parse(
            "SystemState=degraded\nNNames=312\nNFailedUnits=2\nNJobs=0\nNInstalledJobs=1047\n",
        );
        assert_eq!(state.system_state.as_deref(), Some("degraded"));
        assert_eq!(
            (
                state.failed_units,
                state.names,
                state.jobs,
                state.installed_jobs
            ),
            (Some(2), Some(312), Some(0), Some(1047))
        );
    }

    #[test]
    fn unreadable_values_stay_unknown() {
        let state = SystemdState::parse("NNames=lots\nNJobs=\ngarbage\n");
        assert_eq!(state, SystemdState::default());
    }

    #[test]
    fn colours_follow_c_htop() {
        assert_eq!(state_text(Some("running")).1, ColorElement::MeterValueOk);
        assert_eq!(
            state_text(Some("degraded")).1,
            ColorElement::MeterValueError
        );
        assert_eq!(state_text(Some("starting")).1, ColorElement::MeterValueWarn);
        assert_eq!(state_text(None), ("N/A", ColorElement::MeterValueError));
        assert_eq!(zero_count_color(Some(0)), ColorElement::MeterValue);
        assert_eq!(zero_count_color(Some(3)), ColorElement::MeterValueNotice);
        assert_eq!(value_count_color(Some(0)), ColorElement::MeterValueNotice);
        assert_eq!(value_count_color(None), ColorElement::MeterValueError);
        assert_eq!(count_text(None), "?");
    }

    #[test]
    fn names_and_captions_match_c_htop() {
        let system = SystemdMeter::new();
        assert_eq!((system.name(), system.caption()), ("Systemd", "Systemd: "));
        let user = SystemdMeter::user();
        assert_eq!(
            (user.name(), user.caption()),
            ("SystemdUser", "Systemd User: ")
        );
        assert_eq!(user.default_mode(), MeterMode::Text);
        assert!(!user.supports_mode(MeterMode::Bar));
        assert_eq!(
            user.expensive_data_id(),
            Some(MeterDataId::Systemd(SystemdManager::User))
        );
    }
}
