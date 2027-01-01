// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/webauthn/json/value_conversions_unittest.cc`.

use super::*;
use chromium_base::time::TimeDelta;
use chromium_mojom::third_party::blink::public::mojom::webauthn::authenticator as mojom;
use chromium_mojom::url::mojom::origin::Origin;
use chromium_mojom::url::mojom::url::Url;
use crypto_s2::kem::Kem;
use crypto_s2::keypair::{Algorithm, Curve, KeyId, KeyLibrary};

/// A key library for the tests of this module. It is not BoringSSL.
///
/// It knows two kinds of keys: an uncompressed P-256 point, and an Ed25519
/// public key. Their subject public key info is the real DER encoding of the
/// key, built from the fixed ASN.1 prefix of each algorithm. All other methods
/// return the failure value of their C++ function, since no test of this module
/// reaches them.
#[derive(Clone, Debug, PartialEq, Eq)]
enum TestKey {
    /// An uncompressed P-256 point: 0x04, then the X and Y coordinates.
    P256Point(Vec<u8>),
    /// An Ed25519 public key: 32 bytes.
    Ed25519(Vec<u8>),
}

/// The SubjectPublicKeyInfo prefix of an uncompressed P-256 point (RFC 5480).
const P256_SPKI_PREFIX: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

/// The SubjectPublicKeyInfo prefix of an Ed25519 key (RFC 8410).
const ED25519_SPKI_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];

struct TestKeyLibrary;

impl KeyLibrary for TestKeyLibrary {
    type Key = TestKey;

    fn key_id(&self, key: &Self::Key) -> KeyId {
        match key {
            TestKey::P256Point(_) => KeyId::Ec,
            TestKey::Ed25519(_) => KeyId::Ed25519,
        }
    }
    fn ec_curve(&self, key: &Self::Key) -> Option<Curve> {
        match key {
            TestKey::P256Point(_) => Some(Curve::P256),
            TestKey::Ed25519(_) => None,
        }
    }
    fn key_bits(&self, key: &Self::Key) -> usize {
        match key {
            TestKey::P256Point(_) => 256,
            TestKey::Ed25519(_) => 256,
        }
    }
    fn key_size(&self, _key: &Self::Key) -> usize {
        0
    }
    fn ec_order_bits(&self, _curve: Curve) -> usize {
        256
    }

    fn generate_rsa(&self, _bits: usize) -> Option<Self::Key> {
        None
    }
    fn generate(&self, _algorithm: Algorithm) -> Option<Self::Key> {
        None
    }
    fn private_key_info_from_bytes(
        &self,
        _input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<Self::Key> {
        None
    }
    fn subject_public_key_info_from_bytes(
        &self,
        _input: &[u8],
        _algorithms: &[Algorithm],
    ) -> Option<Self::Key> {
        None
    }
    fn rsa_private_key_from_bytes(&self, _input: &[u8]) -> Option<Self::Key> {
        None
    }
    fn parse_ec_p256_private_key(&self, _input: &mut &[u8]) -> Option<Self::Key> {
        None
    }
    fn ec_private_scalar_from_bytes(&self, _curve: Curve, _scalar: &[u8]) -> Option<Self::Key> {
        None
    }
    fn raw_private_key_from_bytes(&self, _algorithm: Algorithm, _raw: &[u8]) -> Option<Self::Key> {
        None
    }
    fn private_seed_from_bytes(&self, _algorithm: Algorithm, _seed: &[u8]) -> Option<Self::Key> {
        None
    }
    fn raw_public_key_from_bytes(&self, algorithm: Algorithm, raw: &[u8]) -> Option<Self::Key> {
        match algorithm {
            Algorithm::Ed25519 if raw.len() == 32 => Some(TestKey::Ed25519(raw.to_vec())),
            _ => None,
        }
    }
    fn ec_uncompressed_point_from_bytes(&self, curve: Curve, point: &[u8]) -> Option<Self::Key> {
        // Only the lengths and the leading byte are checked, as a real library
        // would check the encoding of the point.
        match curve {
            Curve::P256 if point.len() == 65 && point[0] == 0x04 => {
                Some(TestKey::P256Point(point.to_vec()))
            }
            _ => None,
        }
    }
    fn ec_compressed_point_from_bytes(&self, _curve: Curve, _point: &[u8]) -> Option<Self::Key> {
        None
    }
    fn rsa_public_key_from_components(&self, _n: &[u8], _e: &[u8]) -> Option<Self::Key> {
        None
    }
    fn copy_public_key(&self, key: &Self::Key) -> Option<Self::Key> {
        Some(key.clone())
    }

    fn marshal_private_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }
    fn marshal_public_key(&self, key: &Self::Key) -> Option<Vec<u8>> {
        match key {
            TestKey::P256Point(point) => {
                let mut der = P256_SPKI_PREFIX.to_vec();
                der.extend_from_slice(point);
                Some(der)
            }
            TestKey::Ed25519(raw) => {
                let mut der = ED25519_SPKI_PREFIX.to_vec();
                der.extend_from_slice(raw);
                Some(der)
            }
        }
    }
    fn marshal_rsa_private_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }
    fn marshal_ec_p256_private_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }
    fn marshal_ec_private_scalar(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }
    fn marshal_ec_uncompressed_point(&self, key: &Self::Key) -> Option<Vec<u8>> {
        match key {
            TestKey::P256Point(point) => Some(point.clone()),
            TestKey::Ed25519(_) => None,
        }
    }
    fn raw_private_key(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }
    fn raw_public_key(&self, key: &Self::Key) -> Option<Vec<u8>> {
        match key {
            TestKey::Ed25519(raw) => Some(raw.clone()),
            TestKey::P256Point(_) => None,
        }
    }
    fn private_seed(&self, _key: &Self::Key) -> Option<Vec<u8>> {
        None
    }
    fn rsa_exponent(&self, _key: &Self::Key) -> Vec<u8> {
        Vec::new()
    }
    fn rsa_modulus(&self, _key: &Self::Key) -> Vec<u8> {
        Vec::new()
    }

    fn ecdh(&self, _ours: &Self::Key, _theirs: &Self::Key, _out: &mut [u8]) -> bool {
        false
    }
    fn x25519(&self, _out: &mut [u8; 32], _private_key: &[u8; 32], _peer: &[u8; 32]) -> bool {
        false
    }

    fn rsa_oaep_sha1_encrypt(&self, _key: &Self::Key, _plaintext: &[u8]) -> Option<Vec<u8>> {
        None
    }
    fn rsa_oaep_sha1_decrypt(&self, _key: &Self::Key, _ciphertext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn kem_secret_len(&self, _kem: Kem) -> usize {
        0
    }
    fn kem_ciphertext_len(&self, _kem: Kem) -> usize {
        0
    }
    fn kem_decapsulate(
        &self,
        _kem: Kem,
        _key: &Self::Key,
        _ciphertext: &[u8],
        _secret: &mut [u8],
    ) -> bool {
        false
    }
    fn kem_encapsulate(
        &self,
        _kem: Kem,
        _key: &Self::Key,
        _ciphertext: &mut [u8],
        _secret: &mut [u8],
    ) -> bool {
        false
    }

    fn ecdsa_sig_from_der(&self, _der: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
        None
    }
    fn ecdsa_sig_to_der(&self, _r: &[u8], _s: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

/// The JSON text of a value, as `JSONStringValueSerializer` writes it.
fn json(value: &Value) -> String {
    value.to_json()
}

fn bytes(text: &str) -> Vec<u8> {
    text.as_bytes().to_vec()
}

fn cmtg_keys() -> Vec<mojom::CmtgKeyResponse> {
    vec![mojom::CmtgKeyResponse {
        cmtg_key: bytes("test cmtg key"),
        signature: bytes("test cmtg signature"),
    }]
}

const APP_ID: &str = "https://example.test/appid.json";
const ORIGIN_SCHEME: &str = "https";
const ORIGIN_HOST: &str = "login.example.test";
const RP_ID: &str = "example.test";
const RP_NAME: &str = "Example LLC";
const USER_DISPLAY_NAME: &str = "Example User";
const USER_NAME: &str = "user@example.test";

fn challenge() -> Vec<u8> {
    bytes("test challenge")
}

fn user_id() -> Vec<u8> {
    bytes("test user id")
}

fn timeout() -> TimeDelta {
    TimeDelta::from_secs(300)
}

fn origin() -> Origin {
    Origin {
        scheme: ORIGIN_SCHEME.to_string(),
        host: ORIGIN_HOST.to_string(),
        port: 443,
        nonce_if_opaque: None,
    }
}

fn public_key_parameters() -> Vec<mojom::PublicKeyCredentialParameters> {
    vec![
        mojom::PublicKeyCredentialParameters {
            r#type: mojom::PublicKeyCredentialType::PUBLIC_KEY,
            algorithm_identifier: CoseAlgorithmIdentifier::Es256 as i32,
        },
        mojom::PublicKeyCredentialParameters {
            r#type: mojom::PublicKeyCredentialType::PUBLIC_KEY,
            algorithm_identifier: CoseAlgorithmIdentifier::Rs256 as i32,
        },
    ]
}

fn credential_list() -> Vec<mojom::PublicKeyCredentialDescriptor> {
    vec![
        mojom::PublicKeyCredentialDescriptor {
            r#type: mojom::PublicKeyCredentialType::PUBLIC_KEY,
            id: vec![20, 21, 22],
            transports: vec![mojom::AuthenticatorTransport::USB],
        },
        mojom::PublicKeyCredentialDescriptor {
            r#type: mojom::PublicKeyCredentialType::PUBLIC_KEY,
            id: vec![30, 31, 32],
            transports: vec![],
        },
    ]
}

fn rp_entity() -> mojom::PublicKeyCredentialRpEntity {
    mojom::PublicKeyCredentialRpEntity {
        id: RP_ID.to_string(),
        name: RP_NAME.to_string(),
    }
}

fn user_entity() -> mojom::PublicKeyCredentialUserEntity {
    mojom::PublicKeyCredentialUserEntity {
        id: user_id(),
        name: USER_NAME.to_string(),
        display_name: USER_DISPLAY_NAME.to_string(),
    }
}

fn remote_desktop_override() -> mojom::RemoteDesktopClientOverride {
    mojom::RemoteDesktopClientOverride {
        origin: origin(),
        same_origin_with_ancestors: true,
    }
}

#[test]
fn public_key_credential_creation_options_to_value() {
    // Exercise all supported fields.
    let prf_values = mojom::PRFValues {
        id: None,
        first: vec![1, 2, 3, 4],
        second: Some(vec![5, 6, 7, 8]),
    };
    let options = mojom::PublicKeyCredentialCreationOptions {
        relying_party: rp_entity(),
        user: user_entity(),
        challenge: challenge(),
        public_key_parameters: public_key_parameters(),
        timeout: Some(timeout()),
        exclude_credentials: credential_list(),
        authenticator_selection: Some(mojom::AuthenticatorSelectionCriteria {
            authenticator_attachment: mojom::AuthenticatorAttachment::PLATFORM,
            resident_key: mojom::ResidentKeyRequirement::REQUIRED,
            user_verification: mojom::UserVerificationRequirement::REQUIRED,
        }),
        hints: vec![
            mojom::Hint::SECURITY_KEY,
            mojom::Hint::CLIENT_DEVICE,
            mojom::Hint::HYBRID,
        ],
        attestation: mojom::AttestationConveyancePreference::DIRECT,
        hmac_create_secret: true,
        prf_enable: true,
        prf_input: Some(prf_values),
        protection_policy: mojom::ProtectionPolicy::UV_REQUIRED,
        enforce_protection_policy: true,
        appid_exclude: Some(APP_ID.to_string()),
        cred_props: true,
        large_blob_enable: mojom::LargeBlobSupport::REQUIRED,
        is_payment_credential_creation: true,
        cred_blob: Some(bytes("test cred blob")),
        min_pin_length_requested: true,
        remote_desktop_client_override: Some(remote_desktop_override()),
        remote_client_data_json: None,
        payment_browser_bound_key_parameters: None,
        attestation_formats: vec!["attfmt1".to_string(), "attfmt2".to_string()],
        is_conditional: false,
        cmtg_key: true,
        replaced_credentials: false,
    };

    let value = creation_options_to_value(&options);
    assert_eq!(
        json(&value),
        r#"{"attestation":"direct","attestationFormats":["attfmt1","attfmt2"],"authenticatorSelection":{"authenticatorAttachment":"platform","residentKey":"required","userVerification":"required"},"challenge":"dGVzdCBjaGFsbGVuZ2U","excludeCredentials":[{"id":"FBUW","transports":["usb"],"type":"public-key"},{"id":"Hh8g","type":"public-key"}],"extensions":{"appIdExclude":"https://example.test/appid.json","cmtgKeys":true,"credBlob":"dGVzdCBjcmVkIGJsb2I","credProps":true,"credentialProtectionPolicy":"userVerificationRequired","enforceCredentialProtectionPolicy":true,"hmacCreateSecret":true,"largeBlob":{"support":"required"},"minPinLength":true,"payment":{"isPayment":true},"prf":{"eval":{"first":"AQIDBA","second":"BQYHCA"}},"remoteDesktopClientOverride":{"origin":"https://login.example.test","sameOriginWithAncestors":true}},"hints":["security-key","client-device","hybrid"],"pubKeyCredParams":[{"alg":-7,"type":"public-key"},{"alg":-257,"type":"public-key"}],"rp":{"id":"example.test","name":"Example LLC"},"timeout":300000,"user":{"displayName":"Example User","id":"dGVzdCB1c2VyIGlk","name":"user@example.test"}}"#
    );
}

#[test]
fn public_key_credential_creation_options_to_value_timeout_clamped() {
    // The test exercises the timeout only, so the other fields are the defaults
    // of the fields that the JSON leaves out.
    let mut options = mojom::PublicKeyCredentialCreationOptions {
        relying_party: rp_entity(),
        user: user_entity(),
        challenge: challenge(),
        public_key_parameters: public_key_parameters(),
        timeout: Some(TimeDelta::from_secs(2)),
        exclude_credentials: vec![],
        authenticator_selection: None,
        hints: vec![],
        attestation: mojom::AttestationConveyancePreference::DIRECT,
        hmac_create_secret: false,
        prf_enable: false,
        prf_input: None,
        protection_policy: mojom::ProtectionPolicy::UV_REQUIRED,
        enforce_protection_policy: false,
        appid_exclude: None,
        cred_props: true,
        large_blob_enable: mojom::LargeBlobSupport::NOT_REQUESTED,
        is_payment_credential_creation: false,
        cred_blob: None,
        min_pin_length_requested: false,
        remote_desktop_client_override: None,
        remote_client_data_json: None,
        payment_browser_bound_key_parameters: None,
        attestation_formats: vec![],
        is_conditional: false,
        cmtg_key: false,
        replaced_credentials: false,
    };
    {
        // Test with 2-second timeout, less than the minimum.
        let value = creation_options_to_value(&options);
        assert_eq!(
            json(&value),
            r#"{"attestation":"direct","challenge":"dGVzdCBjaGFsbGVuZ2U","excludeCredentials":[],"extensions":{"credProps":true,"credentialProtectionPolicy":"userVerificationRequired","enforceCredentialProtectionPolicy":false},"pubKeyCredParams":[{"alg":-7,"type":"public-key"},{"alg":-257,"type":"public-key"}],"rp":{"id":"example.test","name":"Example LLC"},"timeout":180000,"user":{"displayName":"Example User","id":"dGVzdCB1c2VyIGlk","name":"user@example.test"}}"#
        );
    }
    {
        // Test with 10-day timeout, more than the maximum.
        options.timeout = Some(TimeDelta::from_days(10));
        let value = creation_options_to_value(&options);
        assert_eq!(
            json(&value),
            r#"{"attestation":"direct","challenge":"dGVzdCBjaGFsbGVuZ2U","excludeCredentials":[],"extensions":{"credProps":true,"credentialProtectionPolicy":"userVerificationRequired","enforceCredentialProtectionPolicy":false},"pubKeyCredParams":[{"alg":-7,"type":"public-key"},{"alg":-257,"type":"public-key"}],"rp":{"id":"example.test","name":"Example LLC"},"timeout":72000000,"user":{"displayName":"Example User","id":"dGVzdCB1c2VyIGlk","name":"user@example.test"}}"#
        );
    }
}

#[test]
fn public_key_credential_request_options_to_value() {
    let prf_inputs = vec![
        mojom::PRFValues {
            id: None,
            first: vec![1, 2, 3, 4],
            second: None,
        },
        mojom::PRFValues {
            id: Some(vec![1, 2, 3]),
            first: vec![4, 5, 6],
            second: Some(vec![7, 8, 9]),
        },
    ];

    // Exercise all supported fields.
    let options = mojom::PublicKeyCredentialRequestOptions {
        challenge: challenge(),
        timeout: Some(timeout()),
        relying_party_id: RP_ID.to_string(),
        allow_credentials: credential_list(),
        hints: vec![
            mojom::Hint::SECURITY_KEY,
            mojom::Hint::CLIENT_DEVICE,
            mojom::Hint::HYBRID,
        ],
        user_verification: mojom::UserVerificationRequirement::REQUIRED,
        extensions: mojom::AuthenticationExtensionsClientInputs {
            appid: Some(APP_ID.to_string()),
            prf: true,
            prf_inputs,
            large_blob_read: true,
            large_blob_write: Some(vec![8, 9, 10]),
            get_cred_blob: true,
            remote_desktop_client_override: Some(remote_desktop_override()),
            remote_client_data_json: None,
            payment_browser_bound_key_parameters: None,
            cmtg_key: true,
            cross_device_fallback_url: Some(Url {
                url: "https://example.test/fallback".to_string(),
            }),
        },
    };

    let value = request_options_to_value(&options);
    assert_eq!(
        json(&value),
        r#"{"allowCredentials":[{"id":"FBUW","transports":["usb"],"type":"public-key"},{"id":"Hh8g","type":"public-key"}],"challenge":"dGVzdCBjaGFsbGVuZ2U","extensions":{"appid":"https://example.test/appid.json","cmtgKeys":true,"crossDeviceFallbackUrl":"https://example.test/fallback","getCredBlob":true,"largeBlob":{"read":true,"write":"CAkK"},"prf":{"eval":{"first":"AQIDBA"},"evalByCredential":{"AQID":{"first":"BAUG","second":"BwgJ"}}},"remoteDesktopClientOverride":{"origin":"https://login.example.test","sameOriginWithAncestors":true}},"hints":["security-key","client-device","hybrid"],"rpId":"example.test","timeout":300000,"userVerification":"required"}"#
    );
}

/// The attestation object of the test vector, as in the C++ test.
fn attestation_object() -> Vec<u8> {
    vec![
        0xA3, 0x63, 0x66, 0x6D, 0x74, 0x64, 0x6E, 0x6F, 0x6E, 0x65, 0x67, 0x61, 0x74, 0x74, 0x53,
        0x74, 0x6D, 0x74, 0xA0, 0x68, 0x61, 0x75, 0x74, 0x68, 0x44, 0x61, 0x74, 0x61, 0x58, 0xA4,
        0x26, 0xBD, 0x72, 0x78, 0xBE, 0x46, 0x37, 0x61, 0xF1, 0xFA, 0xA1, 0xB1, 0x0A, 0xB4, 0xC4,
        0xF8, 0x26, 0x70, 0x26, 0x9C, 0x41, 0x0C, 0x72, 0x6A, 0x1F, 0xD6, 0xE0, 0x58, 0x55, 0xE1,
        0x9B, 0x46, 0x5D, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x20, 0x04, 0x27, 0xA9, 0x01, 0x28,
        0xEE, 0x83, 0xD0, 0x8F, 0x2F, 0xA9, 0xBA, 0x93, 0xB3, 0x2F, 0x7F, 0x9B, 0xA8, 0x21, 0x63,
        0xB1, 0x09, 0x25, 0xC4, 0x6A, 0x54, 0x2D, 0xF3, 0xAB, 0x9C, 0x6E, 0x96, 0xA5, 0x01, 0x02,
        0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20, 0x96, 0x45, 0xF0, 0x5D, 0xE1, 0x37, 0x98, 0xD8,
        0x63, 0x4E, 0x52, 0x96, 0xBD, 0x17, 0xF7, 0xAF, 0xB3, 0x5E, 0xC4, 0xF4, 0x65, 0xAD, 0x7E,
        0x65, 0x78, 0xE8, 0x44, 0xEE, 0xBD, 0xB9, 0x12, 0xF5, 0x22, 0x58, 0x20, 0xF1, 0x93, 0x8C,
        0x25, 0x36, 0xA0, 0x3C, 0x27, 0xE5, 0xF3, 0x36, 0x75, 0x9F, 0x7E, 0xAA, 0xC4, 0x0F, 0x25,
        0x20, 0xE3, 0x86, 0xBD, 0x9A, 0xE7, 0xD4, 0x26, 0xA1, 0x07, 0xD1, 0xBE, 0x0C, 0x02,
    ]
}

/// The authenticator data of the test vector, as in the C++ test.
fn authenticator_data() -> Vec<u8> {
    vec![
        0x26, 0xBD, 0x72, 0x78, 0xBE, 0x46, 0x37, 0x61, 0xF1, 0xFA, 0xA1, 0xB1, 0x0A, 0xB4, 0xC4,
        0xF8, 0x26, 0x70, 0x26, 0x9C, 0x41, 0x0C, 0x72, 0x6A, 0x1F, 0xD6, 0xE0, 0x58, 0x55, 0xE1,
        0x9B, 0x46, 0x5D, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x20, 0x04, 0x27, 0xA9, 0x01, 0x28,
        0xEE, 0x83, 0xD0, 0x8F, 0x2F, 0xA9, 0xBA, 0x93, 0xB3, 0x2F, 0x7F, 0x9B, 0xA8, 0x21, 0x63,
        0xB1, 0x09, 0x25, 0xC4, 0x6A, 0x54, 0x2D, 0xF3, 0xAB, 0x9C, 0x6E, 0x96, 0xA5, 0x01, 0x02,
        0x03, 0x26, 0x20, 0x01, 0x21, 0x58, 0x20, 0x96, 0x45, 0xF0, 0x5D, 0xE1, 0x37, 0x98, 0xD8,
        0x63, 0x4E, 0x52, 0x96, 0xBD, 0x17, 0xF7, 0xAF, 0xB3, 0x5E, 0xC4, 0xF4, 0x65, 0xAD, 0x7E,
        0x65, 0x78, 0xE8, 0x44, 0xEE, 0xBD, 0xB9, 0x12, 0xF5, 0x22, 0x58, 0x20, 0xF1, 0x93, 0x8C,
        0x25, 0x36, 0xA0, 0x3C, 0x27, 0xE5, 0xF3, 0x36, 0x75, 0x9F, 0x7E, 0xAA, 0xC4, 0x0F, 0x25,
        0x20, 0xE3, 0x86, 0xBD, 0x9A, 0xE7, 0xD4, 0x26, 0xA1, 0x07, 0xD1, 0xBE, 0x0C, 0x02,
    ]
}

/// The P-256 public key of the test vector, as its SubjectPublicKeyInfo.
fn public_key_der() -> Vec<u8> {
    vec![
        0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x02, 0x01, 0x06, 0x08,
        0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00, 0x04, 0x96, 0x45, 0xF0,
        0x5D, 0xE1, 0x37, 0x98, 0xD8, 0x63, 0x4E, 0x52, 0x96, 0xBD, 0x17, 0xF7, 0xAF, 0xB3, 0x5E,
        0xC4, 0xF4, 0x65, 0xAD, 0x7E, 0x65, 0x78, 0xE8, 0x44, 0xEE, 0xBD, 0xB9, 0x12, 0xF5, 0xF1,
        0x93, 0x8C, 0x25, 0x36, 0xA0, 0x3C, 0x27, 0xE5, 0xF3, 0x36, 0x75, 0x9F, 0x7E, 0xAA, 0xC4,
        0x0F, 0x25, 0x20, 0xE3, 0x86, 0xBD, 0x9A, 0xE7, 0xD4, 0x26, 0xA1, 0x07, 0xD1, 0xBE, 0x0C,
        0x02,
    ]
}

/// The JSON of the attestation test vector, as in the C++ test.
const ATTESTATION_JSON: &str = r#"{
  "authenticatorAttachment": "platform",
  "clientExtensionResults": {
    "cmtgKeys": [{
      "cmtgKey": "dGVzdCBjbXRnIGtleQ",
      "signature": "dGVzdCBjbXRnIHNpZ25hdHVyZQ"
    }],
    "credBlob": true,
    "credProps": { "rk": true },
    "hmacCreateSecret": true,
    "largeBlob": { "supported": true },
    "prf": {
      "enabled": true,
      "results": {
        "first": "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
        "second": "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE"
      }
    }
  },
  "id": "dGVzdCBpZA",
  "rawId": "dGVzdCBpZA",
  "response": {
    "attestationObject": "o2NmbXRkbm9uZWdhdHRTdG10oGhhdXRoRGF0YVikJr1yeL5GN2Hx-qGxCrTE-CZwJpxBDHJqH9bgWFXhm0ZdAAAAAAAAAAAAAAAAAAAAAAAAAAAAIAQnqQEo7oPQjy-pupOzL3-bqCFjsQklxGpULfOrnG6WpQECAyYgASFYIJZF8F3hN5jYY05Slr0X96-zXsT0Za1-ZXjoRO69uRL1Ilgg8ZOMJTagPCfl8zZ1n36qxA8lIOOGvZrn1CahB9G-DAI",
    "clientDataJSON": "dGVzdCBjbGllbnQgZGF0YSBqc29u",
    "transports": [ "usb", "unknowntransport" ],
    "authenticatorData": "Jr1yeL5GN2Hx-qGxCrTE-CZwJpxBDHJqH9bgWFXhm0ZdAAAAAAAAAAAAAAAAAAAAAAAAAAAAIAQnqQEo7oPQjy-pupOzL3-bqCFjsQklxGpULfOrnG6WpQECAyYgASFYIJZF8F3hN5jYY05Slr0X96-zXsT0Za1-ZXjoRO69uRL1Ilgg8ZOMJTagPCfl8zZ1n36qxA8lIOOGvZrn1CahB9G-DAI",
    "publicKeyAlgorithm": -7,
    "publicKey": "MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAElkXwXeE3mNhjTlKWvRf3r7NexPRlrX5leOhE7r25EvXxk4wlNqA8J-XzNnWffqrEDyUg44a9mufUJqEH0b4MAg"
  },
  "type": "public-key"
}"#;

fn parse_json(text: &str) -> Value {
    Value::from_json(text).expect("the test JSON parses")
}

#[test]
fn authenticator_attestation_response_from_value() {
    let value = parse_json(ATTESTATION_JSON);
    let response = make_credential_response_from_value(&TestKeyLibrary, &value)
        .unwrap_or_else(|error| panic!("{error}"));

    let expected_prf_first = vec![0u8; 32];
    let expected_prf_second = vec![1u8; 32];
    let expected = mojom::MakeCredentialAuthenticatorResponse {
        info: mojom::CommonCredentialInfo {
            id: "dGVzdCBpZA".to_string(),
            raw_id: bytes("test id"),
            client_data_json: bytes("test client data json"),
            authenticator_data: authenticator_data(),
        },
        authenticator_attachment: mojom::AuthenticatorAttachment::PLATFORM,
        attestation_object: attestation_object(),
        transports: vec![mojom::AuthenticatorTransport::USB],
        echo_hmac_create_secret: true,
        hmac_create_secret: true,
        echo_prf: true,
        prf: true,
        prf_results: Some(mojom::PRFValues {
            id: None,
            first: expected_prf_first,
            second: Some(expected_prf_second),
        }),
        echo_cred_blob: true,
        cred_blob: true,
        public_key_der: Some(public_key_der()),
        public_key_algo: -7,
        echo_cred_props: true,
        has_cred_props_rk: true,
        cred_props_rk: true,
        echo_large_blob: true,
        supports_large_blob: true,
        payment: None,
        cmtg_keys: Some(cmtg_keys()),
        echo_remote_client_data_json: false,
        replaced_credentials: None,
    };

    assert_eq!(response.cmtg_keys, expected.cmtg_keys);
    assert_eq!(response.info, expected.info);
    assert_eq!(
        response.authenticator_attachment,
        expected.authenticator_attachment
    );
    assert_eq!(response.attestation_object, expected.attestation_object);
    assert_eq!(response.transports, expected.transports);
    assert_eq!(
        response.echo_hmac_create_secret,
        expected.echo_hmac_create_secret
    );
    assert_eq!(response.hmac_create_secret, expected.hmac_create_secret);
    assert_eq!(response.echo_prf, expected.prf);
    let prf_results = response.prf_results.clone().expect("prf results");
    let expected_prf = expected.prf_results.clone().expect("expected prf results");
    assert_eq!(prf_results.first, expected_prf.first);
    assert_eq!(prf_results.second, expected_prf.second);
    assert_eq!(response.echo_cred_blob, expected.echo_cred_blob);
    assert_eq!(response.cred_blob, expected.cred_blob);
    assert_eq!(response.public_key_der, expected.public_key_der);
    assert_eq!(response.public_key_algo, expected.public_key_algo);
    assert_eq!(response.echo_cred_props, expected.echo_cred_props);
    assert_eq!(response.has_cred_props_rk, expected.has_cred_props_rk);
    assert_eq!(response.cred_props_rk, expected.cred_props_rk);
    assert_eq!(response.echo_large_blob, expected.echo_large_blob);
    assert_eq!(response.supports_large_blob, expected.supports_large_blob);
    // Produce a failure even if the list above is missing any fields.
    assert_eq!(response, expected);
}

#[test]
fn authenticator_attestation_response_omitted_public_key() {
    // COSE algorithm -1 is not typical and so the publicKey field can be omitted.
    let value = parse_json(
        r#"{
    "rawId":"Lnc6JGTv2WBS05AsZB6xdg",
    "authenticatorAttachment":"platform",
    "type":"public-key",
    "id":"Lnc6JGTv2WBS05AsZB6xdg",
    "response":{
      "clientDataJSON":"PGludmFsaWQ-",
      "attestationObject":"o2NmbXRkbm9uZWdhdHRTdG10oGhhdXRoRGF0YViUdKbqkhPJnC90siSSsyDPQCYqlMGpUKA5fyklC2CEHvBdAAAAAAAAAAAAAAAAAAAAAAAAAAAAEC53OiRk79lgUtOQLGQesXalAQIDICABIVggGzGid-lRsaFEuVdvIQ6BNDZVvRa7fwPcZIWjSD9LfsYiWCA8-TGiZ5izq8-c17pwPrYVq9kC0M9vzkO2TrZnMyUQyg",
      "transports":["internal", "hybrid"],
      "authenticatorData":"dKbqkhPJnC90siSSsyDPQCYqlMGpUKA5fyklC2CEHvBdAAAAAAAAAAAAAAAAAAAAAAAAAAAAEC53OiRk79lgUtOQLGQesXalAQIDICABIVggGzGid-lRsaFEuVdvIQ6BNDZVvRa7fwPcZIWjSD9LfsYiWCA8-TGiZ5izq8-c17pwPrYVq9kC0M9vzkO2TrZnMyUQyg",
      "publicKeyAlgorithm":-1},
      "clientExtensionResults":{"credProps":{"rk":true}}}"#,
    );

    let response = make_credential_response_from_value(&TestKeyLibrary, &value);
    assert!(response.is_ok(), "{response:?}");
}

#[test]
fn authenticator_attestation_response_compound_attestation() {
    // A "compound" attestation has an attestation statement that is a CBOR array
    // rather than a CBOR map. We previously didn't support this.
    // (crbug.com/332755827).
    let value = parse_json(
        r#"{
    "rawId":"Lnc6JGTv2WBS05AsZB6xdg",
    "authenticatorAttachment":"platform",
    "type":"public-key",
    "id":"Lnc6JGTv2WBS05AsZB6xdg",
    "response":{
      "clientDataJSON":"PGludmFsaWQ-",
      "attestationObject":"o2NmbXRkbm9uZWdhdHRTdG10oGhhdXRoRGF0YViUdKbqkhPJnC90siSSsyDPQCYqlMGpUKA5fyklC2CEHvBdAAAAAAAAAAAAAAAAAAAAAAAAAAAAEC53OiRk79lgUtOQLGQesXalAQIDICABIVggGzGid-lRsaFEuVdvIQ6BNDZVvRa7fwPcZIWjSD9LfsYiWCA8-TGiZ5izq8-c17pwPrYVq9kC0M9vzkO2TrZnMyUQyg",
      "transports":["internal"],
      "authenticatorData":"dKbqkhPJnC90siSSsyDPQCYqlMGpUKA5fyklC2CEHvBdAAAAAAAAAAAAAAAAAAAAAAAAAAAAEC53OiRk79lgUtOQLGQesXalAQIDICABIVggGzGid-lRsaFEuVdvIQ6BNDZVvRa7fwPcZIWjSD9LfsYiWCA8-TGiZ5izq8-c17pwPrYVq9kC0M9vzkO2TrZnMyUQyg",
      "publicKeyAlgorithm":-1},
      "clientExtensionResults":{"credProps":{"rk":true}}}"#,
    );

    let response = make_credential_response_from_value(&TestKeyLibrary, &value);
    assert!(response.is_ok(), "{response:?}");
}

#[test]
fn authenticator_assertion_response_from_value() {
    // The following values appear Base64URL-encoded in `json`.
    let authenticator_data = bytes("test authenticator data");
    let id = bytes("test id");
    let client_data_json = bytes("test client data json");
    let cred_blob = bytes("test cred blob");
    let large_blob = bytes("test large blob");
    let signature = bytes("test signature");
    let user_handle = bytes("test user handle");

    // Exercise every possible field in the result struct.
    let value = parse_json(
        r#"{
  "authenticatorAttachment": "cross-platform",
  "clientExtensionResults": {
    "appid": true,
    "cmtgKeys": [{
      "cmtgKey": "dGVzdCBjbXRnIGtleQ",
      "signature": "dGVzdCBjbXRnIHNpZ25hdHVyZQ"
    }],
    "crossDeviceFallbackUrl": true,
    "getCredBlob": "dGVzdCBjcmVkIGJsb2I",
    "largeBlob": {
      "blob": "dGVzdCBsYXJnZSBibG9i",
      "written": true
    },
    "prf": {
      "results": {
        "first": "mZ0wKXvFA3ule4G8-CezRxvoP4Bn9vuLZD0Ka80JTH0",
        "second": "zfLUaH8wtbWPmGOYySfBjNehFIvhUZQduKXlOH6c9EI"
      }
    }
  },
  "id": "dGVzdCBpZA",
  "rawId": "dGVzdCBpZA",
  "response": {
    "authenticatorData": "dGVzdCBhdXRoZW50aWNhdG9yIGRhdGE",
    "clientDataJSON": "dGVzdCBjbGllbnQgZGF0YSBqc29u",
    "signature": "dGVzdCBzaWduYXR1cmU",
    "userHandle": "dGVzdCB1c2VyIGhhbmRsZQ"
  },
  "type": "public-key"
}"#,
    );

    let response =
        get_assertion_response_from_value(&value).unwrap_or_else(|error| panic!("{error}"));

    let expected_info = mojom::CommonCredentialInfo {
        id: "dGVzdCBpZA".to_string(),
        raw_id: id,
        client_data_json,
        authenticator_data,
    };
    let expected_prf_first: [u8; 32] = [
        0x99, 0x9d, 0x30, 0x29, 0x7b, 0xc5, 0x03, 0x7b, 0xa5, 0x7b, 0x81, 0xbc, 0xf8, 0x27, 0xb3,
        0x47, 0x1b, 0xe8, 0x3f, 0x80, 0x67, 0xf6, 0xfb, 0x8b, 0x64, 0x3d, 0x0a, 0x6b, 0xcd, 0x09,
        0x4c, 0x7d,
    ];
    let expected_prf_second: [u8; 32] = [
        0xcd, 0xf2, 0xd4, 0x68, 0x7f, 0x30, 0xb5, 0xb5, 0x8f, 0x98, 0x63, 0x98, 0xc9, 0x27, 0xc1,
        0x8c, 0xd7, 0xa1, 0x14, 0x8b, 0xe1, 0x51, 0x94, 0x1d, 0xb8, 0xa5, 0xe5, 0x38, 0x7e, 0x9c,
        0xf4, 0x42,
    ];
    let expected_extensions = mojom::AuthenticationExtensionsClientOutputs {
        echo_appid_extension: true,
        appid_extension: true,
        echo_prf: true,
        prf_results: None,
        prf_not_evaluated: false,
        echo_large_blob: true,
        large_blob: Some(large_blob),
        echo_large_blob_written: true,
        large_blob_written: true,
        get_cred_blob: Some(cred_blob),
        payment: None,
        cmtg_keys: Some(cmtg_keys()),
        cross_device_fallback_url: Some(true),
        echo_remote_client_data_json: false,
    };

    assert_eq!(response.info, expected_info);
    assert_eq!(
        response.authenticator_attachment,
        mojom::AuthenticatorAttachment::CROSS_PLATFORM
    );
    assert_eq!(response.signature, signature);
    assert_eq!(response.user_handle, Some(user_handle));
    let extensions = &response.extensions;
    assert_eq!(
        extensions.echo_appid_extension,
        expected_extensions.echo_appid_extension
    );
    assert_eq!(
        extensions.appid_extension,
        expected_extensions.appid_extension
    );
    assert_eq!(extensions.echo_prf, expected_extensions.echo_prf);
    let prf_results = extensions.prf_results.as_ref().expect("prf results");
    assert_eq!(prf_results.first, expected_prf_first);
    assert_eq!(
        prf_results.second.as_deref(),
        Some(expected_prf_second.as_slice())
    );
    assert_eq!(
        extensions.prf_not_evaluated,
        expected_extensions.prf_not_evaluated
    );
    assert_eq!(
        extensions.echo_large_blob,
        expected_extensions.echo_large_blob
    );
    assert_eq!(extensions.large_blob, expected_extensions.large_blob);
    assert_eq!(
        extensions.echo_large_blob_written,
        expected_extensions.echo_large_blob_written
    );
    assert_eq!(
        extensions.large_blob_written,
        expected_extensions.large_blob_written
    );
    assert_eq!(extensions.get_cred_blob, expected_extensions.get_cred_blob);
    assert_eq!(extensions.cmtg_keys, expected_extensions.cmtg_keys);
    assert_eq!(
        extensions.cross_device_fallback_url,
        expected_extensions.cross_device_fallback_url
    );
}

#[test]
fn authenticator_assertion_response_optional_fields() {
    let json_with_null = parse_json(
        r#"{
  "authenticatorAttachment": null,
  "clientExtensionResults": {
    "appid": true,
    "getCredBlob": "dGVzdCBjcmVkIGJsb2I",
    "largeBlob": {
      "blob": "dGVzdCBsYXJnZSBibG9i",
      "written": true
    }
  },
  "id": "dGVzdCBpZA",
  "rawId": "dGVzdCBpZA",
  "response": {
    "authenticatorData": "dGVzdCBhdXRoZW50aWNhdG9yIGRhdGE",
    "clientDataJSON": "dGVzdCBjbGllbnQgZGF0YSBqc29u",
    "signature": "dGVzdCBzaWduYXR1cmU",
    "userHandle": null
  },
  "type": "public-key"
}"#,
    );

    {
        // Should fail because of null authenticatorAttachment.
        let response = get_assertion_response_from_value(&json_with_null);
        assert!(response.is_err());
    }

    {
        // Should still fail because `userHandle` is null.
        let mut json = json_with_null.clone();
        let dict = json.as_dict_mut().expect("a dict");
        assert!(dict.remove("authenticatorAttachment").is_some());
        let response = get_assertion_response_from_value(&json);
        assert!(response.is_err());
    }

    {
        // But omitting both is valid.
        let mut json = json_with_null.clone();
        let dict = json.as_dict_mut().expect("a dict");
        assert!(dict.remove("authenticatorAttachment").is_some());
        let Some(Value::Dict(response_dict)) = dict.get_mut("response") else {
            panic!("response is a dict");
        };
        assert!(response_dict.remove("userHandle").is_some());
        let response =
            get_assertion_response_from_value(&json).unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(
            response.authenticator_attachment,
            mojom::AuthenticatorAttachment::NO_PREFERENCE
        );
        assert_eq!(response.user_handle, None);
    }
}

#[test]
fn public_key_credential_report_options_to_value() {
    {
        // CurrentUserDetails
        let options = mojom::PublicKeyCredentialReportOptions {
            relying_party_id: RP_ID.to_string(),
            unknown_credential_id: None,
            all_accepted_credentials: None,
            current_user_details: Some(mojom::CurrentUserDetailsOptions {
                user_id: user_id(),
                name: USER_NAME.to_string(),
                display_name: USER_DISPLAY_NAME.to_string(),
            }),
        };
        let value = report_options_to_value(&options).expect("an option is set");
        assert_eq!(
            json(&value),
            r#"{"displayName":"Example User","name":"user@example.test","rpId":"example.test","userId":"dGVzdCB1c2VyIGlk"}"#
        );
    }
    {
        // AllAcceptedCredentials
        let options = mojom::PublicKeyCredentialReportOptions {
            relying_party_id: RP_ID.to_string(),
            unknown_credential_id: None,
            all_accepted_credentials: Some(mojom::AllAcceptedCredentialsOptions {
                user_id: user_id(),
                all_accepted_credentials_ids: vec![user_id()],
            }),
            current_user_details: None,
        };
        let value = report_options_to_value(&options).expect("an option is set");
        assert_eq!(
            json(&value),
            r#"{"allAcceptedCredentialIds":["dGVzdCB1c2VyIGlk"],"rpId":"example.test","userId":"dGVzdCB1c2VyIGlk"}"#
        );
    }
    {
        // UnknownCredentialId
        let options = mojom::PublicKeyCredentialReportOptions {
            relying_party_id: RP_ID.to_string(),
            unknown_credential_id: Some(user_id()),
            all_accepted_credentials: None,
            current_user_details: None,
        };
        let value = report_options_to_value(&options).expect("an option is set");
        assert_eq!(
            json(&value),
            r#"{"credentialId":"dGVzdCB1c2VyIGlk","rpId":"example.test"}"#
        );
    }
}
