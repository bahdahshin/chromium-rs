// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/bluetooth/hid_preserving_controller/hid_preserving_bluetooth_metrics.{h,cc}`.

use crate::uma;

pub const POWERED_DISABLE_DIALOG_BEHAVIOR: &str =
    "Bluetooth.ChromeOS.PoweredState.Disable.HidWarningDialogBehavior";
pub const USER_ACTION: &str = "Bluetooth.ChromeOS.DisconnectHidWarningDialog.UserAction";
pub const DIALOG_SOURCE: &str = "Bluetooth.ChromeOS.DisconnectHidWarningDialog.Source";

/// The values are persisted to logs. Entries should not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UserAction {
    KeepOn = 0,
    TurnOff = 1,
}

impl UserAction {
    pub const MAX_VALUE: Self = Self::TurnOff;
}

/// The values are persisted to logs. Entries should not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogSource {
    OsSettings = 0,
    QuickSettings = 1,
}

impl DialogSource {
    pub const MAX_VALUE: Self = Self::QuickSettings;
}

/// The values are persisted to logs. Entries should not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisabledBehavior {
    WarningDialogShown = 0,
    WarningDialogNotShown = 1,
}

impl DisabledBehavior {
    pub const MAX_VALUE: Self = Self::WarningDialogNotShown;
}

/// `mojom::HidWarningDialogSource` of `ash/public/mojom/hid_preserving_bluetooth_state_controller.mojom`,
/// which has these two values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HidWarningDialogSource {
    OsSettings,
    QuickSettings,
}

/// Records whether the dialog was shown when Bluetooth was disabled.
pub fn record_hid_powered_state_disable_behavior(dialog_shown: bool) {
    let disabled_behavior = if dialog_shown {
        DisabledBehavior::WarningDialogShown
    } else {
        DisabledBehavior::WarningDialogNotShown
    };
    uma().record(POWERED_DISABLE_DIALOG_BEHAVIOR, disabled_behavior as i64);
}

/// Records whether the user turned Bluetooth off in the warning dialog.
pub fn record_hid_warning_user_action(disabled_bluetooth: bool) {
    let user_action = if disabled_bluetooth {
        UserAction::TurnOff
    } else {
        UserAction::KeepOn
    };
    uma().record(USER_ACTION, user_action as i64);
}

/// Records where the warning dialog was opened from.
pub fn record_hid_warning_dialog_source(dialog_source: HidWarningDialogSource) {
    let source = match dialog_source {
        HidWarningDialogSource::QuickSettings => DialogSource::QuickSettings,
        HidWarningDialogSource::OsSettings => DialogSource::OsSettings,
    };
    uma().record(DIALOG_SOURCE, source as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_dialog_shown_and_not_shown() {
        let histograms = uma();
        record_hid_powered_state_disable_behavior(true);
        record_hid_powered_state_disable_behavior(false);
        assert_eq!(
            histograms.samples(POWERED_DISABLE_DIALOG_BEHAVIOR),
            vec![0, 1]
        );
    }

    #[test]
    fn records_user_action_and_source() {
        let histograms = uma();
        record_hid_warning_user_action(true);
        record_hid_warning_user_action(false);
        assert_eq!(histograms.samples(USER_ACTION), vec![1, 0]);
        record_hid_warning_dialog_source(HidWarningDialogSource::QuickSettings);
        record_hid_warning_dialog_source(HidWarningDialogSource::OsSettings);
        assert_eq!(histograms.samples(DIALOG_SOURCE), vec![1, 0]);
    }
}
