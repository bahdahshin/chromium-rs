// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/appid_exclude_probe_task.h` and
//! `device/fido/appid_exclude_probe_task.cc`.
//!
//! [`AppIdExcludeProbeTask`] sends CTAP2 getAssertion requests with `up=false`,
//! to find out whether the device recognises any credential ID of the
//! `excludeList` of a makeCredential request, when the RP ID is the AppID of
//! the `appidExclude` extension. The requests are silent: they ask for no
//! user presence.
//!
//! The C++ task takes the key library and the hash primitives from the process.
//! Here they are parameters of [`AppIdExcludeProbeTask::new`]: `lib` for the
//! response parser, and `primitives` for the hash of the request.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use components_cbor_s1::values::Value;
use crypto_s1::primitives::Primitives;
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::fido_constants::CtapDeviceResponseCode;
use device_fido_s1::fido_types::{ProtocolVersion, UserVerificationRequirement};
use device_fido_s12::make_credential_task::filter_and_batch_credential_descriptors;
use device_fido_s4::authenticator_get_assertion_response::AuthenticatorGetAssertionResponse;
use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
use device_fido_s6::ctap_get_assertion_request::CtapGetAssertionRequest;
use device_fido_s6::device_response_converter::read_ctap_get_assertion_response;
use device_fido_s7::ctap_make_credential_request::{
    CtapMakeCredentialRequest, MakeCredentialOptions,
};
use device_fido_s7::fido_authenticator::ExcludeAppIdCallback;
use device_fido_s8::ctap2_device_operation::{Ctap2DeviceOperation, DeviceResponseParser};
use device_fido_s8::device_operation::{
    current_default, DeviceResponseCallback, GenericDeviceOperation,
};
use device_fido_s8::fido_device::{is_status_for_unrecognised_credential_id, FidoDevice};
use device_fido_s8::fido_task::{post_start_task, FidoTask, FidoTaskBase};

/// `AppIdExcludeProbeTask`: probes a device for the credential IDs of the
/// `excludeList` of a makeCredential request, under the AppID.
///
/// The task is held in an `Rc<RefCell<_>>` made by [`AppIdExcludeProbeTask::new`].
pub struct AppIdExcludeProbeTask<K, L: KeyLibrary> {
    base: FidoTaskBase,
    lib: Rc<L>,
    primitives: Rc<dyn Primitives>,
    request: CtapMakeCredentialRequest<K>,
    options: MakeCredentialOptions,
    /// `callback_`. The C++ moves it out when the task reports.
    callback: Option<ExcludeAppIdCallback>,
    canceled: bool,
    exclude_list_batches: Vec<Vec<PublicKeyCredentialDescriptor>>,
    current_exclude_list_batch: usize,
    silent_sign_operation: Option<Rc<RefCell<dyn GenericDeviceOperation>>>,
    weak_self: Weak<RefCell<Self>>,
}

impl<K, L> AppIdExcludeProbeTask<K, L>
where
    K: 'static,
    L: KeyLibrary + 'static,
{
    /// `AppIdExcludeProbeTask(device, request, options, callback)`. The C++
    /// `FidoTask` constructor posts `StartTask`, and so does this one.
    ///
    /// The callback receives `(Success, None)` when no credential ID of the
    /// list is recognised, `(Ctap2ErrCredentialExcluded, None)` when one is,
    /// and `(Ctap2ErrOther, None)` when the device gives an unexpected error.
    /// The C++ `std::optional<bool>` is always `None` in this port.
    pub fn new(
        device: Rc<RefCell<dyn FidoDevice>>,
        request: CtapMakeCredentialRequest<K>,
        options: MakeCredentialOptions,
        callback: ExcludeAppIdCallback,
        lib: Rc<L>,
        primitives: Rc<dyn Primitives>,
    ) -> Rc<RefCell<Self>> {
        let task = Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                base: FidoTaskBase::new(device),
                lib,
                primitives,
                request,
                options,
                callback: Some(callback),
                canceled: false,
                exclude_list_batches: Vec::new(),
                current_exclude_list_batch: 0,
                silent_sign_operation: None,
                weak_self: weak.clone(),
            })
        });
        post_start_task(&task);
        task
    }

    /// The options that the task was given. The C++ member `options_` is kept
    /// for the same lifetime, and nothing in the C++ reads it.
    pub fn options(&self) -> &MakeCredentialOptions {
        &self.options
    }

    /// Takes the callback out and runs it. The C++ `std::move(callback_).Run`.
    fn report(&mut self, code: CtapDeviceResponseCode, recognised: Option<bool>) {
        if let Some(callback) = self.callback.take() {
            callback(code, recognised);
        }
    }

    /// `NextSilentSignOperation()`: sends the next batch of the exclude list.
    fn next_silent_sign_operation(&mut self) {
        debug_assert!(self.current_exclude_list_batch < self.exclude_list_batches.len());
        let Some(app_id) = self.request.app_id_exclude.clone() else {
            // The task starts only with an AppID, so this does not happen.
            self.report(CtapDeviceResponseCode::Ctap2ErrOther, None);
            return;
        };
        let mut request =
            CtapGetAssertionRequest::new(self.primitives.as_ref(), app_id, String::new());
        request.allow_list = self
            .exclude_list_batches
            .get(self.current_exclude_list_batch)
            .cloned()
            .unwrap_or_default();
        request.user_presence_required = false;
        request.user_verification = UserVerificationRequirement::Discouraged;

        // The device answers later, so the response is handled on a later task.
        // The task may be borrowed by the caller while the operation starts.
        let weak = self.weak_self.clone();
        let callback: DeviceResponseCallback<AuthenticatorGetAssertionResponse> =
            Box::new(move |code, response| {
                current_default().post(move || {
                    if let Some(task) = weak.upgrade() {
                        task.borrow_mut()
                            .handle_response_to_silent_sign_request(code, response);
                    }
                });
            });

        let lib = Rc::clone(&self.lib);
        let transport = self.base.device().borrow().device_transport();
        let parser: DeviceResponseParser<AuthenticatorGetAssertionResponse> =
            Box::new(move |cbor: Option<&Value>| {
                read_ctap_get_assertion_response(lib.as_ref(), transport, cbor)
            });

        let operation: Rc<RefCell<dyn GenericDeviceOperation>> =
            Ctap2DeviceOperation::new(self.base.device(), request, callback, parser, None);
        self.silent_sign_operation = Some(Rc::clone(&operation));
        operation.borrow_mut().start();
    }

    /// `HandleResponseToSilentSignRequest()`.
    fn handle_response_to_silent_sign_request(
        &mut self,
        response_code: CtapDeviceResponseCode,
        _response_data: Option<AuthenticatorGetAssertionResponse>,
    ) {
        self.silent_sign_operation = None;

        if self.canceled {
            return;
        }

        if response_code == CtapDeviceResponseCode::Success {
            // The authenticator recognized a credential from previous exclude
            // list batch.
            self.report(CtapDeviceResponseCode::Ctap2ErrCredentialExcluded, None);
            return;
        }

        if !is_status_for_unrecognised_credential_id(response_code) {
            // The authenticator returned an unexpected error.
            self.report(CtapDeviceResponseCode::Ctap2ErrOther, None);
            return;
        }

        // The authenticator didn't recognize any credential from the previous
        // exclude list batch. Try the next batch, if there is one.
        self.current_exclude_list_batch += 1;

        if self.current_exclude_list_batch == self.exclude_list_batches.len() {
            // All done.
            self.report(CtapDeviceResponseCode::Success, None);
            return;
        }

        self.next_silent_sign_operation();
    }
}

impl<K, L> FidoTask for AppIdExcludeProbeTask<K, L>
where
    K: 'static,
    L: KeyLibrary + 'static,
{
    /// `Cancel()`: marks the task as canceled, and cancels the silent request
    /// in progress, if any. The callback is not run after this.
    fn cancel(&mut self) {
        self.canceled = true;
        if let Some(operation) = &self.silent_sign_operation {
            operation.borrow_mut().cancel();
        }
    }

    /// `StartTask()`. The batches of the exclude list are made here, and the
    /// callback runs at once if there is nothing to probe.
    fn start_task(&mut self) {
        debug_assert!(self.request.app_id_exclude.is_some());
        let device = self.base.device();
        debug_assert_eq!(device.borrow().supported_protocol(), ProtocolVersion::Ctap2);
        debug_assert!(!device.borrow().no_silent_requests());

        // Most authenticators can only process excludeList parameters up to a
        // certain size. Batch the list into chunks according to what the device
        // can handle and filter out IDs that are too large to originate from
        // this device.
        self.exclude_list_batches = {
            let device = device.borrow();
            filter_and_batch_credential_descriptors(&self.request.exclude_list, &*device)
        };
        debug_assert!(!self.exclude_list_batches.is_empty());

        if self.exclude_list_batches.len() == 1
            && self.exclude_list_batches.first().is_some_and(Vec::is_empty)
        {
            // None of the credential IDs are candidates for this device.
            self.report(CtapDeviceResponseCode::Success, None);
            return;
        }

        self.next_silent_sign_operation();
    }

    fn device(&self) -> Rc<RefCell<dyn FidoDevice>> {
        self.base.device()
    }
}
