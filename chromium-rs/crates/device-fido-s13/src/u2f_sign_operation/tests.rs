// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`U2fSignOperation`], ported from
//! `device/fido/u2f_sign_operation_unittest.cc`.
//!
//! The C++ tests use `MockFidoDevice`, which is not ported in this crate, so
//! [`MockU2fDevice`] stands in for it. Like the C++ mock, it takes the
//! expected commands in order, and answers each one on a later task. Its
//! winks run the callback at once. The key library is [`DerKeyLibrary`], which
//! checks only that the signature is one DER SEQUENCE of two INTEGERs, the one
//! thing the sign operation asks of the library.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use crypto_s1::primitives::Primitives;
use crypto_s1::reference::ReferencePrimitives;
use device_fido_s1::fido_constants::CtapDeviceResponseCode;
use device_fido_s1::fido_types::CredentialType;
use device_fido_s4::authenticator_get_assertion_response::AuthenticatorGetAssertionResponse;
use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
use device_fido_s6::ctap_get_assertion_request::CtapGetAssertionRequest;
use device_fido_s8::device_operation::GenericDeviceOperation;

use super::{U2fSignOperation, U2fSignOperationResult, U2F_SIGN_OPERATION_HISTOGRAM};
use crate::test_data::{
    ALTERNATIVE_APPLICATION_PARAMETER, APDU_ENCODED_NO_ERROR_REGISTER_RESPONSE,
    APDU_ENCODED_NO_ERROR_SIGN_RESPONSE, APP_ID, CLIENT_DATA_JSON, KEY_HANDLE_ALPHA,
    KEY_HANDLE_BETA, RELYING_PARTY_ID, TEST_CORRUPTED_U2F_SIGN_RESPONSE,
    U2F_CONDITION_NOT_SATISFIED_APDU_RESPONSE, U2F_FAKE_REGISTER_COMMAND,
    U2F_KEY_HANDLE_SIZE_APDU_RESPONSE, U2F_SIGNATURE, U2F_SIGN_COMMAND_APDU,
    U2F_SIGN_COMMAND_APDU_WITH_ALTERNATIVE_APPLICATION_PARAMETER,
    U2F_SIGN_COMMAND_APDU_WITH_KEY_ALPHA, U2F_SIGN_COMMAND_APDU_WITH_KEY_BETA, U2F_SIGN_KEY_HANDLE,
    U2F_WRONG_DATA_APDU_RESPONSE,
};
use crate::test_support::{run_tasks, DerKeyLibrary, MockFidoDevice};

/// `CtapGetAssertionRequest(kRelyingPartyId, kClientDataJson)` with the allow
/// list of `key_handles`.
fn create_sign_request(key_handles: &[&[u8]]) -> CtapGetAssertionRequest {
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

/// What a sign operation reported.
struct Outcome {
    code: CtapDeviceResponseCode,
    response: Option<AuthenticatorGetAssertionResponse>,
}

/// `TestSignFuture` and the device of the C++ fixture: a device that winks,
/// and that is scripted with the commands of the test.
fn new_device() -> Rc<RefCell<MockFidoDevice>> {
    let device = MockFidoDevice::make_u2f();
    device.borrow_mut().expect_winked_at_least_once();
    device
}

/// Starts a sign operation for `request` on `device`, and returns what it
/// reported. The operation is kept alive until the tasks have run.
fn sign(
    device: &Rc<RefCell<MockFidoDevice>>,
    request: CtapGetAssertionRequest,
    histograms: &Histograms,
) -> Outcome {
    let slot: Rc<RefCell<Option<Outcome>>> = Rc::new(RefCell::new(None));
    let callback_slot = slot.clone();
    let primitives: Rc<dyn Primitives> = Rc::new(ReferencePrimitives);
    let operation = U2fSignOperation::new(
        device.clone(),
        Rc::new(DerKeyLibrary),
        primitives,
        histograms.clone(),
        request,
        Box::new(move |code, response| {
            *callback_slot.borrow_mut() = Some(Outcome { code, response });
        }),
    );
    operation.borrow_mut().start();
    run_tasks();
    let outcome = slot.borrow_mut().take();
    device.borrow().verify();
    outcome.expect("the sign operation reported a result")
}

/// `ExpectHistogram(result)`: the histogram has exactly this one sample.
fn expect_histogram(histograms: &Histograms, result: U2fSignOperationResult) {
    assert_eq!(
        histograms.samples(U2F_SIGN_OPERATION_HISTOGRAM),
        vec![result as i64]
    );
}

/// The signature and the key handle of a successful response.
fn assert_signed_with_key_handle(outcome: &Outcome, key_handle: &[u8]) {
    let response = outcome
        .response
        .as_ref()
        .expect("the response of a success");
    assert_eq!(response.signature, U2F_SIGNATURE);
    let credential = response
        .credential
        .as_ref()
        .expect("the response has a credential");
    assert_eq!(credential.id, key_handle);
}

/// The alternative application parameter of the test data, as an array.
fn alternative_parameter_bytes() -> [u8; 32] {
    ALTERNATIVE_APPLICATION_PARAMETER
        .try_into()
        .expect("the alternative application parameter is 32 bytes")
}

#[test]
fn sign_success() {
    let request = create_sign_request(&[U2F_SIGN_KEY_HANDLE]);
    let device = new_device();
    device.borrow_mut().expect_request_and_respond_with(
        U2F_SIGN_COMMAND_APDU,
        Some(APDU_ENCODED_NO_ERROR_SIGN_RESPONSE),
    );
    let histograms = Histograms::default();
    let outcome = sign(&device, request, &histograms);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
    assert_signed_with_key_handle(&outcome, U2F_SIGN_KEY_HANDLE);
    expect_histogram(&histograms, U2fSignOperationResult::Success);
}

#[test]
fn sign_success_with_fake_device() {
    // The C++ test signs with a VirtualU2fDevice that has a registration for
    // this credential ID. Here the scripted device answers the sign command for
    // it, with the user presence flag and the counter 1, as the virtual device
    // does. As in the C++ test, the signature is not checked.
    const CREDENTIAL_ID: &[u8] = &[1, 2, 3, 4];
    // The sign command for the key handle {1, 2, 3, 4}: the challenge and the
    // application parameter of the test data, then the key handle.
    let mut command = vec![0x00, 0x02, 0x03, 0x00, 0x00, 0x00, 0x45];
    command.extend_from_slice(&U2F_SIGN_COMMAND_APDU[7..71]);
    command.extend_from_slice(&[0x04, 0x01, 0x02, 0x03, 0x04, 0x00, 0x00]);
    // The response: the flags, the counter 1, the signature and the status.
    let mut response = vec![0x01, 0x00, 0x00, 0x00, 0x01];
    response.extend_from_slice(U2F_SIGNATURE);
    response.extend_from_slice(&[0x90, 0x00]);

    let request = create_sign_request(&[CREDENTIAL_ID]);
    let device = new_device();
    device
        .borrow_mut()
        .expect_request_and_respond_with(&command, Some(&response));
    let histograms = Histograms::default();
    let outcome = sign(&device, request, &histograms);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
    let response = outcome
        .response
        .as_ref()
        .expect("the response of a success");
    assert_eq!(
        response
            .credential
            .as_ref()
            .map(|credential| credential.id.as_slice()),
        Some(CREDENTIAL_ID)
    );
    // Just a sanity check, as in the C++ test: the authenticator data is at
    // most 32 + 1 + 4 + 8 bytes, with the user presence flag and the counter.
    let authenticator_data = response.authenticator_data.serialize_to_byte_array();
    assert!(authenticator_data.len() <= 32 + 1 + 4 + 8);
    assert_eq!(authenticator_data[32], 0x01); // UP flag
    assert_eq!(authenticator_data[36], 1); // counter
    expect_histogram(&histograms, U2fSignOperationResult::Success);
}

#[test]
fn delayed_success() {
    let request = create_sign_request(&[U2F_SIGN_KEY_HANDLE]);
    // The device times out waiting for a touch once before it signs.
    let device = new_device();
    device.borrow_mut().expect_request_and_respond_with(
        U2F_SIGN_COMMAND_APDU,
        Some(U2F_CONDITION_NOT_SATISFIED_APDU_RESPONSE),
    );
    device.borrow_mut().expect_request_and_respond_with(
        U2F_SIGN_COMMAND_APDU,
        Some(APDU_ENCODED_NO_ERROR_SIGN_RESPONSE),
    );
    let histograms = Histograms::default();
    let outcome = sign(&device, request, &histograms);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
    assert_signed_with_key_handle(&outcome, U2F_SIGN_KEY_HANDLE);
    expect_histogram(&histograms, U2fSignOperationResult::Success);
}

#[test]
fn multiple_handles() {
    // Two wrong keys followed by a correct key ensuring the wrong keys will be
    // tested first.
    let request = create_sign_request(&[KEY_HANDLE_ALPHA, KEY_HANDLE_BETA, U2F_SIGN_KEY_HANDLE]);
    let device = new_device();
    {
        let mut device = device.borrow_mut();
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU_WITH_KEY_ALPHA,
            Some(U2F_WRONG_DATA_APDU_RESPONSE),
        );
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU_WITH_KEY_BETA,
            Some(U2F_WRONG_DATA_APDU_RESPONSE),
        );
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU,
            Some(APDU_ENCODED_NO_ERROR_SIGN_RESPONSE),
        );
    }
    let histograms = Histograms::default();
    let outcome = sign(&device, request, &histograms);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
    assert_signed_with_key_handle(&outcome, U2F_SIGN_KEY_HANDLE);
    expect_histogram(&histograms, U2fSignOperationResult::Success);
}

#[test]
fn multiple_handles_length_error() {
    // One wrong key that responds with key handle length followed by a correct
    // key.
    let request = create_sign_request(&[KEY_HANDLE_ALPHA, U2F_SIGN_KEY_HANDLE]);
    let device = new_device();
    {
        let mut device = device.borrow_mut();
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU_WITH_KEY_ALPHA,
            Some(U2F_KEY_HANDLE_SIZE_APDU_RESPONSE),
        );
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU,
            Some(APDU_ENCODED_NO_ERROR_SIGN_RESPONSE),
        );
    }
    let histograms = Histograms::default();
    let outcome = sign(&device, request, &histograms);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
    assert_signed_with_key_handle(&outcome, U2F_SIGN_KEY_HANDLE);
    expect_histogram(&histograms, U2fSignOperationResult::Success);
}

#[test]
fn fake_enroll() {
    // No key handle is recognized, so the device is asked for a fake
    // enrollment, which it answers.
    let request = create_sign_request(&[KEY_HANDLE_ALPHA, KEY_HANDLE_BETA]);
    let device = MockFidoDevice::make_u2f();
    device.borrow_mut().expect_winked_at_least_once();
    {
        let mut device = device.borrow_mut();
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU_WITH_KEY_ALPHA,
            Some(U2F_WRONG_DATA_APDU_RESPONSE),
        );
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU_WITH_KEY_BETA,
            Some(U2F_WRONG_DATA_APDU_RESPONSE),
        );
        device.expect_request_and_respond_with(
            U2F_FAKE_REGISTER_COMMAND,
            Some(APDU_ENCODED_NO_ERROR_REGISTER_RESPONSE),
        );
    }
    let histograms = Histograms::default();
    let outcome = sign(&device, request, &histograms);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Ctap2ErrNoCredentials);
    assert!(outcome.response.is_none());
    expect_histogram(&histograms, U2fSignOperationResult::NoCredentials);
}

#[test]
fn delayed_fake_enrollment() {
    // Simulates a device that times out waiting for user presence during fake
    // enrollment. The enrollment is retried.
    let request = create_sign_request(&[U2F_SIGN_KEY_HANDLE]);
    let device = new_device();
    {
        let mut device = device.borrow_mut();
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU,
            Some(U2F_WRONG_DATA_APDU_RESPONSE),
        );
        device.expect_request_and_respond_with(
            U2F_FAKE_REGISTER_COMMAND,
            Some(U2F_CONDITION_NOT_SATISFIED_APDU_RESPONSE),
        );
        device.expect_request_and_respond_with(
            U2F_FAKE_REGISTER_COMMAND,
            Some(APDU_ENCODED_NO_ERROR_REGISTER_RESPONSE),
        );
    }
    let histograms = Histograms::default();
    let outcome = sign(&device, request, &histograms);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Ctap2ErrNoCredentials);
    assert!(outcome.response.is_none());
    expect_histogram(&histograms, U2fSignOperationResult::NoCredentials);
}

#[test]
fn fake_enroll_erroring_out() {
    // The device errors out on all requests, including the sign request and
    // the fake enrollment. The device is abandoned.
    let request = create_sign_request(&[U2F_SIGN_KEY_HANDLE]);
    let device = new_device();
    {
        let mut device = device.borrow_mut();
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU,
            Some(U2F_WRONG_DATA_APDU_RESPONSE),
        );
        device.expect_request_and_respond_with(
            U2F_FAKE_REGISTER_COMMAND,
            Some(U2F_WRONG_DATA_APDU_RESPONSE),
        );
    }
    let histograms = Histograms::default();
    let outcome = sign(&device, request, &histograms);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Ctap2ErrOther);
    assert!(outcome.response.is_none());
    expect_histogram(&histograms, U2fSignOperationResult::FatalError);
}

#[test]
fn sign_with_corrupted_response() {
    // The device reports success, but the response does not parse.
    let request = create_sign_request(&[U2F_SIGN_KEY_HANDLE]);
    let device = new_device();
    device.borrow_mut().expect_request_and_respond_with(
        U2F_SIGN_COMMAND_APDU,
        Some(TEST_CORRUPTED_U2F_SIGN_RESPONSE),
    );
    let histograms = Histograms::default();
    let outcome = sign(&device, request, &histograms);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Ctap2ErrOther);
    assert!(outcome.response.is_none());
    expect_histogram(&histograms, U2fSignOperationResult::FatalError);
}

#[test]
fn alternative_application_parameter() {
    let mut request = create_sign_request(&[U2F_SIGN_KEY_HANDLE]);
    request.app_id = Some(APP_ID.to_string());
    request.alternative_application_parameter = Some(alternative_parameter_bytes());
    let device = new_device();
    // The first request uses the alternative application parameter.
    device.borrow_mut().expect_request_and_respond_with(
        U2F_SIGN_COMMAND_APDU_WITH_ALTERNATIVE_APPLICATION_PARAMETER,
        Some(APDU_ENCODED_NO_ERROR_SIGN_RESPONSE),
    );
    let histograms = Histograms::default();
    let outcome = sign(&device, request, &histograms);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
    let response = outcome
        .response
        .as_ref()
        .expect("the response of a success");
    assert_eq!(response.signature, U2F_SIGNATURE);
    assert_eq!(
        response.authenticator_data.application_parameter(),
        &alternative_parameter_bytes()
    );
    expect_histogram(&histograms, U2fSignOperationResult::Success);
}

/// A regression test in response to https://crbug.com/833398.
#[test]
fn alternative_application_parameter_rejection() {
    let mut request = create_sign_request(&[U2F_SIGN_KEY_HANDLE]);
    request.app_id = Some(APP_ID.to_string());
    request.alternative_application_parameter = Some(alternative_parameter_bytes());
    let device = new_device();
    {
        let mut device = device.borrow_mut();
        // The alternative application parameter is rejected.
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU_WITH_ALTERNATIVE_APPLICATION_PARAMETER,
            Some(U2F_WRONG_DATA_APDU_RESPONSE),
        );
        // Then the primary application parameter is tried, and rejected too.
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU,
            Some(U2F_WRONG_DATA_APDU_RESPONSE),
        );
        // The second rejection triggers a bogus register command, which is
        // rejected as well, so the device is abandoned.
        device.expect_request_and_respond_with(
            U2F_FAKE_REGISTER_COMMAND,
            Some(U2F_WRONG_DATA_APDU_RESPONSE),
        );
    }
    let histograms = Histograms::default();
    let outcome = sign(&device, request, &histograms);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Ctap2ErrOther);
    assert!(outcome.response.is_none());
    expect_histogram(&histograms, U2fSignOperationResult::FatalError);
}

/// Chrome retries when a low level error happens.
#[test]
fn low_level_error_retries() {
    let request = create_sign_request(&[U2F_SIGN_KEY_HANDLE]);
    // The device throws a low level error before it signs.
    let device = new_device();
    {
        let mut device = device.borrow_mut();
        device.expect_request_and_respond_with(U2F_SIGN_COMMAND_APDU, None);
        device.expect_request_and_respond_with(
            U2F_SIGN_COMMAND_APDU,
            Some(APDU_ENCODED_NO_ERROR_SIGN_RESPONSE),
        );
    }
    let histograms = Histograms::default();
    let outcome = sign(&device, request, &histograms);
    assert_eq!(outcome.code, CtapDeviceResponseCode::Success);
    assert_signed_with_key_handle(&outcome, U2F_SIGN_KEY_HANDLE);
    expect_histogram(
        &histograms,
        U2fSignOperationResult::LowLevelErrorThenSuccess,
    );
}
