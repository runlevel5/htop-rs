//! Header - Meter display area at the top of the screen

#![allow(dead_code)]

use super::Crt;
use super::crt::{A_NORMAL, ColorElement};
use crate::core::{HeaderLayout, Machine, Settings};
use crate::meters::MeterArea;
use crate::meters::meter_bg_scanner::{
    MeterBackgroundScanner, MeterDataId, MeterDataMap, MeterDataUpdates, collect_meter_data_now,
};
use crate::meters::{Meter, MeterType};

/// Header containing meters
pub struct Header {
    /// Columns of meters
    columns: Vec<Vec<Box<dyn Meter>>>,

    /// Header layout
    pub layout: HeaderLayout,

    /// Calculated height
    pub height: i32,

    /// Vertical padding (top margin) - derived from header_margin setting
    /// When header_margin is true, this is 2 (1 line top + 1 line bottom padding)
    /// When header_margin is false, this is 0
    pub pad: i32,

    /// Whether header margin is enabled
    header_margin: bool,

    /// Background scanner for expensive meter data
    bg_scanner: MeterBackgroundScanner,

    /// The latest background data for each kind, kept so that meters
    /// rebuilt by Setup show it at once
    bg_data: MeterDataMap,
    /// The kinds of background data the meters want, as of the last update
    wanted: Vec<MeterDataId>,
    /// Kinds the last update found wanted that were not before
    newly_wanted: Vec<MeterDataId>,
}

impl Header {
    /// How often to look for results from the background collectors still
    /// running (the main loop polls rather than waiting a whole refresh
    /// delay), if any is
    pub fn background_poll(&self) -> Option<std::time::Duration> {
        self.bg_scanner.poll_interval()
    }

    /// Collect the data the meters want, on a refresh: the cheap kinds now,
    /// the slow ones (a subprocess) in the background, unless running
    /// already
    pub fn start_background(&mut self) {
        let ids = self.wanted.clone();
        self.collect(&ids);
    }

    /// Collect only the kinds a meter just started wanting (one added in
    /// Setup): the cheap ones now, so the meter has them on its first frame,
    /// the slow ones in the background; the rest wait for the next refresh
    pub fn start_new_background(&mut self) {
        let ids = std::mem::take(&mut self.newly_wanted);
        self.collect(&ids);
    }

    fn collect(&mut self, ids: &[MeterDataId]) {
        let (cheap, slow): (Vec<_>, Vec<_>) = ids.iter().partition(|id| id.is_cheap());
        if !cheap.is_empty() && self.keep_background_results(collect_meter_data_now(&cheap)) {
            self.merge_background_results();
        }
        if !slow.is_empty() {
            self.bg_scanner.start_scan(slow);
        }
    }

    /// Keep the background results that arrived. Returns whether any
    /// changed what is kept.
    fn store_background_results(&mut self) -> bool {
        match self.bg_scanner.try_take_results() {
            Some(updates) => self.keep_background_results(updates),
            None => false,
        }
    }

    /// Keep collected data. Returns whether any changed what is kept.
    fn keep_background_results(&mut self, updates: MeterDataUpdates) -> bool {
        let mut changed = false;
        for (id, data) in updates {
            // A meter removed while its collector ran wants nothing now
            if !self.wanted.contains(&id) {
                continue;
            }
            // Data a collector no longer returns (a battery that went away)
            // is dropped here; its meter keeps showing the last of it
            match data {
                Some(data) if self.bg_data.get(&id) == Some(&data) => {}
                Some(data) => {
                    self.bg_data.insert(id, data);
                    changed = true;
                }
                None => changed |= self.bg_data.remove(&id).is_some(),
            }
        }
        changed
    }

    /// Give the meters the background results that arrived since the last
    /// update, for the main loop between updates. Returns whether any data
    /// changed, so the header needs drawing.
    pub fn take_background_results(&mut self) -> bool {
        let changed = self.store_background_results();
        if changed {
            self.merge_background_results();
        }
        changed
    }

    /// Give each meter the latest background data of its kind
    fn merge_background_results(&mut self) {
        for column in &mut self.columns {
            for meter in column {
                if let Some(id) = meter.expensive_data_id()
                    && let Some(data) = self.bg_data.get(&id)
                {
                    meter.merge_expensive_data(data);
                }
            }
        }
    }

    /// Create a new header
    pub fn new(_machine: &Machine, layout: HeaderLayout, header_margin: bool) -> Self {
        let num_cols = layout.num_columns();
        let mut columns = Vec::with_capacity(num_cols);
        for _ in 0..num_cols {
            columns.push(Vec::new());
        }
        let pad = if header_margin { 2 } else { 0 };
        Self {
            columns,
            layout,
            height: 0,
            pad,
            header_margin,
            bg_scanner: MeterBackgroundScanner::new(),
            bg_data: MeterDataMap::new(),
            wanted: Vec::new(),
            newly_wanted: Vec::new(),
        }
    }

    /// Set the layout
    pub fn set_layout(&mut self, layout: HeaderLayout) {
        // Resize columns if needed
        let num_cols = layout.num_columns();
        while self.columns.len() < num_cols {
            self.columns.push(Vec::new());
        }
        while self.columns.len() > num_cols {
            self.columns.pop();
        }
        self.layout = layout;
    }

    /// Add a meter to a column
    pub fn add_meter(&mut self, column: usize, meter: Box<dyn Meter>) {
        if column < self.columns.len() {
            self.columns[column].push(meter);
        }
    }

    /// Clear all meters
    pub fn clear(&mut self) {
        for column in &mut self.columns {
            column.clear();
        }
    }

    /// Populate meters from settings
    pub fn populate_from_settings(&mut self, settings: &Settings) {
        self.clear();
        self.set_layout(settings.header_layout);

        // Update header margin
        self.header_margin = settings.header_margin;
        self.pad = if settings.header_margin { 2 } else { 0 };

        for (col_idx, column_config) in settings.header_columns.iter().enumerate() {
            for meter_config in column_config {
                if let Some(mut meter) =
                    MeterType::create_from_name(&meter_config.name, meter_config.param)
                {
                    // Apply the mode from config
                    meter.set_mode(meter_config.mode.into());
                    if col_idx < self.columns.len() {
                        self.columns[col_idx].push(meter);
                    }
                }
            }
        }

        self.calculate_height();
    }

    /// Calculate the header height (matches C htop Header_calculateHeight)
    pub fn calculate_height(&mut self) -> i32 {
        // Restore pad from header_margin setting before calculation
        let pad = if self.header_margin { 2 } else { 0 };
        self.pad = pad;

        let mut max_height = pad;

        for column in &self.columns {
            // Each column starts at pad (accounts for top margin)
            let mut col_height = pad;
            for meter in column {
                col_height += meter.height();
            }
            max_height = max_height.max(col_height);
        }

        // If no meters, no height needed (and no padding)
        if max_height == pad {
            max_height = 0;
            self.pad = 0;
        }

        self.height = max_height;
        self.height
    }

    /// Update meter data using background scanner pattern
    ///
    /// 1. Note the expensive data the meters want; collecting it is
    ///    start_background's job, on a refresh (start_new_background's for
    ///    a meter just added)
    /// 2. Merge any completed background results into meters
    /// 3. Update meters with fast data from Machine
    pub fn update(&mut self, machine: &Machine) {
        // 1. Note the kinds of expensive data the meters want (collected by
        // start_background, on a refresh). Data no meter wants is forgotten,
        // so a meter added again later does not start from an old reading.
        let mut requested: Vec<MeterDataId> = Vec::new();
        for column in &self.columns {
            for meter in column {
                if let Some(id) = meter.expensive_data_id()
                    && !requested.contains(&id)
                {
                    requested.push(id);
                }
            }
        }
        self.bg_data.retain(|id, _| requested.contains(id));
        self.newly_wanted = requested
            .iter()
            .copied()
            .filter(|id| !self.wanted.contains(id))
            .collect();
        self.wanted = requested;

        // 2. Keep the background results that arrived since the last update
        // (for the kinds wanted now), and give each meter the latest data of
        // its kind (a meter Setup rebuilt gets what its predecessor had)
        self.store_background_results();
        self.merge_background_results();

        // 3. Update all meters from the already-scanned Machine data. This is a
        // few microseconds of in-memory work, so it runs inline: handing it to
        // the rayon pool made it queue behind the background process scan
        // that the table scan has just started there.
        for column in &mut self.columns {
            for meter in column {
                meter.update(machine);
            }
        }

        // Recalculate height since CPU meter height depends on CPU count
        self.calculate_height();
    }

    /// Draw the header (matches C htop Header_draw)
    pub fn draw(&mut self, crt: &mut Crt, machine: &Machine, settings: &Settings) {
        let screen_width = crt.width();
        let height = self.height;
        let pad = self.pad;

        // Clear header area with spaces (like C htop)
        let reset_attr = crt.color(ColorElement::ResetColor);
        crt.attrset(reset_attr);
        for y in 0..height {
            crt.hline(y, 0, ' ' as u32, screen_width);
        }
        crt.attrset(A_NORMAL);

        let num_cols = self.columns.len();
        if num_cols == 0 {
            return;
        }

        // Calculate usable width: screen width minus padding on both sides and column separators
        let usable_width = screen_width - 2 * pad - (num_cols as i32 - 1);
        let widths = self.layout.column_widths();

        let mut x = pad; // Start after left padding
        let mut rounding_loss: f32 = 0.0;

        for (col_idx, column) in self.columns.iter_mut().enumerate() {
            // Calculate column width as proportion of usable width
            let width_percent = widths.get(col_idx).copied().unwrap_or(0.5);
            let mut col_width = (usable_width as f32 * width_percent as f32).floor();

            // Accumulate rounding loss and add back when >= 1
            rounding_loss += (usable_width as f32 * width_percent as f32) - col_width;
            if rounding_loss >= 1.0 {
                col_width += 1.0;
                rounding_loss -= 1.0;
            }

            let col_width = col_width as i32;

            // Draw meters in this column, starting at y = pad / 2 (top padding)
            let mut y = pad / 2;
            for meter in column.iter_mut() {
                let area = MeterArea {
                    x,
                    y,
                    width: col_width,
                    height: meter.height(),
                };
                meter.draw(crt, machine, settings, area);
                y += area.height;
            }

            x += col_width;
            x += 1; // Column separator
        }
    }

    /// Get the header height
    pub fn get_height(&self) -> i32 {
        self.height
    }

    /// Update header margin setting
    pub fn set_header_margin(&mut self, header_margin: bool) {
        self.header_margin = header_margin;
        self.pad = if header_margin { 2 } else { 0 };
    }

    /// Reinitialize meters (after settings change)
    pub fn reinit(&mut self) {
        for column in &mut self.columns {
            for meter in column {
                meter.init();
            }
        }
        self.calculate_height();
    }

    /// Get the supported modes for a meter at a specific position
    pub fn get_meter_supported_modes(&self, column: usize, index: usize) -> Option<u32> {
        self.columns
            .get(column)
            .and_then(|col| col.get(index))
            .map(|meter| meter.supported_modes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::meters::meter_bg_scanner::MeterExpensiveData;
    use crate::meters::{SelinuxState, SystemdManager, SystemdState};

    fn header() -> Header {
        Header::new(&Machine::default(), HeaderLayout::OneColumn100, false)
    }

    #[test]
    fn only_changed_background_data_needs_a_redraw() {
        let mut h = header();
        let id = MeterDataId::SELinux;
        h.wanted = vec![id];
        let enforcing = Some(MeterExpensiveData::SELinux(SelinuxState::Enforcing));
        h.bg_scanner.push_result(id, enforcing.clone());
        assert!(h.take_background_results());
        // The same again changes nothing
        h.bg_scanner.push_result(id, enforcing);
        assert!(!h.take_background_results());
        // Nothing any more drops it
        h.bg_scanner.push_result(id, None);
        assert!(h.take_background_results());
        assert!(!h.bg_data.contains_key(&id));
    }

    #[test]
    fn data_for_a_removed_meter_is_not_kept() {
        let mut h = header();
        let id = MeterDataId::Systemd(SystemdManager::User);
        // No meter wants it (removed while its collector ran)
        h.bg_scanner.push_result(
            id,
            Some(MeterExpensiveData::Systemd(SystemdState::default())),
        );
        assert!(!h.take_background_results());
        assert!(h.bg_data.is_empty());
    }
}
