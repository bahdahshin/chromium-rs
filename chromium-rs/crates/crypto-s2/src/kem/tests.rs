// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the tests of `crypto/kem_unittest.cc` that do not need ML-KEM's own
//! arithmetic.
//!
//! The tests use [`FakeKeyLibrary`], whose KEM is a stand-in: it hides each new
//! secret in the ciphertext. It checks the sizes and the key types this crate
//! checks, and the round trip through the crate's code.

use super::*;
use crate::keypair::{PrivateKey, PublicKey};
use crate::test_support::FakeKeyLibrary;
use std::panic::catch_unwind;

#[test]
fn mlkem768_round_trip() {
    let lib = FakeKeyLibrary;
    let privkey = PrivateKey::generate_mlkem768(&lib);
    let pubkey = PublicKey::from_private_key(&lib, &privkey);
    let encap = encapsulate(&lib, Kem::Mlkem768, &pubkey);
    assert_eq!(encap.ciphertext.len(), 1088);
    assert_eq!(encap.secret.len(), 32);
    let decap = decapsulate(&lib, Kem::Mlkem768, &privkey, &encap.ciphertext);
    assert_eq!(decap.as_ref(), Some(&encap.secret));
}

#[test]
fn mlkem768_multiple_encapsulations() {
    let lib = FakeKeyLibrary;
    let privkey = PrivateKey::generate_mlkem768(&lib);
    let pubkey = PublicKey::from_private_key(&lib, &privkey);
    let encap1 = encapsulate(&lib, Kem::Mlkem768, &pubkey);
    let encap2 = encapsulate(&lib, Kem::Mlkem768, &pubkey);
    assert_ne!(encap1.ciphertext, encap2.ciphertext);
    assert_ne!(encap1.secret, encap2.secret);
    let decap1 = decapsulate(&lib, Kem::Mlkem768, &privkey, &encap1.ciphertext);
    let decap2 = decapsulate(&lib, Kem::Mlkem768, &privkey, &encap2.ciphertext);
    assert_eq!(decap1.as_ref(), Some(&encap1.secret));
    assert_eq!(decap2.as_ref(), Some(&encap2.secret));
}

#[test]
fn mlkem768_invalid_ciphertext_length() {
    let lib = FakeKeyLibrary;
    let privkey = PrivateKey::generate_mlkem768(&lib);
    let pubkey = PublicKey::from_private_key(&lib, &privkey);
    let encap = encapsulate(&lib, Kem::Mlkem768, &pubkey);
    // Empty ciphertext.
    assert_eq!(decapsulate(&lib, Kem::Mlkem768, &privkey, &[]), None);
    // 1 byte too short.
    let mut short_ciphertext = encap.ciphertext.clone();
    short_ciphertext.pop();
    assert_eq!(
        decapsulate(&lib, Kem::Mlkem768, &privkey, &short_ciphertext),
        None
    );
    // 1 byte too long.
    let mut long_ciphertext = encap.ciphertext.clone();
    long_ciphertext.push(0x00);
    assert_eq!(
        decapsulate(&lib, Kem::Mlkem768, &privkey, &long_ciphertext),
        None
    );
}

#[test]
fn wrong_key_type_death() {
    let lib = FakeKeyLibrary;
    let ec_priv = PrivateKey::generate_ec_p256(&lib);
    let ec_pub = PublicKey::from_private_key(&lib, &ec_priv);

    let mlkem_priv = PrivateKey::generate_mlkem768(&lib);
    let mlkem_pub = PublicKey::from_private_key(&lib, &mlkem_priv);

    let encap = encapsulate(&lib, Kem::Mlkem768, &mlkem_pub);

    assert!(catch_unwind(|| encapsulate(&lib, Kem::Mlkem768, &ec_pub)).is_err());
    assert!(
        catch_unwind(|| decapsulate(&lib, Kem::Mlkem768, &ec_priv, &encap.ciphertext)).is_err()
    );
}
