// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `unexportable_keys::UnexportableSigningKeyId` and
//! `UnexportableAttestationKeyId`, from
//! `components/unexportable_keys/unexportable_key_id.h`.
//!
//! Both types are the ones generated from the Mojo definition. The C++
//! attestation id is a subclass of the signing id, so the conversion is a
//! function here: the orphan rule does not allow `From` between two types
//! from another crate.
//!
//! The C++ default constructor makes a new random token, which is never null.
//! The Rust `Default` gives the null token, as the Mojo type does. Use
//! [`new_signing_key_id`] and [`new_attestation_key_id`] for the C++ behaviour.

use chromium_base::token::{Random, UnguessableToken};
use chromium_mojom::mojo::public::mojom::base::unguessable_token::UnguessableToken as MojoToken;

pub use chromium_mojom::components::unexportable_keys::mojom::unexportable_key_service::{
    UnexportableAttestationKeyId, UnexportableSigningKeyId,
};

/// Converts a signing key id to an attestation key id, as the C++ explicit
/// constructor does.
pub fn attestation_key_id_from(key_id: UnexportableSigningKeyId) -> UnexportableAttestationKeyId {
    UnexportableAttestationKeyId {
        key_id: key_id.key_id,
    }
}

/// A new random signing key id, as `UnexportableSigningKeyId()` makes in C++.
pub fn new_signing_key_id(random: &dyn Random) -> UnexportableSigningKeyId {
    UnexportableSigningKeyId {
        key_id: new_token(random),
    }
}

/// A new random attestation key id, as `UnexportableAttestationKeyId()` makes
/// in C++.
pub fn new_attestation_key_id(random: &dyn Random) -> UnexportableAttestationKeyId {
    UnexportableAttestationKeyId {
        key_id: new_token(random),
    }
}

/// A new token that is never null, as `base::UnguessableToken::Create()`.
fn new_token(random: &dyn Random) -> MojoToken {
    let token = UnguessableToken::create(random).token();
    MojoToken {
        high: token.high,
        low: token.low,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A generator that counts up, so every token it makes is new and not null.
    struct Counting(Cell<u64>);

    impl Random for Counting {
        fn next_u64(&self) -> u64 {
            let next = self.0.get() + 1;
            self.0.set(next);
            next
        }
    }

    #[test]
    fn signing_key_id_default_constructor() {
        // C++: EXPECT_FALSE(signing_key_id.value().is_empty()).
        let random = Counting(Cell::new(0));
        let signing_key_id = new_signing_key_id(&random);
        assert_ne!(MojoToken::default(), signing_key_id.key_id);
    }

    #[test]
    fn attestation_key_id_default_constructor() {
        // C++: EXPECT_FALSE(attestation_key_id.value().is_empty()).
        let random = Counting(Cell::new(0));
        let attestation_key_id = new_attestation_key_id(&random);
        assert_ne!(MojoToken::default(), attestation_key_id.key_id);
    }

    #[test]
    fn explicit_conversion_from_base() {
        // Rust has no implicit conversions, so the only conversion is the
        // explicit `attestation_key_id_from`.
        let random = Counting(Cell::new(0));
        let base_id = new_signing_key_id(&random);
        let derived_id = attestation_key_id_from(base_id.clone());
        assert_eq!(derived_id.key_id, base_id.key_id);
    }

    #[test]
    fn inequality_of_different_keys() {
        // C++: two default-constructed keys are random, so they differ.
        let random = Counting(Cell::new(0));
        let signing_key_id = new_signing_key_id(&random);
        let attestation_key_id = new_attestation_key_id(&random);
        assert_ne!(signing_key_id.key_id, attestation_key_id.key_id);
    }

    #[test]
    fn equality_of_same_keys() {
        let random = Counting(Cell::new(0));
        let base_id = new_signing_key_id(&random);
        let signing_key_id = base_id.clone();
        let attestation_key_id = attestation_key_id_from(base_id);
        assert_eq!(signing_key_id.key_id, attestation_key_id.key_id);
    }

    #[test]
    fn hash_map_integration() {
        // The Mojo key id is `Ord` but not `Hash`, so a `BTreeMap` is used.
        use std::collections::BTreeMap;
        let random = Counting(Cell::new(0));
        let base_id = new_signing_key_id(&random);
        let signing_key_id = base_id.clone();
        let attestation_key_id = attestation_key_id_from(base_id);
        let mut map: BTreeMap<UnexportableSigningKeyId, i32> = BTreeMap::new();
        map.insert(signing_key_id.clone(), 1);
        // Both wrap the same base value, so they are the same key.
        map.insert(
            UnexportableSigningKeyId {
                key_id: attestation_key_id.key_id,
            },
            2,
        );
        assert_eq!(1, map.len());
        assert_eq!(Some(&2), map.get(&signing_key_id));
    }
}
