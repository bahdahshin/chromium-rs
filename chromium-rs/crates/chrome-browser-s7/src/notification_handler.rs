// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/notifications/notification_handler.{h,cc}`.
//!
//! `Profile` and `GURL` are the associated types [`NotificationHandler::Profile`]
//! and [`NotificationHandler::Url`]: the profile and the URL types are in other
//! crates. The C++ `base::OnceClosure` is a `Box<dyn FnOnce()>`.
//!
//! The methods that C++ leaves to the subclass say `NOTREACHED()`, and their
//! Rust defaults are `unreachable!()`.

/// `NotificationHandler::Type`: the kind of notification a handler serves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum NotificationType {
    WebPersistent = 0,
    WebNonPersistent = 1,
    Extension = 2,
    // SEND_TAB_TO_SELF = 3, deprecated.
    /// A generic type for any notification that does not outlive the browser
    /// instance and is controlled by a NotificationDelegate.
    Transient = 4,
    // PERMISSION_REQUEST = 5, deprecated.
    Sharing = 6,
    Announcement = 7,
    // NEARBY_SHARE = 8, deprecated.
    NotificationsMuted = 9,
    TailoredSecurity = 10,
    DefaultBrowserChanged = 11,
    ExtensionRequest = 12,
    GlicActorTask = 13,
    DeviceConnection = 14,
}

impl NotificationType {
    /// `MAX = DEVICE_CONNECTION`.
    pub const MAX: NotificationType = NotificationType::DeviceConnection;
}

/// `NotificationHandler`: processes the operations and decisions of one kind
/// of notification.
pub trait NotificationHandler {
    /// The `Profile` that the operations run for.
    type Profile: ?Sized;
    /// The `GURL` of an origin or a notification.
    type Url: ?Sized;

    /// Called after a notification has been displayed.
    fn on_show(&self, _profile: &Self::Profile, _notification_id: &str) {}

    /// Processes notification close events. `completed_closure` must be run
    /// once processing of the close event has finished.
    fn on_close(
        &self,
        _profile: &Self::Profile,
        _origin: &Self::Url,
        _notification_id: &str,
        _by_user: bool,
        completed_closure: Box<dyn FnOnce()>,
    ) {
        completed_closure();
    }

    /// Processes clicks on a notification or its buttons, depending on
    /// `action_index`. `completed_closure` must be run once processing of the
    /// click event has finished.
    fn on_click(
        &self,
        _profile: &Self::Profile,
        _origin: &Self::Url,
        _notification_id: &str,
        _action_index: Option<i32>,
        _reply: Option<&[u16]>,
        completed_closure: Box<dyn FnOnce()>,
    ) {
        completed_closure();
    }

    /// Called when notifications of the given origin have to be disabled. The
    /// `notification_id` is set on Android. `is_suspicious` is for metrics.
    fn disable_notifications(
        &self,
        _profile: &Self::Profile,
        _origin: &Self::Url,
        _notification_id: Option<&str>,
        _is_suspicious: Option<bool>,
    ) {
        unreachable!("DisableNotifications is not implemented by this handler");
    }

    /// Called when the settings page for the given origin has to be opened.
    /// Notification types that show a settings button must override this.
    fn open_settings(&self, _profile: &Self::Profile, _origin: &Self::Url) {
        unreachable!("OpenSettings is not implemented by this handler");
    }

    /// Called when a user clicks to report a notification as safe.
    fn report_notification_as_safe(
        &self,
        _notification_id: &str,
        _url: &Self::Url,
        _profile: &Self::Profile,
    ) {
        unreachable!("ReportNotificationAsSafe is not implemented by this handler");
    }

    /// Called when a user clicks to report a warned notification as spam.
    fn report_warned_notification_as_spam(
        &self,
        _notification_id: &str,
        _url: &Self::Url,
        _profile: &Self::Profile,
    ) {
        unreachable!("ReportWarnedNotificationAsSpam is not implemented by this handler");
    }

    /// Called when a user clicks to report an unwarned notification as spam.
    fn report_unwarned_notification_as_spam(
        &self,
        _notification_id: &str,
        _url: &Self::Url,
        _profile: &Self::Profile,
    ) {
        unreachable!("ReportUnwarnedNotificationAsSpam is not implemented by this handler");
    }

    /// Called when a user taps to show the original contents of a notification
    /// after being shown a suspicious notification warning.
    fn on_show_original_notification(
        &self,
        _url: &Self::Url,
        _notification_id: &str,
        _profile: &Self::Profile,
    ) {
        unreachable!("OnShowOriginalNotification is not implemented by this handler");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::rc::Rc;

    struct Plain;

    impl NotificationHandler for Plain {
        type Profile = ();
        type Url = str;
    }

    #[test]
    fn type_values() {
        assert_eq!(NotificationType::Transient as i32, 4);
        assert_eq!(NotificationType::MAX as i32, 14);
    }

    #[test]
    fn default_close_and_click_run_the_closure() {
        let handler = Plain;
        let ran = Rc::new(Cell::new(0));
        let first = Rc::clone(&ran);
        handler.on_close(
            &(),
            "https://a.test/",
            "id",
            true,
            Box::new(move || first.set(first.get() + 1)),
        );
        let second = Rc::clone(&ran);
        handler.on_click(
            &(),
            "https://a.test/",
            "id",
            None,
            None,
            Box::new(move || second.set(second.get() + 10)),
        );
        assert_eq!(ran.get(), 11);
    }
}
