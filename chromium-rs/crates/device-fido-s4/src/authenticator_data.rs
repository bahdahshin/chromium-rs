// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/authenticator_data.h` and `.cc`: the authenticator data of a
//! WebAuthn response, with its flags, signature counter, attested credential
//! data and extensions.

use components_cbor_s1::reader::{Reader, CBOR_MAX_DEPTH};
use components_cbor_s1::values::{MapValue, Value, ValueView};
use components_cbor_s1::writer::{Writer, DEFAULT_MAX_NESTING_DEPTH};
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::fido_constants::{FLAGS_LENGTH, RP_ID_HASH_LENGTH, SIGN_COUNTER_LENGTH};

use crate::attested_credential_data::AttestedCredentialData;

/// The offset of the attested credential data, after the RP ID hash, the flags
/// and the signature counter.
const ATTESTED_CREDENTIAL_DATA_OFFSET: usize =
    RP_ID_HASH_LENGTH + FLAGS_LENGTH + SIGN_COUNTER_LENGTH;

/// The bits of the flags byte, `AuthenticatorData::Flag`.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    /// The user was present (`UP`).
    TestOfUserPresence = 1 << 0,
    /// The user was verified (`UV`).
    TestOfUserVerification = 1 << 2,
    /// The credential is eligible for backup (`BE`).
    BackupEligible = 1 << 3,
    /// The credential is backed up (`BS`).
    BackupState = 1 << 4,
    /// Attested credential data is included (`AT`).
    Attestation = 1 << 6,
    /// Extension data is included (`ED`).
    ExtensionDataIncluded = 1 << 7,
}

/// The flags that [`AuthenticatorData::from_flags`] sets from booleans.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlagBits {
    /// Sets `Flag::TestOfUserPresence`.
    pub user_present: bool,
    /// Sets `Flag::TestOfUserVerification`.
    pub user_verified: bool,
    /// Sets `Flag::BackupEligible`.
    pub backup_eligible: bool,
    /// Sets `Flag::BackupState`.
    pub backup_state: bool,
}

/// `AuthenticatorDataFlags`: the flags byte for the given bits. The attestation
/// and extension bits follow whether that data is present.
fn authenticator_data_flags(
    bits: FlagBits,
    has_attested_credential_data: bool,
    has_extension_data: bool,
) -> u8 {
    let mut flags = 0;
    if bits.user_present {
        flags |= Flag::TestOfUserPresence as u8;
    }
    if bits.user_verified {
        flags |= Flag::TestOfUserVerification as u8;
    }
    if bits.backup_eligible {
        flags |= Flag::BackupEligible as u8;
    }
    if bits.backup_state {
        flags |= Flag::BackupState as u8;
    }
    if has_attested_credential_data {
        flags |= Flag::Attestation as u8;
    }
    if has_extension_data {
        flags |= Flag::ExtensionDataIncluded as u8;
    }
    flags
}

/// Authenticator data, as https://www.w3.org/TR/webauthn/#authenticator-data.
#[derive(Debug)]
pub struct AuthenticatorData {
    /// The bits of the flags byte. See [`Flag`].
    flags: u8,
    /// The application parameter: a SHA-256 hash of either the RP ID or the
    /// AppID associated with the credential.
    application_parameter: [u8; RP_ID_HASH_LENGTH],
    /// The signature counter, a 32-bit unsigned big-endian integer.
    counter: [u8; SIGN_COUNTER_LENGTH],
    attested_data: Option<AttestedCredentialData>,
    /// If set, a CBOR map.
    extensions: Option<Value>,
}

impl AuthenticatorData {
    /// `AuthenticatorData::DecodeAuthenticatorData`. Parses the authenticator
    /// data of a CTAP response. The attested credential data is parsed with
    /// `lib`.
    pub fn decode_authenticator_data<L: KeyLibrary>(lib: &L, auth_data: &[u8]) -> Option<Self> {
        if auth_data.len() < ATTESTED_CREDENTIAL_DATA_OFFSET {
            return None;
        }
        let application_parameter: [u8; RP_ID_HASH_LENGTH] =
            auth_data.get(..RP_ID_HASH_LENGTH)?.try_into().ok()?;
        let flag_byte = *auth_data.get(RP_ID_HASH_LENGTH)?;
        let counter: [u8; SIGN_COUNTER_LENGTH] = auth_data
            .get(RP_ID_HASH_LENGTH + FLAGS_LENGTH..ATTESTED_CREDENTIAL_DATA_OFFSET)?
            .try_into()
            .ok()?;
        let mut rest = auth_data.get(ATTESTED_CREDENTIAL_DATA_OFFSET..)?;

        let attested_credential_data = if flag_byte & Flag::Attestation as u8 != 0 {
            let (data, remaining) = AttestedCredentialData::consume_from_ctap_response(lib, rest)?;
            rest = remaining;
            Some(data)
        } else {
            None
        };

        let extensions = if flag_byte & Flag::ExtensionDataIncluded as u8 != 0 {
            // The extensions are the whole rest of the data.
            let extensions = Reader::read(rest, None, CBOR_MAX_DEPTH)?;
            if !extensions.is_map() {
                return None;
            }
            Some(extensions)
        } else if !rest.is_empty() {
            return None;
        } else {
            None
        };

        Some(Self::new(
            application_parameter,
            flag_byte,
            counter,
            attested_credential_data,
            extensions,
        ))
    }

    /// `AuthenticatorData::AuthenticatorData`, with the flags byte given.
    ///
    /// The attested credential data must be given if and only if the attestation
    /// flag is set, and the extensions if and only if the extension flag is set.
    ///
    /// # Panics
    ///
    /// If the flags and the data do not agree, which is the `CHECK` of the C++
    /// code.
    pub fn new(
        rp_id_hash: [u8; RP_ID_HASH_LENGTH],
        flags: u8,
        counter: [u8; SIGN_COUNTER_LENGTH],
        attested_credential_data: Option<AttestedCredentialData>,
        extensions: Option<Value>,
    ) -> Self {
        let data = Self {
            flags,
            application_parameter: rp_id_hash,
            counter,
            attested_data: attested_credential_data,
            extensions,
        };
        data.validate_authenticator_data_state_or_crash();
        data
    }

    /// `AuthenticatorData::AuthenticatorData`, with the flags and the signature
    /// counter given as values.
    ///
    /// # Panics
    ///
    /// If the flags and the data do not agree, as for [`AuthenticatorData::new`].
    pub fn from_flags(
        rp_id_hash: [u8; RP_ID_HASH_LENGTH],
        bits: FlagBits,
        sign_counter: u32,
        attested_credential_data: Option<AttestedCredentialData>,
        extensions: Option<Value>,
    ) -> Self {
        let flags = authenticator_data_flags(
            bits,
            attested_credential_data.is_some(),
            extensions.is_some(),
        );
        Self::new(
            rp_id_hash,
            flags,
            sign_counter.to_be_bytes(),
            attested_credential_data,
            extensions,
        )
    }

    /// `AuthenticatorData::DeleteDeviceAaguid`. Replaces the device AAGUID in the
    /// attested credential data with zeros. Returns true if the AAGUID was
    /// modified.
    pub fn delete_device_aaguid(&mut self) -> bool {
        match self.attested_data.as_mut() {
            Some(data) => data.delete_aaguid(),
            None => false,
        }
    }

    /// `AuthenticatorData::EraseExtension`. Deletes the named extension. Returns
    /// true iff the extension was present.
    pub fn erase_extension(&mut self, name: &str) -> bool {
        let Some(extensions) = self.extensions.as_ref() else {
            return false;
        };
        let map = extensions.get_map();
        if !map.contains_key(&Value::from(name)) {
            return false;
        }
        let entries: Vec<(Value, Value)> = map
            .iter()
            .filter(|(key, _)| !is_named_key(key, name))
            .map(|(key, value)| (key.clone(), value.clone()))
            .collect();
        self.extensions = Some(Value::from(MapValue::from_sorted_unique(entries)));
        true
    }

    /// `AuthenticatorData::SerializeToByteArray`: the application parameter, the
    /// flags, the counter, the attested credential data and the extensions.
    pub fn serialize_to_byte_array(&self) -> Vec<u8> {
        let mut authenticator_data = Vec::new();
        authenticator_data.extend_from_slice(&self.application_parameter);
        authenticator_data.push(self.flags);
        authenticator_data.extend_from_slice(&self.counter);
        if let Some(attested) = &self.attested_data {
            // Attestations are returned in registration responses but not in
            // assertion responses.
            authenticator_data.extend(attested.serialize_as_bytes());
        }
        if let Some(extensions) = &self.extensions {
            if let Some(bytes) =
                Writer::write(ValueView::from(extensions), DEFAULT_MAX_NESTING_DEPTH)
            {
                authenticator_data.extend(bytes);
            }
        }
        authenticator_data
    }

    /// `AuthenticatorData::GetCredentialId`: the credential ID from the attested
    /// credential data, or no bytes if there is none.
    pub fn get_credential_id(&self) -> Vec<u8> {
        match &self.attested_data {
            Some(attested) => attested.credential_id().to_vec(),
            None => Vec::new(),
        }
    }

    /// `AuthenticatorData::ValidateAuthenticatorDataStateOrCrash`.
    ///
    /// # Panics
    ///
    /// If the extensions are not a map, or if the flags do not agree with
    /// whether the extensions and the attested credential data are present.
    fn validate_authenticator_data_state_or_crash(&self) {
        assert!(match &self.extensions {
            Some(extensions) => extensions.is_map(),
            None => true,
        });
        assert_eq!(
            self.flags & Flag::ExtensionDataIncluded as u8 != 0,
            self.extensions.is_some()
        );
        assert_eq!(
            self.flags & Flag::Attestation as u8 != 0,
            self.attested_data.is_some()
        );
    }

    /// `AuthenticatorData::attested_data`.
    pub fn attested_data(&self) -> Option<&AttestedCredentialData> {
        self.attested_data.as_ref()
    }

    /// `AuthenticatorData::extensions`. If a value is returned, it is a map.
    pub fn extensions(&self) -> Option<&Value> {
        self.extensions.as_ref()
    }

    /// `AuthenticatorData::application_parameter`.
    pub fn application_parameter(&self) -> &[u8; RP_ID_HASH_LENGTH] {
        &self.application_parameter
    }

    /// `AuthenticatorData::flags`.
    pub fn flags(&self) -> u8 {
        self.flags
    }

    /// `AuthenticatorData::obtained_user_presence`.
    pub fn obtained_user_presence(&self) -> bool {
        self.flags & Flag::TestOfUserPresence as u8 != 0
    }

    /// `AuthenticatorData::obtained_user_verification`.
    pub fn obtained_user_verification(&self) -> bool {
        self.flags & Flag::TestOfUserVerification as u8 != 0
    }

    /// `AuthenticatorData::attestation_credential_included`.
    pub fn attestation_credential_included(&self) -> bool {
        self.flags & Flag::Attestation as u8 != 0
    }

    /// `AuthenticatorData::extension_data_included`.
    pub fn extension_data_included(&self) -> bool {
        self.flags & Flag::ExtensionDataIncluded as u8 != 0
    }

    /// `AuthenticatorData::backup_eligible`.
    pub fn backup_eligible(&self) -> bool {
        self.flags & Flag::BackupEligible as u8 != 0
    }

    /// `AuthenticatorData::backup_state`.
    pub fn backup_state(&self) -> bool {
        self.flags & Flag::BackupState as u8 != 0
    }

    /// `AuthenticatorData::counter`.
    pub fn counter(&self) -> &[u8; SIGN_COUNTER_LENGTH] {
        &self.counter
    }
}

/// Whether `key` is the text string `name`.
fn is_named_key(key: &Value, name: &str) -> bool {
    matches!(key, Value::String(text) if text == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_follow_the_bits() {
        let bits = FlagBits {
            user_present: true,
            user_verified: false,
            backup_eligible: true,
            backup_state: false,
        };
        assert_eq!(
            authenticator_data_flags(bits, false, false),
            Flag::TestOfUserPresence as u8 | Flag::BackupEligible as u8
        );
        assert_eq!(
            authenticator_data_flags(bits, true, true),
            Flag::TestOfUserPresence as u8
                | Flag::BackupEligible as u8
                | Flag::Attestation as u8
                | Flag::ExtensionDataIncluded as u8
        );
    }

    #[test]
    fn counter_is_big_endian() {
        let data = AuthenticatorData::from_flags(
            [0; RP_ID_HASH_LENGTH],
            FlagBits::default(),
            0x0102_0304,
            None,
            None,
        );
        assert_eq!(data.counter(), &[1, 2, 3, 4]);
        assert_eq!(data.flags(), 0);
    }

    #[test]
    fn erase_extension_removes_only_the_named_entry() {
        let mut map = MapValue::new();
        map.insert(Value::from("credProtect"), Value::Integer(2));
        map.insert(Value::from("hmac-secret"), Value::Bool(true));
        let mut data = AuthenticatorData::from_flags(
            [0; RP_ID_HASH_LENGTH],
            FlagBits::default(),
            1,
            None,
            Some(Value::from(map)),
        );
        assert!(!data.erase_extension("missing"));
        assert!(data.erase_extension("credProtect"));
        assert!(!data.erase_extension("credProtect"));
        let remaining = data.extensions().map(Value::get_map).map(MapValue::len);
        assert_eq!(remaining, Some(1));
    }
}
