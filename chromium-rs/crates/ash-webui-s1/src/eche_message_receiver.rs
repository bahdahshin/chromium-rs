// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/webui/eche_app_ui/eche_message_receiver.{h,cc}`.
//!
//! The messages are the types of `proto/exo_messages.proto`, which no crate has
//! yet. The class only passes the responses on, and reads the status type of a
//! status change and the policy of a policy change. Those are the calls of
//! [`ExoMessageTypes`].

use std::rc::Rc;

use chromium_base::observers::ObserverList;

/// The message types of `exo_messages.proto` that the receiver uses.
pub trait ExoMessageTypes: 'static {
    /// `proto::GetAppsAccessStateResponse`.
    type GetAppsAccessStateResponse;
    /// `proto::SendAppsSetupResponse`.
    type SendAppsSetupResponse;
    /// `proto::StatusChange`.
    type StatusChange;
    /// `proto::StatusChangeType`.
    type StatusChangeType: Copy;
    /// `proto::PolicyStateChange`.
    type PolicyStateChange;
    /// `proto::AppStreamingPolicy`.
    type AppStreamingPolicy: Copy;

    /// `StatusChange::type()`.
    fn status_change_type(status_change: &Self::StatusChange) -> Self::StatusChangeType;

    /// `PolicyStateChange::app_policy_state()`.
    fn app_policy_state(policy_state_change: &Self::PolicyStateChange) -> Self::AppStreamingPolicy;
}

/// `EcheMessageReceiver::Observer`.
pub trait EcheMessageObserver<M: ExoMessageTypes> {
    /// Called when the apps access state response sent by the remote phone.
    fn on_get_apps_access_state_response_received(
        &self,
        apps_access_state_response: M::GetAppsAccessStateResponse,
    );

    /// Called when the apps setup response sent by the remote phone.
    fn on_send_apps_setup_response_received(&self, apps_setup_response: M::SendAppsSetupResponse);

    /// `OnStatusChange`.
    fn on_status_change(&self, status_change_type: M::StatusChangeType);

    /// Called when the app policy state changed, sent by the remote phone.
    fn on_app_policy_state_change(&self, app_policy_state: M::AppStreamingPolicy);
}

/// `eche_app::EcheMessageReceiver`: passes the messages of the phone on to its
/// observers.
pub struct EcheMessageReceiver<M: ExoMessageTypes> {
    observer_list: ObserverList<dyn EcheMessageObserver<M>>,
}

impl<M: ExoMessageTypes> Default for EcheMessageReceiver<M> {
    fn default() -> Self {
        Self {
            observer_list: ObserverList::default(),
        }
    }
}

impl<M: ExoMessageTypes> EcheMessageReceiver<M> {
    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn EcheMessageObserver<M>>) {
        self.observer_list.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn EcheMessageObserver<M>>) {
        self.observer_list.remove(observer);
    }

    /// `NotifyGetAppsAccessStateResponse`.
    pub fn notify_get_apps_access_state_response(
        &self,
        apps_access_state_response: M::GetAppsAccessStateResponse,
    ) where
        M::GetAppsAccessStateResponse: Clone,
    {
        self.observer_list.notify(|observer| {
            observer.on_get_apps_access_state_response_received(apps_access_state_response.clone());
        });
    }

    /// `NotifySendAppsSetupResponse`.
    pub fn notify_send_apps_setup_response(&self, apps_setup_response: M::SendAppsSetupResponse)
    where
        M::SendAppsSetupResponse: Clone,
    {
        self.observer_list.notify(|observer| {
            observer.on_send_apps_setup_response_received(apps_setup_response.clone());
        });
    }

    /// `NotifyStatusChange`: passes on the type of the status change.
    pub fn notify_status_change(&self, status_change: M::StatusChange) {
        let status_change_type = M::status_change_type(&status_change);
        self.observer_list.notify(|observer| {
            observer.on_status_change(status_change_type);
        });
    }

    /// `NotifyAppPolicyStateChange`: passes on the policy of the change.
    pub fn notify_app_policy_state_change(&self, policy_state_change: M::PolicyStateChange) {
        let app_policy_state = M::app_policy_state(&policy_state_change);
        self.observer_list.notify(|observer| {
            observer.on_app_policy_state_change(app_policy_state);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Fake messages: a response is a number, a status change is its type, and
    /// a policy change is the policy.
    struct FakeTypes;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct StatusType(u8);

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct Policy(u8);

    impl ExoMessageTypes for FakeTypes {
        type GetAppsAccessStateResponse = u32;
        type SendAppsSetupResponse = u32;
        type StatusChange = StatusType;
        type StatusChangeType = StatusType;
        type PolicyStateChange = Policy;
        type AppStreamingPolicy = Policy;

        fn status_change_type(status_change: &StatusType) -> StatusType {
            *status_change
        }

        fn app_policy_state(policy_state_change: &Policy) -> Policy {
            *policy_state_change
        }
    }

    #[derive(Default)]
    struct Recorder {
        name: &'static str,
        log: RefCell<Vec<String>>,
    }

    impl EcheMessageObserver<FakeTypes> for Recorder {
        fn on_get_apps_access_state_response_received(&self, response: u32) {
            self.log
                .borrow_mut()
                .push(format!("{}:access:{response}", self.name));
        }

        fn on_send_apps_setup_response_received(&self, response: u32) {
            self.log
                .borrow_mut()
                .push(format!("{}:setup:{response}", self.name));
        }

        fn on_status_change(&self, status_change_type: StatusType) {
            self.log
                .borrow_mut()
                .push(format!("{}:status:{}", self.name, status_change_type.0));
        }

        fn on_app_policy_state_change(&self, app_policy_state: Policy) {
            self.log
                .borrow_mut()
                .push(format!("{}:policy:{}", self.name, app_policy_state.0));
        }
    }

    fn observer(name: &'static str) -> (Rc<Recorder>, Rc<dyn EcheMessageObserver<FakeTypes>>) {
        let recorder = Rc::new(Recorder {
            name,
            ..Recorder::default()
        });
        let as_observer: Rc<dyn EcheMessageObserver<FakeTypes>> = recorder.clone();
        (recorder, as_observer)
    }

    #[test]
    fn every_notification_reaches_each_observer_in_order() {
        let receiver = EcheMessageReceiver::<FakeTypes>::default();
        let (first, first_observer) = observer("first");
        let (second, second_observer) = observer("second");
        receiver.add_observer(&first_observer);
        receiver.add_observer(&second_observer);

        receiver.notify_get_apps_access_state_response(2);
        receiver.notify_send_apps_setup_response(1);
        receiver.notify_status_change(StatusType(1));
        receiver.notify_app_policy_state_change(Policy(2));

        let expected = ["access:2", "setup:1", "status:1", "policy:2"];
        let first_log: Vec<String> = first.log.borrow().clone();
        let second_log: Vec<String> = second.log.borrow().clone();
        assert_eq!(
            expected.map(|entry| format!("first:{entry}")).to_vec(),
            first_log
        );
        assert_eq!(
            expected.map(|entry| format!("second:{entry}")).to_vec(),
            second_log
        );
    }

    #[test]
    fn removed_observer_gets_nothing() {
        let receiver = EcheMessageReceiver::<FakeTypes>::default();
        let (recorder, observer) = observer("only");
        receiver.add_observer(&observer);
        receiver.remove_observer(&observer);
        receiver.notify_status_change(StatusType(2));
        assert!(recorder.log.borrow().is_empty());
    }
}
