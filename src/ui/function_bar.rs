//! FunctionBar - F1-F10 key labels at the bottom of the screen
//!
//! Matches C htop FunctionBar.c implementation exactly:
//! - Keys (F1, F2, etc.) use FUNCTION_KEY color (white on black)
//! - Labels (Help, Setup, etc.) use FUNCTION_BAR color (black on cyan)
//! - Labels are fixed 6-character width with trailing spaces
//! - No padding between key-label pairs

#![allow(dead_code)]

use super::Crt;
use super::crt::{
    A_NORMAL, ColorElement, KEY_DC, KEY_DOWN, KEY_ESC, KEY_F0, KEY_LEFT, KEY_RETURN, KEY_RIGHT,
    KEY_UP,
};
use crate::core::Settings;

/// Default function key labels (6-char fixed width with trailing spaces, like C htop)
pub const DEFAULT_FUNCTIONS: [(&str, &str); 10] = [
    ("F1", "Help  "),
    ("F2", "Setup "),
    ("F3", "Search"),
    ("F4", "Filter"),
    ("F5", "Tree  "),
    ("F6", "SortBy"),
    ("F7", "Nice -"),
    ("F8", "Nice +"),
    ("F9", "Kill  "),
    ("F10", "Quit  "),
];

/// Function bar item with key, label, and enabled state
#[derive(Debug, Clone)]
pub struct FunctionBarItem {
    pub key: String,
    pub label: String,
    pub enabled: bool,
}

impl FunctionBarItem {
    /// Columns the item takes on screen, key and label together. Keys such
    /// as "↑" are one column but several bytes.
    fn width(&self) -> i32 {
        (self.key.chars().count() + self.label.chars().count()) as i32
    }

    /// The key press the item stands for, from the key's name
    fn key_code(&self) -> Option<i32> {
        let code = match self.key.as_str() {
            "Enter" => KEY_RETURN,
            "Esc" => KEY_ESC,
            "Space" => i32::from(b' '),
            "Del" => KEY_DC,
            "↑" => KEY_UP,
            "↓" => KEY_DOWN,
            "←" => KEY_LEFT,
            "→" => KEY_RIGHT,
            name => {
                // F1 to F12; higher codes are htop-rs's own events (wheel,
                // right click, Shift-Tab, ...)
                let digits = name.strip_prefix('F')?;
                if digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                let n: i32 = digits.parse().ok()?;
                if !(1..=12).contains(&n) {
                    return None;
                }
                KEY_F0 + n
            }
        };
        Some(code)
    }

    pub fn new(key: &str, label: &str) -> Self {
        Self {
            key: key.to_string(),
            label: label.to_string(),
            enabled: true,
        }
    }

    pub fn disabled(key: &str, label: &str) -> Self {
        Self {
            key: key.to_string(),
            label: label.to_string(),
            enabled: false,
        }
    }
}

/// Function bar at the bottom of the screen
#[derive(Debug, Clone)]
pub struct FunctionBar {
    pub items: Vec<FunctionBarItem>,
}

impl FunctionBar {
    /// Create a new function bar with default labels
    pub fn new() -> Self {
        Self {
            items: DEFAULT_FUNCTIONS
                .iter()
                .map(|(k, v)| FunctionBarItem::new(k, v))
                .collect(),
        }
    }

    /// Create a new function bar with custom labels
    /// labels is an array of (label, key) pairs for F1-F10
    /// Empty label means skip that function key
    pub fn new_with_labels(labels: &[(&str, &str); 10]) -> Self {
        let items: Vec<FunctionBarItem> = labels
            .iter()
            .enumerate()
            .filter_map(|(i, (label, key))| {
                if label.is_empty() && key.is_empty() {
                    None
                } else {
                    // Format label to be 6 chars wide
                    let formatted_label = format!("{label:6}");
                    let key_str = if key.is_empty() {
                        format!("F{}", i + 1)
                    } else {
                        key.to_string()
                    };
                    Some(FunctionBarItem::new(&key_str, &formatted_label))
                }
            })
            .collect();

        Self { items }
    }

    /// Create a function bar with custom labels (backward compatibility)
    pub fn with_functions(functions: Vec<(String, String)>) -> Self {
        Self {
            items: functions
                .into_iter()
                .map(|(k, v)| FunctionBarItem::new(&k, &v))
                .collect(),
        }
    }

    /// Create a simple Enter/Esc function bar (like C htop FunctionBar_newEnterEsc)
    pub fn new_enter_esc(enter_label: &str, esc_label: &str) -> Self {
        Self {
            items: vec![
                FunctionBarItem::new("Enter", enter_label),
                FunctionBarItem::new("Esc", esc_label),
            ],
        }
    }

    /// Set a function key label
    pub fn set_function(&mut self, index: usize, key: &str, label: &str) {
        if index < self.items.len() {
            self.items[index].key = key.to_string();
            self.items[index].label = label.to_string();
        }
    }

    /// Set whether a function key is enabled (grayed out if disabled)
    pub fn set_enabled(&mut self, index: usize, enabled: bool) {
        if index < self.items.len() {
            self.items[index].enabled = enabled;
        }
    }

    /// Draw the function bar (matches C htop FunctionBar_drawExtra)
    pub fn draw(&self, crt: &mut Crt, y: i32, _settings: &Settings) {
        self.draw_simple_return_x(crt, y);
    }

    /// Draw the function bar without settings (backward compatibility)
    pub fn draw_simple(&self, crt: &mut Crt, y: i32) {
        self.draw_simple_return_x(crt, y);
    }

    /// Draw the function bar and return the ending x position
    /// This allows appending additional content (like "PAUSED") after the bar
    pub fn draw_simple_return_x(&self, crt: &mut Crt, y: i32) -> i32 {
        let width = crt.width();
        let bar_color = crt.color(ColorElement::FunctionBar);
        let key_color = crt.color(ColorElement::FunctionKey);
        let disabled_color = crt.color(ColorElement::Disabled);

        // First fill entire line with spaces in FUNCTION_BAR color
        crt.attrset(bar_color);
        crt.hline(y, 0, ' ' as u32, width);

        // Draw each key-label pair consecutively (no padding between pairs)
        let mut x = 0i32;
        for item in &self.items {
            if x >= width {
                break;
            }

            // Use disabled color for disabled items
            let effective_key_color = if item.enabled {
                key_color
            } else {
                disabled_color
            };
            let effective_bar_color = if item.enabled {
                bar_color
            } else {
                disabled_color
            };

            // Draw the key (F1, F2, etc.)
            crt.mv(y, x);
            crt.attrset(effective_key_color);
            crt.addstr_raw(&item.key);

            // Draw the label (Help, Setup, etc.)
            crt.attrset(effective_bar_color);
            crt.addstr_raw(&item.label);
            x += item.width();
        }
        crt.attrset(A_NORMAL);
        x
    }

    /// Backward compatibility: get functions as Vec<(String, String)>
    pub fn functions(&self) -> Vec<(String, String)> {
        self.items
            .iter()
            .map(|item| (item.key.clone(), item.label.clone()))
            .collect()
    }

    /// The key press for a click at column `x`: the key named by the
    /// enabled item there (F1 to F12, Enter, Esc, Space, Del or an arrow),
    /// or None for a gap or a disabled item
    pub fn get_click_key(&self, x: i32) -> Option<i32> {
        let mut start = 0i32;
        for item in &self.items {
            let end = start + item.width();
            if (start..end).contains(&x) {
                return item.key_code().filter(|_| item.enabled);
            }
            start = end;
        }
        None
    }
}

impl Default for FunctionBar {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The column where the item with this key starts
    fn column_of(bar: &FunctionBar, key: &str) -> i32 {
        let mut x = 0;
        for item in &bar.items {
            if item.key == key {
                return x;
            }
            x += item.width();
        }
        panic!("no {key}");
    }

    #[test]
    fn clicks_press_the_key_each_item_names() {
        // Setup's meter bars: keys in arbitrary slots, not F1, F2, ...
        let bar = FunctionBar::new_with_labels(&[
            ("", ""),
            ("", ""),
            ("", ""),
            ("Style", "Space"),
            ("Lock", "Enter"),
            ("Up", "↑"),
            ("Down", "↓"),
            ("Left", "←"),
            ("Right", "→"),
            ("Delete", "Del"),
        ]);
        // Drawn as "SpaceStyle EnterLock  ↑Up    ↓Down  ←Left  →Right DelDelete"
        assert_eq!(bar.get_click_key(0), Some(i32::from(b' ')));
        assert_eq!(bar.get_click_key(11), Some(KEY_RETURN));
        assert_eq!(bar.get_click_key(22), Some(KEY_UP));
        assert_eq!(bar.get_click_key(43), Some(KEY_RIGHT));
        assert_eq!(bar.get_click_key(50), Some(KEY_DC));
        assert_eq!(bar.get_click_key(58), Some(KEY_DC));
        assert_eq!(bar.get_click_key(59), None);
    }

    #[test]
    fn items_after_arrows_are_found_where_they_are_drawn() {
        let bar = FunctionBar::new_with_labels(&[
            ("", ""),
            ("", ""),
            ("", ""),
            ("", ""),
            ("", ""),
            ("Up", "↑"),
            ("Down", "↓"),
            ("", ""),
            ("", ""),
            ("Done", "F10"),
        ]);
        // "↑Up    " and "↓Down  " are 7 columns each, though 9 bytes
        assert_eq!(column_of(&bar, "F10"), 14);
        assert_eq!(bar.get_click_key(14), Some(KEY_F0 + 10));
        assert_eq!(bar.get_click_key(13), Some(KEY_DOWN));
    }

    #[test]
    fn only_real_function_key_names_count() {
        for (name, code) in [("F1", Some(KEY_F0 + 1)), ("F12", Some(KEY_F0 + 12))] {
            assert_eq!(FunctionBarItem::new(name, "x").key_code(), code, "{name}");
        }
        for name in ["F0", "F01", "F13", "F34", "F-1", "F+3", "Fx", "S-F3"] {
            assert_eq!(FunctionBarItem::new(name, "x").key_code(), None, "{name}");
        }
    }

    #[test]
    fn gaps_and_disabled_items_press_nothing() {
        let mut bar = FunctionBar::new();
        assert_eq!(bar.get_click_key(0), Some(KEY_F0 + 1));
        assert_eq!(bar.get_click_key(500), None);
        bar.set_enabled(0, false);
        assert_eq!(bar.get_click_key(0), None);
    }
}
