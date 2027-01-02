// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_device_activity_getter.{h,cc}`.
//!
//! The C++ class is a base class: the derived class implements
//! `OnAttemptStarted()` and calls `FinishAttemptSuccessfully()` or
//! `FinishAttemptWithError()`. Here the derived type implements
//! [`CryptAuthDeviceActivityGetter`] and keeps a
//! [`CryptAuthDeviceActivityGetterBase`], which holds the callbacks.

use chromeos_ash_s39::network_request_error::NetworkRequestError;
use chromium_mojom::chromeos::ash::services::device_sync::public::mojom::device_sync::DeviceActivityStatus;

/// `CryptAuthDeviceActivityGetter::DeviceActivityStatusResult`.
pub type DeviceActivityStatusResult = Vec<DeviceActivityStatus>;

/// `CryptAuthDeviceActivityGetter::GetDeviceActivityStatusAttemptFinishedCallback`.
pub type GetDeviceActivityStatusAttemptFinishedCallback =
    Box<dyn FnOnce(DeviceActivityStatusResult)>;

/// `CryptAuthDeviceActivityGetter::GetDeviceActivityStatusAttemptErrorCallback`.
pub type GetDeviceActivityStatusAttemptErrorCallback = Box<dyn FnOnce(NetworkRequestError)>;

/// The state that `CryptAuthDeviceActivityGetter` keeps for all of its derived
/// types.
#[derive(Default)]
pub struct CryptAuthDeviceActivityGetterBase {
    success_callback: Option<GetDeviceActivityStatusAttemptFinishedCallback>,
    error_callback: Option<GetDeviceActivityStatusAttemptErrorCallback>,
    was_get_device_activity_getter_called: bool,
}

impl CryptAuthDeviceActivityGetterBase {
    /// Creates the state of a getter that has not started.
    pub fn new() -> Self {
        Self::default()
    }

    /// `FinishAttemptSuccessfully()`: runs the success callback once.
    pub fn finish_attempt_successfully(
        &mut self,
        device_activity_status: DeviceActivityStatusResult,
    ) {
        debug_assert!(self.success_callback.is_some());
        if let Some(callback) = self.success_callback.take() {
            callback(device_activity_status);
        }
    }

    /// `FinishAttemptWithError()`: runs the error callback once.
    pub fn finish_attempt_with_error(&mut self, network_request_error: NetworkRequestError) {
        debug_assert!(self.error_callback.is_some());
        if let Some(callback) = self.error_callback.take() {
            callback(network_request_error);
        }
    }
}

/// `CryptAuthDeviceActivityGetter`: the GetDevicesActivityStatus portion of the
/// CryptAuth v2 DeviceSync flow.
pub trait CryptAuthDeviceActivityGetter {
    /// The state that this getter keeps for the callbacks.
    fn base(&self) -> &CryptAuthDeviceActivityGetterBase;

    /// The state that this getter keeps for the callbacks, for writing.
    fn base_mut(&mut self) -> &mut CryptAuthDeviceActivityGetterBase;

    /// `OnAttemptStarted()`: starts the attempt. The implementer reports its
    /// result with `self.base_mut()`.
    fn on_attempt_started(&mut self);

    /// `GetDevicesActivityStatus()`: retrieves the device activity status of the
    /// user. It can be called only once.
    fn get_devices_activity_status(
        &mut self,
        success_callback: GetDeviceActivityStatusAttemptFinishedCallback,
        error_callback: GetDeviceActivityStatusAttemptErrorCallback,
    ) {
        let base = self.base_mut();
        debug_assert!(!base.was_get_device_activity_getter_called);
        base.was_get_device_activity_getter_called = true;
        base.success_callback = Some(success_callback);
        base.error_callback = Some(error_callback);
        self.on_attempt_started();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[derive(Default)]
    struct FakeGetter {
        base: CryptAuthDeviceActivityGetterBase,
        fail_with: Option<NetworkRequestError>,
    }

    impl CryptAuthDeviceActivityGetter for FakeGetter {
        fn base(&self) -> &CryptAuthDeviceActivityGetterBase {
            &self.base
        }

        fn base_mut(&mut self) -> &mut CryptAuthDeviceActivityGetterBase {
            &mut self.base
        }

        fn on_attempt_started(&mut self) {
            match self.fail_with {
                Some(error) => self.base.finish_attempt_with_error(error),
                None => self
                    .base
                    .finish_attempt_successfully(vec![DeviceActivityStatus::default()]),
            }
        }
    }

    #[test]
    fn success_runs_success_callback_only() {
        let mut getter = FakeGetter::default();
        let successes = Rc::new(RefCell::new(0));
        let errors = Rc::new(RefCell::new(0));
        let successes_clone = successes.clone();
        let errors_clone = errors.clone();
        getter.get_devices_activity_status(
            Box::new(move |statuses| {
                assert_eq!(statuses.len(), 1);
                *successes_clone.borrow_mut() += 1;
            }),
            Box::new(move |_| *errors_clone.borrow_mut() += 1),
        );
        assert_eq!(*successes.borrow(), 1);
        assert_eq!(*errors.borrow(), 0);
    }

    #[test]
    fn failure_runs_error_callback_with_the_error() {
        let mut getter = FakeGetter {
            fail_with: Some(NetworkRequestError::Offline),
            ..Default::default()
        };
        let errors = Rc::new(RefCell::new(Vec::new()));
        let errors_clone = errors.clone();
        getter.get_devices_activity_status(
            Box::new(|_| panic!("the success callback must not run")),
            Box::new(move |error| errors_clone.borrow_mut().push(error)),
        );
        assert_eq!(*errors.borrow(), vec![NetworkRequestError::Offline]);
    }
}
