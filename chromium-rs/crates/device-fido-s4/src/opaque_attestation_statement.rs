// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/opaque_attestation_statement.h` and `.cc`: an attestation
//! statement that is kept as the CBOR value it was parsed from.

use components_cbor_s1::values::{MapValue, Value};
use device_fido_s1::fido_constants::NONE_ATTESTATION_VALUE;

use crate::attestation_statement::AttestationStatement;

/// The attestation format of "packed" statements.
const PACKED_ATTESTATION_FORMAT: &str = "packed";

/// An attestation statement whose format is not interpreted, and which is
/// returned as the CBOR value that was parsed.
#[derive(Clone, Debug, PartialEq)]
pub struct OpaqueAttestationStatement {
    format: String,
    attestation_statement: Value,
}

impl OpaqueAttestationStatement {
    /// `OpaqueAttestationStatement::OpaqueAttestationStatement`.
    pub fn new(attestation_format: String, attestation_statement: Value) -> Self {
        Self {
            format: attestation_format,
            attestation_statement,
        }
    }

    /// The statement as a map, if it is one.
    fn map(&self) -> Option<&MapValue> {
        match &self.attestation_statement {
            Value::Map(map) => Some(map),
            _ => None,
        }
    }
}

impl AttestationStatement for OpaqueAttestationStatement {
    fn format_name(&self) -> &str {
        &self.format
    }

    fn as_cbor(&self) -> Value {
        self.attestation_statement.clone()
    }

    fn is_none_attestation(&self) -> bool {
        self.format == NONE_ATTESTATION_VALUE && self.map().is_some_and(MapValue::is_empty)
    }

    fn is_self_attestation(&self) -> bool {
        let Some(map) = self.map() else {
            return false;
        };
        self.format == PACKED_ATTESTATION_FORMAT
            && map.len() == 2
            && map.contains_key(&Value::from("alg"))
            && map.contains_key(&Value::from("sig"))
    }

    fn is_attestation_certificate_inappropriately_identifying(&self) -> bool {
        false
    }

    fn get_leaf_certificate(&self) -> Option<&[u8]> {
        let certs = self.map()?.get(&Value::from("x5c"))?;
        if !certs.is_array() {
            return None;
        }
        match certs.get_array().first()? {
            Value::ByteString(cert) => Some(cert.as_slice()),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn none_needs_the_none_format_and_an_empty_map() {
        let empty = Value::from(MapValue::new());
        let statement = OpaqueAttestationStatement::new("none".to_string(), empty.clone());
        assert!(statement.is_none_attestation());
        let other = OpaqueAttestationStatement::new("packed".to_string(), empty);
        assert!(!other.is_none_attestation());
    }

    #[test]
    fn leaf_certificate_is_the_first_x5c_entry() {
        let mut map = MapValue::new();
        map.insert(
            Value::from("x5c"),
            Value::from(vec![Value::from(vec![1u8, 2, 3])]),
        );
        let statement = OpaqueAttestationStatement::new("packed".to_string(), Value::from(map));
        assert_eq!(statement.get_leaf_certificate(), Some(&[1u8, 2, 3][..]));
        assert!(!statement.is_self_attestation());
    }
}
