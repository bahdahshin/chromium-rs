// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `thread_safe_certificate_map`. The certificates are built from DER
//! bytes in the test code, since the test PEM files are not in the source tree.

use std::cmp::Ordering;
use std::sync::Arc;

use chromium_base::time::Time;
use crypto_s1::reference::ReferencePrimitives;
use net_cert_s2::asn1_util::extract_spki_from_der_cert;
use net_ssl_s1::x509_certificate::{
    CertPrincipal, CryptoBuffer, SignatureAlgorithm, X509Certificate,
};

use super::ThreadSafeCertificateMap;
use crate::certificate_info::CertificateInfo;

/// `SSL_SIGN_RSA_PKCS1_SHA256` of BoringSSL.
const SSL_SIGN_RSA_PKCS1_SHA256: u16 = 0x0401;

const KEXTENSION1: &str = "extension1";
const KEXTENSION2: &str = "extension2";

/// Returns the DER encoding of a TLV with `tag` and `content`.
fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let len = content.len();
    if len < 0x80 {
        out.push(len as u8);
    } else {
        let bytes = len.to_be_bytes();
        let first = bytes
            .iter()
            .position(|&b| b != 0)
            .unwrap_or(bytes.len() - 1);
        out.push(0x80 | (bytes.len() - first) as u8);
        out.extend_from_slice(&bytes[first..]);
    }
    out.extend_from_slice(content);
    out
}

/// Builds a minimal DER certificate with serial number `serial` and an RSA
/// public key whose bits are `key_byte`. Only the fields that the parser
/// walks are meaningful.
fn make_der_cert(serial: u8, key_byte: u8) -> Vec<u8> {
    const SHA256_WITH_RSA: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x0b];
    const RSA_ENCRYPTION: &[u8] = &[0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x01, 0x01];
    let sig_alg = tlv(0x30, &[tlv(0x06, SHA256_WITH_RSA), tlv(0x05, &[])].concat());
    let version = tlv(0xa0, &tlv(0x02, &[2]));
    let serial = tlv(0x02, &[serial]);
    let issuer = tlv(0x30, &[]);
    let validity = tlv(
        0x30,
        &[tlv(0x17, b"240101000000Z"), tlv(0x17, b"340101000000Z")].concat(),
    );
    let subject = tlv(0x30, &[]);
    let spki_alg = tlv(0x30, &[tlv(0x06, RSA_ENCRYPTION), tlv(0x05, &[])].concat());
    let key_bits = tlv(0x03, &[0x00, key_byte, key_byte, key_byte, key_byte]);
    let spki = tlv(0x30, &[spki_alg, key_bits].concat());
    let tbs = tlv(
        0x30,
        &[
            version,
            serial,
            sig_alg.clone(),
            issuer,
            validity,
            subject,
            spki,
        ]
        .concat(),
    );
    let signature = tlv(0x03, &[0x00, 0x01, 0x02]);
    tlv(0x30, &[tbs, sig_alg, signature].concat())
}

#[derive(Debug)]
struct TestBuffer {
    bytes: Vec<u8>,
}

impl CryptoBuffer for TestBuffer {
    fn bytes(&self) -> &[u8] {
        &self.bytes
    }
}

/// A certificate that holds its DER bytes and nothing else.
#[derive(Debug)]
struct TestCertificate {
    buffers: Vec<Arc<dyn CryptoBuffer>>,
    serial: Vec<u8>,
    subject: CertPrincipal,
    issuer: CertPrincipal,
}

impl TestCertificate {
    fn create(der: Vec<u8>) -> Arc<dyn X509Certificate> {
        Arc::new(TestCertificate {
            buffers: vec![Arc::new(TestBuffer { bytes: der })],
            serial: Vec::new(),
            subject: CertPrincipal::default(),
            issuer: CertPrincipal::default(),
        })
    }
}

impl X509Certificate for TestCertificate {
    fn serial_number(&self) -> &[u8] {
        &self.serial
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

/// Returns the certificate info of the test certificate with `serial`.
fn create_cert_info(serial: u8) -> CertificateInfo {
    let der = make_der_cert(serial, serial);
    CertificateInfo {
        certificate: Some(TestCertificate::create(der)),
        supported_algorithms: vec![SSL_SIGN_RSA_PKCS1_SHA256],
    }
}

fn get_spki(certificate: &dyn X509Certificate) -> Vec<u8> {
    let spki = extract_spki_from_der_cert(certificate.cert_buffer().bytes());
    assert!(spki.is_some());
    spki.unwrap_or_default().to_vec()
}

struct Fixture {
    map: ThreadSafeCertificateMap,
    cert_info1: CertificateInfo,
    cert_info2: CertificateInfo,
}

impl Fixture {
    fn new() -> Self {
        Fixture {
            map: ThreadSafeCertificateMap::new(Box::new(ReferencePrimitives)),
            cert_info1: create_cert_info(1),
            cert_info2: create_cert_info(2),
        }
    }

    fn check_look_up_certificate(&self, cert_info: &CertificateInfo, expected_extension_id: &str) {
        let certificate = cert_info.certificate.as_deref();
        let Some(certificate) = certificate else {
            panic!("the test certificate is missing");
        };
        let mut is_currently_provided = false;
        let mut info = CertificateInfo::default();
        let mut extension_id = String::new();
        assert!(self.map.look_up_certificate(
            certificate,
            &mut is_currently_provided,
            &mut info,
            &mut extension_id,
        ));
        assert!(is_currently_provided);
        assert_eq!(expected_extension_id, extension_id);

        is_currently_provided = false;
        extension_id.clear();
        assert!(self.map.look_up_certificate_by_spki(
            &get_spki(certificate),
            &mut is_currently_provided,
            &mut info,
            &mut extension_id,
        ));
        assert!(is_currently_provided);
        assert_eq!(expected_extension_id, extension_id);
    }
}

#[test]
fn look_up_certificate() {
    let f = Fixture::new();
    f.map
        .update_certificates_for_extension(KEXTENSION1, &vec![f.cert_info1.clone()]);
    f.check_look_up_certificate(&f.cert_info1, KEXTENSION1);

    let mut is_currently_provided = true;
    let mut info = CertificateInfo::default();
    let mut extension_id = String::new();
    let cert2 = f.cert_info2.certificate.clone();
    let Some(cert2) = cert2 else {
        panic!("the test certificate is missing");
    };
    assert!(!f.map.look_up_certificate(
        cert2.as_ref(),
        &mut is_currently_provided,
        &mut info,
        &mut extension_id,
    ));
    assert!(!is_currently_provided);

    // Removing the certificate retains the fingerprint as known but not
    // currently provided.
    f.map
        .update_certificates_for_extension(KEXTENSION1, &vec![]);
    is_currently_provided = true;
    let cert1 = f.cert_info1.certificate.clone();
    let Some(cert1) = cert1 else {
        panic!("the test certificate is missing");
    };
    assert!(!f.map.look_up_certificate(
        cert1.as_ref(),
        &mut is_currently_provided,
        &mut info,
        &mut extension_id,
    ));
}

/// If two extensions provide the same certificate, the extension that started
/// providing it first must be preferred regardless of how the extension ids
/// compare.
#[test]
fn look_up_prefers_first_provider_on_collision() {
    assert_eq!(KEXTENSION1.cmp(KEXTENSION2), Ordering::Less);
    let f = Fixture::new();
    let info1 = vec![f.cert_info1.clone()];

    // |KEXTENSION2| is the first to provide |cert_info1|.
    f.map.update_certificates_for_extension(KEXTENSION2, &info1);
    // |KEXTENSION1| later provides the same certificate.
    f.map.update_certificates_for_extension(KEXTENSION1, &info1);
    assert_eq!(1, f.map.get_certificates().len());
    f.check_look_up_certificate(&f.cert_info1, KEXTENSION2);

    // Re-registering the same certificate must keep |KEXTENSION2| as the
    // preferred provider.
    f.map.update_certificates_for_extension(KEXTENSION2, &info1);
    f.check_look_up_certificate(&f.cert_info1, KEXTENSION2);

    // Once |KEXTENSION2| stops providing the certificate, |KEXTENSION1| takes
    // over.
    f.map.remove_extension(KEXTENSION2);
    f.check_look_up_certificate(&f.cert_info1, KEXTENSION1);

    // Now |KEXTENSION1| is the first provider; re-adding |KEXTENSION2| does not
    // change that.
    f.map.update_certificates_for_extension(KEXTENSION2, &info1);
    f.check_look_up_certificate(&f.cert_info1, KEXTENSION1);
}
