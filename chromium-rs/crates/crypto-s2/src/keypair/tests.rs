// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the key type tests of `crypto/keypair_unittest.cc`.
//!
//! These tests use [`FakeKeyLibrary`], which reports the key types and curves
//! that it generates. They check the predicates of this crate.

use super::*;
use crate::test_support::FakeKeyLibrary;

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
