// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `chromeos/components/onc/onc_parsed_certificates.h` and `.cc`.

use std::sync::Arc;

use chromeos_components_s1::onc_utils::{decode_pem, CertificateCodec};
use chromeos_components_s2::certificate_scope::CertificateScope;
use chromium_base::strings::base64_decode;
use chromium_base::value::{Dict, List, Value};
use components_viz_s1::onc_constants::certificate as onc_certificate;
use net_ssl_s1::x509_certificate::X509Certificate;

/// `net::X509Certificate::CreateFromBytes`, which is X.509 parsing and so is a
/// trait here. Returns `None` where the C++ returns null.
pub trait X509CertificateFactory {
    fn create_from_bytes(&self, der: &[u8]) -> Option<Arc<dyn X509Certificate>>;
}

enum CertificateType {
    Server,
    Authority,
    Client,
}

/// Parses the "Scope" of a policy-provided certificate.
///
/// If a Scope element is not present, returns the default scope. If a Scope
/// element is present but malformed, returns `None`.
fn parse_cert_scope(onc_certificate: &Dict) -> Option<CertificateScope> {
    let Some(scope_dict) = onc_certificate
        .get(onc_certificate::SCOPE)
        .and_then(Value::as_dict)
    else {
        return Some(CertificateScope::default_scope());
    };
    CertificateScope::parse_from_onc_value(scope_dict)
}

/// Returns true if the certificate described by `onc_certificate` requests web
/// trust.
fn has_web_trust_flag(onc_certificate: &Dict) -> bool {
    let Some(trust_list) = onc_certificate
        .get(onc_certificate::TRUST_BITS)
        .and_then(Value::as_list)
    else {
        return false;
    };
    let mut web_trust_flag = false;
    for trust_entry in trust_list {
        // A trust entry that is not a string is not "Web".
        if trust_entry.as_str() == Some(onc_certificate::WEB) {
            // "Web" implies that the certificate is to be trusted for SSL
            // identification.
            web_trust_flag = true;
        }
        // Other trust bits should only increase trust and never restrict. Thus,
        // ignoring unknown bits should be safe. The C++ logs them.
    }
    web_trust_flag
}

/// Converts the ONC string certificate type into the `CertificateType`.
/// Returns `None` if the certificate type was not understood.
fn get_cert_type_as_enum(cert_type: &str) -> Option<CertificateType> {
    if cert_type == onc_certificate::SERVER {
        return Some(CertificateType::Server);
    }
    if cert_type == onc_certificate::AUTHORITY {
        return Some(CertificateType::Authority);
    }
    if cert_type == onc_certificate::CLIENT {
        return Some(CertificateType::Client);
    }
    None
}

/// A Server or Authority certificate parsed from ONC. The payload is a
/// `net::X509Certificate`.
#[derive(Clone, Debug)]
pub struct ServerOrAuthorityCertificate {
    scope: CertificateScope,
    type_: ServerOrAuthorityType,
    guid: String,
    certificate: Arc<dyn X509Certificate>,
    web_trust_requested: bool,
}

/// `OncParsedCertificates::ServerOrAuthorityCertificate::Type`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerOrAuthorityType {
    Server,
    Authority,
}

impl ServerOrAuthorityCertificate {
    /// Makes a certificate from its parts.
    pub fn new(
        scope: CertificateScope,
        type_: ServerOrAuthorityType,
        guid: String,
        certificate: Arc<dyn X509Certificate>,
        web_trust_requested: bool,
    ) -> Self {
        ServerOrAuthorityCertificate {
            scope,
            type_,
            guid,
            certificate,
            web_trust_requested,
        }
    }

    pub fn scope(&self) -> &CertificateScope {
        &self.scope
    }

    pub fn type_(&self) -> ServerOrAuthorityType {
        self.type_
    }

    pub fn guid(&self) -> &str {
        &self.guid
    }

    pub fn certificate(&self) -> &Arc<dyn X509Certificate> {
        &self.certificate
    }

    /// Returns true if the certificate definition in ONC had the "Web"
    /// TrustBit.
    pub fn web_trust_requested(&self) -> bool {
        self.web_trust_requested
    }
}

impl PartialEq for ServerOrAuthorityCertificate {
    fn eq(&self, other: &Self) -> bool {
        if self.scope() != other.scope() {
            return false;
        }
        if self.type_() != other.type_() {
            return false;
        }
        if self.guid() != other.guid() {
            return false;
        }
        if !self
            .certificate()
            .equals_excluding_chain(other.certificate().as_ref())
        {
            return false;
        }
        self.web_trust_requested() == other.web_trust_requested()
    }
}

/// A Client certificate parsed from ONC. The payload is the PKCS12 payload,
/// base64-decoded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClientCertificate {
    guid: String,
    pkcs12_data: Vec<u8>,
}

impl ClientCertificate {
    /// Makes a certificate from its GUID and its PKCS12 payload.
    pub fn new(guid: String, pkcs12_data: Vec<u8>) -> Self {
        ClientCertificate { guid, pkcs12_data }
    }

    pub fn guid(&self) -> &str {
        &self.guid
    }

    /// The PKCS12 payload of the certificate. Contrary to the PKCS12 field in
    /// ONC, this data is not base64-encoded.
    pub fn pkcs12_data(&self) -> &[u8] {
        &self.pkcs12_data
    }
}

/// The certificates of an ONC list, parsed.
#[derive(Debug, Default)]
pub struct OncParsedCertificates {
    server_or_authority_certificates: Vec<ServerOrAuthorityCertificate>,
    client_certificates: Vec<ClientCertificate>,
    has_error: bool,
}

/// The parsing inputs that the C++ class takes from its environment.
pub struct ParseEnvironment<'a> {
    /// The PEM codec.
    pub codec: &'a dyn CertificateCodec,
    /// The X.509 factory.
    pub factory: &'a dyn X509CertificateFactory,
}

impl OncParsedCertificates {
    /// Constructs an empty `OncParsedCertificates`. It has no error, and the
    /// certificate lists are empty.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Parses `onc_certificates`.
    pub fn new(onc_certificates: &List, env: &ParseEnvironment<'_>) -> Self {
        let mut parsed = Self::empty();
        for onc_certificate in onc_certificates {
            let parsed_ok = match onc_certificate.as_dict() {
                Some(dict) => parsed.parse_certificate(dict, env),
                // The C++ dereferences the value as a dictionary, which fails
                // for any other type.
                None => false,
            };
            if !parsed_ok {
                // The C++ logs the index of the certificate that failed.
                parsed.has_error = true;
            }
        }
        parsed
    }

    /// Returns all certificates that were successfully parsed and had the type
    /// Server or Authority.
    pub fn server_or_authority_certificates(&self) -> &[ServerOrAuthorityCertificate] {
        &self.server_or_authority_certificates
    }

    /// Returns all certificates that were successfully parsed and had the type
    /// Client.
    pub fn client_certificates(&self) -> &[ClientCertificate] {
        &self.client_certificates
    }

    /// Returns true if any parsing error occurred. Certificates which had no
    /// parsing errors are still available through
    /// [`Self::server_or_authority_certificates`] and
    /// [`Self::client_certificates`].
    pub fn has_error(&self) -> bool {
        self.has_error
    }

    fn parse_certificate(&mut self, onc_certificate: &Dict, env: &ParseEnvironment<'_>) -> bool {
        // The C++ DCHECKs both keys and then dereferences them, so a
        // certificate without either one is a parse error here.
        let Some(guid) = onc_certificate
            .get(onc_certificate::GUID)
            .and_then(Value::as_str)
        else {
            return false;
        };
        let Some(type_key) = onc_certificate
            .get(onc_certificate::TYPE)
            .and_then(Value::as_str)
        else {
            return false;
        };
        let Some(type_) = get_cert_type_as_enum(type_key) else {
            return false;
        };
        match type_ {
            CertificateType::Server => self.parse_server_or_ca_certificate(
                ServerOrAuthorityType::Server,
                guid,
                onc_certificate,
                env,
            ),
            CertificateType::Authority => self.parse_server_or_ca_certificate(
                ServerOrAuthorityType::Authority,
                guid,
                onc_certificate,
                env,
            ),
            CertificateType::Client => self.parse_client_certificate(guid, onc_certificate),
        }
    }

    fn parse_server_or_ca_certificate(
        &mut self,
        type_: ServerOrAuthorityType,
        guid: &str,
        onc_certificate: &Dict,
        env: &ParseEnvironment<'_>,
    ) -> bool {
        // The C++ logs "Certificate has malformed 'Scope'".
        let Some(scope) = parse_cert_scope(onc_certificate) else {
            return false;
        };
        let web_trust_requested = has_web_trust_flag(onc_certificate);
        // A missing or empty X509 entry is an error.
        let Some(x509_data) = onc_certificate
            .get(onc_certificate::X509)
            .and_then(Value::as_str)
            .filter(|data| !data.is_empty())
        else {
            return false;
        };
        let certificate_der_data = decode_pem(env.codec, x509_data);
        if certificate_der_data.is_empty() {
            return false;
        }
        let Some(certificate) = env.factory.create_from_bytes(&certificate_der_data) else {
            return false;
        };
        self.server_or_authority_certificates
            .push(ServerOrAuthorityCertificate::new(
                scope,
                type_,
                guid.to_string(),
                certificate,
                web_trust_requested,
            ));
        true
    }

    fn parse_client_certificate(&mut self, guid: &str, onc_certificate: &Dict) -> bool {
        let Some(base64_pkcs12_data_key) = onc_certificate
            .get(onc_certificate::PKCS12)
            .and_then(Value::as_str)
            .filter(|data| !data.is_empty())
        else {
            return false;
        };
        // The line feeds are removed, as the base64 text may be wrapped.
        let base64_pkcs12_data: String = base64_pkcs12_data_key
            .chars()
            .filter(|&c| c != '\n')
            .collect();
        let Some(pkcs12_data) = base64_decode(&base64_pkcs12_data) else {
            return false;
        };
        self.client_certificates
            .push(ClientCertificate::new(guid.to_string(), pkcs12_data));
        true
    }
}

#[cfg(test)]
mod tests;
