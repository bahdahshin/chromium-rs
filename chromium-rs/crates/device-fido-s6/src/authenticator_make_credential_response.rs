// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/authenticator_make_credential_response.h` and
//! `device/fido/authenticator_make_credential_response.cc`: the response to an
//! authenticatorMakeCredential request.

use components_cbor_s1::values::{MapValue, Value, ValueView};
use components_cbor_s1::writer::{Writer, DEFAULT_MAX_NESTING_DEPTH};
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::fido_constants::{
    CoseAlgorithmIdentifier, EXTENSION_CMTG_KEYS, EXTENSION_LARGE_BLOB,
    EXTENSION_LARGE_BLOB_SUPPORTED, EXTENSION_PRF, EXTENSION_PRF_ENABLED, EXTENSION_PRF_FIRST,
    EXTENSION_PRF_OUTPUT_SIZE, EXTENSION_PRF_RESULTS, EXTENSION_PRF_SECOND, LARGE_BLOB_KEY_LENGTH,
};
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s1::fido_transport_protocol::FidoTransportProtocolSet;
use device_fido_s1::fido_types::LargeBlobSupportType;
use device_fido_s4::attestation_object::AttestationObject;
use device_fido_s4::attestation_statement::as_cbor as statement_as_cbor;
use device_fido_s4::attestation_statement_formats::FidoAttestationStatement;
use device_fido_s4::attested_credential_data::AttestedCredentialData;
use device_fido_s4::authenticator_data::{AuthenticatorData, Flag};
use device_fido_s4::cmtg_key_response::{cmtg_signatures_as_cbor, CmtgKeyResponse};
use device_fido_s4::public_key::PublicKey;

/// `AuthenticatorMakeCredentialResponse`: the attestation object and the
/// extra information that the authenticator returned with it.
pub struct AuthenticatorMakeCredentialResponse {
    /// The attestation format, the authenticator data and the attestation
    /// statement.
    pub attestation_object: AttestationObject,
    /// True if the authenticator indicated that it returned an enterprise
    /// attestation. U2F authenticators can support enterprise or individual
    /// attestation but cannot indicate when they have done so, so this is
    /// always false in the U2F case.
    pub enterprise_attestation_returned: bool,
    /// Whether the created credential is client-side discoverable. `None` if no
    /// discoverable credential was requested, but the authenticator may have
    /// created one anyway.
    pub is_resident_key: Option<bool>,
    /// True iff a filter indicated that the attestation should not be returned.
    /// `AuthenticatorCommon` acts on this based on enterprise policy.
    pub attestation_should_be_filtered: bool,
    /// The full set of transports supported by the authenticator, if known.
    pub transports: Option<FidoTransportProtocolSet>,
    /// The transport used to register the credential. `None` where it cannot
    /// be determined (Windows).
    pub transport_used: Option<FidoTransportProtocol>,
    /// Whether the credential has an associated large blob key or supports the
    /// largeBlob extension.
    pub large_blob_type: Option<LargeBlobSupportType>,
    /// Whether a PRF is configured for this credential. This only reflects the
    /// output of the `prf` extension.
    pub prf_enabled: bool,
    /// The output of the hmac-secret-mc or prf extension. The values have
    /// already been decrypted.
    pub prf_results: Option<Vec<u8>>,
    /// The CMTG keys, if the client requested them and the authenticator
    /// supported them.
    pub cmtg_keys: Option<Vec<CmtgKeyResponse>>,
    /// The replaced credentials, if the client requested the
    /// `replacedCredentials` extension and the authenticator supported it.
    pub replaced_credentials: Option<Vec<Vec<u8>>>,
}

impl AuthenticatorMakeCredentialResponse {
    /// `AuthenticatorMakeCredentialResponse::AuthenticatorMakeCredentialResponse`.
    pub fn new(
        transport_used: Option<FidoTransportProtocol>,
        attestation_object: AttestationObject,
    ) -> Self {
        Self {
            attestation_object,
            enterprise_attestation_returned: false,
            is_resident_key: None,
            attestation_should_be_filtered: false,
            transports: None,
            transport_used,
            large_blob_type: None,
            prf_enabled: false,
            prf_results: None,
            cmtg_keys: None,
            replaced_credentials: None,
        }
    }

    /// `AuthenticatorMakeCredentialResponse::CreateFromU2fRegisterResponse`.
    /// Builds the response from a U2F registration response. The counter is
    /// zero, and the authenticator data has the user presence and attestation
    /// flags. Returns `None` if the public key, the attested credential data or
    /// the attestation statement cannot be parsed. The public key is checked by
    /// `lib`.
    pub fn create_from_u2f_register_response<L: KeyLibrary>(
        lib: &L,
        transport_used: Option<FidoTransportProtocol>,
        relying_party_id_hash: &[u8; 32],
        u2f_data: &[u8],
    ) -> Option<Self> {
        let public_key = PublicKey::from_u2f_registration_response(
            lib,
            CoseAlgorithmIdentifier::Es256 as i32,
            u2f_data,
        )?;
        let attested_credential_data =
            AttestedCredentialData::create_from_u2f_register_response(u2f_data, Some(public_key))?;

        // The counter is zeroed out for Register requests.
        let counter = [0u8; 4];
        let flags = Flag::TestOfUserPresence as u8 | Flag::Attestation as u8;
        let authenticator_data = AuthenticatorData::new(
            *relying_party_id_hash,
            flags,
            counter,
            Some(attested_credential_data),
            None,
        );

        let fido_attestation_statement =
            FidoAttestationStatement::create_from_u2f_register_response(u2f_data)?;

        let mut response = Self::new(
            transport_used,
            AttestationObject::new(authenticator_data, Box::new(fido_attestation_statement)),
        );
        response.is_resident_key = Some(false);
        Some(response)
    }

    /// `AuthenticatorMakeCredentialResponse::GetCBOREncodedAttestationObject`.
    /// Returns an empty vector if the object cannot be encoded.
    pub fn get_cbor_encoded_attestation_object(&self) -> Vec<u8> {
        let value = self.attestation_object.as_cbor();
        Writer::write(ValueView::from(&value), DEFAULT_MAX_NESTING_DEPTH).unwrap_or_default()
    }

    /// `AuthenticatorMakeCredentialResponse::GetRpIdHash`.
    pub fn get_rp_id_hash(&self) -> &[u8; 32] {
        self.attestation_object.rp_id_hash()
    }
}

/// `AsCTAPStyleCBORBytes`. Encodes `response` as a CTAP2 response: a map with
/// the attestation format at 1, the authenticator data at 2, the attestation
/// statement at 3, and, where present, the enterprise attestation flag at 4,
/// the large blob key at 5 and the unsigned extension outputs at 6.
///
/// # Panics
///
/// If `prf_results` is neither 32 nor 64 bytes long, which is the `CHECK_EQ`
/// of the C++ code.
pub fn as_ctap_style_cbor_bytes(response: &AuthenticatorMakeCredentialResponse) -> Vec<u8> {
    let object = &response.attestation_object;

    let mut map = MapValue::new();
    map.insert(
        Value::Integer(1),
        Value::from(object.attestation_statement().format_name()),
    );
    map.insert(
        Value::Integer(2),
        Value::ByteString(object.authenticator_data().serialize_to_byte_array()),
    );
    map.insert(
        Value::Integer(3),
        statement_as_cbor(object.attestation_statement()),
    );

    if response.enterprise_attestation_returned {
        map.insert(Value::Integer(4), Value::Bool(true));
    }
    if response.large_blob_type == Some(LargeBlobSupportType::Key) {
        // Chrome ignores the value of the large blob key on make credential
        // requests.
        map.insert(
            Value::Integer(5),
            Value::ByteString(vec![0u8; LARGE_BLOB_KEY_LENGTH]),
        );
    }

    let mut unsigned_extension_outputs = MapValue::new();
    if response.prf_enabled {
        let mut prf = MapValue::new();
        prf.insert(Value::from(EXTENSION_PRF_ENABLED), Value::Bool(true));
        if let Some(results) = &response.prf_results {
            let mut prf_results = MapValue::new();
            if results.len() == EXTENSION_PRF_OUTPUT_SIZE {
                prf_results.insert(
                    Value::from(EXTENSION_PRF_FIRST),
                    Value::ByteString(results.clone()),
                );
            } else {
                assert_eq!(results.len(), 2 * EXTENSION_PRF_OUTPUT_SIZE);
                let (first, second) = results.split_at(EXTENSION_PRF_OUTPUT_SIZE);
                prf_results.insert(
                    Value::from(EXTENSION_PRF_FIRST),
                    Value::ByteString(first.to_vec()),
                );
                prf_results.insert(
                    Value::from(EXTENSION_PRF_SECOND),
                    Value::ByteString(second.to_vec()),
                );
            }
            prf.insert(Value::from(EXTENSION_PRF_RESULTS), Value::Map(prf_results));
        }
        unsigned_extension_outputs.insert(Value::from(EXTENSION_PRF), Value::Map(prf));
    }
    if response.large_blob_type == Some(LargeBlobSupportType::Extension) {
        let mut large_blob_ext = MapValue::new();
        large_blob_ext.insert(
            Value::from(EXTENSION_LARGE_BLOB_SUPPORTED),
            Value::Bool(true),
        );
        unsigned_extension_outputs.insert(
            Value::from(EXTENSION_LARGE_BLOB),
            Value::Map(large_blob_ext),
        );
    }
    if let Some(cmtg_keys) = &response.cmtg_keys {
        unsigned_extension_outputs.insert(
            Value::from(EXTENSION_CMTG_KEYS),
            cmtg_signatures_as_cbor(cmtg_keys),
        );
    }
    if !unsigned_extension_outputs.is_empty() {
        map.insert(Value::Integer(6), Value::Map(unsigned_extension_outputs));
    }

    let value = Value::Map(map);
    let encoded_bytes = Writer::write(ValueView::from(&value), DEFAULT_MAX_NESTING_DEPTH);
    debug_assert!(encoded_bytes.is_some());
    encoded_bytes.unwrap_or_default()
}
