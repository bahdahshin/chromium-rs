// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `device/fido/ctap_request_unittest.cc`, except the tests that need
//! `CtapMakeCredentialRequest`, which is in `device-fido-s7` and depends on this
//! crate. See the crate documentation.

use components_cbor_s1::values::{MapValue, Value};
use components_cbor_s1::writer::{Writer, DEFAULT_MAX_NESTING_DEPTH};
use crypto_s1::reference::ReferencePrimitives;
use device_fido_s1::fido_constants::{
    CtapRequestCommand, CLEAN_UP_ALLOWED_MAP_KEY, USER_PRESENCE_MAP_KEY,
};
use device_fido_s1::fido_transport_protocol::{FidoTransportProtocol, FidoTransportProtocolSet};
use device_fido_s1::fido_types::{CredentialType, UserVerificationRequirement};
use device_fido_s3::pin::encode_cose_public_key;
use device_fido_s4::public_key_credential_descriptor::{as_cbor, PublicKeyCredentialDescriptor};

use crate::ctap_get_assertion_request::{as_ctap_request_value_pair, CtapGetAssertionRequest};
use crate::ctap_request_common::HmacSecret;
use crate::test_data::{CLIENT_DATA_HASH, TEST_COMPLEX_CTAP_GET_ASSERTION_REQUEST};
use crate::test_support::PointKeyLibrary;

/// `test_data::kClientDataJson`.
const CLIENT_DATA_JSON: &str = r#"{"challenge":"foobar","new_keys_may_be_added_here":"do not compare clientDataJSON against a template. See https://goo.gl/yabPex","origin":"https://google.com","type":"webauthn.create"}"#;

/// `MockFidoDevice::EncodeCBORRequest`: the command byte, then the CBOR of the
/// request, if there is one.
fn encode_cbor_request(command: CtapRequestCommand, value: Option<Value>) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Some(value) = value {
        let cbor = Writer::write(
            components_cbor_s1::values::ValueView::from(&value),
            DEFAULT_MAX_NESTING_DEPTH,
        );
        bytes = cbor.unwrap_or_default();
    }
    bytes.insert(0, command as u8);
    bytes
}

fn transports_of(transport: FidoTransportProtocol) -> FidoTransportProtocolSet {
    let mut set = FidoTransportProtocolSet::new();
    set.insert(transport);
    set
}

fn new_request() -> CtapGetAssertionRequest {
    CtapGetAssertionRequest::new(
        &ReferencePrimitives,
        "acme.com".to_string(),
        CLIENT_DATA_JSON.to_string(),
    )
}

#[test]
fn test_construct_get_assertion_request() {
    let mut request = new_request();
    request.allow_list = vec![
        PublicKeyCredentialDescriptor::new(
            CredentialType::PublicKey,
            vec![
                0xf2, 0x20, 0x06, 0xde, 0x4f, 0x90, 0x5a, 0xf6, 0x8a, 0x43, 0x94, 0x2f, 0x02, 0x4f,
                0x2a, 0x5e, 0xce, 0x60, 0x3d, 0x9c, 0x6d, 0x4b, 0x3d, 0xf8, 0xbe, 0x08, 0xed, 0x01,
                0xfc, 0x44, 0x26, 0x46, 0xd0, 0x34, 0x85, 0x8a, 0xc7, 0x5b, 0xed, 0x3f, 0xd5, 0x80,
                0xbf, 0x98, 0x08, 0xd9, 0x4f, 0xcb, 0xee, 0x82, 0xb9, 0xb2, 0xef, 0x66, 0x77, 0xaf,
                0x0a, 0xdc, 0xc3, 0x58, 0x52, 0xea, 0x6b, 0x9e,
            ],
        ),
        PublicKeyCredentialDescriptor::new(CredentialType::PublicKey, vec![0x03; 50]),
    ];
    request.user_presence_required = false;
    request.user_verification = UserVerificationRequirement::Required;

    let (command, value) = as_ctap_request_value_pair(&request);
    assert_eq!(
        encode_cbor_request(command, value),
        TEST_COMPLEX_CTAP_GET_ASSERTION_REQUEST
    );
}

// Regression test for https://crbug.com/1270757.
#[test]
fn public_key_credential_descriptor_as_cbor_1270757() {
    let descriptor = PublicKeyCredentialDescriptor::with_transports(
        CredentialType::PublicKey,
        vec![1, 2, 3],
        transports_of(FidoTransportProtocol::UsbHumanInterfaceDevice),
    );
    let value = as_cbor(&descriptor);
    assert!(!value.get_map().contains_key(&Value::from("transports")));
}

// Also for https://crbug.com/1270757: the descriptor notices when extra keys are
// present.
#[test]
fn public_key_credential_descriptor_notices_extra_keys() {
    for extra_key in [false, true] {
        let mut map = MapValue::new();
        map.insert(Value::from("type"), Value::from("public-key"));
        map.insert(Value::from("id"), Value::ByteString(vec![1, 2, 3, 4]));
        if extra_key {
            map.insert(Value::from("unexpected"), Value::from("value"));
        }
        let descriptor = PublicKeyCredentialDescriptor::create_from_cbor_value(&Value::Map(map));
        let descriptor = descriptor.expect("the descriptor parses");
        assert_eq!(extra_key, descriptor.had_other_keys);
    }
}

#[test]
fn parse_hmac_secret() {
    let lib = PointKeyLibrary;
    // An uncompressed P-256 point. The test library accepts any point of this
    // form.
    let point: [u8; 65] = core::array::from_fn(|i| if i == 0 { 0x04 } else { i as u8 });
    let secret = HmacSecret::new(point, &[4, 5, 6, 7], &[8, 9, 10, 11], None);

    for (protocol, expected_pin_protocol) in [
        (device_fido_s1::fido_constants::PinUvAuthProtocol::V1, None),
        (
            device_fido_s1::fido_constants::PinUvAuthProtocol::V2,
            Some(device_fido_s1::fido_constants::PinUvAuthProtocol::V2),
        ),
    ] {
        let parsed = HmacSecret::parse(&lib, &secret.as_cbor_map_value(Some(protocol)));
        let parsed = parsed.expect("the secret parses");
        assert_eq!(secret.public_key_x962, parsed.public_key_x962);
        assert_eq!(secret.encrypted_salts, parsed.encrypted_salts);
        assert_eq!(secret.salts_auth, parsed.salts_auth);
        assert_eq!(expected_pin_protocol, parsed.pin_protocol);
    }

    let cose_key = Value::Map(encode_cose_public_key(&point));
    let encrypted_salts = Value::ByteString(secret.encrypted_salts.clone());
    let salts_auth = Value::ByteString(secret.salts_auth.clone());
    let v2 = Value::Integer(2);
    let make_extension = |key_1: Value, key_2: Value, key_3: Value, key_4: Value| {
        let mut map = MapValue::new();
        map.insert(Value::Integer(1), key_1);
        map.insert(Value::Integer(2), key_2);
        map.insert(Value::Integer(3), key_3);
        map.insert(Value::Integer(4), key_4);
        map
    };

    // The COSE key is missing, so the parse fails.
    let bad_key = make_extension(
        Value::Integer(0),
        encrypted_salts.clone(),
        salts_auth.clone(),
        v2.clone(),
    );
    assert!(HmacSecret::parse(&lib, &bad_key).is_none());
    // An all-zero point is not a point.
    let zero_point = Value::Map(encode_cose_public_key(&[0; 65]));
    let zero = make_extension(
        zero_point,
        encrypted_salts.clone(),
        salts_auth.clone(),
        v2.clone(),
    );
    assert!(HmacSecret::parse(&lib, &zero).is_none());
    // The encrypted salts are not a byte string.
    let bad_salts = make_extension(
        cose_key.clone(),
        Value::Integer(0),
        salts_auth.clone(),
        v2.clone(),
    );
    assert!(HmacSecret::parse(&lib, &bad_salts).is_none());
    // The salts authentication is not a byte string.
    let bad_auth = make_extension(
        cose_key.clone(),
        encrypted_salts.clone(),
        Value::Integer(0),
        v2.clone(),
    );
    assert!(HmacSecret::parse(&lib, &bad_auth).is_none());
    // The PIN protocol is not one of the supported values.
    for protocol in [Value::Integer(-1), Value::Integer(0)] {
        let bad_protocol = make_extension(
            cose_key.clone(),
            encrypted_salts.clone(),
            salts_auth.clone(),
            protocol,
        );
        assert!(HmacSecret::parse(&lib, &bad_protocol).is_none());
    }
}

#[test]
fn test_get_assertion_cross_device_fallback_url() {
    let mut request = new_request();
    request.cross_device_fallback_url = Some("https://acme.com/fallback".to_string());

    let (command, value) = as_ctap_request_value_pair(&request);
    assert_eq!(command, CtapRequestCommand::AuthenticatorGetAssertion);
    let Some(request_value) = value else {
        panic!("the request has a map");
    };
    let request_map = request_value.get_map();

    // Key 4 is extensions.
    let Some(extensions) = request_map.get(&Value::Integer(4)) else {
        panic!("the request has extensions");
    };
    let fallback = extensions
        .get_map()
        .get(&Value::from("crossDeviceFallbackUrl"));
    assert_eq!(fallback, Some(&Value::from("https://acme.com/fallback")));

    let lib = PointKeyLibrary;
    let parsed = CtapGetAssertionRequest::parse(&lib, request_map);
    let parsed = parsed.expect("the request parses back");
    assert_eq!(
        parsed.cross_device_fallback_url.as_deref(),
        Some("https://acme.com/fallback")
    );
}

// Regression test for https://crbug.com/590113468: an originalSize above
// UINT32_MAX does not parse.
#[test]
fn parse_get_assertion_large_blob_write_original_size() {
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
        let mut request = new_request();
        request.large_blob_extension_write = Some(device_fido_s5::large_blob::LargeBlob::new(
            compressed_blob.clone(),
            original_size,
        ));
        let (_, value) = as_ctap_request_value_pair(&request);
        let Some(value) = value else {
            panic!("the request has a map");
        };
        let parsed = CtapGetAssertionRequest::parse(&lib, value.get_map());
        if expect_valid {
            let parsed = parsed.expect("the request parses");
            let Some(blob) = parsed.large_blob_extension_write else {
                panic!("the largeBlob write is parsed");
            };
            assert_eq!(blob.compressed_data, compressed_blob);
            assert_eq!(blob.original_size, original_size);
        } else {
            assert!(parsed.is_none(), "originalSize {original_size} is rejected");
        }
    }
}

#[test]
fn parse_get_assertion_clean_up_allowed_requires_user_presence() {
    let lib = PointKeyLibrary;
    let make_request_map = |up: bool, clean_up_allowed: bool| {
        let mut map = MapValue::new();
        map.insert(Value::Integer(1), Value::from("acme.com"));
        map.insert(
            Value::Integer(2),
            Value::ByteString(CLIENT_DATA_HASH.to_vec()),
        );
        let mut options = MapValue::new();
        options.insert(Value::from(USER_PRESENCE_MAP_KEY), Value::Bool(up));
        options.insert(
            Value::from(CLEAN_UP_ALLOWED_MAP_KEY),
            Value::Bool(clean_up_allowed),
        );
        map.insert(Value::Integer(5), Value::Map(options));
        map
    };

    assert!(CtapGetAssertionRequest::parse(&lib, &make_request_map(false, true)).is_none());

    let valid = CtapGetAssertionRequest::parse(&lib, &make_request_map(true, true));
    let valid = valid.expect("the request with user presence parses");
    assert!(valid.user_presence_required);
    assert!(valid.clean_up_allowed);
}
