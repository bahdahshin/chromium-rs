// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `device/fido/ctap_response_unittest.cc`. The tests that are not
//! here are named in the crate documentation.

use std::collections::BTreeSet;

use chromium_base::feature::FeatureList;
use components_cbor_s1::reader::{Reader, CBOR_MAX_DEPTH};
use components_cbor_s1::values::{MapValue, Value, ValueView};
use components_cbor_s1::writer::{Writer, DEFAULT_MAX_NESTING_DEPTH};
use device_fido_s1::features::WEBAUTHN_CREDENTIAL_CLEAN_UP_ALLOWED;
use device_fido_s1::fido_constants::{
    CoseAlgorithmIdentifier, EXTENSION_LARGE_BLOB, EXTENSION_LARGE_BLOB_BLOB,
    EXTENSION_LARGE_BLOB_ORIGINAL_SIZE,
};
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s4::attestation_object::{Aaguid, AttestationObject};
use device_fido_s4::attestation_statement::as_cbor as attestation_statement_as_cbor;
use device_fido_s4::attestation_statement_formats::FidoAttestationStatement;
use device_fido_s4::attested_credential_data::AttestedCredentialData;
use device_fido_s4::authenticator_data::AuthenticatorData;
use device_fido_s4::authenticator_get_assertion_response::AuthenticatorGetAssertionResponse;
use device_fido_s4::opaque_attestation_statement::OpaqueAttestationStatement;
use device_fido_s4::public_key::PublicKey;
use device_fido_s5::authenticator_get_info_response::AuthenticatorGetInfoResponse;
use device_fido_s5::authenticator_supported_options::{
    AuthenticatorSupportedOptions, ClientPinAvailability, PlatformDevice,
    UserVerificationAvailability,
};

use crate::authenticator_make_credential_response::{
    as_ctap_style_cbor_bytes, AuthenticatorMakeCredentialResponse,
};
use crate::device_response_converter::{
    read_ctap_get_assertion_response, read_ctap_get_info_response,
    read_ctap_make_credential_response,
};
use crate::test_data::*;
use crate::test_support::PointKeyLibrary;

/// The attestation object keys of the CBOR map.
const FORMAT_KEY: &str = "fmt";
const AUTH_DATA_KEY: &str = "authData";
const ATTESTATION_STATEMENT_KEY: &str = "attStmt";

/// `kTestDeviceAaguid`.
const TEST_DEVICE_AAGUID: [u8; 16] = [
    0xF8, 0xA0, 0x11, 0xF3, 0x8C, 0x0A, 0x4D, 0x15, 0x80, 0x06, 0x17, 0x11, 0x1F, 0x9E, 0xDC, 0x7D,
];

/// `kTestSignatureCounter` of the sign response, as the counter array.
const SIGNATURE_COUNTER: [u8; 4] = [0x00, 0x00, 0x00, 0x3B];

/// The flags of `kTestOfUserPresence | kAttestation`.
const FLAGS_UP_AT: u8 = 0x41;

/// The flag `kTestOfUserPresence`.
const FLAG_UP: u8 = 0x01;

/// The flag `kExtensionDataIncluded`.
const FLAG_ED: u8 = 0x80;

/// The flag `kAttestation`.
const FLAG_AT: u8 = 0x40;

/// `DecodeCBOR`: the CBOR after the CTAP2 status byte.
fn decode_cbor(bytes: &[u8]) -> Option<Value> {
    let rest = bytes.get(1..)?;
    Reader::read(rest, None, CBOR_MAX_DEPTH)
}

fn application_parameter() -> [u8; 32] {
    let mut out = [0u8; 32];
    out.copy_from_slice(APPLICATION_PARAMETER);
    out
}

fn es256() -> i32 {
    CoseAlgorithmIdentifier::Es256 as i32
}

/// `GetTestAttestedCredentialDataBytes`.
fn test_attested_credential_data_bytes() -> Vec<u8> {
    let mut bytes = TEST_ATTESTED_CREDENTIAL_DATA_PREFIX.to_vec();
    bytes.extend_from_slice(TEST_ECPUBLIC_KEY_COSE);
    bytes
}

/// `GetTestAuthenticatorDataBytes`.
fn test_authenticator_data_bytes() -> Vec<u8> {
    let mut bytes = TEST_AUTHENTICATOR_DATA_PREFIX.to_vec();
    bytes.extend(test_attested_credential_data_bytes());
    bytes
}

/// `GetTestAttestationObjectBytes`.
fn test_attestation_object_bytes() -> Vec<u8> {
    let mut bytes = FORMAT_FIDO_U2F_CBOR.to_vec();
    bytes.extend_from_slice(ATT_STMT_CBOR);
    bytes.extend_from_slice(U2F_ATTESTATION_STATEMENT_CBOR);
    bytes.extend_from_slice(AUTH_DATA_CBOR);
    bytes.extend(test_authenticator_data_bytes());
    bytes
}

fn write_cbor(value: &Value) -> Option<Vec<u8>> {
    Writer::write(ValueView::from(value), DEFAULT_MAX_NESTING_DEPTH)
}

fn read_make_credential_response(bytes: &[u8]) -> Option<AuthenticatorMakeCredentialResponse> {
    let lib = PointKeyLibrary;
    let cbor = decode_cbor(bytes);
    read_ctap_make_credential_response(
        &lib,
        FidoTransportProtocol::UsbHumanInterfaceDevice,
        cbor.as_ref(),
    )
}

#[test]
fn test_read_make_credential_response() {
    let response =
        read_make_credential_response(TEST_MAKE_CREDENTIAL_RESPONSE).expect("the response parses");
    let attestation = Reader::read(
        &response.get_cbor_encoded_attestation_object(),
        None,
        CBOR_MAX_DEPTH,
    )
    .expect("the attestation object is CBOR");
    let Value::Map(object) = attestation else {
        panic!("the attestation object is a map");
    };

    assert_eq!(
        object.get(&Value::from(FORMAT_KEY)),
        Some(&Value::from("packed"))
    );
    assert_eq!(
        object.get(&Value::from(AUTH_DATA_KEY)),
        Some(&Value::ByteString(CTAP2_MAKE_CREDENTIAL_AUTH_DATA.to_vec()))
    );
    let Some(Value::Map(statement)) = object.get(&Value::from(ATTESTATION_STATEMENT_KEY)) else {
        panic!("the attestation statement is a map");
    };
    assert_eq!(
        statement.get(&Value::from("alg")),
        Some(&Value::Integer(-7))
    );
    assert_eq!(
        statement.get(&Value::from("sig")),
        Some(&Value::ByteString(CTAP2_MAKE_CREDENTIAL_SIGNATURE.to_vec()))
    );
    assert_eq!(
        statement.get(&Value::from("x5c")),
        Some(&Value::Array(vec![Value::ByteString(
            CTAP2_MAKE_CREDENTIAL_CERTIFICATE.to_vec()
        )]))
    );
    assert_eq!(
        response.attestation_object.get_credential_id(),
        CTAP2_MAKE_CREDENTIAL_CREDENTIAL_ID
    );
}

#[test]
fn test_make_credential_none_attestation_response() {
    let mut response =
        read_make_credential_response(TEST_MAKE_CREDENTIAL_RESPONSE).expect("the response parses");
    assert!(response
        .attestation_object
        .erase_attestation_statement(Aaguid::Erase));
    assert_eq!(
        response.get_cbor_encoded_attestation_object(),
        NONE_ATTESTATION_RESPONSE
    );
}

// Leveraging example 5 of section 6.1 of the CTAP spec.
#[test]
fn test_read_get_assertion_response() {
    let lib = PointKeyLibrary;
    let cbor = decode_cbor(DEVICE_GET_ASSERTION_RESPONSE);
    let response = read_ctap_get_assertion_response(
        &lib,
        FidoTransportProtocol::BluetoothLowEnergy,
        cbor.as_ref(),
    )
    .expect("the response parses");
    assert_eq!(
        response.transport_used,
        Some(FidoTransportProtocol::BluetoothLowEnergy)
    );
    assert_eq!(response.num_credentials, Some(1));
    assert_eq!(
        response.authenticator_data.serialize_to_byte_array(),
        CTAP2_GET_ASSERTION_AUTH_DATA
    );
    assert_eq!(response.signature, CTAP2_GET_ASSERTION_SIGNATURE);
}

// Regression test for https://crbug.com/590113468: an originalSize above
// UINT32_MAX in a largeBlob response does not parse.
#[test]
fn read_get_assertion_large_blob_original_size() {
    let lib = PointKeyLibrary;
    let compressed_blob = vec![1, 2, 3];
    let cases: [(u64, bool); 5] = [
        (0, true),
        (42, true),
        (u64::from(u32::MAX), true),
        (u64::from(u32::MAX) + 1, false),
        (i64::MAX as u64, false),
    ];
    for (original_size, expect_valid) in cases {
        let mut large_blob = MapValue::new();
        large_blob.insert(
            Value::from(EXTENSION_LARGE_BLOB_BLOB),
            Value::ByteString(compressed_blob.clone()),
        );
        large_blob.insert(
            Value::from(EXTENSION_LARGE_BLOB_ORIGINAL_SIZE),
            Value::Integer(original_size as i64),
        );
        let mut unsigned_extension_outputs = MapValue::new();
        unsigned_extension_outputs
            .insert(Value::from(EXTENSION_LARGE_BLOB), Value::Map(large_blob));

        let mut response_map = MapValue::new();
        response_map.insert(
            Value::Integer(0x02),
            Value::ByteString(CTAP2_GET_ASSERTION_AUTH_DATA.to_vec()),
        );
        response_map.insert(
            Value::Integer(0x03),
            Value::ByteString(CTAP2_GET_ASSERTION_SIGNATURE.to_vec()),
        );
        response_map.insert(Value::Integer(0x08), Value::Map(unsigned_extension_outputs));

        let parsed = read_ctap_get_assertion_response(
            &lib,
            FidoTransportProtocol::UsbHumanInterfaceDevice,
            Some(&Value::Map(response_map)),
        );
        if expect_valid {
            let parsed = parsed.expect("the response parses");
            let Some(blob) = parsed.large_blob_extension else {
                panic!("the largeBlob extension is parsed");
            };
            assert_eq!(blob.compressed_data, compressed_blob);
            assert_eq!(blob.original_size, original_size);
        } else {
            assert!(parsed.is_none(), "originalSize {original_size} is rejected");
        }
    }
}

// Test that the U2F register response is properly parsed.
#[test]
fn test_parse_register_response_data() {
    let lib = PointKeyLibrary;
    let response = AuthenticatorMakeCredentialResponse::create_from_u2f_register_response(
        &lib,
        Some(FidoTransportProtocol::UsbHumanInterfaceDevice),
        &application_parameter(),
        TEST_U2F_REGISTER_RESPONSE,
    )
    .expect("the U2F response parses");
    assert_eq!(
        response.attestation_object.get_credential_id(),
        U2F_SIGN_KEY_HANDLE
    );
    assert_eq!(
        test_attestation_object_bytes(),
        response.get_cbor_encoded_attestation_object()
    );
}

#[test]
fn test_serialized_public_key() {
    let lib = PointKeyLibrary;
    let public_key =
        PublicKey::from_u2f_registration_response(&lib, es256(), TEST_U2F_REGISTER_RESPONSE)
            .expect("the public key parses");
    assert_eq!(public_key.cose_key_bytes, TEST_ECPUBLIC_KEY_COSE);
}

#[test]
fn test_parse_u2f_attestation_statement_cbor() {
    let statement =
        FidoAttestationStatement::create_from_u2f_register_response(TEST_U2F_REGISTER_RESPONSE)
            .expect("the attestation statement parses");
    let cbor = write_cbor(&attestation_statement_as_cbor(&statement));
    assert_eq!(cbor.as_deref(), Some(U2F_ATTESTATION_STATEMENT_CBOR));
}

#[test]
fn test_serialize_attested_credential_data() {
    let lib = PointKeyLibrary;
    let public_key =
        PublicKey::from_u2f_registration_response(&lib, es256(), TEST_U2F_REGISTER_RESPONSE);
    let attested = AttestedCredentialData::create_from_u2f_register_response(
        TEST_U2F_REGISTER_RESPONSE,
        public_key,
    )
    .expect("the attested credential data parses");
    assert_eq!(
        attested.serialize_as_bytes(),
        test_attested_credential_data_bytes()
    );
}

#[test]
fn test_serialize_authenticator_data() {
    let lib = PointKeyLibrary;
    let public_key =
        PublicKey::from_u2f_registration_response(&lib, es256(), TEST_U2F_REGISTER_RESPONSE);
    let attested = AttestedCredentialData::create_from_u2f_register_response(
        TEST_U2F_REGISTER_RESPONSE,
        public_key,
    );
    let authenticator_data =
        AuthenticatorData::new(application_parameter(), FLAGS_UP_AT, [0; 4], attested, None);
    assert_eq!(
        test_authenticator_data_bytes(),
        authenticator_data.serialize_to_byte_array()
    );
}

#[test]
fn test_serialize_u2f_attestation_object() {
    let lib = PointKeyLibrary;
    let public_key =
        PublicKey::from_u2f_registration_response(&lib, es256(), TEST_U2F_REGISTER_RESPONSE);
    let attested = AttestedCredentialData::create_from_u2f_register_response(
        TEST_U2F_REGISTER_RESPONSE,
        public_key,
    );
    let authenticator_data =
        AuthenticatorData::new(application_parameter(), FLAGS_UP_AT, [0; 4], attested, None);
    let statement =
        FidoAttestationStatement::create_from_u2f_register_response(TEST_U2F_REGISTER_RESPONSE)
            .expect("the attestation statement parses");
    let object = AttestationObject::new(authenticator_data, Box::new(statement));
    assert_eq!(
        write_cbor(&object.as_cbor()),
        Some(test_attestation_object_bytes())
    );
}

#[test]
fn test_serialize_authenticator_data_for_sign() {
    let authenticator_data = AuthenticatorData::new(
        application_parameter(),
        FLAG_UP,
        SIGNATURE_COUNTER,
        None,
        None,
    );
    assert_eq!(
        authenticator_data.serialize_to_byte_array(),
        TEST_SIGN_AUTHENTICATOR_DATA
    );
}

#[test]
fn test_parse_sign_response_data() {
    let lib = PointKeyLibrary;
    let response = AuthenticatorGetAssertionResponse::create_from_u2f_sign_response(
        &lib,
        &application_parameter(),
        TEST_U2F_SIGN_RESPONSE,
        U2F_SIGN_KEY_HANDLE,
        Some(FidoTransportProtocol::UsbHumanInterfaceDevice),
    )
    .expect("the sign response parses");
    let credential = response.credential.expect("the credential is set");
    assert_eq!(credential.id, U2F_SIGN_KEY_HANDLE);
    assert_eq!(
        response.authenticator_data.serialize_to_byte_array(),
        TEST_SIGN_AUTHENTICATOR_DATA
    );
    assert_eq!(response.signature, U2F_SIGNATURE);
    assert_eq!(
        response.transport_used,
        Some(FidoTransportProtocol::UsbHumanInterfaceDevice)
    );
}

#[test]
fn test_parse_u2f_sign_with_null_key_handle() {
    let lib = PointKeyLibrary;
    let response = AuthenticatorGetAssertionResponse::create_from_u2f_sign_response(
        &lib,
        &application_parameter(),
        TEST_U2F_SIGN_RESPONSE,
        &[],
        Some(FidoTransportProtocol::UsbHumanInterfaceDevice),
    );
    assert!(response.is_none());
}

#[test]
fn test_parse_u2f_sign_with_null_response() {
    let lib = PointKeyLibrary;
    let response = AuthenticatorGetAssertionResponse::create_from_u2f_sign_response(
        &lib,
        &application_parameter(),
        &[],
        U2F_SIGN_KEY_HANDLE,
        Some(FidoTransportProtocol::UsbHumanInterfaceDevice),
    );
    assert!(response.is_none());
}

#[test]
fn test_parse_u2f_sign_with_ctap2_flags() {
    let lib = PointKeyLibrary;
    // Set two flags that are only set in CTAP2 responses, and expect parsing to
    // fail.
    let mut sign_response = TEST_U2F_SIGN_RESPONSE.to_vec();
    sign_response[0] |= FLAG_ED;
    sign_response[0] |= FLAG_AT;
    let response = AuthenticatorGetAssertionResponse::create_from_u2f_sign_response(
        &lib,
        &application_parameter(),
        &sign_response,
        U2F_SIGN_KEY_HANDLE,
        Some(FidoTransportProtocol::UsbHumanInterfaceDevice),
    );
    assert!(response.is_none());
}

#[test]
fn test_parse_u2f_sign_with_corrupted_counter() {
    let lib = PointKeyLibrary;
    // A sign response of less than 5 bytes.
    let response = AuthenticatorGetAssertionResponse::create_from_u2f_sign_response(
        &lib,
        &application_parameter(),
        &TEST_U2F_SIGN_RESPONSE[..3],
        U2F_SIGN_KEY_HANDLE,
        Some(FidoTransportProtocol::UsbHumanInterfaceDevice),
    );
    assert!(response.is_none());
}

#[test]
fn test_parse_u2f_sign_with_corrupted_signature() {
    let lib = PointKeyLibrary;
    // A sign response of no more than 5 bytes.
    let response = AuthenticatorGetAssertionResponse::create_from_u2f_sign_response(
        &lib,
        &application_parameter(),
        &TEST_U2F_SIGN_RESPONSE[..5],
        U2F_SIGN_KEY_HANDLE,
        Some(FidoTransportProtocol::UsbHumanInterfaceDevice),
    );
    assert!(response.is_none());
}

fn read_get_info(bytes: &[u8]) -> Option<AuthenticatorGetInfoResponse> {
    read_ctap_get_info_response(&FeatureList::default(), bytes)
}

#[test]
fn test_read_get_info_response() {
    let response = read_get_info(TEST_GET_INFO_RESPONSE_PLATFORM_DEVICE).expect("parses");
    assert_eq!(response.max_msg_size, Some(1200));
    assert!(response
        .versions
        .contains(&device_fido_s1::fido_types::ProtocolVersion::Ctap2));
    assert!(response
        .versions
        .contains(&device_fido_s1::fido_types::ProtocolVersion::U2f));
    assert_eq!(response.ctap2_versions.len(), 1);
    assert!(response
        .ctap2_versions
        .contains(&device_fido_s1::fido_types::Ctap2Version::Ctap20));
    assert_eq!(response.options.is_platform_device, PlatformDevice::Yes);
    assert!(response.options.supports_resident_key);
    assert!(response.options.supports_user_presence);
    assert_eq!(
        response.options.user_verification_availability,
        UserVerificationAvailability::SupportedAndConfigured
    );
    assert_eq!(
        response.options.client_pin_availability,
        ClientPinAvailability::SupportedButPinNotSet
    );
}

#[test]
fn test_read_get_info_response_with_duplicate_version() {
    let mut get_info = TEST_AUTHENTICATOR_GET_INFO_RESPONSE_WITH_DUPLICATE_VERSION.to_vec();
    // Should fail to parse with duplicate versions.
    assert!(read_get_info(&get_info).is_none());

    // Find the first of the duplicate versions and change it to a different
    // value. That is enough to make the data parsable.
    let needle = b"U2F_V9";
    let position = get_info
        .windows(needle.len())
        .position(|window| window == needle)
        .expect("the first version is there");
    get_info[position..position + needle.len()].copy_from_slice(b"U2F_V3");
    let response = read_get_info(&get_info).expect("the response parses");
    assert_eq!(response.versions.len(), 1);
    assert!(response
        .versions
        .contains(&device_fido_s1::fido_types::ProtocolVersion::U2f));
    assert_eq!(response.ctap2_versions.len(), 0);
}

#[test]
fn test_read_get_info_response_with_ctap2_1() {
    let response =
        read_get_info(TEST_AUTHENTICATOR_GET_INFO_RESPONSE_WITH_CTAP2_1).expect("parses");
    assert_eq!(response.versions.len(), 2);
    assert!(response
        .versions
        .contains(&device_fido_s1::fido_types::ProtocolVersion::U2f));
    assert!(response
        .versions
        .contains(&device_fido_s1::fido_types::ProtocolVersion::Ctap2));
    assert_eq!(response.ctap2_versions.len(), 2);
    assert!(response
        .ctap2_versions
        .contains(&device_fido_s1::fido_types::Ctap2Version::Ctap20));
    assert!(response
        .ctap2_versions
        .contains(&device_fido_s1::fido_types::Ctap2Version::Ctap21));
}

#[test]
fn test_read_get_info_response_with_ctap2_2() {
    let response =
        read_get_info(TEST_AUTHENTICATOR_GET_INFO_RESPONSE_WITH_CTAP2_2).expect("parses");
    assert_eq!(response.versions.len(), 2);
    assert_eq!(response.ctap2_versions.len(), 3);
    assert!(response
        .ctap2_versions
        .contains(&device_fido_s1::fido_types::Ctap2Version::Ctap22));
    let extensions: BTreeSet<&str> = response
        .extensions
        .as_ref()
        .expect("the extensions are set")
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(
        extensions,
        BTreeSet::from(["uvm", "hmac-secret", "hmac-secret-mc"])
    );
    assert!(response.options.supports_hmac_secret);
    assert!(response.options.supports_hmac_secret_mc);
}

// Tests that an authenticator that returns only the string "FIDO_2_1" is
// recognized as a CTAP 2.1 authenticator.
#[test]
fn test_read_get_info_response_only_ctap2_1() {
    let response =
        read_get_info(TEST_AUTHENTICATOR_GET_INFO_RESPONSE_ONLY_CTAP2_1).expect("parses");
    assert_eq!(response.versions.len(), 1);
    assert!(response
        .versions
        .contains(&device_fido_s1::fido_types::ProtocolVersion::Ctap2));
    assert_eq!(response.ctap2_versions.len(), 1);
    assert!(response
        .ctap2_versions
        .contains(&device_fido_s1::fido_types::Ctap2Version::Ctap21));
}

#[test]
fn test_read_get_info_response_with_incorrect_format() {
    assert!(read_get_info(TEST_AUTHENTICATOR_GET_INFO_RESPONSE_WITH_NO_VERSION).is_none());
    assert!(read_get_info(TEST_AUTHENTICATOR_GET_INFO_RESPONSE_WITH_INCORRECT_AAGUID).is_none());
}

#[test]
fn test_serialize_get_info_response_with_ctap2_2() {
    use device_fido_s1::fido_types::{Ctap2Version, ProtocolVersion};
    let mut response = AuthenticatorGetInfoResponse::new(
        BTreeSet::from([ProtocolVersion::Ctap2, ProtocolVersion::U2f]),
        BTreeSet::from([
            Ctap2Version::Ctap20,
            Ctap2Version::Ctap21,
            Ctap2Version::Ctap22,
        ]),
        TEST_DEVICE_AAGUID,
    );
    response.extensions = Some(vec![
        "uvm".to_string(),
        "hmac-secret".to_string(),
        "hmac-secret-mc".to_string(),
    ]);
    response.options = AuthenticatorSupportedOptions {
        supports_resident_key: true,
        is_platform_device: PlatformDevice::Yes,
        client_pin_availability: ClientPinAvailability::SupportedButPinNotSet,
        user_verification_availability: UserVerificationAvailability::SupportedAndConfigured,
        ..AuthenticatorSupportedOptions::default()
    };
    response.max_msg_size = Some(1200);
    response.pin_protocols = Some(BTreeSet::from([
        device_fido_s1::fido_constants::PinUvAuthProtocol::V1,
    ]));
    response.algorithms = None;

    assert_eq!(
        AuthenticatorGetInfoResponse::encode_to_cbor(&response),
        &TEST_AUTHENTICATOR_GET_INFO_RESPONSE_WITH_CTAP2_2[1..]
    );
}

#[test]
fn test_serialize_get_info_response() {
    use device_fido_s1::fido_types::{Ctap2Version, ProtocolVersion};
    let mut response = AuthenticatorGetInfoResponse::new(
        BTreeSet::from([ProtocolVersion::Ctap2, ProtocolVersion::U2f]),
        BTreeSet::from([Ctap2Version::Ctap20]),
        TEST_DEVICE_AAGUID,
    );
    response.extensions = Some(vec!["uvm".to_string(), "hmac-secret".to_string()]);
    response.options = AuthenticatorSupportedOptions {
        supports_resident_key: true,
        is_platform_device: PlatformDevice::Yes,
        client_pin_availability: ClientPinAvailability::SupportedButPinNotSet,
        user_verification_availability: UserVerificationAvailability::SupportedAndConfigured,
        ..AuthenticatorSupportedOptions::default()
    };
    response.max_msg_size = Some(1200);
    response.pin_protocols = Some(BTreeSet::from([
        device_fido_s1::fido_constants::PinUvAuthProtocol::V1,
    ]));
    response.algorithms = None;

    assert_eq!(
        AuthenticatorGetInfoResponse::encode_to_cbor(&response),
        &TEST_GET_INFO_RESPONSE_PLATFORM_DEVICE[1..]
    );
}

#[test]
fn test_serialize_make_credential_response() {
    let cose_key = COSE_ENCODED_PUBLIC_KEY.to_vec();
    let attested = AttestedCredentialData::new(
        TEST_DEVICE_AAGUID,
        [0x00, 0x10],
        CTAP2_MAKE_CREDENTIAL_CREDENTIAL_ID.to_vec(),
        Some(PublicKey::new(es256(), &cose_key, None)),
    );
    let authenticator_data = AuthenticatorData::new(
        application_parameter(),
        FLAGS_UP_AT,
        [0x00, 0x00, 0x00, 0x0b],
        Some(attested),
        None,
    );

    let mut attestation_map = MapValue::new();
    attestation_map.insert(Value::from("alg"), Value::Integer(-7));
    attestation_map.insert(
        Value::from("sig"),
        Value::ByteString(CTAP2_MAKE_CREDENTIAL_SIGNATURE.to_vec()),
    );
    attestation_map.insert(
        Value::from("x5c"),
        Value::Array(vec![Value::ByteString(
            CTAP2_MAKE_CREDENTIAL_CERTIFICATE.to_vec(),
        )]),
    );
    let statement =
        OpaqueAttestationStatement::new("packed".to_string(), Value::Map(attestation_map));
    let response = AuthenticatorMakeCredentialResponse::new(
        Some(FidoTransportProtocol::UsbHumanInterfaceDevice),
        AttestationObject::new(authenticator_data, Box::new(statement)),
    );
    assert_eq!(
        as_ctap_style_cbor_bytes(&response),
        &TEST_MAKE_CREDENTIAL_RESPONSE[1..]
    );
}

// The C++ test compares the SubjectPublicKeyInfo bytes that BoringSSL produces.
// PointKeyLibrary does not make real SubjectPublicKeyInfo bytes, so the
// attestation object fields are not compared here.

// The ML-DSA keys are not parsed by PointKeyLibrary, so these are not ported.

// Parsing an EC2 COSE key on an unknown curve gives a key without DER bytes.
#[test]
fn ec2_public_key_with_unknown_curve() {
    let unknown_curve: i64 = -65537;
    let unknown_algorithm: i32 = -65537;
    let mut map = MapValue::new();
    map.insert(Value::Integer(1), Value::Integer(2)); // kty: EC2
    map.insert(Value::Integer(3), Value::Integer(unknown_algorithm.into())); // alg
    map.insert(Value::Integer(-1), Value::Integer(unknown_curve)); // crv
    map.insert(Value::Integer(-2), Value::ByteString(vec![1, 2, 3, 4])); // x
    map.insert(Value::Integer(-3), Value::ByteString(vec![5, 6, 7, 8])); // y
    let cbor_bytes = write_cbor(&Value::Map(map.clone())).expect("the key is encoded");

    let lib = PointKeyLibrary;
    let public_key = PublicKey::from_cose_key(&lib, unknown_algorithm, &cbor_bytes, &map);
    let public_key = public_key.expect("the key parses");
    assert_eq!(public_key.algorithm, unknown_algorithm);
    assert_eq!(public_key.cose_key_bytes, cbor_bytes);
    assert_eq!(public_key.der_bytes, None);
}

// An OKP key on a curve that is not supported gives a key without DER bytes.
#[test]
fn okp_public_key_with_unknown_curve() {
    let unknown_curve: i64 = -65537;
    let unknown_algorithm: i32 = -65537;
    let mut map = MapValue::new();
    map.insert(Value::Integer(1), Value::Integer(1)); // kty: OKP
    map.insert(Value::Integer(3), Value::Integer(unknown_algorithm.into())); // alg
    map.insert(Value::Integer(-1), Value::Integer(unknown_curve)); // crv
    map.insert(Value::Integer(-2), Value::ByteString(vec![1, 2, 3, 4])); // x
    let cbor_bytes = write_cbor(&Value::Map(map.clone())).expect("the key is encoded");

    let lib = PointKeyLibrary;
    let public_key = PublicKey::from_cose_key(&lib, unknown_algorithm, &cbor_bytes, &map);
    let public_key = public_key.expect("the key parses");
    assert_eq!(public_key.algorithm, unknown_algorithm);
    assert_eq!(public_key.cose_key_bytes, cbor_bytes);
    assert_eq!(public_key.der_bytes, None);
}

#[test]
fn read_ctap_get_info_clean_up_allowed() {
    let mut info = AuthenticatorGetInfoResponse::new(
        BTreeSet::from([device_fido_s1::fido_types::ProtocolVersion::Ctap2]),
        BTreeSet::from([device_fido_s1::fido_types::Ctap2Version::Ctap20]),
        [0u8; 16],
    );
    info.options.supports_restoring_credentials = true;
    let mut encoded = AuthenticatorGetInfoResponse::encode_to_cbor(&info);
    encoded.insert(0, 0x00);

    {
        let mut features = FeatureList::default();
        features.set_enabled(&WEBAUTHN_CREDENTIAL_CLEAN_UP_ALLOWED, false);
        let parsed = read_ctap_get_info_response(&features, &encoded);
        let parsed = parsed.expect("the response parses");
        assert!(!parsed.options.supports_restoring_credentials);
    }
    {
        let mut features = FeatureList::default();
        features.set_enabled(&WEBAUTHN_CREDENTIAL_CLEAN_UP_ALLOWED, true);
        let parsed = read_ctap_get_info_response(&features, &encoded);
        let parsed = parsed.expect("the response parses");
        assert!(parsed.options.supports_restoring_credentials);
    }

    // A non-boolean `cleanUpAllowed` is ignored when the feature is disabled and
    // rejected when the feature is enabled.
    let mut map = MapValue::new();
    map.insert(
        Value::Integer(1),
        Value::Array(vec![Value::from("FIDO_2_0")]),
    );
    map.insert(Value::Integer(3), Value::ByteString(vec![0u8; 16]));
    let mut options = MapValue::new();
    options.insert(
        Value::from(device_fido_s1::fido_constants::CLEAN_UP_ALLOWED_MAP_KEY),
        Value::from("always"),
    );
    map.insert(Value::Integer(4), Value::Map(options));
    let mut non_bool = write_cbor(&Value::Map(map)).expect("the map is encoded");
    non_bool.insert(0, 0x00);

    {
        let mut features = FeatureList::default();
        features.set_enabled(&WEBAUTHN_CREDENTIAL_CLEAN_UP_ALLOWED, false);
        let parsed = read_ctap_get_info_response(&features, &non_bool);
        let parsed = parsed.expect("the response parses");
        assert!(!parsed.options.supports_restoring_credentials);
    }
    {
        let mut features = FeatureList::default();
        features.set_enabled(&WEBAUTHN_CREDENTIAL_CLEAN_UP_ALLOWED, true);
        assert!(read_ctap_get_info_response(&features, &non_bool).is_none());
    }
}
