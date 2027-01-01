// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/wm/window_restore/window_restore_metrics.{h,cc}`.

use crate::{record_time, uma};
use ash_constants_s2::ash_pref_names::{
    INFORMED_RESTORE_SCREENSHOT_ENCODE_AND_SAVE_DURATION,
    INFORMED_RESTORE_SCREENSHOT_TAKEN_DURATION,
};
use chromium_base::time::TimeDelta;
use components_prefs_s2::pref_service::PrefService;

pub const DIALOG_CLOSED_HISTOGRAM: &str = "Ash.Pine.DialogClosed";
pub const SCREENSHOT_ON_SHUTDOWN_STATUS: &str = "Ash.Pine.ScreenshotOnShutdownStatus";
pub const DIALOG_SCREENSHOT_VISIBILITY: &str = "Ash.Pine.DialogScreenshotVisibility";
pub const INFORMED_RESTORE_ONBOARDING_HISTOGRAM: &str = "Ash.Pine.OnboardingDialog.TurnRestoreOn";
pub const FULL_RESTORE_DIALOG_HISTOGRAM: &str = "Ash.FullRestore.ShowInformedRestoreDialog";

const HISTOGRAM_TIME_TO_ACTION: &str = "Ash.Pine.TimeToAction";
const HISTOGRAM_SUFFIX_LISTVIEW: &str = ".Listview";
const HISTOGRAM_SUFFIX_SCREENSHOT: &str = ".Screenshot";

/// The status of taking the screenshot on shutdown. The values are persisted
/// to histograms, so new values are added at the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenshotOnShutdownStatus {
    Succeeded = 0,
    FailedInOverview = 1,
    FailedInLockScreen = 2,
    FailedInHomeLauncher = 3,
    FailedInPinnedMode = 4,
    FailedWithIncognito = 5,
    FailedWithNoWindows = 6,
    FailedOnTakingScreenshotTimeout = 7,
    FailedOnDifferentOrientations = 8,
    FailedOnDlp = 9,
    FailedInGuestOrPublicUserSession = 10,
    FailedOtherUserIsActive = 11,
    FailedWithVisibleWindowFromOtherUser = 12,
    FailedSessionIsNotActive = 13,
}

impl ScreenshotOnShutdownStatus {
    pub const MAX_VALUE: Self = Self::FailedSessionIsNotActive;
}

/// The ways the informed restore dialog can be closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseDialogType {
    ListviewRestoreButton = 0,
    ListviewCancelButton = 1,
    ListviewOther = 2,
    ScreenshotRestoreButton = 3,
    ScreenshotCancelButton = 4,
    ScreenshotOther = 5,
}

impl CloseDialogType {
    pub const MAX_VALUE: Self = Self::ScreenshotOther;
}

pub fn record_dialog_closing(close_type: CloseDialogType) {
    uma().record(DIALOG_CLOSED_HISTOGRAM, close_type as i64);
}

/// Records `status` of taking the screenshot on shutdown.
pub fn record_screenshot_on_shutdown_status(status: ScreenshotOnShutdownStatus) {
    uma().record(SCREENSHOT_ON_SHUTDOWN_STATUS, status as i64);
}

/// Records the durations of taking, decoding and saving the screenshot of the
/// last shutdown. Resets the prefs that hold them, so that a later shutdown
/// that takes no screenshot does not record them again.
pub fn record_screenshot_durations(local_state: &PrefService) {
    let record_uma = |name: &str, pref_name: &str| {
        let duration = local_state.get_time_delta(pref_name);
        // No value is recorded when the pref has none.
        if duration != TimeDelta::ZERO {
            record_time(name, duration);
            // Reset the pref, in case the next shutdown does not take the screenshot.
            local_state.set_time_delta(pref_name, TimeDelta::ZERO);
        }
    };

    record_uma(
        "Ash.Pine.ScreenshotTakenDuration",
        INFORMED_RESTORE_SCREENSHOT_TAKEN_DURATION,
    );
    record_uma(
        "Ash.Pine.ScreenshotEncodeAndSaveDuration",
        INFORMED_RESTORE_SCREENSHOT_ENCODE_AND_SAVE_DURATION,
    );
}

pub fn record_dialog_screenshot_visibility(visible: bool) {
    uma().record(DIALOG_SCREENSHOT_VISIBILITY, i64::from(visible));
}

/// Records the time of fetching the screenshot from the disk and decoding it.
pub fn record_screenshot_decode_duration(duration: TimeDelta) {
    record_time("Ash.Pine.ScreenshotDecodeDuration", duration);
}

/// Records the time from when the dialog is shown to the user's action on it.
pub fn record_time_to_action(duration: TimeDelta, showing_listview: bool) {
    let suffix = if showing_listview {
        HISTOGRAM_SUFFIX_LISTVIEW
    } else {
        HISTOGRAM_SUFFIX_SCREENSHOT
    };
    let histogram_name = format!("{HISTOGRAM_TIME_TO_ACTION}{suffix}");
    record_time(&histogram_name, duration);
}

/// Records the user's action at the onboarding page. `restore` is true if the
/// user turned restore on there.
pub fn record_onboarding_action(restore: bool) {
    uma().record(INFORMED_RESTORE_ONBOARDING_HISTOGRAM, i64::from(restore));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_visibility_and_onboarding_as_booleans() {
        let histograms = uma();
        record_dialog_screenshot_visibility(true);
        record_onboarding_action(false);
        assert_eq!(histograms.samples(DIALOG_SCREENSHOT_VISIBILITY), vec![1]);
        assert_eq!(
            histograms.samples(INFORMED_RESTORE_ONBOARDING_HISTOGRAM),
            vec![0]
        );
    }

    #[test]
    fn time_to_action_uses_the_suffix_of_the_view() {
        let histograms = uma();
        record_time_to_action(TimeDelta::from_millis(1500), true);
        record_time_to_action(TimeDelta::from_millis(20), false);
        assert_eq!(
            histograms.samples("Ash.Pine.TimeToAction.Listview"),
            vec![1500]
        );
        assert_eq!(
            histograms.samples("Ash.Pine.TimeToAction.Screenshot"),
            vec![20]
        );
    }

    #[test]
    fn closing_and_status_record_their_values() {
        let histograms = uma();
        record_dialog_closing(CloseDialogType::ScreenshotCancelButton);
        record_screenshot_on_shutdown_status(ScreenshotOnShutdownStatus::FailedOnDlp);
        assert_eq!(histograms.samples(DIALOG_CLOSED_HISTOGRAM), vec![4]);
        assert_eq!(histograms.samples(SCREENSHOT_ON_SHUTDOWN_STATUS), vec![9]);
    }
}
