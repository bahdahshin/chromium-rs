// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/enterprise/idle/metrics.{h,cc}`: the `enterprise_idle::metrics`
//! namespace. The `base::UmaHistogram*` calls record into a [`Histograms`].

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;

/// `kUMAIdleTimeoutActionSuccessTime`: a format with one `%s`.
pub const UMA_IDLE_TIMEOUT_ACTION_SUCCESS_TIME: &str =
    "Enterprise.IdleTimeoutPolicies.ActionTime.%s";
/// `kUMAIdleTimeoutActionSuccessStatus`: a format with one `%s`.
pub const UMA_IDLE_TIMEOUT_ACTION_SUCCESS_STATUS: &str =
    "Enterprise.IdleTimeoutPolicies.ActionSuccess.%s";
/// `kUMAIdleTimeoutActionCase`.
pub const UMA_IDLE_TIMEOUT_ACTION_CASE: &str = "Enterprise.IdleTimeoutPolicies.IdleTimeoutCase";
/// `kUMAIdleTimeoutDialogEvent`.
pub const UMA_IDLE_TIMEOUT_DIALOG_EVENT: &str =
    "Enterprise.IdleTimeoutPolicies.IdleTimeoutDialogEvent";
/// `kUMAIdleTimeoutLaunchScreenEvent`.
pub const UMA_IDLE_TIMEOUT_LAUNCH_SCREEN_EVENT: &str =
    "Enterprise.IdleTimeoutPolicies.IdleTimeoutLaunchScreenEvent";
/// `kUMAClearBrowsingDataSuffix`.
pub const UMA_CLEAR_BROWSING_DATA_SUFFIX: &str = "ClearBrowsingData";
/// `kUMASignOutSuffix`.
pub const UMA_SIGN_OUT_SUFFIX: &str = "SignOut";
/// `kUMACloseBrowsersSuffix`.
pub const UMA_CLOSE_BROWSERS_SUFFIX: &str = "CloseBrowsers";
/// `kUMACloseTabsSuffix`.
pub const UMA_CLOSE_TABS_SUFFIX: &str = "CloseTabs";
/// `kUMAReloadPagesSuffix`.
pub const UMA_RELOAD_PAGES_SUFFIX: &str = "ReloadPages";
/// `kUMAShowProfilePickerSuffix`.
pub const UMA_SHOW_PROFILE_PICKER_SUFFIX: &str = "ShowProfilePicker";
/// `kUMAAllActionsSuffix`.
pub const UMA_ALL_ACTIONS_SUFFIX: &str = "AllActions";

/// `enterprise_idle::metrics::IdleTimeoutActionType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum IdleTimeoutActionType {
    ClearBrowsingData = 0,
    SignOut = 1,
    CloseBrowsers = 2,
    CloseTabs = 3,
    ReloadPages = 4,
    ShowProfilePicker = 5,
    AllActions = 6,
}

/// `kMaxValue` of `IdleTimeoutActionType`.
pub const IDLE_TIMEOUT_ACTION_TYPE_MAX_VALUE: IdleTimeoutActionType =
    IdleTimeoutActionType::AllActions;

/// `enterprise_idle::metrics::IdleTimeoutCase`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum IdleTimeoutCase {
    Foreground = 0,
    Background = 1,
}

/// `kMaxValue` of `IdleTimeoutCase`.
pub const IDLE_TIMEOUT_CASE_MAX_VALUE: IdleTimeoutCase = IdleTimeoutCase::Background;

/// `enterprise_idle::metrics::IdleTimeoutDialogEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum IdleTimeoutDialogEvent {
    DialogShown = 0,
    DialogDismissedByUser = 1,
    DialogExpired = 2,
}

/// `kMaxValue` of `IdleTimeoutDialogEvent`.
pub const IDLE_TIMEOUT_DIALOG_EVENT_MAX_VALUE: IdleTimeoutDialogEvent =
    IdleTimeoutDialogEvent::DialogExpired;

/// `enterprise_idle::metrics::IdleTimeoutLaunchScreenEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum IdleTimeoutLaunchScreenEvent {
    LaunchScreenShown = 0,
    LaunchScreenDismissedAfterActionCompletion = 1,
    LaunchScreenExpired = 2,
}

/// `kMaxValue` of `IdleTimeoutLaunchScreenEvent`.
pub const IDLE_TIMEOUT_LAUNCH_SCREEN_EVENT_MAX_VALUE: IdleTimeoutLaunchScreenEvent =
    IdleTimeoutLaunchScreenEvent::LaunchScreenExpired;

/// `GetActionNameFromActionType`.
pub fn get_action_name_from_action_type(action: IdleTimeoutActionType) -> &'static str {
    match action {
        IdleTimeoutActionType::ClearBrowsingData => UMA_CLEAR_BROWSING_DATA_SUFFIX,
        IdleTimeoutActionType::SignOut => UMA_SIGN_OUT_SUFFIX,
        IdleTimeoutActionType::CloseBrowsers => UMA_CLOSE_BROWSERS_SUFFIX,
        IdleTimeoutActionType::CloseTabs => UMA_CLOSE_TABS_SUFFIX,
        IdleTimeoutActionType::ReloadPages => UMA_RELOAD_PAGES_SUFFIX,
        IdleTimeoutActionType::ShowProfilePicker => UMA_SHOW_PROFILE_PICKER_SUFFIX,
        IdleTimeoutActionType::AllActions => UMA_ALL_ACTIONS_SUFFIX,
    }
}

/// `RecordIdleTimeoutActionTimeTaken`: a medium-time histogram, in milliseconds.
pub fn record_idle_timeout_action_time_taken(
    histograms: &Histograms,
    action: IdleTimeoutActionType,
    time_duration: TimeDelta,
) {
    let name = UMA_IDLE_TIMEOUT_ACTION_SUCCESS_TIME
        .replace("%s", get_action_name_from_action_type(action));
    histograms.record(&name, time_duration.in_millis());
}

/// `RecordIdleTimeoutCase`.
pub fn record_idle_timeout_case(histograms: &Histograms, timeout_case: IdleTimeoutCase) {
    histograms.record(UMA_IDLE_TIMEOUT_ACTION_CASE, timeout_case as i64);
}

/// `RecordActionsSuccess`: a boolean histogram.
pub fn record_actions_success(
    histograms: &Histograms,
    action: IdleTimeoutActionType,
    success: bool,
) {
    let name = UMA_IDLE_TIMEOUT_ACTION_SUCCESS_STATUS
        .replace("%s", get_action_name_from_action_type(action));
    histograms.record(&name, i64::from(success));
}

/// `RecordIdleTimeoutDialogEvent`.
pub fn record_idle_timeout_dialog_event(histograms: &Histograms, event: IdleTimeoutDialogEvent) {
    histograms.record(UMA_IDLE_TIMEOUT_DIALOG_EVENT, event as i64);
}

/// `RecordIdleTimeoutLaunchScreenEvent`.
pub fn record_idle_timeout_launch_screen_event(
    histograms: &Histograms,
    event: IdleTimeoutLaunchScreenEvent,
) {
    histograms.record(UMA_IDLE_TIMEOUT_LAUNCH_SCREEN_EVENT, event as i64);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_timeout_case() {
        assert_eq!(0, IdleTimeoutCase::Foreground as i32);
        assert_eq!(1, IdleTimeoutCase::Background as i32);
        assert_eq!(IdleTimeoutCase::Background, IDLE_TIMEOUT_CASE_MAX_VALUE);
    }

    #[test]
    fn idle_timeout_dialog_event() {
        assert_eq!(0, IdleTimeoutDialogEvent::DialogShown as i32);
        assert_eq!(1, IdleTimeoutDialogEvent::DialogDismissedByUser as i32);
        assert_eq!(2, IdleTimeoutDialogEvent::DialogExpired as i32);
        assert_eq!(
            IdleTimeoutDialogEvent::DialogExpired,
            IDLE_TIMEOUT_DIALOG_EVENT_MAX_VALUE
        );
    }

    #[test]
    fn idle_timeout_launch_screen_event() {
        assert_eq!(0, IdleTimeoutLaunchScreenEvent::LaunchScreenShown as i32);
        assert_eq!(
            1,
            IdleTimeoutLaunchScreenEvent::LaunchScreenDismissedAfterActionCompletion as i32
        );
        assert_eq!(2, IdleTimeoutLaunchScreenEvent::LaunchScreenExpired as i32);
        assert_eq!(
            IdleTimeoutLaunchScreenEvent::LaunchScreenExpired,
            IDLE_TIMEOUT_LAUNCH_SCREEN_EVENT_MAX_VALUE
        );
    }

    #[test]
    fn action_names() {
        assert_eq!(
            "ClearBrowsingData",
            get_action_name_from_action_type(IdleTimeoutActionType::ClearBrowsingData)
        );
        assert_eq!(
            "SignOut",
            get_action_name_from_action_type(IdleTimeoutActionType::SignOut)
        );
        assert_eq!(
            "CloseBrowsers",
            get_action_name_from_action_type(IdleTimeoutActionType::CloseBrowsers)
        );
        assert_eq!(
            "CloseTabs",
            get_action_name_from_action_type(IdleTimeoutActionType::CloseTabs)
        );
        assert_eq!(
            "ReloadPages",
            get_action_name_from_action_type(IdleTimeoutActionType::ReloadPages)
        );
        assert_eq!(
            "ShowProfilePicker",
            get_action_name_from_action_type(IdleTimeoutActionType::ShowProfilePicker)
        );
        assert_eq!(
            "AllActions",
            get_action_name_from_action_type(IdleTimeoutActionType::AllActions)
        );
    }

    #[test]
    fn samples() {
        let histograms = Histograms::default();
        record_idle_timeout_action_time_taken(
            &histograms,
            IdleTimeoutActionType::SignOut,
            TimeDelta::from_secs(2),
        );
        assert_eq!(
            vec![2000],
            histograms.samples("Enterprise.IdleTimeoutPolicies.ActionTime.SignOut")
        );
        record_actions_success(&histograms, IdleTimeoutActionType::CloseTabs, true);
        assert_eq!(
            vec![1],
            histograms.samples("Enterprise.IdleTimeoutPolicies.ActionSuccess.CloseTabs")
        );
        record_idle_timeout_case(&histograms, IdleTimeoutCase::Background);
        record_idle_timeout_dialog_event(&histograms, IdleTimeoutDialogEvent::DialogExpired);
        record_idle_timeout_launch_screen_event(
            &histograms,
            IdleTimeoutLaunchScreenEvent::LaunchScreenShown,
        );
        assert_eq!(
            vec![1],
            histograms.samples("Enterprise.IdleTimeoutPolicies.IdleTimeoutCase")
        );
        assert_eq!(
            vec![2],
            histograms.samples("Enterprise.IdleTimeoutPolicies.IdleTimeoutDialogEvent")
        );
        assert_eq!(
            vec![0],
            histograms.samples("Enterprise.IdleTimeoutPolicies.IdleTimeoutLaunchScreenEvent")
        );
    }
}
