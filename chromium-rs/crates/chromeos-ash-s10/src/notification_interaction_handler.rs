// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/notification_interaction_handler.h` and
//! `.cc`: the API that PhoneHub uses to tell its click handlers about a click.

use std::rc::Rc;

use chromeos_ash_s7::notification::AppMetadata;
use chromium_base::observers::ObserverList;

use crate::notification_click_handler::NotificationClickHandler;

/// `phonehub::NotificationInteractionHandler`. The click handlers are kept in the
/// list that [`Self::handler_list`] returns. The C++ protected members are public
/// methods here.
pub trait NotificationInteractionHandler {
    /// The click handlers of this handler.
    fn handler_list(&self) -> &ObserverList<dyn NotificationClickHandler>;

    /// Called by PhoneHubNotificationController to tell the click event.
    fn handle_notification_clicked(&self, notification_id: i64, app_metadata: &AppMetadata);

    /// `AddNotificationClickHandler`.
    fn add_notification_click_handler(&self, handler: &Rc<dyn NotificationClickHandler>) {
        self.handler_list().add(handler);
    }

    /// `RemoveNotificationClickHandler`.
    fn remove_notification_click_handler(&self, handler: &Rc<dyn NotificationClickHandler>) {
        self.handler_list().remove(handler);
    }

    /// `NotifyNotificationClicked`: tells each click handler, in order.
    fn notify_notification_clicked(&self, notification_id: i64, app_metadata: &AppMetadata) {
        self.handler_list().notify(|handler| {
            handler.handle_notification_click(notification_id, app_metadata);
        });
    }
}
