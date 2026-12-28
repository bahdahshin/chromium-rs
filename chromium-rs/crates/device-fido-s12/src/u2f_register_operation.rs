// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/u2f_register_operation.h` and `.cc`: the per-device
//! registration logic for U2F tokens. It iterates the key handles of the
//! exclude list with U2F signs, to see whether the device already holds one of
//! them, and then registers.
//!
//! The C++ class is a `DeviceOperation` owned by `MakeCredentialTask`. Here the
//! operation is an `Rc<RefCell<_>>` made by [`U2fRegisterOperation::new`], and
//! the device and the continuation callbacks hold a `Weak` reference, as the
//! C++ `WeakPtr` does.
//!
//! The C++ `TryWink` may run its callback at once. The continuation after a
//! wink is therefore posted to the task queue of the thread, so that the device
//! and the operation are not borrowed while it runs. The order of the device
//! commands does not change.
//!
//! Logging (`FIDO_LOG`) is left out.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_affiliations_s1::apdu_response::{ApduResponse, Status};
use crypto_s1::primitives::Primitives;
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::fido_constants::{CtapDeviceResponseCode, U2F_RETRY_DELAY};
use device_fido_s11::u2f_command_constructor::{
    convert_to_u2f_register_command, convert_to_u2f_sign_command_with_bogus_challenge,
    is_convertible_to_u2f_register_command,
};
use device_fido_s6::authenticator_make_credential_response::AuthenticatorMakeCredentialResponse;
use device_fido_s7::ctap_make_credential_request::CtapMakeCredentialRequest;
use device_fido_s8::device_operation::{
    current_default, DeviceOperation, DeviceResponseCallback, GenericDeviceOperation,
};
use device_fido_s8::fido_device::FidoDevice;

/// `U2fRegisterOperation`: registers with one U2F token, after checking that
/// the token does not hold one of the credentials of the exclude list.
pub struct U2fRegisterOperation<K, L: KeyLibrary> {
    base: DeviceOperation<CtapMakeCredentialRequest<K>, AuthenticatorMakeCredentialResponse>,
    lib: Rc<L>,
    primitives: Rc<dyn Primitives>,
    weak_self: Weak<RefCell<Self>>,
    current_key_handle_index: usize,
    canceled: bool,
    // probing_alternative_rp_id_ is true if |app_id| is set in |request()| and
    // thus the exclude list is being probed a second time with the alternative RP
    // ID.
    probing_alternative_rp_id: bool,
}

impl<K, L> U2fRegisterOperation<K, L>
where
    K: Clone + 'static,
    L: KeyLibrary + 'static,
{
    /// `U2fRegisterOperation(FidoDevice*, request, callback)`. `lib` and
    /// `primitives` are the key library and the hash primitives that the C++
    /// code takes from globals.
    pub fn new(
        device: Rc<RefCell<dyn FidoDevice>>,
        lib: Rc<L>,
        primitives: Rc<dyn Primitives>,
        request: CtapMakeCredentialRequest<K>,
        callback: DeviceResponseCallback<AuthenticatorMakeCredentialResponse>,
    ) -> Rc<RefCell<Self>> {
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                base: DeviceOperation::new(device, request, callback),
                lib,
                primitives,
                weak_self: weak.clone(),
                current_key_handle_index: 0,
                canceled: false,
                probing_alternative_rp_id: false,
            })
        })
    }

    /// `Start()`.
    pub fn start(&mut self) {
        debug_assert!(is_convertible_to_u2f_register_command(self.base.request()));

        if !self.base.request().exclude_list.is_empty() {
            // First try signing with the excluded credentials to see whether this
            // device should be excluded.
            self.wink_and_try_sign();
        } else {
            self.wink_and_try_registration();
        }
    }

    /// `Cancel()`: the callback is not run after this.
    pub fn cancel(&mut self) {
        self.canceled = true;
    }

    /// `WinkAndTrySign()`.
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

    /// `TrySign()`: sends a U2F sign for the current key handle.
    fn try_sign(this: &Rc<RefCell<Self>>) {
        let (sign_command, weak) = {
            let operation = this.borrow();
            let key_handle = operation.excluded_key_handle();
            let sign_command = if operation.probing_alternative_rp_id {
                let mut sign_request = operation.base.request().clone();
                sign_request.rp.id = sign_request.app_id_exclude.clone().unwrap_or_default();
                convert_to_u2f_sign_command_with_bogus_challenge(
                    operation.primitives.as_ref(),
                    &sign_request,
                    key_handle,
                )
            } else {
                convert_to_u2f_sign_command_with_bogus_challenge(
                    operation.primitives.as_ref(),
                    operation.base.request(),
                    key_handle,
                )
            };
            (sign_command, operation.weak_self.clone())
        };

        // The device may answer inside `dispatch_u2f_command`, while this
        // operation is borrowed. The answer is handled on a later task.
        let callback = Box::new(move |device_response: Option<Vec<u8>>| {
            current_default().post(move || {
                if let Some(operation) = weak.upgrade() {
                    Self::on_check_for_excluded_key_handle(&operation, device_response);
                }
            });
        });
        this.borrow_mut()
            .base
            .dispatch_u2f_command(sign_command, callback);
    }

    /// `OnCheckForExcludedKeyHandle()`: the response to a sign for an excluded
    /// key handle.
    fn on_check_for_excluded_key_handle(
        this: &Rc<RefCell<Self>>,
        device_response: Option<Vec<u8>>,
    ) {
        let mut operation = this.borrow_mut();
        if operation.canceled {
            return;
        }

        let mut result = Status::SW_WRONG_DATA;
        if let Some(device_response) = device_response {
            if let Some(apdu_response) = ApduResponse::create_from_message(&device_response) {
                result = apdu_response.status();
            }
        }

        // Older U2F devices may respond with the length of the input as an error
        // response if the length is unexpected.
        if result == Status::from_bits(operation.excluded_key_handle().len() as u16) {
            result = Status::SW_WRONG_LENGTH;
        }

        if result == Status::SW_NO_ERROR {
            // Duplicate registration found. The device has already collected
            // user-presence.
            let callback = operation.base.take_callback();
            drop(operation);
            if let Some(callback) = callback {
                callback(CtapDeviceResponseCode::Ctap2ErrCredentialExcluded, None);
            }
        } else if result == Status::SW_CONDITIONS_NOT_SATISFIED {
            // Duplicate registration found. Waiting for user touch.
            let weak = operation.weak_self.clone();
            current_default().post_delayed(U2F_RETRY_DELAY, move || {
                if let Some(operation) = weak.upgrade() {
                    operation.borrow_mut().wink_and_try_sign();
                }
            });
        } else if result == Status::SW_WRONG_DATA || result == Status::SW_WRONG_LENGTH {
            // Continue to iterate through the provided key handles in the exclude
            // list to check for already registered keys.
            operation.current_key_handle_index += 1;
            if operation.current_key_handle_index == operation.base.request().exclude_list.len()
                && !operation.probing_alternative_rp_id
                && operation.base.request().app_id_exclude.is_some()
            {
                // All elements of |request().exclude_list| have been tested, but
                // there's a second AppID so they need to be tested again.
                operation.probing_alternative_rp_id = true;
                operation.current_key_handle_index = 0;
            }
            if operation.current_key_handle_index < operation.base.request().exclude_list.len() {
                operation.wink_and_try_sign();
            } else {
                // Reached the end of exclude list with no duplicate credential.
                // Proceed with registration.
                operation.wink_and_try_registration();
            }
        } else {
            // Some sort of failure occurred. Silently drop device request.
            let callback = operation.base.take_callback();
            drop(operation);
            if let Some(callback) = callback {
                callback(CtapDeviceResponseCode::Ctap2ErrOther, None);
            }
        }
    }

    /// `WinkAndTryRegistration()`.
    fn wink_and_try_registration(&mut self) {
        let weak = self.weak_self.clone();
        let device = self.base.device();
        device.borrow_mut().try_wink(Box::new(move || {
            current_default().post(move || {
                if let Some(operation) = weak.upgrade() {
                    Self::try_registration(&operation);
                }
            });
        }));
    }

    /// `TryRegistration()`: sends the U2F register command.
    fn try_registration(this: &Rc<RefCell<Self>>) {
        let (command, weak) = {
            let operation = this.borrow();
            (
                convert_to_u2f_register_command(
                    operation.primitives.as_ref(),
                    operation.base.request(),
                ),
                operation.weak_self.clone(),
            )
        };
        // As above, the answer is handled on a later task.
        let callback = Box::new(move |device_response: Option<Vec<u8>>| {
            current_default().post(move || {
                if let Some(operation) = weak.upgrade() {
                    Self::on_register_response_received(&operation, device_response);
                }
            });
        });
        this.borrow_mut()
            .base
            .dispatch_u2f_command(command, callback);
    }

    /// `OnRegisterResponseReceived()`.
    fn on_register_response_received(this: &Rc<RefCell<Self>>, device_response: Option<Vec<u8>>) {
        let mut operation = this.borrow_mut();
        if operation.canceled {
            return;
        }

        let mut result = Status::SW_WRONG_DATA;
        let apdu_response =
            device_response.and_then(|bytes| ApduResponse::create_from_message(&bytes));
        if let Some(apdu_response) = &apdu_response {
            result = apdu_response.status();
        }

        if result == Status::SW_NO_ERROR {
            let Some(apdu_response) = apdu_response else {
                return;
            };
            let transport = operation.base.device().borrow().device_transport();
            let rp_id_hash = crypto_s1::hash::sha256(
                operation.primitives.as_ref(),
                operation.base.request().rp.id.as_bytes(),
            );
            let response = AuthenticatorMakeCredentialResponse::create_from_u2f_register_response(
                operation.lib.as_ref(),
                Some(transport),
                &rp_id_hash,
                apdu_response.data(),
            );
            let callback = operation.base.take_callback();
            drop(operation);
            if let Some(callback) = callback {
                callback(CtapDeviceResponseCode::Success, response);
            }
        } else if result == Status::SW_CONDITIONS_NOT_SATISFIED {
            // Waiting for user touch, retry after delay.
            let weak = operation.weak_self.clone();
            current_default().post_delayed(U2F_RETRY_DELAY, move || {
                if let Some(operation) = weak.upgrade() {
                    operation.borrow_mut().wink_and_try_registration();
                }
            });
        } else {
            // An error has occurred, quit trying this device.
            let callback = operation.base.take_callback();
            drop(operation);
            if let Some(callback) = callback {
                callback(CtapDeviceResponseCode::Ctap2ErrOther, None);
            }
        }
    }

    /// `excluded_key_handle()`: the key handle at the current index of the
    /// exclude list.
    fn excluded_key_handle(&self) -> &[u8] {
        let index = self.current_key_handle_index;
        debug_assert!(index < self.base.request().exclude_list.len());
        self.base
            .request()
            .exclude_list
            .get(index)
            .map_or(&[][..], |descriptor| descriptor.id.as_slice())
    }
}

impl<K, L> GenericDeviceOperation for U2fRegisterOperation<K, L>
where
    K: Clone + 'static,
    L: KeyLibrary + 'static,
{
    fn start(&mut self) {
        U2fRegisterOperation::start(self);
    }

    fn cancel(&mut self) {
        U2fRegisterOperation::cancel(self);
    }
}

#[cfg(test)]
mod tests;
