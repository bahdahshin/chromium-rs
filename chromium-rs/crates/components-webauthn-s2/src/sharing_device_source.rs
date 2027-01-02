// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sharing_message/sharing_device_source.{h,cc}`.
//!
//! The C++ class is a base class with pure virtual methods and a list of
//! callbacks. The list is [`SharingDeviceSourceBase`], which the implementor
//! holds and returns from [`SharingDeviceSource::base`]. The methods that the
//! C++ base class implements are default methods of the trait.

use components_sync_device_info_s1::device_info::SharingFeature;
use components_webauthn_s1::sharing_target_device_info::SharingTargetDeviceInfo;

/// The state that the C++ base class `SharingDeviceSource` keeps: the callbacks
/// that wait until the source is ready.
#[derive(Default)]
pub struct SharingDeviceSourceBase {
    /// The callbacks that run once the source is ready, in the order added.
    ready_callbacks: Vec<Box<dyn FnOnce()>>,
}

impl SharingDeviceSourceBase {
    /// Creates a base with no callbacks.
    pub fn new() -> Self {
        Self::default()
    }
}

/// `SharingDeviceSource`: a source of the devices that can be used for sharing.
pub trait SharingDeviceSource {
    /// The state of the base class.
    fn base(&mut self) -> &mut SharingDeviceSourceBase;

    /// Returns `true` if the source is ready. Before that, `get_all_devices`
    /// returns an empty list.
    fn is_ready(&mut self) -> bool;

    /// Returns the device with `guid`, or `None` if no device matches.
    fn get_device_by_guid(&mut self, guid: &str) -> Option<SharingTargetDeviceInfo>;

    /// Returns all device candidates for `required_feature`. The older devices
    /// are filtered out, and the devices are in a (not strictly) decreasing
    /// order of their last updated timestamp.
    fn get_device_candidates(
        &mut self,
        required_feature: SharingFeature,
    ) -> Vec<SharingTargetDeviceInfo>;

    /// Adds a callback that runs when the source is ready. If the source is
    /// already ready, the callback runs immediately.
    fn add_ready_callback(&mut self, callback: Box<dyn FnOnce()>) {
        self.base().ready_callbacks.push(callback);
        self.maybe_run_ready_callbacks();
    }

    /// Runs the ready callbacks if the source is ready, and removes them.
    /// The callbacks are taken out before they run, so a callback may add a new
    /// callback without a borrow conflict.
    fn maybe_run_ready_callbacks(&mut self) {
        if !self.is_ready() {
            return;
        }
        let callbacks = std::mem::take(&mut self.base().ready_callbacks);
        for callback in callbacks {
            callback();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;

    use super::*;

    /// A source whose `is_ready` answers come from a script. A call beyond the
    /// script fails the test, as an unmet `EXPECT_CALL` does.
    struct FakeSharingDeviceSource {
        base: SharingDeviceSourceBase,
        ready_answers: VecDeque<bool>,
    }

    impl FakeSharingDeviceSource {
        fn new(ready_answers: &[bool]) -> Self {
            Self {
                base: SharingDeviceSourceBase::new(),
                ready_answers: ready_answers.iter().copied().collect(),
            }
        }
    }

    impl SharingDeviceSource for FakeSharingDeviceSource {
        fn base(&mut self) -> &mut SharingDeviceSourceBase {
            &mut self.base
        }

        fn is_ready(&mut self) -> bool {
            self.ready_answers
                .pop_front()
                .expect("is_ready was called more often than expected")
        }

        fn get_device_by_guid(&mut self, _guid: &str) -> Option<SharingTargetDeviceInfo> {
            None
        }

        fn get_device_candidates(
            &mut self,
            _required_feature: SharingFeature,
        ) -> Vec<SharingTargetDeviceInfo> {
            Vec::new()
        }
    }

    #[test]
    fn runs_callback_immediately_if_ready() {
        let mut device_source = FakeSharingDeviceSource::new(&[true]);
        let did_run_callback = Rc::new(Cell::new(false));

        let flag = Rc::clone(&did_run_callback);
        device_source.add_ready_callback(Box::new(move || flag.set(true)));

        assert!(did_run_callback.get());
        assert!(device_source.ready_answers.is_empty());
    }

    #[test]
    fn runs_callback_after_is_ready() {
        let mut device_source = FakeSharingDeviceSource::new(&[false, true]);
        let did_run_callback = Rc::new(Cell::new(false));

        let flag = Rc::clone(&did_run_callback);
        device_source.add_ready_callback(Box::new(move || flag.set(true)));
        assert!(!did_run_callback.get());

        device_source.maybe_run_ready_callbacks();
        assert!(did_run_callback.get());
        assert!(device_source.ready_answers.is_empty());
    }

    #[test]
    fn callbacks_run_in_the_order_added() {
        let mut device_source = FakeSharingDeviceSource::new(&[false, false, true]);
        let order = Rc::new(RefCell::new(Vec::new()));

        for name in ["first", "second"] {
            let order = Rc::clone(&order);
            device_source.add_ready_callback(Box::new(move || order.borrow_mut().push(name)));
        }
        assert!(order.borrow().is_empty());

        device_source.maybe_run_ready_callbacks();
        assert_eq!(*order.borrow(), ["first", "second"]);
    }
}
