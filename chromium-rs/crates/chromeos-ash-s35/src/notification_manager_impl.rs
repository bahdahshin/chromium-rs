// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/notification_manager_impl.h` and
//! `notification_manager_impl.cc`.
//!
//! [`NotificationManagerImpl`] dismisses and replies to the notifications of the
//! phone. It clears them when the notifications feature is turned off.
//!
//! The C++ `ScopedObservation` of the `MultiDeviceSetupClient` is an observer
//! that holds a `Weak` reference to the manager, and is removed when the
//! manager is dropped. The manager is created with [`NotificationManagerImpl::new`],
//! which returns it in an `Rc`.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromeos_ash_s11::phonehub::notification_manager::{NotificationManager, NotificationManagerState};
use chromeos_ash_s16::multidevice_setup_client::{
    FeatureStatesMap, MultiDeviceSetupClient, MultiDeviceSetupClientObserver,
};
use chromeos_ash_s5::phonehub::message_sender::MessageSender;
use chromeos_ash_s8::phonehub::user_action_recorder::UserActionRecorder;
use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::{
    Feature, FeatureState,
};

/// `NotificationManagerImpl`.
pub struct NotificationManagerImpl {
    state: NotificationManagerState,
    message_sender: Rc<dyn MessageSender>,
    user_action_recorder: Rc<dyn UserActionRecorder>,
    multidevice_setup_client: Rc<dyn MultiDeviceSetupClient>,
    /// The state of the notifications feature, or `None` before the first
    /// notification of the client, which is `std::nullopt` in C++.
    notifications_feature_status: Cell<Option<FeatureState>>,
    /// The observer that is registered with the client.
    observer: Rc<dyn MultiDeviceSetupClientObserver>,
}

impl NotificationManagerImpl {
    /// The constructor of the C++ class. The manager observes
    /// `multidevice_setup_client` until it is dropped.
    pub fn new(
        message_sender: Rc<dyn MessageSender>,
        user_action_recorder: Rc<dyn UserActionRecorder>,
        multidevice_setup_client: Rc<dyn MultiDeviceSetupClient>,
    ) -> Rc<Self> {
        let manager = Rc::new_cyclic(|weak: &Weak<Self>| {
            let observer: Rc<dyn MultiDeviceSetupClientObserver> = Rc::new(ClientObserver {
                manager: weak.clone(),
            });
            Self {
                state: NotificationManagerState::default(),
                message_sender,
                user_action_recorder,
                multidevice_setup_client,
                notifications_feature_status: Cell::new(None),
                observer,
            }
        });
        // `multidevice_setup_client_observation_.Observe(...)`.
        manager
            .multidevice_setup_client
            .add_observer(&manager.observer);
        manager
    }

    /// `OnFeatureStatesChanged`: clears the notifications when the feature
    /// is turned off by the user.
    fn on_feature_states_changed(&self, _feature_states_map: &FeatureStatesMap) {
        let notifications_feature_state = self
            .multidevice_setup_client
            .get_feature_state(Feature::kPhoneHubNotifications);
        if self.notifications_feature_status.get() == Some(FeatureState::kEnabledByUser)
            && notifications_feature_state != FeatureState::kEnabledByUser
        {
            self.clear_notifications_internal();
        }
        self.notifications_feature_status
            .set(Some(notifications_feature_state));
    }
}

impl Drop for NotificationManagerImpl {
    /// The `ScopedObservation` stops observing when the manager is destroyed.
    fn drop(&mut self) {
        self.multidevice_setup_client
            .remove_observer(&self.observer);
    }
}

impl NotificationManager for NotificationManagerImpl {
    fn state(&self) -> &NotificationManagerState {
        &self.state
    }

    /// `DismissNotification`: does nothing for an unknown ID. Otherwise it
    /// records the attempt, removes the notification and tells the phone.
    fn dismiss_notification(&self, notification_id: i64) {
        // The C++ logs with PA_LOG(INFO) and PA_LOG(WARNING).
        if self.get_notification(notification_id).is_none() {
            return;
        }
        self.user_action_recorder
            .record_notification_dismiss_attempt();
        self.remove_notifications_internal(&[notification_id]);
        self.message_sender
            .send_dismiss_notification_request(notification_id);
    }

    /// `SendInlineReply`: does nothing for an unknown ID. The reply text is
    /// sent as UTF-16, as the C++ `std::u16string`.
    fn send_inline_reply(&self, notification_id: i64, inline_reply_text: &str) {
        // The C++ logs with PA_LOG(INFO).
        if self.get_notification(notification_id).is_none() {
            return;
        }
        self.user_action_recorder
            .record_notification_reply_attempt();
        let reply: Vec<u16> = inline_reply_text.encode_utf16().collect();
        self.message_sender
            .send_notification_inline_reply_request(notification_id, &reply);
    }
}

/// The observer of the client. It holds the manager weakly, so that the
/// client does not keep the manager alive.
struct ClientObserver {
    manager: Weak<NotificationManagerImpl>,
}

impl MultiDeviceSetupClientObserver for ClientObserver {
    fn on_feature_states_changed(&self, feature_states_map: &FeatureStatesMap) {
        if let Some(manager) = self.manager.upgrade() {
            manager.on_feature_states_changed(feature_states_map);
        }
    }
}
