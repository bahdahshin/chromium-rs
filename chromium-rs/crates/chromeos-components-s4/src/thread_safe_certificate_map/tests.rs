// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `thread_safe_certificate_map`. The certificates are the PEM files
//! `client_1.pem` and `client_2.pem` of `net/data/ssl/certificates`, whose text
//! is copied into the test code.

use std::cmp::Ordering;
use std::sync::Arc;

use chromium_base::strings::base64_decode;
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

const EXTENSION1: &str = "extension1";
const EXTENSION2: &str = "extension2";

/// The contents of `net/data/ssl/certificates/client_1.pem`.
const CLIENT_1_PEM: &str = "\
-----BEGIN CERTIFICATE-----\n\
MIIDEjCCAfqgAwIBAgICIAMwDQYJKoZIhvcNAQELBQAwDzENMAsGA1UEAwwEQiBD\n\
QTAeFw0yMDAxMDEwMDAwMDBaFw00MDEyMzEyMzU5NTlaMBgxFjAUBgNVBAMMDUNs\n\
aWVudCBDZXJ0IEEwggEiMA0GCSqGSIb3DQEBAQUAA4IBDwAwggEKAoIBAQDI/M+y\n\
RJ2bx0+AwobDvirkSbDsiCb0OjyFkH02aPeFfN2U1Xv8gNnSsyV8kza3RnXV2o1k\n\
ZJKQaD2Uk1VFfB7ZS5DUeFdWL57xNzsqOjLK7hYc5vna1L3gqlz1n1JBiPOXKPRz\n\
FMPPp58ddkOW0LWACV5J45MlaWulb3omyGZCAASMNu7r8+s7DLUq8frLlOLPvFux\n\
ZU6paM2waQCMymNZC2JhR0hFjNooOKj4a5vGB2OS3WpKJvMTsSY84PdD3pJmL1q0\n\
p4PUV9GOTYM3Wy8fgDi583Goh+hBQU/dsisyO8Z/G+U1fDXexffv/zz/7sEyKv7t\n\
RJHVAK8vL4sAHoUPAgMBAAGjbzBtMAwGA1UdEwEB/wQCMAAwHQYDVR0lBBYwFAYI\n\
KwYBBQUHAwEGCCsGAQUFBwMCMB0GA1UdDgQWBBSlN6MjNShXbiXZ49yT+Tz6UpSF\n\
MTAfBgNVHSMEGDAWgBQrXuLWJK3k6gzrCVd60sWPhgVVnTANBgkqhkiG9w0BAQsF\n\
AAOCAQEAan/ztJgpRULTsQWUswKvpCoNIddiKQOCQ92Tl02CftOP0cK6184URIeW\n\
Gw+eXGfiXgcp4PGHYl4hXuoyyJlyvasGi8zS/wsvHBMvr3CRZF0Q09KQ3vEuCZG5\n\
dtGGwclDBDbkzGBzEwLl1vfs5v+ew3sjsiLX32eWeupqVhZM9rf0AZZ9PPqLtEvp\n\
/goPwhAUL4s0uZucg9RgwErWgmkeVHzlrwl6lAF0514UzDyxfCdXshBbhTg2zyJS\n\
w5FBpEZbcW48GthSO/7QmMHFJBX3uox89QmJu2OLwbApWpSUfKC4eIJKZUQzS92N\n\
EXoU2plA0qMviGw29GJZd43p7pxRsw==\n\
-----END CERTIFICATE-----\n";

/// The contents of `net/data/ssl/certificates/client_2.pem`.
const CLIENT_2_PEM: &str = "\
-----BEGIN CERTIFICATE-----\n\
MIIDEjCCAfqgAwIBAgICIAQwDQYJKoZIhvcNAQELBQAwDzENMAsGA1UEAwwERSBD\n\
QTAeFw0yMDAxMDEwMDAwMDBaFw00MDEyMzEyMzU5NTlaMBgxFjAUBgNVBAMMDUNs\n\
aWVudCBDZXJ0IEQwggEiMA0GCSqGSIb3DQEBAQUAA4IBDwAwggEKAoIBAQCvmu5i\n\
0pRYLnBRW8uVVHo/WVCseGTVfGjRbb9J9fragEbm8T+SxYmcaF7pnGnQay7ty0QH\n\
RyD0vr+n08CZcBxpIkPNO+rOBI9gIaRnDBU0LkVJJY35gk+hrn+yLX7rc0VmyDhH\n\
LEVmezjH2Y/HhQ4+WcyiLbpyFfvdcxNKsYUVkk381TMVQOfjEMElae27c5hqd9SV\n\
MvF5CQ3JJWLD8QRPiBksrJO4VWXllm3DV6bhApflA8zSmJ7a3J6nXEdyRptCM76m\n\
a8fwzPHEOmF2+CJEUA+es0RXUAPqY/VaLsYXF699TxxgGrexEvR6eJJzq6ACtgSd\n\
+gCyBt/Gq2HOLbyZAgMBAAGjbzBtMAwGA1UdEwEB/wQCMAAwHQYDVR0lBBYwFAYI\n\
KwYBBQUHAwEGCCsGAQUFBwMCMB0GA1UdDgQWBBToxCeOiKgnLFJwsT7ishCNTKLC\n\
mzAfBgNVHSMEGDAWgBRN99bAo/75afYqOaLedNC3TTkDZTANBgkqhkiG9w0BAQsF\n\
AAOCAQEAm7HCH799Myo/Fizvalb9YFHaSSC2FxEVQ6rgp3gizZAlXjcFXGaXDaA0\n\
Wv3ONpkhCU9ECdTjKgo919aDDkAeWa0xYskGGc/pRtXN9qsX7RTXh/BvJVObLDrj\n\
KXMw/2t9HSDEOhGok/PnVSBnnTD3Csx+zXLOhEJ4xZrPlubl0ly+8VWoilC5p9Rz\n\
gTLkHL5dFlNFxn0Voqrlm3v7N3XgQteJ5KUJW+4BXQCEyNCTCYlDVDPBE6wRGOaq\n\
JP1/M/HTP/2V7vvMHqtKFa2oO3CTIRUaYzE7CJ9zfaBujjgF8MT0JncWqoTILmYe\n\
EqGHY1ESj/LPyX7S3J/5sdyEHACZCg==\n\
-----END CERTIFICATE-----\n";

/// Returns the DER bytes of the certificate in a PEM text with one
/// `CERTIFICATE` block, as `net::ImportCertFromFile` reads the first one.
fn der_from_pem(pem: &str) -> Vec<u8> {
    const BEGIN: &str = "-----BEGIN CERTIFICATE-----";
    const END: &str = "-----END CERTIFICATE-----";
    let start = pem.find(BEGIN).map(|i| i + BEGIN.len());
    let Some(start) = start else {
        panic!("no certificate block");
    };
    let Some(len) = pem[start..].find(END) else {
        panic!("no end of the certificate block");
    };
    let body: String = pem[start..start + len]
        .chars()
        .filter(|c| !c.is_ascii_whitespace())
        .collect();
    let Some(der) = base64_decode(&body) else {
        panic!("the certificate is not base64");
    };
    der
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
    subject: CertPrincipal,
    issuer: CertPrincipal,
}

impl TestCertificate {
    fn create(der: Vec<u8>) -> Arc<dyn X509Certificate> {
        Arc::new(TestCertificate {
            buffers: vec![Arc::new(TestBuffer { bytes: der })],
            subject: CertPrincipal::default(),
            issuer: CertPrincipal::default(),
        })
    }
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

/// Returns the certificate info of the certificate in the PEM text `pem`.
fn create_cert_info(pem: &str) -> CertificateInfo {
    CertificateInfo {
        certificate: Some(TestCertificate::create(der_from_pem(pem))),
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
            cert_info1: create_cert_info(CLIENT_1_PEM),
            cert_info2: create_cert_info(CLIENT_2_PEM),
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
        .update_certificates_for_extension(EXTENSION1, &vec![f.cert_info1.clone()]);
    f.check_look_up_certificate(&f.cert_info1, EXTENSION1);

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
    f.map.update_certificates_for_extension(EXTENSION1, &vec![]);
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
    assert_eq!(EXTENSION1.cmp(EXTENSION2), Ordering::Less);
    let f = Fixture::new();
    let info1 = vec![f.cert_info1.clone()];

    // |EXTENSION2| is the first to provide |cert_info1|.
    f.map.update_certificates_for_extension(EXTENSION2, &info1);
    // |EXTENSION1| later provides the same certificate.
    f.map.update_certificates_for_extension(EXTENSION1, &info1);
    assert_eq!(1, f.map.get_certificates().len());
    f.check_look_up_certificate(&f.cert_info1, EXTENSION2);

    // Re-registering the same certificate must keep |EXTENSION2| as the
    // preferred provider.
    f.map.update_certificates_for_extension(EXTENSION2, &info1);
    f.check_look_up_certificate(&f.cert_info1, EXTENSION2);

    // Once |EXTENSION2| stops providing the certificate, |EXTENSION1| takes
    // over.
    f.map.remove_extension(EXTENSION2);
    f.check_look_up_certificate(&f.cert_info1, EXTENSION1);

    // Now |EXTENSION1| is the first provider; re-adding |EXTENSION2| does not
    // change that.
    f.map.update_certificates_for_extension(EXTENSION2, &info1);
    f.check_look_up_certificate(&f.cert_info1, EXTENSION1);
}
