// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/get_assertion_task.h` and
//! `device/fido/get_assertion_task.cc`.
//!
//! [`GetAssertionTask`] performs one sign operation on a CTAP 1.0 or CTAP 2.0
//! authenticator. It batches the allow list, probes the credentials silently,
//! reads further assertions, handles the `hmac-secret` and PRF extensions and
//! falls back to U2F for an App ID.
//!
//! The C++ task takes its key library, hash primitives, PIN environment,
//! feature list and histograms from the process or from its caller. Here they
//! are in [`GetAssertionEnv`], which the caller passes to
//! [`GetAssertionTask::new`].
//!
//! The C++ task logs the reason of a failure. The Rust port has no logging, so
//! [`GetAssertionTask::log_and_fail`] reports only the failure.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use components_cbor_s1::values::Value;
use crypto_s1::primitives::Primitives;
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::features::WEBAUTHN_OMIT_EXTENSIONS_IN_SILENT_GET_ASSERTION;
use device_fido_s1::fido_constants::{
    CtapDeviceResponseCode, CtapRequestCommand, EXTENSION_HMAC_SECRET,
};
use device_fido_s1::fido_types::{ProtocolVersion, UserVerificationRequirement};
use device_fido_s12::make_credential_task::{
    filter_and_batch_credential_descriptors, MakeCredentialTask,
};
use device_fido_s3::pin::{HmacSecretRequest, PinEnvironment};
use device_fido_s4::authenticator_get_assertion_response::AuthenticatorGetAssertionResponse;
use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
use device_fido_s5::prf_input::PrfInput;
use device_fido_s6::authenticator_make_credential_response::AuthenticatorMakeCredentialResponse;
use device_fido_s6::ctap_get_assertion_request::{
    as_ctap_next_request_value_pair, CtapGetAssertionOptions, CtapGetAssertionRequest,
    CtapGetNextAssertionRequest,
};
use device_fido_s6::ctap_request_common::HmacSecret;
use device_fido_s6::device_response_converter::{
    read_ctap_get_assertion_response, read_ctap_make_credential_response, CborPathPredicate,
};
use device_fido_s7::ctap_make_credential_request::CtapMakeCredentialRequest;
use device_fido_s8::ctap2_device_operation::{
    AsCtapRequestValuePair, Ctap2DeviceOperation, DeviceResponseParser,
};
use device_fido_s8::device_operation::{
    current_default, DeviceResponseCallback, GenericDeviceOperation,
};
use device_fido_s8::fido_device::FidoDevice;
use device_fido_s8::fido_task::{post_start_task, FidoTask, FidoTaskBase};

use crate::u2f_sign_operation::U2fSignOperation;

/// `GetAssertionTask::GetAssertionTaskCallback`: the result code, and the
/// assertions that the task collected.
pub type GetAssertionTaskCallback =
    Box<dyn FnOnce(CtapDeviceResponseCode, Vec<AuthenticatorGetAssertionResponse>)>;

/// What the task needs from its environment.
pub struct GetAssertionEnv<K, L: KeyLibrary> {
    /// The key library, for the parsers.
    pub lib: Rc<L>,
    /// The hash primitives, for the requests.
    pub primitives: Rc<dyn Primitives>,
    /// The PIN/UV Auth environment, for the HMAC-secret request.
    pub pin_env: Rc<dyn PinEnvironment<K>>,
    /// The feature list.
    pub features: Rc<FeatureList>,
    /// The histograms of the U2F sign operation.
    pub histograms: Histograms,
}

/// The request of `authenticatorGetNextAssertion`. The Rust type of the
/// request has no `AsCTAPRequestValuePair` in its crate, so this local type
/// carries it for [`Ctap2DeviceOperation`].
struct GetNextAssertion;

impl AsCtapRequestValuePair for GetNextAssertion {
    fn as_ctap_request_value_pair(&self) -> (CtapRequestCommand, Option<Value>) {
        as_ctap_next_request_value_pair(&CtapGetNextAssertionRequest)
    }
}

/// `GetAssertionTask`: one sign operation on one CTAP 1.0/2.0 authenticator.
///
/// The task is held in an `Rc<RefCell<_>>` made by [`GetAssertionTask::new`].
pub struct GetAssertionTask<K, L: KeyLibrary> {
    base: FidoTaskBase,
    env: GetAssertionEnv<K, L>,
    request: CtapGetAssertionRequest,
    options: CtapGetAssertionOptions<K>,
    allow_list_batches: Vec<Vec<PublicKeyCredentialDescriptor>>,
    current_allow_list_batch: usize,
    next_assertion_operation: Option<Rc<RefCell<dyn GenericDeviceOperation>>>,
    sign_operation: Option<Rc<RefCell<dyn GenericDeviceOperation>>>,
    dummy_register_operation: Option<Rc<RefCell<dyn GenericDeviceOperation>>>,
    /// `callback_`. The C++ moves it out when the task reports.
    callback: Option<GetAssertionTaskCallback>,
    hmac_secret_request: Option<Rc<HmacSecretRequest<K>>>,
    responses: Vec<AuthenticatorGetAssertionResponse>,
    canceled: bool,
    weak_self: Weak<RefCell<Self>>,
}

/// `StringFixupPredicate`: which fields of a getAssertion response may hold a
/// truncated UTF-8 string. Those are the `name` and `displayName` strings of
/// the `user` map, the key 4 of the response.
fn string_fixup_predicate(path: &[&Value]) -> bool {
    match path {
        [Value::Integer(4), Value::String(key)] => key == "name" || key == "displayName",
        _ => false,
    }
}

/// `MayFallbackToU2fWithAppIdExtension()`.
fn may_fallback_to_u2f_with_app_id_extension(
    device: &dyn FidoDevice,
    request: &CtapGetAssertionRequest,
) -> bool {
    let ctap2_device_supports_u2f = device
        .device_info()
        .is_some_and(|info| info.versions.contains(&ProtocolVersion::U2f));
    request.alternative_application_parameter.is_some()
        && ctap2_device_supports_u2f
        && !request.allow_list.is_empty()
}

/// `SetResponseCredential()`. If the allow list had one entry, the
/// authenticator may omit the credential in its response, and it is filled in.
/// Otherwise the credential must be in the allow list, unless the allow list
/// was empty. Returns false if the response does not fit the allow list.
fn set_response_credential(
    response: &mut AuthenticatorGetAssertionResponse,
    allow_list: &[PublicKeyCredentialDescriptor],
) -> bool {
    if let Some(credential) = &response.credential {
        return allow_list.is_empty()
            || allow_list
                .iter()
                .any(|descriptor| descriptor.id == credential.id);
    }
    match allow_list {
        [only] => {
            response.credential = Some(only.clone());
            true
        }
        _ => false,
    }
}

/// `HasCredentialSpecificPRFInputs()`: true if a PRF input names a credential.
fn has_credential_specific_prf_inputs(options: &CtapGetAssertionOptions<impl Clone>) -> bool {
    let num = options.prf_inputs.len();
    num > 1 || (num == 1 && options.prf_inputs[0].credential_id.is_some())
}

/// `GetDefaultPRFInput()`: the PRF input without a credential ID, if any.
fn get_default_prf_input(options: &CtapGetAssertionOptions<impl Clone>) -> Option<&PrfInput> {
    match options.prf_inputs.first() {
        Some(input) if input.credential_id.is_none() => Some(input),
        _ => None,
    }
}

/// `GetPRFInputForCredential()`: the PRF input of the credential `id`, or else
/// the default PRF input.
fn get_prf_input_for_credential<'a, K: Clone>(
    options: &'a CtapGetAssertionOptions<K>,
    id: &[u8],
) -> Option<&'a PrfInput> {
    options
        .prf_inputs
        .iter()
        .find(|input| input.credential_id.as_deref() == Some(id))
        .or_else(|| get_default_prf_input(options))
}

/// A callback of a device operation that runs `handle` on the task, on a later
/// task. Nothing runs if the task has been dropped.
fn task_callback<K, L, R, F>(
    weak: Weak<RefCell<GetAssertionTask<K, L>>>,
    handle: F,
) -> DeviceResponseCallback<R>
where
    K: Clone + 'static,
    L: KeyLibrary + 'static,
    R: 'static,
    F: FnOnce(&mut GetAssertionTask<K, L>, CtapDeviceResponseCode, Option<R>) + 'static,
{
    Box::new(move |code, response| {
        current_default().post(move || {
            if let Some(task) = weak.upgrade() {
                handle(&mut task.borrow_mut(), code, response);
            }
        });
    })
}

/// The parser of a getAssertion response, with the transport of the device.
fn assertion_parser<L: KeyLibrary + 'static>(
    lib: Rc<L>,
    transport: device_fido_s1::fido_transport_protocol::FidoTransportProtocol,
) -> DeviceResponseParser<AuthenticatorGetAssertionResponse> {
    Box::new(move |cbor: Option<&Value>| {
        read_ctap_get_assertion_response(lib.as_ref(), transport, cbor)
    })
}

/// The parser of a makeCredential response, with the transport of the device.
fn make_credential_parser<L: KeyLibrary + 'static>(
    lib: Rc<L>,
    transport: device_fido_s1::fido_transport_protocol::FidoTransportProtocol,
) -> DeviceResponseParser<AuthenticatorMakeCredentialResponse> {
    Box::new(move |cbor: Option<&Value>| {
        read_ctap_make_credential_response(lib.as_ref(), transport, cbor)
    })
}

impl<K, L> GetAssertionTask<K, L>
where
    K: Clone + 'static,
    L: KeyLibrary + 'static,
{
    /// `GetAssertionTask::GetAssertionTask()`. The task starts on a later task.
    pub fn new(
        device: Rc<RefCell<dyn FidoDevice>>,
        env: GetAssertionEnv<K, L>,
        request: CtapGetAssertionRequest,
        options: CtapGetAssertionOptions<K>,
        callback: GetAssertionTaskCallback,
    ) -> Rc<RefCell<Self>> {
        // This code assumes that user-presence is requested in order to implement
        // possible U2F-fallback.
        debug_assert!(request.user_presence_required);
        // The UV parameter should have been made binary by this point because CTAP2
        // only takes a binary value.
        debug_assert_ne!(
            request.user_verification,
            UserVerificationRequirement::Preferred
        );
        let task = Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                base: FidoTaskBase::new(device),
                env,
                request,
                options,
                allow_list_batches: Vec::new(),
                current_allow_list_batch: 0,
                next_assertion_operation: None,
                sign_operation: None,
                dummy_register_operation: None,
                callback: Some(callback),
                hmac_secret_request: None,
                responses: Vec::new(),
                canceled: false,
                weak_self: weak.clone(),
            })
        });
        post_start_task(&task);
        task
    }

    /// `GetAssertion()`: a CTAP2 sign operation.
    fn get_assertion(&mut self) {
        let device = self.base.device();
        let transport = device.borrow().device_transport();

        if self.request.allow_list.is_empty() {
            let prf_input = get_default_prf_input(&self.options).cloned();
            let mut request = self.request.clone();
            if !self.set_prf_parameters(&mut request, prf_input) {
                self.report(CtapDeviceResponseCode::Ctap2ErrOther, Vec::new());
                return;
            }
            self.request = request;
            let allow_list = self.request.allow_list.clone();
            let callback = task_callback(self.weak_self.clone(), move |task, code, response| {
                task.handle_response(allow_list, code, response);
            });
            let operation = Ctap2DeviceOperation::new(
                device,
                self.request.clone(),
                callback,
                assertion_parser(Rc::clone(&self.env.lib), transport),
                Some(string_fixup_predicate as CborPathPredicate),
            );
            self.sign_operation = Some(operation.clone());
            operation.borrow_mut().start();
            return;
        }

        // Most authenticators can only process allowList parameters up to a certain
        // size. Batch the list into chunks according to what the device can handle
        // and filter out IDs that are too large to originate from this device.
        self.allow_list_batches =
            filter_and_batch_credential_descriptors(&self.request.allow_list, &*device.borrow());
        debug_assert!(!self.allow_list_batches.is_empty());

        // If filtering eliminated all entries from the allowList, just collect a
        // dummy touch, then fail the request.
        if self.allow_list_batches.len() == 1 && self.allow_list_batches[0].is_empty() {
            self.start_dummy_register();
            return;
        }

        // If the filtered allowList is small enough to be sent in a single request,
        // do so.
        let may_fallback =
            may_fallback_to_u2f_with_app_id_extension(&*device.borrow(), &self.request);
        if self.allow_list_batches.len() == 1
            && !may_fallback
            && !has_credential_specific_prf_inputs(&self.options)
        {
            let mut request = self.request.clone();
            request.allow_list = self.allow_list_batches[0].clone();
            let prf_input = get_default_prf_input(&self.options).cloned();
            if !self.set_prf_parameters(&mut request, prf_input) {
                self.report(CtapDeviceResponseCode::Ctap2ErrOther, Vec::new());
                return;
            }
            let allow_list = request.allow_list.clone();
            let callback = task_callback(self.weak_self.clone(), move |task, code, response| {
                task.handle_response(allow_list, code, response);
            });
            let operation = Ctap2DeviceOperation::new(
                device,
                request,
                callback,
                assertion_parser(Rc::clone(&self.env.lib), transport),
                Some(string_fixup_predicate as CborPathPredicate),
            );
            self.sign_operation = Some(operation.clone());
            operation.borrow_mut().start();
            return;
        }

        // If the filtered list is too large to be sent at once, or if an App ID might
        // need to be tested because the site used the appid extension, or if we might
        // need to send specific PRF inputs, probe the credential IDs silently.
        let Some(request) = self.next_silent_request() else {
            self.report(CtapDeviceResponseCode::Ctap2ErrOther, Vec::new());
            return;
        };
        self.start_silent_sign(device, request, transport);
    }

    /// Starts a silent sign operation that probes the credential IDs of the
    /// allow list. Like the C++, it uses no string fixup.
    fn start_silent_sign(
        &mut self,
        device: Rc<RefCell<dyn FidoDevice>>,
        request: CtapGetAssertionRequest,
        transport: device_fido_s1::fido_transport_protocol::FidoTransportProtocol,
    ) {
        let callback = task_callback(self.weak_self.clone(), |task, code, response| {
            task.handle_response_to_silent_request(code, response);
        });
        let operation = Ctap2DeviceOperation::new(
            device,
            request,
            callback,
            assertion_parser(Rc::clone(&self.env.lib), transport),
            None,
        );
        self.sign_operation = Some(operation.clone());
        operation.borrow_mut().start();
    }

    /// `NextSilentRequest()`: the request that probes the next batch of the
    /// allow list silently. `None` if there is no batch left, which the caller
    /// has checked.
    fn next_silent_request(&mut self) -> Option<CtapGetAssertionRequest> {
        let batch = self
            .allow_list_batches
            .get(self.current_allow_list_batch)?
            .clone();
        self.current_allow_list_batch += 1;

        if !self
            .env
            .features
            .is_enabled(&WEBAUTHN_OMIT_EXTENSIONS_IN_SILENT_GET_ASSERTION)
        {
            let mut request = self.request.clone();
            request.allow_list = batch;
            request.user_presence_required = false;
            request.user_verification = UserVerificationRequirement::Discouraged;
            request.clean_up_allowed = false;
            return Some(request);
        }

        // Construct a minimal request to avoid sending extensions on silent probes.
        let mut request = CtapGetAssertionRequest::new(
            self.env.primitives.as_ref(),
            self.request.rp_id.clone(),
            String::new(),
        );
        request.client_data_hash = self.request.client_data_hash;
        request.allow_list = batch;
        request.user_presence_required = false;
        request.user_verification = UserVerificationRequirement::Discouraged;
        if let Some(pin_auth) = &self.request.pin_auth {
            request.pin_auth = Some(pin_auth.clone());
            request.pin_protocol = self.request.pin_protocol;
        }
        Some(request)
    }

    /// `U2fSign()`: a U2F sign operation. The device is in U2F mode.
    fn u2f_sign(&mut self) {
        let device = self.base.device();
        debug_assert_eq!(ProtocolVersion::U2f, device.borrow().supported_protocol());
        let callback = task_callback(self.weak_self.clone(), |task, code, response| {
            task.maybe_revert_u2f_fallback_and_invoke_callback(code, response);
        });
        let operation: Rc<RefCell<dyn GenericDeviceOperation>> = U2fSignOperation::new(
            device,
            Rc::clone(&self.env.lib),
            Rc::clone(&self.env.primitives),
            self.env.histograms.clone(),
            self.request.clone(),
            callback,
        );
        self.sign_operation = Some(Rc::clone(&operation));
        operation.borrow_mut().start();
    }

    /// Starts a makeCredential operation that makes the device flash for a
    /// touch, then reports that there are no credentials.
    fn start_dummy_register(&mut self) {
        let device = self.base.device();
        let transport = device.borrow().device_transport();
        let request: CtapMakeCredentialRequest<K> = MakeCredentialTask::<K, L>::get_touch_request(
            self.env.primitives.as_ref(),
            &*device.borrow(),
        );
        let callback = task_callback(self.weak_self.clone(), |task, _code, _response| {
            task.handle_dummy_make_credential_complete();
        });
        let operation = Ctap2DeviceOperation::new(
            device,
            request,
            callback,
            make_credential_parser(Rc::clone(&self.env.lib), transport),
            None,
        );
        let operation: Rc<RefCell<dyn GenericDeviceOperation>> = operation;
        self.dummy_register_operation = Some(Rc::clone(&operation));
        operation.borrow_mut().start();
    }

    /// `HandleResponse()`: the answer to a CTAP2 assertion request that asked for
    /// user presence.
    fn handle_response(
        &mut self,
        allow_list: Vec<PublicKeyCredentialDescriptor>,
        response_code: CtapDeviceResponseCode,
        response_data: Option<AuthenticatorGetAssertionResponse>,
    ) {
        if self.canceled {
            return;
        }

        if response_code == CtapDeviceResponseCode::Ctap2ErrInvalidCredential {
            // Some authenticators will return this error before waiting for a touch if
            // they don't recognise a credential. In other cases the result can be
            // returned immediately.
            // The request failed in a way that didn't request a touch. Simulate it.
            self.start_dummy_register();
            return;
        }

        if response_code != CtapDeviceResponseCode::Success {
            self.report(response_code, Vec::new());
            return;
        }

        // A success without a response is reported as a failure.
        let Some(mut response) = response_data else {
            self.log_and_fail("Assertion response is missing");
            return;
        };

        if response.user_selected && !allow_list.is_empty() {
            // The userSelected signal is only valid if the request had an empty
            // allowList.
            self.log_and_fail("Assertion response has userSelected for non-empty allowList");
            return;
        }

        if !set_response_credential(&mut response, &allow_list) {
            self.log_and_fail("Assertion response has invalid credential information");
            return;
        }

        let num_responses = response.num_credentials.unwrap_or(1);
        if num_responses == 0 || (num_responses > 1 && !allow_list.is_empty()) {
            self.report(CtapDeviceResponseCode::Ctap2ErrInvalidCbor, Vec::new());
            return;
        }

        self.handle_next_response(num_responses, response_code, Some(response));
    }

    /// `HandleNextResponse()`: records an assertion, and reads the next one if
    /// there are more.
    fn handle_next_response(
        &mut self,
        num_responses: u8,
        response_code: CtapDeviceResponseCode,
        response_data: Option<AuthenticatorGetAssertionResponse>,
    ) {
        if response_code != CtapDeviceResponseCode::Success {
            // The task stops after the report, and collects no more responses.
            self.report(response_code, Vec::new());
            return;
        }
        let Some(mut response) = response_data else {
            self.log_and_fail("Assertion response is missing");
            return;
        };

        // Extract any hmac-secret or prf response.
        if let Some(Value::Map(map)) = response.authenticator_data.extensions() {
            {
                if let Some(value) = map.get(&Value::from(EXTENSION_HMAC_SECRET)) {
                    let Value::ByteString(ciphertext) = value else {
                        self.log_and_fail("Unexpected or invalid hmac-secret extension");
                        return;
                    };
                    let Some(hmac_secret_request) = self.hmac_secret_request.clone() else {
                        self.log_and_fail("Unexpected or invalid hmac-secret extension");
                        return;
                    };
                    if response.hmac_secret.is_some() {
                        self.log_and_fail(
                            "Assertion response has both hmac-secret and prf extensions",
                        );
                        return;
                    }
                    let Some(plaintext) =
                        hmac_secret_request.decrypt(self.env.pin_env.as_ref(), ciphertext)
                    else {
                        self.log_and_fail("Failed to decrypt hmac-secret extension");
                        return;
                    };
                    response.hmac_secret = Some(plaintext);
                }
            }
        }

        self.responses.push(response);

        if self.responses.len() < usize::from(num_responses) {
            // Read the next response.
            let callback = task_callback(self.weak_self.clone(), move |task, code, response| {
                task.handle_next_response(num_responses, code, response);
            });
            let device = self.base.device();
            let transport = device.borrow().device_transport();
            let operation = Ctap2DeviceOperation::new(
                device,
                GetNextAssertion,
                callback,
                assertion_parser(Rc::clone(&self.env.lib), transport),
                Some(string_fixup_predicate as CborPathPredicate),
            );
            let operation: Rc<RefCell<dyn GenericDeviceOperation>> = operation;
            self.next_assertion_operation = Some(Rc::clone(&operation));
            operation.borrow_mut().start();
            return;
        }

        let responses = std::mem::take(&mut self.responses);
        self.report(response_code, responses);
    }

    /// `HandleResponseToSilentRequest()`: the answer to a silent probe of one
    /// batch of the allow list.
    fn handle_response_to_silent_request(
        &mut self,
        response_code: CtapDeviceResponseCode,
        response_data: Option<AuthenticatorGetAssertionResponse>,
    ) {
        debug_assert!(!self.request.allow_list.is_empty());
        debug_assert!(!self.allow_list_batches.is_empty());
        debug_assert!(
            0 < self.current_allow_list_batch
                && self.current_allow_list_batch <= self.allow_list_batches.len()
        );
        if self.canceled {
            return;
        }

        // One credential from the previous batch was recognized by the device. As
        // this authentication was a silent authentication (i.e. user touch was not
        // provided), try again with only that credential, user presence enforced and
        // with the original user verification configuration.
        if let Some(mut response) =
            response_data.filter(|_| response_code == CtapDeviceResponseCode::Success)
        {
            let batch = self.allow_list_batches[self.current_allow_list_batch - 1].clone();
            if set_response_credential(&mut response, &batch) {
                let Some(matching_credential) = response.credential.clone() else {
                    self.log_and_fail("Assertion response has no credential");
                    return;
                };
                let mut request = self.request.clone();
                request.allow_list = vec![matching_credential.clone()];
                // Because `allow_list` was narrowed to a single credential after silent
                // probing (e.g. due to batching or UV-discouraged probing), it no longer
                // reflects the full RP allow list, so credential cleanup is not safe.
                request.clean_up_allowed = false;
                let prf_input =
                    get_prf_input_for_credential(&self.options, &matching_credential.id).cloned();
                if !self.set_prf_parameters(&mut request, prf_input) {
                    self.report(CtapDeviceResponseCode::Ctap2ErrOther, Vec::new());
                    return;
                }
                let allow_list = request.allow_list.clone();
                let callback =
                    task_callback(self.weak_self.clone(), move |task, code, response| {
                        task.handle_response(allow_list, code, response);
                    });
                let device = self.base.device();
                let transport = device.borrow().device_transport();
                let operation = Ctap2DeviceOperation::new(
                    device,
                    request,
                    callback,
                    assertion_parser(Rc::clone(&self.env.lib), transport),
                    None,
                );
                self.sign_operation = Some(operation.clone());
                operation.borrow_mut().start();
                return;
            }
        }

        // Credential was not recognized or an error occurred. Probe the next
        // credential.
        if self.current_allow_list_batch < self.allow_list_batches.len() {
            let Some(request) = self.next_silent_request() else {
                self.report(CtapDeviceResponseCode::Ctap2ErrOther, Vec::new());
                return;
            };
            let device = self.base.device();
            let transport = device.borrow().device_transport();
            self.start_silent_sign(device, request, transport);
            return;
        }

        // None of the credentials were recognized. Fall back to U2F or collect a
        // dummy touch.
        let device = self.base.device();
        let may_fallback =
            may_fallback_to_u2f_with_app_id_extension(&*device.borrow(), &self.request);
        if may_fallback {
            device
                .borrow_mut()
                .set_supported_protocol(ProtocolVersion::U2f);
            self.u2f_sign();
            return;
        }
        self.start_dummy_register();
    }

    /// `HandleDummyMakeCredentialComplete()`: the touch was collected, and no
    /// credential was found.
    fn handle_dummy_make_credential_complete(&mut self) {
        self.report(CtapDeviceResponseCode::Ctap2ErrNoCredentials, Vec::new());
    }

    /// `MaybeSetPRFParameters()`: sets the `hmac-secret` of `request` for the
    /// PRF input, if there is one. Returns false if the request cannot carry
    /// it, when the request has no PIN protocol or the options have no key
    /// agreement.
    #[must_use]
    fn set_prf_parameters(
        &mut self,
        request: &mut CtapGetAssertionRequest,
        maybe_inputs: Option<PrfInput>,
    ) -> bool {
        let Some(inputs) = maybe_inputs else {
            return true;
        };
        let (Some(protocol), Some(key_agreement)) = (
            request.pin_protocol,
            self.options.pin_key_agreement.as_ref(),
        ) else {
            return false;
        };
        let hmac_secret_request = HmacSecretRequest::new(
            self.env.pin_env.as_ref(),
            protocol,
            key_agreement,
            &inputs.salt1,
            inputs.salt2.as_ref(),
        );
        request.hmac_secret = Some(HmacSecret::new(
            hmac_secret_request.public_key_x962,
            &hmac_secret_request.encrypted_salts,
            &hmac_secret_request.salts_auth,
            // The correct PIN protocol will be inserted automatically when needed.
            None,
        ));
        self.hmac_secret_request = Some(Rc::new(hmac_secret_request));
        true
    }

    /// `MaybeRevertU2fFallbackAndInvokeCallback()`: the answer of the U2F sign
    /// operation. A CTAP2 device goes back to CTAP2 mode first.
    fn maybe_revert_u2f_fallback_and_invoke_callback(
        &mut self,
        status: CtapDeviceResponseCode,
        response: Option<AuthenticatorGetAssertionResponse>,
    ) {
        let device = self.base.device();
        debug_assert_eq!(ProtocolVersion::U2f, device.borrow().supported_protocol());
        {
            let mut device = device.borrow_mut();
            if device.device_info().is_some() {
                // This was actually a CTAP2 device, but the protocol version was set to U2F
                // in order to execute a sign command.
                device.set_supported_protocol(ProtocolVersion::Ctap2);
            }
        }

        if status != CtapDeviceResponseCode::Success {
            self.report(status, Vec::new());
            return;
        }
        // A success without a response is reported as a failure.
        let Some(response) = response else {
            self.report(CtapDeviceResponseCode::Ctap2ErrOther, Vec::new());
            return;
        };
        self.responses.push(response);
        let responses = std::mem::take(&mut self.responses);
        self.report(status, responses);
    }

    /// `LogAndFail()`: reports a failure. The message is not logged, see the
    /// module documentation.
    fn log_and_fail(&mut self, _error: &str) {
        self.report(CtapDeviceResponseCode::Ctap2ErrOther, Vec::new());
    }

    /// Runs the callback, on a later task, with the result of the task. The
    /// callback is run once.
    fn report(
        &mut self,
        code: CtapDeviceResponseCode,
        responses: Vec<AuthenticatorGetAssertionResponse>,
    ) {
        if let Some(callback) = self.callback.take() {
            current_default().post(move || callback(code, responses));
        }
    }
}

impl<K, L> FidoTask for GetAssertionTask<K, L>
where
    K: Clone + 'static,
    L: KeyLibrary + 'static,
{
    /// `Cancel()`.
    fn cancel(&mut self) {
        self.canceled = true;
        if let Some(operation) = &self.sign_operation {
            operation.borrow_mut().cancel();
        }
        if let Some(operation) = &self.dummy_register_operation {
            operation.borrow_mut().cancel();
        }
    }

    /// `StartTask()`.
    fn start_task(&mut self) {
        let device = self.base.device();
        let is_ctap2 = device.borrow().supported_protocol() == ProtocolVersion::Ctap2;
        if is_ctap2 {
            self.get_assertion();
        } else {
            // |device_info| should be present iff the device is CTAP2. This is used in
            // |maybe_revert_u2f_fallback_and_invoke_callback| to restore the protocol of
            // CTAP2 devices once this task is complete.
            {
                let mut device = device.borrow_mut();
                debug_assert_eq!(
                    device.supported_protocol() == ProtocolVersion::Ctap2,
                    device.device_info().is_some()
                );
                device.set_supported_protocol(ProtocolVersion::U2f);
            }
            self.u2f_sign();
        }
    }

    fn device(&self) -> Rc<RefCell<dyn FidoDevice>> {
        self.base.device()
    }
}

#[cfg(test)]
mod tests;
