// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/notifications/scheduler/public/notification_data.{h,cc}`.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use chrome_browser_s7::notification_scheduler_types::{ActionButtonType, IconType};

use crate::icon_bundle::IconBundle;

/// `std::map<IconType, IconBundle>` keys are ordered by the C++ value of the
/// enum. `IconType` has no `Ord`, so this wrapper gives the order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IconTypeKey(pub IconType);

impl PartialOrd for IconTypeKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for IconTypeKey {
    fn cmp(&self, other: &Self) -> Ordering {
        (self.0 as i32).cmp(&(other.0 as i32))
    }
}

/// `notifications::NotificationData`: what is shown to the user.
#[derive(Clone, Debug, Default)]
pub struct NotificationData {
    /// The title of the notification.
    pub title: String,
    /// The body text of the notification.
    pub message: String,
    /// The icons of the notification.
    pub icons: BTreeMap<IconTypeKey, IconBundle>,
    /// Custom key value pair data associated with each notification. Sent back
    /// after user interaction.
    pub custom_data: BTreeMap<String, String>,
    /// A list of buttons on the notification.
    pub buttons: Vec<Button>,
}

/// `NotificationData::Button`: a button on the notification UI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Button {
    /// The text associated with the button.
    pub text: String,
    /// The button type.
    pub button_type: ActionButtonType,
    /// The id of the button.
    pub id: String,
}

impl Default for Button {
    fn default() -> Self {
        Button {
            text: String::new(),
            button_type: ActionButtonType::UnknownAction,
            id: String::new(),
        }
    }
}

impl PartialEq for NotificationData {
    /// `operator==`. The icons are compared by their number only, as in the C++.
    fn eq(&self, other: &Self) -> bool {
        self.title == other.title
            && self.message == other.message
            && self.custom_data == other.custom_data
            && self.buttons == other.buttons
            && self.icons.len() == other.icons.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_when_text_data_and_buttons_match() {
        let mut a = NotificationData::default();
        let mut b = NotificationData::default();
        assert!(a == b);
        a.title = "title".to_string();
        assert!(a != b);
        b.title = "title".to_string();
        assert!(a == b);
        a.icons.insert(
            IconTypeKey(IconType::SmallIcon),
            IconBundle::from_resource_id(1),
        );
        // Only the number of icons is compared.
        b.icons.insert(
            IconTypeKey(IconType::LargeIcon),
            IconBundle::from_resource_id(2),
        );
        assert!(a == b);
        b.buttons.push(Button::default());
        assert!(a != b);
    }

    #[test]
    fn button_default_is_unknown_action() {
        let button = Button::default();
        assert_eq!(button.button_type, ActionButtonType::UnknownAction);
        assert!(button.text.is_empty());
        assert!(button.id.is_empty());
    }

    #[test]
    fn icon_keys_are_ordered_by_enum_value() {
        let mut icons: BTreeMap<IconTypeKey, i32> = BTreeMap::new();
        icons.insert(IconTypeKey(IconType::LargeIcon), 2);
        icons.insert(IconTypeKey(IconType::UnknownType), 0);
        icons.insert(IconTypeKey(IconType::SmallIcon), 1);
        let order: Vec<i32> = icons.values().copied().collect();
        assert_eq!(order, vec![0, 1, 2]);
    }
}
