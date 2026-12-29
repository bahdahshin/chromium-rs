// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

use super::*;
use components_autofill_s13::base32::RustEncodePolicy;
use components_autofill_s7::ecdsa_p256_public_key::EcP256PointLibrary;

/// RFC 4648 base32, the encoder of `base32.rs`, which is not in the source tree.
/// It stands in for the Rust encoder in these tests only.
struct Rfc4648;

const ALPHABET: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

impl Base32Rs for Rfc4648 {
    fn base32_encode(&self, input: &[u8], policy: RustEncodePolicy, out: &mut String) {
        let mut buffer: u32 = 0;
        let mut bits = 0;
        let mut written = 0;
        for &byte in input {
            buffer = (buffer << 8) | u32::from(byte);
            bits += 8;
            while bits >= 5 {
                bits -= 5;
                out.push(char::from(ALPHABET[((buffer >> bits) & 31) as usize]));
                written += 1;
            }
        }
        if bits > 0 {
            out.push(char::from(ALPHABET[((buffer << (5 - bits)) & 31) as usize]));
            written += 1;
        }
        if policy == RustEncodePolicy::IncludePadding {
            while written % 8 != 0 {
                out.push('=');
                written += 1;
            }
        }
    }

    fn base32_decode(&self, input: &[u8], out: &mut Vec<u8>) -> bool {
        let mut buffer: u32 = 0;
        let mut bits = 0;
        for &c in input {
            let Some(value) = ALPHABET.iter().position(|&a| a == c) else {
                return false;
            };
            buffer = (buffer << 5) | value as u32;
            bits += 5;
            if bits >= 8 {
                bits -= 8;
                out.push(((buffer >> bits) & 0xff) as u8);
            }
        }
        true
    }
}

/// Accepts any point with a compressed prefix. The real check needs the EC
/// library, so this stands in for it.
struct PrefixOnlyPointLibrary;

impl EcP256PointLibrary for PrefixOnlyPointLibrary {
    fn from_ec_p256_point(&self, bytes: &[u8]) -> bool {
        bytes.len() == EcdsaP256PublicKey::LENGTH && (bytes[0] == 2 || bytes[0] == 3)
    }
}

const ED25519_PUBLIC_KEY_BYTES: [u8; 32] = [
    0x01, 0x23, 0x43, 0x43, 0x33, 0x42, 0x7A, 0x14, 0x42, 0x14, 0xa2, 0xb6, 0xc2, 0xd9, 0xf2, 0x02,
    0x03, 0x42, 0x18, 0x10, 0x12, 0x26, 0x62, 0x88, 0xf6, 0xa3, 0xa5, 0x47, 0x14, 0x69, 0x00, 0x73,
];
const ED25519_SIGNED_WEB_BUNDLE_ID: &str =
    "aerugqztij5biqquuk3mfwpsaibuegaqcitgfchwuosuofdjabzqaaic";
const PROXY_MODE_BYTES: [u8; 32] = [
    0x02, 0x23, 0x43, 0x43, 0x33, 0x42, 0x7a, 0x14, 0x42, 0x14, 0xa2, 0xb6, 0xc2, 0xd9, 0xf2, 0x02,
    0x03, 0x42, 0x18, 0x10, 0x12, 0x26, 0x62, 0x88, 0xf6, 0xa3, 0xa5, 0x47, 0x14, 0x69, 0x00, 0x73,
];
const PROXY_MODE_SIGNED_WEB_BUNDLE_ID: &str =
    "airugqztij5biqquuk3mfwpsaibuegaqcitgfchwuosuofdjabzqaaac";
const ECDSA_P256_PUBLIC_KEY_BYTES: [u8; 33] = [
    0x03, 0x42, 0x06, 0xc0, 0x35, 0xe5, 0x87, 0x9f, 0xdd, 0x31, 0x51, 0x95, 0x44, 0xfd, 0x8d, 0x6c,
    0x1b, 0xe9, 0x99, 0x11, 0xe8, 0x40, 0x5b, 0xae, 0x6a, 0x36, 0x1b, 0xf5, 0x17, 0x12, 0xa1, 0x17,
    0xe3,
];
const ECDSA_P256_SIGNED_WEB_BUNDLE_ID: &str =
    "anbanqbv4wdz7xjrkgkuj7mnnqn6tgir5bafxltkgyn7kfysuel6gaacai";

#[test]
fn parse_valid_ids() {
    let cases = [
        (PROXY_MODE_SIGNED_WEB_BUNDLE_ID, Type::ProxyMode),
        (ED25519_SIGNED_WEB_BUNDLE_ID, Type::Ed25519PublicKey),
        (ECDSA_P256_SIGNED_WEB_BUNDLE_ID, Type::EcdsaP256PublicKey),
    ];
    for (raw_id, expected_type) in cases {
        let Ok(id) = SignedWebBundleId::create(&Rfc4648, raw_id) else {
            panic!("{raw_id} should parse");
        };
        assert_eq!(id.type_(), expected_type);
    }
}

#[test]
fn parse_invalid_ids() {
    let cases = [
        ("emptyKey", ""),
        (
            "oneCharacterShort",
            "erugqztij5biqquuk3mfwpsaibuegaqcitgfchwuosuofdjabzqaaic",
        ),
        (
            "invalidSuffix",
            "aerugqztij5biqquuk3mfwpsaibuegaqcitgfchwuosuofdjabzqaayc",
        ),
        (
            "usesPadding",
            "aerugqztij5biqquuk3mfwpsaibuegaqcitgfchwuosuofdj74aagaa=",
        ),
        (
            "validKeyButInUppercase",
            "AERUGQZTIJ5BIQQUUK3MFWPSAIBUEGAQCITGFCHWUOSUOFDJABZQAAIC",
        ),
        (
            "invalidCharacter9",
            "9erugqztij5biqquuk3mfwpsaibuegaqcitgfchwuosuofdjabzqaaac",
        ),
    ];
    for (name, raw_id) in cases {
        assert!(
            SignedWebBundleId::create(&Rfc4648, raw_id).is_err(),
            "{name} should not parse"
        );
    }
}

#[test]
fn comparators() {
    let a1 = SignedWebBundleId::create(
        &Rfc4648,
        "aerugqztij5biqquuk3mfwpsaibuegaqcitgfchwuosuofdjabzqaaac",
    );
    let a2 = a1.clone();
    let b = SignedWebBundleId::create(
        &Rfc4648,
        "berugqztij5biqquuk3mfwpsaibuegaqcitgfchwuosuofdjabzqaaac",
    );
    let (Ok(a1), Ok(a2), Ok(b)) = (a1, a2, b) else {
        panic!("the test IDs should parse");
    };
    assert!(a1 == a1);
    assert!(a1 == a2);
    assert!(a1 != b);
    assert!(a1 < b);
    assert!(!(b < a2));
}

#[test]
fn create_for_ed25519_public_key() {
    let Ok(public_key) = Ed25519PublicKey::create(&ED25519_PUBLIC_KEY_BYTES) else {
        panic!("the key has 32 bytes");
    };
    let id = SignedWebBundleId::create_for_ed25519_public_key(&Rfc4648, &public_key);
    assert_eq!(id.type_(), Type::Ed25519PublicKey);
    assert_eq!(id.id(), ED25519_SIGNED_WEB_BUNDLE_ID);
}

#[test]
fn create_for_ecdsa_p256_public_key() {
    let Ok(public_key) =
        EcdsaP256PublicKey::create(&PrefixOnlyPointLibrary, &ECDSA_P256_PUBLIC_KEY_BYTES)
    else {
        panic!("the key is a valid point");
    };
    let id = SignedWebBundleId::create_for_ecdsa_p256_public_key(&Rfc4648, &public_key);
    assert_eq!(id.type_(), Type::EcdsaP256PublicKey);
    assert_eq!(id.id(), ECDSA_P256_SIGNED_WEB_BUNDLE_ID);
}

#[test]
fn create_for_proxy_mode() {
    let id = SignedWebBundleId::create_for_proxy_mode(&Rfc4648, &PROXY_MODE_BYTES);
    assert_eq!(id.type_(), Type::ProxyMode);
    assert_eq!(id.id(), PROXY_MODE_SIGNED_WEB_BUNDLE_ID);
    assert!(id.is_for_proxy_mode());
}

struct FixedRandom;

impl SecureRandom for FixedRandom {
    fn fill(&self, out: &mut [u8]) {
        for (i, byte) in out.iter_mut().enumerate() {
            *byte = i as u8;
        }
    }
}

#[test]
fn create_random_for_proxy_mode() {
    let id = SignedWebBundleId::create_random_for_proxy_mode(&FixedRandom, &Rfc4648);
    assert_eq!(id.type_(), Type::ProxyMode);
    let mut expected = [0u8; 32];
    FixedRandom.fill(&mut expected);
    let expected_id = SignedWebBundleId::create_for_proxy_mode(&Rfc4648, &expected);
    assert_eq!(id, expected_id);
}
