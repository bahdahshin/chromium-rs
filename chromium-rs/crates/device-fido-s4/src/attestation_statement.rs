// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/attestation_statement.h` and `.cc`: the attestation statement
//! interface, and the "none" attestation.

use components_cbor_s1::values::Value;
use device_fido_s1::fido_constants::NONE_ATTESTATION_VALUE;

/// A signed data object containing statements about a credential itself and
/// the authenticator that created it.
///
/// Each attestation statement format is defined by the following attributes:
/// the attestation statement format identifier, the set of attestation types
/// supported by the format, and the syntax of an attestation statement produced
/// in this format.
/// <https://www.w3.org/TR/2017/WD-webauthn-20170505/#cred-attestation>.
pub trait AttestationStatement {
    /// The attestation statement format identifier, `format_name()` in C++.
    fn format_name(&self) -> &str;

    /// The CBOR map data to be added to the attestation object. It is not a
    /// CBOR-encoded byte array, but the map that is nested within another CBOR
    /// object and encoded then.
    /// <https://www.w3.org/TR/2017/WD-webauthn-20170505/#defined-attestation-formats>
    fn as_cbor(&self) -> Value;

    /// Returns true if the attestation is a "none" attestation.
    fn is_none_attestation(&self) -> bool;

    /// Returns true if the attestation is a "self" attestation, i.e. is just the
    /// private key signing itself to show that it is fresh.
    fn is_self_attestation(&self) -> bool;

    /// Returns true if the attestation is known to be inappropriately
    /// identifying. Some tokens return unique attestation certificates even
    /// when the bit to request that is not set. (Normal attestation
    /// certificates are not intended to be trackable.)
    fn is_attestation_certificate_inappropriately_identifying(&self) -> bool;

    /// Returns the DER bytes of the leaf X.509 certificate, if any.
    fn get_leaf_certificate(&self) -> Option<&[u8]>;
}

/// `AsCBOR(const AttestationStatement&)`.
pub fn as_cbor(statement: &dyn AttestationStatement) -> Value {
    statement.as_cbor()
}

/// `NoneAttestationStatement` represents a "none" attestation, which is used
/// when attestation information will not be returned.
/// <https://w3c.github.io/webauthn/#none-attestation>
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoneAttestationStatement;

impl NoneAttestationStatement {
    /// `NoneAttestationStatement::NoneAttestationStatement`.
    pub fn new() -> Self {
        Self
    }
}

impl AttestationStatement for NoneAttestationStatement {
    fn format_name(&self) -> &str {
        NONE_ATTESTATION_VALUE
    }

    fn as_cbor(&self) -> Value {
        Value::from(components_cbor_s1::values::MapValue::new())
    }

    fn is_none_attestation(&self) -> bool {
        true
    }

    fn is_self_attestation(&self) -> bool {
        false
    }

    fn is_attestation_certificate_inappropriately_identifying(&self) -> bool {
        false
    }

    fn get_leaf_certificate(&self) -> Option<&[u8]> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn none_attestation_statement() {
        let statement = NoneAttestationStatement::new();
        assert_eq!(statement.format_name(), "none");
        assert!(statement.is_none_attestation());
        assert!(!statement.is_self_attestation());
        assert!(!statement.is_attestation_certificate_inappropriately_identifying());
        assert_eq!(statement.get_leaf_certificate(), None);
        assert_eq!(
            as_cbor(&statement),
            Value::from(components_cbor_s1::values::MapValue::new())
        );
    }
}
