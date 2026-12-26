// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `crypto/kem.h` and `crypto/kem.cc`: key encapsulation, which matches the
//! RFC 9629 KEM interface. Keys are made with [`crate::keypair`].

use crate::check_bool;
use crate::keypair::{KeyLibrary, PrivateKey, PublicKey};

/// `crypto::kem::Kem`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kem {
    /// `kMlkem768`.
    Mlkem768,
}

/// `crypto::kem::EncapResult`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EncapResult {
    pub ciphertext: Vec<u8>,
    pub secret: Vec<u8>,
}

/// `KemToEvpKem`. The library takes the [`Kem`] directly, so this is the identity.
#[must_use]
pub fn kem_to_evp_kem(mech: Kem) -> Kem {
    match mech {
        Kem::Mlkem768 => Kem::Mlkem768,
    }
}

/// `CanUsePrivateKeyForKem`.
fn can_use_private_key_for_kem<L: KeyLibrary>(
    lib: &L,
    mech: Kem,
    privkey: &PrivateKey<L::Key>,
) -> bool {
    match mech {
        Kem::Mlkem768 => privkey.is_mlkem768(lib),
    }
}

/// `CanUsePublicKeyForKem`.
fn can_use_public_key_for_kem<L: KeyLibrary>(
    lib: &L,
    mech: Kem,
    pubkey: &PublicKey<L::Key>,
) -> bool {
    match mech {
        Kem::Mlkem768 => pubkey.is_mlkem768(lib),
    }
}

/// `crypto::kem::Decapsulate`. Returns the shared secret, or `None` if
/// decapsulation fails. For some KEMs a non-`None` secret can still be wrong.
///
/// # Panics
///
/// Panics if `privkey` is not a key for `mech`.
pub fn decapsulate<L: KeyLibrary>(
    lib: &L,
    mech: Kem,
    privkey: &PrivateKey<L::Key>,
    ciphertext: &[u8],
) -> Option<Vec<u8>> {
    assert!(
        can_use_private_key_for_kem(lib, mech, privkey),
        "CHECK(CanUsePrivateKeyForKem) failed"
    );
    let kem = kem_to_evp_kem(mech);
    let mut secret = vec![0; lib.kem_secret_len(kem)];
    if !lib.kem_decapsulate(kem, privkey.key(), ciphertext, &mut secret) {
        return None;
    }
    Some(secret)
}

/// `crypto::kem::Encapsulate`. Makes a new random shared secret and the
/// ciphertext that carries it to the recipient.
///
/// # Panics
///
/// Panics if `pubkey` is not a key for `mech`, or if the library fails.
pub fn encapsulate<L: KeyLibrary>(lib: &L, mech: Kem, pubkey: &PublicKey<L::Key>) -> EncapResult {
    assert!(
        can_use_public_key_for_kem(lib, mech, pubkey),
        "CHECK(CanUsePublicKeyForKem) failed"
    );
    let kem = kem_to_evp_kem(mech);
    let mut result = EncapResult {
        ciphertext: vec![0; lib.kem_ciphertext_len(kem)],
        secret: vec![0; lib.kem_secret_len(kem)],
    };
    check_bool(
        lib.kem_encapsulate(
            kem,
            pubkey.key(),
            &mut result.ciphertext,
            &mut result.secret,
        ),
        "EVP_KEM_encap",
    );
    result
}

#[cfg(test)]
mod tests;
