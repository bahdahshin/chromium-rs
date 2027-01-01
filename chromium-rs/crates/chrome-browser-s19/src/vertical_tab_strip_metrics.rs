// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ui/tabs/vertical_tab_strip_metrics.h` and `.cc`.

use crate::uma;

/// `tabs::VerticalTabStripEntryPoint`. The values are persisted.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum VerticalTabStripEntryPoint {
    AppMenu = 0,
    Settings = 1,
    SystemContextMenu = 2,
    TabContextMenu = 3,
    MacViewMenu = 4,
    WhatsNew = 5,
    Iph = 6,
    UndoInfoBar = 7,
}

impl VerticalTabStripEntryPoint {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::UndoInfoBar;
}

/// `tabs::RecordVerticalTabStripModeChanged`.
pub fn record_vertical_tab_strip_mode_changed(
    is_vertical: bool,
    entry_point: VerticalTabStripEntryPoint,
) {
    let histogram = if is_vertical {
        "TabStrip.Vertical.EnteredMode"
    } else {
        "TabStrip.Horizontal.EnteredMode"
    };
    uma::record(histogram, i64::from(entry_point as i32));

    let source = match entry_point {
        VerticalTabStripEntryPoint::AppMenu => "AppMenu",
        VerticalTabStripEntryPoint::Settings => "Settings",
        VerticalTabStripEntryPoint::SystemContextMenu => "SystemContextMenu",
        VerticalTabStripEntryPoint::TabContextMenu => "TabContextMenu",
        VerticalTabStripEntryPoint::MacViewMenu => "MacMenu",
        VerticalTabStripEntryPoint::WhatsNew => "WhatsNew",
        VerticalTabStripEntryPoint::Iph => "Iph",
        VerticalTabStripEntryPoint::UndoInfoBar => {
            // Only the switch back to the horizontal tab strip is recorded.
            uma::record_action("SwitchToHorizontalTabStrip_FromUndoInfoBar");
            return;
        }
    };
    let direction = if is_vertical {
        "Vertical"
    } else {
        "Horizontal"
    };
    uma::record_action(&format!("SwitchTo{direction}TabStrip_From{source}"));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_histogram_and_action() {
        record_vertical_tab_strip_mode_changed(true, VerticalTabStripEntryPoint::Settings);
        assert_eq!(
            uma::histograms().count("TabStrip.Vertical.EnteredMode", 1),
            1
        );
        assert!(uma::user_actions().contains(&"SwitchToVerticalTabStrip_FromSettings".to_owned()));
    }

    #[test]
    fn undo_infobar_only_records_the_horizontal_action() {
        record_vertical_tab_strip_mode_changed(false, VerticalTabStripEntryPoint::UndoInfoBar);
        assert_eq!(
            uma::histograms().count("TabStrip.Horizontal.EnteredMode", 7),
            1
        );
        assert!(
            uma::user_actions().contains(&"SwitchToHorizontalTabStrip_FromUndoInfoBar".to_owned())
        );
    }
}
