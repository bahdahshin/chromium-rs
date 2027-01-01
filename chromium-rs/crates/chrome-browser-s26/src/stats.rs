// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/notifications/scheduler/internal/stats.{h,cc}`.
//!
//! The `UMA_HISTOGRAM*` macros and `base::UmaHistogramEnumeration` record into
//! a [`Histograms`] that the caller passes in. Enum samples are their numeric
//! values, as in C++.

use chrome_browser_s18::tips_types::TipsNotificationsFeatureType;
use chrome_browser_s7::notification_scheduler_types::{
    ActionButtonType, SchedulerClientType, UserActionData, UserActionType,
};
use chromium_base::metrics::Histograms;

use crate::notification_data::NotificationData;

/// `stats::ActionButtonEvent`: clicks on the inline helpful and unhelpful buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ActionButtonEvent {
    /// The notification is shown with IHNR buttons.
    Shown = 0,
    /// Clicks on the helpful button.
    HelpfulClick = 1,
    /// Clicks on the unhelpful button.
    UnhelpfulClick = 2,
}

impl ActionButtonEvent {
    /// `kMaxValue`.
    pub const MAX_VALUE: ActionButtonEvent = ActionButtonEvent::UnhelpfulClick;
}

/// `stats::NotificationLifeCycleEvent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NotificationLifeCycleEvent {
    /// The client requests to schedule the notification.
    ScheduleRequest = 0,
    /// The notification is successfully scheduled.
    Scheduled = 1,
    /// The notification is dropped due to invalid input parameters.
    InvalidInput = 2,
    /// The notification is shown to the user.
    Shown = 3,
    /// The notification is canceled by the client before it is shown.
    ClientCancel = 4,
}

impl NotificationLifeCycleEvent {
    /// `kMaxValue`.
    pub const MAX_VALUE: NotificationLifeCycleEvent = NotificationLifeCycleEvent::ClientCancel;
}

/// `stats::DatabaseType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum DatabaseType {
    ImpressionDb = 0,
    NotificationDb = 1,
    IconDb = 2,
}

/// `ToHistogramSuffix`: the suffix of the per-client histograms.
fn to_histogram_suffix(client_type: SchedulerClientType) -> &'static str {
    match client_type {
        SchedulerClientType::Test1 | SchedulerClientType::Test2 | SchedulerClientType::Test3 => {
            "__Test__"
        }
        SchedulerClientType::Unknown | SchedulerClientType::DeprecatedFeatureGuide => "Unknown",
        SchedulerClientType::WebUi => "WebUI",
        SchedulerClientType::ChromeUpdate => "ChromeUpdate",
        SchedulerClientType::Prefetch => "Prefetch",
        SchedulerClientType::ReadingList => "ReadingList",
        SchedulerClientType::Tips => "Tips",
        SchedulerClientType::ChromeFinds => "ChromeFinds",
    }
}

/// `ToHistogramTipsFeatureSuffix`: the suffix of the per-feature tips histograms.
fn to_histogram_tips_feature_suffix(feature_type: TipsNotificationsFeatureType) -> &'static str {
    match feature_type {
        TipsNotificationsFeatureType::EnhancedSafeBrowsing => ".EnhancedSafeBrowsing",
        TipsNotificationsFeatureType::QuickDelete => ".QuickDelete",
        TipsNotificationsFeatureType::GoogleLens => ".GoogleLens",
        TipsNotificationsFeatureType::BottomOmnibox => ".BottomOmnibox",
        TipsNotificationsFeatureType::PasswordAutofill => ".PasswordAutofill",
        TipsNotificationsFeatureType::Signin => ".Signin",
        TipsNotificationsFeatureType::CreateTabGroups => ".CreateTabGroups",
        TipsNotificationsFeatureType::CustomizeMvt => ".CustomizeMVT",
        TipsNotificationsFeatureType::RecentTabs => ".RecentTabs",
    }
}

/// `LogHistogramEnumWithSuffix`: records the value under `name` and under
/// `name` plus the suffix of the client type.
fn log_histogram_enum_with_suffix(
    histograms: &Histograms,
    name: &str,
    value: i32,
    client_type: SchedulerClientType,
) {
    histograms.record(name, i64::from(value));
    let name_with_suffix = format!("{}.{}", name, to_histogram_suffix(client_type));
    histograms.record(&name_with_suffix, i64::from(value));
}

/// `LogHistogramEnumWithTipsFeatureSuffix`: records the value under `name` and
/// under `name` plus the suffix of the tips feature.
fn log_histogram_enum_with_tips_feature_suffix(
    histograms: &Histograms,
    name: &str,
    value: i32,
    feature_type: TipsNotificationsFeatureType,
) {
    histograms.record(name, i64::from(value));
    let name_with_suffix = format!("{}{}", name, to_histogram_tips_feature_suffix(feature_type));
    histograms.record(&name_with_suffix, i64::from(value));
}

/// `LogUserAction`. Only the inline helpful and unhelpful button clicks are
/// looked at, and nothing is recorded for them, as in the C++.
pub fn log_user_action(action_data: &UserActionData) {
    // Logs inline helpful/unhelpful buttons clicks.
    if let Some(button_click_info) = &action_data.button_click_info {
        match button_click_info.type_ {
            ActionButtonType::Helpful => {}
            ActionButtonType::Unhelpful => {}
            ActionButtonType::UnknownAction => {}
        }
    }
}

/// `LogBackgroundTaskNotificationShown`: `UMA_HISTOGRAM_CUSTOM_COUNTS` with
/// buckets from 0 to 10.
pub fn log_background_task_notification_shown(histograms: &Histograms, shown_count: i32) {
    histograms.record(
        "Notifications.Scheduler.BackgroundTask.NotificationShown",
        i64::from(shown_count),
    );
}

/// `LogNotificationShow`: logs the `kShown` life cycle event.
pub fn log_notification_show(
    histograms: &Histograms,
    _notification_data: &NotificationData,
    client_type: SchedulerClientType,
) {
    log_notification_life_cycle_event(histograms, NotificationLifeCycleEvent::Shown, client_type);
}

/// `LogNotificationLifeCycleEvent`.
pub fn log_notification_life_cycle_event(
    histograms: &Histograms,
    event: NotificationLifeCycleEvent,
    client_type: SchedulerClientType,
) {
    log_histogram_enum_with_suffix(
        histograms,
        "Notifications.Scheduler.NotificationLifeCycleEvent",
        event as i32,
        client_type,
    );
}

/// `LogTipsNotificationFeatureTypeAction`.
pub fn log_tips_notification_feature_type_action(
    histograms: &Histograms,
    action: UserActionType,
    feature_type: TipsNotificationsFeatureType,
) {
    log_histogram_enum_with_tips_feature_suffix(
        histograms,
        "Notifications.Scheduler.Tips.FeatureTypeAction",
        action as i32,
        feature_type,
    );
}

/// `LogTipsNotificationFeatureTypeShown`.
pub fn log_tips_notification_feature_type_shown(
    histograms: &Histograms,
    feature_type: TipsNotificationsFeatureType,
) {
    histograms.record(
        "Notifications.Scheduler.Tips.FeatureTypeShown",
        i64::from(feature_type as i32),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrome_browser_s7::notification_scheduler_types::{
        ActionButtonType as Button, ButtonClickInfo as Info,
    };

    fn test_log_user_action(user_action_data: &UserActionData, _event: ActionButtonEvent) {
        log_user_action(user_action_data);
    }

    fn test_notification_show(
        notification_data: &NotificationData,
        client_type: SchedulerClientType,
        _expect_ihnr_histogram: bool,
        expect_life_cycle_histogram: bool,
    ) {
        let histograms = Histograms::default();
        log_notification_show(&histograms, notification_data, client_type);
        if expect_life_cycle_histogram {
            assert_eq!(
                histograms.count(
                    "Notifications.Scheduler.NotificationLifeCycleEvent",
                    NotificationLifeCycleEvent::Shown as i64
                ),
                1
            );
            assert_eq!(
                histograms.count(
                    "Notifications.Scheduler.NotificationLifeCycleEvent.__Test__",
                    NotificationLifeCycleEvent::Shown as i64
                ),
                1
            );
        } else {
            assert_eq!(
                histograms.total("Notifications.Scheduler.NotificationLifeCycleEvent"),
                0
            );
            assert_eq!(
                histograms.total("Notifications.Scheduler.NotificationLifeCycleEvent.__Test__"),
                0
            );
        }
    }

    #[test]
    fn log_user_action_ihnr_button() {
        let mut user_action_data = UserActionData::new(
            SchedulerClientType::Test1,
            UserActionType::ButtonClick,
            "guid",
        );
        user_action_data.button_click_info = Some(Info::default());
        if let Some(info) = user_action_data.button_click_info.as_mut() {
            info.type_ = Button::Helpful;
        }
        test_log_user_action(&user_action_data, ActionButtonEvent::HelpfulClick);
        if let Some(info) = user_action_data.button_click_info.as_mut() {
            info.type_ = Button::Unhelpful;
        }
        test_log_user_action(&user_action_data, ActionButtonEvent::UnhelpfulClick);
    }

    #[test]
    fn log_notification_show_cases() {
        let mut notification_data = NotificationData::default();
        notification_data
            .buttons
            .push(crate::notification_data::Button::default());
        // Notification without ihnr buttons.
        test_notification_show(&notification_data, SchedulerClientType::Test1, false, true);
        for action_button_type in [Button::Helpful, Button::Unhelpful] {
            notification_data.buttons[0].button_type = action_button_type;
            // Notification with ihnr buttons.
            test_notification_show(&notification_data, SchedulerClientType::Test1, true, true);
        }
    }

    #[test]
    fn log_tips_notification_feature_type_action_records_both() {
        let histograms = Histograms::default();
        log_tips_notification_feature_type_action(
            &histograms,
            UserActionType::Click,
            TipsNotificationsFeatureType::EnhancedSafeBrowsing,
        );
        assert_eq!(
            histograms.count(
                "Notifications.Scheduler.Tips.FeatureTypeAction",
                UserActionType::Click as i64
            ),
            1
        );
        assert_eq!(
            histograms.count(
                "Notifications.Scheduler.Tips.FeatureTypeAction.EnhancedSafeBrowsing",
                UserActionType::Click as i64
            ),
            1
        );
    }

    #[test]
    fn log_tips_notification_feature_type_shown_records() {
        let histograms = Histograms::default();
        log_tips_notification_feature_type_shown(
            &histograms,
            TipsNotificationsFeatureType::QuickDelete,
        );
        assert_eq!(
            histograms.count(
                "Notifications.Scheduler.Tips.FeatureTypeShown",
                TipsNotificationsFeatureType::QuickDelete as i64
            ),
            1
        );
    }
}
