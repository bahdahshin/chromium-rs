// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`GetAssertionTask`], ported from
//! `device/fido/get_assertion_task_unittest.cc`.
//!
//! The C++ tests use `MockFidoDevice`, which is the [`MockFidoDevice`] of this
//! crate's test support, and the `VirtualCtap2Device` of the C++ tests, which
//! is not ported.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use components_cbor_s1::values::Value;
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use crypto_s1::reference::ReferencePrimitives;
use device_fido_s1::fido_constants::{
    CtapDeviceResponseCode, CtapRequestCommand, PinUvAuthProtocol, P256_X962_LENGTH,
};
use device_fido_s1::fido_types::CredentialType;
use device_fido_s1::fido_types::UserVerificationRequirement;
use device_fido_s3::pin::PinEnvironment;
use device_fido_s4::authenticator_get_assertion_response::AuthenticatorGetAssertionResponse;
use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
use device_fido_s5::authenticator_get_info_response::AuthenticatorGetInfoResponse;
use device_fido_s6::ctap_get_assertion_request::as_ctap_request_value_pair;
use device_fido_s6::ctap_get_assertion_request::{
    CtapGetAssertionOptions, CtapGetAssertionRequest,
};
use device_fido_s6::ctap_request_common::HmacSecret;
use device_fido_s6::device_response_converter::read_ctap_get_info_response;
use device_fido_s8::ctap2_device_operation::cbor_bytes;
use device_fido_s8::fido_device::FidoDevice;

use super::{GetAssertionEnv, GetAssertionTask};
use crate::test_data::{
    ALTERNATIVE_APPLICATION_PARAMETER, APDU_ENCODED_NO_ERROR_SIGN_RESPONSE, APP_ID,
    CLIENT_DATA_JSON, CTAP_GET_ASSERTION_REQUEST, CTAP_SILENT_GET_ASSERTION_REQUEST,
    RELYING_PARTY_ID, TEST_CTAP2_ONLY_AUTHENTICATOR_GET_INFO_RESPONSE,
    TEST_GET_ASSERTION_CREDENTIAL_ID, TEST_GET_ASSERTION_RESPONSE, U2F_FAKE_REGISTER_COMMAND,
    U2F_SIGNATURE, U2F_SIGN_COMMAND_APDU,
    U2F_SIGN_COMMAND_APDU_WITH_ALTERNATIVE_APPLICATION_PARAMETER, U2F_SIGN_KEY_HANDLE,
    U2F_WRONG_DATA_APDU_RESPONSE,
};
use crate::test_support::{run_tasks, DerKeyLibrary, FakePinEnvironment, MockFidoDevice};

/// What the task reported.
struct Outcome {
    code: CtapDeviceResponseCode,
    responses: Vec<AuthenticatorGetAssertionResponse>,
}

/// The environment of the tests: the fakes of this crate, and no PIN.
fn env() -> GetAssertionEnv<(), DerKeyLibrary> {
    GetAssertionEnv {
        lib: Rc::new(DerKeyLibrary),
        primitives: Rc::new(ReferencePrimitives) as Rc<dyn Primitives>,
        pin_env: Rc::new(FakePinEnvironment {
            protocol: crate::test_support::FakeProtocol,
        }) as Rc<dyn PinEnvironment<()>>,
        features: Rc::new(FeatureList::default()),
        histograms: Histograms::default(),
    }
}

/// `CtapGetAssertionRequest(kRelyingPartyId, kClientDataJson)`, with the allow
/// list of `key_handles`.
fn create_request(key_handles: &[&[u8]]) -> CtapGetAssertionRequest {
    let mut request = CtapGetAssertionRequest::new(
        &ReferencePrimitives,
        RELYING_PARTY_ID.to_string(),
        CLIENT_DATA_JSON.to_string(),
    );
    for key_handle in key_handles {
        request.allow_list.push(PublicKeyCredentialDescriptor::new(
            CredentialType::PublicKey,
            key_handle.to_vec(),
        ));
    }
    request
}

/// `CtapGetAssertionOptions()`.
fn default_options() -> CtapGetAssertionOptions<()> {
    CtapGetAssertionOptions::default()
}

/// Starts a get-assertion task for `request` on `device`, and returns what it
/// reported. The task is kept alive until the tasks have run.
fn get_assertion(
    device: &Rc<RefCell<MockFidoDevice>>,
    request: CtapGetAssertionRequest,
) -> Outcome {
    let slot: Rc<RefCell<Option<Outcome>>> = Rc::new(RefCell::new(None));
    let callback_slot = slot.clone();
    let task = GetAssertionTask::new(
        device.clone() as Rc<RefCell<dyn FidoDevice>>,
        env(),
        request,
        default_options(),
        Box::new(move |code, responses| {
            *callback_slot.borrow_mut() = Some(Outcome { code, responses });
        }),
    );
    run_tasks();
    device.borrow().verify();
    drop(task);
    let outcome = slot.borrow_mut().take();
    outcome.expect("the task reported a result")
}

/// The CTAP2 command byte of `authenticatorGetAssertion`.
fn get_assertion_command() -> u8 {
    CtapRequestCommand::AuthenticatorGetAssertion as u8
}

#[test]
fn get_assertion_success() {
    let device = MockFidoDevice::make_ctap();
    device.borrow_mut().expect_ctap2_command_and_respond_with(
        get_assertion_command(),
        Some(TEST_GET_ASSERTION_RESPONSE),
    );
    let outcome = get_assertion(&device, create_request(&[TEST_GET_ASSERTION_CREDENTIAL_ID]));
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
    assert_eq!(outcome.responses.len(), 1);
}

#[test]
fn sign_success_with_fake() {
    // The C++ test uses a VirtualCtap2Device with a registration for this
    // credential ID. Here the scripted device answers the getAssertion, with the
    // user presence flag and the counter 1, as the virtual device does. The
    // response has no credential: the task takes the one credential of the
    // allow list, as the C++ does. As in the C++ test, the signature is not
    // checked.
    const CREDENTIAL_ID: &[u8] = &[1, 2, 3, 4];
    let mut authenticator_data = sha256(&ReferencePrimitives, RELYING_PARTY_ID.as_bytes()).to_vec();
    authenticator_data.extend_from_slice(&[0x01, 0x00, 0x00, 0x00, 0x01]);
    // A map of two entries: the authenticator data (key 2) and the signature
    // (key 3), after the status byte.
    let mut response = vec![0x00, 0xa2, 0x02, 0x58, 0x25];
    response.extend_from_slice(&authenticator_data);
    response.extend_from_slice(&[0x03, 0x58, 0x46]);
    response.extend_from_slice(U2F_SIGNATURE);

    let device = MockFidoDevice::make_ctap();
    device
        .borrow_mut()
        .expect_ctap2_command_and_respond_with(get_assertion_command(), Some(&response));
    let outcome = get_assertion(&device, create_request(&[CREDENTIAL_ID]));
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
    assert_eq!(outcome.responses.len(), 1);
    // Just a sanity check, as in the C++ test.
    let serialized = outcome.responses[0]
        .authenticator_data
        .serialize_to_byte_array();
    assert!(serialized.len() <= 32 + 1 + 4 + 8);
    assert_eq!(serialized[32], 0x01); // UP flag
    assert_eq!(serialized[36], 1); // counter
}

#[test]
fn u2f_sign_success() {
    let device = MockFidoDevice::make_u2f();
    {
        let mut device = device.borrow_mut();
        device.expect_winked_at_least_once();
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU,
            Some(APDU_ENCODED_NO_ERROR_SIGN_RESPONSE),
        );
    }
    let outcome = get_assertion(&device, create_request(&[U2F_SIGN_KEY_HANDLE]));
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
    assert_eq!(outcome.responses.len(), 1);
}

#[test]
fn u2f_sign_request_with_empty_allowed_list() {
    let device = MockFidoDevice::make_u2f();
    {
        let mut device = device.borrow_mut();
        device.expect_winked_at_least_once();
        device.expect_request_and_respond_with(
            U2F_FAKE_REGISTER_COMMAND,
            Some(APDU_ENCODED_NO_ERROR_SIGN_RESPONSE),
        );
    }
    let outcome = get_assertion(&device, create_request(&[]));
    assert_eq!(outcome.code, CtapDeviceResponseCode::Ctap2ErrNoCredentials);
    assert!(outcome.responses.is_empty());
}

#[test]
fn incorrect_get_assertion_response() {
    let device = MockFidoDevice::make_ctap();
    device
        .borrow_mut()
        .expect_ctap2_command_and_respond_with(get_assertion_command(), None);
    let outcome = get_assertion(&device, create_request(&[]));
    assert_eq!(outcome.code, CtapDeviceResponseCode::Ctap2ErrOther);
    assert!(outcome.responses.is_empty());
}

/// The alternative application parameter of the test data, as an array.
fn alternative_parameter() -> [u8; 32] {
    ALTERNATIVE_APPLICATION_PARAMETER
        .try_into()
        .expect("the alternative application parameter is 32 bytes")
}

/// The bytes of a CTAP2 request, as `EncodeCBORRequest(AsCTAPRequestValuePair)`
/// gives them: the command byte, then the CBOR map of the parameters.
fn encode_ctap_request(request: &CtapGetAssertionRequest) -> Vec<u8> {
    let (command, value): (CtapRequestCommand, Option<Value>) = as_ctap_request_value_pair(request);
    let mut bytes = vec![command as u8];
    if let Some(value) = value {
        bytes.extend(cbor_bytes(&value).expect("the request encodes"));
    }
    bytes
}

/// The GetInfo response of the test data, read.
fn read_info(bytes: &[u8]) -> AuthenticatorGetInfoResponse {
    read_ctap_get_info_response(&FeatureList::default(), bytes)
        .expect("the GetInfo response of the test data parses")
}

/// A CTAP2 device with one credential per batch, as the C++
/// `MakeSingleCredentialBatchCtapDevice`.
fn make_single_credential_batch_ctap_device() -> Rc<RefCell<MockFidoDevice>> {
    let mut device_info = read_info(TEST_CTAP2_ONLY_AUTHENTICATOR_GET_INFO_RESPONSE);
    device_info.max_credential_count_in_list = Some(1);
    device_info.max_credential_id_length = Some(64);
    MockFidoDevice::make_ctap_with_device_info(device_info)
}

#[test]
fn silent_sign_in_when_app_id_extension_present() {
    let mut request = create_request(&[U2F_SIGN_KEY_HANDLE]);
    request.app_id = Some(APP_ID.to_string());
    request.alternative_application_parameter = Some(alternative_parameter());
    let device = MockFidoDevice::make_ctap();
    {
        let mut device = device.borrow_mut();
        device.expect_request_and_respond_with(
            CTAP_SILENT_GET_ASSERTION_REQUEST,
            Some(TEST_GET_ASSERTION_RESPONSE),
        );
        device.expect_request_and_respond_with(
            CTAP_GET_ASSERTION_REQUEST,
            Some(TEST_GET_ASSERTION_RESPONSE),
        );
    }
    let outcome = get_assertion(&device, request);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
}

#[test]
fn u2f_fallback_for_app_id_extension() {
    let mut request = create_request(&[U2F_SIGN_KEY_HANDLE]);
    request.app_id = Some(APP_ID.to_string());
    request.alternative_application_parameter = Some(alternative_parameter());
    let device = MockFidoDevice::make_ctap();
    {
        let mut device = device.borrow_mut();
        // The device supports both CTAP2 and U2F, so a CTAP2 request is tried first.
        device.expect_request_and_respond_with(
            CTAP_SILENT_GET_ASSERTION_REQUEST,
            Some(&[CtapDeviceResponseCode::Ctap2ErrNoCredentials as u8]),
        );
        // After falling back to U2F, the alternative application parameter is
        // rejected, then the primary one is tried.
        device.expect_winked_at_least_once();
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU_WITH_ALTERNATIVE_APPLICATION_PARAMETER,
            Some(U2F_WRONG_DATA_APDU_RESPONSE),
        );
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU,
            Some(APDU_ENCODED_NO_ERROR_SIGN_RESPONSE),
        );
    }
    let outcome = get_assertion(&device, request);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
}

#[test]
fn avoid_silent_sign_in_for_ctap_only_device() {
    let mut request = create_request(&[U2F_SIGN_KEY_HANDLE]);
    request.app_id = Some(APP_ID.to_string());
    request.alternative_application_parameter = Some(alternative_parameter());
    let device =
        MockFidoDevice::make_ctap_with_info(Some(TEST_CTAP2_ONLY_AUTHENTICATOR_GET_INFO_RESPONSE));
    device.borrow_mut().expect_request_and_respond_with(
        CTAP_GET_ASSERTION_REQUEST,
        Some(&[CtapDeviceResponseCode::Ctap2ErrOther as u8]),
    );
    let outcome = get_assertion(&device, request);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Ctap2ErrOther);
}

#[test]
fn silent_pre_flight_omits_extensions_and_preserves_pin_auth() {
    let unrecognized =
        PublicKeyCredentialDescriptor::new(CredentialType::PublicKey, vec![1, 2, 3, 4]);
    let matching = PublicKeyCredentialDescriptor::new(
        CredentialType::PublicKey,
        TEST_GET_ASSERTION_CREDENTIAL_ID.to_vec(),
    );
    let mut request = CtapGetAssertionRequest::new(
        &ReferencePrimitives,
        RELYING_PARTY_ID.to_string(),
        CLIENT_DATA_JSON.to_string(),
    );
    request.allow_list = vec![unrecognized.clone(), matching.clone()];
    request.pin_auth = Some(vec![0xaa, 0xbb, 0xcc, 0xdd]);
    request.pin_protocol = Some(PinUvAuthProtocol::V2);
    request.large_blob_key = true;
    request.get_cred_blob = true;
    let mut x962 = [0u8; P256_X962_LENGTH];
    x962[0] = 0x04;
    request.hmac_secret = Some(HmacSecret::new(x962, &[1, 2, 3, 4], &[5, 6, 7, 8], None));

    // The probes carry no extensions. The pin auth is kept.
    let mut expected_silent_1 = CtapGetAssertionRequest::new(
        &ReferencePrimitives,
        RELYING_PARTY_ID.to_string(),
        CLIENT_DATA_JSON.to_string(),
    );
    expected_silent_1.allow_list = vec![unrecognized.clone()];
    expected_silent_1.user_presence_required = false;
    expected_silent_1.user_verification = UserVerificationRequirement::Discouraged;
    expected_silent_1.pin_auth = request.pin_auth.clone();
    expected_silent_1.pin_protocol = request.pin_protocol;
    let mut expected_silent_2 = expected_silent_1.clone();
    expected_silent_2.allow_list = vec![matching.clone()];
    let mut expected_final = request.clone();
    expected_final.allow_list = vec![matching];

    let device = make_single_credential_batch_ctap_device();
    {
        let mut device = device.borrow_mut();
        device.expect_request_and_respond_with(
            &encode_ctap_request(&expected_silent_1),
            Some(&[CtapDeviceResponseCode::Ctap2ErrNoCredentials as u8]),
        );
        device.expect_request_and_respond_with(
            &encode_ctap_request(&expected_silent_2),
            Some(TEST_GET_ASSERTION_RESPONSE),
        );
        device.expect_request_and_respond_with(
            &encode_ctap_request(&expected_final),
            Some(TEST_GET_ASSERTION_RESPONSE),
        );
    }
    let outcome = get_assertion(&device, request);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
    assert_eq!(outcome.responses.len(), 1);
}

#[test]
fn silent_pre_flight_without_pin_auth_omits_pin_protocol_uv_and_extensions() {
    let matching = PublicKeyCredentialDescriptor::new(
        CredentialType::PublicKey,
        TEST_GET_ASSERTION_CREDENTIAL_ID.to_vec(),
    );
    let other = PublicKeyCredentialDescriptor::new(CredentialType::PublicKey, vec![1, 2, 3, 4]);
    let mut request = CtapGetAssertionRequest::new(
        &ReferencePrimitives,
        RELYING_PARTY_ID.to_string(),
        String::new(),
    );
    request.client_data_hash = [0x42; 32];
    request.allow_list = vec![matching.clone(), other];
    request.user_verification = UserVerificationRequirement::Required;
    // The pin protocol is set without a pin auth, as with a PRF without UV.
    request.pin_protocol = Some(PinUvAuthProtocol::V2);
    request.large_blob_extension_read = true;

    let mut expected_silent = CtapGetAssertionRequest::new(
        &ReferencePrimitives,
        RELYING_PARTY_ID.to_string(),
        String::new(),
    );
    expected_silent.client_data_hash = request.client_data_hash;
    expected_silent.allow_list = vec![matching.clone()];
    expected_silent.user_presence_required = false;
    expected_silent.user_verification = UserVerificationRequirement::Discouraged;
    let mut expected_final = request.clone();
    expected_final.allow_list = vec![matching];

    let device = make_single_credential_batch_ctap_device();
    {
        let mut device = device.borrow_mut();
        device.expect_request_and_respond_with(
            &encode_ctap_request(&expected_silent),
            Some(TEST_GET_ASSERTION_RESPONSE),
        );
        device.expect_request_and_respond_with(
            &encode_ctap_request(&expected_final),
            Some(TEST_GET_ASSERTION_RESPONSE),
        );
    }
    let outcome = get_assertion(&device, request);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
    assert_eq!(outcome.responses.len(), 1);
}
