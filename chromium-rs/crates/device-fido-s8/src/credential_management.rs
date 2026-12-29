// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/credential_management.h` and
//! `device/fido/credential_management.cc`: the requests and the responses of
//! the authenticatorCredentialManagement command, and its preview form.
//!
//! The response types of `device_fido_s7::credential_management` are used
//! here. This module adds the request builders, the parsers and the encoder.

use components_cbor_s1::values::{MapValue, Value};
use device_fido_s1::fido_constants::{CtapRequestCommand, PinUvAuthProtocol, RP_ID_HASH_LENGTH};
use device_fido_s3::pin::{PinEnvironment, TokenResponse};
use device_fido_s4::public_key_credential_descriptor::{
    as_cbor as descriptor_as_cbor, PublicKeyCredentialDescriptor,
};
use device_fido_s4::public_key_credential_user_entity::{
    as_cbor as user_as_cbor, PublicKeyCredentialUserEntity,
};
use device_fido_s5::public_key_credential_rp_entity::PublicKeyCredentialRpEntity;
use device_fido_s7::credential_management::{
    CredentialsMetadataResponse, EnumerateCredentialsResponse,
};

use crate::ctap2_device_operation::AsCtapRequestValuePair;

/// `CredentialManagementRequestKey`: the keys of the request map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CredentialManagementRequestKey {
    SubCommand = 0x01,
    SubCommandParams = 0x02,
    PinProtocol = 0x03,
    PinAuth = 0x04,
}

/// `CredentialManagementRequestParamKey`: the keys of the parameter map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CredentialManagementRequestParamKey {
    RpIdHash = 0x01,
    CredentialId = 0x02,
    User = 0x03,
}

/// `CredentialManagementResponseKey`: the keys of the response map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CredentialManagementResponseKey {
    ExistingResidentCredentialsCount = 0x01,
    MaxPossibleRemainingResidentCredentialsCount = 0x02,
    Rp = 0x03,
    RpIdHash = 0x04,
    TotalRps = 0x05,
    User = 0x06,
    CredentialId = 0x07,
    PublicKey = 0x08,
    TotalCredentials = 0x09,
    CredProtect = 0x0a,
    LargeBlobKey = 0x0b,
}

/// `CredentialManagementSubCommand`: the sub-commands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum CredentialManagementSubCommand {
    GetCredsMetadata = 0x01,
    EnumerateRpsBegin = 0x02,
    EnumerateRpsGetNextRp = 0x03,
    EnumerateCredentialsBegin = 0x04,
    EnumerateCredentialsGetNextCredential = 0x05,
    DeleteCredential = 0x06,
    UpdateUserInformation = 0x07,
}

/// `CredentialManagementRequest::Version`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    /// `kDefault`.
    Default,
    /// `kPreview`.
    Preview,
}

/// A type whose requests are encoded by a static function, as the C++
/// `T::EncodeAsCBOR` is. [`CredentialManagementPreviewRequestAdapter`] uses it.
pub trait EncodeAsCbor {
    /// `T::EncodeAsCBOR(request)`.
    fn encode_as_cbor(request: &Self) -> (CtapRequestCommand, Option<Value>);
}

/// `CredentialManagementPreviewRequestAdapter<T>`: wraps a credential
/// management request, and encodes it with the preview command (0x41) in place
/// of the standard command (0x0a).
pub struct CredentialManagementPreviewRequestAdapter<T> {
    wrapped_request: T,
}

impl<T> CredentialManagementPreviewRequestAdapter<T> {
    /// `CredentialManagementPreviewRequestAdapter(T request)`.
    pub fn new(request: T) -> Self {
        Self {
            wrapped_request: request,
        }
    }
}

impl<T: EncodeAsCbor> CredentialManagementPreviewRequestAdapter<T> {
    /// `EncodeAsCBOR(request)`: the command is the preview command.
    pub fn encode_as_cbor(
        request: &CredentialManagementPreviewRequestAdapter<T>,
    ) -> (CtapRequestCommand, Option<Value>) {
        let mut result = T::encode_as_cbor(&request.wrapped_request);
        debug_assert_eq!(
            result.0,
            CtapRequestCommand::AuthenticatorCredentialManagement
        );
        result.0 = CtapRequestCommand::AuthenticatorCredentialManagementPreview;
        result
    }
}

/// `CredentialManagementRequest`: a request to authenticatorCredentialManagement.
/// The requests are built with the `for_*` functions.
#[derive(Clone, Debug, PartialEq)]
pub struct CredentialManagementRequest {
    pub version: Version,
    pub subcommand: CredentialManagementSubCommand,
    pub params: Option<MapValue>,
    pub pin_protocol: Option<PinUvAuthProtocol>,
    pub pin_auth: Option<Vec<u8>>,
}

impl CredentialManagementRequest {
    /// `CredentialManagementRequest(version, subcommand, params)`.
    pub fn new(
        version: Version,
        subcommand: CredentialManagementSubCommand,
        params: Option<MapValue>,
    ) -> Self {
        Self {
            version,
            subcommand,
            params,
            pin_protocol: None,
            pin_auth: None,
        }
    }

    /// Signs `bytes` with the PIN token, and sets the PIN protocol and the
    /// signature of the request.
    fn set_pin_auth<K>(
        &mut self,
        env: &dyn PinEnvironment<K>,
        token: &TokenResponse,
        bytes: &[u8],
    ) {
        let (protocol, auth) = token.pin_auth(env, bytes);
        self.pin_protocol = Some(protocol);
        self.pin_auth = Some(auth);
    }

    /// `ForGetCredsMetadata()`.
    pub fn for_get_creds_metadata<K>(
        version: Version,
        env: &dyn PinEnvironment<K>,
        token: &TokenResponse,
    ) -> Self {
        let mut request = Self::new(
            version,
            CredentialManagementSubCommand::GetCredsMetadata,
            None,
        );
        request.set_pin_auth(
            env,
            token,
            &[CredentialManagementSubCommand::GetCredsMetadata as u8],
        );
        request
    }

    /// `ForEnumerateRPsBegin()`.
    pub fn for_enumerate_rps_begin<K>(
        version: Version,
        env: &dyn PinEnvironment<K>,
        token: &TokenResponse,
    ) -> Self {
        let mut request = Self::new(
            version,
            CredentialManagementSubCommand::EnumerateRpsBegin,
            None,
        );
        request.set_pin_auth(
            env,
            token,
            &[CredentialManagementSubCommand::EnumerateRpsBegin as u8],
        );
        request
    }

    /// `ForEnumerateRPsGetNext()`: no PIN auth.
    pub fn for_enumerate_rps_get_next(version: Version) -> Self {
        Self::new(
            version,
            CredentialManagementSubCommand::EnumerateRpsGetNextRp,
            None,
        )
    }

    /// `ForEnumerateCredentialsBegin()`: the credentials of the relying party
    /// with the hash `rp_id_hash`.
    pub fn for_enumerate_credentials_begin<K>(
        version: Version,
        env: &dyn PinEnvironment<K>,
        token: &TokenResponse,
        rp_id_hash: [u8; RP_ID_HASH_LENGTH],
    ) -> Self {
        let mut params_map = MapValue::new();
        params_map.insert(
            key(CredentialManagementRequestParamKey::RpIdHash as u8),
            Value::ByteString(rp_id_hash.to_vec()),
        );
        let subcommand = CredentialManagementSubCommand::EnumerateCredentialsBegin;
        let mut request = Self::new(version, subcommand, Some(params_map.clone()));
        let pin_auth_bytes = signed_bytes(subcommand, &params_map);
        request.set_pin_auth(env, token, &pin_auth_bytes);
        request
    }

    /// `ForEnumerateCredentialsGetNext()`: no PIN auth.
    pub fn for_enumerate_credentials_get_next(version: Version) -> Self {
        Self::new(
            version,
            CredentialManagementSubCommand::EnumerateCredentialsGetNextCredential,
            None,
        )
    }

    /// `ForDeleteCredential()`.
    pub fn for_delete_credential<K>(
        version: Version,
        env: &dyn PinEnvironment<K>,
        token: &TokenResponse,
        credential_id: &PublicKeyCredentialDescriptor,
    ) -> Self {
        let mut params_map = MapValue::new();
        params_map.insert(
            key(CredentialManagementRequestParamKey::CredentialId as u8),
            descriptor_as_cbor(credential_id),
        );
        let subcommand = CredentialManagementSubCommand::DeleteCredential;
        let mut request = Self::new(version, subcommand, Some(params_map.clone()));
        let pin_auth_bytes = signed_bytes(subcommand, &params_map);
        request.set_pin_auth(env, token, &pin_auth_bytes);
        request
    }

    /// `ForUpdateUserInformation()`.
    pub fn for_update_user_information<K>(
        version: Version,
        env: &dyn PinEnvironment<K>,
        token: &TokenResponse,
        credential_id: &PublicKeyCredentialDescriptor,
        updated_user: &PublicKeyCredentialUserEntity,
    ) -> Self {
        let mut params_map = MapValue::new();
        params_map.insert(
            key(CredentialManagementRequestParamKey::CredentialId as u8),
            descriptor_as_cbor(credential_id),
        );
        params_map.insert(
            key(CredentialManagementRequestParamKey::User as u8),
            user_as_cbor(updated_user),
        );
        let subcommand = CredentialManagementSubCommand::UpdateUserInformation;
        let mut request = Self::new(version, subcommand, Some(params_map.clone()));
        let pin_auth_bytes = signed_bytes(subcommand, &params_map);
        request.set_pin_auth(env, token, &pin_auth_bytes);
        request
    }
}

/// The integer key `k` of a CBOR map.
fn key(k: u8) -> Value {
    Value::Integer(i64::from(k))
}

/// The bytes that a PIN auth signs: the encoded parameters, with the
/// sub-command in front.
fn signed_bytes(subcommand: CredentialManagementSubCommand, params: &MapValue) -> Vec<u8> {
    let mut bytes =
        crate::ctap2_device_operation::cbor_bytes(&Value::Map(params.clone())).unwrap_or_default();
    bytes.insert(0, subcommand as u8);
    bytes
}

/// `EnumerateRPsResponse`: one relying party of an enumeration. The fields are
/// present when the authenticator sent them.
#[derive(Clone, Debug, PartialEq)]
pub struct EnumerateRpsResponse {
    pub rp: Option<PublicKeyCredentialRpEntity>,
    pub rp_id_hash: Option<[u8; RP_ID_HASH_LENGTH]>,
    pub rp_count: usize,
}

/// `CredentialsMetadataResponse::Parse()`.
pub fn parse_credentials_metadata_response(
    cbor_response: Option<&Value>,
) -> Option<CredentialsMetadataResponse> {
    let response_map = match cbor_response {
        Some(value) if value.is_map() => value.get_map(),
        _ => return None,
    };

    let existing = response_map.get(&key(
        CredentialManagementResponseKey::ExistingResidentCredentialsCount as u8,
    ))?;
    if !existing.is_unsigned() {
        return None;
    }
    let num_existing_credentials = usize::try_from(existing.get_unsigned() as u64).ok()?;

    let remaining = response_map.get(&key(
        CredentialManagementResponseKey::MaxPossibleRemainingResidentCredentialsCount as u8,
    ))?;
    if !remaining.is_unsigned() {
        return None;
    }
    let num_estimated_remaining_credentials =
        usize::try_from(remaining.get_unsigned() as u64).ok()?;

    Some(CredentialsMetadataResponse {
        num_existing_credentials,
        num_estimated_remaining_credentials,
    })
}

/// `EnumerateRPsResponse::Parse()`. `expect_rp_count` says whether the response
/// carries the total number of relying parties.
pub fn parse_enumerate_rps_response(
    expect_rp_count: bool,
    cbor_response: Option<&Value>,
) -> Option<EnumerateRpsResponse> {
    let Some(cbor_response) = cbor_response else {
        // Some authenticators send an empty response if there are no RPs,
        // though the spec does not say so.
        return Some(EnumerateRpsResponse {
            rp: None,
            rp_id_hash: None,
            rp_count: 0,
        });
    };
    if !cbor_response.is_map() || cbor_response.get_map().is_empty() {
        return None;
    }
    let response_map = cbor_response.get_map();

    let mut rp_count = 0usize;
    let total = response_map.get(&key(CredentialManagementResponseKey::TotalRps as u8));
    if !expect_rp_count && total.is_some() {
        return None;
    }
    if expect_rp_count {
        let total = total?;
        if !total.is_unsigned() {
            return None;
        }
        rp_count = usize::try_from(total.get_unsigned() as u64).ok()?;
        if rp_count == 0 {
            if response_map.len() != 1 {
                return None;
            }
            return Some(EnumerateRpsResponse {
                rp: None,
                rp_id_hash: None,
                rp_count: 0,
            });
        }
    }

    let rp_value = response_map.get(&key(CredentialManagementResponseKey::Rp as u8))?;
    let rp = PublicKeyCredentialRpEntity::create_from_cbor_value(rp_value)?;

    let hash_value = response_map.get(&key(CredentialManagementResponseKey::RpIdHash as u8))?;
    if !hash_value.is_bytestring() {
        return None;
    }
    let rp_id_hash: [u8; RP_ID_HASH_LENGTH] = hash_value.get_bytestring().try_into().ok()?;

    Some(EnumerateRpsResponse {
        rp: Some(rp),
        rp_id_hash: Some(rp_id_hash),
        rp_count,
    })
}

/// `EnumerateRPsResponse::StringFixupPredicate()`: in the `rp` field, the
/// `name` may be truncated.
pub fn enumerate_rps_string_fixup_predicate(path: &[&Value]) -> bool {
    match path {
        [first, second]
            if first.is_unsigned()
                && first.get_unsigned() == i64::from(CredentialManagementResponseKey::Rp as u8)
                && second.is_string() =>
        {
            second.get_string() == "name"
        }
        _ => false,
    }
}

/// `EnumerateCredentialsResponse::Parse()`. `expect_credential_count` says
/// whether the response carries the total number of credentials.
pub fn parse_enumerate_credentials_response(
    expect_credential_count: bool,
    cbor_response: Option<&Value>,
) -> Option<EnumerateCredentialsResponse> {
    // Some authenticators send an empty response if they have no credential
    // for a relying party ID hash. The caller does not reach that case.
    let response_map = match cbor_response {
        Some(value) if value.is_map() => value.get_map(),
        _ => return None,
    };

    let user_value = response_map.get(&key(CredentialManagementResponseKey::User as u8))?;
    let user = PublicKeyCredentialUserEntity::create_from_cbor_value(user_value)?;

    let credential_id_value =
        response_map.get(&key(CredentialManagementResponseKey::CredentialId as u8))?;
    let credential_id = PublicKeyCredentialDescriptor::create_from_cbor_value(credential_id_value)?;

    // The public key is ignored, but it must be a map.
    let public_key = response_map.get(&key(CredentialManagementResponseKey::PublicKey as u8))?;
    if !public_key.is_map() {
        return None;
    }

    let large_blob_key =
        match response_map.get(&key(CredentialManagementResponseKey::LargeBlobKey as u8)) {
            None => None,
            Some(value) if value.is_bytestring() => {
                let bytes: [u8; device_fido_s1::fido_constants::LARGE_BLOB_KEY_LENGTH] =
                    value.get_bytestring().try_into().ok()?;
                Some(bytes)
            }
            Some(_) => return None,
        };

    let total_key = key(CredentialManagementResponseKey::TotalCredentials as u8);
    let credential_count = if !expect_credential_count {
        if response_map.contains_key(&total_key) {
            return None;
        }
        0
    } else {
        let total = response_map.get(&total_key)?;
        if !total.is_unsigned() || total.get_unsigned() == 0 {
            return None;
        }
        usize::try_from(total.get_unsigned() as u64).ok()?
    };

    Some(EnumerateCredentialsResponse {
        user,
        credential_id,
        credential_count,
        large_blob_key,
    })
}

/// `EnumerateCredentialsResponse::StringFixupPredicate()`: in the `user` field,
/// the `name` or the `displayName` may be truncated.
pub fn enumerate_credentials_string_fixup_predicate(path: &[&Value]) -> bool {
    match path {
        [first, second]
            if first.is_unsigned()
                && first.get_unsigned()
                    == i64::from(CredentialManagementResponseKey::User as u8)
                && second.is_string() =>
        {
            let user_key = second.get_string();
            user_key == "name" || user_key == "displayName"
        }
        _ => false,
    }
}

/// `AsCTAPRequestValuePair(const CredentialManagementRequest&)`: the command,
/// and the CBOR map of the set fields.
pub fn as_ctap_request_value_pair(
    request: &CredentialManagementRequest,
) -> (CtapRequestCommand, Option<Value>) {
    let mut request_map = MapValue::new();
    request_map.insert(
        key(CredentialManagementRequestKey::SubCommand as u8),
        key(request.subcommand as u8),
    );
    if let Some(params) = &request.params {
        request_map.insert(
            key(CredentialManagementRequestKey::SubCommandParams as u8),
            Value::Map(params.clone()),
        );
    }
    debug_assert_eq!(request.pin_protocol.is_some(), request.pin_auth.is_some());
    if let Some(pin_auth) = &request.pin_auth {
        if let Some(pin_protocol) = request.pin_protocol {
            request_map.insert(
                key(CredentialManagementRequestKey::PinProtocol as u8),
                key(pin_protocol as u8),
            );
        }
        request_map.insert(
            key(CredentialManagementRequestKey::PinAuth as u8),
            Value::ByteString(pin_auth.clone()),
        );
    }

    let command = match request.version {
        Version::Preview => CtapRequestCommand::AuthenticatorCredentialManagementPreview,
        Version::Default => CtapRequestCommand::AuthenticatorCredentialManagement,
    };
    (command, Some(Value::Map(request_map)))
}

impl AsCtapRequestValuePair for CredentialManagementRequest {
    fn as_ctap_request_value_pair(&self) -> (CtapRequestCommand, Option<Value>) {
        as_ctap_request_value_pair(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(v: i64) -> Value {
        Value::Integer(v)
    }

    fn map(entries: Vec<(i64, Value)>) -> Value {
        let mut map = MapValue::new();
        for (key, value) in entries {
            map.insert(Value::Integer(key), value);
        }
        Value::Map(map)
    }

    #[test]
    fn get_next_request_encodes_subcommand_only() {
        let request = CredentialManagementRequest::for_enumerate_rps_get_next(Version::Default);
        assert_eq!(
            as_ctap_request_value_pair(&request),
            (
                CtapRequestCommand::AuthenticatorCredentialManagement,
                Some(map(vec![(0x01, int(3))]))
            )
        );
    }

    #[test]
    fn preview_version_uses_the_preview_command() {
        let request =
            CredentialManagementRequest::for_enumerate_credentials_get_next(Version::Preview);
        assert_eq!(
            as_ctap_request_value_pair(&request).0,
            CtapRequestCommand::AuthenticatorCredentialManagementPreview
        );
        assert_eq!(
            as_ctap_request_value_pair(&request).1,
            Some(map(vec![(0x01, int(5))]))
        );
    }

    #[test]
    fn metadata_response_reads_both_counts() {
        let value = map(vec![(0x01, int(4)), (0x02, int(10))]);
        assert_eq!(
            parse_credentials_metadata_response(Some(&value)),
            Some(CredentialsMetadataResponse {
                num_existing_credentials: 4,
                num_estimated_remaining_credentials: 10,
            })
        );
        let missing = map(vec![(0x01, int(4))]);
        assert_eq!(parse_credentials_metadata_response(Some(&missing)), None);
    }

    #[test]
    fn absent_rp_response_is_empty() {
        assert_eq!(
            parse_enumerate_rps_response(true, None),
            Some(EnumerateRpsResponse {
                rp: None,
                rp_id_hash: None,
                rp_count: 0,
            })
        );
    }

    #[test]
    fn zero_rp_count_must_be_the_only_key() {
        let only_total = map(vec![(0x05, int(0))]);
        assert_eq!(
            parse_enumerate_rps_response(true, Some(&only_total)).map(|r| r.rp_count),
            Some(0)
        );
        let with_extra = map(vec![(0x05, int(0)), (0x03, int(1))]);
        assert_eq!(parse_enumerate_rps_response(true, Some(&with_extra)), None);
    }

    #[test]
    fn total_rps_is_rejected_when_not_expected() {
        let value = map(vec![(0x05, int(1))]);
        assert_eq!(parse_enumerate_rps_response(false, Some(&value)), None);
    }

    #[test]
    fn string_fixup_predicates_name_the_truncatable_fields() {
        let rp = int(0x03);
        let name = Value::from("name");
        let display = Value::from("displayName");
        assert!(enumerate_rps_string_fixup_predicate(&[&rp, &name]));
        assert!(!enumerate_rps_string_fixup_predicate(&[&rp, &display]));

        let user = int(0x06);
        assert!(enumerate_credentials_string_fixup_predicate(&[
            &user, &display
        ]));
        assert!(!enumerate_credentials_string_fixup_predicate(&[&rp, &name]));
    }
}
