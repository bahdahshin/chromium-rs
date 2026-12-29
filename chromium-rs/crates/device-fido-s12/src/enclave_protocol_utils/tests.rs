// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `enclave_protocol_utils`, ported from
//! `device/fido/enclave/enclave_protocol_utils_unittest.cc`.
//!
//! The C++ tests wait on a run loop for the signing callback. Here the signing
//! callback runs before `build_command_request_body` returns, so the tests read
//! the result at once. The key library is the stand-in `PointKeyLibrary`, which
//! accepts uncompressed P-256 points and gives them back unchanged. The hash is
//! the real SHA-256 of `crypto_s1::reference`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use chrome_installer_s1::device::fido::enclave::types::{
    ClaimedPin, ClientKeyType, ClientSignature, SignedMessage, SigningCallback,
    UserPresentAndVerifiedBits,
};
use chrome_installer_s1::device::fido::json_request::JsonRequest;
use chromium_base::feature::FeatureList;
use chromium_base::strings::hex_decode;
use chromium_base::time::Time;
use chromium_base::value::{JsonOptions, Value as BaseValue};
use chromium_proto::components::sync::protocol::webauthn_credential_specifics::{
    WebauthnCredentialSpecifics, WebauthnCredentialSpecifics_EncryptedDataOneof,
};
use chromium_proto::wire::Message;
use components_cbor_s1::reader::{Reader, CBOR_MAX_DEPTH};
use components_cbor_s1::values::{MapValue, Value};
use crypto_s1::reference::ReferencePrimitives;
use device_fido_s1::features::{
    WEBAUTHN_ENCLAVE_USE_AUTH_DATA_FROM_ENCLAVE, WEBAUTHN_GPM_PASSKEYS_P384_CREATE,
};
use device_fido_s1::fido_constants::CoseAlgorithmIdentifier;
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s2::enclave_constants::{
    REQUEST_CMTG_DEVICE_KEY, REQUEST_CMTG_DEVICE_KEYS, REQUEST_SECRET_KEY,
};
use device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity;
use device_fido_s5::public_key_credential_params::PublicKeyCredentialParams;
use device_fido_s5::public_key_credential_rp_entity::PublicKeyCredentialRpEntity;
use device_fido_s7::ctap_make_credential_request::CtapMakeCredentialRequest;
use third_party_api::crypto::SecureRandom;

use super::*;
use crate::test_support::PointKeyLibrary;

const HANDSHAKE_HASH: [u8; 32] = [
    0xac, 0xf0, 0xdf, 0xe4, 0x51, 0xe4, 0x6d, 0x77, 0xfc, 0x64, 0xc1, 0x1f, 0xe9, 0x40, 0xc5, 0x00,
    0x66, 0xd9, 0x0c, 0x54, 0xaf, 0x27, 0xe9, 0xaa, 0x91, 0xe4, 0x4a, 0xd2, 0x72, 0x55, 0xbe, 0xd1,
];
const DEVICE_ID: &[u8] = b"device0";
const SIGNATURE: &[u8] = b"signature";
const USER_ID: &[u8] = b"ab";
const ENCRYPTED_PASSKEY: [u8; 4] = [1, 2, 3, 4];
const TEST_CMTG_DEVICE_KEY: [u8; 32] = [
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10,
    0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f, 0x20,
];
const CLIENT_DATA_JSON: &str = "client_data_json";
const CLIENT_DATA_JSON_HASH: [u8; 32] = [
    0x13, 0xb2, 0x37, 0x27, 0x97, 0xd5, 0xca, 0x8a, 0xfa, 0x37, 0xb2, 0x91, 0x46, 0x0a, 0x82, 0x83,
    0x35, 0x07, 0x0f, 0xea, 0xc6, 0x0f, 0xb5, 0x42, 0xbf, 0x2d, 0x7a, 0x03, 0xda, 0xd6, 0xca, 0xf2,
];
const RP_ID: &str = "test.example";
const WRAPPED_SECRET: [u8; 5] = [1, 2, 3, 4, 5];
const SECRET: [u8; 5] = [6, 7, 8, 9, 0];
const WRAPPED_SECRET_VERSION: i32 = 952;

const GET_ASSERTION_REQUEST_JSON: &str = r#"{
    "allowCredentials":[
        {
            "id":"FBUW",
            "transports":["usb"],
            "type":"public-key"
        }
    ],
    "challenge":"dGVzdCBjaGFsbGVuZ2U",
    "rpId":"test.example",
    "userVerification":"required"}"#;
const MAKE_CREDENTIAL_REQUEST_JSON: &str = r#"{
    "attestation":"direct",
    "authenticatorSelection":{
        "authenticatorAttachment":"platform",
        "residentKey":"required",
        "userVerification":"required"
    },
    "challenge":"dGVzdCBjaGFsbGVuZ2U",
    "excludeCredentials":[
        {
            "id":"FBUW",
            "transports":["usb"],
            "type":"public-key"
        }],
    "pubKeyCredParams":[
        {
            "alg":-7,
            "type":"public-key"
        },
        {
            "alg":-257,
            "type":"public-key"
        }],
    "rp":{
        "id":"test.example",
        "name":"Example LLC"},
    "user":{
        "displayName":"Example User",
        "id":"dGVzdCB1c2VyIGlk",
        "name":"user@test.example"}}"#;

// Hex outputs are encoded CBOR serializations of test responses.
const GET_ASSERTION_HEX_RESPONSE: &str = concat!(
    "81A1626F6BA367636D74674B6579A267636D74674B65794401020304697369676E61747572",
    "65440506070868726573706F6E7365A3697369676E6174757265445369676E6A7573657248",
    "616E646C654261627161757468656E74696361746F724461746158251194228DA8FDBDEEFD",
    "261BD7B6595CFD70A50D70C6407BCF013DE96D4EFB17DE010000003B69656E637279707465",
    "644401020304",
);
const MAKE_CREDENTIAL_HEX_RESPONSE: &str = concat!(
    "81A1626F6BA567636D74674B6579A267636D74674B65794401020304697369676E61747572",
    "654405060708677075625F6B6579440506070869656E637279707465644401020304726175",
    "7468656E74696361746F725F64617461589480FC0FB9266DB7B83F85850FA0E6548B6D70EE",
    "68C8B5B412F1DEEA6EBDEF04045900000000EA9B8D664D011D213CE4B6B48CB575D4001020",
    "56D1BAAD6CA3BA888D8E59C98490FAA50102032620012158204893597E915737155C6DCBB2",
    "C9F7F12ED02897E489DBDAC8EF979758D23ADC722258203760C3F69BF29AD347D3B4509343",
    "26EB96AE7707DDF4D3D96252906E891931C8726C61726765426C6F62537570706F72746564",
    "F5",
);

// An example response with the top-level "ok" key, dummy large blob and PRF
// values.
const COMPLETE_GET_ASSERTION_HEX_RESPONSE: &str = concat!(
    "A1626F6B81A1626F6BA3637072661904D268726573706F6E7365A3697369676E6174757265",
    "A2646461746184185318691867186E6474797065664275666665726A7573657248616E646C",
    "65A2646461746182186118626474797065664275666665727161757468656E74696361746F",
    "7244617461A2646461746198251118941822188D18A818FD18BD18EE18FD1826181B18D718",
    "B61859185C18FD187018A50D187018C61840187B18CF01183D18E9186D184E18FB1718DE01",
    "000000183B647479706566427566666572696C61726765426C6F62A264726561641904D264",
    "73697A6501",
);

/// The failing GetAssertion responses: each has an error or a malformed field.
const FAILING_GET_ASSERTION_RESPONSES: [(&str, &str); 5] = [
    ("Command response element is not a map", "81F5"),
    (
        "Error received from enclave",
        "81A16365727270536572766572206572726F7220313031",
    ),
    (
        "Command response did not contain a successful response or an error",
        "81A167556E6B6E6F776E70536572766572206572726F7220313031",
    ),
    (
        "Command response did not contain a response field",
        "81A1626F6BA167556E6B6E6F776E60",
    ),
    (
        "Invalid AuthenticatorGetAssertionResponse",
        concat!(
            "81A1626F6BA168726573706F6E7365A2697369676E61747572656655326C6E62676A75736",
            "57248616E646C6563595749"
        ),
    ),
];

/// The failing MakeCredential responses.
const FAILING_MAKE_CREDENTIAL_RESPONSES: [(&str, &str); 6] = [
    ("Command response element is not a map", "81F5"),
    (
        "Error received from enclave",
        "81A16365727270536572766572206572726F7220313031",
    ),
    (
        "Command response did not contain a successful response or an error",
        "81A167556E6B6E6F776E70536572766572206572726F7220313031",
    ),
    (
        "MakeCredential response did not contain a version",
        "81A1626F6BA2667075624B6579440506070869656E637279707465644401020304",
    ),
    (
        "MakeCredential response did not contain a public key",
        "81A1626F6BA26776657273696F6E0169656E637279707465644401020304",
    ),
    (
        "MakeCredential response did not contain an encrypted passkey",
        "81A1626F6BA2667075624B657944050607086776657273696F6E01",
    ),
];

/// The random source of the tests: it fills with a fixed byte.
struct FixedRandom;

impl SecureRandom for FixedRandom {
    fn fill(&self, out: &mut [u8]) {
        out.fill(0x5a);
    }
}

fn hex(text: &str) -> Vec<u8> {
    hex_decode(text).expect("valid hex")
}

/// Reads a CBOR item that the test data holds, which must be valid.
fn cbor_from_bytes(bytes: &[u8]) -> Value {
    Reader::read(bytes, None, CBOR_MAX_DEPTH).expect("valid CBOR")
}

fn cbor_from_hex(text: &str) -> Value {
    cbor_from_bytes(&hex(text))
}

fn json_request(text: &str) -> Arc<JsonRequest> {
    let value =
        BaseValue::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS).expect("valid JSON");
    Arc::new(JsonRequest::new(value))
}

fn passkey_with_rp_id() -> WebauthnCredentialSpecifics {
    WebauthnCredentialSpecifics {
        rp_id: Some(RP_ID.to_string()),
        ..WebauthnCredentialSpecifics::default()
    }
}

fn field<'a>(map: &'a MapValue, key: &str) -> &'a Value {
    map.get(&Value::from(key))
        .unwrap_or_else(|| panic!("missing key {key}"))
}

/// The signing callback of the tests. It checks that the signed message starts
/// with the handshake hash, and signs with a hardware key.
fn signing_callback() -> SigningCallback {
    Box::new(
        |message: SignedMessage, complete: Box<dyn FnOnce(Option<ClientSignature>)>| {
            assert_eq!(&message[..32], &HANDSHAKE_HASH[..]);
            complete(Some(ClientSignature {
                device_id: DEVICE_ID.to_vec(),
                signature: SIGNATURE.to_vec(),
                key_type: ClientKeyType::Hardware,
            }));
        },
    )
}

/// Builds the request body of `command`, and reads back the CBOR of the body.
fn build_request_body(command: Value) -> Value {
    let result: Rc<RefCell<Option<Option<Vec<u8>>>>> = Rc::new(RefCell::new(None));
    let sink = result.clone();
    build_command_request_body(
        &ReferencePrimitives,
        command,
        Some(signing_callback()),
        &HANDSHAKE_HASH,
        Box::new(move |bytes| *sink.borrow_mut() = Some(bytes)),
    );
    let bytes = result
        .borrow_mut()
        .take()
        .expect("the callback ran")
        .expect("the request body is serialized");
    cbor_from_bytes(&bytes)
}

/// Checks the outer map of a request, which all request types share, and
/// returns the decoded command list, which holds one command.
fn validate_request_format_and_return_command_list(request: &Value) -> Value {
    let map = request.get_map();
    assert!(map.contains_key(&Value::from("sig")));
    assert_eq!(field(map, "auth_level").get_string(), "hw");
    assert_eq!(field(map, "device_id").get_bytestring(), DEVICE_ID);
    let decoded = cbor_from_bytes(field(map, "encoded_requests").get_bytestring());
    assert!(decoded.is_array());
    assert_eq!(decoded.get_array().len(), 1);
    decoded
}

/// The command map of a request body: the first element of the command list.
fn command_map_of(request_body: &Value) -> Value {
    let decoded = validate_request_format_and_return_command_list(request_body);
    decoded.get_array()[0].clone()
}

/// The error of a parse that must fail. `AuthenticatorMakeCredentialResponse`
/// has no `Debug`, so `expect_err` cannot be used on the result.
fn expect_error<T>(result: Result<T, ErrorResponse>, what: &str) -> ErrorResponse {
    match result {
        Ok(_) => panic!("expected an error: {what}"),
        Err(error) => error,
    }
}

/// A map with the given entries, inserted in order.
fn map_of(entries: Vec<(Value, Value)>) -> MapValue {
    let mut map = MapValue::new();
    for (key, value) in entries {
        map.insert(key, value);
    }
    map
}

/// A copy of `map` where `key` holds `value`.
fn replaced(map: &MapValue, key: &str, value: Value) -> MapValue {
    let mut out = MapValue::new();
    for (k, v) in map.iter() {
        if *k != Value::from(key) {
            out.insert(k.clone(), v.clone());
        }
    }
    out.insert(Value::from(key), value);
    out
}

/// The GetAssertion response with a `largeBlob` map in its success map.
fn get_assertion_with_large_blob(large_blob: MapValue) -> Value {
    let mut response = cbor_from_hex(GET_ASSERTION_HEX_RESPONSE);
    let Value::Array(elements) = &mut response else {
        panic!("the response is an array");
    };
    let Value::Map(outer) = &elements[0] else {
        panic!("the first element is a map");
    };
    let Some(Value::Map(success)) = outer.get(&Value::from("ok")) else {
        panic!("the outer map has an ok map");
    };
    let success = replaced(success, "largeBlob", Value::Map(large_blob));
    elements[0] = Value::Map(replaced(outer, "ok", Value::Map(success)));
    response
}

fn make_credential_request() -> CtapMakeCredentialRequest<()> {
    CtapMakeCredentialRequest::new(
        &ReferencePrimitives,
        CLIENT_DATA_JSON.to_string(),
        PublicKeyCredentialRpEntity {
            id: RP_ID.to_string(),
            name: None,
        },
        PublicKeyCredentialUserEntity::new(USER_ID.to_vec()),
        PublicKeyCredentialParams::new(Vec::new()),
    )
}

fn parse_get_assertion(
    response: Value,
    credential_id: &[u8],
) -> Result<AuthenticatorGetAssertionResponse, ErrorResponse> {
    parse_get_assertion_response(&PointKeyLibrary, response, credential_id)
}

fn parse_make_credential(
    features: &FeatureList,
    response: Value,
    up_and_uv: UserPresentAndVerifiedBits,
) -> Result<
    (
        device_fido_s6::authenticator_make_credential_response::AuthenticatorMakeCredentialResponse,
        WebauthnCredentialSpecifics,
    ),
    ErrorResponse,
> {
    parse_make_credential_response(
        &PointKeyLibrary,
        &ReferencePrimitives,
        &FixedRandom,
        features,
        Time::UNIX_EPOCH,
        response,
        &make_credential_request(),
        WRAPPED_SECRET_VERSION,
        up_and_uv,
    )
}

fn build_get_assertion(
    entity: WebauthnCredentialSpecifics,
    claimed_pin: Option<Box<ClaimedPin>>,
    wrapped_secret: Option<Vec<u8>>,
    secret: Option<Vec<u8>>,
    cmtg_device_keys: Option<Vec<Vec<u8>>>,
) -> Value {
    build_get_assertion_command(
        &ReferencePrimitives,
        &entity,
        json_request(GET_ASSERTION_REQUEST_JSON),
        CLIENT_DATA_JSON.to_string(),
        claimed_pin,
        wrapped_secret,
        secret,
        cmtg_device_keys,
    )
}

#[test]
fn build_get_assertion_request_success() {
    let command = build_get_assertion(
        passkey_with_rp_id(),
        None,
        Some(WRAPPED_SECRET.to_vec()),
        None,
        Some(vec![TEST_CMTG_DEVICE_KEY.to_vec()]),
    );
    let body = build_request_body(command);
    let decoded = validate_request_format_and_return_command_list(&body);
    let command_map = decoded.get_array()[0].get_map();

    let cmtg_keys = field(command_map, REQUEST_CMTG_DEVICE_KEYS);
    assert!(cmtg_keys.is_array());
    assert_eq!(cmtg_keys.get_array().len(), 1);
    assert!(cmtg_keys.get_array()[0].is_bytestring());
    assert_eq!(
        cmtg_keys.get_array()[0].get_bytestring(),
        &TEST_CMTG_DEVICE_KEY[..]
    );
    assert_eq!(field(command_map, "cmd").get_string(), "passkeys/assert");
    assert!(!command_map.contains_key(&Value::from("claimed_pin")));
    assert!(!command_map.contains_key(&Value::from("wrapped_pin_data")));
    assert_eq!(
        field(command_map, "client_data_json_hash").get_bytestring(),
        &CLIENT_DATA_JSON_HASH[..]
    );
    let request_value_map = field(command_map, "request").get_map();
    assert_eq!(field(request_value_map, "rpId").get_string(), RP_ID);
    assert!(!request_value_map.contains_key(&Value::from("challenge")));
    assert!(!request_value_map.contains_key(&Value::from("allowCredentials")));

    let out_entity =
        WebauthnCredentialSpecifics::decode(field(command_map, "protobuf").get_bytestring())
            .expect("the passkey entity parses");
    assert_eq!(out_entity.rp_id.as_deref(), Some(RP_ID));
}

// The enclave has no CBOR null, so `toCbor` crashes on one rather than sending
// a request the enclave would reject outright.
#[test]
#[should_panic(expected = "NOTREACHED")]
fn build_get_assertion_request_json_null() {
    let json = json_request(
        r#"{
      "extensions":{"appid":null},
      "rpId":"test.example"}"#,
    );
    build_get_assertion_command(
        &ReferencePrimitives,
        &WebauthnCredentialSpecifics::default(),
        json,
        CLIENT_DATA_JSON.to_string(),
        None,
        Some(WRAPPED_SECRET.to_vec()),
        None,
        None,
    );
}

#[test]
fn build_get_assertion_request_with_pin() {
    let claimed_pin = Box::new(ClaimedPin {
        pin_claim: vec![1, 2, 3],
        wrapped_pin: vec![4, 5, 6, 7],
    });
    let command = build_get_assertion(
        passkey_with_rp_id(),
        Some(claimed_pin),
        Some(WRAPPED_SECRET.to_vec()),
        None,
        None,
    );
    let body = build_request_body(command);
    let command_map = command_map_of(&body);
    let command_map = command_map.get_map();

    assert_eq!(field(command_map, "claimed_pin").get_bytestring().len(), 3);
    assert_eq!(
        field(command_map, "wrapped_pin_data")
            .get_bytestring()
            .len(),
        4
    );
}

#[test]
fn build_make_credential_request_success() {
    let json = json_request(MAKE_CREDENTIAL_REQUEST_JSON);
    let command = build_make_credential_command(
        &ReferencePrimitives,
        &FeatureList::default(),
        json,
        None,
        Some(WRAPPED_SECRET.to_vec()),
        None,
        UserPresentAndVerifiedBits::PresentAndVerified,
        CLIENT_DATA_JSON.as_bytes(),
        Some(TEST_CMTG_DEVICE_KEY.to_vec()),
    );
    let body = build_request_body(command);
    let command_map = command_map_of(&body);
    let command_map = command_map.get_map();

    assert_eq!(field(command_map, "cmd").get_string(), "passkeys/create");
    assert!(!command_map.contains_key(&Value::from("claimed_pin")));
    assert!(!command_map.contains_key(&Value::from("wrapped_pin_data")));
    assert!(field(command_map, "up").get_bool());
    assert_eq!(
        field(command_map, "client_data_json_hash").get_bytestring(),
        &CLIENT_DATA_JSON_HASH[..]
    );
    assert_eq!(
        field(command_map, REQUEST_CMTG_DEVICE_KEY).get_bytestring(),
        &TEST_CMTG_DEVICE_KEY[..]
    );
    let request_value_map = field(command_map, "request").get_map();
    assert_eq!(
        field(field(request_value_map, "rp").get_map(), "id").get_string(),
        RP_ID
    );
    assert!(!request_value_map.contains_key(&Value::from("challenge")));
    assert!(request_value_map.contains_key(&Value::from("pubKeyCredParams")));
}

#[test]
fn build_make_credential_request_with_pin() {
    let claimed_pin = Box::new(ClaimedPin {
        pin_claim: vec![1, 2, 3],
        wrapped_pin: vec![4, 5, 6, 7],
    });
    let command = build_make_credential_command(
        &ReferencePrimitives,
        &FeatureList::default(),
        json_request(MAKE_CREDENTIAL_REQUEST_JSON),
        Some(claimed_pin),
        Some(WRAPPED_SECRET.to_vec()),
        None,
        UserPresentAndVerifiedBits::PresentAndVerified,
        &[],
        None,
    );
    let body = build_request_body(command);
    let command_map = command_map_of(&body);
    let command_map = command_map.get_map();

    assert_eq!(field(command_map, "claimed_pin").get_bytestring().len(), 3);
    assert_eq!(
        field(command_map, "wrapped_pin_data")
            .get_bytestring()
            .len(),
        4
    );
}

#[test]
fn parse_get_assertion_response_success() {
    let cred_id = vec![0, 1, 2];
    let response = parse_get_assertion(cbor_from_hex(GET_ASSERTION_HEX_RESPONSE), &cred_id)
        .expect("the response parses");

    assert_eq!(
        response.user_entity.as_ref().map(|user| user.id.as_slice()),
        Some(&b"ab"[..])
    );
    assert_eq!(
        response
            .credential
            .as_ref()
            .map(|credential| credential.id.as_slice()),
        Some(&[0u8, 1, 2][..])
    );

    let cmtg_keys = response.cmtg_keys.as_ref().expect("CMTG keys");
    assert_eq!(cmtg_keys.len(), 1);
    assert_eq!(cmtg_keys[0].key, [1, 2, 3, 4]);
    assert_eq!(cmtg_keys[0].signature, [5, 6, 7, 8]);
    assert_eq!(
        response.updated_encrypted_passkey.as_deref(),
        Some(&ENCRYPTED_PASSKEY[..])
    );
}

#[test]
fn parse_get_assertion_response_failures() {
    for (name, hex_cbor) in FAILING_GET_ASSERTION_RESPONSES {
        let result = parse_get_assertion(cbor_from_hex(hex_cbor), &[0, 1, 2]);
        let error = expect_error(result, name);
        assert!(error.error_string.is_some(), "{name}");
    }
}

#[test]
fn parse_make_credential_response_success() {
    let (register_response, entity) = parse_make_credential(
        &FeatureList::default(),
        cbor_from_hex(MAKE_CREDENTIAL_HEX_RESPONSE),
        UserPresentAndVerifiedBits::PresentAndVerified,
    )
    .expect("the response parses");

    assert_eq!(entity.rp_id.as_deref(), Some(RP_ID));
    assert_eq!(entity.user_id.as_deref(), Some(USER_ID));
    assert_eq!(entity.key_version, Some(WRAPPED_SECRET_VERSION));
    assert!(matches!(
        &entity.encrypted_data,
        Some(WebauthnCredentialSpecifics_EncryptedDataOneof::Encrypted(bytes))
            if bytes.as_slice() == ENCRYPTED_PASSKEY
    ));

    let response_cred_id = register_response
        .attestation_object
        .authenticator_data()
        .attested_data()
        .expect("attested data")
        .credential_id();
    assert_eq!(entity.credential_id.as_deref(), Some(response_cred_id));

    let transports = register_response.transports.as_ref().expect("transports");
    assert!(transports.contains(&FidoTransportProtocol::Internal));
    assert!(transports.contains(&FidoTransportProtocol::Hybrid));
    assert_eq!(register_response.is_resident_key, Some(true));
    assert!(register_response
        .attestation_object
        .authenticator_data()
        .obtained_user_presence());
    assert!(!register_response
        .attestation_object
        .authenticator_data()
        .obtained_user_verification());

    let cmtg_keys = register_response.cmtg_keys.as_ref().expect("CMTG keys");
    assert_eq!(cmtg_keys.len(), 1);
    assert_eq!(cmtg_keys[0].key, [1, 2, 3, 4]);
    assert_eq!(cmtg_keys[0].signature, [5, 6, 7, 8]);
}

// Tests that Chrome does not set the UP bit to `true` on the request for
// conditional create.
#[test]
fn build_make_credential_request_conditional_create() {
    let command = build_make_credential_command(
        &ReferencePrimitives,
        &FeatureList::default(),
        json_request(MAKE_CREDENTIAL_REQUEST_JSON),
        None,
        Some(WRAPPED_SECRET.to_vec()),
        None,
        UserPresentAndVerifiedBits::Neither,
        &[],
        None,
    );
    let body = build_request_body(command);
    let command_map = command_map_of(&body);
    assert!(!field(command_map.get_map(), "up").get_bool());
}

// Tests that when Chrome builds the authenticator data, the UP bit is set to
// `false` for conditional create requests.
#[test]
fn parse_make_credential_response_without_user_presence() {
    let mut features = FeatureList::default();
    features.set_enabled(&WEBAUTHN_ENCLAVE_USE_AUTH_DATA_FROM_ENCLAVE, false);

    // Passkey upgrade requests yield up=0, uv=0 responses.
    let (register_response, _) = parse_make_credential(
        &features,
        cbor_from_hex(MAKE_CREDENTIAL_HEX_RESPONSE),
        UserPresentAndVerifiedBits::Neither,
    )
    .expect("the response parses");
    assert!(!register_response
        .attestation_object
        .authenticator_data()
        .obtained_user_presence());
    assert!(!register_response
        .attestation_object
        .authenticator_data()
        .obtained_user_verification());
}

#[test]
fn parse_make_credential_response_string_failures() {
    for (name, hex_cbor) in FAILING_MAKE_CREDENTIAL_RESPONSES {
        let result = parse_make_credential(
            &FeatureList::default(),
            cbor_from_hex(hex_cbor),
            UserPresentAndVerifiedBits::PresentOnly,
        );
        let error = expect_error(result, name);
        assert!(error.error_string.is_some(), "{name}");
    }
}

#[test]
fn parse_get_assertion_response_integer_failure() {
    let result = parse_get_assertion(cbor_from_hex("81A16365727202"), &[0, 1, 2]);
    let error = expect_error(result, "an error response");
    assert_eq!(error.error_code, Some(2));
}

#[test]
fn parse_make_credential_response_integer_failure() {
    let result = parse_make_credential(
        &FeatureList::default(),
        cbor_from_hex("81A16365727202"),
        UserPresentAndVerifiedBits::PresentOnly,
    );
    let error = expect_error(result, "an error response");
    assert_eq!(error.error_code, Some(2));
}

#[test]
fn parse_get_assertion_response_large_blob_failures() {
    let cases: [(MapValue, &str); 4] = [
        // Data present but size absent.
        (
            map_of(vec![(
                Value::from("largeBlobData"),
                Value::ByteString(vec![1, 2, 3]),
            )]),
            "Malformed largeBlob: data/size field mismatch in enclave response.",
        ),
        // Negative size value.
        (
            map_of(vec![
                (
                    Value::from("largeBlobData"),
                    Value::ByteString(vec![1, 2, 3]),
                ),
                (Value::from("largeBlobSize"), Value::Integer(-1)),
            ]),
            "Malformed largeBlob: largeBlobSize must be a non-negative int.",
        ),
        // largeBlobWritten is not a boolean.
        (
            map_of(vec![(
                Value::from("largeBlobWritten"),
                Value::from("not-bool"),
            )]),
            "Malformed largeBlob: largeBlobWritten is not a boolean.",
        ),
        // written == true but encrypted data absent.
        (
            map_of(vec![(Value::from("largeBlobWritten"), Value::Bool(true))]),
            "Malformed largeBlob: encrypted blob data missing when largeBlobWritten is true.",
        ),
    ];

    for (large_blob, expected_error) in cases {
        let result = parse_get_assertion(get_assertion_with_large_blob(large_blob), &[0x00]);
        let error = expect_error(result, expected_error);
        assert_eq!(error.error_string.as_deref(), Some(expected_error));
    }
}

#[test]
fn parse_get_assertion_response_large_blob_success() {
    let large_blob = map_of(vec![
        (
            Value::from("largeBlobData"),
            Value::ByteString(vec![1, 2, 3]),
        ),
        (Value::from("largeBlobSize"), Value::Integer(3)),
    ]);
    let response = parse_get_assertion(get_assertion_with_large_blob(large_blob), &[0x00])
        .expect("the response parses");

    let extension = response
        .large_blob_extension
        .as_ref()
        .expect("large blob extension");
    assert_eq!(extension.original_size, 3);
    assert_eq!(extension.compressed_data, [1, 2, 3]);
}

#[test]
fn redact_enclave_request_get_assertion() {
    let command = build_get_assertion(
        passkey_with_rp_id(),
        None,
        None,
        Some(SECRET.to_vec()),
        Some(vec![vec![1, 2, 3]]),
    );
    let redacted = redact_enclave_request(&command);
    assert!(redacted.is_map());
    let redacted_map = redacted.get_map();
    assert_eq!(
        field(redacted_map, REQUEST_SECRET_KEY).get_string(),
        "[redacted]"
    );
    assert_eq!(
        field(redacted_map, REQUEST_CMTG_DEVICE_KEYS).get_string(),
        "[redacted]"
    );
}

#[test]
fn redact_enclave_request_make_credential() {
    let command = build_make_credential_command(
        &ReferencePrimitives,
        &FeatureList::default(),
        json_request(MAKE_CREDENTIAL_REQUEST_JSON),
        None,
        None,
        Some(SECRET.to_vec()),
        UserPresentAndVerifiedBits::PresentOnly,
        CLIENT_DATA_JSON.as_bytes(),
        Some(vec![4, 5, 6]),
    );
    let redacted = redact_enclave_request(&command);
    assert!(redacted.is_map());
    let redacted_map = redacted.get_map();
    assert_eq!(
        field(redacted_map, REQUEST_SECRET_KEY).get_string(),
        "[redacted]"
    );
    assert_eq!(
        field(redacted_map, REQUEST_CMTG_DEVICE_KEY).get_string(),
        "[redacted]"
    );
}

#[test]
fn redact_erroneous_enclave_request() {
    let request = Value::from("not a valid request");
    assert_eq!(redact_enclave_request(&request), request);
}

#[test]
fn redact_response_removes_large_blob_and_prf() {
    let response = cbor_from_hex(COMPLETE_GET_ASSERTION_HEX_RESPONSE);

    let redacted = redact_enclave_response(&response);
    let redacted_outer_map = redacted
        .get_map()
        .get(&Value::from("ok"))
        .expect("ok")
        .get_array()[0]
        .get_map();
    let redacted_map = field(redacted_outer_map, "ok").get_map();
    assert_eq!(field(redacted_map, "largeBlob").get_string(), "[redacted]");
    assert_eq!(field(redacted_map, "prf").get_string(), "[redacted]");
}

#[test]
fn redact_enclave_response_certs_in_path() {
    let wrapped = map_of(vec![(
        Value::from("certs_in_path"),
        Value::from("dummy_certs"),
    )]);
    let ok_success = map_of(vec![(Value::from("wrapped"), Value::Map(wrapped))]);
    let inner = map_of(vec![(Value::from("ok"), Value::Map(ok_success))]);
    let response = Value::Map(map_of(vec![(
        Value::from("ok"),
        Value::Array(vec![Value::Map(inner)]),
    )]));

    let redacted = redact_enclave_response(&response);
    assert!(redacted.is_map());
    let ok = field(redacted.get_map(), "ok");
    assert!(ok.is_array());
    assert!(!ok.get_array().is_empty());
    let inner = &ok.get_array()[0];
    assert!(inner.is_map());
    let inner_ok = field(inner.get_map(), "ok");
    assert!(inner_ok.is_map());
    let wrapped = field(inner_ok.get_map(), "wrapped");
    assert!(wrapped.is_map());
    assert_eq!(
        field(wrapped.get_map(), "certs_in_path").get_string(),
        "[redacted]"
    );
}

#[test]
fn redact_erroneous_enclave_response() {
    let response = Value::from("not a valid response");
    assert_eq!(redact_enclave_response(&response), response);
}

// Building a MakeCredential command should include supported_algorithms only
// when kWebAuthnGpmPasskeysP384Create is enabled.
#[test]
fn build_make_credential_request_supported_algorithms() {
    let build = |features: &FeatureList| {
        build_make_credential_command(
            &ReferencePrimitives,
            features,
            json_request(MAKE_CREDENTIAL_REQUEST_JSON),
            None,
            Some(WRAPPED_SECRET.to_vec()),
            None,
            UserPresentAndVerifiedBits::PresentAndVerified,
            CLIENT_DATA_JSON.as_bytes(),
            None,
        )
    };

    // Omit supported_algorithms when kWebAuthnGpmPasskeysP384Create is disabled.
    let mut features = FeatureList::default();
    features.set_enabled(&WEBAUTHN_GPM_PASSKEYS_P384_CREATE, false);
    let command = build(&features);
    assert!(!command
        .get_map()
        .contains_key(&Value::from("supported_algorithms")));

    // Include [-7, -35] when kWebAuthnGpmPasskeysP384Create is enabled.
    features.set_enabled(&WEBAUTHN_GPM_PASSKEYS_P384_CREATE, true);
    let command = build(&features);
    let algorithms = field(command.get_map(), "supported_algorithms");
    assert!(algorithms.is_array());
    let algorithms = algorithms.get_array();
    assert_eq!(algorithms.len(), 2);
    assert!(algorithms[0].is_integer());
    assert!(algorithms[1].is_integer());
    assert_eq!(
        algorithms[0].get_integer(),
        i64::from(CoseAlgorithmIdentifier::Es256 as i32)
    );
    assert_eq!(
        algorithms[1].get_integer(),
        i64::from(CoseAlgorithmIdentifier::Es384 as i32)
    );
}
