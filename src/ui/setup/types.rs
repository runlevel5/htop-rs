//! Setup screen types and enums
//!
//! Contains the core data types used by the setup screen:
//! - SetupCategory: The categories in the left panel
//! - OptionItem: Items in the Display Options list
//! - SettingField: Identifiers for settings fields

use crate::core::{ColorScheme, Settings};
use crate::ui::crt::{ColorElement, Crt};
use crate::ui::rich_string::RichString;

/// Setup screen categories
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupCategory {
    DisplayOptions,
    HeaderLayout,
    Meters,
    Screens,
    Colors,
}

impl SetupCategory {
    pub fn all() -> &'static [Self] {
        &[
            Self::DisplayOptions,
            Self::HeaderLayout,
            Self::Meters,
            Self::Screens,
            Self::Colors,
        ]
    }

    pub fn name(&self) -> &'static str {
        match self {
            Self::DisplayOptions => "Display options",
            Self::HeaderLayout => "Header layout",
            Self::Meters => "Meters",
            Self::Screens => "Screens",
            Self::Colors => "Colors",
        }
    }
}

/// Option item types for the display options panel
#[derive(Debug, Clone)]
pub enum OptionItem {
    /// Section header (non-interactive)
    Text(String),
    /// "For current screen tab: <name>", naming the active screen as it is
    /// now (Screens can rename, move or remove it)
    CurrentScreenTab,
    /// Boolean checkbox
    Check {
        text: String,
        /// Field identifier for the setting
        field: SettingField,
    },
    /// Numeric value with inc/dec
    Number {
        text: String,
        field: SettingField,
        min: i32,
        max: i32,
        scale: i32, // negative for decimal places
    },
}

impl OptionItem {
    pub fn text(s: &str) -> Self {
        Self::Text(s.to_string())
    }

    pub fn check(text: &str, field: SettingField) -> Self {
        Self::Check {
            text: text.to_string(),
            field,
        }
    }

    pub fn number(text: &str, field: SettingField, min: i32, max: i32) -> Self {
        Self::Number {
            text: text.to_string(),
            field,
            min,
            max,
            scale: 0,
        }
    }

    pub fn number_scaled(text: &str, field: SettingField, min: i32, max: i32, scale: i32) -> Self {
        Self::Number {
            text: text.to_string(),
            field,
            min,
            max,
            scale,
        }
    }

    pub fn is_interactive(&self) -> bool {
        !matches!(self, Self::Text(_) | Self::CurrentScreenTab)
    }

    pub fn display(&self, settings: &Settings, crt: &Crt) -> RichString {
        let mut str = RichString::new();
        let box_color = crt.color(ColorElement::CheckBox);
        let mark_color = crt.color(ColorElement::CheckMark);
        let text_color = crt.color(ColorElement::CheckText);
        let bold_color = crt.color(ColorElement::HelpBold);

        match self {
            Self::Text(text) => {
                str.append(text, bold_color);
            }
            Self::CurrentScreenTab => {
                let name = settings
                    .screens
                    .get(settings.active_screen)
                    .map_or("", |screen| screen.heading.as_str());
                str.append(&format!("For current screen tab: {name}"), bold_color);
            }
            Self::Check { text, field } => {
                let checked = field.get_bool(settings);
                str.append("[", box_color);
                str.append(if checked { "x" } else { " " }, mark_color);
                str.append("]    ", box_color);
                str.append(text, text_color);
            }
            Self::Number {
                text, field, scale, ..
            } => {
                let value = field.get_int(settings);
                str.append("[", box_color);

                let value_str = if *scale < 0 {
                    // Decimal format
                    let factor = 10f64.powi(-scale);
                    format!("{:.1}", value as f64 / factor)
                } else {
                    format!("{value}")
                };
                str.append(&value_str, mark_color);
                str.append("]", box_color);

                // Pad to 5 chars for alignment
                let padding = 5usize.saturating_sub(value_str.len());
                for _ in 0..padding {
                    str.append(" ", box_color);
                }
                str.append(text, text_color);
            }
        }
        str
    }
}

/// Identifiers for settings fields
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingField {
    // Tree view (per-screen)
    TreeView,
    TreeViewAlwaysByPid,
    AllBranchesCollapsed,
    // Global display options
    ScreenTabs,
    ShadowOtherUsers,
    HideKernelThreads,
    HideUserlandThreads,
    HideRunningInContainer,
    HighlightThreads,
    ShowThreadNames,
    ShowProgramPath,
    HighlightBaseName,
    HighlightDeletedExe,
    ShadowDistPathPrefix,
    ShowMergedCommand,
    FindCommInCmdline,
    StripExeFromCmdline,
    HighlightMegabytes,
    HeaderMargin,
    DetailedCpuTime,
    CountCpusFromOne,
    UpdateProcessNames,
    AccountGuestInCpuMeter,
    ShowCpuUsage,
    ShowCpuFrequency,
    ShowCachedMemory,
    EnableMouse,
    Delay,
    HighlightChanges,
    HighlightDelaySecs,
    HideFunctionBar,
    // Color scheme
    ColorScheme,
}

impl SettingField {
    pub fn get_bool(&self, settings: &Settings) -> bool {
        match self {
            // Per-screen settings (from current screen)
            Self::TreeView => settings.screens[settings.active_screen].tree_view,
            Self::TreeViewAlwaysByPid => {
                settings.screens[settings.active_screen].tree_view_always_by_pid
            }
            Self::AllBranchesCollapsed => {
                settings.screens[settings.active_screen].all_branches_collapsed
            }
            // Global settings
            Self::ScreenTabs => settings.screen_tabs,
            Self::ShadowOtherUsers => settings.shadow_other_users,
            Self::HideKernelThreads => settings.hide_kernel_threads,
            Self::HideUserlandThreads => settings.hide_userland_threads,
            Self::HideRunningInContainer => settings.hide_running_in_container,
            Self::HighlightThreads => settings.highlight_threads,
            Self::ShowThreadNames => settings.show_thread_names,
            Self::ShowProgramPath => settings.show_program_path,
            Self::HighlightBaseName => settings.highlight_base_name,
            Self::HighlightDeletedExe => settings.highlight_deleted_exe,
            Self::ShadowDistPathPrefix => settings.shadow_dist_path_prefix,
            Self::ShowMergedCommand => settings.show_merged_command,
            Self::FindCommInCmdline => settings.find_comm_in_cmdline,
            Self::StripExeFromCmdline => settings.strip_exe_from_cmdline,
            Self::HighlightMegabytes => settings.highlight_megabytes,
            Self::HeaderMargin => settings.header_margin,
            Self::DetailedCpuTime => settings.detailed_cpu_time,
            Self::CountCpusFromOne => settings.count_cpus_from_one,
            Self::UpdateProcessNames => settings.update_process_names,
            Self::AccountGuestInCpuMeter => settings.account_guest_in_cpu_meter,
            Self::ShowCpuUsage => settings.show_cpu_usage,
            Self::ShowCpuFrequency => settings.show_cpu_frequency,
            Self::ShowCachedMemory => settings.show_cached_memory,
            Self::EnableMouse => settings.enable_mouse,
            Self::HighlightChanges => settings.highlight_changes,
            _ => false,
        }
    }

    pub fn set_bool(&self, settings: &mut Settings, value: bool) {
        match self {
            // Per-screen settings (update current screen and sync global)
            Self::TreeView => {
                settings.screens[settings.active_screen].tree_view = value;
                settings.tree_view = value;
            }
            Self::TreeViewAlwaysByPid => {
                settings.screens[settings.active_screen].tree_view_always_by_pid = value;
                settings.tree_view_always_by_pid = value;
            }
            Self::AllBranchesCollapsed => {
                settings.screens[settings.active_screen].all_branches_collapsed = value;
                settings.all_branches_collapsed = value;
            }
            // Global settings
            Self::ScreenTabs => settings.screen_tabs = value,
            Self::ShadowOtherUsers => settings.shadow_other_users = value,
            Self::HideKernelThreads => settings.hide_kernel_threads = value,
            Self::HideUserlandThreads => settings.hide_userland_threads = value,
            Self::HideRunningInContainer => settings.hide_running_in_container = value,
            Self::HighlightThreads => settings.highlight_threads = value,
            Self::ShowThreadNames => settings.show_thread_names = value,
            Self::ShowProgramPath => settings.show_program_path = value,
            Self::HighlightBaseName => settings.highlight_base_name = value,
            Self::HighlightDeletedExe => settings.highlight_deleted_exe = value,
            Self::ShadowDistPathPrefix => settings.shadow_dist_path_prefix = value,
            Self::ShowMergedCommand => settings.show_merged_command = value,
            Self::FindCommInCmdline => settings.find_comm_in_cmdline = value,
            Self::StripExeFromCmdline => settings.strip_exe_from_cmdline = value,
            Self::HighlightMegabytes => settings.highlight_megabytes = value,
            Self::HeaderMargin => settings.header_margin = value,
            Self::DetailedCpuTime => settings.detailed_cpu_time = value,
            Self::CountCpusFromOne => settings.count_cpus_from_one = value,
            Self::UpdateProcessNames => settings.update_process_names = value,
            Self::AccountGuestInCpuMeter => settings.account_guest_in_cpu_meter = value,
            Self::ShowCpuUsage => settings.show_cpu_usage = value,
            Self::ShowCpuFrequency => settings.show_cpu_frequency = value,
            Self::ShowCachedMemory => settings.show_cached_memory = value,
            Self::EnableMouse => settings.enable_mouse = value,
            Self::HighlightChanges => settings.highlight_changes = value,
            _ => {}
        }
    }

    pub fn toggle(&self, settings: &mut Settings) {
        let current = self.get_bool(settings);
        self.set_bool(settings, !current);
    }

    pub fn get_int(&self, settings: &Settings) -> i32 {
        match self {
            Self::Delay => settings.delay as i32,
            Self::HighlightDelaySecs => settings.highlight_delay_secs,
            Self::HideFunctionBar => settings.hide_function_bar,
            Self::ColorScheme => settings.color_scheme as i32,
            _ => 0,
        }
    }

    pub fn set_int(&self, settings: &mut Settings, value: i32) {
        match self {
            Self::Delay => settings.delay = value as u32,
            Self::HighlightDelaySecs => settings.highlight_delay_secs = value,
            Self::HideFunctionBar => settings.hide_function_bar = value,
            Self::ColorScheme => settings.color_scheme = ColorScheme::from_i32(value),
            _ => {}
        }
    }
}

/// Color scheme names matching C htop
pub const COLOR_SCHEME_NAMES: &[&str] = &[
    "Default",
    "Monochromatic",
    "Black on White",
    "Light Terminal",
    "MC",
    "Black Night",
    "Broken Gray",
    "Nord",
];
