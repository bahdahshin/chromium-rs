// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/device_response_converter.h` and
//! `device/fido/device_response_converter.cc`: converts the responses of
//! authenticators to the CTAP response objects. A response that does not
//! follow the CTAP format gives `None`.

use std::collections::BTreeSet;

use chromium_base::feature::FeatureList;
use chromium_base::strings::is_string_utf8;
use components_cbor_s1::reader::{Reader, CBOR_MAX_DEPTH};
use components_cbor_s1::values::{MapValue, Value};
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::features::WEBAUTHN_CREDENTIAL_CLEAN_UP_ALLOWED;
use device_fido_s1::fido_constants::{
    CredProtect, CtapDeviceResponseCode, PinUvAuthProtocol, AAGUID_LENGTH, ALWAYS_UV_KEY,
    BIO_ENROLLMENT_MAP_KEY, BIO_ENROLLMENT_PREVIEW_MAP_KEY, CLEAN_UP_ALLOWED_MAP_KEY,
    CLIENT_PIN_MAP_KEY, CREDENTIAL_MANAGEMENT_MAP_KEY, CREDENTIAL_MANAGEMENT_PREVIEW_MAP_KEY,
    CTAP2_1_VERSION, CTAP2_2_VERSION, CTAP2_VERSION, CTAP_RESPONSE_CODE_LIST,
    DEFAULT_CRED_PROTECT_KEY, ENTERPRISE_ATTESTATION_KEY, EXTENSION_CMTG_KEYS, EXTENSION_CRED_BLOB,
    EXTENSION_CRED_PROTECT, EXTENSION_HMAC_SECRET, EXTENSION_HMAC_SECRET_MC, EXTENSION_LARGE_BLOB,
    EXTENSION_LARGE_BLOB_BLOB, EXTENSION_LARGE_BLOB_KEY, EXTENSION_LARGE_BLOB_ORIGINAL_SIZE,
    EXTENSION_LARGE_BLOB_SUPPORTED, EXTENSION_LARGE_BLOB_WRITTEN, EXTENSION_MIN_PIN_LENGTH,
    EXTENSION_PRF, EXTENSION_PRF_ENABLED, EXTENSION_PRF_FIRST, EXTENSION_PRF_OUTPUT_SIZE,
    EXTENSION_PRF_RESULTS, EXTENSION_PRF_SECOND, EXTENSION_REPLACED_CREDENTIALS, LARGE_BLOBS_KEY,
    LARGE_BLOB_KEY_LENGTH, MAKE_CRED_UV_NOT_RQD_KEY, PIN_UV_TOKEN_MAP_KEY, PLATFORM_DEVICE_MAP_KEY,
    RESIDENT_KEY_MAP_KEY, U2F_VERSION, USER_PRESENCE_MAP_KEY, USER_VERIFICATION_MAP_KEY,
};
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s1::fido_transport_protocol::{
    convert_to_fido_transport_protocol, FidoTransportProtocolSet,
};
use device_fido_s1::fido_types::{Ctap2Version, LargeBlobSupportType, ProtocolVersion};
use device_fido_s4::attestation_object::AttestationObject;
use device_fido_s4::authenticator_data::AuthenticatorData;
use device_fido_s4::authenticator_get_assertion_response::AuthenticatorGetAssertionResponse;
use device_fido_s4::cmtg_key_response::{parse_cmtg_key_responses, CmtgKeyResponse};
use device_fido_s4::opaque_attestation_statement::OpaqueAttestationStatement;
use device_fido_s4::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
use device_fido_s4::public_key_credential_user_entity::PublicKeyCredentialUserEntity;
use device_fido_s5::authenticator_get_info_response::AuthenticatorGetInfoResponse;
use device_fido_s5::authenticator_supported_options::{
    AuthenticatorSupportedOptions, BioEnrollmentAvailability, ClientPinAvailability,
    PlatformDevice, UserVerificationAvailability,
};
use device_fido_s5::cbor_util::redact_value_at_paths;
use device_fido_s5::large_blob::LargeBlob;

use crate::authenticator_make_credential_response::AuthenticatorMakeCredentialResponse;

/// The length of the response code at the start of a CTAP response.
const RESPONSE_CODE_LENGTH: usize = 1;

/// `CBORPathPredicate`: given the map keys on the path to a value, returns
/// true if the string at that location may validly be truncated.
///
/// It is a function pointer, not a closure, to make clear that the result must
/// depend only on the static structure of the expected message.
pub type CborPathPredicate = fn(path: &[&Value]) -> bool;

/// The integer map key `key`, as CBOR.
fn int_key(key: i64) -> Value {
    Value::Integer(key)
}

/// Reads an optional boolean. `Ok(None)` if the key is absent, `None` if the
/// value is not a boolean.
fn read_bool(map: &MapValue, key: &str) -> Option<Option<bool>> {
    match map.get(&Value::from(key)) {
        None => Some(None),
        Some(value) if value.is_bool() => Some(Some(value.get_bool())),
        Some(_) => None,
    }
}

/// Reads an optional unsigned integer, saturated to `u32`. `Ok(None)` if the
/// key is absent, `None` if the value is not an unsigned integer.
fn read_saturated_u32(map: &MapValue, key: i64) -> Option<Option<u32>> {
    match map.get(&int_key(key)) {
        None => Some(None),
        Some(value) if value.is_unsigned() => Some(Some(saturated_u32(value.get_unsigned()))),
        Some(_) => None,
    }
}

/// `base::saturated_cast<uint32_t>` of a CBOR unsigned integer.
fn saturated_u32(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

/// `GetResponseCode`: the code at the start of `buffer`. An empty buffer, or a
/// code that is not in the CTAP list, is `Ctap2ErrInvalidCbor`.
pub fn get_response_code(buffer: &[u8]) -> CtapDeviceResponseCode {
    match buffer.first() {
        Some(&byte) if CTAP_RESPONSE_CODE_LIST.contains(&byte) => {
            response_code_from_byte(byte).unwrap_or(CtapDeviceResponseCode::Ctap2ErrInvalidCbor)
        }
        _ => CtapDeviceResponseCode::Ctap2ErrInvalidCbor,
    }
}

/// The response code with the value `byte`, if there is one.
fn response_code_from_byte(byte: u8) -> Option<CtapDeviceResponseCode> {
    match byte {
        0x00 => Some(CtapDeviceResponseCode::Success),
        0x01 => Some(CtapDeviceResponseCode::Ctap1ErrInvalidCommand),
        0x02 => Some(CtapDeviceResponseCode::Ctap1ErrInvalidParameter),
        0x03 => Some(CtapDeviceResponseCode::Ctap1ErrInvalidLength),
        0x04 => Some(CtapDeviceResponseCode::Ctap1ErrInvalidSeq),
        0x05 => Some(CtapDeviceResponseCode::Ctap1ErrTimeout),
        0x06 => Some(CtapDeviceResponseCode::Ctap1ErrChannelBusy),
        0x0A => Some(CtapDeviceResponseCode::Ctap1ErrLockRequired),
        0x0B => Some(CtapDeviceResponseCode::Ctap1ErrInvalidChannel),
        0x11 => Some(CtapDeviceResponseCode::Ctap2ErrCborUnexpectedType),
        0x12 => Some(CtapDeviceResponseCode::Ctap2ErrInvalidCbor),
        0x14 => Some(CtapDeviceResponseCode::Ctap2ErrMissingParameter),
        0x15 => Some(CtapDeviceResponseCode::Ctap2ErrLimitExceeded),
        0x16 => Some(CtapDeviceResponseCode::Ctap2ErrUnsupportedExtension),
        0x17 => Some(CtapDeviceResponseCode::Ctap2ErrFpDatabaseFull),
        0x18 => Some(CtapDeviceResponseCode::Ctap2ErrLargeBlobStorageFull),
        0x19 => Some(CtapDeviceResponseCode::Ctap2ErrCredentialExcluded),
        0x21 => Some(CtapDeviceResponseCode::Ctap2ErrProcesssing),
        0x22 => Some(CtapDeviceResponseCode::Ctap2ErrInvalidCredential),
        0x23 => Some(CtapDeviceResponseCode::Ctap2ErrUserActionPending),
        0x24 => Some(CtapDeviceResponseCode::Ctap2ErrOperationPending),
        0x25 => Some(CtapDeviceResponseCode::Ctap2ErrNoOperations),
        0x26 => Some(CtapDeviceResponseCode::Ctap2ErrUnsupportedAlgorithm),
        0x27 => Some(CtapDeviceResponseCode::Ctap2ErrOperationDenied),
        0x28 => Some(CtapDeviceResponseCode::Ctap2ErrKeyStoreFull),
        0x29 => Some(CtapDeviceResponseCode::Ctap2ErrNotBusy),
        0x2A => Some(CtapDeviceResponseCode::Ctap2ErrNoOperationPending),
        0x2B => Some(CtapDeviceResponseCode::Ctap2ErrUnsupportedOption),
        0x2C => Some(CtapDeviceResponseCode::Ctap2ErrInvalidOption),
        0x2D => Some(CtapDeviceResponseCode::Ctap2ErrKeepAliveCancel),
        0x2E => Some(CtapDeviceResponseCode::Ctap2ErrNoCredentials),
        0x2F => Some(CtapDeviceResponseCode::Ctap2ErrUserActionTimeout),
        0x30 => Some(CtapDeviceResponseCode::Ctap2ErrNotAllowed),
        0x31 => Some(CtapDeviceResponseCode::Ctap2ErrPinInvalid),
        0x32 => Some(CtapDeviceResponseCode::Ctap2ErrPinBlocked),
        0x33 => Some(CtapDeviceResponseCode::Ctap2ErrPinAuthInvalid),
        0x34 => Some(CtapDeviceResponseCode::Ctap2ErrPinAuthBlocked),
        0x35 => Some(CtapDeviceResponseCode::Ctap2ErrPinNotSet),
        0x36 => Some(CtapDeviceResponseCode::Ctap2ErrPinRequired),
        0x37 => Some(CtapDeviceResponseCode::Ctap2ErrPinPolicyViolation),
        0x38 => Some(CtapDeviceResponseCode::Ctap2ErrPinTokenExpired),
        0x39 => Some(CtapDeviceResponseCode::Ctap2ErrRequestTooLarge),
        0x3A => Some(CtapDeviceResponseCode::Ctap2ErrActionTimeout),
        0x3B => Some(CtapDeviceResponseCode::Ctap2ErrUpRequired),
        0x3C => Some(CtapDeviceResponseCode::Ctap2ErrUvBlocked),
        0x3D => Some(CtapDeviceResponseCode::Ctap2ErrIntegrityFailure),
        0x3E => Some(CtapDeviceResponseCode::Ctap2ErrInvalidSubcommand),
        0x3F => Some(CtapDeviceResponseCode::Ctap2ErrUvInvalid),
        0x40 => Some(CtapDeviceResponseCode::Ctap2ErrUnauthorizedPermission),
        0x7F => Some(CtapDeviceResponseCode::Ctap2ErrOther),
        0xDF => Some(CtapDeviceResponseCode::Ctap2ErrSpecLast),
        0xE0 => Some(CtapDeviceResponseCode::Ctap2ErrFallbackUrlProcessed),
        0xEF => Some(CtapDeviceResponseCode::Ctap2ErrExtensionLast),
        0xF0 => Some(CtapDeviceResponseCode::Ctap2ErrVendorFirst),
        0xFF => Some(CtapDeviceResponseCode::Ctap2ErrVendorLast),
        _ => None,
    }
}

/// `ParseCmtgKeyResponsesFromOutputs`. `signatures_value` is the unsigned
/// extension output, and `auth_extensions` is the extensions map of the
/// authenticator data, which holds the matching public keys.
fn parse_cmtg_key_responses_from_outputs(
    signatures_value: &Value,
    auth_extensions: Option<&Value>,
) -> Option<Vec<CmtgKeyResponse>> {
    let auth_extensions = auth_extensions?;
    if !auth_extensions.is_map() {
        return None;
    }
    let public_keys_value = auth_extensions
        .get_map()
        .get(&Value::from(EXTENSION_CMTG_KEYS))?;
    parse_cmtg_key_responses(public_keys_value, signatures_value)
}

/// `ConvertStringToProtocolVersion`. Any unknown version string is
/// `ProtocolVersion::Unknown`.
fn convert_string_to_protocol_version(version: &str) -> ProtocolVersion {
    if version == CTAP2_VERSION || version == CTAP2_1_VERSION || version == CTAP2_2_VERSION {
        ProtocolVersion::Ctap2
    } else if version == U2F_VERSION {
        ProtocolVersion::U2f
    } else {
        ProtocolVersion::Unknown
    }
}

/// `ConvertStringToCtap2Version`.
fn convert_string_to_ctap2_version(version: &str) -> Option<Ctap2Version> {
    if version == CTAP2_VERSION {
        Some(Ctap2Version::Ctap20)
    } else if version == CTAP2_1_VERSION {
        Some(Ctap2Version::Ctap21)
    } else if version == CTAP2_2_VERSION {
        Some(Ctap2Version::Ctap22)
    } else {
        None
    }
}

/// `GetPRFOutputs`. The `first` output is 32 bytes long, and the `second`
/// output, if present, is 32 bytes long too. The result is the two outputs
/// concatenated.
fn get_prf_outputs(results_value: &Value) -> Option<Vec<u8>> {
    if !results_value.is_map() {
        return None;
    }
    let results = results_value.get_map();
    let first = results.get(&Value::from(EXTENSION_PRF_FIRST))?;
    if !first.is_bytestring() {
        return None;
    }
    let mut output = first.get_bytestring().to_vec();
    if output.len() != EXTENSION_PRF_OUTPUT_SIZE {
        return None;
    }
    if let Some(second) = results.get(&Value::from(EXTENSION_PRF_SECOND)) {
        if !second.is_bytestring() {
            return None;
        }
        let second_bytes = second.get_bytestring();
        if second_bytes.len() != EXTENSION_PRF_OUTPUT_SIZE {
            return None;
        }
        output.extend_from_slice(second_bytes);
    }
    Some(output)
}

/// `ReadCTAPMakeCredentialResponse`. Decodes the CBOR of an
/// authenticatorMakeCredential response. The authenticator data is parsed
/// with `lib`. The response is sent by `transport_used`.
pub fn read_ctap_make_credential_response<L: KeyLibrary>(
    lib: &L,
    transport_used: FidoTransportProtocol,
    cbor: Option<&Value>,
) -> Option<AuthenticatorMakeCredentialResponse> {
    let cbor = cbor?;
    if !cbor.is_map() {
        return None;
    }
    let decoded_map = cbor.get_map();

    let format = decoded_map.get(&int_key(0x01))?;
    if !format.is_string() {
        return None;
    }
    let format_name = format.get_string();

    let authenticator_data_value = decoded_map.get(&int_key(0x02))?;
    if !authenticator_data_value.is_bytestring() {
        return None;
    }
    let authenticator_data = AuthenticatorData::decode_authenticator_data(
        lib,
        authenticator_data_value.get_bytestring(),
    )?;

    let statement_value = decoded_map.get(&int_key(0x03))?;
    if !statement_value.is_map() {
        return None;
    }
    let statement =
        OpaqueAttestationStatement::new(format_name.to_string(), statement_value.clone());
    let mut response = AuthenticatorMakeCredentialResponse::new(
        Some(transport_used),
        AttestationObject::new(authenticator_data, Box::new(statement)),
    );

    if let Some(extensions) = response
        .attestation_object
        .authenticator_data()
        .extensions()
    {
        if extensions.is_map() {
            if let Some(replaced_value) = extensions
                .get_map()
                .get(&Value::from(EXTENSION_REPLACED_CREDENTIALS))
            {
                if !replaced_value.is_array() {
                    return None;
                }
                let mut replaced_credentials = Vec::new();
                for entry in replaced_value.get_array() {
                    if !entry.is_bytestring() {
                        return None;
                    }
                    replaced_credentials.push(entry.get_bytestring().to_vec());
                }
                response.replaced_credentials = Some(replaced_credentials);
            }
        }
    }

    if let Some(enterprise_value) = decoded_map.get(&int_key(0x04)) {
        if !enterprise_value.is_bool() {
            return None;
        }
        response.enterprise_attestation_returned = enterprise_value.get_bool();
    }

    if let Some(large_blob_key_value) = decoded_map.get(&int_key(0x05)) {
        if !large_blob_key_value.is_bytestring()
            || large_blob_key_value.get_bytestring().len() != LARGE_BLOB_KEY_LENGTH
        {
            return None;
        }
        response.large_blob_type = Some(LargeBlobSupportType::Key);
    }

    if let Some(unsigned_outputs_value) = decoded_map.get(&int_key(0x06)) {
        if !unsigned_outputs_value.is_map() {
            return None;
        }
        for (name_value, output_value) in unsigned_outputs_value.get_map().iter() {
            if !name_value.is_string() {
                return None;
            }
            let extension_name = name_value.get_string();
            if extension_name == EXTENSION_PRF {
                if !output_value.is_map() {
                    return None;
                }
                let prf = output_value.get_map();
                if let Some(enabled) = read_bool(prf, EXTENSION_PRF_ENABLED)? {
                    response.prf_enabled = enabled;
                }
                if let Some(results_value) = prf.get(&Value::from(EXTENSION_PRF_RESULTS)) {
                    response.prf_results = Some(get_prf_outputs(results_value)?);
                }
            } else if extension_name == EXTENSION_LARGE_BLOB {
                // Authenticators cannot support both methods.
                if response.large_blob_type.is_some() || !output_value.is_map() {
                    return None;
                }
                let large_blob_ext = output_value.get_map();
                if let Some(supported) = read_bool(large_blob_ext, EXTENSION_LARGE_BLOB_SUPPORTED)?
                {
                    if supported {
                        response.large_blob_type = Some(LargeBlobSupportType::Extension);
                    }
                }
            } else if extension_name == EXTENSION_CMTG_KEYS {
                let cmtg_keys = parse_cmtg_key_responses_from_outputs(
                    output_value,
                    response
                        .attestation_object
                        .authenticator_data()
                        .extensions(),
                )?;
                response.cmtg_keys = Some(cmtg_keys);
            }
        }
    }

    Some(response)
}

/// `ReadCTAPGetAssertionResponse`. Decodes the CBOR of an
/// authenticatorGetAssertion or authenticatorGetNextAssertion response. The
/// authenticator data is parsed with `lib`. The response is sent by
/// `transport_used`.
pub fn read_ctap_get_assertion_response<L: KeyLibrary>(
    lib: &L,
    transport_used: FidoTransportProtocol,
    cbor: Option<&Value>,
) -> Option<AuthenticatorGetAssertionResponse> {
    let cbor = cbor?;
    if !cbor.is_map() {
        return None;
    }
    let response_map = cbor.get_map();

    let authenticator_data_value = response_map.get(&int_key(0x02))?;
    if !authenticator_data_value.is_bytestring() {
        return None;
    }
    let auth_data = AuthenticatorData::decode_authenticator_data(
        lib,
        authenticator_data_value.get_bytestring(),
    )?;

    let signature_value = response_map.get(&int_key(0x03))?;
    if !signature_value.is_bytestring() {
        return None;
    }
    let mut response = AuthenticatorGetAssertionResponse::new(
        auth_data,
        signature_value.get_bytestring().to_vec(),
        Some(transport_used),
    );

    if let Some(credential_value) = response_map.get(&int_key(0x01)) {
        response.credential = Some(PublicKeyCredentialDescriptor::create_from_cbor_value(
            credential_value,
        )?);
    }

    if let Some(user_value) = response_map.get(&int_key(0x04)) {
        response.user_entity = Some(PublicKeyCredentialUserEntity::create_from_cbor_value(
            user_value,
        )?);
    }

    if let Some(num_credentials_value) = response_map.get(&int_key(0x05)) {
        if !num_credentials_value.is_unsigned() {
            return None;
        }
        // The C++ code assigns a uint64_t to a std::optional<uint8_t>, which
        // keeps the low eight bits.
        response.num_credentials = Some(num_credentials_value.get_unsigned() as u8);
    }

    if let Some(user_selected_value) = response_map.get(&int_key(0x06)) {
        if !user_selected_value.is_bool() || response.num_credentials.is_some() {
            return None;
        }
        response.user_selected = user_selected_value.get_bool();
    }

    if let Some(large_blob_key_value) = response_map.get(&int_key(0x07)) {
        if !large_blob_key_value.is_bytestring() {
            return None;
        }
        let key: [u8; LARGE_BLOB_KEY_LENGTH] =
            large_blob_key_value.get_bytestring().try_into().ok()?;
        response.large_blob_key = Some(key);
    }

    if let Some(unsigned_outputs_value) = response_map.get(&int_key(0x08)) {
        if !unsigned_outputs_value.is_map() {
            return None;
        }
        for (name_value, output_value) in unsigned_outputs_value.get_map().iter() {
            if !name_value.is_string() {
                return None;
            }
            let extension_name = name_value.get_string();
            if extension_name == EXTENSION_PRF {
                if !output_value.is_map() {
                    return None;
                }
                let prf = output_value.get_map();
                if let Some(results_value) = prf.get(&Value::from(EXTENSION_PRF_RESULTS)) {
                    response.hmac_secret = Some(get_prf_outputs(results_value)?);
                }
            } else if extension_name == EXTENSION_LARGE_BLOB {
                // Authenticators cannot support both large blob methods.
                if response.large_blob_key.is_some() || !output_value.is_map() {
                    return None;
                }
                let large_blob_ext = output_value.get_map();
                let written_value = large_blob_ext.get(&Value::from(EXTENSION_LARGE_BLOB_WRITTEN));
                let blob_value = large_blob_ext.get(&Value::from(EXTENSION_LARGE_BLOB_BLOB));
                let original_size_value =
                    large_blob_ext.get(&Value::from(EXTENSION_LARGE_BLOB_ORIGINAL_SIZE));
                if written_value.is_some_and(|value| !value.is_bool())
                    || blob_value.is_some_and(|value| !value.is_bytestring())
                    || original_size_value.is_some_and(|value| !value.is_unsigned())
                {
                    return None;
                }
                match (written_value, blob_value, original_size_value) {
                    (Some(written), None, None) => {
                        response.large_blob_written = written.get_bool();
                    }
                    (None, Some(blob), Some(original_size)) => {
                        let original_size = u32::try_from(original_size.get_unsigned()).ok()?;
                        response.large_blob_extension = Some(LargeBlob::new(
                            blob.get_bytestring().to_vec(),
                            u64::from(original_size),
                        ));
                    }
                    // No other pattern of members is allowed.
                    _ => return None,
                }
            } else if extension_name == EXTENSION_CMTG_KEYS {
                let cmtg_keys = parse_cmtg_key_responses_from_outputs(
                    output_value,
                    response.authenticator_data.extensions(),
                )?;
                response.cmtg_keys = Some(cmtg_keys);
            }
        }
    }

    Some(response)
}

/// `ReadCTAPGetInfoResponse`. Decodes the response to an authenticatorGetInfo
/// request: a response code, then a CBOR map. `feature_list` gives the state of
/// the `kWebAuthnCredentialCleanUpAllowed` feature.
pub fn read_ctap_get_info_response(
    feature_list: &FeatureList,
    buffer: &[u8],
) -> Option<AuthenticatorGetInfoResponse> {
    if buffer.len() <= RESPONSE_CODE_LENGTH {
        return None;
    }
    if get_response_code(buffer) != CtapDeviceResponseCode::Success {
        return None;
    }
    let decoded_response = Reader::read(buffer.get(RESPONSE_CODE_LENGTH..)?, None, CBOR_MAX_DEPTH)?;
    if !decoded_response.is_map() {
        return None;
    }
    let response_map = decoded_response.get_map();

    let versions_value = response_map.get(&int_key(0x01))?;
    if !versions_value.is_array() {
        return None;
    }
    let mut protocol_versions: BTreeSet<ProtocolVersion> = BTreeSet::new();
    let mut ctap2_versions: BTreeSet<Ctap2Version> = BTreeSet::new();
    let mut advertised_protocols: BTreeSet<&str> = BTreeSet::new();
    for version in versions_value.get_array() {
        if !version.is_string() {
            return None;
        }
        let version_string = version.get_string();
        if !advertised_protocols.insert(version_string) {
            // Duplicate versions are not allowed.
            return None;
        }
        let protocol = convert_string_to_protocol_version(version_string);
        if protocol == ProtocolVersion::Unknown {
            continue;
        }
        if protocol == ProtocolVersion::Ctap2 {
            if let Some(ctap2_version) = convert_string_to_ctap2_version(version_string) {
                ctap2_versions.insert(ctap2_version);
            }
        }
        protocol_versions.insert(protocol);
    }
    if protocol_versions.is_empty()
        || (protocol_versions.contains(&ProtocolVersion::Ctap2) && ctap2_versions.is_empty())
    {
        return None;
    }

    let aaguid_value = response_map.get(&int_key(0x03))?;
    if !aaguid_value.is_bytestring() {
        return None;
    }
    let aaguid: [u8; AAGUID_LENGTH] = aaguid_value.get_bytestring().try_into().ok()?;

    let mut response = AuthenticatorGetInfoResponse::new(protocol_versions, ctap2_versions, aaguid);

    let mut cred_blob_extension_seen = false;
    let mut large_blob_key_extension_seen = false;
    let mut options = AuthenticatorSupportedOptions::default();

    if let Some(extensions_value) = response_map.get(&int_key(0x02)) {
        if !extensions_value.is_array() {
            return None;
        }
        let mut extensions: Vec<String> = Vec::new();
        for extension in extensions_value.get_array() {
            if !extension.is_string() {
                return None;
            }
            let extension_str = extension.get_string();
            if extension_str == EXTENSION_CRED_PROTECT {
                options.supports_cred_protect = true;
            } else if extension_str == EXTENSION_CRED_BLOB {
                cred_blob_extension_seen = true;
            } else if extension_str == EXTENSION_MIN_PIN_LENGTH {
                options.supports_min_pin_length_extension = true;
            } else if extension_str == EXTENSION_HMAC_SECRET {
                options.supports_hmac_secret = true;
            } else if extension_str == EXTENSION_HMAC_SECRET_MC {
                options.supports_hmac_secret_mc = true;
            } else if extension_str == EXTENSION_PRF {
                options.supports_prf = true;
            } else if extension_str == EXTENSION_LARGE_BLOB {
                options.large_blob_type = Some(LargeBlobSupportType::Extension);
            } else if extension_str == EXTENSION_LARGE_BLOB_KEY {
                large_blob_key_extension_seen = true;
            } else if extension_str == EXTENSION_CMTG_KEYS {
                options.supports_cmtg_key = true;
            } else if extension_str == EXTENSION_REPLACED_CREDENTIALS {
                options.supports_replaced_credentials = true;
            }
            extensions.push(extension_str.to_string());
        }
        response.extensions = Some(extensions);
    }

    // credBlob requires credProtect support.
    if cred_blob_extension_seen && !options.supports_cred_protect {
        return None;
    }

    if let Some(option_map_value) = response_map.get(&int_key(0x04)) {
        if !option_map_value.is_map() {
            return None;
        }
        let option_map = option_map_value.get_map();
        if let Some(platform_device) = read_bool(option_map, PLATFORM_DEVICE_MAP_KEY)? {
            options.is_platform_device = if platform_device {
                PlatformDevice::Yes
            } else {
                PlatformDevice::No
            };
        }
        if let Some(resident_key) = read_bool(option_map, RESIDENT_KEY_MAP_KEY)? {
            options.supports_resident_key = resident_key;
        }
        if let Some(user_presence) = read_bool(option_map, USER_PRESENCE_MAP_KEY)? {
            options.supports_user_presence = user_presence;
        }
        if let Some(user_verification) = read_bool(option_map, USER_VERIFICATION_MAP_KEY)? {
            options.user_verification_availability = if user_verification {
                UserVerificationAvailability::SupportedAndConfigured
            } else {
                UserVerificationAvailability::SupportedButNotConfigured
            };
        }
        if let Some(client_pin) = read_bool(option_map, CLIENT_PIN_MAP_KEY)? {
            options.client_pin_availability = if client_pin {
                ClientPinAvailability::SupportedAndPinSet
            } else {
                ClientPinAvailability::SupportedButPinNotSet
            };
        }
        if let Some(credential_management) = read_bool(option_map, CREDENTIAL_MANAGEMENT_MAP_KEY)? {
            options.supports_credential_management = credential_management;
        }
        if let Some(credential_management_preview) =
            read_bool(option_map, CREDENTIAL_MANAGEMENT_PREVIEW_MAP_KEY)?
        {
            options.supports_credential_management_preview = credential_management_preview;
        }
        if let Some(bio_enrollment) = read_bool(option_map, BIO_ENROLLMENT_MAP_KEY)? {
            options.bio_enrollment_availability = if bio_enrollment {
                BioEnrollmentAvailability::SupportedAndProvisioned
            } else {
                BioEnrollmentAvailability::SupportedButUnprovisioned
            };
        }
        if let Some(bio_enrollment_preview) = read_bool(option_map, BIO_ENROLLMENT_PREVIEW_MAP_KEY)?
        {
            options.bio_enrollment_availability_preview = if bio_enrollment_preview {
                BioEnrollmentAvailability::SupportedAndProvisioned
            } else {
                BioEnrollmentAvailability::SupportedButUnprovisioned
            };
        }
        if let Some(pin_uv_token) = read_bool(option_map, PIN_UV_TOKEN_MAP_KEY)? {
            options.supports_pin_uv_auth_token = pin_uv_token;
        }
        if let Some(default_cred_protect_value) =
            option_map.get(&Value::from(DEFAULT_CRED_PROTECT_KEY))
        {
            if !default_cred_protect_value.is_unsigned() {
                return None;
            }
            let value = default_cred_protect_value.get_integer();
            options.default_cred_protect =
                if value == i64::from(CredProtect::UvOrCredIdRequired as u8) {
                    CredProtect::UvOrCredIdRequired
                } else if value == i64::from(CredProtect::UvRequired as u8) {
                    CredProtect::UvRequired
                } else {
                    return None;
                };
        }
        if let Some(enterprise_attestation) = read_bool(option_map, ENTERPRISE_ATTESTATION_KEY)? {
            options.enterprise_attestation = enterprise_attestation;
        }
        if let Some(large_blobs) = read_bool(option_map, LARGE_BLOBS_KEY)? {
            if !options.supports_resident_key {
                return None;
            }
            if large_blobs && large_blob_key_extension_seen {
                if options.large_blob_type.is_some() {
                    // Authenticators cannot support both.
                    return None;
                }
                options.large_blob_type = Some(LargeBlobSupportType::Key);
            }
        }
        if let Some(always_uv) = read_bool(option_map, ALWAYS_UV_KEY)? {
            options.always_uv = always_uv;
        }
        if let Some(make_cred_uv_not_required) = read_bool(option_map, MAKE_CRED_UV_NOT_RQD_KEY)? {
            options.make_cred_uv_not_required = make_cred_uv_not_required;
        }
        if feature_list.is_enabled(&WEBAUTHN_CREDENTIAL_CLEAN_UP_ALLOWED) {
            if let Some(clean_up_allowed) = read_bool(option_map, CLEAN_UP_ALLOWED_MAP_KEY)? {
                options.supports_restoring_credentials = clean_up_allowed;
            }
        }
        response.options = options;
    }

    if let Some(max_msg_size) = read_saturated_u32(response_map, 0x05)? {
        response.max_msg_size = Some(max_msg_size);
    }

    if let Some(protocols_value) = response_map.get(&int_key(0x06)) {
        if !protocols_value.is_array() {
            return None;
        }
        let mut pin_protocols: BTreeSet<PinUvAuthProtocol> = BTreeSet::new();
        for protocol in protocols_value.get_array() {
            if !protocol.is_unsigned() {
                return None;
            }
            if let Some(pin_protocol) = to_pin_uv_auth_protocol(protocol.get_unsigned()) {
                pin_protocols.insert(pin_protocol);
            }
        }
        response.pin_protocols = Some(pin_protocols);
    }

    if response.options.supports_pin_uv_auth_token
        || response.options.client_pin_availability != ClientPinAvailability::NotSupported
    {
        match &response.pin_protocols {
            None => return None,
            Some(pin_protocols) if pin_protocols.is_empty() => {
                // The authenticator only offers unsupported pinUvAuthToken
                // versions. Treat PIN and pinUvAuthToken as not available.
                response.options.supports_pin_uv_auth_token = false;
                response.options.client_pin_availability = ClientPinAvailability::NotSupported;
            }
            Some(_) => {}
        }
    }

    if let Some(max_credential_count) = read_saturated_u32(response_map, 0x07)? {
        response.max_credential_count_in_list = Some(max_credential_count);
    }

    if let Some(max_credential_id_length) = read_saturated_u32(response_map, 0x08)? {
        response.max_credential_id_length = Some(max_credential_id_length);
    }

    if let Some(transports_value) = response_map.get(&int_key(0x09)) {
        if !transports_value.is_array() {
            return None;
        }
        let mut transports = FidoTransportProtocolSet::new();
        for transport_value in transports_value.get_array() {
            if !transport_value.is_string() {
                return None;
            }
            if let Some(transport) =
                convert_to_fido_transport_protocol(transport_value.get_string())
            {
                transports.insert(transport);
            }
        }
        response.transports = Some(transports);
    }

    if let Some(algorithms_value) = response_map.get(&int_key(0x0a)) {
        if !algorithms_value.is_array() {
            return None;
        }
        let mut algorithms: Vec<i32> = Vec::new();
        for algorithm in algorithms_value.get_array() {
            // Entries are PublicKeyCredentialParameters.
            if !algorithm.is_map() {
                return None;
            }
            let map = algorithm.get_map();
            let type_value = map.get(&Value::from("type"))?;
            if !type_value.is_string() {
                return None;
            }
            if type_value.get_string() != "public-key" {
                continue;
            }
            let alg_value = map.get(&Value::from("alg"))?;
            if !alg_value.is_integer() {
                return None;
            }
            let alg = alg_value.get_integer();
            let Ok(alg) = i32::try_from(alg) else {
                continue;
            };
            algorithms.push(alg);
        }
        response.algorithms = Some(algorithms);
    }

    if let Some(max_large_blob_array) = read_saturated_u32(response_map, 0x0b)? {
        response.max_serialized_large_blob_array = Some(max_large_blob_array);
    }

    if let Some(force_pin_change_value) = response_map.get(&int_key(0x0c)) {
        if !force_pin_change_value.is_bool() {
            return None;
        }
        response.force_pin_change = Some(force_pin_change_value.get_bool());
    }

    if let Some(min_pin_length) = read_saturated_u32(response_map, 0x0d)? {
        response.min_pin_length = Some(min_pin_length);
    }

    // The maxCredBlobLength field is present if and only if credBlob is
    // supported.
    let max_cred_blob_value = response_map.get(&int_key(0x0f));
    if max_cred_blob_value.is_some() != cred_blob_extension_seen {
        return None;
    }
    if cred_blob_extension_seen {
        let value = max_cred_blob_value?;
        if !value.is_unsigned() {
            return None;
        }
        let max_cred_blob_length = u16::try_from(value.get_unsigned()).unwrap_or(u16::MAX);
        // CTAP 2.1 requires at least 32 bytes of credBlob to be supported.
        if max_cred_blob_length < 32 {
            return None;
        }
        response.options.max_cred_blob_length = Some(max_cred_blob_length);
    }

    if let Some(remaining) = read_saturated_u32(response_map, 0x14)? {
        response.remaining_discoverable_credentials = Some(remaining);
    }

    Some(response)
}

/// `FixInvalidUTF8String`. Repairs a text string that the device truncated in
/// the middle of a UTF-8 sequence. CTAP2 devices must store at least 64 bytes
/// of any string, so shorter strings are not repaired. A string that is valid
/// UTF-8 is not repaired either, and nor is one with an invalid sequence in it.
/// The result is the longest prefix that is valid UTF-8 and that
/// [`is_string_utf8`] accepts.
fn fix_invalid_utf8_string(utf8_bytes: &[u8]) -> Option<String> {
    // CTAP2 devices must store at least 64 bytes of any string.
    if utf8_bytes.len() < 64 {
        return None;
    }
    match std::str::from_utf8(utf8_bytes) {
        // The string is complete, so there is nothing to repair.
        Ok(_) => None,
        Err(error) => {
            if error.error_len().is_some() {
                // An invalid sequence in the middle of the string.
                return None;
            }
            // The string ends inside a sequence, which means it was truncated.
            // Keep the longest prefix that is valid UTF-8.
            let prefix = utf8_bytes.get(..error.valid_up_to())?;
            let candidate = std::str::from_utf8(prefix).ok()?;
            // `IsStringUTF8` is stricter than the streaming validator: it
            // rejects code points that should never appear.
            if is_string_utf8(candidate.as_bytes()) {
                Some(candidate.to_string())
            } else {
                None
            }
        }
    }
}

/// `FixInvalidUTF8Value`. Repairs the truncated strings of `value` in place, at
/// the paths that `predicate` permits. `path` is the map keys on the way to
/// `value`.
fn fix_invalid_utf8_value(
    value: &mut Value,
    path: &mut Vec<Value>,
    predicate: CborPathPredicate,
) -> bool {
    match value {
        Value::InvalidUtf8(bytes) => {
            let path_refs: Vec<&Value> = path.iter().collect();
            if !predicate(&path_refs) {
                return false;
            }
            match fix_invalid_utf8_string(bytes) {
                Some(fixed) => {
                    *value = Value::String(fixed);
                    true
                }
                None => false,
            }
        }
        Value::Integer(_)
        | Value::Null
        | Value::Undefined
        | Value::Bool(_)
        | Value::ByteString(_)
        | Value::String(_) => true,
        Value::Array(items) => {
            for child in items.iter_mut() {
                if !fix_invalid_utf8_value(child, path, predicate) {
                    return false;
                }
            }
            true
        }
        Value::Map(map) => {
            let mut entries = map
                .iter()
                .map(|(key, child)| (key.clone(), child.clone()))
                .collect::<Vec<_>>()
                .into_iter();
            let mut fixed_entries = Vec::new();
            let mut ok = true;
            for (key, mut child) in entries.by_ref() {
                if matches!(
                    key,
                    Value::Integer(_) | Value::ByteString(_) | Value::String(_)
                ) {
                    path.push(key.clone());
                    ok = fix_invalid_utf8_value(&mut child, path, predicate);
                    path.pop();
                } else {
                    // Invalid strings in map keys are not supported, and other
                    // types are not permitted as map keys in CTAP2.
                    ok = false;
                }
                fixed_entries.push((key, child));
                if !ok {
                    break;
                }
            }
            // As in the C++ code, the entries after a failure are left as they
            // are, and the entries before it stay repaired.
            fixed_entries.extend(entries);
            // The keys are unchanged, so the entries are still sorted.
            *map = MapValue::from_sorted_unique(fixed_entries);
            ok
        }
    }
}

/// `FixInvalidUTF8`. Repairs the truncated UTF-8 strings of `input` in place,
/// at the paths that `predicate` permits. Returns true if every invalid string
/// was repaired, or if there were none. Returns false if one could not be
/// repaired, was not permitted by `predicate`, or sat under an unsupported map
/// key type. In that case `input` may be partly changed.
#[must_use]
pub fn fix_invalid_utf8(input: &mut Value, predicate: CborPathPredicate) -> bool {
    let mut path: Vec<Value> = Vec::new();
    fix_invalid_utf8_value(input, &mut path, predicate)
}

/// `ToPINUVAuthProtocol`: the PIN protocol with the version `input`, if there
/// is one.
pub fn to_pin_uv_auth_protocol(input: i64) -> Option<PinUvAuthProtocol> {
    if input == i64::from(PinUvAuthProtocol::V1 as u8) {
        Some(PinUvAuthProtocol::V1)
    } else if input == i64::from(PinUvAuthProtocol::V2 as u8) {
        Some(PinUvAuthProtocol::V2)
    } else {
        None
    }
}

/// `RedactCtapGetAssertionResponse`. Returns a copy of a CTAP get-assertion
/// response in which the sensitive fields are replaced by `"[redacted]"`: the
/// signature at 3, the large blob key at 7, the PRF results and the large blob
/// data in the extension outputs at 8.
pub fn redact_ctap_get_assertion_response(cbor: &Value) -> Value {
    const SIGNATURE: i64 = 0x03;
    const LARGE_BLOB_KEY: i64 = 0x07;
    const EXTENSION: i64 = 0x08;

    let signature = device_fido_s5::cbor_util::path([SIGNATURE]);
    let large_blob_key = device_fido_s5::cbor_util::path([LARGE_BLOB_KEY]);
    let prf_results = device_fido_s5::cbor_util::path([
        Value::Integer(EXTENSION),
        Value::from(EXTENSION_PRF),
        Value::from(EXTENSION_PRF_RESULTS),
    ]);
    let large_blob = device_fido_s5::cbor_util::path([
        Value::Integer(EXTENSION),
        Value::from(EXTENSION_LARGE_BLOB),
    ]);
    redact_value_at_paths(
        cbor,
        &[
            &signature[..],
            &large_blob_key[..],
            &prf_results[..],
            &large_blob[..],
        ],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn any_path(_: &[&Value]) -> bool {
        true
    }

    fn only_key_k(path: &[&Value]) -> bool {
        path == [&Value::from("k")]
    }

    #[test]
    fn response_codes() {
        assert_eq!(
            get_response_code(&[]),
            CtapDeviceResponseCode::Ctap2ErrInvalidCbor
        );
        assert_eq!(get_response_code(&[0x00]), CtapDeviceResponseCode::Success);
        assert_eq!(
            get_response_code(&[0x01, 0xff]),
            CtapDeviceResponseCode::Ctap1ErrInvalidCommand
        );
        // 0x20 is not in the CTAP list.
        assert_eq!(
            get_response_code(&[0x20]),
            CtapDeviceResponseCode::Ctap2ErrInvalidCbor
        );
    }

    #[test]
    fn pin_protocols() {
        assert_eq!(to_pin_uv_auth_protocol(1), Some(PinUvAuthProtocol::V1));
        assert_eq!(to_pin_uv_auth_protocol(2), Some(PinUvAuthProtocol::V2));
        assert_eq!(to_pin_uv_auth_protocol(0), None);
        assert_eq!(to_pin_uv_auth_protocol(3), None);
        assert_eq!(to_pin_uv_auth_protocol(257), None);
    }

    #[test]
    fn truncated_utf8_is_repaired_to_its_valid_prefix() {
        // 63 ASCII bytes, then the first two bytes of a three-byte sequence.
        let mut bytes = vec![b'a'; 63];
        bytes.extend_from_slice(&[0xE2, 0x82]);
        let mut value = Value::InvalidUtf8(bytes);
        assert!(fix_invalid_utf8(&mut value, any_path));
        assert_eq!(value, Value::String("a".repeat(63)));
    }

    #[test]
    fn short_or_invalid_utf8_is_not_repaired() {
        let mut short = Value::InvalidUtf8([vec![b'a'; 10], vec![0xE2, 0x82]].concat());
        assert!(!fix_invalid_utf8(&mut short, any_path));

        // An invalid byte in the middle of the string is not a truncation.
        let mut bytes = vec![b'a'; 66];
        bytes.extend_from_slice(&[0xE2, b'A', 0x41]);
        let mut invalid = Value::InvalidUtf8(bytes);
        assert!(!fix_invalid_utf8(&mut invalid, any_path));

        // A complete string is not repaired either.
        let mut complete = Value::InvalidUtf8(vec![b'a'; 70]);
        assert!(!fix_invalid_utf8(&mut complete, any_path));
    }

    #[test]
    fn utf8_repair_follows_the_path_predicate() {
        let mut truncated = vec![b'a'; 63];
        truncated.extend_from_slice(&[0xE2, 0x82]);
        let mut map = MapValue::new();
        map.insert(Value::from("other"), Value::InvalidUtf8(truncated.clone()));
        let mut value = Value::Map(map);
        assert!(!fix_invalid_utf8(&mut value, only_key_k));

        let mut map = MapValue::new();
        map.insert(Value::from("k"), Value::InvalidUtf8(truncated));
        let mut value = Value::Map(map);
        assert!(fix_invalid_utf8(&mut value, only_key_k));
        let mut expected = MapValue::new();
        expected.insert(Value::from("k"), Value::String("a".repeat(63)));
        assert_eq!(value, Value::Map(expected));
    }

    #[test]
    fn utf8_repair_keeps_the_entries_before_a_failure() {
        // The first entry can be repaired, the second cannot, as in the C++
        // code, which repairs in place and stops at the failure.
        let mut truncated = vec![b'a'; 63];
        truncated.extend_from_slice(&[0xE2, 0x82]);
        let mut invalid = vec![b'a'; 66];
        invalid.extend_from_slice(&[0xE2, b'A', 0x41]);
        let mut map = MapValue::new();
        map.insert(Value::Integer(1), Value::InvalidUtf8(truncated));
        map.insert(Value::Integer(2), Value::InvalidUtf8(invalid.clone()));
        let mut value = Value::Map(map);
        assert!(!fix_invalid_utf8(&mut value, any_path));

        let mut expected = MapValue::new();
        expected.insert(Value::Integer(1), Value::String("a".repeat(63)));
        expected.insert(Value::Integer(2), Value::InvalidUtf8(invalid));
        assert_eq!(value, Value::Map(expected));
    }

    #[test]
    fn get_info_minimal_response() {
        // Code 0x00, then {1: ["FIDO_2_0"], 3: 16 zero bytes}.
        let mut buffer = vec![0x00, 0xa2, 0x01, 0x81, 0x68];
        buffer.extend_from_slice(b"FIDO_2_0");
        buffer.extend_from_slice(&[0x03, 0x50]);
        buffer.extend_from_slice(&[0u8; 16]);
        let response = read_ctap_get_info_response(&FeatureList::default(), &buffer)
            .expect("a minimal GetInfo response parses");
        assert!(response.versions.contains(&ProtocolVersion::Ctap2));
        assert_eq!(response.ctap2_versions.len(), 1);
        assert!(response.ctap2_versions.contains(&Ctap2Version::Ctap20));
        assert_eq!(response.aaguid, [0u8; 16]);
        assert_eq!(response.extensions, None);
        assert_eq!(response.pin_protocols, None);
    }

    #[test]
    fn get_info_rejects_bad_responses() {
        let mut duplicate = vec![0x00, 0xa2, 0x01, 0x82, 0x68];
        duplicate.extend_from_slice(b"FIDO_2_0");
        duplicate.push(0x68);
        duplicate.extend_from_slice(b"FIDO_2_0");
        duplicate.extend_from_slice(&[0x03, 0x50]);
        duplicate.extend_from_slice(&[0u8; 16]);
        assert!(read_ctap_get_info_response(&FeatureList::default(), &duplicate).is_none());

        let mut error_code = vec![0x01];
        error_code.extend_from_slice(&duplicate[1..]);
        assert!(read_ctap_get_info_response(&FeatureList::default(), &error_code).is_none());

        assert!(read_ctap_get_info_response(&FeatureList::default(), &[0x00]).is_none());
    }

    #[test]
    fn redaction_replaces_the_signature() {
        let mut map = MapValue::new();
        map.insert(Value::Integer(1), Value::from("rp"));
        map.insert(Value::Integer(3), Value::from(vec![1u8, 2, 3]));
        let redacted = redact_ctap_get_assertion_response(&Value::Map(map));
        let mut expected = MapValue::new();
        expected.insert(Value::Integer(1), Value::from("rp"));
        expected.insert(Value::Integer(3), Value::from("[redacted]"));
        assert_eq!(redacted, Value::Map(expected));
    }
}
