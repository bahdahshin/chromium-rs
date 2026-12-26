// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/notification_interaction_handler_impl.h`
//! and `.cc`.

use chromeos_ash_s7::notification::AppMetadata;
use chromium_base::observers::ObserverList;

use crate::notification_click_handler::NotificationClickHandler;
use crate::notification_interaction_handler::NotificationInteractionHandler;

/// `phonehub::NotificationInteractionHandlerImpl`.
#[derive(Default)]
pub struct NotificationInteractionHandlerImpl {
    handler_list: ObserverList<dyn NotificationClickHandler>,
}

impl NotificationInteractionHandler for NotificationInteractionHandlerImpl {
    fn handler_list(&self) -> &ObserverList<dyn NotificationClickHandler> {
        &self.handler_list
    }

    fn handle_notification_clicked(&self, notification_id: i64, app_metadata: &AppMetadata) {
        self.notify_notification_clicked(notification_id, app_metadata);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::AppStreamabilityStatus;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct FakeClickHandler {
        last: RefCell<Option<(i64, String, String, i64)>>,
    }

    impl NotificationClickHandler for FakeClickHandler {
        fn handle_notification_click(&self, notification_id: i64, app_metadata: &AppMetadata) {
            *self.last.borrow_mut() = Some((
                notification_id,
                app_metadata.visible_app_name.clone(),
                app_metadata.package_name.clone(),
                app_metadata.user_id,
            ));
        }
    }

    #[test]
    fn notify_notification_click_handler() {
        let handler = NotificationInteractionHandlerImpl::default();
        let fake = Rc::new(FakeClickHandler::default());
        let fake_dyn: Rc<dyn NotificationClickHandler> =
            Rc::clone(&fake) as Rc<dyn NotificationClickHandler>;
        handler.add_notification_click_handler(&fake_dyn);

        let expected_id = 599_600;
        let expected_app_visible_name = "Fake App";
        let expected_package_name = "com.fakeapp";
        let expected_user_id = 1;
        let expected_app_metadata = AppMetadata::new(
            expected_app_visible_name,
            expected_package_name,
            Default::default(),
            None,
            None,
            true,
            expected_user_id,
            AppStreamabilityStatus::STREAMABLE,
        );
        handler.handle_notification_clicked(expected_id, &expected_app_metadata);
        assert_eq!(
            Some((
                expected_id,
                expected_app_visible_name.to_owned(),
                expected_package_name.to_owned(),
                expected_user_id
            )),
            fake.last.borrow().clone()
        );
        handler.remove_notification_click_handler(&fake_dyn);
    }
}
