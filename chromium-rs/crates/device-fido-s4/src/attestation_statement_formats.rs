// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/attestation_statement_formats.h` and `.cc`: the "fido-u2f" and
//! "packed" attestation statements.

use components_cbor_s1::values::{ArrayValue, MapValue, Value};
use device_fido_s1::fido_constants::{CoseAlgorithmIdentifier, U2F_KEY_HANDLE_LENGTH_OFFSET};

use crate::attestation_statement::AttestationStatement;
use crate::cbs::{
    Cbs, ASN1_CONSTRUCTED_CONTEXT_SPECIFIC, ASN1_IA5STRING, ASN1_INTEGER, ASN1_OBJECT,
    ASN1_PRINTABLESTRING, ASN1_SEQUENCE, ASN1_SET, ASN1_UTF8STRING,
};

/// The format name of U2F attestation statements.
const FIDO_FORMAT_NAME: &str = "fido-u2f";
/// The format name of packed attestation statements.
const PACKED_ATTESTATION_FORMAT: &str = "packed";
/// The CBOR key of the algorithm of a packed statement.
const ALGORITHM_KEY: &str = "alg";
/// The CBOR key of the signature.
const SIGNATURE_KEY: &str = "sig";
/// The CBOR key of the certificate chain.
const X509_CERT_KEY: &str = "x5c";

/// The DER encoding of the OID 2.5.4.3 (commonName), as its content bytes.
/// See "OBJECT IDENTIFIER" in <http://luca.ntop.org/Teaching/Appunti/asn1.html>.
const COMMON_NAME_OID: [u8; 3] = [40 * 2 + 5, 4, 3];

/// The common name of attestation certificates that are inappropriately
/// identifying.
const INAPPROPRIATE_COMMON_NAME: &[u8] = b"FT FIDO 0100";

/// Returns true if the certificate has the common name that is known to
/// identify the device, "FT FIDO 0100". A certificate that does not parse is
/// not identifying.
fn is_certificate_inappropriately_identifying(der_bytes: &[u8]) -> bool {
    has_inappropriate_common_name(der_bytes).unwrap_or(false)
}

/// Looks for the inappropriate common name in the subject's issuer names of a
/// certificate. `None` if the certificate does not parse.
fn has_inappropriate_common_name(der_bytes: &[u8]) -> Option<bool> {
    let mut cert = Cbs::new(der_bytes);
    let top_level = cert.get_asn1(ASN1_SEQUENCE)?;
    if !cert.is_empty() {
        return Some(false);
    }
    let mut top_level = Cbs::new(top_level);
    let mut to_be_signed_cert = Cbs::new(top_level.get_asn1(ASN1_SEQUENCE)?);
    // version, explicitly tagged with tag zero.
    if !to_be_signed_cert.get_optional_asn1(ASN1_CONSTRUCTED_CONTEXT_SPECIFIC) {
        return None;
    }
    // serialNumber.
    to_be_signed_cert.get_asn1(ASN1_INTEGER)?;
    // Signature algorithm.
    to_be_signed_cert.get_asn1(ASN1_SEQUENCE)?;
    let mut issuer = Cbs::new(to_be_signed_cert.get_asn1(ASN1_SEQUENCE)?);
    while !issuer.is_empty() {
        let mut relative_distinguished_names = Cbs::new(issuer.get_asn1(ASN1_SET)?);
        while !relative_distinguished_names.is_empty() {
            let mut relative_distinguished_name =
                Cbs::new(relative_distinguished_names.get_asn1(ASN1_SEQUENCE)?);
            let object_id = relative_distinguished_name.get_asn1(ASN1_OBJECT)?;
            if object_id != COMMON_NAME_OID {
                continue;
            }
            let (tag, value) = relative_distinguished_name.get_any_asn1()?;
            let is_string =
                tag == ASN1_IA5STRING || tag == ASN1_UTF8STRING || tag == ASN1_PRINTABLESTRING;
            if is_string && value == INAPPROPRIATE_COMMON_NAME {
                return Some(true);
            }
        }
    }
    Some(false)
}

/// A FIDO U2F attestation statement: the signature and the certificates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FidoAttestationStatement {
    signature: Vec<u8>,
    x509_certificates: Vec<Vec<u8>>,
}

impl FidoAttestationStatement {
    /// `FidoAttestationStatement::CreateFromU2fRegisterResponse`. Unpacks the
    /// attestation statement from the U2F registration response. The format of
    /// the response is in the U2F raw message formats specification.
    pub fn create_from_u2f_register_response(u2f_data: &[u8]) -> Option<Self> {
        let mut response = Cbs::new(u2f_data);
        if !response.skip(U2F_KEY_HANDLE_LENGTH_OFFSET) {
            return None;
        }
        let credential_length = response.get_u8()?;
        if !response.skip(usize::from(credential_length)) {
            return None;
        }
        let cert = response.get_asn1_element(ASN1_SEQUENCE)?;
        // The remaining bytes are the signature.
        let signature = response.remaining().to_vec();
        Some(Self::new(signature, vec![cert.to_vec()]))
    }

    /// `FidoAttestationStatement::FidoAttestationStatement`.
    pub fn new(signature: Vec<u8>, x509_certificates: Vec<Vec<u8>>) -> Self {
        Self {
            signature,
            x509_certificates,
        }
    }
}

impl AttestationStatement for FidoAttestationStatement {
    fn format_name(&self) -> &str {
        FIDO_FORMAT_NAME
    }

    fn as_cbor(&self) -> Value {
        let mut attestation_statement_map = MapValue::new();
        attestation_statement_map.insert(
            Value::from(SIGNATURE_KEY),
            Value::from(self.signature.clone()),
        );
        let certificate_array: ArrayValue = self
            .x509_certificates
            .iter()
            .map(|cert| Value::from(cert.clone()))
            .collect();
        attestation_statement_map
            .insert(Value::from(X509_CERT_KEY), Value::from(certificate_array));
        Value::from(attestation_statement_map)
    }

    fn is_none_attestation(&self) -> bool {
        false
    }

    fn is_self_attestation(&self) -> bool {
        false
    }

    fn is_attestation_certificate_inappropriately_identifying(&self) -> bool {
        self.x509_certificates
            .iter()
            .any(|der_bytes| is_certificate_inappropriately_identifying(der_bytes.as_slice()))
    }

    fn get_leaf_certificate(&self) -> Option<&[u8]> {
        self.x509_certificates.first().map(Vec::as_slice)
    }
}

/// A packed attestation statement: the algorithm, the signature and the
/// optional certificate chain.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackedAttestationStatement {
    algorithm: CoseAlgorithmIdentifier,
    signature: Vec<u8>,
    x509_certificates: Vec<Vec<u8>>,
}

impl PackedAttestationStatement {
    /// `PackedAttestationStatement::PackedAttestationStatement`.
    pub fn new(
        algorithm: CoseAlgorithmIdentifier,
        signature: Vec<u8>,
        x509_certificates: Vec<Vec<u8>>,
    ) -> Self {
        debug_assert!(!signature.is_empty());
        Self {
            algorithm,
            signature,
            x509_certificates,
        }
    }
}

impl AttestationStatement for PackedAttestationStatement {
    fn format_name(&self) -> &str {
        PACKED_ATTESTATION_FORMAT
    }

    fn as_cbor(&self) -> Value {
        let mut attestation_statement_map = MapValue::new();
        attestation_statement_map.insert(
            Value::from(ALGORITHM_KEY),
            Value::Integer(i64::from(self.algorithm as i32)),
        );
        attestation_statement_map.insert(
            Value::from(SIGNATURE_KEY),
            Value::from(self.signature.clone()),
        );
        // The certificate chain is optional.
        if !self.x509_certificates.is_empty() {
            let certificate_array: ArrayValue = self
                .x509_certificates
                .iter()
                .map(|cert| Value::from(cert.clone()))
                .collect();
            attestation_statement_map
                .insert(Value::from(X509_CERT_KEY), Value::from(certificate_array));
        }
        Value::from(attestation_statement_map)
    }

    fn is_none_attestation(&self) -> bool {
        false
    }

    fn is_self_attestation(&self) -> bool {
        self.x509_certificates.is_empty()
    }

    fn is_attestation_certificate_inappropriately_identifying(&self) -> bool {
        self.x509_certificates
            .iter()
            .any(|der_bytes| is_certificate_inappropriately_identifying(der_bytes.as_slice()))
    }

    fn get_leaf_certificate(&self) -> Option<&[u8]> {
        self.x509_certificates.first().map(Vec::as_slice)
    }
}

#[cfg(test)]
mod tests;
