// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/clipboard/clipboard_nudge_constants.{h,cc}`.

use chromium_base::time::TimeDelta;

/// `ash::ClipboardNudgeType`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardNudgeType {
    /// Onboarding nudge. Shows when a user copies and pastes repeatedly within
    /// a time frame.
    OnboardingNudge = 0,
    /// Shows when the keyboard shortcut for clipboard is pressed with no items
    /// in the history.
    ZeroStateNudge = 1,
    /// Shows the keyboard shortcut for clipboard history in the screenshot
    /// notification nudge.
    ScreenshotNotificationNudge = 2,
    /// Shows when a user copies data that is already in the clipboard history.
    DuplicateCopyNudge = 3,
}

/// `kMax`: the last nudge type, which must be updated when a type is added.
pub const CLIPBOARD_NUDGE_TYPE_MAX: ClipboardNudgeType = ClipboardNudgeType::DuplicateCopyNudge;

/// `kClipboardHistoryOnboardingNudgeShowCount`.
pub const CLIPBOARD_HISTORY_ONBOARDING_NUDGE_SHOW_COUNT: &str =
    "Ash.ClipboardHistory.Nudges.OnboardingNudge.ShownCount";
/// `kClipboardHistoryOnboardingNudgeOpenTime`.
pub const CLIPBOARD_HISTORY_ONBOARDING_NUDGE_OPEN_TIME: &str =
    "Ash.ClipboardHistory.Nudges.OnboardingNudge.ToFeatureOpenTimeV2";
/// `kClipboardHistoryOnboardingNudgePasteTime`.
pub const CLIPBOARD_HISTORY_ONBOARDING_NUDGE_PASTE_TIME: &str =
    "Ash.ClipboardHistory.Nudges.OnboardingNudge.ToFeaturePasteTimeV2";
/// `kClipboardHistoryZeroStateNudgeShowCount`.
pub const CLIPBOARD_HISTORY_ZERO_STATE_NUDGE_SHOW_COUNT: &str =
    "Ash.ClipboardHistory.Nudges.ZeroStateNudge.ShownCount";
/// `kClipboardHistoryZeroStateNudgeOpenTime`.
pub const CLIPBOARD_HISTORY_ZERO_STATE_NUDGE_OPEN_TIME: &str =
    "Ash.ClipboardHistory.Nudges.ZeroStateNudge.ToFeatureOpenTimeV2";
/// `kClipboardHistoryZeroStateNudgePasteTime`.
pub const CLIPBOARD_HISTORY_ZERO_STATE_NUDGE_PASTE_TIME: &str =
    "Ash.ClipboardHistory.Nudges.ZeroStateNudge.ToFeaturePasteTimeV2";
/// `kClipboardHistoryScreenshotNotificationShowCount`.
pub const CLIPBOARD_HISTORY_SCREENSHOT_NOTIFICATION_SHOW_COUNT: &str =
    "Ash.ClipboardHistory.Nudges.ScreenshotNotificationNudge.ShownCount";
/// `kClipboardHistoryScreenshotNotificationOpenTime`.
pub const CLIPBOARD_HISTORY_SCREENSHOT_NOTIFICATION_OPEN_TIME: &str =
    "Ash.ClipboardHistory.Nudges.ScreenshotNotificationNudge.ToFeatureOpenTimeV2";
/// `kClipboardHistoryScreenshotNotificationPasteTime`.
pub const CLIPBOARD_HISTORY_SCREENSHOT_NOTIFICATION_PASTE_TIME: &str =
    "Ash.ClipboardHistory.Nudges.ScreenshotNotificationNudge.ToFeaturePasteTimeV2";
/// `kClipboardHistoryDuplicateCopyNudgeShowCount`.
pub const CLIPBOARD_HISTORY_DUPLICATE_COPY_NUDGE_SHOW_COUNT: &str =
    "Ash.ClipboardHistory.Nudges.DuplicateCopyNudge.ShownCount";
/// `kClipboardHistoryDuplicateCopyNudgeOpenTime`.
pub const CLIPBOARD_HISTORY_DUPLICATE_COPY_NUDGE_OPEN_TIME: &str =
    "Ash.ClipboardHistory.Nudges.DuplicateCopyNudge.ToFeatureOpenTimeV2";
/// `kClipboardHistoryDuplicateCopyNudgePasteTime`.
pub const CLIPBOARD_HISTORY_DUPLICATE_COPY_NUDGE_PASTE_TIME: &str =
    "Ash.ClipboardHistory.Nudges.DuplicateCopyNudge.ToFeaturePasteTimeV2";

/// `kCappedNudgeMinInterval`: `base::Days(1)`.
pub const CAPPED_NUDGE_MIN_INTERVAL: TimeDelta = TimeDelta::from_days(1);
/// `kCappedNudgeShownLimit`.
pub const CAPPED_NUDGE_SHOWN_LIMIT: i32 = 3;
/// `kContextMenuBadgeShowLimit`.
pub const CONTEXT_MENU_BADGE_SHOW_LIMIT: i32 = 3;
/// `kMaxTimeBetweenPaste`: `base::Minutes(10)`.
pub const MAX_TIME_BETWEEN_PASTE: TimeDelta = TimeDelta::from_minutes(10);

/// `GetClipboardHistoryPasteTimeDeltaHistogram`: the paste-time histogram name
/// of a nudge type.
pub fn get_clipboard_history_paste_time_delta_histogram(
    nudge_type: ClipboardNudgeType,
) -> &'static str {
    match nudge_type {
        ClipboardNudgeType::OnboardingNudge => CLIPBOARD_HISTORY_ONBOARDING_NUDGE_PASTE_TIME,
        ClipboardNudgeType::ZeroStateNudge => CLIPBOARD_HISTORY_ZERO_STATE_NUDGE_PASTE_TIME,
        ClipboardNudgeType::ScreenshotNotificationNudge => {
            CLIPBOARD_HISTORY_SCREENSHOT_NOTIFICATION_PASTE_TIME
        }
        ClipboardNudgeType::DuplicateCopyNudge => CLIPBOARD_HISTORY_DUPLICATE_COPY_NUDGE_PASTE_TIME,
    }
}

/// `GetMenuOpenTimeDeltaHistogram`: the menu-open histogram name of a nudge
/// type.
pub fn get_menu_open_time_delta_histogram(nudge_type: ClipboardNudgeType) -> &'static str {
    match nudge_type {
        ClipboardNudgeType::OnboardingNudge => CLIPBOARD_HISTORY_ONBOARDING_NUDGE_OPEN_TIME,
        ClipboardNudgeType::ZeroStateNudge => CLIPBOARD_HISTORY_ZERO_STATE_NUDGE_OPEN_TIME,
        ClipboardNudgeType::ScreenshotNotificationNudge => {
            CLIPBOARD_HISTORY_SCREENSHOT_NOTIFICATION_OPEN_TIME
        }
        ClipboardNudgeType::DuplicateCopyNudge => CLIPBOARD_HISTORY_DUPLICATE_COPY_NUDGE_OPEN_TIME,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nudge_type_values() {
        assert_eq!(ClipboardNudgeType::OnboardingNudge as i32, 0);
        assert_eq!(ClipboardNudgeType::ZeroStateNudge as i32, 1);
        assert_eq!(ClipboardNudgeType::ScreenshotNotificationNudge as i32, 2);
        assert_eq!(ClipboardNudgeType::DuplicateCopyNudge as i32, 3);
        assert_eq!(
            CLIPBOARD_NUDGE_TYPE_MAX,
            ClipboardNudgeType::DuplicateCopyNudge
        );
    }

    #[test]
    fn limits() {
        assert_eq!(CAPPED_NUDGE_MIN_INTERVAL, TimeDelta::from_days(1));
        assert_eq!(CAPPED_NUDGE_SHOWN_LIMIT, 3);
        assert_eq!(CONTEXT_MENU_BADGE_SHOW_LIMIT, 3);
        assert_eq!(MAX_TIME_BETWEEN_PASTE, TimeDelta::from_minutes(10));
    }

    #[test]
    fn paste_time_histograms() {
        assert_eq!(
            get_clipboard_history_paste_time_delta_histogram(ClipboardNudgeType::OnboardingNudge),
            "Ash.ClipboardHistory.Nudges.OnboardingNudge.ToFeaturePasteTimeV2"
        );
        assert_eq!(
            get_clipboard_history_paste_time_delta_histogram(ClipboardNudgeType::ZeroStateNudge),
            "Ash.ClipboardHistory.Nudges.ZeroStateNudge.ToFeaturePasteTimeV2"
        );
        assert_eq!(
            get_clipboard_history_paste_time_delta_histogram(
                ClipboardNudgeType::ScreenshotNotificationNudge
            ),
            "Ash.ClipboardHistory.Nudges.ScreenshotNotificationNudge.ToFeaturePasteTimeV2"
        );
        assert_eq!(
            get_clipboard_history_paste_time_delta_histogram(
                ClipboardNudgeType::DuplicateCopyNudge
            ),
            "Ash.ClipboardHistory.Nudges.DuplicateCopyNudge.ToFeaturePasteTimeV2"
        );
    }

    #[test]
    fn menu_open_histograms() {
        assert_eq!(
            get_menu_open_time_delta_histogram(ClipboardNudgeType::OnboardingNudge),
            "Ash.ClipboardHistory.Nudges.OnboardingNudge.ToFeatureOpenTimeV2"
        );
        assert_eq!(
            get_menu_open_time_delta_histogram(ClipboardNudgeType::ZeroStateNudge),
            "Ash.ClipboardHistory.Nudges.ZeroStateNudge.ToFeatureOpenTimeV2"
        );
        assert_eq!(
            get_menu_open_time_delta_histogram(ClipboardNudgeType::ScreenshotNotificationNudge),
            "Ash.ClipboardHistory.Nudges.ScreenshotNotificationNudge.ToFeatureOpenTimeV2"
        );
        assert_eq!(
            get_menu_open_time_delta_histogram(ClipboardNudgeType::DuplicateCopyNudge),
            "Ash.ClipboardHistory.Nudges.DuplicateCopyNudge.ToFeatureOpenTimeV2"
        );
    }

    #[test]
    fn show_count_and_open_time_names() {
        assert_eq!(
            CLIPBOARD_HISTORY_SCREENSHOT_NOTIFICATION_SHOW_COUNT,
            "Ash.ClipboardHistory.Nudges.ScreenshotNotificationNudge.ShownCount"
        );
        assert_eq!(
            CLIPBOARD_HISTORY_DUPLICATE_COPY_NUDGE_SHOW_COUNT,
            "Ash.ClipboardHistory.Nudges.DuplicateCopyNudge.ShownCount"
        );
        assert_eq!(
            CLIPBOARD_HISTORY_ZERO_STATE_NUDGE_OPEN_TIME,
            "Ash.ClipboardHistory.Nudges.ZeroStateNudge.ToFeatureOpenTimeV2"
        );
    }
}
