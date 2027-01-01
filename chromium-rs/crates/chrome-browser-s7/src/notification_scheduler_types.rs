// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/notifications/scheduler/public/notification_scheduler_types.{h,cc}`.
//!
//! The enum values are persisted to logs, so they keep their C++ numbers.

use std::collections::BTreeMap;

/// `notifications::SchedulerClientType`: the clients of the notification
/// scheduler. The test-only values are negative.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum SchedulerClientType {
    /// Test only.
    Test1 = -1,
    /// Test only.
    Test2 = -2,
    /// Test only.
    Test3 = -3,
    /// Default value of client type.
    #[default]
    Unknown = 0,
    /// Client used in chrome://notifications-internals for debugging.
    WebUi = 1,
    /// Chrome update notification.
    ChromeUpdate = 2,
    /// Offline prefetch notification. (Deprecated)
    Prefetch = 3,
    /// Reading list weekly notification.
    ReadingList = 4,
    /// Feature guide specific notifications. (Deprecated)
    DeprecatedFeatureGuide = 5,
    /// Clank tips notifications feature.
    Tips = 6,
    /// Clank finds notifications feature.
    ChromeFinds = 7,
}

impl SchedulerClientType {
    /// `kMinValue`.
    pub const MIN_VALUE: SchedulerClientType = SchedulerClientType::Test3;
    /// `kMaxValue`.
    pub const MAX_VALUE: SchedulerClientType = SchedulerClientType::ChromeFinds;
}

/// `notifications::UserFeedback`: the feedback of the user on a notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UserFeedback {
    /// No user feedback yet.
    NoFeedback = 0,
    /// The user taps the helpful button.
    Helpful = 1,
    /// The user taps the unhelpful button.
    NotHelpful = 2,
    /// The user clicks the notification.
    Click = 3,
    /// The user dismisses the notification.
    Dismiss = 4,
    /// The user has no interaction with the notification for a while.
    Ignore = 5,
}

impl UserFeedback {
    /// `kMaxValue`.
    pub const MAX_VALUE: UserFeedback = UserFeedback::Ignore;
}

/// `notifications::ImpressionResult`: how the user liked a notification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum ImpressionResult {
    /// Invalid user impression.
    Invalid = 0,
    /// Positive user impression.
    Positive = 1,
    /// Negative user impression.
    Negative = 2,
    /// The feedback is neutral to the user.
    Neutral = 3,
}

impl ImpressionResult {
    /// `kMaxValue`.
    pub const MAX_VALUE: ImpressionResult = ImpressionResult::Neutral;
}

/// `notifications::UserActionType`: what the user did with a notification.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum UserActionType {
    /// The user clicks on the notification body.
    #[default]
    Click = 0,
    /// The user clicks on the notification button.
    ButtonClick = 1,
    /// The user dismisses the notification.
    Dismiss = 2,
}

impl UserActionType {
    /// `kMaxValue`.
    pub const MAX_VALUE: UserActionType = UserActionType::Dismiss;
}

/// `notifications::ActionButtonType`: the category of a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
#[repr(i32)]
pub enum ActionButtonType {
    /// The action button is not categorized.
    #[default]
    UnknownAction = 0,
    /// The button shows the user likes the notification.
    Helpful = 1,
    /// The button shows the user dislikes the notification.
    Unhelpful = 2,
}

/// `notifications::ButtonClickInfo`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ButtonClickInfo {
    /// Unique id of the button.
    pub button_id: String,
    /// Associated impression type for the button.
    pub type_: ActionButtonType,
}

/// `notifications::UserActionData`. Two values are equal when client type,
/// action type and guid are equal; `custom_data` and `button_click_info` are
/// not compared, as in C++.
#[derive(Clone, Debug, Default)]
pub struct UserActionData {
    /// The type of the client that sent the notification.
    pub client_type: SchedulerClientType,
    /// The user action type.
    pub action_type: UserActionType,
    /// The guid of the notification.
    pub guid: String,
    /// The client defined custom data.
    pub custom_data: BTreeMap<String, String>,
    /// The button click info, only available when the user clicked a button.
    pub button_click_info: Option<ButtonClickInfo>,
}

impl UserActionData {
    /// `UserActionData(client_type, action_type, guid)`.
    pub fn new(client_type: SchedulerClientType, action_type: UserActionType, guid: &str) -> Self {
        UserActionData {
            client_type,
            action_type,
            guid: guid.to_owned(),
            custom_data: BTreeMap::new(),
            button_click_info: None,
        }
    }
}

impl PartialEq for UserActionData {
    fn eq(&self, other: &Self) -> bool {
        self.client_type == other.client_type
            && self.action_type == other.action_type
            && self.guid == other.guid
    }
}

/// `notifications::IconType`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum IconType {
    #[default]
    UnknownType = 0,
    SmallIcon = 1,
    LargeIcon = 2,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_kept() {
        assert_eq!(SchedulerClientType::Test1 as i32, -1);
        assert_eq!(SchedulerClientType::ChromeFinds as i32, 7);
        assert_eq!(SchedulerClientType::MIN_VALUE, SchedulerClientType::Test3);
        assert_eq!(UserFeedback::Ignore as i32, 5);
        assert_eq!(ImpressionResult::Neutral as i32, 3);
        assert_eq!(UserActionType::Dismiss as i32, 2);
        assert_eq!(IconType::LargeIcon as i32, 2);
        assert_eq!(ActionButtonType::Unhelpful as i32, 2);
    }

    #[test]
    fn equality_ignores_custom_data() {
        let mut a = UserActionData::new(SchedulerClientType::Tips, UserActionType::Click, "guid");
        let b = UserActionData::new(SchedulerClientType::Tips, UserActionType::Click, "guid");
        a.custom_data.insert("key".to_owned(), "value".to_owned());
        assert_eq!(a, b);
        let c = UserActionData::new(SchedulerClientType::Tips, UserActionType::Dismiss, "guid");
        assert_ne!(a, c);
    }
}
