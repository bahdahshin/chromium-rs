// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `make_credential_task`, ported from
//! `device/fido/make_credential_task_unittest.cc`.
//!
//! The device is `MockFidoDevice` of this crate. The PIN environment is one
//! that no test of this file uses: no request here has a PIN or a PRF input,
//! so the protocol lookup panics if it is ever reached.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::strings::base64_decode;
use components_cbor_s1::reader::{Reader, CBOR_MAX_DEPTH};
use components_cbor_s1::values::{MapValue, Value, ValueView};
use components_cbor_s1::writer::{Writer, DEFAULT_MAX_NESTING_DEPTH};
use crypto_s1::primitives::Primitives;
use crypto_s1::reference::ReferencePrimitives;
use device_fido_s1::fido_constants::{CtapDeviceResponseCode, PinUvAuthProtocol};
use device_fido_s1::fido_types::{Ctap2Version, ProtocolVersion, UserVerificationRequirement};
use device_fido_s3::pin::PinEnvironment;
use device_fido_s3::pin_internal::{Protocol, ProtocolVersions};
use device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity;
use device_fido_s5::authenticator_get_info_response::AuthenticatorGetInfoResponse;
use device_fido_s5::authenticator_supported_options::{
    AuthenticatorSupportedOptions, ClientPinAvailability,
};
use device_fido_s5::public_key_credential_params::{CredentialInfo, PublicKeyCredentialParams};
use device_fido_s5::public_key_credential_rp_entity::PublicKeyCredentialRpEntity;
use device_fido_s6::authenticator_make_credential_response::AuthenticatorMakeCredentialResponse;
use device_fido_s7::ctap_make_credential_request::{
    CtapMakeCredentialRequest, MakeCredentialOptions,
};
use device_fido_s8::device_operation::DeviceResponseCallback;
use device_fido_s8::fido_device::FidoDevice;

use super::*;
use crate::test_data::{
    APDU_ENCODED_NO_ERROR_REGISTER_RESPONSE, CLIENT_DATA_JSON, RELYING_PARTY_ID,
    TEST_EC_PUBLIC_KEY_COSE, TEST_MAKE_CREDENTIAL_RESPONSE, U2F_REGISTER_COMMAND_APDU, USER_ID,
};
use crate::test_device::{run_all_tasks, MockFidoDevice};
use crate::test_support::PointKeyLibrary;

/// `AuthenticatorMakeCredential` (0x01).
const CTAP2_MAKE_CREDENTIAL: u8 = 0x01;
/// `AuthenticatorGetAssertion` (0x02).
const CTAP2_GET_ASSERTION: u8 = 0x02;
/// `CTAP2_ERR_NO_CREDENTIALS`: the status of a credential that is not on the
/// device.
const CTAP2_ERR_NO_CREDENTIALS: u8 = 0x2e;

/// The AAGUID of the device of the C++ tests.
const TEST_DEVICE_AAGUID: [u8; 16] = [
    0xF8, 0xA0, 0x11, 0xF3, 0x8C, 0x0A, 0x4D, 0x15, 0x80, 0x06, 0x17, 0x11, 0x1F, 0x9E, 0xDC, 0x7D,
];

/// A CTAP make-credential response with a largeBlob key, a largeBlob extension
/// and a PRF extension. Every value that must be redacted is the string
/// "secret". The response is not valid, which does not matter here.
const TEST_CTAP_MAKE_CREDENTIAL_RESPONSE: &str = concat!(
    "AKUBZG5vbmUCWJTEbO+CrRtUZHdZHQCLCHWew+bS7LTzlHS/",
    "6mlpkl0Dt10AAAAA6puNZk0BHSE85La0jLV11AAQICd/",
    "yty9fBbIZa7eL+",
    "4WpKUBAgMmIAEhWCCm7PMJaGqWTdGQn2Tae0XwaIwSQ13NK7BDQSUwBiot5yJYIAuec8BEHT",
    "Onn3BP942qdWBtSSUxVQoAYGKjVhQzf30hA2ZzZWNyZXQFZnNlY3JldAaiY3ByZqJnZW5hYm",
    "xlZPVncmVzdWx0c6FlZmlyc3Rmc2VjcmV0aWxhcmdlQmxvYmZzZWNyZXQ=",
);

/// A PIN environment for the tests, which send no PIN or PRF request.
struct NoPinEnvironment {
    primitives: ReferencePrimitives,
}

impl ProtocolVersions<()> for NoPinEnvironment {
    fn protocol_version(&self, _protocol: PinUvAuthProtocol) -> &dyn Protocol<()> {
        panic!("the make-credential tests send no PIN or PRF request");
    }
}

impl PinEnvironment<()> for NoPinEnvironment {
    fn primitives(&self) -> &dyn Primitives {
        &self.primitives
    }
}

type Task = MakeCredentialTask<(), PointKeyLibrary>;

/// The outcome of a task: its code and response, once the callback ran.
type Outcome = Option<(
    CtapDeviceResponseCode,
    Option<AuthenticatorMakeCredentialResponse>,
)>;

fn create_request(user_verification: UserVerificationRequirement) -> CtapMakeCredentialRequest<()> {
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
    request.user_verification = user_verification;
    request
}

/// The device info of a device with a PIN set, which supports U2F too.
fn pin_set_device_info() -> AuthenticatorGetInfoResponse {
    let mut info = AuthenticatorGetInfoResponse::new(
        BTreeSet::from([ProtocolVersion::Ctap2, ProtocolVersion::U2f]),
        BTreeSet::from([Ctap2Version::Ctap20]),
        TEST_DEVICE_AAGUID,
    );
    info.options = AuthenticatorSupportedOptions {
        client_pin_availability: ClientPinAvailability::SupportedAndPinSet,
        ..AuthenticatorSupportedOptions::default()
    };
    info
}

/// A task on `device` whose callback records its outcome. The task is not
/// started.
fn new_task(
    device: Rc<RefCell<dyn FidoDevice>>,
    request: CtapMakeCredentialRequest<()>,
) -> (Rc<RefCell<Task>>, Rc<RefCell<Outcome>>) {
    let outcome: Rc<RefCell<Outcome>> = Rc::new(RefCell::new(None));
    let sink = outcome.clone();
    let callback: DeviceResponseCallback<AuthenticatorMakeCredentialResponse> =
        Box::new(move |code, response| {
            *sink.borrow_mut() = Some((code, response));
        });
    let env = MakeCredentialEnv {
        lib: Rc::new(PointKeyLibrary),
        primitives: Rc::new(ReferencePrimitives),
        pin_env: Rc::new(NoPinEnvironment {
            primitives: ReferencePrimitives,
        }),
        features: Rc::new(FeatureList::default()),
    };
    let task = MakeCredentialTask::new(
        device,
        env,
        request,
        MakeCredentialOptions::default(),
        callback,
    );
    (task, outcome)
}

/// Starts a task on `device` with `request`, and runs it to the end.
fn run(
    device: Rc<RefCell<dyn FidoDevice>>,
    request: CtapMakeCredentialRequest<()>,
) -> (Rc<RefCell<Task>>, Rc<RefCell<Outcome>>) {
    let (task, outcome) = new_task(device, request);
    // The task is not borrowed while the tasks of the queue run.
    task.borrow_mut().start_task();
    run_all_tasks();
    (task, outcome)
}

/// The outcome of a task that must have finished.
fn finished(
    outcome: &Rc<RefCell<Outcome>>,
) -> (
    CtapDeviceResponseCode,
    Option<AuthenticatorMakeCredentialResponse>,
) {
    outcome.borrow_mut().take().expect("the callback ran")
}

#[test]
fn make_credential_success() {
    let device = MockFidoDevice::make_ctap(None);
    device.borrow_mut().expect_ctap2_command_and_respond_with(
        CTAP2_MAKE_CREDENTIAL,
        Some(TEST_MAKE_CREDENTIAL_RESPONSE.to_vec()),
    );

    let (_task, outcome) = run(
        device.clone(),
        create_request(UserVerificationRequirement::Discouraged),
    );
    let (code, response) = finished(&outcome);
    device.borrow().verify();

    assert_eq!(code, CtapDeviceResponseCode::Success);
    assert!(response.is_some());
    assert_eq!(device.borrow().supported_protocol(), ProtocolVersion::Ctap2);
    assert!(device.borrow().device_info().is_some());
}

/// The C++ test checks the device log for the redacted fields. The log text is
/// not produced here, so the test checks the redaction of the same fields, and
/// that the secret does not survive it.
#[test]
fn redact_log() {
    let response_bytes =
        base64_decode(TEST_CTAP_MAKE_CREDENTIAL_RESPONSE).expect("the test response is base64");
    let device = MockFidoDevice::make_ctap(None);
    device
        .borrow_mut()
        .expect_ctap2_command_and_respond_with(CTAP2_MAKE_CREDENTIAL, Some(response_bytes.clone()));

    let (_task, outcome) = run(
        device.clone(),
        create_request(UserVerificationRequirement::Discouraged),
    );
    let _ = finished(&outcome);
    device.borrow().verify();

    // The first byte is the status. The rest is the response map.
    let response =
        Reader::read(&response_bytes[1..], None, CBOR_MAX_DEPTH).expect("the response is CBOR");
    let redacted = redact_ctap_make_credential_response(&response);
    let map = redacted.get_map();

    // Signature.
    assert_eq!(
        map.get(&Value::from(3i64)),
        Some(&Value::from("[redacted]"))
    );
    // Large blob key.
    assert_eq!(
        map.get(&Value::from(5i64)),
        Some(&Value::from("[redacted]"))
    );
    // PRF.
    let extensions = map.get(&Value::from(6i64)).expect("extensions").get_map();
    let prf = extensions
        .get(&Value::from("prf"))
        .expect("PRF extension")
        .get_map();
    assert_eq!(prf.get(&Value::from("enabled")), Some(&Value::Bool(true)));
    assert_eq!(
        prf.get(&Value::from("results")),
        Some(&Value::from("[redacted]"))
    );
    // Large blob extension.
    assert_eq!(
        extensions.get(&Value::from("largeBlob")),
        Some(&Value::from("[redacted]"))
    );
    // The secret does not survive the redaction.
    let encoded = Writer::write(ValueView::from(&redacted), DEFAULT_MAX_NESTING_DEPTH)
        .expect("the redacted response encodes");
    assert!(!encoded.windows(6).any(|window| window == b"secret"));
}

/// A CTAP2 make-credential response in the "none" format, with a 32-byte
/// credential ID and the P-256 key of the test data. The C++ test uses the
/// virtual CTAP2 authenticator, which is not in this crate; this response
/// stands in for its answer.
fn fake_make_credential_response() -> Vec<u8> {
    let rp_id_hash = crypto_s1::hash::sha256(&ReferencePrimitives, RELYING_PARTY_ID.as_bytes());
    let mut auth_data = Vec::new();
    auth_data.extend_from_slice(&rp_id_hash);
    // User presence and attested credential data.
    auth_data.push(0x41);
    auth_data.extend_from_slice(&[0, 0, 0, 0]);
    auth_data.extend_from_slice(&TEST_DEVICE_AAGUID);
    auth_data.extend_from_slice(&[0x00, 0x20]);
    auth_data.extend_from_slice(&[0x5a; 32]);
    auth_data.extend_from_slice(TEST_EC_PUBLIC_KEY_COSE);

    let mut map = MapValue::new();
    map.insert(Value::from(1i64), Value::from("none"));
    map.insert(Value::from(2i64), Value::ByteString(auth_data));
    map.insert(Value::from(3i64), Value::Map(MapValue::new()));
    let mut response = vec![0x00];
    response.extend(
        Writer::write(ValueView::from(&Value::Map(map)), DEFAULT_MAX_NESTING_DEPTH)
            .expect("the response encodes"),
    );
    response
}

/// The C++ test uses the virtual CTAP2 authenticator. The fake answers with
/// `fake_make_credential_response`, and the test checks what the C++ check
/// checks: success, and a 32-byte credential ID.
#[test]
fn register_success_with_fake() {
    let device = MockFidoDevice::make_ctap(None);
    device.borrow_mut().expect_ctap2_command_and_respond_with(
        CTAP2_MAKE_CREDENTIAL,
        Some(fake_make_credential_response()),
    );

    let (_task, outcome) = run(
        device.clone(),
        create_request(UserVerificationRequirement::Discouraged),
    );
    let (code, response) = finished(&outcome);
    device.borrow().verify();

    assert_eq!(code, CtapDeviceResponseCode::Success);
    let response = response.expect("a make-credential response");
    assert_eq!(
        response
            .attestation_object
            .authenticator_data()
            .attested_data()
            .expect("attested data")
            .credential_id()
            .len(),
        32
    );
}

#[test]
fn fallback_to_u2f_register_success() {
    let device = MockFidoDevice::make_u2f();
    device.borrow_mut().expect_winked_at_least_once();
    device.borrow_mut().expect_request_and_respond_with(
        U2F_REGISTER_COMMAND_APDU,
        Some(APDU_ENCODED_NO_ERROR_REGISTER_RESPONSE.to_vec()),
    );

    let (_task, outcome) = run(
        device.clone(),
        create_request(UserVerificationRequirement::Discouraged),
    );
    let (code, _response) = finished(&outcome);
    device.borrow().verify();

    assert_eq!(device.borrow().supported_protocol(), ProtocolVersion::U2f);
    assert_eq!(code, CtapDeviceResponseCode::Success);
}

#[test]
fn default_to_u2f_when_client_pin_set() {
    let device = MockFidoDevice::make_ctap(Some(pin_set_device_info()));
    device.borrow_mut().expect_winked_at_least_once();
    device.borrow_mut().expect_request_and_respond_with(
        U2F_REGISTER_COMMAND_APDU,
        Some(APDU_ENCODED_NO_ERROR_REGISTER_RESPONSE.to_vec()),
    );

    let (_task, outcome) = run(
        device.clone(),
        create_request(UserVerificationRequirement::Discouraged),
    );
    let (code, response) = finished(&outcome);
    device.borrow().verify();

    assert_eq!(code, CtapDeviceResponseCode::Success);
    assert!(response.is_some());
    // The device is a CTAP2 device again, after the U2F fallback.
    assert_eq!(device.borrow().supported_protocol(), ProtocolVersion::Ctap2);
}

#[test]
fn enforce_client_pin_when_user_verification_set() {
    let device = MockFidoDevice::make_ctap(Some(pin_set_device_info()));
    device
        .borrow_mut()
        .expect_ctap2_command_and_respond_with(CTAP2_MAKE_CREDENTIAL, None);

    let (_task, outcome) = run(
        device.clone(),
        create_request(UserVerificationRequirement::Required),
    );
    let (code, response) = finished(&outcome);
    device.borrow().verify();

    assert_eq!(code, CtapDeviceResponseCode::Ctap2ErrOther);
    assert!(response.is_none());
}

/// The callback is taken once. A second take gets a callback that does nothing,
/// where the C++ code would have a null callback.
#[test]
fn second_take_of_callback_is_a_no_op() {
    let device = MockFidoDevice::make_ctap(None);
    let (task, outcome) = new_task(
        device,
        create_request(UserVerificationRequirement::Discouraged),
    );

    let first = task.borrow_mut().take_callback();
    let second = task.borrow_mut().take_callback();
    first(CtapDeviceResponseCode::Success, None);
    second(CtapDeviceResponseCode::Ctap2ErrOther, None);

    let (code, response) = finished(&outcome);
    assert_eq!(code, CtapDeviceResponseCode::Success);
    assert!(response.is_none());
}

/// Two excluded credentials in two batches of one. Each batch is probed with a
/// silent GetAssertion, which the device answers with "no credential". Then the
/// register request runs.
#[test]
fn silent_probing_of_excluded_credentials() {
    let mut info = pin_set_device_info();
    info.options = AuthenticatorSupportedOptions::default();
    info.max_credential_id_length = Some(64);
    info.max_credential_count_in_list = Some(1);
    let device = MockFidoDevice::make_ctap(Some(info));
    for _ in 0..2 {
        device.borrow_mut().expect_ctap2_command_and_respond_with(
            CTAP2_GET_ASSERTION,
            Some(vec![CTAP2_ERR_NO_CREDENTIALS]),
        );
    }
    device.borrow_mut().expect_ctap2_command_and_respond_with(
        CTAP2_MAKE_CREDENTIAL,
        Some(TEST_MAKE_CREDENTIAL_RESPONSE.to_vec()),
    );

    let mut request = create_request(UserVerificationRequirement::Discouraged);
    request.exclude_list = vec![
        device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor::new(
            device_fido_s1::fido_types::CredentialType::PublicKey,
            vec![1; 16],
        ),
        device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor::new(
            device_fido_s1::fido_types::CredentialType::PublicKey,
            vec![2; 16],
        ),
    ];
    let (_task, outcome) = run(device.clone(), request);
    let (code, response) = finished(&outcome);
    device.borrow().verify();

    assert_eq!(code, CtapDeviceResponseCode::Success);
    assert!(response.is_some());
}

/// The redaction of the make-credential response keeps the other fields.
#[test]
fn redact_keeps_fields_that_are_not_secret() {
    let mut map = MapValue::new();
    map.insert(Value::from(1i64), Value::from("none"));
    map.insert(Value::from(3i64), Value::from("secret"));
    let response = Value::Map(map);
    let redacted = redact_ctap_make_credential_response(&response);
    let map = redacted.get_map();
    assert_eq!(map.get(&Value::from(1i64)), Some(&Value::from("none")));
    assert_eq!(
        map.get(&Value::from(3i64)),
        Some(&Value::from("[redacted]"))
    );
}
