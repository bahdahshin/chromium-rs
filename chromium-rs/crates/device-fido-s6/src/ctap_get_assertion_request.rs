// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/ctap_get_assertion_request.h` and
//! `device/fido/ctap_get_assertion_request.cc`: the authenticatorGetAssertion
//! request, its options, and its CBOR encoding.

use std::cmp::Ordering;
use std::rc::Rc;

use chrome_installer_s1::device::fido::json_request::JsonRequest;
use chromium_mojom::third_party::blink::public::mojom::webauthn::authenticator::Hint;
use components_cbor_s1::values::{ArrayValue, MapValue, Value};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::fido_constants::{
    CtapRequestCommand, PinUvAuthProtocol, CLEAN_UP_ALLOWED_MAP_KEY, CLIENT_DATA_HASH_LENGTH,
    EXTENSION_CMTG_KEYS, EXTENSION_CRED_BLOB, EXTENSION_CROSS_DEVICE_FALLBACK_URL,
    EXTENSION_HMAC_SECRET, EXTENSION_LARGE_BLOB, EXTENSION_LARGE_BLOB_KEY,
    EXTENSION_LARGE_BLOB_ORIGINAL_SIZE, EXTENSION_LARGE_BLOB_READ, EXTENSION_LARGE_BLOB_WRITE,
    EXTENSION_PRF, EXTENSION_PRF_EVAL, EXTENSION_PRF_EVAL_BY_CREDENTIAL, USER_PRESENCE_MAP_KEY,
    USER_VERIFICATION_MAP_KEY,
};
use device_fido_s1::fido_types::UserVerificationRequirement;
use device_fido_s3::pin::{KeyAgreementResponse, TokenResponse};
use device_fido_s4::public_key_credential_descriptor::{
    as_cbor as descriptor_as_cbor, PublicKeyCredentialDescriptor,
};
use device_fido_s5::large_blob::LargeBlob;
use device_fido_s5::prf_input::PrfInput;

use crate::ctap_request_common::HmacSecret;
use crate::device_response_converter::to_pin_uv_auth_protocol;

/// `CtapGetAssertionOptions`: the values that a `GetAssertionTask` needs, which
/// are not written into the CBOR of the request.
///
/// `K` is the key type of the [`KeyLibrary`] that `pin_key_agreement` was
/// parsed with.
#[derive(Clone)]
pub struct CtapGetAssertionOptions<K> {
    /// The JSON form of the request, if any.
    pub json: Option<Rc<JsonRequest>>,
    /// The PUAT used for the request. The caller is expected to set this if
    /// needed with the correct permissions.
    pub pin_uv_auth_token: Option<TokenResponse>,
    /// The ephemeral key used to encrypt PIN material.
    pub pin_key_agreement: Option<KeyAgreementResponse<K>>,
    /// `prf_inputs` may contain a default PRFInput without a `credential_id`.
    /// If so, it is the first element and all others have `credential_id`s.
    /// Elements are sorted by `credential_id`s, where present.
    pub prf_inputs: Vec<PrfInput>,
    /// If true, attempt to read a large blob.
    pub large_blob_read: bool,
    /// If set, attempt to write a large blob.
    pub large_blob_write: Option<Vec<u8>>,
    /// Indicates whether the request was created in an off-the-record
    /// BrowserContext (e.g. Chrome Incognito mode).
    pub is_off_the_record_context: bool,
    /// The set of hints passed by the relying party.
    pub hints: Vec<Hint>,
}

impl<K> Default for CtapGetAssertionOptions<K> {
    fn default() -> Self {
        Self {
            json: None,
            pin_uv_auth_token: None,
            pin_key_agreement: None,
            prf_inputs: Vec::new(),
            large_blob_read: false,
            large_blob_write: None,
            is_off_the_record_context: false,
            hints: Vec::new(),
        }
    }
}

/// `CtapGetAssertionRequest::ClientDataHash`.
pub type ClientDataHash = [u8; CLIENT_DATA_HASH_LENGTH];

/// `CtapGetAssertionRequest::ParseOpts`: optional parameters of
/// [`CtapGetAssertionRequest::parse_with_opts`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParseOpts {
    /// If true, parsing fails if any extensions are present.
    pub reject_all_extensions: bool,
}

/// `CtapGetAssertionRequest`: the parameters of an authenticatorGetAssertion
/// request, as the CTAP spec defines them.
#[derive(Clone, Debug)]
pub struct CtapGetAssertionRequest {
    pub rp_id: String,
    pub client_data_json: String,
    pub client_data_hash: ClientDataHash,
    pub user_verification: UserVerificationRequirement,
    pub user_presence_required: bool,
    /// Indicates whether `allow_list` reflects the relying party's credential
    /// records and the authenticator may evict other discoverable credentials
    /// for the selected credential's user handle.
    pub clean_up_allowed: bool,
    pub allow_list: Vec<PublicKeyCredentialDescriptor>,
    pub pin_auth: Option<Vec<u8>>,
    pub pin_protocol: Option<PinUvAuthProtocol>,
    pub app_id: Option<String>,
    pub alternative_application_parameter: Option<[u8; 32]>,
    pub hmac_secret: Option<HmacSecret>,
    pub large_blob_key: bool,
    pub get_cred_blob: bool,
    pub cmtg_key: bool,
    /// `prf_inputs` is non-empty if the `prf` extension is in the request. See
    /// the C++ documentation of `CtapGetAssertionRequest::prf_inputs`.
    pub prf_inputs: Vec<PrfInput>,
    /// These fields indicate that a large-blob operation should be performed
    /// using the largeBlob extension, which includes large blob data directly
    /// in getAssertion requests.
    pub large_blob_extension_read: bool,
    pub large_blob_extension_write: Option<LargeBlob>,
    pub cross_device_fallback_url: Option<String>,
}

/// `CtapGetNextAssertionRequest`: the authenticatorGetNextAssertion request,
/// which has no parameters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CtapGetNextAssertionRequest;

/// `operator<(const PRFInput&, const PRFInput&)`. An input without a
/// `credential_id` sorts before every input with one. Two inputs with
/// `credential_id`s compare by their bytes.
pub fn prf_input_less(a: &PrfInput, b: &PrfInput) -> bool {
    match (&a.credential_id, &b.credential_id) {
        (None, None) => false,
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (Some(a_id), Some(b_id)) => a_id < b_id,
    }
}

/// The ordering that [`prf_input_less`] defines, used to sort `prf_inputs`.
fn compare_prf_inputs(a: &PrfInput, b: &PrfInput) -> Ordering {
    if prf_input_less(a, b) {
        Ordering::Less
    } else if prf_input_less(b, a) {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// `IsGetAssertionOptionMapFormatCorrect`: every key is one of the three
/// option names, and every value is a boolean.
fn is_get_assertion_option_map_format_correct(option_map: &MapValue) -> bool {
    option_map.iter().all(|(key, value)| {
        key.is_string()
            && matches!(
                key.get_string(),
                USER_PRESENCE_MAP_KEY | USER_VERIFICATION_MAP_KEY | CLEAN_UP_ALLOWED_MAP_KEY
            )
            && value.is_bool()
    })
}

/// `AreGetAssertionRequestMapKeysCorrect`: every key is an integer from 1 to 7.
fn are_get_assertion_request_map_keys_correct(request_map: &MapValue) -> bool {
    request_map
        .iter()
        .all(|(key, _)| key.is_integer() && (1..=7).contains(&key.get_integer()))
}

/// A CBOR map key that is an integer.
fn int_key(key: i64) -> Value {
    Value::Integer(key)
}

impl CtapGetAssertionRequest {
    /// `CtapGetAssertionRequest(rp_id, client_data_json)`. The hash of
    /// `client_data_json` is computed with SHA-256 by `primitives`.
    pub fn new(primitives: &dyn Primitives, rp_id: String, client_data_json: String) -> Self {
        let client_data_hash = sha256(primitives, client_data_json.as_bytes());
        Self::with_client_data_hash(rp_id, client_data_json, client_data_hash)
    }

    /// A request with the given hash and every other field at its default.
    fn with_client_data_hash(
        rp_id: String,
        client_data_json: String,
        client_data_hash: ClientDataHash,
    ) -> Self {
        Self {
            rp_id,
            client_data_json,
            client_data_hash,
            user_verification: UserVerificationRequirement::Discouraged,
            user_presence_required: true,
            clean_up_allowed: false,
            allow_list: Vec::new(),
            pin_auth: None,
            pin_protocol: None,
            app_id: None,
            alternative_application_parameter: None,
            hmac_secret: None,
            large_blob_key: false,
            get_cred_blob: false,
            cmtg_key: false,
            prf_inputs: Vec::new(),
            large_blob_extension_read: false,
            large_blob_extension_write: None,
            cross_device_fallback_url: None,
        }
    }

    /// `CtapGetAssertionRequest::Parse(request_map)`, with default options.
    /// See [`Self::parse_with_opts`].
    pub fn parse<L: KeyLibrary>(lib: &L, request_map: &MapValue) -> Option<Self> {
        Self::parse_with_opts(lib, request_map, ParseOpts::default())
    }

    /// `CtapGetAssertionRequest::Parse(request_map, opts)`. Decodes a CTAP2
    /// authenticatorGetAssertion request message. The request's
    /// `client_data_json` is empty and `client_data_hash` is set.
    ///
    /// A `uv` bit of 0 is mapped to `UserVerificationRequirement::Discouraged`.
    /// The COSE key of the hmac-secret extension is parsed with `lib`.
    /// Returns `None` if the request is not valid.
    pub fn parse_with_opts<L: KeyLibrary>(
        lib: &L,
        request_map: &MapValue,
        opts: ParseOpts,
    ) -> Option<Self> {
        if !are_get_assertion_request_map_keys_correct(request_map) {
            return None;
        }

        let rp_id = request_map.get(&int_key(1))?;
        if !rp_id.is_string() {
            return None;
        }

        let client_data_hash_value = request_map.get(&int_key(2))?;
        if !client_data_hash_value.is_bytestring() {
            return None;
        }
        let client_data_hash: ClientDataHash =
            client_data_hash_value.get_bytestring().try_into().ok()?;

        let mut request = Self::with_client_data_hash(
            rp_id.get_string().to_string(),
            String::new(),
            client_data_hash,
        );

        if let Some(allow_list_value) = request_map.get(&int_key(3)) {
            if !allow_list_value.is_array() {
                return None;
            }
            let credential_descriptors = allow_list_value.get_array();
            if credential_descriptors.is_empty() {
                return None;
            }
            let mut allow_list = Vec::new();
            for credential_descriptor in credential_descriptors {
                allow_list.push(PublicKeyCredentialDescriptor::create_from_cbor_value(
                    credential_descriptor,
                )?);
            }
            request.allow_list = allow_list;
        }

        if let Some(extensions_value) = request_map.get(&int_key(4)) {
            if !extensions_value.is_map() {
                return None;
            }
            let extensions = extensions_value.get_map();
            if opts.reject_all_extensions && !extensions.is_empty() {
                return None;
            }
            for (extension_key, extension_value) in extensions.iter() {
                if !extension_key.is_string() {
                    return None;
                }
                let extension_id = extension_key.get_string();
                if extension_id == EXTENSION_HMAC_SECRET {
                    if !extension_value.is_map() {
                        return None;
                    }
                    request.hmac_secret = Some(HmacSecret::parse(lib, extension_value.get_map())?);
                } else if extension_id == EXTENSION_LARGE_BLOB_KEY {
                    if !extension_value.is_bool() || !extension_value.get_bool() {
                        return None;
                    }
                    request.large_blob_key = true;
                } else if extension_id == EXTENSION_CRED_BLOB {
                    if !extension_value.is_bool() || !extension_value.get_bool() {
                        return None;
                    }
                    request.get_cred_blob = true;
                } else if extension_id == EXTENSION_CMTG_KEYS {
                    if !extension_value.is_bool() || !extension_value.get_bool() {
                        return None;
                    }
                    request.cmtg_key = true;
                } else if extension_id == EXTENSION_PRF {
                    if !extension_value.is_map() {
                        return None;
                    }
                    let prf = extension_value.get_map();
                    if let Some(eval_value) = prf.get(&Value::from(EXTENSION_PRF_EVAL)) {
                        request.prf_inputs.push(PrfInput::from_cbor(eval_value)?);
                    }
                    if let Some(by_cred_value) =
                        prf.get(&Value::from(EXTENSION_PRF_EVAL_BY_CREDENTIAL))
                    {
                        if !by_cred_value.is_map() {
                            return None;
                        }
                        for (cred_key, cred_value) in by_cred_value.get_map().iter() {
                            let mut input = PrfInput::from_cbor(cred_value)?;
                            if !cred_key.is_bytestring() {
                                return None;
                            }
                            let credential_id = cred_key.get_bytestring();
                            if credential_id.is_empty() {
                                return None;
                            }
                            input.credential_id = Some(credential_id.to_vec());
                            request.prf_inputs.push(input);
                        }
                    }
                    request.prf_inputs.sort_by(compare_prf_inputs);
                } else if extension_id == EXTENSION_LARGE_BLOB {
                    if !extension_value.is_map() {
                        return None;
                    }
                    let large_blob_ext = extension_value.get_map();
                    let read_value = large_blob_ext.get(&Value::from(EXTENSION_LARGE_BLOB_READ));
                    let write_value = large_blob_ext.get(&Value::from(EXTENSION_LARGE_BLOB_WRITE));
                    let original_size_value =
                        large_blob_ext.get(&Value::from(EXTENSION_LARGE_BLOB_ORIGINAL_SIZE));
                    if read_value.is_some_and(|value| !value.is_bool())
                        || write_value.is_some_and(|value| !value.is_bytestring())
                        || original_size_value.is_some_and(|value| !value.is_unsigned())
                    {
                        return None;
                    }
                    match (read_value, write_value, original_size_value) {
                        (Some(read), None, None) => {
                            request.large_blob_extension_read = read.get_bool();
                        }
                        (None, Some(write), Some(original_size)) => {
                            let original_size = u32::try_from(original_size.get_unsigned()).ok()?;
                            request.large_blob_extension_write = Some(LargeBlob::new(
                                write.get_bytestring().to_vec(),
                                u64::from(original_size),
                            ));
                        }
                        // No other combinations of keys are acceptable.
                        _ => return None,
                    }
                } else if extension_id == EXTENSION_CROSS_DEVICE_FALLBACK_URL {
                    if !extension_value.is_string() {
                        return None;
                    }
                    request.cross_device_fallback_url =
                        Some(extension_value.get_string().to_string());
                }
            }
        }

        if let Some(option_value) = request_map.get(&int_key(5)) {
            if !option_value.is_map() {
                return None;
            }
            let option_map = option_value.get_map();
            if !is_get_assertion_option_map_format_correct(option_map) {
                return None;
            }
            if let Some(user_presence) = option_map.get(&Value::from(USER_PRESENCE_MAP_KEY)) {
                request.user_presence_required = user_presence.get_bool();
            }
            if let Some(uv_option) = option_map.get(&Value::from(USER_VERIFICATION_MAP_KEY)) {
                request.user_verification = if uv_option.get_bool() {
                    UserVerificationRequirement::Required
                } else {
                    UserVerificationRequirement::Discouraged
                };
            }
            if let Some(clean_up_allowed) = option_map.get(&Value::from(CLEAN_UP_ALLOWED_MAP_KEY)) {
                request.clean_up_allowed = clean_up_allowed.get_bool();
            }
            if request.clean_up_allowed && !request.user_presence_required {
                return None;
            }
        }

        if let Some(pin_auth_value) = request_map.get(&int_key(6)) {
            if !pin_auth_value.is_bytestring() {
                return None;
            }
            request.pin_auth = Some(pin_auth_value.get_bytestring().to_vec());
        }

        if let Some(pin_protocol_value) = request_map.get(&int_key(7)) {
            if !pin_protocol_value.is_unsigned()
                || pin_protocol_value.get_unsigned() > i64::from(u8::MAX)
            {
                return None;
            }
            request.pin_protocol =
                Some(to_pin_uv_auth_protocol(pin_protocol_value.get_unsigned())?);
        }

        Some(request)
    }
}

/// `AsCTAPRequestValuePair(const CtapGetAssertionRequest&)`: the command and
/// the CBOR map of a authenticatorGetAssertion request.
///
/// # Panics
///
/// If `large_blob_extension_write` has an original size that does not fit in
/// an `i64`, which is the `base::checked_cast` CHECK of the C++ code.
pub fn as_ctap_request_value_pair(
    request: &CtapGetAssertionRequest,
) -> (CtapRequestCommand, Option<Value>) {
    let mut cbor_map = MapValue::new();
    cbor_map.insert(int_key(1), Value::from(request.rp_id.as_str()));
    cbor_map.insert(
        int_key(2),
        Value::ByteString(request.client_data_hash.to_vec()),
    );
    if !request.allow_list.is_empty() {
        let allow_list_array: ArrayValue =
            request.allow_list.iter().map(descriptor_as_cbor).collect();
        cbor_map.insert(int_key(3), Value::Array(allow_list_array));
    }

    let mut extensions = MapValue::new();
    if request.large_blob_key {
        extensions.insert(Value::from(EXTENSION_LARGE_BLOB_KEY), Value::Bool(true));
    }
    if request.large_blob_extension_read {
        debug_assert!(!request.large_blob_key);
        let mut large_blob_ext = MapValue::new();
        large_blob_ext.insert(Value::from(EXTENSION_LARGE_BLOB_READ), Value::Bool(true));
        extensions.insert(
            Value::from(EXTENSION_LARGE_BLOB),
            Value::Map(large_blob_ext),
        );
    }
    if let Some(large_blob) = &request.large_blob_extension_write {
        debug_assert!(!request.large_blob_key);
        let mut large_blob_ext = MapValue::new();
        large_blob_ext.insert(
            Value::from(EXTENSION_LARGE_BLOB_WRITE),
            Value::ByteString(large_blob.compressed_data.clone()),
        );
        let original_size = i64::try_from(large_blob.original_size)
            .unwrap_or_else(|_| panic!("the original size of a large blob does not fit in i64"));
        large_blob_ext.insert(
            Value::from(EXTENSION_LARGE_BLOB_ORIGINAL_SIZE),
            Value::Integer(original_size),
        );
        extensions.insert(
            Value::from(EXTENSION_LARGE_BLOB),
            Value::Map(large_blob_ext),
        );
    }
    if let Some(hmac_secret) = &request.hmac_secret {
        extensions.insert(
            Value::from(EXTENSION_HMAC_SECRET),
            Value::Map(hmac_secret.as_cbor_map_value(request.pin_protocol)),
        );
    }
    if request.get_cred_blob {
        extensions.insert(Value::from(EXTENSION_CRED_BLOB), Value::Bool(true));
    }
    if let Some(url) = &request.cross_device_fallback_url {
        extensions.insert(
            Value::from(EXTENSION_CROSS_DEVICE_FALLBACK_URL),
            Value::from(url.as_str()),
        );
    }
    if !request.prf_inputs.is_empty() {
        let mut prf = MapValue::new();
        let mut by_cred = MapValue::new();
        for input in &request.prf_inputs {
            match &input.credential_id {
                None => {
                    prf.insert(Value::from(EXTENSION_PRF_EVAL), Value::Map(input.to_cbor()));
                }
                Some(credential_id) => {
                    by_cred.insert(
                        Value::ByteString(credential_id.clone()),
                        Value::Map(input.to_cbor()),
                    );
                }
            }
        }
        if !by_cred.is_empty() {
            prf.insert(
                Value::from(EXTENSION_PRF_EVAL_BY_CREDENTIAL),
                Value::Map(by_cred),
            );
        }
        extensions.insert(Value::from(EXTENSION_PRF), Value::Map(prf));
    }
    if request.cmtg_key {
        extensions.insert(Value::from(EXTENSION_CMTG_KEYS), Value::Bool(true));
    }
    if !extensions.is_empty() {
        cbor_map.insert(int_key(4), Value::Map(extensions));
    }
    if let Some(pin_auth) = &request.pin_auth {
        cbor_map.insert(int_key(6), Value::ByteString(pin_auth.clone()));
    }
    if let Some(pin_protocol) = request.pin_protocol {
        cbor_map.insert(int_key(7), Value::Integer(i64::from(pin_protocol as u8)));
    }

    let mut option_map = MapValue::new();
    // User presence is required by default.
    if !request.user_presence_required {
        option_map.insert(
            Value::from(USER_PRESENCE_MAP_KEY),
            Value::Bool(request.user_presence_required),
        );
    }
    // User verification is not required by default.
    if request.user_verification == UserVerificationRequirement::Required {
        option_map.insert(Value::from(USER_VERIFICATION_MAP_KEY), Value::Bool(true));
    }
    if request.clean_up_allowed {
        assert!(
            request.user_presence_required,
            "cleanUpAllowed requires user presence"
        );
        option_map.insert(Value::from(CLEAN_UP_ALLOWED_MAP_KEY), Value::Bool(true));
    }
    if !option_map.is_empty() {
        cbor_map.insert(int_key(5), Value::Map(option_map));
    }

    (
        CtapRequestCommand::AuthenticatorGetAssertion,
        Some(Value::Map(cbor_map)),
    )
}

/// `AsCTAPRequestValuePair(const CtapGetNextAssertionRequest&)`: the command
/// for authenticatorGetNextAssertion, which has no CBOR parameters.
pub fn as_ctap_next_request_value_pair(
    _request: &CtapGetNextAssertionRequest,
) -> (CtapRequestCommand, Option<Value>) {
    (CtapRequestCommand::AuthenticatorGetNextAssertion, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request_with_hash() -> CtapGetAssertionRequest {
        CtapGetAssertionRequest::with_client_data_hash(
            "example.com".to_string(),
            String::new(),
            [0x11; CLIENT_DATA_HASH_LENGTH],
        )
    }

    fn map_of(entries: Vec<(Value, Value)>) -> Value {
        let mut map = MapValue::new();
        for (key, value) in entries {
            map.insert(key, value);
        }
        Value::Map(map)
    }

    #[test]
    fn default_request_has_only_rp_id_and_hash() {
        let (command, value) = as_ctap_request_value_pair(&request_with_hash());
        assert_eq!(command, CtapRequestCommand::AuthenticatorGetAssertion);
        assert_eq!(
            value,
            Some(map_of(vec![
                (Value::Integer(1), Value::from("example.com")),
                (Value::Integer(2), Value::ByteString(vec![0x11; 32])),
            ]))
        );
    }

    #[test]
    fn options_are_written_only_when_they_differ_from_the_defaults() {
        let mut request = request_with_hash();
        request.user_presence_required = false;
        request.user_verification = UserVerificationRequirement::Required;
        let (_, value) = as_ctap_request_value_pair(&request);
        let options = map_of(vec![
            (Value::from(USER_PRESENCE_MAP_KEY), Value::Bool(false)),
            (Value::from(USER_VERIFICATION_MAP_KEY), Value::Bool(true)),
        ]);
        let expected = map_of(vec![
            (Value::Integer(1), Value::from("example.com")),
            (Value::Integer(2), Value::ByteString(vec![0x11; 32])),
            (Value::Integer(5), options),
        ]);
        assert_eq!(value, Some(expected));
    }

    #[test]
    fn large_blob_write_is_encoded_with_its_original_size() {
        let mut request = request_with_hash();
        request.large_blob_extension_write = Some(LargeBlob::new(vec![7, 8], 100));
        let (_, value) = as_ctap_request_value_pair(&request);
        let large_blob = map_of(vec![
            (
                Value::from(EXTENSION_LARGE_BLOB_WRITE),
                Value::ByteString(vec![7, 8]),
            ),
            (
                Value::from(EXTENSION_LARGE_BLOB_ORIGINAL_SIZE),
                Value::Integer(100),
            ),
        ]);
        let extensions = map_of(vec![(Value::from(EXTENSION_LARGE_BLOB), large_blob)]);
        let Some(Value::Map(map)) = value else {
            panic!("the request is a map");
        };
        assert_eq!(map.get(&Value::Integer(4)), Some(&extensions));
    }

    #[test]
    fn next_assertion_has_no_parameters() {
        assert_eq!(
            as_ctap_next_request_value_pair(&CtapGetNextAssertionRequest),
            (CtapRequestCommand::AuthenticatorGetNextAssertion, None)
        );
    }

    #[test]
    fn prf_inputs_without_a_credential_sort_first() {
        let default_input = PrfInput {
            credential_id: None,
            input1: vec![1],
            salt1: [0; 32],
            input2: None,
            salt2: None,
        };
        let mut by_cred = default_input.clone();
        by_cred.credential_id = Some(vec![1]);
        assert!(prf_input_less(&default_input, &by_cred));
        assert!(!prf_input_less(&by_cred, &default_input));
        assert!(!prf_input_less(&default_input, &default_input));
    }
}
