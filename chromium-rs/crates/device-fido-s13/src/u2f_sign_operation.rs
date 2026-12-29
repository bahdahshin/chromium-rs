// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/u2f_sign_operation.h` and `device/fido/u2f_sign_operation.cc`.
//!
//! [`U2fSignOperation`] performs a CTAP2 getAssertion on a U2F token, as a U2F
//! sign. With an empty allow list it sends a bogus registration instead, to
//! make the token blink and to find out whether the user is present.
//!
//! The C++ code takes the key library, the hash primitives and the UMA
//! histograms from the process. Here they are parameters of
//! [`U2fSignOperation::new`]. The histogram is recorded in the [`Histograms`]
//! that the caller passes.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use components_affiliations_s1::apdu_response::{ApduResponse, Status};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::fido_constants::{
    ApplicationParameterType, CtapDeviceResponseCode, U2F_RETRY_DELAY,
};
use device_fido_s11::u2f_command_constructor::{
    construct_bogus_u2f_registration_command, convert_to_u2f_sign_command,
};
use device_fido_s4::authenticator_get_assertion_response::AuthenticatorGetAssertionResponse;
use device_fido_s6::ctap_get_assertion_request::CtapGetAssertionRequest;
use device_fido_s8::device_operation::{
    current_default, DeviceOperation, DeviceResponseCallback, GenericDeviceOperation,
};
use device_fido_s8::fido_device::DeviceCallback;

/// The name of the histogram of [`log_u2f_sign_operation_result`].
pub const U2F_SIGN_OPERATION_HISTOGRAM: &str = "WebAuthentication.U2fSignOperation";

/// `U2fSignOperationResult`: how a U2F sign operation ended. The values are
/// recorded in a histogram, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum U2fSignOperationResult {
    Success = 0,
    Cancelled = 1,
    NoCredentials = 2,
    FatalError = 3,
    LowLevelErrorThenSuccess = 4,
    LowLevelErrorThenCancelled = 5,
    LowLevelErrorThenNoCredentials = 6,
    LowLevelErrorThenFatalError = 7,
}

/// `LogU2fSignOperationResult`: records `result` in the histogram
/// [`U2F_SIGN_OPERATION_HISTOGRAM`] of `histograms`.
pub fn log_u2f_sign_operation_result(histograms: &Histograms, result: U2fSignOperationResult) {
    histograms.record(U2F_SIGN_OPERATION_HISTOGRAM, result as i64);
}

/// What the operation reports to its callback: the code, and the response.
type Report = (
    CtapDeviceResponseCode,
    Option<AuthenticatorGetAssertionResponse>,
);

/// `U2fSignOperation`: a getAssertion on one U2F token.
///
/// The operation is held in an `Rc<RefCell<_>>` made by [`U2fSignOperation::new`].
/// Its device answers are handled on later tasks, so the operation is not
/// borrowed while a device runs one of its callbacks.
pub struct U2fSignOperation<L: KeyLibrary> {
    base: DeviceOperation<CtapGetAssertionRequest, AuthenticatorGetAssertionResponse>,
    lib: Rc<L>,
    primitives: Rc<dyn Primitives>,
    histograms: Histograms,
    weak_self: Weak<RefCell<Self>>,
    current_key_handle_index: usize,
    // app_param_type_ identifies whether we're currently trying the RP ID (the
    // primary value) or an RP-provided U2F AppID.
    app_param_type: ApplicationParameterType,
    canceled: bool,
    failed_and_retried: bool,
}

impl<L: KeyLibrary + 'static> U2fSignOperation<L> {
    /// `U2fSignOperation(FidoDevice*, request, callback)`.
    pub fn new(
        device: Rc<RefCell<dyn device_fido_s8::fido_device::FidoDevice>>,
        lib: Rc<L>,
        primitives: Rc<dyn Primitives>,
        histograms: Histograms,
        request: CtapGetAssertionRequest,
        callback: DeviceResponseCallback<AuthenticatorGetAssertionResponse>,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                base: DeviceOperation::new(device, request, callback),
                lib,
                primitives,
                histograms,
                weak_self: weak.clone(),
                current_key_handle_index: 0,
                app_param_type: ApplicationParameterType::Primary,
                canceled: false,
                failed_and_retried: false,
            })
        })
    }

    /// `key_handle()`: the key handle of the allow list at the current index.
    fn key_handle(&self) -> &[u8] {
        let key_handle = self
            .base
            .request()
            .allow_list
            .get(self.current_key_handle_index);
        debug_assert!(key_handle.is_some());
        key_handle.map_or(&[][..], |descriptor| descriptor.id.as_slice())
    }

    /// `WinkAndTrySign()`: makes the token blink, then sends the sign command.
    fn wink_and_try_sign(&mut self) {
        let weak = self.weak_self.clone();
        let device = self.base.device();
        device.borrow_mut().try_wink(Box::new(move || {
            current_default().post(move || {
                if let Some(operation) = weak.upgrade() {
                    Self::try_sign(&operation);
                }
            });
        }));
    }

    /// `TrySign()`: sends the U2F sign command for the current key handle.
    fn try_sign(this: &Rc<RefCell<Self>>) {
        let mut operation = this.borrow_mut();
        let command = convert_to_u2f_sign_command(
            operation.primitives.as_ref(),
            operation.base.request(),
            operation.app_param_type,
            operation.key_handle(),
        );
        let weak = operation.weak_self.clone();
        // The device may answer inside `dispatch_u2f_command`, while this
        // operation is borrowed. The answer is handled on a later task.
        let callback: DeviceCallback = Box::new(move |device_response| {
            current_default().post(move || {
                if let Some(operation) = weak.upgrade() {
                    Self::on_sign_response_received(&operation, device_response);
                }
            });
        });
        operation.base.dispatch_u2f_command(command, callback);
    }

    /// `OnSignResponseReceived()`: the response to a U2F sign command.
    fn on_sign_response_received(this: &Rc<RefCell<Self>>, device_response: Option<Vec<u8>>) {
        let report = this.borrow_mut().handle_sign_response(device_response);
        Self::report(this, report);
    }

    /// Runs the callback with `report`, if there is one. The operation is not
    /// borrowed while the callback runs.
    fn report(this: &Rc<RefCell<Self>>, report: Option<Report>) {
        if let Some((code, response)) = report {
            let callback = this.borrow_mut().base.take_callback();
            if let Some(callback) = callback {
                callback(code, response);
            }
        }
    }

    /// The part of `OnSignResponseReceived()` that does not run the callback.
    /// It returns what the callback must receive, if anything.
    fn handle_sign_response(&mut self, device_response: Option<Vec<u8>>) -> Option<Report> {
        if self.canceled {
            return None;
        }

        let mut result = Status::SW_WRONG_DATA;
        let apdu_response = match device_response {
            Some(device_response) => ApduResponse::create_from_message(&device_response),
            None => {
                // The device gave no response. Retry after a delay.
                self.failed_and_retried = true;
                let weak = self.weak_self.clone();
                current_default().post_delayed(U2F_RETRY_DELAY, move || {
                    if let Some(operation) = weak.upgrade() {
                        operation.borrow_mut().wink_and_try_sign();
                    }
                });
                return None;
            }
        };
        if let Some(response) = &apdu_response {
            result = response.status();
        }

        // Older U2F devices may respond with the length of the input as an error
        // response if the length is unexpected.
        if result == Status::from_bits(self.key_handle().len() as u16) {
            result = Status::SW_WRONG_LENGTH;
        }

        if result == Status::SW_NO_ERROR {
            return self.handle_signed(apdu_response);
        }

        if result == Status::SW_WRONG_DATA || result == Status::SW_WRONG_LENGTH {
            if self.app_param_type == ApplicationParameterType::Alternative {
                // |application_parameter_| failed, but there is also
                // the primary value to try.
                self.app_param_type = ApplicationParameterType::Primary;
                self.wink_and_try_sign();
            } else {
                self.current_key_handle_index += 1;
                if self.current_key_handle_index < self.base.request().allow_list.len() {
                    // Key is not for this device. Try signing with the next key.
                    if self
                        .base
                        .request()
                        .alternative_application_parameter
                        .is_some()
                    {
                        self.app_param_type = ApplicationParameterType::Alternative;
                    }
                    self.wink_and_try_sign();
                } else {
                    // No provided key was accepted by this device. Send registration
                    // (i.e. fake enroll) request to device.
                    self.try_fake_enrollment();
                }
            }
            return None;
        }

        if result == Status::SW_CONDITIONS_NOT_SATISFIED {
            // Waiting for user touch. Retry after 200 milliseconds delay.
            let weak = self.weak_self.clone();
            current_default().post_delayed(U2F_RETRY_DELAY, move || {
                if let Some(operation) = weak.upgrade() {
                    operation.borrow_mut().wink_and_try_sign();
                }
            });
            return None;
        }

        // Some sort of failure occurred. Abandon this device and move on.
        log_u2f_sign_operation_result(&self.histograms, self.failure_result());
        Some((CtapDeviceResponseCode::Ctap2ErrOther, None))
    }

    /// The `SW_NO_ERROR` case of `OnSignResponseReceived()`: the signature is
    /// turned into an assertion.
    fn handle_signed(&mut self, apdu_response: Option<ApduResponse>) -> Option<Report> {
        let Some(apdu_response) = apdu_response else {
            // A success status comes only with a response, so this does not happen.
            log_u2f_sign_operation_result(&self.histograms, self.failure_result());
            return Some((CtapDeviceResponseCode::Ctap2ErrOther, None));
        };
        let application_parameter = if self.app_param_type == ApplicationParameterType::Primary {
            sha256(
                self.primitives.as_ref(),
                self.base.request().rp_id.as_bytes(),
            )
        } else {
            self.base
                .request()
                .alternative_application_parameter
                .unwrap_or([0; 32])
        };
        let transport = self.base.device().borrow().device_transport();
        let sign_response = AuthenticatorGetAssertionResponse::create_from_u2f_sign_response(
            self.lib.as_ref(),
            &application_parameter,
            apdu_response.data(),
            self.key_handle(),
            Some(transport),
        );
        match sign_response {
            None => {
                log_u2f_sign_operation_result(&self.histograms, self.failure_result());
                Some((CtapDeviceResponseCode::Ctap2ErrOther, None))
            }
            Some(sign_response) => {
                let result = if self.failed_and_retried {
                    U2fSignOperationResult::LowLevelErrorThenSuccess
                } else {
                    U2fSignOperationResult::Success
                };
                log_u2f_sign_operation_result(&self.histograms, result);
                Some((CtapDeviceResponseCode::Success, Some(sign_response)))
            }
        }
    }

    /// The result to record for a failure that is not a cancellation. It is
    /// the fatal error, after a low-level error if there was one.
    fn failure_result(&self) -> U2fSignOperationResult {
        if self.failed_and_retried {
            U2fSignOperationResult::LowLevelErrorThenFatalError
        } else {
            U2fSignOperationResult::FatalError
        }
    }

    /// `WinkAndTryFakeEnrollment()`: makes the token blink, then sends the
    /// bogus registration.
    fn wink_and_try_fake_enrollment(&mut self) {
        let weak = self.weak_self.clone();
        let device = self.base.device();
        device.borrow_mut().try_wink(Box::new(move || {
            current_default().post(move || {
                if let Some(operation) = weak.upgrade() {
                    Self::try_fake_enrollment_shared(&operation);
                }
            });
        }));
    }

    /// `TryFakeEnrollment()`: sends a bogus registration command.
    fn try_fake_enrollment(&mut self) {
        let weak = self.weak_self.clone();
        let callback: DeviceCallback = Box::new(move |device_response| {
            current_default().post(move || {
                if let Some(operation) = weak.upgrade() {
                    Self::on_enrollment_response_received(&operation, device_response);
                }
            });
        });
        self.base
            .dispatch_u2f_command(Some(construct_bogus_u2f_registration_command()), callback);
    }

    /// `TryFakeEnrollment()` on a shared operation, for the retry of a wink.
    fn try_fake_enrollment_shared(this: &Rc<RefCell<Self>>) {
        this.borrow_mut().try_fake_enrollment();
    }

    /// `OnEnrollmentResponseReceived()`.
    fn on_enrollment_response_received(this: &Rc<RefCell<Self>>, device_response: Option<Vec<u8>>) {
        let report = this
            .borrow_mut()
            .handle_enrollment_response(device_response);
        Self::report(this, report);
    }

    /// The part of `OnEnrollmentResponseReceived()` that does not run the
    /// callback. The callback receives a code and no response.
    fn handle_enrollment_response(&mut self, device_response: Option<Vec<u8>>) -> Option<Report> {
        if self.canceled {
            return None;
        }

        let mut result = Status::SW_WRONG_DATA;
        if let Some(device_response) = device_response {
            if let Some(apdu_response) = ApduResponse::create_from_message(&device_response) {
                result = apdu_response.status();
            }
        }

        if result == Status::SW_NO_ERROR {
            let outcome = if self.failed_and_retried {
                U2fSignOperationResult::LowLevelErrorThenNoCredentials
            } else {
                U2fSignOperationResult::NoCredentials
            };
            log_u2f_sign_operation_result(&self.histograms, outcome);
            return Some((CtapDeviceResponseCode::Ctap2ErrNoCredentials, None));
        }

        if result == Status::SW_CONDITIONS_NOT_SATISFIED {
            // Waiting for user touch. Retry after 200 milliseconds delay.
            let weak = self.weak_self.clone();
            current_default().post_delayed(U2F_RETRY_DELAY, move || {
                if let Some(operation) = weak.upgrade() {
                    Self::try_fake_enrollment_shared(&operation);
                }
            });
            return None;
        }

        // Some sort of failure occurred. Abandon this device and move on.
        log_u2f_sign_operation_result(&self.histograms, self.failure_result());
        Some((CtapDeviceResponseCode::Ctap2ErrOther, None))
    }
}

impl<L: KeyLibrary + 'static> GenericDeviceOperation for U2fSignOperation<L> {
    /// `Start()`.
    fn start(&mut self) {
        if !self.base.request().allow_list.is_empty() {
            if self
                .base
                .request()
                .alternative_application_parameter
                .is_some()
            {
                // Try the alternative value first. This is because the U2F Zero
                // authenticator (at least) crashes if we try the wrong AppID first.
                self.app_param_type = ApplicationParameterType::Alternative;
            }
            self.wink_and_try_sign();
        } else {
            // In order to make U2F authenticators blink on sign request with an
            // empty allow list, we send fake enrollment to the device and error
            // out when the user has provided presence.
            self.wink_and_try_fake_enrollment();
        }
    }

    /// `Cancel()`: records the cancellation. The callback is not run after this.
    /// The request in progress is not cancelled on the device, as in the C++.
    fn cancel(&mut self) {
        log_u2f_sign_operation_result(
            &self.histograms,
            if self.failed_and_retried {
                U2fSignOperationResult::LowLevelErrorThenCancelled
            } else {
                U2fSignOperationResult::Cancelled
            },
        );
        self.canceled = true;
    }
}

#[cfg(test)]
mod tests;
