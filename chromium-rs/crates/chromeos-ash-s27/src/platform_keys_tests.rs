// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `platform_keys`. The C++ file has no unit test, so the expected
//! values are read from the C++ source. The certificates are real DER
//! structures, so the SPKI is found by the ASN.1 parser of `net`. The keys and
//! the X.509 parser are a fake that accepts exactly the bytes it is given.

use std::sync::{mpsc, Arc};
use std::time::Duration;

use chromeos_ash_s19::keystore_types::KeystoreError;
use chromeos_ash_s21::keystore_service_util::{
    KeystoreDict, KeystoreDictValue, WEB_CRYPTO_ECDSA, WEB_CRYPTO_NAMED_CURVE_P256,
    WEB_CRYPTO_RSASSA_PKCS1V15,
};
use chromium_base::task::TaskQueue;
use chromium_base::time::Time;
use crypto_s1::evp::KeyCodec;
use net_ssl_s1::x509_certificate::{
    CertPrincipal, CertificateList, CryptoBuffer, PublicKeyType, SignatureAlgorithm,
    UnsafeCreateOptions, X509Certificate,
};

use crate::platform_keys::{
    build_web_crypto_algorithm_dictionary, build_web_crypto_ecdsa_algorithm_dictionary,
    build_web_crypto_rsa_algorithm_dictionary, check_key_type_and_algorithm,
    get_key_type_for_algorithm, get_public_key, get_public_key_and_algorithm,
    get_public_key_by_spki, get_subject_public_key_info, intersect_certificates,
    keystore_error_to_string, status_from_keystore_error, status_to_keystore_error,
    status_to_string, CertificateBackend, ClientCertificateRequest, GetPublicKeyAndAlgorithmOutput,
    KeyKind, PublicKeyBackend, PublicKeyInfo, Status,
};

/// A DER TLV with a short-form length. The fixtures are all shorter than 128
/// bytes.
fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    assert!(content.len() < 128);
    let mut out = vec![tag, content.len() as u8];
    out.extend_from_slice(content);
    out
}

const TAG_SEQUENCE: u8 = 0x30;
const TAG_INTEGER: u8 = 0x02;
const TAG_BIT_STRING: u8 = 0x03;

/// A certificate with the fields that the parser walks, and the SPKI TLV given.
fn der_cert(spki: &[u8]) -> Vec<u8> {
    let empty = tlv(TAG_SEQUENCE, &[]);
    let tbs_content = [
        tlv(TAG_INTEGER, &[1]),
        empty.clone(), // signature algorithm
        empty.clone(), // issuer
        empty.clone(), // validity
        empty.clone(), // subject
        spki.to_vec(),
    ]
    .concat();
    let certificate = [
        tlv(TAG_SEQUENCE, &tbs_content),
        empty,
        tlv(TAG_BIT_STRING, &[0]),
    ]
    .concat();
    tlv(TAG_SEQUENCE, &certificate)
}

fn spki_rsa() -> Vec<u8> {
    tlv(TAG_SEQUENCE, b"rsa-65537-2048")
}
fn spki_rsa_exponent_3() -> Vec<u8> {
    tlv(TAG_SEQUENCE, b"rsa-3-1024")
}
fn spki_ec_p256() -> Vec<u8> {
    tlv(TAG_SEQUENCE, b"ec-p256")
}
fn spki_ec_p384() -> Vec<u8> {
    tlv(TAG_SEQUENCE, b"ec-p384")
}
fn spki_other() -> Vec<u8> {
    tlv(TAG_SEQUENCE, b"other-key")
}

#[derive(Debug)]
struct FakeBuffer(Vec<u8>);

impl CryptoBuffer for FakeBuffer {
    fn bytes(&self) -> &[u8] {
        &self.0
    }
}

/// A certificate that holds its DER bytes. The names are empty.
#[derive(Debug)]
struct FakeCert {
    buffer: Arc<dyn CryptoBuffer>,
    buffers: Vec<Arc<dyn CryptoBuffer>>,
    subject: CertPrincipal,
}

impl FakeCert {
    fn new(der: Vec<u8>) -> Self {
        let buffer: Arc<dyn CryptoBuffer> = Arc::new(FakeBuffer(der));
        Self {
            buffers: vec![Arc::clone(&buffer)],
            buffer,
            subject: CertPrincipal::default(),
        }
    }
}

impl X509Certificate for FakeCert {
    fn serial_number(&self) -> &[u8] {
        &[1]
    }
    fn subject(&self) -> &CertPrincipal {
        &self.subject
    }
    fn issuer(&self) -> &CertPrincipal {
        &self.subject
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
        &self.buffer
    }
    fn cert_buffers(&self) -> &[Arc<dyn CryptoBuffer>] {
        &self.buffers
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

/// A key that the fake parser gives for one SPKI.
#[derive(Clone, Debug)]
struct FakeKey {
    kind: KeyKind,
    exponent: u64,
    p256: bool,
    bits: i32,
}

/// The fake BoringSSL and X.509 parser. It knows exactly the SPKIs and the
/// certificates that the fixtures list.
#[derive(Default)]
struct FakeBackend {
    /// SPKI bytes and the key they parse to.
    keys: Vec<(Vec<u8>, FakeKey)>,
    /// Certificate DER bytes, with the size and type of their key.
    certs: Vec<(Vec<u8>, usize, PublicKeyType)>,
}

impl KeyCodec for FakeBackend {
    type Key = FakeKey;

    fn parse_public_key(&self, input: &mut &[u8]) -> Option<FakeKey> {
        let data: &[u8] = input;
        for (spki, key) in &self.keys {
            if let Some(rest) = data.strip_prefix(spki.as_slice()) {
                *input = rest;
                return Some(key.clone());
            }
        }
        None
    }

    fn parse_private_key(&self, _input: &mut &[u8]) -> Option<FakeKey> {
        None
    }

    fn marshal_public_key(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }

    fn marshal_private_key(&self, _key: &FakeKey) -> Option<Vec<u8>> {
        None
    }
}

impl PublicKeyBackend for FakeBackend {
    fn key_kind(&self, key: &FakeKey) -> KeyKind {
        key.kind
    }

    fn rsa_public_exponent(&self, key: &FakeKey) -> Option<u64> {
        (key.kind == KeyKind::Rsa).then_some(key.exponent)
    }

    fn ec_curve_is_p256(&self, key: &FakeKey) -> Option<bool> {
        (key.kind == KeyKind::Ec).then_some(key.p256)
    }

    fn key_bits(&self, key: &FakeKey) -> i32 {
        key.bits
    }
}

impl CertificateBackend for FakeBackend {
    fn create_from_bytes_unsafe(
        &self,
        der: &[u8],
        options: UnsafeCreateOptions,
    ) -> Option<Arc<dyn X509Certificate>> {
        // The client certificates are parsed with PrintableStrings as UTF-8.
        if !options.printable_string_is_utf8 {
            return None;
        }
        self.certs
            .iter()
            .any(|(known, _, _)| known.as_slice() == der)
            .then(|| Arc::new(FakeCert::new(der.to_vec())) as Arc<dyn X509Certificate>)
    }

    fn get_public_key_info(&self, cert_buffer: &dyn CryptoBuffer) -> (usize, PublicKeyType) {
        self.certs
            .iter()
            .find(|(known, _, _)| known.as_slice() == cert_buffer.bytes())
            .map_or((0, PublicKeyType::Unknown), |(_, bits, key_type)| {
                (*bits, *key_type)
            })
    }
}

fn fake_key(kind: KeyKind, exponent: u64, p256: bool, bits: i32) -> FakeKey {
    FakeKey {
        kind,
        exponent,
        p256,
        bits,
    }
}

/// The fake with every fixture key and certificate.
fn backend() -> FakeBackend {
    FakeBackend {
        keys: vec![
            (spki_rsa(), fake_key(KeyKind::Rsa, 65537, false, 2048)),
            (
                spki_rsa_exponent_3(),
                fake_key(KeyKind::Rsa, 3, false, 1024),
            ),
            (spki_ec_p256(), fake_key(KeyKind::Ec, 0, true, 256)),
            (spki_ec_p384(), fake_key(KeyKind::Ec, 0, false, 384)),
            (spki_other(), fake_key(KeyKind::Other, 0, false, 1024)),
        ],
        certs: vec![
            (der_cert(&spki_rsa()), 2048, PublicKeyType::Rsa),
            (der_cert(&spki_rsa_exponent_3()), 1024, PublicKeyType::Rsa),
            (der_cert(&spki_ec_p256()), 256, PublicKeyType::Ecdsa),
            (der_cert(&spki_ec_p384()), 384, PublicKeyType::Ecdsa),
            // The certificate says RSA, but the key is of another type.
            (der_cert(&spki_other()), 1024, PublicKeyType::Rsa),
        ],
    }
}

/// The DER of a certificate with an RSA key of 2048 bits and exponent 65537.
fn rsa_cert_der() -> Vec<u8> {
    der_cert(&spki_rsa())
}

fn ec_p256_cert_der() -> Vec<u8> {
    der_cert(&spki_ec_p256())
}

fn all_statuses_but_success() -> Vec<Status> {
    vec![
        Status::ErrorAlgorithmNotSupported,
        Status::ErrorAlgorithmNotPermittedByCertificate,
        Status::ErrorCertificateNotFound,
        Status::ErrorCertificateInvalid,
        Status::ErrorInputTooLong,
        Status::ErrorGrantKeyPermissionForExtension,
        Status::ErrorInternal,
        Status::ErrorKeyAttributeRetrievalFailed,
        Status::ErrorKeyAttributeSettingFailed,
        Status::ErrorKeyNotAllowedForOperation,
        Status::ErrorKeyNotFound,
        Status::ErrorShutDown,
        Status::NetErrorAddUserCertFailed,
        Status::NetErrorCertificateDateInvalid,
        Status::NetErrorCertificateInvalid,
    ]
}

#[test]
fn defaults_match_the_cpp_constructors() {
    assert_eq!(Status::default(), Status::Success);

    let output = GetPublicKeyAndAlgorithmOutput::default();
    assert_eq!(output.status, Status::Success);
    assert!(output.public_key.is_empty());
    assert!(output.algorithm.is_empty());

    // `key_type = kPublicKeyTypeUnknown` and `key_size_bits = 0`.
    let info = PublicKeyInfo::default();
    assert!(info.public_key_spki_der.is_empty());
    assert_eq!(info.key_type, PublicKeyType::Unknown);
    assert_eq!(info.key_size_bits, 0);

    let request = ClientCertificateRequest::default();
    assert!(request.certificate_key_types.is_empty());
    assert!(request.certificate_authorities.is_empty());
}

#[test]
fn status_to_string_has_the_cpp_texts() {
    assert_eq!(
        status_to_string(Status::Success),
        "The operation was successfully executed."
    );
    assert_eq!(
        status_to_string(Status::ErrorGrantKeyPermissionForExtension),
        "Tried to grant permission for a key although prohibited (either key is a \
         corporate key or this account is managed)."
    );
    assert_eq!(
        status_to_string(Status::ErrorShutDown),
        "Delegate shut down."
    );
    assert_eq!(
        status_to_string(Status::NetErrorCertificateInvalid),
        "net::ERR_CERT_INVALID"
    );
    assert_eq!(
        status_to_string(Status::NetErrorCertificateDateInvalid),
        "net::ERR_CERT_DATE_INVALID"
    );
    assert_eq!(
        status_to_string(Status::NetErrorAddUserCertFailed),
        "net::ERR_ADD_USER_CERT_FAILED"
    );
}

#[test]
fn status_to_keystore_error_maps_every_status() {
    let expected = [
        KeystoreError::AlgorithmNotSupported,
        KeystoreError::AlgorithmNotPermittedByCertificate,
        KeystoreError::CertificateNotFound,
        KeystoreError::CertificateInvalid,
        KeystoreError::InputTooLong,
        KeystoreError::GrantKeyPermissionForExtension,
        KeystoreError::Internal,
        KeystoreError::KeyAttributeRetrievalFailed,
        KeystoreError::KeyAttributeSettingFailed,
        KeystoreError::KeyNotAllowedForOperation,
        KeystoreError::KeyNotFound,
        KeystoreError::ShutDown,
        KeystoreError::NetAddUserCertFailed,
        KeystoreError::NetCertificateDateInvalid,
        KeystoreError::NetCertificateInvalid,
    ];
    for (status, error) in all_statuses_but_success().into_iter().zip(expected) {
        assert_eq!(status_to_keystore_error(status), error, "{status:?}");
    }
}

#[test]
fn status_round_trips_through_keystore_error() {
    for status in all_statuses_but_success() {
        let error = status_to_keystore_error(status);
        assert_eq!(status_from_keystore_error(error), status, "{status:?}");
    }
}

#[test]
#[should_panic]
fn status_from_keystore_error_panics_for_a_keystore_only_error() {
    let _ = status_from_keystore_error(KeystoreError::Unknown);
}

#[test]
#[should_panic]
fn status_from_keystore_error_panics_for_an_unsupported_key_tag() {
    let _ = status_from_keystore_error(KeystoreError::UnsupportedKeyTag);
}

#[test]
fn keystore_error_to_string_has_the_cpp_texts() {
    assert_eq!(
        keystore_error_to_string(KeystoreError::Unknown),
        "Unknown keystore error."
    );
    assert_eq!(
        keystore_error_to_string(KeystoreError::UnsupportedAlgorithmType),
        "Algorithm type is not supported."
    );
    assert_eq!(
        keystore_error_to_string(KeystoreError::MojoUnavailable),
        "The OS is too old."
    );
    assert_eq!(
        keystore_error_to_string(KeystoreError::UnsupportedKeyType),
        "Key type is not supported."
    );
    // The platform keys errors use the texts of their status.
    assert_eq!(
        keystore_error_to_string(KeystoreError::CertificateInvalid),
        "Certificate is not a valid X.509 certificate."
    );
    assert_eq!(
        keystore_error_to_string(KeystoreError::NetCertificateInvalid),
        "net::ERR_CERT_INVALID"
    );
}

#[test]
fn get_subject_public_key_info_returns_the_spki() {
    let cert = FakeCert::new(rsa_cert_der());
    assert_eq!(get_subject_public_key_info(&cert), spki_rsa());

    // A certificate that does not parse has no SPKI.
    let garbage = FakeCert::new(b"not a certificate".to_vec());
    assert!(get_subject_public_key_info(&garbage).is_empty());
}

#[test]
fn get_key_type_for_algorithm_supports_two_combinations() {
    assert_eq!(
        get_key_type_for_algorithm(WEB_CRYPTO_RSASSA_PKCS1V15),
        PublicKeyType::Rsa
    );
    assert_eq!(
        get_key_type_for_algorithm(WEB_CRYPTO_ECDSA),
        PublicKeyType::Ecdsa
    );
    assert_eq!(
        get_key_type_for_algorithm("RSA-OAEP"),
        PublicKeyType::Unknown
    );
    assert_eq!(get_key_type_for_algorithm(""), PublicKeyType::Unknown);
}

#[test]
fn check_key_type_and_algorithm_gives_the_reason() {
    let cases = [
        (
            PublicKeyType::Rsa,
            WEB_CRYPTO_RSASSA_PKCS1V15,
            Status::Success,
        ),
        (PublicKeyType::Ecdsa, WEB_CRYPTO_ECDSA, Status::Success),
        (
            PublicKeyType::Rsa,
            WEB_CRYPTO_ECDSA,
            Status::ErrorAlgorithmNotPermittedByCertificate,
        ),
        (
            PublicKeyType::Ecdsa,
            WEB_CRYPTO_RSASSA_PKCS1V15,
            Status::ErrorAlgorithmNotPermittedByCertificate,
        ),
        (
            PublicKeyType::Unknown,
            WEB_CRYPTO_RSASSA_PKCS1V15,
            Status::ErrorAlgorithmNotSupported,
        ),
        (
            PublicKeyType::Rsa,
            "RSA-OAEP",
            Status::ErrorAlgorithmNotSupported,
        ),
        (
            PublicKeyType::Rsa,
            "AES-CBC",
            Status::ErrorAlgorithmNotSupported,
        ),
    ];
    for (key_type, algorithm, expected) in cases {
        assert_eq!(
            check_key_type_and_algorithm(key_type, algorithm),
            expected,
            "{key_type:?} with {algorithm}"
        );
    }
}

#[test]
fn build_web_crypto_algorithm_dictionary_for_rsa() {
    let key_info = PublicKeyInfo {
        public_key_spki_der: spki_rsa(),
        key_type: PublicKeyType::Rsa,
        key_size_bits: 2048,
    };
    let dict = build_web_crypto_algorithm_dictionary(&key_info).expect("RSA is supported");

    let mut expected = KeystoreDict::new();
    expected.insert(
        "name".to_owned(),
        KeystoreDictValue::String(WEB_CRYPTO_RSASSA_PKCS1V15.to_owned()),
    );
    expected.insert("modulusLength".to_owned(), KeystoreDictValue::Int(2048));
    expected.insert(
        "publicExponent".to_owned(),
        KeystoreDictValue::Blob(vec![0x01, 0x00, 0x01]),
    );
    assert_eq!(dict, expected);
}

#[test]
fn build_web_crypto_algorithm_dictionary_for_ecdsa() {
    let key_info = PublicKeyInfo {
        public_key_spki_der: spki_ec_p256(),
        key_type: PublicKeyType::Ecdsa,
        key_size_bits: 256,
    };
    let dict = build_web_crypto_algorithm_dictionary(&key_info).expect("EC is supported");

    let mut expected = KeystoreDict::new();
    expected.insert(
        "name".to_owned(),
        KeystoreDictValue::String(WEB_CRYPTO_ECDSA.to_owned()),
    );
    expected.insert(
        "namedCurve".to_owned(),
        KeystoreDictValue::String(WEB_CRYPTO_NAMED_CURVE_P256.to_owned()),
    );
    assert_eq!(dict, expected);
}

#[test]
fn build_web_crypto_algorithm_dictionary_is_none_for_unknown_type() {
    let key_info = PublicKeyInfo::default();
    assert!(build_web_crypto_algorithm_dictionary(&key_info).is_none());
}

#[test]
fn build_web_crypto_rsa_dictionary_wraps_the_size_like_the_cpp_cast() {
    // `static_cast<int>` of a size that does not fit wraps around.
    let key_info = PublicKeyInfo {
        public_key_spki_der: Vec::new(),
        key_type: PublicKeyType::Rsa,
        key_size_bits: (1usize << 32) + 2048,
    };
    let mut dict = KeystoreDict::new();
    build_web_crypto_rsa_algorithm_dictionary(&key_info, &mut dict);
    assert_eq!(
        dict.get("modulusLength"),
        Some(&KeystoreDictValue::Int(2048))
    );
}

#[test]
#[should_panic]
fn build_web_crypto_rsa_dictionary_needs_an_rsa_key() {
    let key_info = PublicKeyInfo {
        key_type: PublicKeyType::Ecdsa,
        ..PublicKeyInfo::default()
    };
    let mut dict = KeystoreDict::new();
    build_web_crypto_rsa_algorithm_dictionary(&key_info, &mut dict);
}

#[test]
#[should_panic]
fn build_web_crypto_ecdsa_dictionary_needs_an_ec_key() {
    let key_info = PublicKeyInfo {
        key_type: PublicKeyType::Rsa,
        ..PublicKeyInfo::default()
    };
    let mut dict = KeystoreDict::new();
    build_web_crypto_ecdsa_algorithm_dictionary(&key_info, &mut dict);
}

#[test]
fn get_public_key_accepts_rsa_65537_and_p256() {
    let backend = backend();

    let cert = FakeCert::new(rsa_cert_der());
    let mut key_type = PublicKeyType::Unknown;
    let mut key_size_bits = 0;
    assert!(get_public_key(
        &backend,
        &cert,
        &mut key_type,
        &mut key_size_bits
    ));
    assert_eq!(key_type, PublicKeyType::Rsa);
    assert_eq!(key_size_bits, 2048);

    let cert = FakeCert::new(ec_p256_cert_der());
    assert!(get_public_key(
        &backend,
        &cert,
        &mut key_type,
        &mut key_size_bits
    ));
    assert_eq!(key_type, PublicKeyType::Ecdsa);
    assert_eq!(key_size_bits, 256);
}

#[test]
fn get_public_key_rejects_and_leaves_the_outputs_alone() {
    let backend = backend();
    let rejected = [
        // RSA with exponent 3 is not 65537.
        der_cert(&spki_rsa_exponent_3()),
        // EC on another curve than P-256.
        der_cert(&spki_ec_p384()),
        // A key of another type than RSA or EC.
        der_cert(&spki_other()),
    ];
    for der in rejected {
        let cert = FakeCert::new(der);
        let mut key_type = PublicKeyType::Unknown;
        let mut key_size_bits = 7;
        assert!(!get_public_key(
            &backend,
            &cert,
            &mut key_type,
            &mut key_size_bits
        ));
        assert_eq!(key_type, PublicKeyType::Unknown);
        assert_eq!(key_size_bits, 7);
    }
}

#[test]
fn get_public_key_rejects_an_unknown_certificate_key_type() {
    // The key itself is a good RSA key, but the certificate reports the key
    // type as unknown, which the C++ rejects before it parses the SPKI.
    let backend = FakeBackend {
        keys: vec![(spki_rsa(), fake_key(KeyKind::Rsa, 65537, false, 2048))],
        certs: vec![(rsa_cert_der(), 2048, PublicKeyType::Unknown)],
    };
    let cert = FakeCert::new(rsa_cert_der());
    let mut key_type = PublicKeyType::Unknown;
    let mut key_size_bits = 5;
    assert!(!get_public_key(
        &backend,
        &cert,
        &mut key_type,
        &mut key_size_bits
    ));
    assert_eq!(key_size_bits, 5);

    // A certificate that the fake does not know is rejected too.
    let unknown = FakeCert::new(b"unknown".to_vec());
    assert!(!get_public_key(
        &backend,
        &unknown,
        &mut key_type,
        &mut key_size_bits
    ));
}

#[test]
fn get_public_key_by_spki_accepts_rsa_and_p256() {
    let backend = backend();
    let mut key_type = PublicKeyType::Unknown;
    let mut key_size_bits = 0;

    assert!(get_public_key_by_spki(
        &backend,
        &spki_rsa(),
        &mut key_type,
        &mut key_size_bits
    ));
    assert_eq!(key_type, PublicKeyType::Rsa);
    assert_eq!(key_size_bits, 2048);

    assert!(get_public_key_by_spki(
        &backend,
        &spki_ec_p256(),
        &mut key_type,
        &mut key_size_bits
    ));
    assert_eq!(key_type, PublicKeyType::Ecdsa);
    assert_eq!(key_size_bits, 256);
}

#[test]
fn get_public_key_by_spki_rejects_bad_keys() {
    let backend = backend();
    let mut key_type = PublicKeyType::Unknown;
    let mut key_size_bits = 9;

    for spki in [spki_rsa_exponent_3(), spki_ec_p384(), spki_other()] {
        assert!(!get_public_key_by_spki(
            &backend,
            &spki,
            &mut key_type,
            &mut key_size_bits
        ));
    }
    // Bytes after the key are not allowed: the input must be one key.
    let mut trailing = spki_rsa();
    trailing.push(0);
    assert!(!get_public_key_by_spki(
        &backend,
        &trailing,
        &mut key_type,
        &mut key_size_bits
    ));
    assert_eq!(key_type, PublicKeyType::Unknown);
    assert_eq!(key_size_bits, 9);
}

#[test]
fn get_public_key_and_algorithm_succeeds_for_rsa() {
    let backend = backend();
    let output =
        get_public_key_and_algorithm(&backend, &rsa_cert_der(), WEB_CRYPTO_RSASSA_PKCS1V15);
    assert_eq!(output.status, Status::Success);
    assert_eq!(output.public_key, spki_rsa());
    assert_eq!(
        output.algorithm.get("name"),
        Some(&KeystoreDictValue::String(
            WEB_CRYPTO_RSASSA_PKCS1V15.to_owned()
        ))
    );
    assert_eq!(
        output.algorithm.get("modulusLength"),
        Some(&KeystoreDictValue::Int(2048))
    );
}

#[test]
fn get_public_key_and_algorithm_succeeds_for_ecdsa() {
    let backend = backend();
    let output = get_public_key_and_algorithm(&backend, &ec_p256_cert_der(), WEB_CRYPTO_ECDSA);
    assert_eq!(output.status, Status::Success);
    assert_eq!(output.public_key, spki_ec_p256());
    assert_eq!(
        output.algorithm.get("namedCurve"),
        Some(&KeystoreDictValue::String(
            WEB_CRYPTO_NAMED_CURVE_P256.to_owned()
        ))
    );
}

#[test]
fn get_public_key_and_algorithm_reports_each_failure() {
    let backend = backend();

    let output = get_public_key_and_algorithm(&backend, &[], WEB_CRYPTO_RSASSA_PKCS1V15);
    assert_eq!(output.status, Status::ErrorCertificateInvalid);
    assert!(output.public_key.is_empty());

    // The bytes are not a certificate that the parser accepts.
    let output = get_public_key_and_algorithm(&backend, b"garbage", WEB_CRYPTO_RSASSA_PKCS1V15);
    assert_eq!(output.status, Status::ErrorCertificateInvalid);

    // An RSA key that is not 65537 is not supported.
    let output = get_public_key_and_algorithm(
        &backend,
        &der_cert(&spki_rsa_exponent_3()),
        WEB_CRYPTO_RSASSA_PKCS1V15,
    );
    assert_eq!(output.status, Status::ErrorAlgorithmNotSupported);

    // An EC key with RSASSA is not permitted by the certificate.
    let output =
        get_public_key_and_algorithm(&backend, &ec_p256_cert_der(), WEB_CRYPTO_RSASSA_PKCS1V15);
    assert_eq!(
        output.status,
        Status::ErrorAlgorithmNotPermittedByCertificate
    );
    assert!(output.public_key.is_empty());
    assert!(output.algorithm.is_empty());

    // An algorithm that is not supported.
    let output = get_public_key_and_algorithm(&backend, &rsa_cert_der(), "RSA-OAEP");
    assert_eq!(output.status, Status::ErrorAlgorithmNotSupported);
}

#[test]
fn get_public_key_and_algorithm_needs_the_utf8_printable_string_option() {
    // A backend that parses only without the option gives an invalid
    // certificate, so the flag must be set.
    struct StrictBackend(FakeBackend);
    impl KeyCodec for StrictBackend {
        type Key = FakeKey;
        fn parse_public_key(&self, input: &mut &[u8]) -> Option<FakeKey> {
            self.0.parse_public_key(input)
        }
        fn parse_private_key(&self, input: &mut &[u8]) -> Option<FakeKey> {
            self.0.parse_private_key(input)
        }
        fn marshal_public_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
            self.0.marshal_public_key(key)
        }
        fn marshal_private_key(&self, key: &FakeKey) -> Option<Vec<u8>> {
            self.0.marshal_private_key(key)
        }
    }
    impl PublicKeyBackend for StrictBackend {
        fn key_kind(&self, key: &FakeKey) -> KeyKind {
            self.0.key_kind(key)
        }
        fn rsa_public_exponent(&self, key: &FakeKey) -> Option<u64> {
            self.0.rsa_public_exponent(key)
        }
        fn ec_curve_is_p256(&self, key: &FakeKey) -> Option<bool> {
            self.0.ec_curve_is_p256(key)
        }
        fn key_bits(&self, key: &FakeKey) -> i32 {
            self.0.key_bits(key)
        }
    }
    impl CertificateBackend for StrictBackend {
        fn create_from_bytes_unsafe(
            &self,
            der: &[u8],
            options: UnsafeCreateOptions,
        ) -> Option<Arc<dyn X509Certificate>> {
            if options.printable_string_is_utf8 {
                self.0.create_from_bytes_unsafe(der, options)
            } else {
                None
            }
        }
        fn get_public_key_info(&self, cert_buffer: &dyn CryptoBuffer) -> (usize, PublicKeyType) {
            self.0.get_public_key_info(cert_buffer)
        }
    }

    let strict = StrictBackend(backend());
    let output = get_public_key_and_algorithm(&strict, &rsa_cert_der(), WEB_CRYPTO_RSASSA_PKCS1V15);
    assert_eq!(output.status, Status::Success);
}

#[test]
fn intersect_certificates_keeps_the_order_of_the_first_list() {
    let a: Arc<dyn X509Certificate> = Arc::new(FakeCert::new(rsa_cert_der()));
    let b: Arc<dyn X509Certificate> = Arc::new(FakeCert::new(ec_p256_cert_der()));
    let c: Arc<dyn X509Certificate> = Arc::new(FakeCert::new(der_cert(&spki_rsa_exponent_3())));
    let d: Arc<dyn X509Certificate> = Arc::new(FakeCert::new(der_cert(&spki_other())));

    let certs1: CertificateList = vec![Arc::clone(&a), Arc::clone(&b), Arc::clone(&c)];
    let certs2: CertificateList = vec![Arc::clone(&c), Arc::clone(&a), Arc::clone(&d)];

    let queue = TaskQueue::default();
    let (tx, rx) = mpsc::channel();
    intersect_certificates(&certs1, &certs2, &queue.remote_poster(), move |result| {
        let _ = tx.send(result);
    });
    assert!(queue.run_until_remote_task(Duration::from_secs(10)));
    let Ok(result) = rx.try_recv() else {
        panic!("the reply did not arrive");
    };

    assert_eq!(result.len(), 2);
    assert!(Arc::ptr_eq(&result[0], &a));
    assert!(Arc::ptr_eq(&result[1], &c));
}

#[test]
fn intersect_certificates_of_disjoint_lists_is_empty() {
    let a: Arc<dyn X509Certificate> = Arc::new(FakeCert::new(rsa_cert_der()));
    let b: Arc<dyn X509Certificate> = Arc::new(FakeCert::new(ec_p256_cert_der()));

    let certs1: CertificateList = vec![Arc::clone(&a)];
    let certs2: CertificateList = vec![Arc::clone(&b)];

    let queue = TaskQueue::default();
    let (tx, rx) = mpsc::channel();
    intersect_certificates(&certs1, &certs2, &queue.remote_poster(), move |result| {
        let _ = tx.send(result);
    });
    assert!(queue.run_until_remote_task(Duration::from_secs(10)));
    let Ok(result) = rx.try_recv() else {
        panic!("the reply did not arrive");
    };
    assert!(result.is_empty());
}

#[test]
fn intersect_certificates_keeps_each_matching_certificate_of_the_first_list() {
    let a: Arc<dyn X509Certificate> = Arc::new(FakeCert::new(rsa_cert_der()));
    let a_again: Arc<dyn X509Certificate> = Arc::new(FakeCert::new(rsa_cert_der()));

    // Two equal certificates in the first list both match the second list.
    let certs1: CertificateList = vec![Arc::clone(&a), Arc::clone(&a_again)];
    let certs2: CertificateList = vec![Arc::clone(&a_again)];

    let queue = TaskQueue::default();
    let (tx, rx) = mpsc::channel();
    intersect_certificates(&certs1, &certs2, &queue.remote_poster(), move |result| {
        let _ = tx.send(result);
    });
    assert!(queue.run_until_remote_task(Duration::from_secs(10)));
    let Ok(result) = rx.try_recv() else {
        panic!("the reply did not arrive");
    };
    assert_eq!(result.len(), 2);
    assert!(Arc::ptr_eq(&result[0], &a));
    assert!(Arc::ptr_eq(&result[1], &a_again));
}
