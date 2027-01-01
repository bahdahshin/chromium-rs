// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/notifications/platform_notification_data.h`.
//!
//! The header has only the struct. Its copy and assignment operators are the
//! Rust `Clone`. The C++ `std::u16string` fields are `String` here, so a lone
//! surrogate in a title or body can not be kept.

use chromium_base::time::Time;
use chromium_mojom::third_party::blink::public::mojom::notifications::notification::{
    NotificationAction, NotificationDirection, NotificationScenario,
};
use url_s2::gurl::GURL;

/// `blink::PlatformNotificationData`: the data of a notification that the
/// platform shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlatformNotificationData {
    /// Title to be displayed with the Web Notification.
    pub title: String,
    /// Hint to determine the directionality of the displayed notification.
    pub direction: NotificationDirection,
    /// BCP 47 language tag describing the notification's contents. Optional.
    pub lang: String,
    /// Contents of the notification.
    pub body: String,
    /// Tag of the notification. Notifications sharing both their origin and
    /// their tag will replace the first displayed notification.
    pub tag: String,
    /// URL of the image contents of the notification. May be empty.
    pub image: GURL,
    /// URL of the icon which is to be displayed with the notification.
    pub icon: GURL,
    /// URL of the badge for representing the notification. May be empty.
    pub badge: GURL,
    /// Vibration pattern for the notification, following the syntax of the
    /// Vibration API.
    pub vibration_pattern: Vec<i32>,
    /// The time at which the event the notification represents took place.
    pub timestamp: Time,
    /// Whether default notification indicators (sound, vibration, light)
    /// should be played again if the notification is replacing an older one.
    pub renotify: bool,
    /// Whether default notification indicators should be suppressed.
    pub silent: bool,
    /// Whether the notification should remain onscreen indefinitely.
    pub require_interaction: bool,
    /// Developer-provided data associated with the notification. Must not
    /// exceed `kMaximumDeveloperDataSize` bytes.
    pub data: Vec<u8>,
    /// Actions that should be shown as buttons on the notification.
    pub actions: Vec<NotificationAction>,
    /// The time at which the notification should be shown.
    pub show_trigger_timestamp: Option<Time>,
    /// The scenario of the notification.
    pub scenario: NotificationScenario,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_values_match_the_cpp_defaults() {
        let data = PlatformNotificationData::default();
        assert_eq!(data.direction, NotificationDirection::LEFT_TO_RIGHT);
        assert!(data.title.is_empty());
        assert!(data.lang.is_empty());
        assert!(!data.renotify);
        assert!(!data.silent);
        assert!(!data.require_interaction);
        assert!(data.data.is_empty());
        assert!(data.actions.is_empty());
        assert_eq!(data.show_trigger_timestamp, None);
        assert_eq!(data.timestamp, Time::default());
    }

    #[test]
    fn clone_is_equal() {
        let data = PlatformNotificationData {
            title: "title".to_string(),
            data: vec![0, 255],
            ..Default::default()
        };
        assert_eq!(data.clone(), data);
    }
}
