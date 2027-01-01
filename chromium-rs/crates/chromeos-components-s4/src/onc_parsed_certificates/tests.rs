// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `onc_parsed_certificates`. The test factory keeps the DER bytes and
//! reads the subject and issuer common names from them, and the test codec
//! decodes the PEM blocks itself.

use std::sync::Arc;

use chromeos_components_s1::onc_utils::CertificateCodec;
use chromeos_components_s2::certificate_scope::CertificateScope;
use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::time::Time;
use chromium_base::value::{JsonOptions, List, Value};
use net_ssl_s1::x509_certificate::{
    CertPrincipal, CryptoBuffer, SignatureAlgorithm, X509Certificate,
};

use super::{
    OncParsedCertificates, ParseEnvironment, ServerOrAuthorityType, X509CertificateFactory,
};

/// Decodes the PEM blocks of the text, as `bssl::PEMTokenizer` does for the
/// headers given. Returns `None` if there is no block, or if a block is not
/// valid base64.
struct TestPemCodec;

impl CertificateCodec for TestPemCodec {
    fn pem_tokenizer_data(&self, pem: &str, headers: &[&str]) -> Option<Vec<u8>> {
        for header in headers {
            let begin = format!("-----BEGIN {header}-----");
            let end = format!("-----END {header}-----");
            let Some(body_start) = pem.find(&begin).map(|i| i + begin.len()) else {
                continue;
            };
            let body_len = pem[body_start..].find(&end)?;
            let body: String = pem[body_start..body_start + body_len]
                .chars()
                .filter(|c| !c.is_ascii_whitespace())
                .collect();
            return base64_decode(&body);
        }
        None
    }

    fn pem_encoded_from_der(&self, der: &[u8]) -> Option<String> {
        Some(format!(
            "-----BEGIN CERTIFICATE-----\n{}\n-----END CERTIFICATE-----\n",
            base64_encode(der)
        ))
    }
}

/// A certificate that keeps its DER bytes. It has no parsed names.
#[derive(Debug)]
struct TestBuffer {
    bytes: Vec<u8>,
}

impl CryptoBuffer for TestBuffer {
    fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

#[derive(Debug)]
struct TestCertificate {
    buffers: Vec<Arc<dyn CryptoBuffer>>,
    subject: CertPrincipal,
    issuer: CertPrincipal,
}

impl X509Certificate for TestCertificate {
    fn serial_number(&self) -> &[u8] {
        &[]
    }

    fn subject(&self) -> &CertPrincipal {
        &self.subject
    }

    fn issuer(&self) -> &CertPrincipal {
        &self.issuer
    }

    fn valid_start(&self) -> Time {
        Time::default()
    }

    fn valid_expiry(&self) -> Time {
        Time::default()
    }

    fn signature_algorithm(&self) -> Option<SignatureAlgorithm> {
        None
    }

    fn set_valid_start_for_testing(&mut self, _time: Time) {}

    fn set_valid_expiry_for_testing(&mut self, _time: Time) {}

    fn cert_buffer(&self) -> &Arc<dyn CryptoBuffer> {
        &self.buffers[0]
    }

    fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
        &self.buffers
    }

    fn equals_excluding_chain(&self, other: &dyn X509Certificate) -> bool {
        self.cert_buffer().bytes() == other.cert_buffer().bytes()
    }

    fn equals_including_chain(&self, other: &dyn X509Certificate) -> bool {
        self.equals_excluding_chain(other)
            && self.cert_buffers().len() == other.cert_buffers().len()
    }

    fn has_expired(&self) -> bool {
        false
    }

    fn verify_name_match(&self, _hostname: &str) -> bool {
        false
    }
}

/// Reads one DER element with a one-byte tag. Returns the tag, the content and
/// the bytes after the element.
fn read_der_element(data: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&tag, rest) = data.split_first()?;
    let (&first_len, rest) = rest.split_first()?;
    let (len, rest) = if first_len < 0x80 {
        (usize::from(first_len), rest)
    } else {
        let count = usize::from(first_len & 0x7f);
        if count == 0 || count > 4 || rest.len() < count {
            return None;
        }
        let len = rest[..count]
            .iter()
            .fold(0usize, |acc, &b| (acc << 8) | usize::from(b));
        (len, &rest[count..])
    };
    if rest.len() < len {
        return None;
    }
    Some((tag, &rest[..len], &rest[len..]))
}

/// Returns the common name (OID 2.5.4.3) of a DER `Name`, the first one found.
fn der_common_name(name: &[u8]) -> Option<String> {
    const CN_OID: &[u8] = &[0x55, 0x04, 0x03];
    let mut rdns = name;
    while !rdns.is_empty() {
        let (tag, rdn, after) = read_der_element(rdns)?;
        if tag != 0x31 {
            return None;
        }
        rdns = after;
        let mut attributes = rdn;
        while !attributes.is_empty() {
            let (tag, attribute, after) = read_der_element(attributes)?;
            if tag != 0x30 {
                return None;
            }
            attributes = after;
            let (oid_tag, oid, value) = read_der_element(attribute)?;
            if oid_tag != 0x06 {
                return None;
            }
            if oid == CN_OID {
                let (_, text, _) = read_der_element(value)?;
                return String::from_utf8(text.to_vec()).ok();
            }
        }
    }
    None
}

/// Reads the subject and the issuer common names of a DER certificate. Returns
/// `None` if the certificate does not parse as far as its names.
fn der_certificate_names(der: &[u8]) -> Option<(CertPrincipal, CertPrincipal)> {
    let (tag, certificate, _) = read_der_element(der)?;
    if tag != 0x30 {
        return None;
    }
    let (tag, tbs, _) = read_der_element(certificate)?;
    if tag != 0x30 {
        return None;
    }
    // The version is optional and is the only element with a context tag.
    let mut rest = tbs;
    let (first_tag, _, after) = read_der_element(rest)?;
    if first_tag == 0xa0 {
        rest = after;
    }
    // serialNumber, signature, issuer, validity, subject.
    let mut elements = Vec::new();
    while !rest.is_empty() {
        let (tag, content, after) = read_der_element(rest)?;
        elements.push((tag, content));
        rest = after;
    }
    let [_serial, _signature, (issuer_tag, issuer), _validity, (subject_tag, subject), ..] =
        elements.as_slice()
    else {
        return None;
    };
    if *issuer_tag != 0x30 || *subject_tag != 0x30 {
        return None;
    }
    let issuer = CertPrincipal {
        common_name: der_common_name(issuer).unwrap_or_default(),
        ..CertPrincipal::default()
    };
    let subject = CertPrincipal {
        common_name: der_common_name(subject).unwrap_or_default(),
        ..CertPrincipal::default()
    };
    Some((subject, issuer))
}

/// Accepts every DER input that has a subject and an issuer, as
/// `net::X509Certificate::CreateFromBytes` does for certificates. The names are
/// read from the DER bytes.
struct TestFactory;

impl X509CertificateFactory for TestFactory {
    fn create_from_bytes(&self, der: &[u8]) -> Option<Arc<dyn X509Certificate>> {
        let (subject, issuer) = der_certificate_names(der)?;
        Some(Arc::new(TestCertificate {
            buffers: vec![Arc::new(TestBuffer {
                bytes: der.to_vec(),
            })],
            subject,
            issuer,
        }))
    }
}

/// Parses the ONC JSON list. Returns `None` if the JSON is not a list, as the
/// C++ fixture does.
fn read_from_json(onc_certificates_json: &str) -> Option<OncParsedCertificates> {
    let value = Value::from_json_with(onc_certificates_json, JsonOptions::CHROMIUM_EXTENSIONS)?;
    let list: &List = value.as_list()?;
    let codec = TestPemCodec;
    let factory = TestFactory;
    let env = ParseEnvironment {
        codec: &codec,
        factory: &factory,
    };
    Some(OncParsedCertificates::new(list, &env))
}

#[test]
fn client_cert() {
    let parsed = read_from_json(CLIENT_CERT);
    let Some(parsed) = parsed else {
        panic!("the list must parse");
    };
    assert!(!parsed.has_error());
    assert_eq!(0, parsed.server_or_authority_certificates().len());
    assert_eq!(1, parsed.client_certificates().len());
    let client_cert = &parsed.client_certificates()[0];
    assert_eq!("{f998f760-272b-6939-4c2beffe428697ac}", client_cert.guid());
    // YWJj base64-decoded is abc.
    assert_eq!(b"abc", client_cert.pkcs12_data());
}

#[test]
fn client_cert_with_new_lines() {
    let parsed = read_from_json(CLIENT_CERT_WITH_NEW_LINES);
    let Some(parsed) = parsed else {
        panic!("the list must parse");
    };
    assert!(!parsed.has_error());
    assert_eq!(0, parsed.server_or_authority_certificates().len());
    assert_eq!(1, parsed.client_certificates().len());
    let client_cert = &parsed.client_certificates()[0];
    assert_eq!("{f998f760-272b-6939-4c2beffe428697ac}", client_cert.guid());
    // YWJj base64-decoded is abc.
    assert_eq!(b"abc", client_cert.pkcs12_data());
}

#[test]
fn client_cert_and_error() {
    let parsed = read_from_json(CLIENT_CERT_AND_ERROR);
    let Some(parsed) = parsed else {
        panic!("the list must parse");
    };
    assert!(parsed.has_error());
    assert_eq!(0, parsed.server_or_authority_certificates().len());
    assert_eq!(1, parsed.client_certificates().len());
    let client_cert = &parsed.client_certificates()[0];
    assert_eq!("{good-client-cert}", client_cert.guid());
}

#[test]
fn authority_certs() {
    let parsed = read_from_json(AUTHORITY_CERTS);
    let Some(parsed) = parsed else {
        panic!("the list must parse");
    };
    assert!(!parsed.has_error());
    assert_eq!(2, parsed.server_or_authority_certificates().len());
    assert_eq!(0, parsed.client_certificates().len());

    let trusted_authority_cert = &parsed.server_or_authority_certificates()[0];
    assert_eq!(
        ServerOrAuthorityType::Authority,
        trusted_authority_cert.type_()
    );
    assert_eq!(
        &CertificateScope::default_scope(),
        trusted_authority_cert.scope()
    );
    assert_eq!("{trusted-cert}", trusted_authority_cert.guid());
    assert!(trusted_authority_cert.web_trust_requested());
    assert_eq!(
        "Test Root CA",
        trusted_authority_cert.certificate().subject().common_name
    );

    let untrusted_authority_cert = &parsed.server_or_authority_certificates()[1];
    assert_eq!(
        ServerOrAuthorityType::Authority,
        untrusted_authority_cert.type_()
    );
    assert_eq!(
        &CertificateScope::default_scope(),
        untrusted_authority_cert.scope()
    );
    assert_eq!("{untrusted-cert}", untrusted_authority_cert.guid());
    assert!(!untrusted_authority_cert.web_trust_requested());
    assert_eq!(
        "127.0.0.1",
        untrusted_authority_cert.certificate().subject().common_name
    );
}

#[test]
fn authority_certs_scope() {
    let parsed = read_from_json(AUTHORITY_CERTS_SCOPE);
    let Some(parsed) = parsed else {
        panic!("the list must parse");
    };
    assert!(!parsed.has_error());
    assert_eq!(1, parsed.server_or_authority_certificates().len());
    let authority_cert = &parsed.server_or_authority_certificates()[0];
    assert_eq!(ServerOrAuthorityType::Authority, authority_cert.type_());
    assert_eq!(
        &CertificateScope::for_extension("fake-extension-id"),
        authority_cert.scope()
    );
    assert_eq!("{extension-scoped-cert}", authority_cert.guid());
    assert!(authority_cert.web_trust_requested());
    assert_eq!(
        "Test Root CA",
        authority_cert.certificate().subject().common_name
    );
}

#[test]
fn unknown_trust_bits_ignored() {
    let parsed = read_from_json(UNKNOWN_TRUST_BITS_IGNORED);
    let Some(parsed) = parsed else {
        panic!("the list must parse");
    };
    assert!(!parsed.has_error());
    assert_eq!(1, parsed.server_or_authority_certificates().len());
    assert_eq!(0, parsed.client_certificates().len());
    let trusted_authority_cert = &parsed.server_or_authority_certificates()[0];
    assert_eq!(
        ServerOrAuthorityType::Authority,
        trusted_authority_cert.type_()
    );
    assert_eq!("{trusted-cert}", trusted_authority_cert.guid());
    assert!(trusted_authority_cert.web_trust_requested());
    assert_eq!(
        "Test Root CA",
        trusted_authority_cert.certificate().issuer().common_name
    );
}

#[test]
fn server_cert_and_error() {
    let parsed = read_from_json(SERVER_CERT_AND_ERROR);
    let Some(parsed) = parsed else {
        panic!("the list must parse");
    };
    assert!(parsed.has_error());
    assert_eq!(1, parsed.server_or_authority_certificates().len());
    assert_eq!(0, parsed.client_certificates().len());
    let server_cert = &parsed.server_or_authority_certificates()[0];
    assert_eq!(ServerOrAuthorityType::Server, server_cert.type_());
    assert_eq!("{good-server-cert}", server_cert.guid());
    assert!(!server_cert.web_trust_requested());
    assert_eq!("lmao", server_cert.certificate().issuer().common_name);
}

/// Changes the field `key` of the dictionary at `index` of `list`.
fn set_field(list: &mut List, index: usize, key: &str, value: Value) {
    if let Some(Value::Dict(dict)) = list.get_mut(index) {
        dict.insert(key.to_string(), value);
    }
}

#[test]
fn equality_checks() {
    let Some(onc_certificates) =
        Value::from_json_with(EQUALITY_CHECKS, JsonOptions::CHROMIUM_EXTENSIONS)
    else {
        panic!("the JSON must parse");
    };
    let Some(original) = onc_certificates.as_list() else {
        panic!("the JSON must be a list");
    };
    let codec = TestPemCodec;
    let factory = TestFactory;
    let env = ParseEnvironment {
        codec: &codec,
        factory: &factory,
    };
    let authority_and_client_certs = OncParsedCertificates::new(original, &env);
    assert_eq!(
        authority_and_client_certs.server_or_authority_certificates(),
        authority_and_client_certs.server_or_authority_certificates()
    );
    assert_eq!(
        authority_and_client_certs.client_certificates(),
        authority_and_client_certs.client_certificates()
    );

    // Mangle the TrustBits part and assume that authorities will not be equal
    // anymore.
    {
        let mut mangled = original.clone();
        let Some(Value::Dict(dict)) = mangled.get_mut(1) else {
            panic!("the authority must be a dictionary");
        };
        let Some(Value::List(trust_bits)) = dict.get_mut("TrustBits") else {
            panic!("the trust bits must be a list");
        };
        trust_bits[0] = Value::String("UnknownTrustBit".to_string());
        let parsed = OncParsedCertificates::new(&mangled, &env);
        assert!(!parsed.has_error());
        assert_ne!(
            authority_and_client_certs.server_or_authority_certificates(),
            parsed.server_or_authority_certificates()
        );
        assert_eq!(
            authority_and_client_certs.client_certificates(),
            parsed.client_certificates()
        );
    }

    // Mangle the guid part of an authority certificate.
    {
        let mut mangled = original.clone();
        set_field(
            &mut mangled,
            1,
            "GUID",
            Value::String("otherguid".to_string()),
        );
        let parsed = OncParsedCertificates::new(&mangled, &env);
        assert!(!parsed.has_error());
        assert_ne!(
            authority_and_client_certs.server_or_authority_certificates(),
            parsed.server_or_authority_certificates()
        );
        assert_eq!(
            authority_and_client_certs.client_certificates(),
            parsed.client_certificates()
        );
    }

    // Mangle the type part of an authority certificate.
    {
        let mut mangled = original.clone();
        set_field(&mut mangled, 1, "Type", Value::String("Server".to_string()));
        let parsed = OncParsedCertificates::new(&mangled, &env);
        assert!(!parsed.has_error());
        assert_ne!(
            authority_and_client_certs.server_or_authority_certificates(),
            parsed.server_or_authority_certificates()
        );
        assert_eq!(
            authority_and_client_certs.client_certificates(),
            parsed.client_certificates()
        );
    }

    // Mangle the X509 payload an authority certificate.
    {
        let mut mangled = original.clone();
        set_field(
            &mut mangled,
            1,
            "X509",
            Value::String(MANGLED_AUTHORITY_X509.to_string()),
        );
        let parsed = OncParsedCertificates::new(&mangled, &env);
        assert!(!parsed.has_error());
        assert_ne!(
            authority_and_client_certs.server_or_authority_certificates(),
            parsed.server_or_authority_certificates()
        );
        assert_eq!(
            authority_and_client_certs.client_certificates(),
            parsed.client_certificates()
        );
    }

    // Mangle the GUID of a client certificate.
    {
        let mut mangled = original.clone();
        set_field(
            &mut mangled,
            0,
            "GUID",
            Value::String("other-guid".to_string()),
        );
        let parsed = OncParsedCertificates::new(&mangled, &env);
        assert!(!parsed.has_error());
        assert_eq!(
            authority_and_client_certs.server_or_authority_certificates(),
            parsed.server_or_authority_certificates()
        );
        assert_ne!(
            authority_and_client_certs.client_certificates(),
            parsed.client_certificates()
        );
    }

    // Mangle the PKCS12 payload of a client certificate.
    {
        let mut mangled = original.clone();
        set_field(&mut mangled, 0, "PKCS12", Value::String("YQ==".to_string()));
        let parsed = OncParsedCertificates::new(&mangled, &env);
        assert!(!parsed.has_error());
        assert_eq!(
            authority_and_client_certs.server_or_authority_certificates(),
            parsed.server_or_authority_certificates()
        );
        assert_ne!(
            authority_and_client_certs.client_certificates(),
            parsed.client_certificates()
        );
    }
}

const CLIENT_CERT: &str = r##"
      [
        { "GUID": "{f998f760-272b-6939-4c2beffe428697ac}",
          "PKCS12": "YWJj",
          "Type": "Client" }
      ]"##;

const CLIENT_CERT_WITH_NEW_LINES: &str = r##"
      [
        { "GUID": "{f998f760-272b-6939-4c2beffe428697ac}",
          "PKCS12": "YW\nJ\n\n\nj",
          "Type": "Client" }
      ]"##;

const CLIENT_CERT_AND_ERROR: &str = r##"
      [
        { "GUID": "{good-client-cert}",
          "PKCS12": "YWJj",
          "Type": "Client" },
        { "GUID": "{bad-client-cert}",
          "PKCS12": "!!!",
          "Type": "Client" }
      ]"##;

const AUTHORITY_CERTS: &str = r##"
      [
        { "GUID": "{trusted-cert}",
          "TrustBits": [
             "Web"
          ],
          "Type": "Authority",
          "X509": "-----BEGIN CERTIFICATE-----\n
      MIIC8zCCAdugAwIBAgIJALF9qhLor0+aMA0GCSqGSIb3DQEBBQUAMBcxFTATBgNV\n
      BAMMDFRlc3QgUm9vdCBDQTAeFw0xNDA4MTQwMzA1MjlaFw0yNDA4MTEwMzA1Mjla\n
      MBcxFTATBgNVBAMMDFRlc3QgUm9vdCBDQTCCASIwDQYJKoZIhvcNAQEBBQADggEP\n
      ADCCAQoCggEBALZJQeNCAVGofzx6cdP7zZE1F4QajvY2x9FwHfqG8267dm/oMi43\n
      /TiSPWjkin1CMxRGG9wE9pFuVEDECgn97C1i4l7huiycwbFgTNrH+CJcgiBlQh5W\n
      d3VP65AsSupXDiKNbJWsEerM1+72cA0J3aY1YV3Jdm2w8h6/MIbYd1I2lZcO0UbF\n
      7YE9G7DyYZU8wUA4719dumGf7yucn4WJdHBj1XboNX7OAeHzERGQHA31/Y3OEGyt\n
      fFUaIW/XLfR4FeovOL2RnjwdB0b1Q8GCi68SU2UZimlpZgay2gv6KgChKhWESfEB\n
      v5swBtAVoB+dUZFH4VNf717swmF5whSfxOMCAwEAAaNCMEAwDwYDVR0TAQH/BAUw\n
      AwEB/zAdBgNVHQ4EFgQUvPcw0TzA8nn675/JbFyT84poq4MwDgYDVR0PAQH/BAQD\n
      AgEGMA0GCSqGSIb3DQEBBQUAA4IBAQBXByn7f+j/sObYWGrDkKE4HLTzaLHs6Ikj\n
      JNeo8iHDYOSkSVwAv9/HgniAKxj3rd3QYl6nsMzwqrTOcBJZZWd2BQAYmv/EKhfj\n
      8VXYvlxe68rLU4cQ1QkyNqdeQfRT2n5WYNJ+TpqlCF9ddennMMsi6e8ZSYOlI6H4\n
      YEzlNtU5eBjxXr/OqgtTgSx4qQpr2xMQIRR/G3A9iRpAigYsXVAZYvnHRYnyPWYF\n
      PX11W1UegEJyoZp8bQp09u6mIWw6mPt3gl/ya1bm3ZuOUPDGrv3qpgUHqSYGVrOy\n
      2bI3oCE+eQYfuVG+9LFJTZC1M+UOx15bQMVqBNFDepRqpE9h/ILg\n
      -----END CERTIFICATE-----" },
        { "GUID": "{untrusted-cert}",
          "Type": "Authority",
          "X509": "-----BEGIN CERTIFICATE-----\n
      MIIDvzCCAqegAwIBAgIBAzANBgkqhkiG9w0BAQsFADBjMQswCQYDVQQGEwJVUzET\n
      MBEGA1UECAwKQ2FsaWZvcm5pYTEWMBQGA1UEBwwNTW91bnRhaW4gVmlldzEQMA4G\n
      A1UECgwHVGVzdCBDQTEVMBMGA1UEAwwMVGVzdCBSb290IENBMB4XDTE3MDYwNTE3\n
      MTA0NloXDTI3MDYwMzE3MTA0NlowYDELMAkGA1UEBhMCVVMxEzARBgNVBAgMCkNh\n
      bGlmb3JuaWExFjAUBgNVBAcMDU1vdW50YWluIFZpZXcxEDAOBgNVBAoMB1Rlc3Qg\n
      Q0ExEjAQBgNVBAMMCTEyNy4wLjAuMTCCASIwDQYJKoZIhvcNAQEBBQADggEPADCC\n
      AQoCggEBALS/0pcz5RNbd2W9cxp1KJtHWea3MOhGM21YW9ofCv/k5C3yHfiJ6GQu\n
      9sPN16OO1/fN59gOEMPnVtL85ebTTuL/gk0YY4ewo97a7wo3e6y1t0PO8gc53xTp\n
      w6RBPn5oRzSbe2HEGOYTzrO0puC6A+7k6+eq9G2+l1uqBpdQAdB4uNaSsOTiuUOI\n
      ta4UZH1ScNQFHAkl1eJPyaiC20Exw75EbwvU/b/B7tlivzuPtQDI0d9dShOtceRL\n
      X9HZckyD2JNAv2zNL2YOBNa5QygkySX9WXD+PfKpCk7Cm8TenldeXRYl5ni2REkp\n
      nfa/dPuF1g3xZVjyK9aPEEnIAC2I4i0CAwEAAaOBgDB+MAwGA1UdEwEB/wQCMAAw\n
      HQYDVR0OBBYEFODc4C8HiHQ6n9Mwo3GK+dal5aZTMB8GA1UdIwQYMBaAFJsmC4qY\n
      qbsduR8c4xpAM+2OF4irMB0GA1UdJQQWMBQGCCsGAQUFBwMBBggrBgEFBQcDAjAP\n
      BgNVHREECDAGhwR/AAABMA0GCSqGSIb3DQEBCwUAA4IBAQB6FEQuUDRcC5jkX3aZ\n
      uuTeZEqMVL7JXgvgFqzXsPb8zIdmxr/tEDfwXx2qDf2Dpxts7Fq4vqUwimK4qV3K\n
      7heLnWV2+FBvV1eeSfZ7AQj+SURkdlyo42r41+t13QUf+Z0ftR9266LSWLKrukeI\n
      Mxk73hOkm/u8enhTd00dy/FN9dOFBFHseVMspWNxIkdRILgOmiyfQNRgxNYdOf0e\n
      EfELR8Hn6WjZ8wAbvO4p7RTrzu1c/RZ0M+NLkID56Brbl70GC2h5681LPwAOaZ7/\n
      mWQ5kekSyJjmLfF12b+h9RVAt5MrXZgk2vNujssgGf4nbWh4KZyQ6qrs778ZdDLm\n
      yfUn\n
      -----END CERTIFICATE-----" }
      ]"##;

const AUTHORITY_CERTS_SCOPE: &str = r##"
      [
        { "GUID": "{extension-scoped-cert}",
          "Type": "Authority",
          "TrustBits": [
             "Web"
          ],
          "Scope": {
            "Type": "Extension",
            "Id": "fake-extension-id"
          },
          "X509": "-----BEGIN CERTIFICATE-----\n
      MIIC8zCCAdugAwIBAgIJALF9qhLor0+aMA0GCSqGSIb3DQEBBQUAMBcxFTATBgNV\n
      BAMMDFRlc3QgUm9vdCBDQTAeFw0xNDA4MTQwMzA1MjlaFw0yNDA4MTEwMzA1Mjla\n
      MBcxFTATBgNVBAMMDFRlc3QgUm9vdCBDQTCCASIwDQYJKoZIhvcNAQEBBQADggEP\n
      ADCCAQoCggEBALZJQeNCAVGofzx6cdP7zZE1F4QajvY2x9FwHfqG8267dm/oMi43\n
      /TiSPWjkin1CMxRGG9wE9pFuVEDECgn97C1i4l7huiycwbFgTNrH+CJcgiBlQh5W\n
      d3VP65AsSupXDiKNbJWsEerM1+72cA0J3aY1YV3Jdm2w8h6/MIbYd1I2lZcO0UbF\n
      7YE9G7DyYZU8wUA4719dumGf7yucn4WJdHBj1XboNX7OAeHzERGQHA31/Y3OEGyt\n
      fFUaIW/XLfR4FeovOL2RnjwdB0b1Q8GCi68SU2UZimlpZgay2gv6KgChKhWESfEB\n
      v5swBtAVoB+dUZFH4VNf717swmF5whSfxOMCAwEAAaNCMEAwDwYDVR0TAQH/BAUw\n
      AwEB/zAdBgNVHQ4EFgQUvPcw0TzA8nn675/JbFyT84poq4MwDgYDVR0PAQH/BAQD\n
      AgEGMA0GCSqGSIb3DQEBBQUAA4IBAQBXByn7f+j/sObYWGrDkKE4HLTzaLHs6Ikj\n
      JNeo8iHDYOSkSVwAv9/HgniAKxj3rd3QYl6nsMzwqrTOcBJZZWd2BQAYmv/EKhfj\n
      8VXYvlxe68rLU4cQ1QkyNqdeQfRT2n5WYNJ+TpqlCF9ddennMMsi6e8ZSYOlI6H4\n
      YEzlNtU5eBjxXr/OqgtTgSx4qQpr2xMQIRR/G3A9iRpAigYsXVAZYvnHRYnyPWYF\n
      PX11W1UegEJyoZp8bQp09u6mIWw6mPt3gl/ya1bm3ZuOUPDGrv3qpgUHqSYGVrOy\n
      2bI3oCE+eQYfuVG+9LFJTZC1M+UOx15bQMVqBNFDepRqpE9h/ILg\n
      -----END CERTIFICATE-----" }
      ]"##;

const UNKNOWN_TRUST_BITS_IGNORED: &str = r##"
      [
        { "GUID": "{trusted-cert}",
          "TrustBits": [
             "Unknown1",
             "Web",
             "Unknown2"
          ],
          "Type": "Authority",
          "X509": "-----BEGIN CERTIFICATE-----\n
      MIIC8zCCAdugAwIBAgIJALF9qhLor0+aMA0GCSqGSIb3DQEBBQUAMBcxFTATBgNV\n
      BAMMDFRlc3QgUm9vdCBDQTAeFw0xNDA4MTQwMzA1MjlaFw0yNDA4MTEwMzA1Mjla\n
      MBcxFTATBgNVBAMMDFRlc3QgUm9vdCBDQTCCASIwDQYJKoZIhvcNAQEBBQADggEP\n
      ADCCAQoCggEBALZJQeNCAVGofzx6cdP7zZE1F4QajvY2x9FwHfqG8267dm/oMi43\n
      /TiSPWjkin1CMxRGG9wE9pFuVEDECgn97C1i4l7huiycwbFgTNrH+CJcgiBlQh5W\n
      d3VP65AsSupXDiKNbJWsEerM1+72cA0J3aY1YV3Jdm2w8h6/MIbYd1I2lZcO0UbF\n
      7YE9G7DyYZU8wUA4719dumGf7yucn4WJdHBj1XboNX7OAeHzERGQHA31/Y3OEGyt\n
      fFUaIW/XLfR4FeovOL2RnjwdB0b1Q8GCi68SU2UZimlpZgay2gv6KgChKhWESfEB\n
      v5swBtAVoB+dUZFH4VNf717swmF5whSfxOMCAwEAAaNCMEAwDwYDVR0TAQH/BAUw\n
      AwEB/zAdBgNVHQ4EFgQUvPcw0TzA8nn675/JbFyT84poq4MwDgYDVR0PAQH/BAQD\n
      AgEGMA0GCSqGSIb3DQEBBQUAA4IBAQBXByn7f+j/sObYWGrDkKE4HLTzaLHs6Ikj\n
      JNeo8iHDYOSkSVwAv9/HgniAKxj3rd3QYl6nsMzwqrTOcBJZZWd2BQAYmv/EKhfj\n
      8VXYvlxe68rLU4cQ1QkyNqdeQfRT2n5WYNJ+TpqlCF9ddennMMsi6e8ZSYOlI6H4\n
      YEzlNtU5eBjxXr/OqgtTgSx4qQpr2xMQIRR/G3A9iRpAigYsXVAZYvnHRYnyPWYF\n
      PX11W1UegEJyoZp8bQp09u6mIWw6mPt3gl/ya1bm3ZuOUPDGrv3qpgUHqSYGVrOy\n
      2bI3oCE+eQYfuVG+9LFJTZC1M+UOx15bQMVqBNFDepRqpE9h/ILg\n
      -----END CERTIFICATE-----" }
      ]"##;

const SERVER_CERT_AND_ERROR: &str = r##"
      [
        { "GUID": "{good-server-cert}",
          "Type": "Server",
          "X509": "leading junk \n
      -----BEGIN CERTIFICATE-----  \n
      MIICWDCCAcECAxAAATANBgkqhkiG9w0BAQQFADCBkzEVMBMGA1UEChMMR29vZ2xlLCBJbm\n
      MuMREwDwYDVQQLEwhDaHJvbWVPUzEiMCAGCSqGSIb3DQEJARYTZ3NwZW5jZXJAZ29vZ2xl\n
      LmNvbTEaMBgGA1UEBxMRTW91bnRhaW4gVmlldywgQ0ExCzAJBgNVBAgTAkNBMQswCQYDVQ\n
      QGEwJVUzENMAsGA1UEAxMEbG1hbzAeFw0xMTAzMTYyMzQ5MzhaFw0xMjAzMTUyMzQ5Mzha\n
      MFMxCzAJBgNVBAYTAlVTMQswCQYDVQQIEwJDQTEVMBMGA1UEChMMR29vZ2xlLCBJbmMuMR\n
      EwDwYDVQQLEwhDaHJvbWVPUzENMAsGA1UEAxMEbG1hbzCBnzANBgkqhkiG9w0BAQEFAAOB\n
      jQAwgYkCgYEA31WiJ9LvprrhKtDlW0RdLFAO7Qjkvs+sG6j2Vp2aBSrlhALG/0BVHUhWi4\n
      F/HHJho+ncLHAg5AGO0sdAjYUdQG6tfPqjLsIALtoKEZZdFe/JhmqOEaxWsSdu2S2RdPgC\n
      QOsP79EH58gXwu2gejCkJDmU22WL4YLuqOc17nxbDC8CAwEAATANBgkqhkiG9w0BAQQFAA\n
      OBgQCv4vMD+PMlfnftu4/6Yf/oMLE8yCOqZTQ/dWCxB9PiJnOefiBeSzSZE6Uv3G7qnblZ\n
      PVZaFeJMd+ostt0viCyPucFsFgLMyyoV1dMVPVwJT5Iq1AHehWXnTBbxUK9wioA5jOEKdr\n
      oKjuSSsg/Q8Wx6cpJmttQz5olGPgstmACRWA==\n
      -----END CERTIFICATE-----    \n
      trailing junk" },
        { "GUID": "{bad-server-cert}",
          "Type": "Server",
          "X509": "leading junk \n
      -----BEGIN CERTIFICATE-----  \n
      !!!!
      MIICWDCCAcECAxAAATANBgkqhkiG9w0BAQQFADCBkzEVMBMGA1UEChMMR29vZ2xlLCBJbm\n
      MuMREwDwYDVQQLEwhDaHJvbWVPUzEiMCAGCSqGSIb3DQEJARYTZ3NwZW5jZXJAZ29vZ2xl\n
      LmNvbTEaMBgGA1UEBxMRTW91bnRhaW4gVmlldywgQ0ExCzAJBgNVBAgTAkNBMQswCQYDVQ\n
      QGEwJVUzENMAsGA1UEAxMEbG1hbzAeFw0xMTAzMTYyMzQ5MzhaFw0xMjAzMTUyMzQ5Mzha\n
      MFMxCzAJBgNVBAYTAlVTMQswCQYDVQQIEwJDQTEVMBMGA1UEChMMR29vZ2xlLCBJbmMuMR\n
      EwDwYDVQQLEwhDaHJvbWVPUzENMAsGA1UEAxMEbG1hbzCBnzANBgkqhkiG9w0BAQEFAAOB\n
      jQAwgYkCgYEA31WiJ9LvprrhKtDlW0RdLFAO7Qjkvs+sG6j2Vp2aBSrlhALG/0BVHUhWi4\n
      F/HHJho+ncLHAg5AGO0sdAjYUdQG6tfPqjLsIALtoKEZZdFe/JhmqOEaxWsSdu2S2RdPgC\n
      QOsP79EH58gXwu2gejCkJDmU22WL4YLuqOc17nxbDC8CAwEAATANBgkqhkiG9w0BAQQFAA\n
      OBgQCv4vMD+PMlfnftu4/6Yf/oMLE8yCOqZTQ/dWCxB9PiJnOefiBeSzSZE6Uv3G7qnblZ\n
      PVZaFeJMd+ostt0viCyPucFsFgLMyyoV1dMVPVwJT5Iq1AHehWXnTBbxUK9wioA5jOEKdr\n
      oKjuSSsg/Q8Wx6cpJmttQz5olGPgstmACRWA==\n
      -----END CERTIFICATE-----    \n
      trailing junk" }
      ]"##;

const EQUALITY_CHECKS: &str = r##"
      [
        { "GUID": "{f998f760-272b-6939-4c2beffe428697ac}",
          "PKCS12": "YWJj",
          "Type": "Client" },
        { "GUID": "{authority-cert}",
          "TrustBits": [
             "Web"
          ],
          "Type": "Authority",
          "X509": "-----BEGIN CERTIFICATE-----\n
      MIIC8zCCAdugAwIBAgIJALF9qhLor0+aMA0GCSqGSIb3DQEBBQUAMBcxFTATBgNV\n
      BAMMDFRlc3QgUm9vdCBDQTAeFw0xNDA4MTQwMzA1MjlaFw0yNDA4MTEwMzA1Mjla\n
      MBcxFTATBgNVBAMMDFRlc3QgUm9vdCBDQTCCASIwDQYJKoZIhvcNAQEBBQADggEP\n
      ADCCAQoCggEBALZJQeNCAVGofzx6cdP7zZE1F4QajvY2x9FwHfqG8267dm/oMi43\n
      /TiSPWjkin1CMxRGG9wE9pFuVEDECgn97C1i4l7huiycwbFgTNrH+CJcgiBlQh5W\n
      d3VP65AsSupXDiKNbJWsEerM1+72cA0J3aY1YV3Jdm2w8h6/MIbYd1I2lZcO0UbF\n
      7YE9G7DyYZU8wUA4719dumGf7yucn4WJdHBj1XboNX7OAeHzERGQHA31/Y3OEGyt\n
      fFUaIW/XLfR4FeovOL2RnjwdB0b1Q8GCi68SU2UZimlpZgay2gv6KgChKhWESfEB\n
      v5swBtAVoB+dUZFH4VNf717swmF5whSfxOMCAwEAAaNCMEAwDwYDVR0TAQH/BAUw\n
      AwEB/zAdBgNVHQ4EFgQUvPcw0TzA8nn675/JbFyT84poq4MwDgYDVR0PAQH/BAQD\n
      AgEGMA0GCSqGSIb3DQEBBQUAA4IBAQBXByn7f+j/sObYWGrDkKE4HLTzaLHs6Ikj\n
      JNeo8iHDYOSkSVwAv9/HgniAKxj3rd3QYl6nsMzwqrTOcBJZZWd2BQAYmv/EKhfj\n
      8VXYvlxe68rLU4cQ1QkyNqdeQfRT2n5WYNJ+TpqlCF9ddennMMsi6e8ZSYOlI6H4\n
      YEzlNtU5eBjxXr/OqgtTgSx4qQpr2xMQIRR/G3A9iRpAigYsXVAZYvnHRYnyPWYF\n
      PX11W1UegEJyoZp8bQp09u6mIWw6mPt3gl/ya1bm3ZuOUPDGrv3qpgUHqSYGVrOy\n
      2bI3oCE+eQYfuVG+9LFJTZC1M+UOx15bQMVqBNFDepRqpE9h/ILg\n
      -----END CERTIFICATE-----" }
      ]"##;

const MANGLED_AUTHORITY_X509: &str = r##"
                            -----BEGIN CERTIFICATE-----
                            MIICWDCCAcECAxAAATANBgkqhkiG9w0BAQQFADCBkzEVMBMGA1
                            UEChMMR29vZ2xlLCBJbm
                            MuMREwDwYDVQQLEwhDaHJvbWVPUzEiMCAGCSqGSIb3DQEJARYT
                            Z3NwZW5jZXJAZ29vZ2xl
                            LmNvbTEaMBgGA1UEBxMRTW91bnRhaW4gVmlldywgQ0ExCzAJBg
                            NVBAgTAkNBMQswCQYDVQ
                            QGEwJVUzENMAsGA1UEAxMEbG1hbzAeFw0xMTAzMTYyMzQ5Mzha
                            Fw0xMjAzMTUyMzQ5Mzha
                            MFMxCzAJBgNVBAYTAlVTMQswCQYDVQQIEwJDQTEVMBMGA1UECh
                            MMR29vZ2xlLCBJbmMuMR
                            EwDwYDVQQLEwhDaHJvbWVPUzENMAsGA1UEAxMEbG1hbzCBnzAN
                            BgkqhkiG9w0BAQEFAAOB
                            jQAwgYkCgYEA31WiJ9LvprrhKtDlW0RdLFAO7Qjkvs+
                            sG6j2Vp2aBSrlhALG/0BVHUhWi4
                            F/HHJho+ncLHAg5AGO0sdAjYUdQG6tfPqjLsIALtoKEZZdFe/
                            JhmqOEaxWsSdu2S2RdPgC
                            QOsP79EH58gXwu2gejCkJDmU22WL4YLuqOc17nxbDC8CAwEAAT
                            ANBgkqhkiG9w0BAQQFAA
                            OBgQCv4vMD+PMlfnftu4/6Yf/oMLE8yCOqZTQ/
                            dWCxB9PiJnOefiBeSzSZE6Uv3G7qnblZ
                            PVZaFeJMd+
                            ostt0viCyPucFsFgLMyyoV1dMVPVwJT5Iq1AHehWXnTBbxUK9w
                            ioA5jOEKdr
                            oKjuSSsg/Q8Wx6cpJmttQz5olGPgstmACRWA==
                            -----END CERTIFICATE-----                    "##;
