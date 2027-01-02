// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/power/power_button_menu_metrics_type.{h,cc}`.

use crate::uma;

pub const POWER_BUTTON_MENU_ACTION_HISTOGRAM: &str = "Power.PowerButtonMenuAction";
pub const PRESS_IN_LAPTOP_MODE_HISTOGRAM: &str = "Power.PowerButtonPressInLaptopMode";
pub const PRESS_IN_TABLET_MODE_HISTOGRAM: &str = "Power.PowerButtonPressInTabletMode";

/// Used for histograms. See `PowerButtonMenuActionType` in `enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerButtonMenuActionType {
    SignOut = 0,
    PowerOff = 1,
    DismissByEsc = 2,
    DismissByMouse = 3,
    DismissByTouch = 4,
    LockScreen = 5,
    Feedback = 6,
    CaptureMode = 7,
}

impl PowerButtonMenuActionType {
    pub const MAX_VALUE: Self = Self::CaptureMode;
}

/// Used for histograms. See `PowerButtonPressType` in `enums.xml`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PowerButtonPressType {
    TapWithoutMenu = 0,
    TapWithMenu = 1,
    LongPressToShowMenu = 2,
    LongPressWithMenuToShutdown = 3,
    LongPressWithoutMenuToShutdown = 4,
}

impl PowerButtonPressType {
    pub const MAX_VALUE: Self = Self::LongPressWithoutMenuToShutdown;
}

pub fn record_menu_action_histogram(action_type: PowerButtonMenuActionType) {
    uma().record(POWER_BUTTON_MENU_ACTION_HISTOGRAM, action_type as i64);
}

pub fn record_press_in_laptop_mode_histogram(press_type: PowerButtonPressType) {
    uma().record(PRESS_IN_LAPTOP_MODE_HISTOGRAM, press_type as i64);
}

pub fn record_press_in_tablet_mode_histogram(press_type: PowerButtonPressType) {
    uma().record(PRESS_IN_TABLET_MODE_HISTOGRAM, press_type as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_each_histogram_under_its_name() {
        let histograms = uma();
        record_menu_action_histogram(PowerButtonMenuActionType::CaptureMode);
        record_press_in_laptop_mode_histogram(PowerButtonPressType::TapWithMenu);
        record_press_in_tablet_mode_histogram(PowerButtonPressType::LongPressToShowMenu);
        assert_eq!(
            histograms.samples(POWER_BUTTON_MENU_ACTION_HISTOGRAM),
            vec![7]
        );
        assert_eq!(histograms.samples(PRESS_IN_LAPTOP_MODE_HISTOGRAM), vec![1]);
        assert_eq!(histograms.samples(PRESS_IN_TABLET_MODE_HISTOGRAM), vec![2]);
    }
}
