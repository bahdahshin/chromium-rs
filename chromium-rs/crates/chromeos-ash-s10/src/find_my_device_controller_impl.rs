// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/phonehub/find_my_device_controller_impl.h` and
//! `.cc`: keeps whether the phone is ringing for Find My Device, and asks the phone
//! to ring.
//!
//! The `PA_LOG` lines are not written.

use std::cell::Cell;
use std::rc::Rc;

use chromeos_ash_s5::phonehub::message_sender::MessageSender;
use chromeos_ash_s8::phonehub::find_my_device_controller::{
    FindMyDeviceController, Observer, Status,
};
use chromeos_ash_s8::phonehub::user_action_recorder::UserActionRecorder;
use chromium_base::observers::ObserverList;

/// `phonehub::FindMyDeviceControllerImpl`.
pub struct FindMyDeviceControllerImpl {
    message_sender: Rc<dyn MessageSender>,
    user_action_recorder: Rc<dyn UserActionRecorder>,
    observers: ObserverList<dyn Observer>,
    phone_ringing_status: Cell<Status>,
}

impl FindMyDeviceControllerImpl {
    pub fn new(
        message_sender: Rc<dyn MessageSender>,
        user_action_recorder: Rc<dyn UserActionRecorder>,
    ) -> Self {
        Self {
            message_sender,
            user_action_recorder,
            observers: ObserverList::default(),
            phone_ringing_status: Cell::new(Status::RingingOff),
        }
    }
}

impl FindMyDeviceController for FindMyDeviceControllerImpl {
    fn observers(&self) -> &ObserverList<dyn Observer> {
        &self.observers
    }

    fn request_new_phone_ringing_state(&self, ringing: bool) {
        if self.phone_ringing_status.get() == Status::RingingNotAvailable {
            // Ringing is not available while Do Not Disturb is on.
            return;
        }
        self.user_action_recorder.record_find_my_device_attempt();
        self.message_sender.send_ring_device_request(ringing);
    }

    fn get_phone_ringing_status(&self) -> Status {
        self.phone_ringing_status.get()
    }

    fn set_phone_ringing_status_internal(&self, status: Status) {
        if self.phone_ringing_status.get() == status {
            return;
        }
        self.phone_ringing_status.set(status);
        self.notify_phone_ringing_state_changed();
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
        fn on_phone_ringing_state_changed(&self) {
            self.num_calls.set(self.num_calls.get() + 1);
        }
    }

    struct Fixture {
        message_sender: Rc<FakeMessageSender>,
        recorder: Rc<FakeUserActionRecorder>,
        observer: Rc<FakeObserver>,
        controller: FindMyDeviceControllerImpl,
    }

    fn fixture() -> Fixture {
        let message_sender = Rc::new(FakeMessageSender::default());
        let recorder = Rc::new(FakeUserActionRecorder::default());
        let controller = FindMyDeviceControllerImpl::new(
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
    fn ringing_state_changes() {
        let f = fixture();
        let c = &f.controller;
        assert_eq!(Status::RingingOff, c.get_phone_ringing_status());
        c.set_phone_ringing_status_internal(Status::RingingOn);
        assert_eq!(Status::RingingOn, c.get_phone_ringing_status());
        assert_eq!(1, f.observer.num_calls.get());
        c.set_phone_ringing_status_internal(Status::RingingNotAvailable);
        assert_eq!(Status::RingingNotAvailable, c.get_phone_ringing_status());
        assert_eq!(2, f.observer.num_calls.get());
        c.set_phone_ringing_status_internal(Status::RingingOff);
        assert_eq!(Status::RingingOff, c.get_phone_ringing_status());
        assert_eq!(3, f.observer.num_calls.get());
        // The current value is set again: observers are not notified.
        c.set_phone_ringing_status_internal(Status::RingingOff);
        assert_eq!(Status::RingingOff, c.get_phone_ringing_status());
        assert_eq!(3, f.observer.num_calls.get());
    }

    #[test]
    fn request_new_ring_status() {
        let f = fixture();
        let c = &f.controller;
        c.request_new_phone_ringing_state(true);
        assert_eq!(1, f.recorder.num_find_my_device_attempts());
        assert_eq!(1, f.message_sender.ring_device_request_call_count());
        assert!(f.message_sender.recent_ring_device_request());
        // Change the status to "not available".
        c.set_phone_ringing_status_internal(Status::RingingNotAvailable);
        assert_eq!(Status::RingingNotAvailable, c.get_phone_ringing_status());
        // The request fails, since ringing is not available.
        c.request_new_phone_ringing_state(true);
        assert_eq!(1, f.recorder.num_find_my_device_attempts());
        assert_eq!(1, f.message_sender.ring_device_request_call_count());
        // Change out of "not available".
        c.set_phone_ringing_status_internal(Status::RingingOn);
        assert_eq!(Status::RingingOn, c.get_phone_ringing_status());
        c.request_new_phone_ringing_state(false);
        assert_eq!(2, f.recorder.num_find_my_device_attempts());
        assert_eq!(2, f.message_sender.ring_device_request_call_count());
        assert!(!f.message_sender.recent_ring_device_request());
    }
}
