// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/make_credential_task.h` and `.cc`: one register
//! operation on one authenticator. It uses CTAP2 or, where the device has a PIN
//! set and the request does not need one, U2F. Before it registers, it probes
//! the exclude list silently in batches that the device can take.
//!
//! The C++ `Ctap2DeviceOperation` takes a redacter for its log output. The
//! port's `Ctap2DeviceOperation` has none, so [`redact_ctap_make_credential_response`]
//! is ported but not called.
//!
//! The C++ globals are arguments here: the key library `lib`, the hash
//! primitives `primitives`, the PIN environment `pin_env` (which the HMAC-secret
//! request needs) and the feature list `features`.
//!
//! The task is an `Rc<RefCell<_>>`. The operations hold a `Weak` reference to
//! it, as the C++ `WeakPtrFactory` does.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use components_cbor_s1::values::Value;
use crypto_s1::primitives::Primitives;
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::fido_constants::{
    CoseAlgorithmIdentifier, CtapDeviceResponseCode, PinUvAuthProtocol, DUMMY_RP_ID,
    EXTENSION_HMAC_SECRET_MC, EXTENSION_LARGE_BLOB, EXTENSION_PRF,
};
use device_fido_s1::fido_types::{
    CredentialType, Ctap2Version, ProtocolVersion, UserVerificationRequirement,
};
use device_fido_s11::u2f_command_constructor::{
    is_convertible_to_u2f_register_command, should_prefer_ctap2_even_if_it_needs_apin,
};
use device_fido_s3::pin::{HmacSecretRequest, PinEnvironment};
use device_fido_s4::authenticator_get_assertion_response::AuthenticatorGetAssertionResponse;
use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
use device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity;
use device_fido_s5::authenticator_supported_options::ClientPinAvailability;
use device_fido_s5::cbor_util::{path, redact_value_at_paths};
use device_fido_s5::public_key_credential_params::{CredentialInfo, PublicKeyCredentialParams};
use device_fido_s5::public_key_credential_rp_entity::PublicKeyCredentialRpEntity;
use device_fido_s6::authenticator_make_credential_response::AuthenticatorMakeCredentialResponse;
use device_fido_s6::ctap_get_assertion_request::CtapGetAssertionRequest;
use device_fido_s6::ctap_request_common::HmacSecret;
use device_fido_s6::device_response_converter::{
    read_ctap_get_assertion_response, read_ctap_make_credential_response,
};
use device_fido_s7::ctap_make_credential_request::{
    CtapMakeCredentialRequest, MakeCredentialOptions,
};
use device_fido_s8::ctap2_device_operation::Ctap2DeviceOperation;
use device_fido_s8::device_operation::{
    current_default, DeviceResponseCallback, GenericDeviceOperation,
};
use device_fido_s8::fido_device::{is_status_for_unrecognised_credential_id, FidoDevice};
use device_fido_s8::fido_task::{FidoTask, FidoTaskBase};

use crate::u2f_register_operation::U2fRegisterOperation;

/// The callback of a [`MakeCredentialTask`].
pub type MakeCredentialTaskCallback = DeviceResponseCallback<AuthenticatorMakeCredentialResponse>;

/// The parser of a register response, built by `register_parser`.
type RegisterParser =
    Box<dyn FnOnce(Option<&Value>) -> Option<AuthenticatorMakeCredentialResponse>>;

/// What the task needs from its environment: the key library, the primitives,
/// the PIN environment and the feature list.
pub struct MakeCredentialEnv<K, L: KeyLibrary> {
    /// The key library, for the parsers.
    pub lib: Rc<L>,
    /// The hash primitives.
    pub primitives: Rc<dyn Primitives>,
    /// The PIN/UV Auth environment, for the HMAC-secret request.
    pub pin_env: Rc<dyn PinEnvironment<K>>,
    /// The feature list.
    pub features: Rc<FeatureList>,
}

/// `MakeCredentialTask`: one register operation on one CTAP 1.0/2.0
/// authenticator.
pub struct MakeCredentialTask<K, L: KeyLibrary> {
    base: FidoTaskBase,
    env: MakeCredentialEnv<K, L>,
    request: CtapMakeCredentialRequest<K>,
    options: MakeCredentialOptions,
    exclude_list_batches: Vec<Vec<PublicKeyCredentialDescriptor>>,
    current_exclude_list_batch: usize,
    register_operation: Option<Rc<RefCell<dyn GenericDeviceOperation>>>,
    silent_sign_operation: Option<Rc<RefCell<dyn GenericDeviceOperation>>>,
    callback: Option<MakeCredentialTaskCallback>,
    hmac_secret_mc_request: Option<Rc<HmacSecretRequest<K>>>,
    canceled: bool,
    weak_self: Weak<RefCell<Self>>,
}

/// `ConvertCTAPResponse`: the response for a CTAP message in `cbor`. It wraps
/// `ReadCTAPMakeCredentialResponse` and fills in `is_resident_key`, which needs
/// the request and the device.
fn convert_ctap_response<K: Clone, L: KeyLibrary>(
    lib: &L,
    pin_env: &dyn PinEnvironment<K>,
    device: &Rc<RefCell<dyn FidoDevice>>,
    resident_key_required: bool,
    hmac_secret_mc_request: Option<&HmacSecretRequest<K>>,
    cbor: Option<&Value>,
) -> Option<AuthenticatorMakeCredentialResponse> {
    let transport = device.borrow().device_transport();
    let mut response = read_ctap_make_credential_response(lib, transport, cbor)?;

    // Fill in whether the created credential is client-side discoverable
    // (resident). CTAP 2.0 authenticators may decide to treat all credentials as
    // discoverable, so we need to omit the value unless a resident key was
    // required.
    debug_assert!(response.is_resident_key.is_none());
    if resident_key_required {
        response.is_resident_key = Some(true);
    } else {
        let (resident_key_supported, ctap2_versions) = {
            let device = device.borrow();
            let info = device.device_info();
            debug_assert!(info.is_some());
            let info = info?;
            (
                info.options.supports_resident_key,
                info.ctap2_versions.clone(),
            )
        };
        debug_assert!(!ctap2_versions.is_empty());
        let is_at_least_ctap2_1 = ctap2_versions
            .iter()
            .any(|version| *version > Ctap2Version::Ctap20);
        if !resident_key_supported || is_at_least_ctap2_1 {
            response.is_resident_key = Some(false);
        }
    }

    let transports = device
        .borrow()
        .device_info()
        .and_then(|info| info.transports.clone());
    if let Some(transports) = transports {
        response.transports = Some(transports);
    }

    let extensions = response
        .attestation_object
        .authenticator_data()
        .extensions()
        .cloned();
    if let Some(Value::Map(extensions)) = extensions {
        if let Some(value) = extensions.get(&Value::from(EXTENSION_HMAC_SECRET_MC)) {
            let Value::ByteString(ciphertext) = value else {
                return None;
            };
            let hmac_secret_mc_request = hmac_secret_mc_request?;
            if response.prf_results.is_some() {
                return None;
            }
            let plaintext = hmac_secret_mc_request.decrypt(pin_env, ciphertext)?;
            response.prf_results = Some(plaintext);
        }
    }

    Some(response)
}

/// `RedactCtapMakeCredentialResponse`: the response with its signature, large
/// blob and extension secrets removed, for the log.
pub fn redact_ctap_make_credential_response(cbor: &Value) -> Value {
    let signature = path([3i64]);
    let large_blob_key = path([5i64]);
    let prf_results = path([
        Value::from(6i64),
        Value::from(EXTENSION_PRF),
        Value::from("results"),
    ]);
    let extension_large_blob = path([Value::from(6i64), Value::from(EXTENSION_LARGE_BLOB)]);
    redact_value_at_paths(
        cbor,
        &[
            signature.as_slice(),
            large_blob_key.as_slice(),
            prf_results.as_slice(),
            extension_large_blob.as_slice(),
        ],
    )
}

/// `CtapDeviceShouldUseU2fBecauseClientPinIsSet`: whether the request goes
/// over U2F, because the device has a PIN set and the request needs no PIN.
///
/// The C++ code requires the device info here, and the device invariant
/// guarantees it. If the device info is missing, this returns `false`, so the
/// request uses CTAP2.
fn ctap_device_should_use_u2f_because_client_pin_is_set<K>(
    features: &FeatureList,
    device: &dyn FidoDevice,
    request: &CtapMakeCredentialRequest<K>,
) -> bool {
    let Some(device_info) = device.device_info() else {
        return false;
    };
    if !is_convertible_to_u2f_register_command(request)
        || should_prefer_ctap2_even_if_it_needs_apin(features, request, device_info)
    {
        return false;
    }

    debug_assert_eq!(device.supported_protocol(), ProtocolVersion::Ctap2);

    // No need to fall back to U2F if CTAP2 registrations don't require UV.
    if device_info.options.make_cred_uv_not_required {
        return false;
    }

    // Don't use U2F for requests that require UV or PIN which U2F doesn't
    // support. Note that |pin_auth| may also be set by GetTouchRequest(), but we
    // don't want those requests to use U2F either if CTAP is supported.
    if request.user_verification == UserVerificationRequirement::Required
        || request.pin_auth.is_some()
    {
        return false;
    }

    let client_pin_set =
        device_info.options.client_pin_availability == ClientPinAvailability::SupportedAndPinSet;
    let supports_u2f = device_info.versions.contains(&ProtocolVersion::U2f);
    client_pin_set && supports_u2f
}

/// `FilterAndBatchCredentialDescriptors`: splits a list of credential
/// descriptors into chunks that each fit into an allowList parameter of a
/// GetAssertion request for `device`.
///
/// The result is never empty. It contains at least one, possibly empty, vector.
pub fn filter_and_batch_credential_descriptors(
    input: &[PublicKeyCredentialDescriptor],
    device: &dyn FidoDevice,
) -> Vec<Vec<PublicKeyCredentialDescriptor>> {
    debug_assert_eq!(device.supported_protocol(), ProtocolVersion::Ctap2);
    debug_assert!(device.device_info().is_some());

    if device.no_silent_requests() {
        // caBLE devices might not support silent probing, so just put everything
        // into one batch that can will be sent in a non-probing request.
        return vec![input.to_vec()];
    }

    let Some(device_info) = device.device_info() else {
        return vec![input.to_vec()];
    };

    // Note that |max_credential_id_length| of 0 is interpreted as unbounded.
    let max_credential_id_length = device_info
        .max_credential_id_length
        .map_or(0, |length| length as usize);

    // Protect against devices that claim to have a maximum list length of 0, or
    // to know the maximum list length but not know the maximum size of an
    // individual credential ID.
    let max_credential_count_in_list = if max_credential_id_length > 0 {
        device_info
            .max_credential_count_in_list
            .map_or(1, |count| count.max(1)) as usize
    } else {
        1
    };

    let mut result: Vec<Vec<PublicKeyCredentialDescriptor>> = vec![Vec::new()];
    for credential in input {
        if 0 < max_credential_id_length && max_credential_id_length < credential.id.len() {
            continue;
        }
        if result.last().map_or(0, Vec::len) == max_credential_count_in_list {
            result.push(Vec::new());
        }
        if let Some(last) = result.last_mut() {
            last.push(credential.clone());
        }
    }

    result
}

impl<K, L> MakeCredentialTask<K, L>
where
    K: Clone + 'static,
    L: KeyLibrary + 'static,
{
    /// `MakeCredentialTask(device, request, options, callback)`.
    pub fn new(
        device: Rc<RefCell<dyn FidoDevice>>,
        env: MakeCredentialEnv<K, L>,
        request: CtapMakeCredentialRequest<K>,
        options: MakeCredentialOptions,
        callback: MakeCredentialTaskCallback,
    ) -> Rc<RefCell<Self>> {
        // The UV parameter should have been made binary by this point because CTAP2
        // only takes a binary value.
        debug_assert_ne!(
            request.user_verification,
            UserVerificationRequirement::Preferred
        );
        Rc::new_cyclic(|weak| {
            RefCell::new(Self {
                base: FidoTaskBase::new(device),
                env,
                request,
                options,
                exclude_list_batches: Vec::new(),
                current_exclude_list_batch: 0,
                register_operation: None,
                silent_sign_operation: None,
                callback: Some(callback),
                hmac_secret_mc_request: None,
                canceled: false,
                weak_self: weak.clone(),
            })
        })
    }

    /// `GetTouchRequest`: a request that makes a device flash and wait for a
    /// touch.
    pub fn get_touch_request(
        primitives: &dyn Primitives,
        device: &dyn FidoDevice,
    ) -> CtapMakeCredentialRequest<K> {
        // We want to flash and wait for a touch. Newer versions of the CTAP2 spec
        // include a provision for blocking for a touch when an empty pinAuth is
        // specified, but devices exist that predate this part of the spec and also
        // the spec says that devices need only do that if they implement PIN support.
        // Therefore, in order to portably wait for a touch, a dummy credential is
        // created. This does assume that the device supports ECDSA P-256, however.
        let mut user = PublicKeyCredentialUserEntity::new(vec![1]);
        // The user name is incorrectly marked as optional in the CTAP2 spec.
        user.name = Some("dummy".to_string());
        let rp = PublicKeyCredentialRpEntity {
            id: DUMMY_RP_ID.to_string(),
            name: None,
        };
        let params = PublicKeyCredentialParams::new(vec![CredentialInfo {
            credential_type: CredentialType::PublicKey,
            algorithm: CoseAlgorithmIdentifier::Es256 as i32,
        }]);
        let mut req = CtapMakeCredentialRequest::new(primitives, String::new(), rp, user, params);

        // If a device supports CTAP2 and has PIN support then setting an empty
        // pinAuth should trigger just a touch[1]. Our U2F code also understands
        // this convention.
        // [1]
        // https://fidoalliance.org/specs/fido-v2.0-ps-20190130/fido-client-to-authenticator-protocol-v2.0-ps-20190130.html#using-pinToken-in-authenticatorGetAssertion
        if device.supported_protocol() == ProtocolVersion::U2f
            || device.device_info().is_some_and(|info| {
                info.options.client_pin_availability != ClientPinAvailability::NotSupported
            })
        {
            req.pin_auth = Some(Vec::new());
            req.pin_protocol = Some(PinUvAuthProtocol::V1);
        }

        debug_assert!(is_convertible_to_u2f_register_command(&req));

        req
    }

    /// `WillUseCTAP2`: whether the task uses CTAP2 for `request`.
    pub fn will_use_ctap2(
        features: &FeatureList,
        device: &dyn FidoDevice,
        request: &CtapMakeCredentialRequest<K>,
        _options: &MakeCredentialOptions,
    ) -> bool {
        device.supported_protocol() == ProtocolVersion::Ctap2
            && !ctap_device_should_use_u2f_because_client_pin_is_set(features, device, request)
    }

    /// `MaybeSetPRFParameters`: adds the HMAC-secret request for the PRF salts.
    fn maybe_set_prf_parameters(&mut self, request: &mut CtapMakeCredentialRequest<K>) {
        let (Some(pin_protocol), Some(key_agreement), Some(prf_input)) = (
            request.pin_protocol,
            request.pin_key_agreement.clone(),
            request.prf_input.clone(),
        ) else {
            return;
        };

        let hmac_secret_mc_request = Rc::new(HmacSecretRequest::new(
            self.env.pin_env.as_ref(),
            pin_protocol,
            &key_agreement,
            &prf_input.salt1,
            prf_input.salt2.as_ref(),
        ));
        request.hmac_secret_mc = Some(HmacSecret {
            public_key_x962: hmac_secret_mc_request.public_key_x962,
            encrypted_salts: hmac_secret_mc_request.encrypted_salts.clone(),
            salts_auth: hmac_secret_mc_request.salts_auth.clone(),
            // The correct PIN protocol will be inserted automatically when needed.
            pin_protocol: None,
        });
        self.hmac_secret_mc_request = Some(hmac_secret_mc_request);
    }

    /// The parser of a CTAP2 register operation, which holds the state at the
    /// time the operation is made.
    fn register_parser(&self, resident_key_required: bool) -> RegisterParser {
        let lib = self.env.lib.clone();
        let pin_env = self.env.pin_env.clone();
        let device = self.base.device();
        let hmac_secret_mc_request = self.hmac_secret_mc_request.clone();
        Box::new(move |cbor: Option<&Value>| {
            convert_ctap_response(
                lib.as_ref(),
                pin_env.as_ref(),
                &device,
                resident_key_required,
                hmac_secret_mc_request.as_deref(),
                cbor,
            )
        })
    }

    /// Makes a CTAP2 register operation with `request`, and `callback`, and
    /// returns it.
    ///
    /// The callback runs on a later task of the current queue. A device may
    /// answer inside `start`, while the caller holds the task, so the task must
    /// not be borrowed when the answer reaches it.
    fn make_register_operation(
        &self,
        request: CtapMakeCredentialRequest<K>,
        callback: MakeCredentialTaskCallback,
        resident_key_required: bool,
    ) -> Rc<RefCell<dyn GenericDeviceOperation>> {
        let callback: MakeCredentialTaskCallback = Box::new(move |code, response| {
            current_default().post(move || callback(code, response));
        });
        let operation = Ctap2DeviceOperation::new(
            self.base.device(),
            request,
            callback,
            self.register_parser(resident_key_required),
            None,
        );
        operation
    }

    /// Reports a failure to the callback, on a later task. The task may be
    /// borrowed by the caller, and the callback is not run while it is.
    fn report_later(&mut self, code: CtapDeviceResponseCode) {
        if let Some(callback) = self.callback.take() {
            current_default().post(move || callback(code, None));
        }
    }

    /// Takes the task's callback. It is taken once, when the task reports. A
    /// second take gets a callback that does nothing, since the C++ code moves
    /// the callback out and has no callback after that.
    fn take_callback(&mut self) -> MakeCredentialTaskCallback {
        self.callback.take().unwrap_or_else(|| Box::new(|_, _| {}))
    }

    /// `MakeCredential()`.
    fn make_credential(&mut self) {
        debug_assert_eq!(
            self.base.device().borrow().supported_protocol(),
            ProtocolVersion::Ctap2
        );

        // Most authenticators can only process excludeList parameters up to a certain
        // size. Batch the list into chunks according to what the device can handle
        // and filter out IDs that are too large to originate from this device.
        self.exclude_list_batches = {
            let device = self.base.device();
            let device = device.borrow();
            filter_and_batch_credential_descriptors(&self.request.exclude_list, &*device)
        };
        debug_assert!(!self.exclude_list_batches.is_empty());

        // If the filtered excludeList is small enough to be sent in a single request,
        // do so. (Note that the exclude list may be empty now, even if it wasn't
        // previously, due to filtering.)
        let no_silent_requests = self.base.device().borrow().no_silent_requests();
        if self.exclude_list_batches.len() == 1 || no_silent_requests {
            let mut request = self.request.clone();
            self.maybe_set_prf_parameters(&mut request);
            request.exclude_list = self
                .exclude_list_batches
                .first()
                .cloned()
                .unwrap_or_default();
            let callback = self.take_callback();
            let operation =
                self.make_register_operation(request, callback, self.request.resident_key_required);
            operation.borrow_mut().start();
            self.register_operation = Some(operation);
            return;
        }

        // If the filtered list is too large to be sent at once then probe the
        // credential IDs silently.
        let request = self.next_silent_request();
        let operation = self.make_silent_sign_operation(request);
        operation.borrow_mut().start();
        self.silent_sign_operation = Some(operation);
    }

    /// `NextSilentRequest()`: the silent GetAssertion for the current batch.
    fn next_silent_request(&self) -> CtapGetAssertionRequest {
        let mut request = CtapGetAssertionRequest::new(
            self.env.primitives.as_ref(),
            self.request.rp.id.clone(),
            String::new(),
        );

        request.allow_list = self
            .exclude_list_batches
            .get(self.current_exclude_list_batch)
            .cloned()
            .unwrap_or_default();
        request.user_presence_required = false;
        request.user_verification = UserVerificationRequirement::Discouraged;

        // If a pinUvAuthToken was obtained for the original request, the silent
        // requests should carry one as well. This is to ensure that excluded
        // credentials with credProtect-level uvRequired can be matched.
        debug_assert_eq!(
            self.request.pin_auth.is_some(),
            self.request.pin_token_for_exclude_list_probing.is_some()
        );
        if let Some(token) = &self.request.pin_token_for_exclude_list_probing {
            let (protocol, pin_auth) =
                token.pin_auth(self.env.pin_env.as_ref(), &request.client_data_hash);
            request.pin_protocol = Some(protocol);
            request.pin_auth = Some(pin_auth);
        }

        request
    }

    /// Makes a silent GetAssertion operation with `request`, whose response goes
    /// to the task.
    fn make_silent_sign_operation(
        &self,
        request: CtapGetAssertionRequest,
    ) -> Rc<RefCell<dyn GenericDeviceOperation>> {
        let weak = self.weak_self.clone();
        let lib = self.env.lib.clone();
        let device = self.base.device();
        let transport = device.borrow().device_transport();
        let parser = Box::new(
            move |cbor: Option<&Value>| -> Option<AuthenticatorGetAssertionResponse> {
                read_ctap_get_assertion_response(lib.as_ref(), transport, cbor)
            },
        );
        // The answer runs on a later task, so that the task is not borrowed while
        // the device or the operation is still in a call.
        let callback = Box::new(
            move |code: CtapDeviceResponseCode,
                  response: Option<AuthenticatorGetAssertionResponse>| {
                current_default().post(move || {
                    if let Some(task) = weak.upgrade() {
                        task.borrow_mut()
                            .handle_response_to_silent_sign_request(code, response);
                    }
                });
            },
        );
        Ctap2DeviceOperation::new(device, request, callback, parser, None)
    }

    /// `HandleResponseToSilentSignRequest()`.
    fn handle_response_to_silent_sign_request(
        &mut self,
        response_code: CtapDeviceResponseCode,
        _response_data: Option<AuthenticatorGetAssertionResponse>,
    ) {
        if self.canceled {
            return;
        }

        // The authenticator recognized a credential from previous exclude list batch.
        // Send the actual request with only that exclude list batch to collect a
        // touch and and the CTAP2_ERR_CREDENTIAL_EXCLUDED error code.
        if response_code == CtapDeviceResponseCode::Success {
            let mut request = self.request.clone();
            self.maybe_set_prf_parameters(&mut request);
            request.exclude_list = self
                .exclude_list_batches
                .get(self.current_exclude_list_batch)
                .cloned()
                .unwrap_or_default();
            let callback = self.take_callback();
            let operation =
                self.make_register_operation(request, callback, self.request.resident_key_required);
            operation.borrow_mut().start();
            self.register_operation = Some(operation);
            return;
        }

        // The authenticator returned an unexpected error. Collect a touch to take the
        // authenticator out of the set of active devices.
        if !is_status_for_unrecognised_credential_id(response_code) {
            let mut request = {
                let device = self.base.device();
                let device = device.borrow();
                Self::get_touch_request(self.env.primitives.as_ref(), &*device)
            };
            self.maybe_set_prf_parameters(&mut request);
            let weak = self.weak_self.clone();
            let callback = Box::new(
                move |_code: CtapDeviceResponseCode,
                      _response: Option<AuthenticatorMakeCredentialResponse>| {
                    if let Some(task) = weak.upgrade() {
                        Self::finish_dummy_touch(&task);
                    }
                },
            );
            let operation = self.make_register_operation(request, callback, false);
            operation.borrow_mut().start();
            self.register_operation = Some(operation);
            return;
        }

        // The authenticator didn't recognize any credential from the previous exclude
        // list batch. Try the next batch, if there is one.
        self.current_exclude_list_batch += 1;

        if self.current_exclude_list_batch < self.exclude_list_batches.len() {
            let request = self.next_silent_request();
            let operation = self.make_silent_sign_operation(request);
            operation.borrow_mut().start();
            self.silent_sign_operation = Some(operation);
            return;
        }

        // None of the credentials from the exclude list were recognized. The actual
        // register request may proceed but without the exclude list present in case
        // it exceeds the device's size limit.
        let mut request = self.request.clone();
        request.exclude_list = Vec::new();
        self.maybe_set_prf_parameters(&mut request);
        let callback = self.take_callback();
        let operation =
            self.make_register_operation(request, callback, self.request.resident_key_required);
        operation.borrow_mut().start();
        self.register_operation = Some(operation);
    }

    /// `HandleResponseToDummyTouch()`: the touch has been collected, and the
    /// task fails. The callback runs after the task is no longer borrowed.
    fn finish_dummy_touch(task: &Rc<RefCell<Self>>) {
        let callback = task.borrow_mut().callback.take();
        if let Some(callback) = callback {
            callback(CtapDeviceResponseCode::Ctap2ErrOther, None);
        }
    }

    /// `U2fRegister()`.
    fn u2f_register(&mut self) {
        if !is_convertible_to_u2f_register_command(&self.request) {
            self.report_later(CtapDeviceResponseCode::Ctap2ErrOther);
            return;
        }

        debug_assert_eq!(
            ProtocolVersion::U2f,
            self.base.device().borrow().supported_protocol()
        );
        let weak = self.weak_self.clone();
        let callback = Box::new(
            move |status: CtapDeviceResponseCode,
                  response: Option<AuthenticatorMakeCredentialResponse>| {
                if let Some(task) = weak.upgrade() {
                    Self::maybe_revert_u2f_fallback(&task, status, response);
                }
            },
        );
        let operation = U2fRegisterOperation::new(
            self.base.device(),
            self.env.lib.clone(),
            self.env.primitives.clone(),
            self.request.clone(),
            callback,
        );
        operation.borrow_mut().start();
        self.register_operation = Some(operation);
    }

    /// `MaybeRevertU2fFallback()`: restores the protocol of a CTAP2 device, then
    /// reports the result. The callback runs after the task is no longer
    /// borrowed.
    fn maybe_revert_u2f_fallback(
        task: &Rc<RefCell<Self>>,
        status: CtapDeviceResponseCode,
        response: Option<AuthenticatorMakeCredentialResponse>,
    ) {
        let callback = {
            let mut task = task.borrow_mut();
            let device = task.base.device();
            let mut device = device.borrow_mut();
            debug_assert_eq!(ProtocolVersion::U2f, device.supported_protocol());
            if device.device_info().is_some() {
                // This was actually a CTAP2 device, but the protocol version was set to U2F
                // because it had a PIN set and so, in order to make a credential, the U2F
                // interface was used.
                device.set_supported_protocol(ProtocolVersion::Ctap2);
            }
            drop(device);
            debug_assert!(response
                .as_ref()
                .is_none_or(|response| response.is_resident_key == Some(false)));
            task.callback.take()
        };
        if let Some(callback) = callback {
            callback(status, response);
        }
    }
}

impl<K, L> FidoTask for MakeCredentialTask<K, L>
where
    K: Clone + 'static,
    L: KeyLibrary + 'static,
{
    /// `Cancel()`.
    fn cancel(&mut self) {
        self.canceled = true;

        if let Some(operation) = &self.register_operation {
            operation.borrow_mut().cancel();
        }
        if let Some(operation) = &self.silent_sign_operation {
            operation.borrow_mut().cancel();
        }
    }

    /// `StartTask()`.
    fn start_task(&mut self) {
        let device = self.base.device();
        let use_ctap2 = {
            let device = device.borrow();
            Self::will_use_ctap2(&self.env.features, &*device, &self.request, &self.options)
        };
        if use_ctap2 {
            self.make_credential();
        } else {
            // |device_info| should be present iff the device is CTAP2. This will be
            // used in |MaybeRevertU2fFallback| to restore the protocol of CTAP2 devices
            // once this task is complete.
            {
                let mut device = device.borrow_mut();
                debug_assert_eq!(
                    device.supported_protocol() == ProtocolVersion::Ctap2,
                    device.device_info().is_some()
                );
                device.set_supported_protocol(ProtocolVersion::U2f);
            }
            self.u2f_register();
        }
    }

    fn device(&self) -> Rc<RefCell<dyn FidoDevice>> {
        self.base.device()
    }
}

#[cfg(test)]
mod tests;
