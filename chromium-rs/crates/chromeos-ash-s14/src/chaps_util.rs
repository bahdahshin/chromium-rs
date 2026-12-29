// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/chaps_util/chaps_util.h` and
//! `chaps_util.cc`.

use std::rc::Rc;

/// `chromeos::ChapsUtil`: operations on the chapsd daemon that work with NSS.
///
/// The NSS types of the C++ signature are associated types here, because NSS
/// is not in any crate: `Slot` is `PK11SlotInfo`, and `PublicKey` and
/// `PrivateKey` are `crypto::ScopedSECKEYPublicKey` and
/// `crypto::ScopedSECKEYPrivateKey`. The caller picks them.
pub trait ChapsUtil {
    /// `PK11SlotInfo`. The C++ pointer is passed by reference.
    type Slot: ?Sized;
    /// The output of `crypto::ScopedSECKEYPublicKey`.
    type PublicKey;
    /// The output of `crypto::ScopedSECKEYPrivateKey`.
    type PrivateKey;

    /// `ChapsUtil::GenerateSoftwareBackedRSAKey`.
    ///
    /// Generates a new software-backed RSA key pair of size `num_bits` in
    /// `slot`. Returns `true` on success and `false` on failure. The generated
    /// key has a CKA_ID on both the public and private key objects, which lets
    /// NSS work with it.
    ///
    /// This is an expensive, blocking operation, and it may run only on a
    /// worker thread.
    fn generate_software_backed_rsa_key(
        &self,
        slot: &Self::Slot,
        num_bits: u16,
        out_public_key: &mut Self::PublicKey,
        out_private_key: &mut Self::PrivateKey,
    ) -> bool;
}

/// `ChapsUtil::FactoryCallback`: a repeating callback that makes a `ChapsUtil`.
pub type FactoryCallback<T> = Rc<dyn Fn() -> T>;

/// The factory that `ChapsUtil::Create` uses, as a value that the caller owns.
///
/// The C++ keeps the factory in a process-wide static. Here the caller holds it,
/// so that each test or each owner has its own factory, and no global state is
/// shared between threads. `T` is the boxed `ChapsUtil` that is returned, for
/// example `Box<dyn ChapsUtil<Slot = ..., PublicKey = ..., PrivateKey = ...>>`.
pub struct ChapsUtilFactory<T> {
    factory: Option<FactoryCallback<T>>,
}

impl<T> Default for ChapsUtilFactory<T> {
    fn default() -> Self {
        Self { factory: None }
    }
}

impl<T> ChapsUtilFactory<T> {
    /// Creates a factory with no override, as `GetFactoryCallback()` is null at
    /// the start of the C++ process.
    pub fn new() -> Self {
        Self::default()
    }

    /// `ChapsUtil::SetFactoryForTesting`.
    ///
    /// The C++ DCHECKs that a non-null factory is set only while no other
    /// override is set. The caller resets the factory by passing `None`.
    pub fn set_factory_for_testing(&mut self, factory: Option<FactoryCallback<T>>) {
        debug_assert!(
            factory.is_none() || self.factory.is_none(),
            "a non-null factory is set while another overriding factory is set"
        );
        self.factory = factory;
    }

    /// `ChapsUtil::Create`.
    ///
    /// Returns the result of the override if one is set. Otherwise it returns
    /// `default_implementation()`. The C++ default is `ChapsUtilImpl`, which is in
    /// `chaps_util_impl.h`. That header is in no crate, so the caller supplies it.
    pub fn create(&self, default_implementation: impl FnOnce() -> T) -> T {
        match &self.factory {
            Some(factory) => factory(),
            None => default_implementation(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn create_uses_default_without_factory() {
        let factory: ChapsUtilFactory<u32> = ChapsUtilFactory::new();
        assert_eq!(factory.create(|| 7), 7);
    }

    #[test]
    fn create_uses_factory_then_default_after_reset() {
        let mut factory: ChapsUtilFactory<u32> = ChapsUtilFactory::new();
        factory.set_factory_for_testing(Some(Rc::new(|| 42)));
        assert_eq!(factory.create(|| 7), 42);
        factory.set_factory_for_testing(None);
        assert_eq!(factory.create(|| 7), 7);
    }

    #[test]
    fn default_is_not_called_when_factory_is_set() {
        let mut factory: ChapsUtilFactory<u32> = ChapsUtilFactory::new();
        factory.set_factory_for_testing(Some(Rc::new(|| 1)));
        let called = Cell::new(false);
        let value = factory.create(|| {
            called.set(true);
            2
        });
        assert_eq!(value, 1);
        assert!(!called.get());
    }
}
