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

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use chromeos_ash_s5::phonehub::message_sender::MessageSender;
    use chromeos_ash_s7::notification::{
        ActionType, AppMetadata, Category, Importance, InteractionBehavior, Notification,
    };
    use chromeos_ash_s8::phonehub::user_action_recorder::UserActionRecorder;
    use chromeos_ash_s11::phonehub::notification_manager::{NotificationManager, Observer};
    use chromeos_ash_s16::multidevice_setup_client::{
        generate_default_feature_states_map, generate_default_host_status_with_device,
        FeatureStatesMap, HostStatusWithDevice, MultiDeviceSetupClient, MultiDeviceSetupClientBase,
    };
    use chromeos_ash_s4::remote_device_ref::RemoteDeviceRefList;
    use chromium_base::time::Time;
    use chromium_mojom::chromeos::ash::services::multidevice_setup::public::mojom::multidevice_setup::{
        EventTypeForDebugging, Feature, FeatureState,
    };
    use chromium_proto::chromeos::ash::components::phonehub::proto::phonehub_api::{
        AppStreamabilityStatus, FetchCameraRollItemDataRequest, FetchCameraRollItemsRequest,
        InitiateCameraRollItemTransferRequest, PingRequest,
    };
    use ui_gfx_s1::image::Image;

    use super::NotificationManagerImpl;

    const APP_NAME: &str = "Test App";
    const PACKAGE_NAME: &str = "com.google.testapp";
    const USER_ID: i64 = 1;
    const TITLE: &str = "Test notification";
    const TEXT_CONTENT: &str = "This is a test notification";

    /// The state that the fake observer recorded for a notification.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum NotificationState {
        Added,
        Updated,
        Removed,
    }

    /// `CreateNotification`: a conversation notification with one inline reply.
    fn create_notification(id: i64) -> Notification {
        let app_metadata = AppMetadata::new(
            APP_NAME,
            PACKAGE_NAME,
            Image::default(),
            None,
            None,
            true,
            USER_ID,
            AppStreamabilityStatus::STREAMABLE,
        );
        Notification::new(
            id,
            app_metadata,
            // A fixed time keeps the notifications equal between calls.
            Time::from_time_t(1_700_000_000),
            Importance::Default,
            Category::Conversation,
            BTreeMap::from([(ActionType::InlineReply, 0)]),
            InteractionBehavior::None,
            Some(TITLE.to_string()),
            Some(TEXT_CONTENT.to_string()),
            None,
            None,
        )
    }

    /// `FakeObserver`: records the last change of each notification.
    #[derive(Default)]
    struct FakeObserver {
        id_to_state_map: RefCell<BTreeMap<i64, NotificationState>>,
    }

    impl FakeObserver {
        fn get_state(&self, notification_id: i64) -> Option<NotificationState> {
            self.id_to_state_map.borrow().get(&notification_id).copied()
        }
    }

    impl Observer for FakeObserver {
        fn on_notifications_added(&self, notification_ids: &[i64]) {
            for id in notification_ids {
                self.id_to_state_map
                    .borrow_mut()
                    .insert(*id, NotificationState::Added);
            }
        }
        fn on_notifications_updated(&self, notification_ids: &[i64]) {
            for id in notification_ids {
                self.id_to_state_map
                    .borrow_mut()
                    .insert(*id, NotificationState::Updated);
            }
        }
        fn on_notifications_removed(&self, notification_ids: &[i64]) {
            for id in notification_ids {
                self.id_to_state_map
                    .borrow_mut()
                    .insert(*id, NotificationState::Removed);
            }
        }
    }

    /// `FakeMessageSender`. Records the dismissals and the inline replies. The
    /// other requests are not made by the code under test, so they panic.
    #[derive(Default)]
    struct FakeMessageSender {
        dismiss_calls: Cell<usize>,
        recent_dismiss: Cell<Option<i64>>,
        inline_reply_calls: Cell<usize>,
        recent_inline_reply: RefCell<Option<(i64, Vec<u16>)>>,
    }

    impl MessageSender for FakeMessageSender {
        fn send_cros_state(&self, _: bool, _: bool, _: Option<&[String]>) {
            panic!("unexpected send_cros_state");
        }
        fn send_update_notification_mode_request(&self, _: bool) {
            panic!("unexpected send_update_notification_mode_request");
        }
        fn send_update_battery_mode_request(&self, _: bool) {
            panic!("unexpected send_update_battery_mode_request");
        }
        fn send_dismiss_notification_request(&self, notification_id: i64) {
            self.dismiss_calls.set(self.dismiss_calls.get() + 1);
            self.recent_dismiss.set(Some(notification_id));
        }
        fn send_notification_inline_reply_request(&self, notification_id: i64, reply_text: &[u16]) {
            self.inline_reply_calls
                .set(self.inline_reply_calls.get() + 1);
            *self.recent_inline_reply.borrow_mut() = Some((notification_id, reply_text.to_vec()));
        }
        fn send_show_notification_access_setup_request(&self) {
            panic!("unexpected send_show_notification_access_setup_request");
        }
        fn send_feature_setup_request(&self, _: bool, _: bool) {
            panic!("unexpected send_feature_setup_request");
        }
        fn send_ring_device_request(&self, _: bool) {
            panic!("unexpected send_ring_device_request");
        }
        fn send_fetch_camera_roll_items_request(&self, _: &FetchCameraRollItemsRequest) {
            panic!("unexpected send_fetch_camera_roll_items_request");
        }
        fn send_fetch_camera_roll_item_data_request(&self, _: &FetchCameraRollItemDataRequest) {
            panic!("unexpected send_fetch_camera_roll_item_data_request");
        }
        fn send_initiate_camera_roll_item_transfer_request(
            &self,
            _: &InitiateCameraRollItemTransferRequest,
        ) {
            panic!("unexpected send_initiate_camera_roll_item_transfer_request");
        }
        fn send_ping_request(&self, _: &PingRequest) {
            panic!("unexpected send_ping_request");
        }
    }

    /// `FakeUserActionRecorder`. Counts the notification attempts; the other
    /// records are not made by the code under test, so they panic.
    #[derive(Default)]
    struct FakeUserActionRecorder {
        dismissals: Cell<usize>,
        replies: Cell<usize>,
    }

    impl UserActionRecorder for FakeUserActionRecorder {
        fn record_ui_opened(&self) {
            panic!("unexpected record_ui_opened");
        }
        fn record_tether_connection_attempt(&self) {
            panic!("unexpected record_tether_connection_attempt");
        }
        fn record_dnd_attempt(&self) {
            panic!("unexpected record_dnd_attempt");
        }
        fn record_find_my_device_attempt(&self) {
            panic!("unexpected record_find_my_device_attempt");
        }
        fn record_browser_tab_opened(&self) {
            panic!("unexpected record_browser_tab_opened");
        }
        fn record_notification_dismiss_attempt(&self) {
            self.dismissals.set(self.dismissals.get() + 1);
        }
        fn record_notification_reply_attempt(&self) {
            self.replies.set(self.replies.get() + 1);
        }
        fn record_camera_roll_download_attempt(&self) {
            panic!("unexpected record_camera_roll_download_attempt");
        }
        fn record_app_stream_launcher_opened(&self) {
            panic!("unexpected record_app_stream_launcher_opened");
        }
    }

    /// `FakeMultiDeviceSetupClient`. The trait returns the feature states by
    /// reference, which a `RefCell` cannot lend, so each change stores a new
    /// map, which is leaked. The tests change the state only a few times.
    struct FakeMultiDeviceSetupClient {
        base: MultiDeviceSetupClientBase,
        feature_states: Cell<&'static FeatureStatesMap>,
        host_status: HostStatusWithDevice,
    }

    impl FakeMultiDeviceSetupClient {
        fn new() -> Self {
            let states: &'static FeatureStatesMap =
                Box::leak(Box::new(generate_default_feature_states_map(
                    FeatureState::kUnavailableNoVerifiedHost_ClientNotReady,
                )));
            Self {
                base: MultiDeviceSetupClientBase::default(),
                feature_states: Cell::new(states),
                host_status: generate_default_host_status_with_device(),
            }
        }

        /// `SetFeatureState`: notifies the observers only when the state changes.
        fn set_feature_state(&self, feature: Feature, feature_state: FeatureState) {
            let current = self.feature_states.get();
            if current.get(&feature) == Some(&feature_state) {
                return;
            }
            let mut updated = current.clone();
            updated.insert(feature, feature_state);
            let updated: &'static FeatureStatesMap = Box::leak(Box::new(updated));
            self.feature_states.set(updated);
            self.notify_feature_state_changed(updated);
        }
    }

    impl MultiDeviceSetupClient for FakeMultiDeviceSetupClient {
        fn base(&self) -> &MultiDeviceSetupClientBase {
            &self.base
        }
        fn get_eligible_host_devices(&self, _: Box<dyn FnOnce(&RemoteDeviceRefList)>) {
            panic!("unexpected get_eligible_host_devices");
        }
        fn set_host_device(&self, _: &str, _: &str, _: Box<dyn FnOnce(bool)>) {
            panic!("unexpected set_host_device");
        }
        fn remove_host_device(&self) {
            panic!("unexpected remove_host_device");
        }
        fn get_host_status(&self) -> &HostStatusWithDevice {
            &self.host_status
        }
        fn set_feature_enabled_state(
            &self,
            _: Feature,
            _: bool,
            _: Option<&str>,
            _: Box<dyn FnOnce(bool)>,
        ) {
            panic!("unexpected set_feature_enabled_state");
        }
        fn get_feature_states(&self) -> &FeatureStatesMap {
            self.feature_states.get()
        }
        fn retry_set_host_now(&self, _: Box<dyn FnOnce(bool)>) {
            panic!("unexpected retry_set_host_now");
        }
        fn trigger_event_for_debugging(&self, _: EventTypeForDebugging, _: Box<dyn FnOnce(bool)>) {
            panic!("unexpected trigger_event_for_debugging");
        }
        fn set_quick_start_phone_instance_id(&self, _: &str) {
            panic!("unexpected set_quick_start_phone_instance_id");
        }
    }

    /// `NotificationManagerImplTest`.
    struct Fixture {
        observer: Rc<FakeObserver>,
        message_sender: Rc<FakeMessageSender>,
        recorder: Rc<FakeUserActionRecorder>,
        client: Rc<FakeMultiDeviceSetupClient>,
        manager: Rc<NotificationManagerImpl>,
    }

    impl Fixture {
        fn new() -> Self {
            let observer = Rc::new(FakeObserver::default());
            let message_sender = Rc::new(FakeMessageSender::default());
            let recorder = Rc::new(FakeUserActionRecorder::default());
            let client = Rc::new(FakeMultiDeviceSetupClient::new());
            let manager = NotificationManagerImpl::new(
                message_sender.clone(),
                recorder.clone(),
                client.clone(),
            );
            let observer_dyn: Rc<dyn Observer> = observer.clone();
            manager.add_observer(&observer_dyn);
            Self {
                observer,
                message_sender,
                recorder,
                client,
                manager,
            }
        }

        fn set_notifications_internal(&self, notifications: &[Notification]) {
            self.manager.set_notifications_internal(notifications);
        }

        /// The number of notifications, counted over the IDs that the tests
        /// use, since the map itself is private.
        fn num_notifications(&self) -> usize {
            (0..10)
                .filter(|id| self.manager.get_notification(*id).is_some())
                .count()
        }

        fn notification_state(&self, notification_id: i64) -> Option<NotificationState> {
            self.observer.get_state(notification_id)
        }

        fn set_notification_feature_status(&self, state: FeatureState) {
            self.client
                .set_feature_state(Feature::kPhoneHubNotifications, state);
        }
    }

    #[test]
    fn set_and_clear_notifications_internal() {
        let fx = Fixture::new();
        assert_eq!(0, fx.num_notifications());
        let expected_id1 = 0;
        let expected_id2 = 1;
        fx.set_notifications_internal(&[
            create_notification(expected_id1),
            create_notification(expected_id2),
        ]);
        assert_eq!(2, fx.num_notifications());
        assert_eq!(
            Some(NotificationState::Added),
            fx.notification_state(expected_id1)
        );
        assert_eq!(
            Some(NotificationState::Added),
            fx.notification_state(expected_id2)
        );

        fx.manager.clear_notifications_internal();
        assert_eq!(0, fx.num_notifications());
        assert_eq!(
            Some(NotificationState::Removed),
            fx.notification_state(expected_id1)
        );
        assert_eq!(
            Some(NotificationState::Removed),
            fx.notification_state(expected_id2)
        );
    }

    #[test]
    fn get_notification() {
        let fx = Fixture::new();
        assert_eq!(0, fx.num_notifications());
        let expected_id1 = 0;
        fx.set_notifications_internal(&[create_notification(expected_id1)]);
        assert_eq!(1, fx.num_notifications());
        assert_eq!(
            Some(NotificationState::Added),
            fx.notification_state(expected_id1)
        );

        // An existing notification is found.
        assert!(fx.manager.get_notification(expected_id1).is_some());
        // A non-existent notification is not found.
        assert!(fx.manager.get_notification(4).is_none());

        // Dismissing `expected_id1` removes it.
        fx.manager.dismiss_notification(expected_id1);
        assert_eq!(1, fx.message_sender.dismiss_calls.get());
        assert_eq!(Some(expected_id1), fx.message_sender.recent_dismiss.get());
        assert!(fx.manager.get_notification(expected_id1).is_none());
    }

    #[test]
    fn dismiss_notifications() {
        let fx = Fixture::new();
        assert_eq!(0, fx.num_notifications());
        let expected_id1 = 0;
        let expected_id2 = 1;
        fx.set_notifications_internal(&[
            create_notification(expected_id1),
            create_notification(expected_id2),
        ]);
        assert_eq!(2, fx.num_notifications());
        assert_eq!(
            Some(NotificationState::Added),
            fx.notification_state(expected_id1)
        );
        assert_eq!(
            Some(NotificationState::Added),
            fx.notification_state(expected_id2)
        );

        fx.manager.dismiss_notification(expected_id2);
        assert_eq!(1, fx.recorder.dismissals.get());
        assert_eq!(1, fx.num_notifications());
        assert_eq!(
            Some(NotificationState::Added),
            fx.notification_state(expected_id1)
        );
        assert_eq!(
            Some(NotificationState::Removed),
            fx.notification_state(expected_id2)
        );
        assert_eq!(1, fx.message_sender.dismiss_calls.get());
        assert_eq!(Some(expected_id2), fx.message_sender.recent_dismiss.get());

        // Dismissing the same notification again does nothing.
        fx.manager.dismiss_notification(expected_id2);
        assert_eq!(1, fx.recorder.dismissals.get());
        assert_eq!(1, fx.num_notifications());
        assert_eq!(
            Some(NotificationState::Added),
            fx.notification_state(expected_id1)
        );
        assert_eq!(
            Some(NotificationState::Removed),
            fx.notification_state(expected_id2)
        );
        assert_eq!(1, fx.message_sender.dismiss_calls.get());
        assert_eq!(Some(expected_id2), fx.message_sender.recent_dismiss.get());
    }

    #[test]
    fn updated_notification() {
        let fx = Fixture::new();
        assert_eq!(0, fx.num_notifications());
        let expected_id1 = 0;
        let expected_id2 = 1;
        fx.set_notifications_internal(&[
            create_notification(expected_id1),
            create_notification(expected_id2),
        ]);
        assert_eq!(2, fx.num_notifications());
        assert_eq!(
            Some(NotificationState::Added),
            fx.notification_state(expected_id1)
        );
        assert_eq!(
            Some(NotificationState::Added),
            fx.notification_state(expected_id2)
        );

        // Simulate updating a notification.
        fx.set_notifications_internal(&[create_notification(expected_id1)]);
        assert_eq!(2, fx.num_notifications());
        assert_eq!(
            Some(NotificationState::Updated),
            fx.notification_state(expected_id1)
        );
        assert_eq!(
            Some(NotificationState::Added),
            fx.notification_state(expected_id2)
        );
    }

    #[test]
    fn send_inline_reply() {
        let fx = Fixture::new();
        assert_eq!(0, fx.num_notifications());
        let expected_id1 = 0;
        fx.set_notifications_internal(&[create_notification(expected_id1)]);
        assert_eq!(1, fx.num_notifications());
        assert_eq!(
            Some(NotificationState::Added),
            fx.notification_state(expected_id1)
        );

        // Simulate sending an inline reply to a notification.
        let expected_reply: Vec<u16> = "test reply".encode_utf16().collect();
        fx.manager.send_inline_reply(expected_id1, "test reply");
        assert_eq!(1, fx.recorder.replies.get());
        assert_eq!(1, fx.num_notifications());
        assert_eq!(
            Some(NotificationState::Added),
            fx.notification_state(expected_id1)
        );
        assert_eq!(1, fx.message_sender.inline_reply_calls.get());
        assert_eq!(
            Some((expected_id1, expected_reply.clone())),
            fx.message_sender.recent_inline_reply.borrow().clone()
        );

        // Simulate sending an inline reply to a non-existent notification. No
        // new reply is recorded, and the most recent reply is the same.
        fx.manager.send_inline_reply(5, "");
        assert_eq!(1, fx.recorder.replies.get());
        assert_eq!(1, fx.message_sender.inline_reply_calls.get());
        assert_eq!(
            Some((expected_id1, expected_reply)),
            fx.message_sender.recent_inline_reply.borrow().clone()
        );
    }

    #[test]
    fn clear_notifications_on_feature_status_changed() {
        let fx = Fixture::new();
        // Simulate enabling the notification feature.
        fx.set_notification_feature_status(FeatureState::kEnabledByUser);
        // Set a notification.
        fx.set_notifications_internal(&[create_notification(1)]);
        assert_eq!(1, fx.num_notifications());
        // Disable the feature, which clears the notifications.
        fx.set_notification_feature_status(FeatureState::kDisabledByUser);
        assert_eq!(0, fx.num_notifications());
    }
}
