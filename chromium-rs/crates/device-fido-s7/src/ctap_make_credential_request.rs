// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `device/fido/ctap_make_credential_request.h` and
//! `device/fido/ctap_make_credential_request.cc`: the parameters of a CTAP2
//! authenticatorMakeCredential request, the parser of the request map, and the
//! encoder of the request.

use std::sync::Arc;

use chrome_installer_s1::device::fido::json_request::JsonRequest;
use chrome_installer_s1::device::fido::public::authenticator_selection_criteria::AuthenticatorSelectionCriteria;
use chromium_mojom::third_party::blink::public::mojom::webauthn::authenticator::Hint;
use components_cbor_s1::values::{MapValue, Value};
use crypto_s1::hash::sha256;
use crypto_s1::primitives::Primitives;
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::fido_constants::{
    CredProtect, CredProtectRequest, CtapRequestCommand, PinUvAuthProtocol,
    CLIENT_DATA_HASH_LENGTH, EXTENSION_CMTG_KEYS, EXTENSION_CRED_BLOB, EXTENSION_CRED_PROTECT,
    EXTENSION_HMAC_SECRET, EXTENSION_HMAC_SECRET_MC, EXTENSION_LARGE_BLOB,
    EXTENSION_LARGE_BLOB_KEY, EXTENSION_LARGE_BLOB_SUPPORT, EXTENSION_LARGE_BLOB_SUPPORT_PREFERRED,
    EXTENSION_LARGE_BLOB_SUPPORT_REQUIRED, EXTENSION_MIN_PIN_LENGTH, EXTENSION_PRF,
    EXTENSION_PRF_EVAL, EXTENSION_REPLACED_CREDENTIALS, RESIDENT_KEY_MAP_KEY,
    USER_VERIFICATION_MAP_KEY,
};

use device_fido_s1::fido_types::{
    AttestationConveyancePreference, AuthenticatorAttachment, LargeBlobSupport,
    ResidentKeyRequirement, UserVerificationRequirement,
};
use device_fido_s3::pin::{KeyAgreementResponse, TokenResponse};
use device_fido_s4::public_key_credential_descriptor::{self, PublicKeyCredentialDescriptor};
use device_fido_s4::public_key_credential_user_entity::{self, PublicKeyCredentialUserEntity};
use device_fido_s5::prf_input::PrfInput;
use device_fido_s5::public_key_credential_params::{self, PublicKeyCredentialParams};
use device_fido_s5::public_key_credential_rp_entity::{self, PublicKeyCredentialRpEntity};
use device_fido_s6::ctap_request_common::HmacSecret;
use device_fido_s6::device_response_converter::to_pin_uv_auth_protocol;

/// `CtapMakeCredentialRequest::ClientDataHash`.
pub type ClientDataHash = [u8; CLIENT_DATA_HASH_LENGTH];

/// `CtapMakeCredentialRequest::ParseOpts`: optional parameters of
/// [`CtapMakeCredentialRequest::parse_with_opts`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ParseOpts {
    /// `reject_all_extensions` makes parsing fail if any extensions are
    /// present.
    pub reject_all_extensions: bool,
}

/// `CtapMakeCredentialRequest`: the request parameters of
/// authenticatorMakeCredential.
///
/// `K` is the key type of the [`KeyLibrary`] that `pin_key_agreement` was
/// parsed with.
#[derive(Clone)]
pub struct CtapMakeCredentialRequest<K> {
    pub client_data_json: String,
    pub client_data_hash: ClientDataHash,
    pub rp: PublicKeyCredentialRpEntity,
    pub user: PublicKeyCredentialUserEntity,
    pub public_key_credential_params: PublicKeyCredentialParams,
    pub user_verification: UserVerificationRequirement,
    pub authenticator_attachment: AuthenticatorAttachment,
    pub resident_key_required: bool,
    /// `hmac_secret` indicates whether the "hmac-secret" extension should be
    /// asserted to CTAP2 authenticators.
    pub hmac_secret: bool,
    /// `cmtg_key` indicates whether a Credential Manager Trust Group key was
    /// requested.
    pub cmtg_key: bool,
    /// `prf` indicates that the "prf" extension should be asserted to request
    /// that the authenticator associate a PRF with the credential.
    pub prf: bool,
    pub hmac_secret_mc: Option<HmacSecret>,
    /// The ephemeral key used to encrypt PIN material.
    pub pin_key_agreement: Option<KeyAgreementResponse<K>>,
    /// The hashed salts for a PRF evaluation at credential creation time.
    pub prf_input: Option<PrfInput>,
    pub large_blob_support: LargeBlobSupport,
    /// Whether a large blob key should be associated to the new credential
    /// through the "largeBlobKey" extension.
    pub large_blob_key: bool,
    pub exclude_list: Vec<PublicKeyCredentialDescriptor>,
    /// The pinUvAuthParam field.
    pub pin_auth: Option<Vec<u8>>,
    /// The pinUvAuthProtocol field.
    pub pin_protocol: Option<PinUvAuthProtocol>,
    /// The PIN/UV Auth Token response that is used to compute a fresh
    /// pinUvAuthParam for silent probing of `exclude_list`. It is ignored when
    /// encoding this request.
    pub pin_token_for_exclude_list_probing: Option<TokenResponse>,
    pub attestation_preference: AttestationConveyancePreference,
    /// The U2F AppID for excluding credentials.
    pub app_id_exclude: Option<String>,
    /// The level of protection afforded to the credential.
    pub cred_protect: Option<CredProtect>,
    /// True if the credProtect level must be provided by the target
    /// authenticator.
    pub cred_protect_enforce: bool,
    /// Whether the minPinLength extension should be sent.
    pub min_pin_length_requested: bool,
    /// The optional credBlob extension.
    pub cred_blob: Option<Vec<u8>>,
    /// Whether the `replacedCredentials` extension should be asserted.
    pub replaced_credentials: bool,
}

impl<K> CtapMakeCredentialRequest<K> {
    /// The fields that the constructors set, with the C++ defaults for the
    /// rest.
    fn from_parts(
        client_data_json: String,
        client_data_hash: ClientDataHash,
        rp: PublicKeyCredentialRpEntity,
        user: PublicKeyCredentialUserEntity,
        public_key_credential_params: PublicKeyCredentialParams,
    ) -> Self {
        Self {
            client_data_json,
            client_data_hash,
            rp,
            user,
            public_key_credential_params,
            user_verification: UserVerificationRequirement::Discouraged,
            authenticator_attachment: AuthenticatorAttachment::Any,
            resident_key_required: false,
            hmac_secret: false,
            cmtg_key: false,
            prf: false,
            hmac_secret_mc: None,
            pin_key_agreement: None,
            prf_input: None,
            large_blob_support: LargeBlobSupport::NotRequested,
            large_blob_key: false,
            exclude_list: Vec::new(),
            pin_auth: None,
            pin_protocol: None,
            pin_token_for_exclude_list_probing: None,
            attestation_preference: AttestationConveyancePreference::None,
            app_id_exclude: None,
            cred_protect: None,
            cred_protect_enforce: false,
            min_pin_length_requested: false,
            cred_blob: None,
            replaced_credentials: false,
        }
    }

    /// `CtapMakeCredentialRequest::CtapMakeCredentialRequest(std::string,
    /// PublicKeyCredentialRpEntity, PublicKeyCredentialUserEntity,
    /// PublicKeyCredentialParams)`. The client data hash is the SHA-256 of
    /// `client_data_json`, computed with `primitives`.
    pub fn new(
        primitives: &dyn Primitives,
        client_data_json: String,
        rp: PublicKeyCredentialRpEntity,
        user: PublicKeyCredentialUserEntity,
        public_key_credential_params: PublicKeyCredentialParams,
    ) -> Self {
        let client_data_hash = sha256(primitives, client_data_json.as_bytes());
        Self::from_parts(
            client_data_json,
            client_data_hash,
            rp,
            user,
            public_key_credential_params,
        )
    }

    /// `CtapMakeCredentialRequest::Parse(map)`: the same as
    /// [`Self::parse_with_opts`] with the default options.
    ///
    /// The C++ does not take a key library. It is needed here for the COSE key
    /// of the hmac-secret-mc extension, which `lib` parses.
    pub fn parse<L: KeyLibrary<Key = K>>(lib: &L, request_map: &MapValue) -> Option<Self> {
        Self::parse_with_opts(lib, request_map, ParseOpts::default())
    }

    /// `CtapMakeCredentialRequest::Parse(map, opts)`: decodes a CTAP2
    /// authenticatorMakeCredential request. The request's `client_data_json`
    /// is empty and `client_data_hash` is the value from the request.
    ///
    /// Returns `None` if the map is not a valid request. The COSE key of the
    /// hmac-secret-mc extension is parsed with `lib`.
    pub fn parse_with_opts<L: KeyLibrary<Key = K>>(
        lib: &L,
        request_map: &MapValue,
        opts: ParseOpts,
    ) -> Option<Self> {
        if !are_make_credential_request_map_keys_correct(request_map) {
            return None;
        }

        let client_data_hash_value = request_map.get(&Value::Integer(1))?;
        if !client_data_hash_value.is_bytestring() {
            return None;
        }
        let client_data_hash: ClientDataHash =
            client_data_hash_value.get_bytestring().try_into().ok()?;

        let rp_value = request_map.get(&Value::Integer(2))?;
        if !rp_value.is_map() {
            return None;
        }
        let rp = PublicKeyCredentialRpEntity::create_from_cbor_value(rp_value)?;

        let user_value = request_map.get(&Value::Integer(3))?;
        if !user_value.is_map() {
            return None;
        }
        let user = PublicKeyCredentialUserEntity::create_from_cbor_value(user_value)?;

        let params_value = request_map.get(&Value::Integer(4))?;
        let credential_params = PublicKeyCredentialParams::create_from_cbor_value(params_value)?;

        let mut request =
            Self::from_parts(String::new(), client_data_hash, rp, user, credential_params);

        if let Some(exclude_list_value) = request_map.get(&Value::Integer(5)) {
            if !exclude_list_value.is_array() {
                return None;
            }
            let mut exclude_list = Vec::with_capacity(exclude_list_value.get_array().len());
            for credential_descriptor in exclude_list_value.get_array() {
                exclude_list.push(PublicKeyCredentialDescriptor::create_from_cbor_value(
                    credential_descriptor,
                )?);
            }
            request.exclude_list = exclude_list;
        }

        if let Some(enterprise_attestation) = request_map.get(&Value::Integer(10)) {
            if !enterprise_attestation.is_unsigned() {
                return None;
            }
            request.attestation_preference = match enterprise_attestation.get_unsigned() {
                1 => AttestationConveyancePreference::EnterpriseIfRpListedOnAuthenticator,
                2 => AttestationConveyancePreference::EnterpriseApprovedByBrowser,
                _ => return None,
            };
        }

        if let Some(extensions_value) = request_map.get(&Value::Integer(6)) {
            if !extensions_value.is_map() {
                return None;
            }
            let extensions = extensions_value.get_map();
            if opts.reject_all_extensions && !extensions.is_empty() {
                return None;
            }

            for (name_value, value) in extensions.iter() {
                if !name_value.is_string() {
                    return None;
                }
                match name_value.get_string() {
                    EXTENSION_CRED_PROTECT => {
                        if !value.is_unsigned() {
                            return None;
                        }
                        request.cred_protect = Some(match value.get_unsigned() {
                            1 => CredProtect::UvOptional,
                            2 => CredProtect::UvOrCredIdRequired,
                            3 => CredProtect::UvRequired,
                            _ => return None,
                        });
                    }
                    EXTENSION_HMAC_SECRET => {
                        if !value.is_bool() {
                            return None;
                        }
                        request.hmac_secret = value.get_bool();
                    }
                    EXTENSION_HMAC_SECRET_MC => {
                        if !value.is_map() {
                            return None;
                        }
                        request.hmac_secret_mc = Some(HmacSecret::parse(lib, value.get_map())?);
                    }
                    EXTENSION_CMTG_KEYS => {
                        if !value.is_bool() {
                            return None;
                        }
                        request.cmtg_key = value.get_bool();
                    }
                    EXTENSION_PRF => {
                        if !value.is_map() {
                            return None;
                        }
                        let prf = value.get_map();
                        if let Some(eval) = prf.get(&Value::from(EXTENSION_PRF_EVAL)) {
                            request.prf_input = Some(PrfInput::from_cbor(eval)?);
                        }
                        request.prf = true;
                    }
                    EXTENSION_LARGE_BLOB_KEY => {
                        if !value.is_bool() || !value.get_bool() {
                            return None;
                        }
                        request.large_blob_key = true;
                    }
                    EXTENSION_LARGE_BLOB => {
                        if !value.is_map() {
                            return None;
                        }
                        let large_blob_ext = value.get_map();
                        if let Some(support) =
                            large_blob_ext.get(&Value::from(EXTENSION_LARGE_BLOB_SUPPORT))
                        {
                            if !support.is_string() {
                                return None;
                            }
                            request.large_blob_support = match support.get_string() {
                                EXTENSION_LARGE_BLOB_SUPPORT_REQUIRED => LargeBlobSupport::Required,
                                EXTENSION_LARGE_BLOB_SUPPORT_PREFERRED => {
                                    LargeBlobSupport::Preferred
                                }
                                _ => return None,
                            };
                        }
                    }
                    EXTENSION_CRED_BLOB => {
                        if !value.is_bytestring() {
                            return None;
                        }
                        request.cred_blob = Some(value.get_bytestring().to_vec());
                    }
                    EXTENSION_MIN_PIN_LENGTH => {
                        if !value.is_bool() {
                            return None;
                        }
                        request.min_pin_length_requested = value.get_bool();
                    }
                    EXTENSION_REPLACED_CREDENTIALS => {
                        if !value.is_bool() {
                            return None;
                        }
                        request.replaced_credentials = value.get_bool();
                    }
                    _ => {}
                }
            }
        }

        if let Some(option_value) = request_map.get(&Value::Integer(7)) {
            if !option_value.is_map() {
                return None;
            }
            let option_map = option_value.get_map();
            if !is_make_credential_option_map_format_correct(option_map) {
                return None;
            }
            if let Some(resident_key) = option_map.get(&Value::from(RESIDENT_KEY_MAP_KEY)) {
                request.resident_key_required = resident_key.get_bool();
            }
            if let Some(uv) = option_map.get(&Value::from(USER_VERIFICATION_MAP_KEY)) {
                request.user_verification = if uv.get_bool() {
                    UserVerificationRequirement::Required
                } else {
                    UserVerificationRequirement::Discouraged
                };
            }
        }

        if let Some(pin_auth) = request_map.get(&Value::Integer(8)) {
            if !pin_auth.is_bytestring() {
                return None;
            }
            request.pin_auth = Some(pin_auth.get_bytestring().to_vec());
        }

        if let Some(pin_protocol) = request_map.get(&Value::Integer(9)) {
            if !pin_protocol.is_unsigned() || pin_protocol.get_unsigned() > i64::from(u8::MAX) {
                return None;
            }
            request.pin_protocol = Some(to_pin_uv_auth_protocol(pin_protocol.get_unsigned())?);
        }

        Some(request)
    }
}

/// `IsMakeCredentialOptionMapFormatCorrect`: every key is one of the option
/// names, and every value is a bool.
fn is_make_credential_option_map_format_correct(option_map: &MapValue) -> bool {
    option_map.iter().all(|(key, value)| {
        key.is_string()
            && matches!(
                key.get_string(),
                RESIDENT_KEY_MAP_KEY | USER_VERIFICATION_MAP_KEY
            )
            && value.is_bool()
    })
}

/// `AreMakeCredentialRequestMapKeysCorrect`: every key is an integer from 1 to
/// 10.
fn are_make_credential_request_map_keys_correct(request_map: &MapValue) -> bool {
    request_map
        .iter()
        .all(|(key, _)| key.is_integer() && (1..=10).contains(&key.get_integer()))
}

/// `AsCTAPRequestValuePair(const CtapMakeCredentialRequest&)`: serializes the
/// request as the CTAP command and its CBOR map with integer keys.
pub fn as_ctap_request_value_pair<K>(
    request: &CtapMakeCredentialRequest<K>,
) -> (CtapRequestCommand, Option<Value>) {
    let mut cbor_map = MapValue::new();
    cbor_map.insert(
        Value::Integer(1),
        Value::ByteString(request.client_data_hash.to_vec()),
    );
    cbor_map.insert(
        Value::Integer(2),
        public_key_credential_rp_entity::as_cbor(&request.rp),
    );
    cbor_map.insert(
        Value::Integer(3),
        public_key_credential_user_entity::as_cbor(&request.user),
    );
    cbor_map.insert(
        Value::Integer(4),
        public_key_credential_params::as_cbor(&request.public_key_credential_params),
    );
    if !request.exclude_list.is_empty() {
        let exclude_list_array = request
            .exclude_list
            .iter()
            .map(public_key_credential_descriptor::as_cbor)
            .collect();
        cbor_map.insert(Value::Integer(5), Value::Array(exclude_list_array));
    }

    let mut extensions = MapValue::new();

    if request.hmac_secret {
        extensions.insert(Value::from(EXTENSION_HMAC_SECRET), Value::Bool(true));
    }

    if let Some(hmac_secret_mc) = &request.hmac_secret_mc {
        extensions.insert(
            Value::from(EXTENSION_HMAC_SECRET_MC),
            Value::Map(hmac_secret_mc.as_cbor_map_value(request.pin_protocol)),
        );
    }

    if request.prf {
        let mut prf_ext = MapValue::new();
        if let Some(prf_input) = &request.prf_input {
            prf_ext.insert(
                Value::from(EXTENSION_PRF_EVAL),
                Value::Map(prf_input.to_cbor()),
            );
        }
        extensions.insert(Value::from(EXTENSION_PRF), Value::Map(prf_ext));
    }

    if request.large_blob_support != LargeBlobSupport::NotRequested {
        let mut large_blob_ext = MapValue::new();
        large_blob_ext.insert(
            Value::from(EXTENSION_LARGE_BLOB_SUPPORT),
            Value::from(match request.large_blob_support {
                LargeBlobSupport::Required => EXTENSION_LARGE_BLOB_SUPPORT_REQUIRED,
                _ => EXTENSION_LARGE_BLOB_SUPPORT_PREFERRED,
            }),
        );
        extensions.insert(
            Value::from(EXTENSION_LARGE_BLOB),
            Value::Map(large_blob_ext),
        );
    }

    if request.large_blob_key {
        extensions.insert(Value::from(EXTENSION_LARGE_BLOB_KEY), Value::Bool(true));
    }

    if request.cmtg_key {
        extensions.insert(Value::from(EXTENSION_CMTG_KEYS), Value::Bool(true));
    }

    if let Some(cred_protect) = request.cred_protect {
        extensions.insert(
            Value::from(EXTENSION_CRED_PROTECT),
            Value::Integer(i64::from(cred_protect as u8)),
        );
    }

    if let Some(cred_blob) = &request.cred_blob {
        extensions.insert(
            Value::from(EXTENSION_CRED_BLOB),
            Value::ByteString(cred_blob.clone()),
        );
    }

    if request.min_pin_length_requested {
        extensions.insert(Value::from(EXTENSION_MIN_PIN_LENGTH), Value::Bool(true));
    }

    if request.replaced_credentials {
        extensions.insert(
            Value::from(EXTENSION_REPLACED_CREDENTIALS),
            Value::Bool(true),
        );
    }

    if !extensions.is_empty() {
        cbor_map.insert(Value::Integer(6), Value::Map(extensions));
    }

    if let Some(pin_auth) = &request.pin_auth {
        cbor_map.insert(Value::Integer(8), Value::ByteString(pin_auth.clone()));
    }

    if let Some(pin_protocol) = request.pin_protocol {
        cbor_map.insert(
            Value::Integer(9),
            Value::Integer(i64::from(pin_protocol as u8)),
        );
    }

    let mut option_map = MapValue::new();

    // Resident keys are not required by default.
    if request.resident_key_required {
        option_map.insert(
            Value::from(RESIDENT_KEY_MAP_KEY),
            Value::Bool(request.resident_key_required),
        );
    }

    // User verification is not required by default.
    if request.user_verification == UserVerificationRequirement::Required {
        option_map.insert(Value::from(USER_VERIFICATION_MAP_KEY), Value::Bool(true));
    }

    if !option_map.is_empty() {
        cbor_map.insert(Value::Integer(7), Value::Map(option_map));
    }

    match request.attestation_preference {
        AttestationConveyancePreference::EnterpriseIfRpListedOnAuthenticator => {
            cbor_map.insert(Value::Integer(10), Value::Integer(1));
        }
        AttestationConveyancePreference::EnterpriseApprovedByBrowser => {
            cbor_map.insert(Value::Integer(10), Value::Integer(2));
        }
        _ => {}
    }

    (
        CtapRequestCommand::AuthenticatorMakeCredential,
        Some(Value::Map(cbor_map)),
    )
}

/// `MakeCredentialOptions`: the higher-level request parameters that are not
/// part of the makeCredential request itself, or that need the specific
/// authenticator to be combined with them.
#[derive(Clone, Debug)]
pub struct MakeCredentialOptions {
    /// The JSON form of the request. (May be absent.)
    pub json: Option<Arc<JsonRequest>>,
    /// A constraint on the type of authenticator that a credential should be
    /// created on.
    pub authenticator_attachment: AuthenticatorAttachment,
    /// Whether the request should result in the creation of a client-side
    /// discoverable credential.
    pub resident_key: ResidentKeyRequirement,
    /// Whether the authenticator should, or must, perform user verification.
    pub user_verification: UserVerificationRequirement,
    /// The level of protection requested, and whether the target authenticator
    /// must provide it. The second element is true if it must.
    pub cred_protect_request: Option<(CredProtectRequest, bool)>,
    /// Causes the handler to skip the first "touch-only" step to collect a PIN
    /// if exactly one authenticator is discovered.
    pub allow_skipping_pin_touch: bool,
    /// Whether the request selects for authenticators supporting the largeBlobs
    /// extension (`Required`), indicates support on the response
    /// (`Preferred`), or ignores it (`NotRequested`).
    pub large_blob_support: LargeBlobSupport,
    /// Whether the request was created in an off-the-record context.
    pub is_off_the_record_context: bool,
    /// Whether this is a passkey upgrade request, i.e. mediation is
    /// conditional.
    pub is_passkey_upgrade_request: bool,
    /// The hints that the relying party passed.
    pub hints: Vec<Hint>,
}

impl Default for MakeCredentialOptions {
    fn default() -> Self {
        Self {
            json: None,
            authenticator_attachment: AuthenticatorAttachment::Any,
            resident_key: ResidentKeyRequirement::Discouraged,
            user_verification: UserVerificationRequirement::Preferred,
            cred_protect_request: None,
            allow_skipping_pin_touch: false,
            large_blob_support: LargeBlobSupport::NotRequested,
            is_off_the_record_context: false,
            is_passkey_upgrade_request: false,
            hints: Vec::new(),
        }
    }
}

impl MakeCredentialOptions {
    /// `MakeCredentialOptions(const AuthenticatorSelectionCriteria&)`: takes
    /// the attachment, the resident key requirement and the user verification
    /// requirement from the criteria. The other fields have their defaults.
    pub fn from_authenticator_selection_criteria(
        authenticator_selection_criteria: &AuthenticatorSelectionCriteria,
    ) -> Self {
        Self {
            authenticator_attachment: authenticator_selection_criteria.authenticator_attachment,
            resident_key: authenticator_selection_criteria.resident_key,
            user_verification: authenticator_selection_criteria.user_verification_requirement,
            ..Self::default()
        }
    }
}
