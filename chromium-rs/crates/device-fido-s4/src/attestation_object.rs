// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/attestation_object.h` and `.cc`: the attestation object of a
//! registration response, which holds the authenticator data and the
//! attestation statement.

use components_cbor_s1::reader::{Reader, CBOR_MAX_DEPTH};
use components_cbor_s1::values::{MapValue, Value, ValueView};
use components_cbor_s1::writer::{Writer, DEFAULT_MAX_NESTING_DEPTH};
use crypto_s2::keypair::KeyLibrary;
use device_fido_s1::fido_constants::{
    ATTESTATION_STATEMENT_KEY, AUTH_DATA_KEY, FORMAT_KEY, RP_ID_HASH_LENGTH,
};

use crate::attestation_statement::{as_cbor, AttestationStatement, NoneAttestationStatement};
use crate::authenticator_data::AuthenticatorData;
use crate::opaque_attestation_statement::OpaqueAttestationStatement;

/// The parts of an attestation object that a browser needs to build its
/// response to a `create()` call. `ResponseFields` in C++.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResponseFields {
    /// The attestation object, possibly with its attestation erased.
    pub attestation_object_bytes: Vec<u8>,
    /// The serialized authenticator data.
    pub authenticator_data: Vec<u8>,
    /// The DER public key, if the key has one.
    pub public_key_der: Option<Vec<u8>>,
    /// The COSE algorithm of the public key.
    pub public_key_algo: i32,
}

/// Whether to include the AAGUID of the device in an erased attestation.
/// `AttestationObject::AAGUID` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aaguid {
    /// Replace the AAGUID with zero bytes.
    Erase,
    /// Keep the AAGUID.
    Include,
}

/// An attestation object: the authenticator data and the attestation statement.
pub struct AttestationObject {
    authenticator_data: AuthenticatorData,
    attestation_statement: Box<dyn AttestationStatement>,
}

impl AttestationObject {
    /// `AttestationObject::Parse`. Parses an attestation object, whose
    /// authenticator data is parsed with `lib`.
    pub fn parse<L: KeyLibrary>(lib: &L, value: &Value) -> Option<Self> {
        let Value::Map(map) = value else {
            return None;
        };
        let format = match map.get(&Value::from(FORMAT_KEY))? {
            Value::String(format) => format.clone(),
            _ => return None,
        };
        let attestation_statement = map.get(&Value::from(ATTESTATION_STATEMENT_KEY))?;
        let statement = OpaqueAttestationStatement::new(format, attestation_statement.clone());
        let auth_data = match map.get(&Value::from(AUTH_DATA_KEY))? {
            Value::ByteString(auth_data) => auth_data,
            _ => return None,
        };
        let authenticator_data = AuthenticatorData::decode_authenticator_data(lib, auth_data)?;
        Some(Self::new(authenticator_data, Box::new(statement)))
    }

    /// `AttestationObject::ParseForResponseFields`. Parses a serialized
    /// attestation object and extracts the fields that a browser needs to build
    /// its response to a `create()` call. If `attestation_acceptable` is false,
    /// the attestation statement is erased in the returned bytes.
    pub fn parse_for_response_fields<L: KeyLibrary>(
        lib: &L,
        attestation_object_bytes: Vec<u8>,
        attestation_acceptable: bool,
    ) -> Option<ResponseFields> {
        let attestation_object_map = Reader::read(&attestation_object_bytes, None, CBOR_MAX_DEPTH)?;
        if !attestation_object_map.is_map() {
            return None;
        }
        let mut attestation_object = Self::parse(lib, &attestation_object_map)?;
        let (public_key_der, public_key_algo) = {
            // A parsed attestation always has a key here. A missing key is
            // reported as no result.
            let public_key = attestation_object
                .authenticator_data
                .attested_data()?
                .public_key()?;
            (public_key.der_bytes.clone(), public_key.algorithm)
        };
        let attestation_object_bytes = if attestation_acceptable {
            attestation_object_bytes
        } else if attestation_object.erase_attestation_statement(Aaguid::Include) {
            // The encoding of a map that was just read does not fail. If it
            // did, the result is `None`.
            Writer::write(
                ValueView::from(&attestation_object.as_cbor()),
                DEFAULT_MAX_NESTING_DEPTH,
            )?
        } else {
            attestation_object_bytes
        };
        Some(ResponseFields {
            attestation_object_bytes,
            authenticator_data: attestation_object
                .authenticator_data
                .serialize_to_byte_array(),
            public_key_der,
            public_key_algo,
        })
    }

    /// `AttestationObject::AttestationObject`.
    pub fn new(data: AuthenticatorData, statement: Box<dyn AttestationStatement>) -> Self {
        Self {
            authenticator_data: data,
            attestation_statement: statement,
        }
    }

    /// `AttestationObject::GetCredentialId`.
    pub fn get_credential_id(&self) -> Vec<u8> {
        self.authenticator_data.get_credential_id()
    }

    /// `AttestationObject::EraseAttestationStatement`. Replaces the attestation
    /// statement with a "none" attestation, and replaces the device AAGUID with
    /// zero bytes unless `erase_aaguid` is `Aaguid::Include`. Returns true if any
    /// change was made.
    pub fn erase_attestation_statement(&mut self, erase_aaguid: Aaguid) -> bool {
        let mut did_make_change = false;
        if !self.attestation_statement.is_none_attestation() {
            self.attestation_statement = Box::new(NoneAttestationStatement::new());
            did_make_change = true;
        }
        if erase_aaguid == Aaguid::Erase {
            did_make_change |= self.authenticator_data.delete_device_aaguid();
        }
        did_make_change
    }

    /// `AttestationObject::EraseExtension`. Returns true iff the extension was
    /// present.
    pub fn erase_extension(&mut self, name: &str) -> bool {
        self.authenticator_data.erase_extension(name)
    }

    /// `AttestationObject::IsSelfAttestation`. Returns true if the attestation is
    /// a "self" attestation. Self-attestation also requires that the AAGUID is
    /// zero.
    pub fn is_self_attestation(&self) -> bool {
        if !self.attestation_statement.is_self_attestation() {
            return false;
        }
        match self.authenticator_data.attested_data() {
            Some(attested) => attested.is_aaguid_zero(),
            None => true,
        }
    }

    /// `AttestationObject::IsAttestationCertificateInappropriatelyIdentifying`.
    pub fn is_attestation_certificate_inappropriately_identifying(&self) -> bool {
        self.attestation_statement
            .is_attestation_certificate_inappropriately_identifying()
    }

    /// `AttestationObject::rp_id_hash`.
    pub fn rp_id_hash(&self) -> &[u8; RP_ID_HASH_LENGTH] {
        self.authenticator_data.application_parameter()
    }

    /// `AttestationObject::authenticator_data`.
    pub fn authenticator_data(&self) -> &AuthenticatorData {
        &self.authenticator_data
    }

    /// `AttestationObject::attestation_statement`.
    pub fn attestation_statement(&self) -> &dyn AttestationStatement {
        self.attestation_statement.as_ref()
    }

    /// `AttestationObject::AsCBOR`: a map with the format, the authenticator
    /// data bytes and the attestation statement.
    pub fn as_cbor(&self) -> Value {
        let mut map = MapValue::new();
        map.insert(
            Value::from(FORMAT_KEY),
            Value::from(self.attestation_statement.format_name()),
        );
        map.insert(
            Value::from(AUTH_DATA_KEY),
            Value::from(self.authenticator_data.serialize_to_byte_array()),
        );
        map.insert(
            Value::from(ATTESTATION_STATEMENT_KEY),
            as_cbor(self.attestation_statement.as_ref()),
        );
        Value::from(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erase_keeps_the_aaguid_when_asked() {
        let data = AuthenticatorData::from_flags(
            [0; RP_ID_HASH_LENGTH],
            crate::authenticator_data::FlagBits::default(),
            0,
            None,
            None,
        );
        let mut object = AttestationObject::new(
            data,
            Box::new(OpaqueAttestationStatement::new(
                "packed".to_string(),
                Value::from(MapValue::new()),
            )),
        );
        assert!(object.erase_attestation_statement(Aaguid::Include));
        assert!(!object.erase_attestation_statement(Aaguid::Include));
        assert!(object.attestation_statement().is_none_attestation());
    }
}
