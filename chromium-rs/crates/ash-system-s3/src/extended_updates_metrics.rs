// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/system/extended_updates/extended_updates_metrics.{h,cc}`.

use crate::uma;

pub const EXTENDED_UPDATES_DIALOG_EVENT_METRIC: &str = "Ash.ExtendedUpdates.DialogEvent";
pub const EXTENDED_UPDATES_ENTRY_POINT_EVENT_METRIC: &str = "Ash.ExtendedUpdates.EntryPointEvent";

/// The values are persisted to logs. Entries should not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtendedUpdatesDialogEvent {
    DialogShown = 0,
    OptInConfirmed = 1,
}

impl ExtendedUpdatesDialogEvent {
    pub const MAX_VALUE: Self = Self::OptInConfirmed;
}

/// The values are persisted to logs. Entries should not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtendedUpdatesEntryPointEvent {
    SettingsSetUpButtonShown = 0,
    SettingsSetUpButtonClicked = 1,
    QuickSettingsBannerShown = 2,
    QuickSettingsBannerClicked = 3,
    NoArcNotificationShown = 4,
    NoArcNotificationClicked = 5,
}

impl ExtendedUpdatesEntryPointEvent {
    pub const MAX_VALUE: Self = Self::NoArcNotificationClicked;
}

pub fn record_extended_updates_dialog_event(event: ExtendedUpdatesDialogEvent) {
    uma().record(EXTENDED_UPDATES_DIALOG_EVENT_METRIC, event as i64);
}

pub fn record_extended_updates_entry_point_event(event: ExtendedUpdatesEntryPointEvent) {
    uma().record(EXTENDED_UPDATES_ENTRY_POINT_EVENT_METRIC, event as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_events_under_their_metric_names() {
        let histograms = uma();
        record_extended_updates_dialog_event(ExtendedUpdatesDialogEvent::OptInConfirmed);
        record_extended_updates_entry_point_event(
            ExtendedUpdatesEntryPointEvent::QuickSettingsBannerClicked,
        );
        assert_eq!(
            histograms.samples(EXTENDED_UPDATES_DIALOG_EVENT_METRIC),
            vec![1]
        );
        assert_eq!(
            histograms.samples(EXTENDED_UPDATES_ENTRY_POINT_EVENT_METRIC),
            vec![3]
        );
    }
}
