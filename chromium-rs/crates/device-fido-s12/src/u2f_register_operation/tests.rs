// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `u2f_register_operation`, ported from
//! `device/fido/u2f_register_operation_unittest.cc`.
//!
//! The device is `MockFidoDevice` of this crate, which answers in order, as
//! the C++ mock does. The register response is parsed with `PointKeyLibrary`,
//! and the hashes are the real SHA-256 of `crypto_s1::reference`.

use std::cell::RefCell;
use std::rc::Rc;

use crypto_s1::reference::ReferencePrimitives;
use device_fido_s1::fido_constants::CtapDeviceResponseCode;
use device_fido_s1::fido_types::AttestationConveyancePreference;
use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
use device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity;
use device_fido_s5::public_key_credential_params::{CredentialInfo, PublicKeyCredentialParams};
use device_fido_s5::public_key_credential_rp_entity::PublicKeyCredentialRpEntity;
use device_fido_s6::authenticator_make_credential_response::AuthenticatorMakeCredentialResponse;
use device_fido_s7::ctap_make_credential_request::CtapMakeCredentialRequest;
use device_fido_s8::device_operation::DeviceResponseCallback;
use device_fido_s8::fido_device::FidoDevice;

use super::*;
use crate::test_data::{
    APDU_ENCODED_NO_ERROR_REGISTER_RESPONSE, APDU_ENCODED_NO_ERROR_SIGN_RESPONSE, CLIENT_DATA_JSON,
    KEY_HANDLE_ALPHA, KEY_HANDLE_BETA, KEY_HANDLE_GAMMA, RELYING_PARTY_ID,
    TEST_U2F_REGISTER_RESPONSE, U2F_CONDITION_NOT_SATISFIED_APDU_RESPONSE,
    U2F_REGISTER_COMMAND_APDU, U2F_REGISTER_COMMAND_APDU_WITH_INDIVIDUAL_ATTESTATION,
    U2F_SIGN_COMMAND_APDU_WITH_KEY_ALPHA_AND_BOGUS_CHALLENGE,
    U2F_SIGN_COMMAND_APDU_WITH_KEY_BETA_AND_BOGUS_CHALLENGE,
    U2F_SIGN_COMMAND_APDU_WITH_KEY_GAMMA_AND_BOGUS_CHALLENGE, U2F_SIGN_KEY_HANDLE,
    U2F_WRONG_DATA_APDU_RESPONSE, U2F_WRONG_LENGTH_APDU_RESPONSE, USER_ID,
};
use crate::test_device::{run_all_tasks, MockFidoDevice};
use crate::test_support::PointKeyLibrary;

/// A register operation of the tests.
type Operation = Rc<RefCell<U2fRegisterOperation<(), PointKeyLibrary>>>;

/// The outcome of a register operation: the code, and the response.
type Outcome = Option<(
    CtapDeviceResponseCode,
    Option<AuthenticatorMakeCredentialResponse>,
)>;

fn create_register_request(
    registered_keys: Vec<PublicKeyCredentialDescriptor>,
    is_individual_attestation: bool,
) -> CtapMakeCredentialRequest<()> {
    let mut request = CtapMakeCredentialRequest::new(
        &ReferencePrimitives,
        CLIENT_DATA_JSON.to_string(),
        PublicKeyCredentialRpEntity {
            id: RELYING_PARTY_ID.to_string(),
            name: None,
        },
        PublicKeyCredentialUserEntity::new(USER_ID.to_vec()),
        PublicKeyCredentialParams::new(vec![CredentialInfo {
            // The C++ default of CredentialInfo: a public key with ES256.
            credential_type: device_fido_s1::fido_types::CredentialType::PublicKey,
            algorithm: device_fido_s1::fido_constants::CoseAlgorithmIdentifier::Es256 as i32,
        }]),
    );
    request.exclude_list = registered_keys;
    if is_individual_attestation {
        request.attestation_preference =
            AttestationConveyancePreference::EnterpriseApprovedByBrowser;
    }
    request
}

fn create_register_request_without_keys() -> CtapMakeCredentialRequest<()> {
    create_register_request(Vec::new(), false)
}

fn key_handle(id: &[u8]) -> PublicKeyCredentialDescriptor {
    PublicKeyCredentialDescriptor::new(
        device_fido_s1::fido_types::CredentialType::PublicKey,
        id.to_vec(),
    )
}

/// Starts a register operation on `device` with `request`, and runs it to
/// the end. Returns the outcome, which the callback records.
fn register(
    device: Rc<RefCell<dyn FidoDevice>>,
    request: CtapMakeCredentialRequest<()>,
) -> (Rc<RefCell<Option<Outcome>>>, Operation) {
    let outcome: Rc<RefCell<Option<Outcome>>> = Rc::new(RefCell::new(None));
    let sink = outcome.clone();
    let callback: DeviceResponseCallback<AuthenticatorMakeCredentialResponse> =
        Box::new(move |code, response| {
            *sink.borrow_mut() = Some(Some((code, response)));
        });
    let operation = U2fRegisterOperation::new(
        device,
        Rc::new(PointKeyLibrary),
        Rc::new(ReferencePrimitives),
        request,
        callback,
    );
    operation.borrow_mut().start();
    run_all_tasks();
    (outcome, operation)
}

/// The outcome of a finished operation, which must have one.
fn finished(
    outcome: &Rc<RefCell<Option<Outcome>>>,
) -> (
    CtapDeviceResponseCode,
    Option<AuthenticatorMakeCredentialResponse>,
) {
    outcome
        .borrow_mut()
        .take()
        .expect("the operation finished")
        .expect("the callback ran once with a result")
}

fn credential_id(response: &AuthenticatorMakeCredentialResponse) -> &[u8] {
    response
        .attestation_object
        .authenticator_data()
        .attested_data()
        .expect("attested data")
        .credential_id()
}

#[test]
fn test_register_success() {
    let device = MockFidoDevice::make_u2f();
    device.borrow_mut().expect_winked_at_least_once();
    device.borrow_mut().expect_request_and_respond_with(
        U2F_REGISTER_COMMAND_APDU,
        Some(APDU_ENCODED_NO_ERROR_REGISTER_RESPONSE.to_vec()),
    );

    let (outcome, _operation) = register(device.clone(), create_register_request_without_keys());
    let (code, response) = finished(&outcome);
    device.borrow().verify();

    assert_eq!(code, CtapDeviceResponseCode::Success);
    let response = response.expect("a registration response");
    assert_eq!(credential_id(&response), U2F_SIGN_KEY_HANDLE);
}

/// The registration response of the fake: the U2F response of the test data
/// with a 32-byte key handle in place of the 64-byte one. The rest of the
/// response, the public key and the attestation certificate, is unchanged.
fn fake_register_response() -> Vec<u8> {
    let data = TEST_U2F_REGISTER_RESPONSE;
    assert_eq!(data[66], 64, "the test data has a 64-byte key handle");
    let mut response = vec![data[0]];
    response.extend_from_slice(&data[1..66]);
    response.push(32);
    response.extend_from_slice(&[0xab; 32]);
    response.extend_from_slice(&data[66 + 1 + 64..]);
    response.extend_from_slice(&[0x90, 0x00]);
    response
}

/// The C++ test runs `VirtualU2fDevice`. That device's FidoDevice adapter is
/// not in this crate, so the fake is a `MockFidoDevice` with a canned response,
/// and the test checks what the C++ check checks: success, and a 32-byte
/// credential ID.
#[test]
fn test_register_success_with_fake() {
    let device = MockFidoDevice::make_u2f();
    device.borrow_mut().expect_winked_at_least_once();
    device
        .borrow_mut()
        .expect_request_and_respond_with(U2F_REGISTER_COMMAND_APDU, Some(fake_register_response()));

    let (outcome, _operation) = register(device.clone(), create_register_request_without_keys());
    let (code, response) = finished(&outcome);
    device.borrow().verify();

    assert_eq!(code, CtapDeviceResponseCode::Success);
    let response = response.expect("a registration response");
    assert_eq!(credential_id(&response).len(), 32);
}

#[test]
fn test_delayed_success() {
    let device = MockFidoDevice::make_u2f();
    device.borrow_mut().expect_winked_at_least_once();
    // The device errors out once while it waits for user presence, then
    // registers on the retry.
    device.borrow_mut().expect_request_and_respond_with(
        U2F_REGISTER_COMMAND_APDU,
        Some(U2F_CONDITION_NOT_SATISFIED_APDU_RESPONSE.to_vec()),
    );
    device.borrow_mut().expect_request_and_respond_with(
        U2F_REGISTER_COMMAND_APDU,
        Some(APDU_ENCODED_NO_ERROR_REGISTER_RESPONSE.to_vec()),
    );

    let (outcome, _operation) = register(device.clone(), create_register_request_without_keys());
    let (code, response) = finished(&outcome);
    device.borrow().verify();

    assert_eq!(code, CtapDeviceResponseCode::Success);
    let response = response.expect("a registration response");
    assert_eq!(credential_id(&response), U2F_SIGN_KEY_HANDLE);
}

#[test]
fn test_registration_with_exclusion_list() {
    let request = create_register_request(
        vec![key_handle(KEY_HANDLE_ALPHA), key_handle(KEY_HANDLE_BETA)],
        false,
    );
    let device = MockFidoDevice::make_u2f();
    device.borrow_mut().expect_winked_at_least_once();
    // Two sign-ins with bogus challenges, for handles that the authenticator
    // did not create, and then the registration.
    device.borrow_mut().expect_request_and_respond_with(
        U2F_SIGN_COMMAND_APDU_WITH_KEY_ALPHA_AND_BOGUS_CHALLENGE,
        Some(U2F_WRONG_DATA_APDU_RESPONSE.to_vec()),
    );
    device.borrow_mut().expect_request_and_respond_with(
        U2F_SIGN_COMMAND_APDU_WITH_KEY_BETA_AND_BOGUS_CHALLENGE,
        Some(U2F_WRONG_LENGTH_APDU_RESPONSE.to_vec()),
    );
    device.borrow_mut().expect_request_and_respond_with(
        U2F_REGISTER_COMMAND_APDU,
        Some(APDU_ENCODED_NO_ERROR_REGISTER_RESPONSE.to_vec()),
    );

    let (outcome, _operation) = register(device.clone(), request);
    let (code, response) = finished(&outcome);
    device.borrow().verify();

    let response = response.expect("a registration response");
    assert_eq!(code, CtapDeviceResponseCode::Success);
    assert_eq!(credential_id(&response), U2F_SIGN_KEY_HANDLE);
}

#[test]
fn test_registration_with_duplicate_handle() {
    // Simulate two unknown key handles followed by a duplicate key.
    let request = create_register_request(
        vec![
            key_handle(KEY_HANDLE_ALPHA),
            key_handle(KEY_HANDLE_BETA),
            key_handle(KEY_HANDLE_GAMMA),
        ],
        false,
    );
    let device = MockFidoDevice::make_u2f();
    device.borrow_mut().expect_winked_at_least_once();
    // The first two keys return SW_WRONG_DATA. The duplicate key handle
    // returns SW_NO_ERROR, so user presence has already been collected, and
    // the request ends with Ctap2ErrCredentialExcluded.
    device.borrow_mut().expect_request_and_respond_with(
        U2F_SIGN_COMMAND_APDU_WITH_KEY_ALPHA_AND_BOGUS_CHALLENGE,
        Some(U2F_WRONG_DATA_APDU_RESPONSE.to_vec()),
    );
    device.borrow_mut().expect_request_and_respond_with(
        U2F_SIGN_COMMAND_APDU_WITH_KEY_BETA_AND_BOGUS_CHALLENGE,
        Some(U2F_WRONG_DATA_APDU_RESPONSE.to_vec()),
    );
    // The signature in the response is intentionally incorrect, since nothing
    // depends on it.
    device.borrow_mut().expect_request_and_respond_with(
        U2F_SIGN_COMMAND_APDU_WITH_KEY_GAMMA_AND_BOGUS_CHALLENGE,
        Some(APDU_ENCODED_NO_ERROR_SIGN_RESPONSE.to_vec()),
    );

    let (outcome, _operation) = register(device.clone(), request);
    let (code, response) = finished(&outcome);
    device.borrow().verify();

    assert_eq!(code, CtapDeviceResponseCode::Ctap2ErrCredentialExcluded);
    assert!(response.is_none());
}

#[test]
fn test_individual_attestation() {
    // The individual attestation flag is reflected in the registration APDU.
    for individual_attestation in [false, true] {
        let request = create_register_request(Vec::new(), individual_attestation);
        let device = MockFidoDevice::make_u2f();
        device.borrow_mut().expect_winked_at_least_once();
        device.borrow_mut().expect_request_and_respond_with(
            if individual_attestation {
                U2F_REGISTER_COMMAND_APDU_WITH_INDIVIDUAL_ATTESTATION
            } else {
                U2F_REGISTER_COMMAND_APDU
            },
            Some(APDU_ENCODED_NO_ERROR_REGISTER_RESPONSE.to_vec()),
        );

        let (outcome, _operation) = register(device.clone(), request);
        let (code, response) = finished(&outcome);
        device.borrow().verify();

        assert_eq!(
            code,
            CtapDeviceResponseCode::Success,
            "{individual_attestation}"
        );
        let response = response.expect("a registration response");
        assert_eq!(credential_id(&response), U2F_SIGN_KEY_HANDLE);
    }
}

/// The device answers inside the call that sends the command. The operation
/// must not be borrowed at that point, so the answer is handled later.
#[test]
fn test_answer_inside_device_call() {
    let device = MockFidoDevice::make_u2f();
    device.borrow_mut().respond_at_once = true;
    device.borrow_mut().expect_winked_at_least_once();
    device.borrow_mut().expect_request_and_respond_with(
        U2F_REGISTER_COMMAND_APDU,
        Some(APDU_ENCODED_NO_ERROR_REGISTER_RESPONSE.to_vec()),
    );

    let (outcome, _operation) = register(device.clone(), create_register_request_without_keys());
    let (code, _response) = finished(&outcome);
    device.borrow().verify();

    assert_eq!(code, CtapDeviceResponseCode::Success);
}
