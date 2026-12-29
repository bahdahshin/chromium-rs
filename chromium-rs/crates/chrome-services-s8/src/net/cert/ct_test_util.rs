// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The test data and the test doubles of `net/test/ct_test_util.cc` and of the
//! CT tests. Test only.
//!
//! The hex and base64 texts are copied from the C++ test vectors. The
//! signature check is not ECDSA here: `AcceptOnly` accepts exactly one
//! signature, for one key, one kind and one signed input. The signed input
//! that these tests expect is built by the functions below, which write the
//! RFC 6962 layout directly, not with the code under test.

use chromium_base::strings::{base64_decode_forgiving, hex_decode};
use net_cert_s2::signed_certificate_timestamp::SignedCertificateTimestamp;
use third_party_api::crypto::{Digest, HashKind, SignatureKind, Verifier};

/// A SHA-256 with the reference implementation. The other hashes are not used
/// by the CT tests.
#[derive(Debug)]
pub struct Sha256Digest;

impl Digest for Sha256Digest {
    fn hash(&self, kind: HashKind, data: &[u8]) -> Vec<u8> {
        assert_eq!(
            kind,
            HashKind::Sha256,
            "the CT tests hash only with SHA-256"
        );
        crypto_s1::sha2::sha256_hash(&crypto_s1::reference::ReferencePrimitives, data).to_vec()
    }

    fn hmac(&self, _kind: HashKind, _key: &[u8], _data: &[u8]) -> Vec<u8> {
        panic!("the CT tests do not use HMAC")
    }

    fn hkdf(
        &self,
        _kind: HashKind,
        _secret: &[u8],
        _salt: &[u8],
        _info: &[u8],
        _len: usize,
    ) -> Vec<u8> {
        panic!("the CT tests do not use HKDF")
    }
}

/// A verifier that accepts exactly one signature: `signature` over `data`,
/// made with `key` of `kind`. Every other call is refused.
#[derive(Debug)]
pub struct AcceptOnly {
    pub kind: SignatureKind,
    pub key: Vec<u8>,
    pub data: Vec<u8>,
    pub signature: Vec<u8>,
}

impl Verifier for AcceptOnly {
    fn verify(&self, kind: SignatureKind, key: &[u8], data: &[u8], signature: &[u8]) -> bool {
        kind == self.kind
            && key == self.key.as_slice()
            && data == self.data.as_slice()
            && signature == self.signature.as_slice()
    }
}

/// Decodes a hex test vector.
pub fn hex(text: &str) -> Vec<u8> {
    hex_decode(text).unwrap_or_default()
}

/// Decodes a base64 PEM body.
pub fn base64(text: &str) -> Vec<u8> {
    base64_decode_forgiving(text).unwrap_or_default()
}

/// `GetTestPublicKey`: the DER SubjectPublicKeyInfo of the P-256 test log.
pub fn test_public_key() -> Vec<u8> {
    hex(EC_P256_PUBLIC_KEY)
}

/// `GetTestPublicKeyId`: the SHA-256 of `test_public_key`.
pub fn test_public_key_id() -> Vec<u8> {
    hex(TEST_KEY_ID)
}

/// `GetDerEncodedX509Cert`.
pub fn der_encoded_x509_cert() -> Vec<u8> {
    hex(DEFAULT_DER_CERT)
}

/// `GetX509CertSCT`: the SCT of the default certificate.
pub fn x509_cert_sct() -> std::sync::Arc<SignedCertificateTimestamp> {
    use net_cert_s2::signed_certificate_timestamp::{DigitallySigned, Version};
    std::sync::Arc::new(SignedCertificateTimestamp {
        version: Version::V1,
        log_id: test_public_key_id(),
        timestamp: chromium_base::time::Time::UNIX_EPOCH
            + chromium_base::time::TimeDelta::from_millis(1_365_181_456_089),
        extensions: Vec::new(),
        signature: DigitallySigned {
            signature_scheme: 0x0403,
            signature_data: hex(TEST_SCT_SIGNATURE_DATA),
        },
        origin: Default::default(),
        log_description: Vec::new(),
    })
}

/// The `LOG_ENTRY_TYPE_PRECERT` entry of RFC 6962: the type, the issuer key
/// hash, and the TBSCertificate with a 24-bit length.
pub fn precert_log_entry(issuer_key_hash: &[u8], tbs: &[u8]) -> Vec<u8> {
    let mut entry = vec![0x00, 0x01];
    entry.extend_from_slice(issuer_key_hash);
    push_u24(&mut entry, tbs.len());
    entry.extend_from_slice(tbs);
    entry
}

/// The `LOG_ENTRY_TYPE_X509` entry of RFC 6962: the type, and the certificate
/// with a 24-bit length.
pub fn x509_log_entry(cert: &[u8]) -> Vec<u8> {
    let mut entry = vec![0x00, 0x00];
    push_u24(&mut entry, cert.len());
    entry.extend_from_slice(cert);
    entry
}

/// The signed input of a version 1 SCT of RFC 6962: version, signature type
/// `certificate_timestamp`, the timestamp in milliseconds, the log entry, and
/// the extensions with a 16-bit length.
pub fn v1_sct_signed_input(timestamp_millis: u64, log_entry: &[u8], extensions: &[u8]) -> Vec<u8> {
    let mut input = vec![0x00, 0x00];
    input.extend_from_slice(&timestamp_millis.to_be_bytes());
    input.extend_from_slice(log_entry);
    input.extend_from_slice(&(extensions.len() as u16).to_be_bytes());
    input.extend_from_slice(extensions);
    input
}

fn push_u24(output: &mut Vec<u8>, length: usize) {
    output.extend_from_slice(&(length as u32).to_be_bytes()[1..]);
}

// The certificates and vectors of net/test/ct_test_util.cc, copied from its source.
pub const DEFAULT_DER_CERT: &str = "308202ca30820233a003020102020106300d06092a864886f70d01010505003055310b300906035504061302474231243022060355040a131b4365727469666963617465205472616e73706172656e6379204341310e300c0603550408130557616c65733110300e060355040713074572772057656e301e170d3132303630313030303030305a170d3232303630313030303030305a3052310b30090603550406130247423121301f060355040a13184365727469666963617465205472616e73706172656e6379310e300c0603550408130557616c65733110300e060355040713074572772057656e30819f300d06092a864886f70d010101050003818d0030818902818100b1fa37936111f8792da2081c3fe41925008531dc7f2c657bd9e1de4704160b4c9f19d54ada4470404c1c51341b8f1f7538dddd28d9aca48369fc5646ddcc7617f8168aae5b41d43331fca2dadfc804d57208949061f9eef902ca47ce88c644e000f06eeeccabdc9dd2f68a22ccb09dc76e0dbc73527765b1a37a8c676253dcc10203010001a381ac3081a9301d0603551d0e041604146a0d982a3b62c44b6d2ef4e9bb7a01aa9cb798e2307d0603551d230476307480145f9d880dc873e654d4f80dd8e6b0c124b447c355a159a4573055310b300906035504061302474231243022060355040a131b4365727469666963617465205472616e73706172656e6379204341310e300c0603550408130557616c65733110300e060355040713074572772057656e82010030090603551d1304023000300d06092a864886f70d010105050003818100171cd84aac414a9a030f22aac8f688b081b2709b848b4e5511406cd707fed028597a9faefc2eee2978d633aaac14ed3235197da87e0f71b8875f1ac9e78b281749ddedd007e3ecf50645f8cbf667256cd6a1647b5e13203bb8582de7d6696f656d1c60b95f456b7fcf338571908f1c69727d24c4fccd249295795814d1dac0e6";
pub const DEFAULT_ISSUER_KEY_HASH: &str =
    "02adddca08b8bf9861f035940c940156d8350fdff899a6239c6bd77255b8f8fc";
pub const DEFAULT_DER_TBS_CERT: &str = "30820233a003020102020107300d06092a864886f70d01010505003055310b300906035504061302474231243022060355040a131b4365727469666963617465205472616e73706172656e6379204341310e300c0603550408130557616c65733110300e060355040713074572772057656e301e170d3132303630313030303030305a170d3232303630313030303030305a3052310b30090603550406130247423121301f060355040a13184365727469666963617465205472616e73706172656e6379310e300c0603550408130557616c65733110300e060355040713074572772057656e30819f300d06092a864886f70d010101050003818d0030818902818100beef98e7c26877ae385f75325a0c1d329bedf18faaf4d796bf047eb7e1ce15c95ba2f80ee458bd7db86f8a4b252191a79bd700c38e9c0389b45cd4dc9a120ab21e0cb41cd0e72805a410cd9c5bdb5d4927726daf1710f60187377ea25b1a1e39eed0b88119dc154dc68f7da8e30caf158a33e6c9509f4a05b01409ff5dd87eb50203010001a381ac3081a9301d0603551d0e041604142031541af25c05ffd8658b6843794f5e9036f7b4307d0603551d230476307480145f9d880dc873e654d4f80dd8e6b0c124b447c355a159a4573055310b300906035504061302474231243022060355040a131b4365727469666963617465205472616e73706172656e6379204341310e300c0603550408130557616c65733110300e060355040713074572772057656e82010030090603551d1304023000";
pub const TEST_DIGITALLY_SIGNED: &str = "0403004730450220606e10ae5c2d5a1b0aed49dc4937f48de71a4e9784e9c208dfbfe9ef536cf7f2022100beb29c72d7d06d61d06bdb38a069469aa86fe12e18bb7cc45689a2c0187ef5a5";
pub const TEST_SIGNED_CERTIFICATE_TIMESTAMP: &str = "00df1c2ec11500945247a96168325ddc5c7959e8f7c6d388fc002e0bbd3f74d7640000013ddb27ded900000403004730450220606e10ae5c2d5a1b0aed49dc4937f48de71a4e9784e9c208dfbfe9ef536cf7f2022100beb29c72d7d06d61d06bdb38a069469aa86fe12e18bb7cc45689a2c0187ef5a5";
pub const EC_P256_PUBLIC_KEY: &str = "3059301306072a8648ce3d020106082a8648ce3d0301070342000499783cb14533c0161a5ab45bf95d08a29cd0ea8dd4c84274e2be59ad15c676960cf0afa1074a57ac644b23479e5b3fb7b245eb4b420ef370210371a944beaceb";
pub const TEST_KEY_ID: &str = "df1c2ec11500945247a96168325ddc5c7959e8f7c6d388fc002e0bbd3f74d764";
pub const TEST_SCT_SIGNATURE_DATA: &str = "30450220606e10ae5c2d5a1b0aed49dc4937f48de71a4e9784e9c208dfbfe9ef536cf7f2022100beb29c72d7d06d61d06bdb38a069469aa86fe12e18bb7cc45689a2c0187ef5a5";
pub const TEST_SCT_PRECERT_SIGNATURE_DATA: &str = "30450220482f6751af35dba65436be1fd6640f3dbf9a41429495924530288fa3e5e23e06022100e4edc0db3ac572b1e2f5e8ab6a680653987dcf41027dfeffa105519d89edbf08";
pub const EMBEDDED_WITH_UIDS_PEM_BODY: &str = "MIIDZTCCAs6gAwIBAgIBBzANBgkqhkiG9w0BAQUFADBVMQswCQYDVQQGEwJHQjEkMCIGA1UEChMbQ2VydGlmaWNhdGUgVHJhbnNwYXJlbmN5IENBMQ4wDAYDVQQIEwVXYWxlczEQMA4GA1UEBxMHRXJ3IFdlbjAeFw0xMjA2MDEwMDAwMDBaFw0yMjA2MDEwMDAwMDBaMFIxCzAJBgNVBAYTAkdCMSEwHwYDVQQKExhDZXJ0aWZpY2F0ZSBUcmFuc3BhcmVuY3kxDjAMBgNVBAgTBVdhbGVzMRAwDgYDVQQHEwdFcncgV2VuMIGfMA0GCSqGSIb3DQEBAQUAA4GNADCBiQKBgQC+75jnwmh3rjhfdTJaDB0ym+3xj6r015a/BH634c4VyVui+A7kWL19uG+KSyUhkaeb1wDDjpwDibRc1NyaEgqyHgy0HNDnKAWkEM2cW9tdSSdyba8XEPYBhzd+olsaHjnu0LiBGdwVTcaPfajjDK8VijPmyVCfSgWwFAn/Xdh+tQIDAQABgQQAEjRWggQAEjRWo4IBOjCCATYwHQYDVR0OBBYEFCAxVBryXAX/2GWLaEN5T16QNve0MH0GA1UdIwR2MHSAFF+diA3Ic+ZU1PgN2OawwSS0R8NVoVmkVzBVMQswCQYDVQQGEwJHQjEkMCIGA1UEChMbQ2VydGlmaWNhdGUgVHJhbnNwYXJlbmN5IENBMQ4wDAYDVQQIEwVXYWxlczEQMA4GA1UEBxMHRXJ3IFdlboIBADAJBgNVHRMEAjAAMIGKBgorBgEEAdZ5AgQCBHwEegB4AHYA3xwuwRUAlFJHqWFoMl3cXHlZ6PfG04j8AC4LvT9012QAAAE92yffkwAABAMARzBFAiBIL2dRrzXbplQ2vh/WZA89v5pBQpSVkkUwKI+j5eI+BgIhAOTtwNs6xXKx4vXoq2poBlOYfc9BAn3+/6EFUZ2J7b8IMA0GCSqGSIb3DQEBBQUAA4GBAIoMS+8JnUeSea+goo5on5HhxEIb4tJpoupspOghXd7dyhUEoR58h8S3foDw6XkDUmjyfKIOFmgErlVvMWmB+Wo5Srer/T4lWsAERRP+dlcMZ5Wr5HAxM9MD+J86+mu8/FFzGd/ZW5NCQSEfY0A1w9B4MHpoxgdaLiDInza4kQyg";
