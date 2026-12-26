// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/authenticator_get_assertion_response.h` and `.cc`: the response
//! to a get-assertion request, with the authenticator data, the signature and
//! the extension outputs.

use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::fido_constants::{LARGE_BLOB_KEY_LENGTH, RP_ID_HASH_LENGTH};
use device_fido_s1::fido_transport_protocol::FidoTransportProtocol;
use device_fido_s1::fido_types::CredentialType;
use device_fido_s5::large_blob::LargeBlob;

use crate::authenticator_data::{AuthenticatorData, Flag};
use crate::cmtg_key_response::CmtgKeyResponse;
use crate::public_key_credential_descriptor::PublicKeyCredentialDescriptor;
use crate::public_key_credential_user_entity::PublicKeyCredentialUserEntity;

/// The index of the flags byte in a U2F sign response.
const FLAG_INDEX: usize = 0;
/// The index of the signature counter in a U2F sign response.
const COUNTER_INDEX: usize = 1;
/// The length of the signature counter in a U2F sign response.
const COUNTER_LENGTH: usize = 4;
/// The index of the signature in a U2F sign response.
const SIGNATURE_INDEX: usize = 5;

/// The response to a get-assertion request.
#[derive(Debug)]
pub struct AuthenticatorGetAssertionResponse {
    pub authenticator_data: AuthenticatorData,
    pub credential: Option<PublicKeyCredentialDescriptor>,
    pub signature: Vec<u8>,
    pub user_entity: Option<PublicKeyCredentialUserEntity>,
    pub num_credentials: Option<u8>,
    /// The output of the hmac-secret or prf extension. The values have already
    /// been decrypted.
    pub hmac_secret: Option<Vec<u8>>,
    /// True if the authenticator supports hmac-secret in general, but could not
    /// process the extension. This is for the Windows WebAuthn API, where some
    /// versions can only express the extension for make credential.
    pub hmac_secret_not_evaluated: bool,
    /// The large blob key of the credential. Only returned if the request has
    /// the largeBlobKey extension, the authenticator is capable, and the
    /// credential has a large blob key.
    pub large_blob_key: Option<[u8; LARGE_BLOB_KEY_LENGTH]>,
    /// True if the authenticator has a UI and has already shown the account
    /// chooser for an empty allow list.
    pub user_selected: bool,
    /// The large blob associated with the credential.
    pub large_blob: Option<Vec<u8>>,
    /// True if a large blob was written as part of this request.
    pub large_blob_written: bool,
    /// Set only when largeBlob.write succeeded for enclave responses where the
    /// passkey is modified by a large blob write.
    pub updated_encrypted_passkey: Option<Vec<u8>>,
    /// The compressed large blob data when the extension form is used. It is
    /// decompressed during processing and used to populate `large_blob`.
    pub large_blob_extension: Option<LargeBlob>,
    /// The transport used to generate this response. Unknown with the Windows
    /// WebAuthn API.
    pub transport_used: Option<FidoTransportProtocol>,
    /// The CMTG public keys and signatures, if requested and supported.
    pub cmtg_keys: Option<Vec<CmtgKeyResponse>>,
}

impl AuthenticatorGetAssertionResponse {
    /// `AuthenticatorGetAssertionResponse::CreateFromU2fSignResponse`. Parses the
    /// response to a U2F sign request. The signature is checked to be a DER
    /// ECDSA signature by `lib`.
    pub fn create_from_u2f_sign_response<L: KeyLibrary>(
        lib: &L,
        relying_party_id_hash: &[u8; RP_ID_HASH_LENGTH],
        u2f_data: &[u8],
        key_handle: &[u8],
        transport_used: Option<FidoTransportProtocol>,
    ) -> Option<Self> {
        if u2f_data.len() <= SIGNATURE_INDEX {
            return None;
        }
        if key_handle.is_empty() {
            return None;
        }
        let flags = *u2f_data.get(FLAG_INDEX)?;
        if flags & (Flag::ExtensionDataIncluded as u8 | Flag::Attestation as u8) != 0 {
            // U2F responses cannot assert CTAP2 features.
            return None;
        }
        let counter: [u8; COUNTER_LENGTH] = u2f_data
            .get(COUNTER_INDEX..COUNTER_INDEX + COUNTER_LENGTH)?
            .try_into()
            .ok()?;
        let authenticator_data =
            AuthenticatorData::new(*relying_party_id_hash, flags, counter, None, None);
        let signature = u2f_data.get(SIGNATURE_INDEX..)?.to_vec();
        // `ECDSA_SIG_from_bytes`: reject a response whose signature is not DER.
        lib.ecdsa_sig_from_der(&signature)?;
        let mut response = Self::new(authenticator_data, signature, transport_used);
        response.credential = Some(PublicKeyCredentialDescriptor::new(
            CredentialType::PublicKey,
            key_handle.to_vec(),
        ));
        Some(response)
    }

    /// `AuthenticatorGetAssertionResponse::AuthenticatorGetAssertionResponse`.
    pub fn new(
        authenticator_data: AuthenticatorData,
        signature: Vec<u8>,
        transport_used: Option<FidoTransportProtocol>,
    ) -> Self {
        Self {
            authenticator_data,
            credential: None,
            signature,
            user_entity: None,
            num_credentials: None,
            hmac_secret: None,
            hmac_secret_not_evaluated: false,
            large_blob_key: None,
            user_selected: false,
            large_blob: None,
            large_blob_written: false,
            updated_encrypted_passkey: None,
            large_blob_extension: None,
            transport_used,
            cmtg_keys: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::authenticator_data::FlagBits;

    #[test]
    fn new_response_has_no_extension_outputs() {
        let data = AuthenticatorData::from_flags(
            [0; RP_ID_HASH_LENGTH],
            FlagBits::default(),
            0,
            None,
            None,
        );
        let response = AuthenticatorGetAssertionResponse::new(data, vec![1, 2], None);
        assert!(response.credential.is_none());
        assert!(!response.user_selected);
        assert_eq!(response.signature, vec![1, 2]);
    }
}
