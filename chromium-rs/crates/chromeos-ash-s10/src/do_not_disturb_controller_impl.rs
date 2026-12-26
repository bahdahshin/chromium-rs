// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/do_not_disturb_controller_impl.h` and
//! `.cc`: keeps the Do Not Disturb state of the phone, and asks the phone to change it.
//!
//! The `PA_LOG` lines are not written.

use std::cell::Cell;
use std::rc::Rc;

use chromeos_ash_s5::phonehub::message_sender::MessageSender;
use chromeos_ash_s8::phonehub::do_not_disturb_controller::{DoNotDisturbController, Observer};
use chromeos_ash_s8::phonehub::user_action_recorder::UserActionRecorder;
use chromium_base::observers::ObserverList;

/// `phonehub::DoNotDisturbControllerImpl`.
pub struct DoNotDisturbControllerImpl {
    message_sender: Rc<dyn MessageSender>,
    user_action_recorder: Rc<dyn UserActionRecorder>,
    observers: ObserverList<dyn Observer>,
    is_dnd_enabled: Cell<bool>,
    can_request_new_dnd_state: Cell<bool>,
}

impl DoNotDisturbControllerImpl {
    pub fn new(
        message_sender: Rc<dyn MessageSender>,
        user_action_recorder: Rc<dyn UserActionRecorder>,
    ) -> Self {
        Self {
            message_sender,
            user_action_recorder,
            observers: ObserverList::default(),
            is_dnd_enabled: Cell::new(false),
            can_request_new_dnd_state: Cell::new(false),
        }
    }
}

impl DoNotDisturbController for DoNotDisturbControllerImpl {
    fn observers(&self) -> &ObserverList<dyn Observer> {
        &self.observers
    }

    fn is_dnd_enabled(&self) -> bool {
        self.is_dnd_enabled.get()
    }

    fn can_request_new_dnd_state(&self) -> bool {
        self.can_request_new_dnd_state.get()
    }

    fn set_do_not_disturb_state_internal(
        &self,
        is_dnd_enabled: bool,
        can_request_new_dnd_state: bool,
    ) {
        if self.is_dnd_enabled.get() == is_dnd_enabled
            && self.can_request_new_dnd_state.get() == can_request_new_dnd_state
        {
            return;
        }
        self.is_dnd_enabled.set(is_dnd_enabled);
        self.can_request_new_dnd_state
            .set(can_request_new_dnd_state);
        self.notify_dnd_state_changed();
    }

    fn request_new_do_not_disturb_state(&self, enabled: bool) {
        if enabled == self.is_dnd_enabled.get() {
            return;
        }
        self.user_action_recorder.record_dnd_attempt();
        self.message_sender
            .send_update_notification_mode_request(enabled);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{FakeMessageSender, FakeUserActionRecorder};

    #[derive(Default)]
    struct FakeObserver {
        num_calls: Cell<usize>,
    }

    impl Observer for FakeObserver {
        fn on_dnd_state_changed(&self) {
            self.num_calls.set(self.num_calls.get() + 1);
        }
    }

    struct Fixture {
        message_sender: Rc<FakeMessageSender>,
        recorder: Rc<FakeUserActionRecorder>,
        observer: Rc<FakeObserver>,
        controller: DoNotDisturbControllerImpl,
    }

    fn fixture() -> Fixture {
        let message_sender = Rc::new(FakeMessageSender::default());
        let recorder = Rc::new(FakeUserActionRecorder::default());
        let controller = DoNotDisturbControllerImpl::new(
            Rc::clone(&message_sender) as Rc<dyn MessageSender>,
            Rc::clone(&recorder) as Rc<dyn UserActionRecorder>,
        );
        let observer = Rc::new(FakeObserver::default());
        let observer_dyn: Rc<dyn Observer> = Rc::clone(&observer) as Rc<dyn Observer>;
        controller.add_observer(&observer_dyn);
        Fixture {
            message_sender,
            recorder,
            observer,
            controller,
        }
    }

    #[test]
    fn set_internal_states_with_observers() {
        let f = fixture();
        let c = &f.controller;
        assert!(!c.is_dnd_enabled());
        c.set_do_not_disturb_state_internal(true, true);
        assert!(c.is_dnd_enabled());
        assert!(c.can_request_new_dnd_state());
        assert_eq!(1, f.observer.num_calls.get());
        c.set_do_not_disturb_state_internal(false, true);
        assert!(!c.is_dnd_enabled());
        assert!(c.can_request_new_dnd_state());
        assert_eq!(2, f.observer.num_calls.get());
        // Setting the same state does not notify observers.
        c.set_do_not_disturb_state_internal(false, true);
        assert!(!c.is_dnd_enabled());
        assert!(c.can_request_new_dnd_state());
        assert_eq!(2, f.observer.num_calls.get());
        // Changing `can_request_new_dnd_state` also notifies observers.
        c.set_do_not_disturb_state_internal(false, false);
        assert!(!c.is_dnd_enabled());
        assert!(!c.can_request_new_dnd_state());
        assert_eq!(3, f.observer.num_calls.get());
        // No new changes, so no observer call.
        c.set_do_not_disturb_state_internal(false, false);
        assert!(!c.is_dnd_enabled());
        assert!(!c.can_request_new_dnd_state());
        assert_eq!(3, f.observer.num_calls.get());
        // Both states change, so observers are called.
        c.set_do_not_disturb_state_internal(true, true);
        assert!(c.is_dnd_enabled());
        assert!(c.can_request_new_dnd_state());
        assert_eq!(4, f.observer.num_calls.get());
    }

    #[test]
    fn request_new_do_not_disturb_state() {
        let f = fixture();
        let c = &f.controller;
        c.request_new_do_not_disturb_state(true);
        assert_eq!(1, f.recorder.num_dnd_attempts());
        assert!(f.message_sender.recent_update_notification_mode_request());
        assert_eq!(
            1,
            f.message_sender
                .update_notification_mode_request_call_count()
        );
        // Simulate receiving a response and setting the internal value.
        c.set_do_not_disturb_state_internal(true, true);
        c.request_new_do_not_disturb_state(false);
        assert_eq!(2, f.recorder.num_dnd_attempts());
        assert!(!f.message_sender.recent_update_notification_mode_request());
        assert_eq!(
            2,
            f.message_sender
                .update_notification_mode_request_call_count()
        );
        // Simulate receiving a response and setting the internal value.
        c.set_do_not_disturb_state_internal(false, true);
        // Requesting the state that is already set is a no-op.
        c.request_new_do_not_disturb_state(false);
        assert_eq!(2, f.recorder.num_dnd_attempts());
        assert!(!f.message_sender.recent_update_notification_mode_request());
        assert_eq!(
            2,
            f.message_sender
                .update_notification_mode_request_call_count()
        );
    }
}
