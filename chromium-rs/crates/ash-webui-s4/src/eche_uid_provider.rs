// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ash/webui/eche_app_ui/eche_uid_provider.{h,cc}`.
//!
//! The key generation of BoringSSL's Ed25519 (`ED25519_keypair` and
//! `ED25519_keypair_from_seed`) is not in any crate, so it is the trait
//! [`Ed25519KeyGenerator`], which the caller supplies. The key generator must
//! take its random numbers from a cryptographically secure source.
//!
//! The Base64 text of the C++ code is the standard alphabet with padding, as
//! `EVP_EncodeBlock` writes it. Decoding uses the strict decoder of
//! `chromium_base::strings::base64_decode`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::strings::{base64_decode, base64_encode};
use chromium_mojom::ash::webui::eche_app_ui::mojom::eche_app::UidGenerator;
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use components_prefs_s2::pref_service::PrefService;

/// `kEcheAppSeedPref`: the pref that stores the seed of the key pair.
pub const ECHE_APP_SEED_PREF: &str = "cros.echeapp.seed";

/// `kSeedSizeInByte`: the size of the seed, which is the first 32 bytes of the
/// private key.
pub const SEED_SIZE_IN_BYTE: usize = 32;

/// A key pair of Ed25519, as the C++ code uses it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ed25519KeyPair {
    /// The public key.
    pub public_key: Vec<u8>,
    /// The seed: the first [`SEED_SIZE_IN_BYTE`] bytes of the private key,
    /// which RFC 8032 calls the private key.
    pub seed: Vec<u8>,
}

/// The key generation of Ed25519, which no crate provides.
pub trait Ed25519KeyGenerator {
    /// `ED25519_keypair`: a new key pair from random numbers.
    fn generate_keypair(&self) -> Ed25519KeyPair;

    /// `ED25519_keypair_from_seed`: the public key of `seed`, which has
    /// [`SEED_SIZE_IN_BYTE`] bytes.
    fn public_key_from_seed(&self, seed: &[u8]) -> Vec<u8>;
}

/// `ash::eche_app::EcheUidProvider`: generates the UID of the Eche app from a
/// key pair, and stores the seed of the key pair in the pref service.
pub struct EcheUidProvider {
    /// `uid_`: the UID, once it is known.
    uid: RefCell<String>,
    /// `pref_service_`.
    pref_service: Rc<PrefService>,
    /// The key generation.
    keys: Rc<dyn Ed25519KeyGenerator>,
    /// `uid_receiver_`: the mojo receiver, bound by `bind`.
    uid_receiver: RefCell<Option<Receiver<dyn UidGenerator>>>,
}

impl EcheUidProvider {
    /// The constructor.
    pub fn new(pref_service: Rc<PrefService>, keys: Rc<dyn Ed25519KeyGenerator>) -> Rc<Self> {
        Rc::new(Self {
            uid: RefCell::new(String::new()),
            pref_service,
            keys,
            uid_receiver: RefCell::new(None),
        })
    }

    /// `GenerateKeyPair()`: a new key pair, whose seed is stored in the pref.
    /// Returns the public key.
    fn generate_key_pair(&self) -> Vec<u8> {
        let key_pair = self.keys.generate_keypair();
        // Store the seed (what RFC8032 calls a private key).
        self.pref_service.set_string(
            ECHE_APP_SEED_PREF,
            &Self::convert_binary_to_string(&key_pair.seed),
        );
        key_pair.public_key
    }

    /// `ConvertStringToBinary()`: decodes Base64 text, which must decode to
    /// `expected_len` bytes. Returns `None` otherwise.
    pub fn convert_string_to_binary(text: &str, expected_len: usize) -> Option<Vec<u8>> {
        let decoded = base64_decode(text)?;
        if decoded.len() != expected_len {
            return None;
        }
        Some(decoded)
    }

    /// `ConvertBinaryToString()`: the Base64 text of `src`.
    pub fn convert_binary_to_string(src: &[u8]) -> String {
        base64_encode(src)
    }

    /// `Bind()`: resets the receiver, and binds it to this provider.
    pub fn bind(self: &Rc<Self>, receiver: PendingReceiver<dyn UidGenerator>) {
        // The old receiver is dropped outside the borrow, as its drop closes the pipe.
        let previous = self.uid_receiver.replace(None);
        drop(previous);
        let target: Rc<dyn UidGenerator> = Rc::new(ReceiverTarget(Rc::downgrade(self)));
        let bound = receiver.bind(target);
        *self.uid_receiver.borrow_mut() = Some(bound);
    }
}

impl UidGenerator for EcheUidProvider {
    /// `GetUid()`: replies with the UID. The UID is generated on the first call
    /// and kept; the seed in the pref is used when it is valid.
    fn get_uid(&self, callback: Box<dyn FnOnce(String)>) {
        let cached = self.uid.borrow().clone();
        if !cached.is_empty() {
            callback(cached);
            return;
        }
        let pref_seed = self.pref_service.get_string(ECHE_APP_SEED_PREF);
        let public_key = if pref_seed.is_empty() {
            self.generate_key_pair()
        } else {
            match Self::convert_string_to_binary(&pref_seed, SEED_SIZE_IN_BYTE) {
                // Invalid encoded string: the keypair is regenerated.
                None => self.generate_key_pair(),
                Some(seed) => self.keys.public_key_from_seed(&seed),
            }
        };
        let uid = Self::convert_binary_to_string(&public_key);
        *self.uid.borrow_mut() = uid.clone();
        callback(uid);
    }
}

/// The target of the mojo receiver. It passes each call on to the provider, if
/// the provider is still alive.
struct ReceiverTarget(Weak<EcheUidProvider>);

impl UidGenerator for ReceiverTarget {
    fn get_uid(&self, callback: Box<dyn FnOnce(String)>) {
        if let Some(provider) = self.0.upgrade() {
            provider.get_uid(callback);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_pref_store::make_prefs_with;
    use chromium_base::task::TaskQueue;
    use chromium_base::token::{Random, TestRandom};
    use chromium_base::value::Value;
    use components_prefs_s1::pref_registry::RegisteredPrefType;
    use std::cell::Cell;

    /// A key generator whose seeds follow a fixed sequence, so that each key
    /// pair is new and the same sequence gives the same keys. The public key is
    /// a function of the seed.
    struct FakeKeys {
        random: TestRandom,
        generated: Cell<u32>,
    }

    impl FakeKeys {
        fn new() -> Self {
            Self {
                random: TestRandom(Cell::new(1)),
                generated: Cell::new(0),
            }
        }
    }

    impl Ed25519KeyGenerator for FakeKeys {
        fn generate_keypair(&self) -> Ed25519KeyPair {
            self.generated.set(self.generated.get() + 1);
            let seed: Vec<u8> = (0..SEED_SIZE_IN_BYTE)
                .map(|_| self.random.next_u64().to_le_bytes()[0])
                .collect();
            let public_key = self.public_key_from_seed(&seed);
            Ed25519KeyPair { public_key, seed }
        }

        fn public_key_from_seed(&self, seed: &[u8]) -> Vec<u8> {
            seed.iter().map(|byte| byte ^ 0xa5).collect()
        }
    }

    /// `EcheUidProviderTest`: a pref service with the seed pref, and a provider
    /// over it, which a test can replace.
    struct Fixture {
        prefs: Rc<PrefService>,
        keys: Rc<FakeKeys>,
        provider: Rc<EcheUidProvider>,
    }

    impl Fixture {
        fn new() -> Self {
            let prefs = make_prefs_with(|registry| {
                registry.register_preference(
                    ECHE_APP_SEED_PREF,
                    Value::String(String::new()),
                    0,
                    RegisteredPrefType::Other,
                );
            });
            let keys = Rc::new(FakeKeys::new());
            let provider = Self::make_provider(&prefs, &keys);
            Self {
                prefs,
                keys,
                provider,
            }
        }

        fn make_provider(prefs: &Rc<PrefService>, keys: &Rc<FakeKeys>) -> Rc<EcheUidProvider> {
            let generator: Rc<dyn Ed25519KeyGenerator> = keys.clone();
            EcheUidProvider::new(prefs.clone(), generator)
        }

        /// `ResetPrefString()`: sets the pref, and makes a new provider.
        fn reset_pref_string(&mut self, path: &str, value: &str) {
            self.prefs.set_string(path, value);
            self.reset_uid_provider();
        }

        /// `ResetUidProvider()`: makes a new provider, which has no UID yet.
        fn reset_uid_provider(&mut self) {
            self.provider = Self::make_provider(&self.prefs, &self.keys);
        }

        /// `ClearPref()`.
        fn clear_pref(&self, path: &str) {
            self.prefs.clear_pref(path);
        }

        /// `GetUid()`: the UID that the provider replies with.
        fn get_uid(&self) -> String {
            let slot: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
            let reply = slot.clone();
            self.provider.get_uid(Box::new(move |uid| {
                *reply.borrow_mut() = Some(uid);
            }));
            let uid = slot.borrow().clone();
            uid.expect("GetUid replies")
        }

        /// `DecodeStringWithSeed()`: the seed of the pref, decoded to `expected_len`
        /// bytes.
        fn decode_string_with_seed(&self, expected_len: usize) -> Option<Vec<u8>> {
            let pref_seed = self.prefs.get_string(ECHE_APP_SEED_PREF);
            EcheUidProvider::convert_string_to_binary(&pref_seed, expected_len)
        }
    }

    #[test]
    fn get_uid_has_value() {
        let fixture = Fixture::new();
        assert_ne!(fixture.get_uid(), "");
    }

    #[test]
    fn get_uid_from_cache_should_be_the_same_one() {
        let mut fixture = Fixture::new();
        let uid = fixture.get_uid();
        fixture.clear_pref(ECHE_APP_SEED_PREF);
        assert_eq!(fixture.get_uid(), uid);
        fixture.reset_uid_provider();
        assert_ne!(fixture.get_uid(), uid);
    }

    #[test]
    fn get_uid_from_pref_should_be_the_same_one() {
        let mut fixture = Fixture::new();
        let uid = fixture.get_uid();
        fixture.reset_uid_provider();
        assert_eq!(fixture.get_uid(), uid);
    }

    #[test]
    fn get_uid_with_wrong_key_should_not_be_the_same() {
        let mut fixture = Fixture::new();
        let uid = fixture.get_uid();
        fixture.reset_pref_string(ECHE_APP_SEED_PREF, "wrong seed");
        assert_ne!(fixture.get_uid(), uid);
    }

    #[test]
    fn bind_pending_receiver_can_get_uid() {
        let fixture = Fixture::new();
        let queue = TaskQueue::default();
        let (pending_remote, pending_receiver) =
            chromium_mojom::bindings::pipe::<dyn UidGenerator>(&queue);
        let remote = pending_remote.bind();
        fixture.provider.bind(pending_receiver);

        let slot: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));
        let reply = slot.clone();
        remote.call(move |generator| {
            generator.get_uid(Box::new(move |uid| {
                *reply.borrow_mut() = Some(uid);
            }));
        });
        queue.run_until_idle();

        let uid = slot.borrow().clone();
        assert!(uid.is_some_and(|uid| !uid.is_empty()));
    }

    #[test]
    fn get_binary_when_seed_size_correct() {
        let fixture = Fixture::new();
        fixture.get_uid();

        assert_ne!(fixture.decode_string_with_seed(SEED_SIZE_IN_BYTE), None);
    }

    #[test]
    fn get_none_when_seed_size_incorrect() {
        let fixture = Fixture::new();
        fixture.get_uid();

        assert_eq!(fixture.decode_string_with_seed(SEED_SIZE_IN_BYTE - 1), None);
    }

    #[test]
    fn base64_round_trip_keeps_bytes_that_are_not_utf8() {
        let bytes: Vec<u8> = (0..=255).collect();
        let text = EcheUidProvider::convert_binary_to_string(&bytes);
        assert_eq!(
            EcheUidProvider::convert_string_to_binary(&text, bytes.len()),
            Some(bytes)
        );
    }

    #[test]
    fn keys_of_a_fake_random_source_differ() {
        let keys = FakeKeys::new();
        let first = keys.generate_keypair();
        let second = keys.generate_keypair();
        assert_ne!(first, second);
        assert_eq!(keys.generated.get(), 2);
        assert_eq!(first.public_key, keys.public_key_from_seed(&first.seed));
    }
}
