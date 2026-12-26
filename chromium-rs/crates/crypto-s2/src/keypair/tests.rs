// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the key type tests of `crypto/keypair_unittest.cc`.
//!
//! These tests use [`FakeKeyLibrary`], which reports the key types and curves
//! that it generates. They check the predicates of this crate.

use super::*;
use crate::test_support::FakeKeyLibrary;
use crypto_s1::subtle_passkey::SubtlePassKey;

#[test]
fn private_key_predicates() {
    let lib = FakeKeyLibrary;
    assert!(PrivateKey::generate_rsa_2048(&lib).is_rsa(&lib));
    let p256 = PrivateKey::generate_ec_p256(&lib);
    assert!(p256.is_ec(&lib) && p256.is_ec_p256(&lib));
    let p384 = PrivateKey::generate_ec_p384(&lib);
    assert!(p384.is_ec(&lib) && p384.is_ec_p384(&lib));
    assert!(PrivateKey::generate_ed25519(&lib).is_ed25519(&lib));
    assert!(PrivateKey::generate_x25519(&lib).is_x25519(&lib));
    assert!(PrivateKey::generate_mldsa44(&lib).is_mldsa44(&lib));
    assert!(PrivateKey::generate_mldsa65(&lib).is_mldsa65(&lib));
    assert!(PrivateKey::generate_mldsa87(&lib).is_mldsa87(&lib));
    assert!(PrivateKey::generate_mlkem768(&lib).is_mlkem768(&lib));
}

#[test]
fn public_key_predicates() {
    let lib = FakeKeyLibrary;
    let p256 = PublicKey::from_private_key(&lib, &PrivateKey::generate_ec_p256(&lib));
    assert!(p256.is_ec(&lib) && p256.is_ec_p256(&lib));
    let p384 = PublicKey::from_private_key(&lib, &PrivateKey::generate_ec_p384(&lib));
    assert!(p384.is_ec(&lib) && p384.is_ec_p384(&lib));
    assert!(
        PublicKey::from_private_key(&lib, &PrivateKey::generate_ed25519(&lib)).is_ed25519(&lib)
    );
    assert!(PublicKey::from_private_key(&lib, &PrivateKey::generate_x25519(&lib)).is_x25519(&lib));
    assert!(
        PublicKey::from_private_key(&lib, &PrivateKey::generate_mldsa44(&lib)).is_mldsa44(&lib)
    );
    assert!(
        PublicKey::from_private_key(&lib, &PrivateKey::generate_mldsa65(&lib)).is_mldsa65(&lib)
    );
    assert!(
        PublicKey::from_private_key(&lib, &PrivateKey::generate_mldsa87(&lib)).is_mldsa87(&lib)
    );
    assert!(
        PublicKey::from_private_key(&lib, &PrivateKey::generate_mlkem768(&lib)).is_mlkem768(&lib)
    );
}

#[test]
fn x962_uncompressed_form() {
    let lib = FakeKeyLibrary;
    // It should be possible to convert EC keys on various curves into
    // uncompressed forms.
    let p256 = PrivateKey::generate_ec_p256(&lib).to_uncompressed_x962_point(&lib);
    assert_eq!(p256.len(), 32 * 2 + 1);
    let p384 = PrivateKey::generate_ec_p384(&lib).to_uncompressed_x962_point(&lib);
    assert_eq!(p384.len(), 48 * 2 + 1);
}

#[test]
fn import_uncompressed() {
    let lib = FakeKeyLibrary;
    {
        let p256_priv = PrivateKey::generate_ec_p256(&lib);
        let p256_pub = PublicKey::from_private_key(&lib, &p256_priv);
        let p256_import =
            PublicKey::from_ec_p256_point(&lib, &p256_priv.to_uncompressed_x962_point(&lib))
                .expect("P-256 uncompressed point");
        assert_eq!(
            p256_pub.to_subject_public_key_info(&lib),
            p256_import.to_subject_public_key_info(&lib)
        );
    }

    {
        let p384_priv = PrivateKey::generate_ec_p384(&lib);
        let p384_pub = PublicKey::from_private_key(&lib, &p384_priv);
        let p384_import =
            PublicKey::from_ec_p384_point(&lib, &p384_priv.to_uncompressed_x962_point(&lib))
                .expect("P-384 uncompressed point");
        assert_eq!(
            p384_pub.to_subject_public_key_info(&lib),
            p384_import.to_subject_public_key_info(&lib)
        );
    }

    {
        let raw_p521 = lib.generate(Algorithm::EcP521).expect("P-521 key");
        let p521_priv = PrivateKey::from_evp_pkey(raw_p521, SubtlePassKey::for_testing());
        assert!(p521_priv.is_ec(&lib) && p521_priv.is_ec_p521(&lib));
        let p521_pub = PublicKey::from_private_key(&lib, &p521_priv);
        let uncompressed = p521_priv.to_uncompressed_x962_point(&lib);
        assert_eq!(uncompressed.len(), 66 * 2 + 1);
        let p521_import =
            PublicKey::from_ec_p521_point(&lib, &uncompressed).expect("P-521 uncompressed point");
        assert!(p521_import.is_ec(&lib) && p521_import.is_ec_p521(&lib));
        assert_eq!(
            p521_pub.to_subject_public_key_info(&lib),
            p521_import.to_subject_public_key_info(&lib)
        );
        // A P-256 point has the wrong length for P-521, so it is rejected.
        assert!(PublicKey::from_ec_p521_point(
            &lib,
            &PrivateKey::generate_ec_p256(&lib).to_uncompressed_x962_point(&lib)
        )
        .is_none());
    }
}

#[test]
fn is_rsa2048_or_greater() {
    let lib = FakeKeyLibrary;
    // The fixed keys of crypto/test_support are not used here, see lib.rs.
    assert!(PrivateKey::generate_rsa_2048(&lib).is_rsa2048_or_greater(&lib));
    assert!(!PrivateKey::generate_ec_p256(&lib).is_rsa2048_or_greater(&lib));
    assert!(!PrivateKey::generate_ed25519(&lib).is_rsa2048_or_greater(&lib));
    assert!(!PrivateKey::generate_mldsa44(&lib).is_rsa2048_or_greater(&lib));

    assert!(
        !PublicKey::from_private_key(&lib, &PrivateKey::generate_ec_p256(&lib))
            .is_rsa2048_or_greater(&lib)
    );
    assert!(
        !PublicKey::from_private_key(&lib, &PrivateKey::generate_ed25519(&lib))
            .is_rsa2048_or_greater(&lib)
    );
    assert!(
        !PublicKey::from_private_key(&lib, &PrivateKey::generate_mldsa44(&lib))
            .is_rsa2048_or_greater(&lib)
    );

    let exponent = [0x01, 0x00, 0x01];
    let mut modulus_2048 = vec![0x81u8; 256];
    modulus_2048[0] = 0x80;
    let key_2048 = PublicKey::from_rsa_public_key_components(&lib, &modulus_2048, &exponent)
        .expect("2048-bit modulus");
    assert!(key_2048.is_rsa2048_or_greater(&lib));

    let mut modulus_2047 = vec![0x81u8; 256];
    modulus_2047[0] = 0x7f;
    let key_2047 = PublicKey::from_rsa_public_key_components(&lib, &modulus_2047, &exponent)
        .expect("2047-bit modulus");
    assert!(!key_2047.is_rsa2048_or_greater(&lib));

    let modulus_1024 = vec![0x81u8; 128];
    let key_1024 = PublicKey::from_rsa_public_key_components(&lib, &modulus_1024, &exponent)
        .expect("1024-bit modulus");
    assert!(!key_1024.is_rsa2048_or_greater(&lib));
}
