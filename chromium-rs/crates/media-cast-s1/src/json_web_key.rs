// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/cdm/json_web_key.{h,cc}`.
//!
//! Key ids and keys are binary, so they are `Vec<u8>`. The JSON values are read
//! with [`Value::from_json_with`] and written with [`Value::to_json`], which
//! sort the keys as `base::DictValue` does.

use chromium_base::strings::{base64url_decode, base64url_encode, Base64UrlDecodePolicy};
use chromium_base::value::{Dict, JsonOptions, Value};
use media_base_s11::content_decryption_module::CdmSessionType;

/// `KeyIdList`: a list of key ids.
pub type KeyIdList = Vec<Vec<u8>>;

/// `KeyIdAndKeyPair`: a key id and the key. The key id is first.
pub type KeyIdAndKeyPair = (Vec<u8>, Vec<u8>);

/// `KeyIdAndKeyPairs`.
pub type KeyIdAndKeyPairs = Vec<KeyIdAndKeyPair>;

/// `kKeysTag`.
pub const KEYS_TAG: &str = "keys";
/// `kKeyTypeTag`.
pub const KEY_TYPE_TAG: &str = "kty";
/// `kKeyTypeOct`: an octet sequence.
pub const KEY_TYPE_OCT: &str = "oct";
/// `kKeyTag`.
pub const KEY_TAG: &str = "k";
/// `kKeyIdTag`.
pub const KEY_ID_TAG: &str = "kid";
/// `kKeyIdsTag`.
pub const KEY_IDS_TAG: &str = "kids";
/// `kTypeTag`.
pub const TYPE_TAG: &str = "type";
/// `kTemporarySession`.
pub const TEMPORARY_SESSION: &str = "temporary";
/// `kPersistentLicenseSession`.
pub const PERSISTENT_LICENSE_SESSION: &str = "persistent-license";

/// `base::EscapeBytesAsInvalidJSONString` (without quotes), from
/// `base/json/string_escape.cc`. Each byte is escaped on its own, so bytes that
/// are not ASCII become `\uXXXX` with the byte as a code point.
fn escape_bytes_as_invalid_json_string(input: &[u8]) -> String {
    let mut dest = String::with_capacity(input.len());
    for &c in input {
        match c {
            b'\x08' => dest.push_str("\\b"),
            b'\x0c' => dest.push_str("\\f"),
            b'\n' => dest.push_str("\\n"),
            b'\r' => dest.push_str("\\r"),
            b'\t' => dest.push_str("\\t"),
            b'\\' => dest.push_str("\\\\"),
            b'"' => dest.push_str("\\\""),
            // Escape < to prevent script execution.
            b'<' => dest.push_str("\\u003C"),
            c if !(32..=126).contains(&c) => dest.push_str(&format!("\\u{:04X}", c)),
            c => dest.push(char::from(c)),
        }
    }
    dest
}

/// `ShortenTo64Characters`: an escaped text of at most 64 characters, for error
/// messages. Only the first 65 bytes are escaped.
fn shorten_to_64_characters(input: &[u8]) -> String {
    let head = &input[..input.len().min(65)];
    let escaped = escape_bytes_as_invalid_json_string(head);
    if escaped.len() <= 64 {
        return escaped;
    }
    // This may end up truncating an escaped character, but the first part of
    // the string should provide enough information.
    format!("{}...", &escaped[..61])
}

/// `CreateJSONDictionary`: a JWK with the key type, the key and the key id.
fn create_json_dictionary(key: &[u8], key_id: &[u8]) -> Dict {
    let mut jwk = Dict::new();
    jwk.insert(KEY_TYPE_TAG.to_string(), Value::from(KEY_TYPE_OCT));
    jwk.insert(
        KEY_TAG.to_string(),
        Value::from(base64url_encode(key, false)),
    );
    jwk.insert(
        KEY_ID_TAG.to_string(),
        Value::from(base64url_encode(key_id, false)),
    );
    jwk
}

/// The value of the session type tag, for a license or a JWK set.
fn session_type_string(session_type: CdmSessionType) -> &'static str {
    match session_type {
        CdmSessionType::Temporary => TEMPORARY_SESSION,
        CdmSessionType::PersistentLicense => PERSISTENT_LICENSE_SESSION,
    }
}

/// `GenerateJWKSet(span key, span key_id)`: a JWK set with one key.
pub fn generate_jwk_set(key: &[u8], key_id: &[u8]) -> String {
    // Create the JWK, and wrap it into a JWK Set.
    let list = vec![Value::Dict(create_json_dictionary(key, key_id))];
    let mut jwk_set = Dict::new();
    jwk_set.insert(KEYS_TAG.to_string(), Value::List(list));
    // Finally serialize `jwk_set` into a string and return it.
    Value::Dict(jwk_set).to_json()
}

/// `GenerateJWKSet(const KeyIdAndKeyPairs&, CdmSessionType)`: a JWK set with
/// the keys and the session type.
pub fn generate_jwk_set_for_keys(keys: &KeyIdAndKeyPairs, session_type: CdmSessionType) -> String {
    let list = keys
        .iter()
        .map(|(key_id, key)| Value::Dict(create_json_dictionary(key, key_id)))
        .collect();
    let mut jwk_set = Dict::new();
    jwk_set.insert(KEYS_TAG.to_string(), Value::List(list));
    jwk_set.insert(
        TYPE_TAG.to_string(),
        Value::from(session_type_string(session_type)),
    );
    // Finally serialize `jwk_set` into a string and return it.
    Value::Dict(jwk_set).to_json()
}

/// `ConvertJwkToKeyPair`: reads one JWK. Returns `None` if it is not a valid
/// octet key.
fn convert_jwk_to_key_pair(jwk: &Dict) -> Option<KeyIdAndKeyPair> {
    // The key type must be "oct", and it must be a string.
    if jwk.get(KEY_TYPE_TAG).and_then(Value::as_str) != Some(KEY_TYPE_OCT) {
        return None;
    }
    // Get the key id and actual key parameters.
    let encoded_key_id = jwk.get(KEY_ID_TAG)?.as_str()?;
    let encoded_key = jwk.get(KEY_TAG)?.as_str()?;

    // Key ID and key are base64url-encoded strings, so decode them.
    let raw_key_id = base64url_decode(encoded_key_id, Base64UrlDecodePolicy::DisallowPadding)?;
    if raw_key_id.is_empty() {
        return None;
    }
    let raw_key = base64url_decode(encoded_key, Base64UrlDecodePolicy::DisallowPadding)?;
    if raw_key.is_empty() {
        return None;
    }
    // Add the decoded key ID and the decoded key to the list.
    Some((raw_key_id, raw_key))
}

/// `ExtractKeysFromJWKSet`: reads the keys and the session type of a JWK set.
/// `keys` and `session_type` are only set when the result is `true`.
pub fn extract_keys_from_jwk_set(
    jwk_set: &[u8],
    keys: &mut KeyIdAndKeyPairs,
    session_type: &mut CdmSessionType,
) -> bool {
    if !jwk_set.is_ascii() {
        return false;
    }
    let Some(text) = std::str::from_utf8(jwk_set).ok() else {
        return false;
    };
    let Some(Value::Dict(dictionary)) =
        Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS)
    else {
        return false;
    };

    // Locate the set from the dictionary.
    let Some(Value::List(list_val)) = dictionary.get(KEYS_TAG) else {
        return false;
    };

    // Create a local list of keys, so that `keys` only gets updated on success.
    let mut local_keys = KeyIdAndKeyPairs::new();
    for jwk in list_val {
        let Value::Dict(jwk) = jwk else {
            return false;
        };
        let Some(key_pair) = convert_jwk_to_key_pair(jwk) else {
            return false;
        };
        local_keys.push(key_pair);
    }

    // Successfully processed all JWKs in the set. Now check if "type" is
    // specified.
    let local_session_type = match dictionary.get(TYPE_TAG) {
        // Not specified, so use the default type.
        None => CdmSessionType::Temporary,
        Some(value) => match value.as_str() {
            Some(TEMPORARY_SESSION) => CdmSessionType::Temporary,
            Some(PERSISTENT_LICENSE_SESSION) => CdmSessionType::PersistentLicense,
            _ => return false,
        },
    };

    // All done.
    *keys = local_keys;
    *session_type = local_session_type;
    true
}

/// `ExtractKeyIdsFromKeyIdsInitData`: reads the key ids of key ids init data.
/// `key_ids` is only set when the result is `true`. On failure, `error_message`
/// says why.
pub fn extract_key_ids_from_key_ids_init_data(
    input: &[u8],
    key_ids: &mut KeyIdList,
    error_message: &mut String,
) -> bool {
    if !input.is_ascii() {
        error_message.clear();
        error_message.push_str("Non ASCII: ");
        error_message.push_str(&shorten_to_64_characters(input));
        return false;
    }
    let Some(text) = std::str::from_utf8(input).ok() else {
        return false;
    };
    let root = Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS);
    let Some(Value::Dict(dictionary)) = root else {
        error_message.clear();
        error_message.push_str("Not valid JSON: ");
        error_message.push_str(&shorten_to_64_characters(input));
        return false;
    };

    // Locate the list of key ids from the dictionary.
    let Some(Value::List(list_val)) = dictionary.get(KEY_IDS_TAG) else {
        error_message.clear();
        error_message.push_str("Missing '");
        error_message.push_str(KEY_IDS_TAG);
        error_message.push_str("' parameter or not a list");
        return false;
    };

    // Create a local list of key ids, so that `key_ids` only gets updated on
    // success.
    let mut local_key_ids = KeyIdList::new();
    for (i, entry) in list_val.iter().enumerate() {
        let Some(encoded_key_id) = entry.as_str() else {
            error_message.clear();
            error_message.push('\'');
            error_message.push_str(KEY_IDS_TAG);
            error_message.push_str("'[");
            error_message.push_str(&i.to_string());
            error_message.push_str("] is not string.");
            return false;
        };

        // Key ID is a base64url-encoded string, so decode it.
        let raw_key_id = base64url_decode(encoded_key_id, Base64UrlDecodePolicy::DisallowPadding);
        let Some(raw_key_id) = raw_key_id.filter(|id| !id.is_empty()) else {
            error_message.clear();
            error_message.push('\'');
            error_message.push_str(KEY_IDS_TAG);
            error_message.push_str("'[");
            error_message.push_str(&i.to_string());
            error_message.push_str("] is not valid base64url encoded. Value: ");
            error_message.push_str(&shorten_to_64_characters(encoded_key_id.as_bytes()));
            return false;
        };

        // Add the decoded key ID to the list.
        local_key_ids.push(raw_key_id);
    }

    // All done.
    *key_ids = local_key_ids;
    error_message.clear();
    true
}

/// `MakeKeyIdsDictionary`: a dictionary with the key ids, encoded as base64url.
fn make_key_ids_dictionary(key_ids: &KeyIdList) -> Dict {
    let mut dictionary = Dict::new();
    let list = key_ids
        .iter()
        .map(|key_id| Value::from(base64url_encode(key_id, false)))
        .collect();
    dictionary.insert(KEY_IDS_TAG.to_string(), Value::List(list));
    dictionary
}

/// `SerializeDictionaryToVector`: the JSON of a dictionary, as bytes.
fn serialize_dictionary_to_vector(dictionary: &Dict) -> Vec<u8> {
    Value::Dict(dictionary.clone()).to_json().into_bytes()
}

/// `CreateLicenseRequest`: a license request for the key ids and the session
/// type.
pub fn create_license_request(key_ids: &KeyIdList, session_type: CdmSessionType) -> Vec<u8> {
    // Create the license request.
    let mut request = make_key_ids_dictionary(key_ids);
    request.insert(
        TYPE_TAG.to_string(),
        Value::from(session_type_string(session_type)),
    );
    // Serialize the license request as bytes.
    serialize_dictionary_to_vector(&request)
}

/// `CreateKeyIdsInitData`: the key ids init data for the key ids.
pub fn create_key_ids_init_data(key_ids: &KeyIdList) -> Vec<u8> {
    serialize_dictionary_to_vector(&make_key_ids_dictionary(key_ids))
}

/// `CreateLicenseReleaseMessage`: the release message for the key ids.
pub fn create_license_release_message(key_ids: &KeyIdList) -> Vec<u8> {
    serialize_dictionary_to_vector(&make_key_ids_dictionary(key_ids))
}

/// `ExtractFirstKeyIdFromLicenseRequest`: reads the first key id of a license.
/// `first_key` is only set when the result is `true`.
pub fn extract_first_key_id_from_license_request(license: &[u8], first_key: &mut Vec<u8>) -> bool {
    if !license.is_ascii() {
        return false;
    }
    let Some(text) = std::str::from_utf8(license).ok() else {
        return false;
    };
    let Some(Value::Dict(dictionary)) =
        Value::from_json_with(text, JsonOptions::CHROMIUM_EXTENSIONS)
    else {
        return false;
    };

    // Locate the list of key ids from the dictionary.
    let Some(Value::List(list_val)) = dictionary.get(KEY_IDS_TAG) else {
        return false;
    };

    // Get the first key.
    let Some(encoded_key) = list_val.first().and_then(Value::as_str) else {
        return false;
    };
    let Some(decoded) = base64url_decode(encoded_key, Base64UrlDecodePolicy::DisallowPadding)
        .filter(|decoded| !decoded.is_empty())
    else {
        return false;
    };
    *first_key = decoded;
    true
}
