// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/attested_credential_data.h` and `.cc`: the attested credential
//! data of the authenticator data, which holds the AAGUID, the credential ID and
//! the credential public key.

use components_cbor_s1::reader::{Reader, CBOR_MAX_DEPTH};
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::fido_constants::{
    CoseKeyKey, AAGUID_LENGTH, CREDENTIAL_ID_LENGTH_LENGTH, U2F_KEY_HANDLE_LENGTH_OFFSET,
};

use crate::public_key::{cose_key_key, PublicKey};

/// The largest credential ID that the two-byte length field can describe.
const MAX_CREDENTIAL_ID_LENGTH: usize = 0xffff;

/// Attested credential data, as https://www.w3.org/TR/2017/WD-webauthn-20170505/#sec-attestation-data.
#[derive(Debug)]
pub struct AttestedCredentialData {
    aaguid: [u8; AAGUID_LENGTH],
    /// The big-endian length of the credential (i.e. key handle).
    credential_id_length: [u8; CREDENTIAL_ID_LENGTH_LENGTH],
    credential_id: Vec<u8>,
    public_key: Option<PublicKey>,
}

impl AttestedCredentialData {
    /// `AttestedCredentialData::ConsumeFromCtapResponse`. Parses an attested
    /// credential data from a prefix of `buffer`. Returns `None` on error, or
    /// else the parsed value and the (possibly empty) suffix of `buffer` that
    /// was not parsed.
    ///
    /// The public key is parsed with `lib`.
    pub fn consume_from_ctap_response<'a, L: KeyLibrary>(
        lib: &L,
        buffer: &'a [u8],
    ) -> Option<(Self, &'a [u8])> {
        let (aaguid, buffer) = split_array::<AAGUID_LENGTH>(buffer)?;
        let (credential_id_length, buffer) = split_array::<CREDENTIAL_ID_LENGTH_LENGTH>(buffer)?;
        let credential_id_length_value =
            usize::from(credential_id_length[0]) << 8 | usize::from(credential_id_length[1]);
        if buffer.len() < credential_id_length_value {
            return None;
        }
        let credential_id = buffer.get(..credential_id_length_value)?;
        let buffer = buffer.get(credential_id_length_value..)?;

        let mut public_key_byte_len = 0;
        let public_key_cbor =
            Reader::read_consumed(buffer, &mut public_key_byte_len, None, CBOR_MAX_DEPTH)?;
        if !public_key_cbor.is_map() {
            // "CBOR error in COSE public key"
            return None;
        }
        let public_key_cbor_bytes = buffer.get(..public_key_byte_len)?;
        let buffer = buffer.get(public_key_byte_len..)?;
        let public_key_map = public_key_cbor.get_map();

        // kAlg is required to be present. See
        // https://www.w3.org/TR/webauthn/#credentialpublickey. COSE allows it to
        // be a string or an integer, but WebAuthn only negotiates integers.
        let alg = public_key_map.get(&cose_key_key(CoseKeyKey::ALG))?;
        if !alg.is_integer() {
            return None;
        }
        // kKty is required in COSE keys: https://tools.ietf.org/html/rfc8152#section-7
        let kty = public_key_map.get(&cose_key_key(CoseKeyKey::KTY))?;
        if !kty.is_integer() {
            return None;
        }
        // In WebIDL, a `long` is an `int32_t`.
        let algorithm = i32::try_from(alg.get_integer()).ok()?;

        let public_key =
            PublicKey::from_cose_key(lib, algorithm, public_key_cbor_bytes, public_key_map)?;
        Some((
            Self::new(
                aaguid,
                credential_id_length,
                credential_id.to_vec(),
                Some(public_key),
            ),
            buffer,
        ))
    }

    /// `AttestedCredentialData::CreateFromU2fRegisterResponse`.
    ///
    /// As in the C++, the reader does not move when the data is shorter than
    /// the offset: the length byte is then read from the start of `u2f_data`.
    pub fn create_from_u2f_register_response(
        u2f_data: &[u8],
        public_key: Option<PublicKey>,
    ) -> Option<Self> {
        let rest = u2f_data
            .get(U2F_KEY_HANDLE_LENGTH_OFFSET..)
            .unwrap_or(u2f_data);
        let extracted_length = *rest.first()?;
        let credential_id = rest.get(1..1 + usize::from(extracted_length))?.to_vec();
        // For U2F register requests the device AAGUID is set to zeros. U2F
        // responses only use one byte for the length.
        Some(Self::new(
            [0; AAGUID_LENGTH],
            [0, extracted_length],
            credential_id,
            public_key,
        ))
    }

    /// `AttestedCredentialData::AttestedCredentialData` from the parts of the
    /// CTAP response, with the length given as its two bytes.
    ///
    /// # Panics
    ///
    /// If `credential_id_length` does not match the length of `credential_id`,
    /// which is the `CHECK_EQ` of the C++ code.
    pub fn new(
        aaguid: [u8; AAGUID_LENGTH],
        credential_id_length: [u8; CREDENTIAL_ID_LENGTH_LENGTH],
        credential_id: Vec<u8>,
        public_key: Option<PublicKey>,
    ) -> Self {
        let length =
            usize::from(credential_id_length[0]) << 8 | usize::from(credential_id_length[1]);
        assert_eq!(length, credential_id.len());
        Self {
            aaguid,
            credential_id_length,
            credential_id,
            public_key,
        }
    }

    /// `AttestedCredentialData::AttestedCredentialData`, which computes the
    /// length from `credential_id`.
    ///
    /// # Panics
    ///
    /// If `credential_id` is longer than 2^16 - 1 bytes, which is the `CHECK_LE`
    /// of the C++ code.
    pub fn with_credential_id(
        aaguid: [u8; AAGUID_LENGTH],
        credential_id: &[u8],
        public_key: Option<PublicKey>,
    ) -> Self {
        assert!(credential_id.len() <= MAX_CREDENTIAL_ID_LENGTH);
        let length = credential_id.len();
        let credential_id_length = [((length & 0xff00) >> 8) as u8, (length & 0xff) as u8];
        Self::new(
            aaguid,
            credential_id_length,
            credential_id.to_vec(),
            public_key,
        )
    }

    /// `AttestedCredentialData::IsAaguidZero`.
    pub fn is_aaguid_zero(&self) -> bool {
        self.aaguid.iter().all(|&byte| byte == 0)
    }

    /// `AttestedCredentialData::DeleteAaguid`. Replaces the AAGUID with zero
    /// bytes. Returns true if the AAGUID was modified, or false if it was
    /// already zeros.
    pub fn delete_aaguid(&mut self) -> bool {
        if self.is_aaguid_zero() {
            return false;
        }
        self.aaguid = [0; AAGUID_LENGTH];
        true
    }

    /// `AttestedCredentialData::SerializeAsBytes`: the AAGUID, the two length
    /// bytes, the credential ID and the credential public key.
    ///
    /// If there is no public key, no key bytes are appended.
    pub fn serialize_as_bytes(&self) -> Vec<u8> {
        let mut attestation_data = Vec::new();
        attestation_data.extend_from_slice(&self.aaguid);
        attestation_data.extend_from_slice(&self.credential_id_length);
        attestation_data.extend_from_slice(&self.credential_id);
        if let Some(public_key) = &self.public_key {
            attestation_data.extend_from_slice(&public_key.cose_key_bytes);
        }
        attestation_data
    }

    /// `AttestedCredentialData::credential_id`.
    pub fn credential_id(&self) -> &[u8] {
        &self.credential_id
    }

    /// `AttestedCredentialData::aaguid`.
    pub fn aaguid(&self) -> &[u8; AAGUID_LENGTH] {
        &self.aaguid
    }

    /// `AttestedCredentialData::public_key`.
    pub fn public_key(&self) -> Option<&PublicKey> {
        self.public_key.as_ref()
    }
}

/// Splits the first `N` bytes off `buffer`.
fn split_array<const N: usize>(buffer: &[u8]) -> Option<([u8; N], &[u8])> {
    let head: [u8; N] = buffer.get(..N)?.try_into().ok()?;
    Some((head, buffer.get(N..)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_array_takes_exact_prefix() {
        let (head, rest) = split_array::<2>(&[1, 2, 3]).expect("two bytes");
        assert_eq!(head, [1, 2]);
        assert_eq!(rest, &[3][..]);
        assert_eq!(split_array::<4>(&[1, 2, 3]), None);
    }

    #[test]
    fn delete_aaguid_reports_change() {
        let mut data = AttestedCredentialData::with_credential_id([7; AAGUID_LENGTH], &[9], None);
        assert!(!data.is_aaguid_zero());
        assert!(data.delete_aaguid());
        assert!(data.is_aaguid_zero());
        assert!(!data.delete_aaguid());
        assert_eq!(data.credential_id(), &[9][..]);
        assert!(data.public_key().is_none());
    }

    #[test]
    fn u2f_response_without_key_handle_fails() {
        assert!(AttestedCredentialData::create_from_u2f_register_response(&[], None).is_none());
    }
}
