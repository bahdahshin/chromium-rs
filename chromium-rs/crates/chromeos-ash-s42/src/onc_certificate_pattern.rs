// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/network/onc/onc_certificate_pattern.{h,cc}`.

use chromium_base::value::{Dict, Value};
use components_speech_s1::certificate_principal_pattern::CertificatePrincipalPattern;
use components_viz_s1::onc_constants::client_cert;
use net_ssl_s1::x509_certificate::X509Certificate;

/// `GetAsListOfStrings`: every entry of `value` must be a string. Returns
/// `None` when one is not.
fn get_as_list_of_strings(value: &[Value]) -> Option<Vec<String>> {
    let mut result = Vec::with_capacity(value.len());
    for entry in value {
        result.push(entry.as_str()?.to_owned());
    }
    Some(result)
}

/// `ash::OncCertificatePattern`: a pattern that a client certificate must match.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OncCertificatePattern {
    pem_encoded_issuer_cas: Vec<String>,
    issuer_pattern: CertificatePrincipalPattern,
    subject_pattern: CertificatePrincipalPattern,
    enrollment_uri_list: Vec<String>,
}

impl OncCertificatePattern {
    /// `OncCertificatePattern()`: a pattern with nothing set.
    pub fn new() -> Self {
        Self::default()
    }

    /// `Empty()`: true if this pattern has nothing set, so it would match all
    /// certificates. Ignores `enrollment_uri_list`.
    pub fn empty(&self) -> bool {
        self.pem_encoded_issuer_cas.is_empty()
            && self.issuer_pattern.empty()
            && self.subject_pattern.empty()
    }

    /// `Matches(certificate, pem_encoded_issuer_ca)`.
    pub fn matches(&self, certificate: &dyn X509Certificate, pem_encoded_issuer_ca: &str) -> bool {
        if !self.issuer_pattern.empty() && !self.issuer_pattern.matches(certificate.issuer()) {
            return false;
        }
        if !self.subject_pattern.empty() && !self.subject_pattern.matches(certificate.subject()) {
            return false;
        }
        if !self.pem_encoded_issuer_cas.is_empty()
            && !self
                .pem_encoded_issuer_cas
                .iter()
                .any(|ca| ca == pem_encoded_issuer_ca)
        {
            return false;
        }
        true
    }

    /// `pem_encoded_issuer_cas()`.
    pub fn pem_encoded_issuer_cas(&self) -> &[String] {
        &self.pem_encoded_issuer_cas
    }

    /// `issuer_pattern()`.
    pub fn issuer_pattern(&self) -> &CertificatePrincipalPattern {
        &self.issuer_pattern
    }

    /// `subject_pattern()`.
    pub fn subject_pattern(&self) -> &CertificatePrincipalPattern {
        &self.subject_pattern
    }

    /// `enrollment_uri_list()`.
    pub fn enrollment_uri_list(&self) -> &[String] {
        &self.enrollment_uri_list
    }

    /// `ReadFromONCDictionary`: reads a pattern from an ONC dictionary. Returns
    /// `None` when a list that is present holds an entry that is not a string.
    ///
    /// A key whose value has another type counts as absent, as `FindList` and
    /// `FindDict` return no value for it.
    pub fn read_from_onc_dictionary(dict: &Dict) -> Option<Self> {
        // All of these are optional.
        let pem_encoded_issuer_cas = match dict
            .get(client_cert::ISSUER_CAPE_MS)
            .and_then(Value::as_list)
        {
            Some(list) => get_as_list_of_strings(list)?,
            None => Vec::new(),
        };
        let enrollment_uri_list = match dict
            .get(client_cert::ENROLLMENT_URI)
            .and_then(Value::as_list)
        {
            Some(list) => get_as_list_of_strings(list)?,
            None => Vec::new(),
        };
        let issuer_pattern = CertificatePrincipalPattern::parse_from_optional_dict(
            dict.get(client_cert::ISSUER).and_then(Value::as_dict),
            client_cert::COMMON_NAME,
            client_cert::LOCALITY,
            client_cert::ORGANIZATION,
            client_cert::ORGANIZATIONAL_UNIT,
        );
        let subject_pattern = CertificatePrincipalPattern::parse_from_optional_dict(
            dict.get(client_cert::SUBJECT).and_then(Value::as_dict),
            client_cert::COMMON_NAME,
            client_cert::LOCALITY,
            client_cert::ORGANIZATION,
            client_cert::ORGANIZATIONAL_UNIT,
        );
        Some(Self {
            pem_encoded_issuer_cas,
            issuer_pattern,
            subject_pattern,
            enrollment_uri_list,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::value::JsonOptions;
    use net_ssl_s1::x509_certificate::{CertPrincipal, CryptoBuffer};
    use std::sync::Arc;

    const FAKE_PEM_ENCODED_ISSUER: &str = "PEM-ENCODED-ISSUER";

    /// The buffer of the fake certificate. The tests match on the principals only.
    #[derive(Debug)]
    struct FakeBuffer;

    impl CryptoBuffer for FakeBuffer {
        fn bytes(&self) -> &[u8] {
            &[]
        }
    }

    /// The certificate `client_1.pem` of `net/data/ssl/certificates`, as far as the
    /// tests use it: its issuer has the common name "B CA" and its subject the
    /// common name "Client Cert A". The certificate parser is not in this crate.
    #[derive(Debug)]
    struct FakeClientCert {
        issuer: CertPrincipal,
        subject: CertPrincipal,
        buffer: Arc<dyn CryptoBuffer>,
    }

    impl FakeClientCert {
        fn client_1() -> Self {
            Self {
                issuer: CertPrincipal {
                    common_name: "B CA".to_owned(),
                    ..CertPrincipal::default()
                },
                subject: CertPrincipal {
                    common_name: "Client Cert A".to_owned(),
                    ..CertPrincipal::default()
                },
                buffer: Arc::new(FakeBuffer),
            }
        }
    }

    impl X509Certificate for FakeClientCert {
        fn serial_number(&self) -> &[u8] {
            &[]
        }
        fn subject(&self) -> &CertPrincipal {
            &self.subject
        }
        fn issuer(&self) -> &CertPrincipal {
            &self.issuer
        }
        fn valid_start(&self) -> chromium_base::time::Time {
            chromium_base::time::Time::default()
        }
        fn valid_expiry(&self) -> chromium_base::time::Time {
            chromium_base::time::Time::default()
        }
        fn signature_algorithm(&self) -> Option<net_ssl_s1::x509_certificate::SignatureAlgorithm> {
            None
        }
        fn set_valid_start_for_testing(&mut self, _time: chromium_base::time::Time) {}
        fn set_valid_expiry_for_testing(&mut self, _time: chromium_base::time::Time) {}
        fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer> {
            &self.buffer
        }
        fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
            std::slice::from_ref(&self.buffer)
        }
        fn equals_excluding_chain(&self, other: &dyn X509Certificate) -> bool {
            self.buffer.bytes() == other.cert_buffer().bytes()
        }
        fn equals_including_chain(&self, other: &dyn X509Certificate) -> bool {
            self.equals_excluding_chain(other)
        }
        fn has_expired(&self) -> bool {
            false
        }
        fn verify_name_match(&self, _hostname: &str) -> bool {
            false
        }
    }

    /// `base::JSONReader::ReadAndReturnValueWithError` with `JSON_ALLOW_TRAILING_COMMAS`.
    fn parse_dict(text: &str) -> Dict {
        let options = JsonOptions {
            trailing_commas: true,
            ..JsonOptions::default()
        };
        let Some(Value::Dict(dict)) = Value::from_json_with(text, options) else {
            panic!("the test JSON must be a dictionary");
        };
        dict
    }

    #[test]
    fn empty_pattern() {
        let cert = FakeClientCert::client_1();
        let pattern = OncCertificatePattern::new();
        assert!(pattern.empty());
        assert!(pattern.matches(&cert, FAKE_PEM_ENCODED_ISSUER));
    }

    #[test]
    fn parse_pattern_from_onc() {
        let pattern_json = r#"
    {
      "Issuer": {
        "CommonName": "Issuer CN",
        "Locality": "Issuer L",
        "Organization": "Issuer O",
        "OrganizationalUnit": "Issuer OU",
      },
      "Subject": {
        "CommonName": "Subject CN",
        "Locality": "Subject L",
        "Organization": "Subject O",
        "OrganizationalUnit": "Subject OU",
      },
      "IssuerCAPEMs": [ "PEM1", "PEM2" ]
    }"#;
        let dict = parse_dict(pattern_json);
        let pattern = OncCertificatePattern::read_from_onc_dictionary(&dict);
        let Some(pattern) = pattern else {
            panic!("the pattern must parse");
        };
        assert!(!pattern.empty());
        assert_eq!(pattern.issuer_pattern().common_name(), "Issuer CN");
        assert_eq!(pattern.issuer_pattern().locality(), "Issuer L");
        assert_eq!(pattern.issuer_pattern().organization(), "Issuer O");
        assert_eq!(pattern.issuer_pattern().organization_unit(), "Issuer OU");
        assert_eq!(pattern.subject_pattern().common_name(), "Subject CN");
        assert_eq!(pattern.subject_pattern().locality(), "Subject L");
        assert_eq!(pattern.subject_pattern().organization(), "Subject O");
        assert_eq!(pattern.subject_pattern().organization_unit(), "Subject OU");
        assert_eq!(pattern.pem_encoded_issuer_cas(), ["PEM1", "PEM2"]);
    }

    #[test]
    fn pattern_matching_issuer() {
        // Only the common name is matched here. The other principal fields are
        // tested with `CertificatePrincipalPattern`.
        let pattern_json = r#"
    {
      "Issuer": {
        "CommonName": "B CA"
      }
    }"#;
        let mut dict = parse_dict(pattern_json);
        let cert = FakeClientCert::client_1();
        {
            let pattern = OncCertificatePattern::read_from_onc_dictionary(&dict);
            let Some(pattern) = pattern else {
                panic!("the pattern must parse");
            };
            assert!(!pattern.empty());
            assert!(pattern.matches(&cert, FAKE_PEM_ENCODED_ISSUER));
        }
        {
            let Some(Value::Dict(issuer)) = dict.get_mut("Issuer") else {
                panic!("Issuer must be a dictionary");
            };
            issuer.insert(
                "CommonName".to_owned(),
                Value::String("SomeOtherCA".to_owned()),
            );
            let pattern = OncCertificatePattern::read_from_onc_dictionary(&dict);
            let Some(pattern) = pattern else {
                panic!("the pattern must parse");
            };
            assert!(!pattern.matches(&cert, FAKE_PEM_ENCODED_ISSUER));
        }
    }

    #[test]
    fn pattern_matching_subject() {
        // Only the common name is matched here. The other principal fields are
        // tested with `CertificatePrincipalPattern`.
        let pattern_json = r#"
    {
      "Subject": {
        "CommonName": "Client Cert A"
      }
    }"#;
        let mut dict = parse_dict(pattern_json);
        let cert = FakeClientCert::client_1();
        {
            let pattern = OncCertificatePattern::read_from_onc_dictionary(&dict);
            let Some(pattern) = pattern else {
                panic!("the pattern must parse");
            };
            assert!(!pattern.empty());
            assert!(pattern.matches(&cert, FAKE_PEM_ENCODED_ISSUER));
        }
        {
            let Some(Value::Dict(subject)) = dict.get_mut("Subject") else {
                panic!("Subject must be a dictionary");
            };
            subject.insert("CommonName".to_owned(), Value::String("B CA".to_owned()));
            let pattern = OncCertificatePattern::read_from_onc_dictionary(&dict);
            let Some(pattern) = pattern else {
                panic!("the pattern must parse");
            };
            assert!(!pattern.matches(&cert, FAKE_PEM_ENCODED_ISSUER));
        }
    }

    #[test]
    fn pattern_matching_issuer_ca_pem() {
        let dict = parse_dict(r#"{ "IssuerCAPEMs": ["PEM-ENCODED-ISSUER"] }"#);
        let cert = FakeClientCert::client_1();
        let pattern = OncCertificatePattern::read_from_onc_dictionary(&dict);
        let Some(pattern) = pattern else {
            panic!("the pattern must parse");
        };
        assert!(!pattern.empty());
        assert!(pattern.matches(&cert, FAKE_PEM_ENCODED_ISSUER));
        assert!(!pattern.matches(&cert, "OtherIssuer"));
    }

    #[test]
    fn list_with_a_non_string_entry_is_rejected() {
        let dict = parse_dict(r#"{ "IssuerCAPEMs": ["PEM1", 2] }"#);
        assert!(OncCertificatePattern::read_from_onc_dictionary(&dict).is_none());
    }
}
