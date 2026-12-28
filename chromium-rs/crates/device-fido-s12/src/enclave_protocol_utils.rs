// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/enclave/enclave_protocol_utils.h` and `.cc`: the CBOR
//! requests and responses of the enclave protocol.
//!
//! The C++ code calls BoringSSL, the random source, the feature list and the
//! clock as globals. Here they are arguments: the key library `lib`, the
//! primitives `primitives`, the random source `rng`, the feature list
//! `features` and the time `now`.
//!
//! Logging (`FIDO_LOG`) is left out.

use std::collections::BTreeSet;
use std::sync::Arc;

use chrome_installer_s1::device::fido::enclave::types::{
    ClaimedPin, ClientKeyType, ClientSignature, SignedMessage, SigningCallback,
    UserPresentAndVerifiedBits,
};
use chrome_installer_s1::device::fido::json_request::JsonRequest;
use chromium_base::feature::FeatureList;
use chromium_base::time::Time;
use chromium_base::value::{Dict, Value as BaseValue};
use chromium_proto::components::sync::protocol::webauthn_credential_specifics::{
    WebauthnCredentialSpecifics, WebauthnCredentialSpecifics_EncryptedDataOneof,
};
use chromium_proto::wire::Message;
use components_cbor_s1::values::{MapValue, Value};
use components_cbor_s1::writer::{Writer, DEFAULT_MAX_NESTING_DEPTH};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use crypto_s1::random::rand_bytes_as_vector;
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::features::{
    WEBAUTHN_ENCLAVE_USE_AUTH_DATA_FROM_ENCLAVE, WEBAUTHN_GPM_PASSKEYS_P384_CREATE,
};
use device_fido_s1::fido_constants::CoseAlgorithmIdentifier;
use device_fido_s1::fido_transport_protocol::{FidoTransportProtocol, FidoTransportProtocolSet};
use device_fido_s1::fido_types::{CredentialType, LargeBlobSupportType};
use device_fido_s2::enclave_constants::{
    CLAIM_KEY, COMMAND_AUTH_LEVEL_KEY, COMMAND_DEVICE_ID_KEY, COMMAND_ENCODED_REQUESTS_KEY,
    COMMAND_SIG_KEY, HARDWARE_KEY, REQUEST_CMTG_DEVICE_KEY, REQUEST_CMTG_DEVICE_KEYS,
    REQUEST_COMMAND_KEY, REQUEST_SECRET_KEY, REQUEST_WRAPPED_PIN_DATA_KEY,
    REQUEST_WRAPPED_SECRET_KEY, RESPONSE_CMTG_KEY, RESPONSE_CMTG_SIGNATURE, RESPONSE_ERROR_KEY,
    RESPONSE_SUCCESS_KEY, SOFTWARE_KEY, SOFTWARE_USER_VERIFICATION_KEY, USER_VERIFICATION_KEY,
    WRAPPING_KEY_TO_WRAP,
};
use device_fido_s4::attestation_object::AttestationObject;
use device_fido_s4::attestation_statement::NoneAttestationStatement;
use device_fido_s4::attested_credential_data::AttestedCredentialData;
use device_fido_s4::authenticator_data::{AuthenticatorData, Flag};
use device_fido_s4::authenticator_get_assertion_response::AuthenticatorGetAssertionResponse;
use device_fido_s4::cmtg_key_response::CmtgKeyResponse;
use device_fido_s4::public_key::PublicKey;
use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
use device_fido_s5::cbor_util::{path, redact_value_at_paths};
use device_fido_s5::large_blob::LargeBlob;
use device_fido_s6::authenticator_make_credential_response::AuthenticatorMakeCredentialResponse;
use device_fido_s7::ctap_make_credential_request::CtapMakeCredentialRequest;
use third_party_api::crypto::SecureRandom;

/// AAGUID value for GPM.
const AAGUID: [u8; 16] = [
    0xea, 0x9b, 0x8d, 0x66, 0x4d, 0x01, 0x1d, 0x21, 0x3c, 0xe4, 0xb6, 0xb4, 0x8c, 0xb5, 0x75, 0xd4,
];

// These need to match the expected sizes in PasskeySyncBridge.
const SYNC_ID_SIZE: usize = 16;
const CREDENTIAL_ID_SIZE: usize = 16;

// JSON keys for request fields used for both GetAssertion and MakeCredential.
const REQUEST_DATA_KEY: &str = "request";
const REQUEST_CLIENT_DATA_JSON_HASH_KEY: &str = "client_data_json_hash";
const REQUEST_CLAIMED_PIN_KEY: &str = "claimed_pin";

// JSON keys for MakeCredential request fields.
const REQUEST_USER_PRESENT_KEY: &str = "up";
const REQUEST_SUPPORTED_ALGORITHMS_KEY: &str = "supported_algorithms";

// JSON keys for GetAssertion request fields.
const GET_ASSERTION_REQUEST_PROTOBUF_KEY: &str = "protobuf";

// Keys for AddUVKey fields.
const ADD_UV_KEY_PUB_KEY: &str = "pub_key";

// JSON keys for GetAssertion response fields.
const GET_ASSERTION_RESPONSE_KEY: &str = "response";
const GET_ASSERTION_RESPONSE_PRF_KEY: &str = "prf";

// JSON keys for MakeCredential response fields.
const MAKE_CREDENTIAL_RESPONSE_ENCRYPTED_KEY: &str = "encrypted";
const MAKE_CREDENTIAL_RESPONSE_PUB_KEY_KEY: &str = "pub_key";
const MAKE_CREDENTIAL_RESPONSE_AUTHENTICATOR_DATA_KEY: &str = "authenticator_data";
const MAKE_CREDENTIAL_RESPONSE_PRF_KEY: &str = "prf";
const MAKE_CREDENTIAL_RESPONSE_LARGE_BLOB_SUPPORTED_KEY: &str = "largeBlobSupported";

// Specific command names recognizable by the enclave processor.
const GET_ASSERTION_COMMAND_NAME: &str = "passkeys/assert";
const MAKE_CREDENTIAL_COMMAND_NAME: &str = "passkeys/create";
const ADD_UV_KEY_COMMAND_NAME: &str = "device/add_uv_key";

// Keys in a PRF response structure.
const PRF_FIRST: &str = "first";
const PRF_SECOND: &str = "second";

// Keys in a large blob response structure.
const LARGE_BLOB_KEY: &str = "largeBlob";
const LARGE_BLOB_DATA_KEY: &str = "largeBlobData";
const LARGE_BLOB_SIZE_KEY: &str = "largeBlobSize";
const LARGE_BLOB_WRITTEN_KEY: &str = "largeBlobWritten";
const ENCRYPTED_KEY: &str = "encrypted";

// JSON request keys to copy into requests to the cloud enclave.
const GET_ASSERTION_KEYS: [&str; 2] = ["rpId", "extensions"];
const MAKE_CREDENTIAL_KEYS: [&str; 2] = ["pubKeyCredParams", "extensions"];

/// Represents an error encountered while parsing a response from the enclave
/// service. This can be parsing errors or specified errors returned from the
/// service.
///
/// If the service returned an error response, `index` indicates which response
/// in the array contained the error. `index` is -1 if there was an error
/// parsing the response. `error_code` when present represents a code received
/// in an error response from the enclave. `error_string` when present
/// represents a string received in an error response from the enclave, or a
/// description of the parsing error encountered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorResponse {
    /// `index`.
    pub index: i32,
    /// `error_code`.
    pub error_code: Option<i32>,
    /// `error_string`.
    pub error_string: Option<String>,
}

impl ErrorResponse {
    /// `ErrorResponse(std::string error)`: a parsing error, with index -1.
    pub fn from_error(error: impl Into<String>) -> Self {
        Self {
            index: -1,
            error_code: None,
            error_string: Some(error.into()),
        }
    }

    /// `ErrorResponse(int index, int error_code)`.
    pub fn from_code(index: i32, error_code: i32) -> Self {
        Self {
            index,
            error_code: Some(error_code),
            error_string: None,
        }
    }

    /// `ErrorResponse(int index, std::string error)`.
    pub fn from_indexed_error(index: i32, error: impl Into<String>) -> Self {
        Self {
            index,
            error_code: None,
            error_string: Some(error.into()),
        }
    }
}

/// `cborFindMap`: the map at `key`, if the value there is a map.
fn cbor_find_map<'a>(map: &'a MapValue, key: &str) -> Option<&'a MapValue> {
    match map.get(&Value::from(key)) {
        Some(Value::Map(inner)) => Some(inner),
        _ => None,
    }
}

/// `cborFindBytestring`: the byte string at `key`, if the value there is one.
fn cbor_find_bytestring<'a>(map: &'a MapValue, key: &str) -> Option<&'a [u8]> {
    match map.get(&Value::from(key)) {
        Some(Value::ByteString(bytes)) => Some(bytes.as_slice()),
        _ => None,
    }
}

/// `toCbor`: converts a JSON value to CBOR.
///
/// # Panics
///
/// On a null or a double, which the C++ code calls `NOTREACHED()`. Neither
/// reaches this function today.
pub fn to_cbor(json: &BaseValue) -> Value {
    match json {
        // `base::Value::Type::NONE` is JSON `null`, which the enclave cannot
        // represent: its CBOR parser has no null, and rejecting the simple
        // value aborts the entire request. Nothing that reaches this function
        // produces a null today, so crash instead.
        BaseValue::Null => panic!("NOTREACHED: null has no CBOR form"),
        BaseValue::Bool(b) => Value::Bool(*b),
        BaseValue::Int(i) => Value::Integer(i64::from(*i)),
        // CBOR doesn't support floating-point values, and no inputs to this
        // function currently contain them.
        BaseValue::Double(_) => panic!("NOTREACHED: CBOR has no double here"),
        BaseValue::String(s) => Value::String(s.clone()),
        BaseValue::Dict(dict) => {
            let mut map_value = MapValue::new();
            for (key, element) in dict {
                map_value.insert(Value::from(key.as_str()), to_cbor(element));
            }
            Value::Map(map_value)
        }
        BaseValue::List(list) => Value::Array(list.iter().map(to_cbor).collect()),
    }
}

/// `ToString(ClientKeyType)`.
fn client_key_type_str(key_type: ClientKeyType) -> &'static str {
    match key_type {
        ClientKeyType::Software => SOFTWARE_KEY,
        ClientKeyType::Hardware => HARDWARE_KEY,
        ClientKeyType::UserVerified => USER_VERIFICATION_KEY,
        ClientKeyType::SoftwareUserVerified => SOFTWARE_USER_VERIFICATION_KEY,
    }
}

/// `ReadAuthenticatorData`: the `authenticatorData` field of a response.
fn read_authenticator_data<L: KeyLibrary>(lib: &L, map: &MapValue) -> Option<AuthenticatorData> {
    let serialized_auth_data = cbor_find_bytestring(map, "authenticatorData")?;
    AuthenticatorData::decode_authenticator_data(lib, serialized_auth_data)
}

/// `AuthenticatorGetAssertionResponseFromValue`.
fn authenticator_get_assertion_response_from_value<L: KeyLibrary>(
    lib: &L,
    map: &MapValue,
) -> Option<AuthenticatorGetAssertionResponse> {
    // 'authenticatorData' and signature' are required fields.
    // 'clientDataJSON' is also a required field, by spec, but we ignore it here
    // since the enclave may not return it and it is cached at a higher layer.
    // 'attestationObject' is optional and also ignored.
    let authenticator_data = read_authenticator_data(lib, map)?;

    let signature = cbor_find_bytestring(map, "signature")?;

    let user_handle = cbor_find_bytestring(map, "userHandle");

    let mut response = AuthenticatorGetAssertionResponse::new(
        authenticator_data,
        signature.to_vec(),
        Some(FidoTransportProtocol::Internal),
    );
    if let Some(user_handle) = user_handle {
        response.user_entity = Some(
            device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity::new(
                user_handle.to_vec(),
            ),
        );
    }

    Some(response)
}

/// `ParsePrfResponse`.
fn parse_prf_response(v: &Value) -> Option<Vec<u8>> {
    let Value::Map(map) = v else {
        return None;
    };

    let first = cbor_find_bytestring(map, PRF_FIRST)?;
    if first.len() != 32 {
        return None;
    }
    let mut ret = first.to_vec();

    if let Some(second_value) = map.get(&Value::from(PRF_SECOND)) {
        let Value::ByteString(second) = second_value else {
            return None;
        };
        if second.len() != 32 {
            return None;
        }
        ret.extend_from_slice(second);
    }

    Some(ret)
}

/// The checks that the two parsers make on every response element: an error
/// element, or a successful response. Returns the error to report, if any.
fn check_response_elements(elements: &[Value]) -> Result<(), ErrorResponse> {
    for (index, response_element) in (0_i32..).zip(elements.iter()) {
        let Value::Map(response_map) = response_element else {
            return Err(ErrorResponse::from_error(
                "Command response element is not a map.",
            ));
        };
        // Response errors can be either strings or integers.
        if let Some(value) = response_map.get(&Value::from(RESPONSE_ERROR_KEY)) {
            return Err(match value {
                // The C++ `int` is narrowed from the 64-bit CBOR integer.
                Value::Integer(code) => ErrorResponse::from_code(index, *code as i32),
                Value::String(text) => ErrorResponse::from_indexed_error(
                    index,
                    format!("Error received from enclave: {text}"),
                ),
                _ => ErrorResponse::from_error("Command response contained invalid error field."),
            });
        }
        if !response_map.contains_key(&Value::from(RESPONSE_SUCCESS_KEY)) {
            return Err(ErrorResponse::from_error(
                "Command response did not contain a successful response or an error.",
            ));
        }
    }
    Ok(())
}

/// The map of the last response element, which is the one for the command.
fn last_success_map(elements: &[Value]) -> Result<&MapValue, ErrorResponse> {
    let last = elements.last().and_then(|element| match element {
        Value::Map(map) => cbor_find_map(map, RESPONSE_SUCCESS_KEY),
        _ => None,
    });
    last.ok_or_else(|| {
        ErrorResponse::from_error("Command response did not contain a map as last entry.")
    })
}

/// The CMTG key and signature of a response, if both are present.
fn cmtg_keys_of(last_response: &MapValue) -> Option<Vec<CmtgKeyResponse>> {
    let cmtg_map = cbor_find_map(last_response, RESPONSE_CMTG_KEY)?;
    let key = cbor_find_bytestring(cmtg_map, RESPONSE_CMTG_KEY);
    let sig = cbor_find_bytestring(cmtg_map, RESPONSE_CMTG_SIGNATURE);
    match (key, sig) {
        (Some(key), Some(sig)) => Some(vec![CmtgKeyResponse::new(key.to_vec(), sig.to_vec())]),
        _ => None,
    }
}

/// Parses a decrypted assertion command response from the enclave.
///
/// If there are multiple request responses in the array, it assumes the last
/// one is for the GetAssertion.
///
/// Returns one of: A successful response, or a struct containing details of
/// the error.
pub fn parse_get_assertion_response<L: KeyLibrary>(
    lib: &L,
    response_value: Value,
    credential_id: &[u8],
) -> Result<AuthenticatorGetAssertionResponse, ErrorResponse> {
    let elements = match &response_value {
        Value::Array(elements) if !elements.is_empty() => elements,
        _ => {
            return Err(ErrorResponse::from_error(
                "Command response was not a valid CBOR array.",
            ))
        }
    };
    check_response_elements(elements)?;
    let last_response = last_success_map(elements)?;

    let assertion_response =
        cbor_find_map(last_response, GET_ASSERTION_RESPONSE_KEY).ok_or_else(|| {
            ErrorResponse::from_error("Command response did not contain a response field.")
        })?;

    let mut prf_results: Option<Vec<u8>> = None;
    if let Some(prf_value) = last_response.get(&Value::from(GET_ASSERTION_RESPONSE_PRF_KEY)) {
        prf_results = Some(
            parse_prf_response(prf_value)
                .ok_or_else(|| ErrorResponse::from_error("Invalid PRF results"))?,
        );
    }

    let mut response = authenticator_get_assertion_response_from_value(lib, assertion_response)
        .ok_or_else(|| ErrorResponse::from_error("Assertion response failed to parse."))?;

    response.credential = Some(PublicKeyCredentialDescriptor::new(
        CredentialType::PublicKey,
        credential_id.to_vec(),
    ));
    response.hmac_secret = prf_results;

    if let Some(updated_encrypted_passkey) = cbor_find_bytestring(last_response, ENCRYPTED_KEY) {
        response.updated_encrypted_passkey = Some(updated_encrypted_passkey.to_vec());
    }

    if let Some(large_blob_map) = cbor_find_map(last_response, LARGE_BLOB_KEY) {
        let data = cbor_find_bytestring(large_blob_map, LARGE_BLOB_DATA_KEY);
        let size = large_blob_map.get(&Value::from(LARGE_BLOB_SIZE_KEY));
        let has_data = data.is_some();
        let has_size = size.is_some();

        if has_data != has_size {
            return Err(ErrorResponse::from_error(
                "Malformed largeBlob: data/size field mismatch in enclave response.",
            ));
        }
        let size_value = match size {
            Some(Value::Integer(n)) if *n >= 0 => Some(*n),
            Some(_) => {
                return Err(ErrorResponse::from_error(
                    "Malformed largeBlob: largeBlobSize must be a non-negative int.",
                ))
            }
            None => None,
        };

        let written = large_blob_map.get(&Value::from(LARGE_BLOB_WRITTEN_KEY));
        let written_flag = match written {
            None => None,
            Some(Value::Bool(flag)) => Some(*flag),
            Some(_) => {
                return Err(ErrorResponse::from_error(
                    "Malformed largeBlob: largeBlobWritten is not a boolean.",
                ))
            }
        };
        if written_flag == Some(true)
            && cbor_find_bytestring(large_blob_map, ENCRYPTED_KEY).is_none()
        {
            return Err(ErrorResponse::from_error(
                "Malformed largeBlob: encrypted blob data missing when largeBlobWritten is true.",
            ));
        }

        // Large blob read path.
        if let (Some(data), Some(size)) = (data, size_value) {
            response.large_blob_extension = Some(LargeBlob {
                compressed_data: data.to_vec(),
                original_size: size as u64,
            });
        }

        // Large blob write acknowledgement path.
        if let Some(written) = written_flag {
            response.large_blob_written = written;
            if written {
                // C++ note (crbug.com/485889513): remove this once the enclave binary is
                // updated to unconditionally return the encrypted key at the top level.
                response.updated_encrypted_passkey =
                    cbor_find_bytestring(large_blob_map, ENCRYPTED_KEY).map(<[u8]>::to_vec);
            }
        }
    }

    response.cmtg_keys = cmtg_keys_of(last_response);

    Ok(response)
}

/// Parses a decrypted registration command response from the enclave.
///
/// If there are multiple request responses in the array, it assumes the last
/// one is for the MakeCredential.
///
/// Returns one of: A pair containing the response and the new passkey entity,
/// a struct containing details of the error.
///
/// `lib`, `primitives`, `rng`, `features` and `now` are the key library, the
/// hash primitives, the random source, the feature list and the time that the
/// C++ code takes from globals.
#[allow(clippy::too_many_arguments)]
pub fn parse_make_credential_response<L: KeyLibrary, K>(
    lib: &L,
    primitives: &dyn Primitives,
    rng: &dyn SecureRandom,
    features: &FeatureList,
    now: Time,
    response_value: Value,
    request: &CtapMakeCredentialRequest<K>,
    wrapped_secret_version: i32,
    up_and_uv: UserPresentAndVerifiedBits,
) -> Result<
    (
        AuthenticatorMakeCredentialResponse,
        WebauthnCredentialSpecifics,
    ),
    ErrorResponse,
> {
    let elements = match &response_value {
        Value::Array(elements) if !elements.is_empty() => elements,
        _ => {
            return Err(ErrorResponse::from_error(
                "Command response was not a valid CBOR array.",
            ))
        }
    };
    check_response_elements(elements)?;
    let last_response = last_success_map(elements)?;

    let pubkey_field = cbor_find_bytestring(last_response, MAKE_CREDENTIAL_RESPONSE_PUB_KEY_KEY)
        .ok_or_else(|| {
            ErrorResponse::from_error("MakeCredential response did not contain a public key.")
        })?;

    let encrypted_field = cbor_find_bytestring(
        last_response,
        MAKE_CREDENTIAL_RESPONSE_ENCRYPTED_KEY,
    )
    .ok_or_else(|| {
        ErrorResponse::from_error("MakeCredential response did not contain an encrypted passkey.")
    })?;

    let mut prf_results: Option<Vec<u8>> = None;
    let mut prf_enabled = false;
    if let Some(prf_value) = last_response.get(&Value::from(MAKE_CREDENTIAL_RESPONSE_PRF_KEY)) {
        if let Value::Bool(enabled) = prf_value {
            prf_enabled = *enabled;
        } else {
            prf_enabled = true;
            prf_results = Some(
                parse_prf_response(prf_value)
                    .ok_or_else(|| ErrorResponse::from_error("Invalid PRF results"))?,
            );
        }
    }
    let large_blob_supported = matches!(
        last_response.get(&Value::from(
            MAKE_CREDENTIAL_RESPONSE_LARGE_BLOB_SUPPORTED_KEY
        )),
        Some(Value::Bool(true))
    );

    // The authenticator data, and the credential ID that it carries.
    let (authenticator_data, credential_id) =
        if features.is_enabled(&WEBAUTHN_ENCLAVE_USE_AUTH_DATA_FROM_ENCLAVE) {
            let auth_data_field = cbor_find_bytestring(
                last_response,
                MAKE_CREDENTIAL_RESPONSE_AUTHENTICATOR_DATA_KEY,
            )
            .ok_or_else(|| {
                ErrorResponse::from_error(
                    "MakeCredential response missing required authenticator_data field.",
                )
            })?;
            let authenticator_data =
                AuthenticatorData::decode_authenticator_data(lib, auth_data_field).ok_or_else(
                    || ErrorResponse::from_error("Response contained invalid authenticatorData."),
                )?;
            let credential_id = authenticator_data
                .attested_data()
                .ok_or_else(|| {
                    ErrorResponse::from_error("Response contained invalid authenticatorData.")
                })?
                .credential_id()
                .to_vec();
            (authenticator_data, credential_id)
        } else {
            let credential_id = rand_bytes_as_vector(rng, CREDENTIAL_ID_SIZE);
            let public_key = PublicKey::from_raw_p256_uncompressed_point(
                lib,
                CoseAlgorithmIdentifier::Es256 as i32,
                pubkey_field,
            );
            let encoded_credential_id_length = [0, credential_id.len() as u8];
            let credential_data = AttestedCredentialData::new(
                AAGUID,
                encoded_credential_id_length,
                credential_id.clone(),
                public_key,
            );

            let mut flags =
                Flag::Attestation as u8 | Flag::BackupEligible as u8 | Flag::BackupState as u8;
            match up_and_uv {
                UserPresentAndVerifiedBits::Neither => {}
                UserPresentAndVerifiedBits::PresentOnly => {
                    flags |= Flag::TestOfUserPresence as u8;
                }
                UserPresentAndVerifiedBits::PresentAndVerified => {
                    flags |= Flag::TestOfUserPresence as u8 | Flag::TestOfUserVerification as u8;
                }
            }
            let authenticator_data = AuthenticatorData::new(
                sha256(primitives, request.rp.id.as_bytes()),
                flags,
                [0, 0, 0, 0],
                Some(credential_data),
                None,
            );
            (authenticator_data, credential_id)
        };

    let sync_id = rand_bytes_as_vector(rng, SYNC_ID_SIZE);

    let mut entity = WebauthnCredentialSpecifics {
        sync_id: Some(sync_id),
        credential_id: Some(credential_id),
        rp_id: Some(request.rp.id.clone()),
        user_id: Some(request.user.id.clone()),
        creation_time: Some((now - Time::UNIX_EPOCH).in_millis()),
        user_name: Some(request.user.name.clone().unwrap_or_default()),
        user_display_name: Some(request.user.display_name.clone().unwrap_or_default()),
        key_version: Some(wrapped_secret_version),
        ..WebauthnCredentialSpecifics::default()
    };
    entity.encrypted_data = Some(WebauthnCredentialSpecifics_EncryptedDataOneof::Encrypted(
        encrypted_field.to_vec(),
    ));

    let attestation_object = AttestationObject::new(
        authenticator_data,
        Box::new(NoneAttestationStatement::new()),
    );

    let mut response = AuthenticatorMakeCredentialResponse::new(
        Some(FidoTransportProtocol::Internal),
        attestation_object,
    );
    response.is_resident_key = Some(true);
    response.large_blob_type = if large_blob_supported {
        Some(LargeBlobSupportType::Bespoke)
    } else {
        None
    };
    let transports: FidoTransportProtocolSet = BTreeSet::from([
        FidoTransportProtocol::Internal,
        FidoTransportProtocol::Hybrid,
    ]);
    response.transports = Some(transports);
    response.prf_enabled = prf_enabled;
    response.prf_results = prf_results;
    response.cmtg_keys = cmtg_keys_of(last_response);

    Ok((response, entity))
}

/// Inserts `value` at the string key `key`, as C++ `emplace` does: an existing
/// entry is kept.
fn emplace(map: &mut MapValue, key: &str, value: Value) {
    map.insert(Value::from(key), value);
}

/// The dict of a JSON request. This is the CHECK of the C++ `GetDict()`, which
/// the callers reach only with a dict.
///
/// # Panics
///
/// If the request is not a JSON dict.
fn request_dict(request: &JsonRequest) -> &Dict {
    let Some(dict) = request.value.as_dict() else {
        panic!("CHECK failed: the JSON request is a dict (GetDict)");
    };
    dict
}

/// Copies the keys `keys` of the JSON dict of `request` into a new dict.
fn copy_keys(original: &Dict, keys: &[&str]) -> Dict {
    let mut request_dict = Dict::new();
    for key in keys {
        if let Some(val) = original.get(*key) {
            request_dict.insert((*key).to_string(), val.clone());
        }
    }
    request_dict
}

/// Returns a CBOR value with the provided GetAssertion request and associated
/// passkey. The return value can be serialized into a Command request according
/// to the enclave protocol.
///
/// If `cmtg_device_keys` is not null, CMTG key creation will be requested.
///
/// # Panics
///
/// If `wrapped_secret` and `secret` are both present or both absent (a CHECK in
/// the C++ code), or if the request is not a JSON dict (`GetDict()`).
#[allow(clippy::too_many_arguments)]
pub fn build_get_assertion_command(
    primitives: &dyn Primitives,
    passkey: &WebauthnCredentialSpecifics,
    request: Arc<JsonRequest>,
    client_data_json: String,
    claimed_pin: Option<Box<ClaimedPin>>,
    wrapped_secret: Option<Vec<u8>>,
    secret: Option<Vec<u8>>,
    cmtg_device_keys: Option<Vec<Vec<u8>>>,
) -> Value {
    assert!(wrapped_secret.is_some() ^ secret.is_some());
    let mut entry_map = MapValue::new();

    emplace(
        &mut entry_map,
        REQUEST_COMMAND_KEY,
        Value::from(GET_ASSERTION_COMMAND_NAME),
    );
    let original_dict = request_dict(&request);
    let request_dict = copy_keys(original_dict, &GET_ASSERTION_KEYS);
    emplace(
        &mut entry_map,
        REQUEST_DATA_KEY,
        to_cbor(&BaseValue::Dict(request_dict)),
    );

    if let Some(wrapped_secret) = wrapped_secret {
        emplace(
            &mut entry_map,
            REQUEST_WRAPPED_SECRET_KEY,
            Value::ByteString(wrapped_secret),
        );
    } else if let Some(secret) = secret {
        emplace(
            &mut entry_map,
            REQUEST_SECRET_KEY,
            Value::ByteString(secret),
        );
    }

    emplace(
        &mut entry_map,
        GET_ASSERTION_REQUEST_PROTOBUF_KEY,
        Value::ByteString(passkey.encode()),
    );

    emplace(
        &mut entry_map,
        REQUEST_CLIENT_DATA_JSON_HASH_KEY,
        Value::ByteString(sha256(primitives, client_data_json.as_bytes()).to_vec()),
    );

    if let Some(cmtg_device_keys) = cmtg_device_keys {
        let array_val = cmtg_device_keys
            .into_iter()
            .map(Value::ByteString)
            .collect();
        emplace(
            &mut entry_map,
            REQUEST_CMTG_DEVICE_KEYS,
            Value::Array(array_val),
        );
    }

    if let Some(claimed_pin) = claimed_pin {
        let ClaimedPin {
            pin_claim,
            wrapped_pin,
        } = *claimed_pin;
        emplace(
            &mut entry_map,
            REQUEST_CLAIMED_PIN_KEY,
            Value::ByteString(pin_claim),
        );
        emplace(
            &mut entry_map,
            REQUEST_WRAPPED_PIN_DATA_KEY,
            Value::ByteString(wrapped_pin),
        );
    }

    Value::Map(entry_map)
}

/// Returns a CBOR value with the provided MakeCredential request. The return
/// value can be serialized into a Command request according to the enclave
/// protocol.
///
/// If `cmtg_device_key` is not null, CMTG key creation will be requested.
///
/// # Panics
///
/// If `wrapped_secret` and `secret` are both present or both absent, or if the
/// request is not a JSON dict.
#[allow(clippy::too_many_arguments)]
pub fn build_make_credential_command(
    primitives: &dyn Primitives,
    features: &FeatureList,
    request: Arc<JsonRequest>,
    claimed_pin: Option<Box<ClaimedPin>>,
    wrapped_secret: Option<Vec<u8>>,
    secret: Option<Vec<u8>>,
    up_and_uv_bits: UserPresentAndVerifiedBits,
    client_data_json: &[u8],
    cmtg_device_key: Option<Vec<u8>>,
) -> Value {
    assert!(wrapped_secret.is_some() ^ secret.is_some());
    let mut entry_map = MapValue::new();

    emplace(
        &mut entry_map,
        REQUEST_COMMAND_KEY,
        Value::from(MAKE_CREDENTIAL_COMMAND_NAME),
    );

    let use_auth_data_from_enclave =
        features.is_enabled(&WEBAUTHN_ENCLAVE_USE_AUTH_DATA_FROM_ENCLAVE);
    let mut keys: Vec<&str> = MAKE_CREDENTIAL_KEYS.to_vec();
    if use_auth_data_from_enclave {
        keys.push("rp");
    }

    let original_dict = request_dict(&request);
    let request_dict = copy_keys(original_dict, &keys);
    emplace(
        &mut entry_map,
        REQUEST_DATA_KEY,
        to_cbor(&BaseValue::Dict(request_dict)),
    );

    if use_auth_data_from_enclave {
        emplace(
            &mut entry_map,
            REQUEST_USER_PRESENT_KEY,
            Value::Bool(up_and_uv_bits != UserPresentAndVerifiedBits::Neither),
        );
        if features.is_enabled(&WEBAUTHN_GPM_PASSKEYS_P384_CREATE) {
            let supported_algorithms = vec![
                Value::Integer(i64::from(CoseAlgorithmIdentifier::Es256 as i32)),
                Value::Integer(i64::from(CoseAlgorithmIdentifier::Es384 as i32)),
            ];
            emplace(
                &mut entry_map,
                REQUEST_SUPPORTED_ALGORITHMS_KEY,
                Value::Array(supported_algorithms),
            );
        }
    }

    if let Some(wrapped_secret) = wrapped_secret {
        emplace(
            &mut entry_map,
            REQUEST_WRAPPED_SECRET_KEY,
            Value::ByteString(wrapped_secret),
        );
    } else if let Some(secret) = secret {
        emplace(
            &mut entry_map,
            REQUEST_SECRET_KEY,
            Value::ByteString(secret),
        );
    }
    if let Some(claimed_pin) = claimed_pin {
        let ClaimedPin {
            pin_claim,
            wrapped_pin,
        } = *claimed_pin;
        emplace(
            &mut entry_map,
            REQUEST_CLAIMED_PIN_KEY,
            Value::ByteString(pin_claim),
        );
        emplace(
            &mut entry_map,
            REQUEST_WRAPPED_PIN_DATA_KEY,
            Value::ByteString(wrapped_pin),
        );
    }

    if !client_data_json.is_empty() {
        emplace(
            &mut entry_map,
            REQUEST_CLIENT_DATA_JSON_HASH_KEY,
            Value::ByteString(sha256(primitives, client_data_json).to_vec()),
        );
    }

    if let Some(cmtg_device_key) = cmtg_device_key {
        emplace(
            &mut entry_map,
            REQUEST_CMTG_DEVICE_KEY,
            Value::ByteString(cmtg_device_key),
        );
    }

    Value::Map(entry_map)
}

/// Returns a CBOR value with the provided AddUVKey command to the enclave.
/// It must precede a credential registration or assertion request in the
/// command array.
pub fn build_add_uv_key_command(uv_public_key: &[u8]) -> Value {
    let mut entry_map = MapValue::new();

    emplace(
        &mut entry_map,
        REQUEST_COMMAND_KEY,
        Value::from(ADD_UV_KEY_COMMAND_NAME),
    );
    emplace(
        &mut entry_map,
        ADD_UV_KEY_PUB_KEY,
        Value::ByteString(uv_public_key.to_vec()),
    );

    Value::Map(entry_map)
}

/// The callback that receives the finished serialized command, or `None`.
pub type CommandCompleteCallback = Box<dyn FnOnce(Option<Vec<u8>>)>;

/// Builds a CBOR serialization of the command to be sent to the enclave
/// service which can then be encrypted and sent over HTTPS.
///
/// `command` is either an array (in which case it is used directly) or another
/// type of object (in which case it will be wrapped in a 1-element array).
/// `signing_callback` is used to generate the signature over the encoded
/// command using the protected private key. It can be `None` if the command
/// does not need to be authenticated.
/// `handshake_hash` is the 32-byte hash from the Noise handshake.
/// `complete_callback` is invoked with the finished serialized command.
///
/// If the command cannot be encoded as CBOR, `complete_callback` gets `None`.
/// The C++ code has no check for this case.
pub fn build_command_request_body(
    primitives: &dyn Primitives,
    command: Value,
    signing_callback: Option<SigningCallback>,
    handshake_hash: &[u8; 32],
    complete_callback: CommandCompleteCallback,
) {
    let command = match command {
        Value::Array(_) => command,
        other => Value::Array(vec![other]),
    };

    let Some(serialized_requests) = Writer::write(
        components_cbor_s1::values::ValueView::from(&command),
        DEFAULT_MAX_NESTING_DEPTH,
    ) else {
        complete_callback(None);
        return;
    };

    let Some(signing_callback) = signing_callback else {
        let mut request_body_map = MapValue::new();
        emplace(
            &mut request_body_map,
            COMMAND_ENCODED_REQUESTS_KEY,
            Value::ByteString(serialized_requests),
        );
        complete_callback(Writer::write(
            components_cbor_s1::values::ValueView::from(&Value::Map(request_body_map)),
            DEFAULT_MAX_NESTING_DEPTH,
        ));
        return;
    };

    let serialized_requests_hash = sha256(primitives, &serialized_requests);
    let mut signed_message: SignedMessage = [0; 64];
    signed_message[..32].copy_from_slice(handshake_hash);
    signed_message[32..].copy_from_slice(&serialized_requests_hash);

    let mut request_body_map = MapValue::new();
    emplace(
        &mut request_body_map,
        COMMAND_ENCODED_REQUESTS_KEY,
        Value::ByteString(serialized_requests),
    );

    let append_signature_and_finish = move |client_signature: Option<ClientSignature>| {
        // If the signing fails, this acts the same as if we didn't have a
        // signing callback at all.
        let Some(client_signature) = client_signature else {
            complete_callback(None);
            return;
        };
        emplace(
            &mut request_body_map,
            COMMAND_DEVICE_ID_KEY,
            Value::ByteString(client_signature.device_id),
        );
        emplace(
            &mut request_body_map,
            COMMAND_AUTH_LEVEL_KEY,
            Value::from(client_key_type_str(client_signature.key_type)),
        );
        emplace(
            &mut request_body_map,
            COMMAND_SIG_KEY,
            Value::ByteString(client_signature.signature),
        );
        complete_callback(Writer::write(
            components_cbor_s1::values::ValueView::from(&Value::Map(request_body_map)),
            DEFAULT_MAX_NESTING_DEPTH,
        ));
    };

    signing_callback(signed_message, Box::new(append_signature_and_finish));
}

/// Returns a copy of the enclave `request` with its sensitive information (such
/// as end-to-end encryption secrets) removed.
pub fn redact_enclave_request(request: &Value) -> Value {
    let secret = path([REQUEST_SECRET_KEY]);
    let wrapping_key = path([WRAPPING_KEY_TO_WRAP]);
    let claim = path([CLAIM_KEY]);
    let cmtg_keys = path([REQUEST_CMTG_DEVICE_KEYS]);
    let cmtg_key = path([REQUEST_CMTG_DEVICE_KEY]);
    redact_value_at_paths(
        request,
        &[
            secret.as_slice(),
            wrapping_key.as_slice(),
            claim.as_slice(),
            cmtg_keys.as_slice(),
            cmtg_key.as_slice(),
        ],
    )
}

/// Returns a copy of the enclave `response` with its sensitive information (such
/// as prf outputs) removed.
pub fn redact_enclave_response(response: &Value) -> Value {
    let large_blob = path(["ok", "ok", "largeBlob"]);
    let prf = path(["ok", "ok", "prf"]);
    let wrapped = path(["ok", "ok", "wrapped", "certs_in_path"]);
    redact_value_at_paths(
        response,
        &[large_blob.as_slice(), prf.as_slice(), wrapped.as_slice()],
    )
}

#[cfg(test)]
mod tests;
