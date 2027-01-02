// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/enterprise/encryption/cache_encryption_provider_impl.h`
//! and `.cc`.
//!
//! The C++ class calls `os_crypt_async::OSCryptAsync::GetInstance` and
//! `crypto::RandBytes`, and records UMA histograms. Here the first is the
//! [`OsCryptAsyncSource`] trait, which the real `OSCryptAsync` implements. The
//! random bytes come from a [`SecureRandom`] and the histograms from
//! [`Histograms`], both given to the constructor.
//!
//! The mojo binding (`BindNewRemote`) is [`CacheEncryptionProviderImpl::bind_new_remote`].
//! The reply of the mojo method passes the mojom `Encryptor`, a data struct
//! whose keys are shared memory regions. Its conversion from the
//! `os_crypt_async::Encryptor` needs the keys, which `components-services-s1`
//! keeps private, so the conversion is passed in as [`EncryptorToMojom`], as in
//! `cookie_encryption_provider_impl` of `services-network-s20`.
//!
//! The C++ passes a `scoped_refptr<Encryptor>`. Here the encryptor is shared as
//! an `Arc`, and [`CacheEncryptionProviderImpl::get_encrypted_cache_encryption_key`]
//! passes an `Arc<Encryptor>`.
//!
//! Logging (`LOG`, `DVLOG`, `LOG_POLICY`) is not ported: it does not change the
//! result.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::bindings::{pipe, PendingRemote, ReceiverSet};
use chromium_mojom::components::os_crypt::r#async::common::encryptor::Encryptor as MojomEncryptor;
use chromium_mojom::services::network::public::mojom::cache_encryption_provider::CacheEncryptionProvider;
use components_services_s1::os_crypt_async::browser::os_crypt_async::OSCryptAsync;
use components_services_s1::os_crypt_async::common::encryptor::{DecryptFlags, Encryptor};
use third_party_api::crypto::SecureRandom;

/// `kPrimaryKeySizeInBytes`: AES-256.
const PRIMARY_KEY_SIZE_IN_BYTES: usize = 32;

const KEY_RETRIEVAL_FROM_PREFS_SUCCESS: &str =
    "Enterprise.EncryptedCache.KeyRetrievalFromPrefsSuccess";
const KEY_REENCRYPTION_SUCCESS: &str = "Enterprise.EncryptedCache.KeyReencryptionSuccess";
const KEY_CREATION_SUCCESS: &str = "Enterprise.EncryptedCache.KeyCreationSuccess";

/// `os_crypt_async::OSCryptAsync::GetInstance`: gives the encryptor to
/// `callback`, now or when the initialization finishes.
pub trait OsCryptAsyncSource {
    /// `GetInstance(callback)`.
    fn get_instance(&self, callback: Box<dyn FnOnce(Arc<Encryptor>)>);
}

impl OsCryptAsyncSource for OSCryptAsync {
    fn get_instance(&self, callback: Box<dyn FnOnce(Arc<Encryptor>)>) {
        // The inherent method has priority over this trait method here.
        OSCryptAsync::get_instance(self, callback);
    }
}

/// `CacheEncryptionProviderImpl::StoreKeyCallback`: a `RepeatingCallback` that
/// receives the encrypted key to store.
pub type StoreKeyCallback = Rc<dyn Fn(&[u8])>;

/// The state that the callbacks of the class reach through a `Weak` pointer,
/// as the C++ `WeakPtr` does.
struct State {
    /// `encrypted_primary_key_`.
    encrypted_primary_key: Vec<u8>,
    /// `store_key_callback_`.
    store_key_callback: StoreKeyCallback,
    /// The UMA histograms.
    histograms: Histograms,
    /// The source of `crypto::RandBytes`.
    random: Rc<dyn SecureRandom>,
}

/// The typemap of `os_crypt_async::Encryptor` to the mojom `Encryptor`: the
/// `StructTraits` conversion of the C++ mojom binding.
pub type EncryptorToMojom = Rc<dyn Fn(&Encryptor) -> MojomEncryptor>;

/// `enterprise_encryption::CacheEncryptionProviderImpl`.
pub struct CacheEncryptionProviderImpl {
    /// `receivers_`: the receivers of the mojo binding.
    receivers: ReceiverSet<dyn CacheEncryptionProvider>,
    /// `os_crypt_async_`: shared with the caller, as the C++ raw pointer is.
    os_crypt_async: Rc<dyn OsCryptAsyncSource>,
    /// The conversion of the encryptor for the mojo reply.
    encryptor_to_mojom: EncryptorToMojom,
    state: Rc<RefCell<State>>,
}

impl CacheEncryptionProviderImpl {
    /// `CacheEncryptionProviderImpl(os_crypt_async, encrypted_primary_key,
    /// store_key_callback)`. `histograms` and `random` stand for the UMA
    /// functions and `crypto::RandBytes`, and `encryptor_to_mojom` for the
    /// typemap of the encryptor.
    pub fn new(
        os_crypt_async: Rc<dyn OsCryptAsyncSource>,
        encrypted_primary_key: Vec<u8>,
        store_key_callback: StoreKeyCallback,
        histograms: Histograms,
        random: Rc<dyn SecureRandom>,
        encryptor_to_mojom: EncryptorToMojom,
    ) -> Self {
        Self {
            receivers: ReceiverSet::default(),
            os_crypt_async,
            encryptor_to_mojom,
            state: Rc::new(RefCell::new(State {
                encrypted_primary_key,
                store_key_callback,
                histograms,
                random,
            })),
        }
    }

    /// `GetEncryptedCacheEncryptionKey(callback)`: replies with the encrypted
    /// cache encryption key and the encryptor. Creates a key if there is none.
    /// If the callback is still waiting when this object is dropped, it is
    /// dropped without running.
    pub fn get_encrypted_cache_encryption_key(
        &self,
        callback: Box<dyn FnOnce(Vec<u8>, Arc<Encryptor>)>,
    ) {
        let weak_state = Rc::downgrade(&self.state);
        self.os_crypt_async
            .get_instance(Box::new(move |encryptor: Arc<Encryptor>| {
                if let Some(state) = weak_state.upgrade() {
                    on_encryptor_ready_for_key(&state, callback, encryptor);
                }
            }));
    }

    /// The mojo method: the same as
    /// [`get_encrypted_cache_encryption_key`](Self::get_encrypted_cache_encryption_key),
    /// with the encryptor converted to the mojom struct.
    fn get_encrypted_cache_encryption_key_for_mojo(
        &self,
        callback: Box<dyn FnOnce(Vec<u8>, MojomEncryptor)>,
    ) {
        let encryptor_to_mojom = Rc::clone(&self.encryptor_to_mojom);
        self.get_encrypted_cache_encryption_key(Box::new(move |key, encryptor| {
            callback(key, encryptor_to_mojom(encryptor.as_ref()));
        }));
    }

    /// `BindNewRemote()`: adds a receiver for this instance to `receivers_`,
    /// and returns the pending remote of its pipe. The receiver calls back
    /// through a [`Weak`] reference, so that the object and its receivers do
    /// not own each other.
    pub fn bind_new_remote(
        self: &Rc<Self>,
        queue: &TaskQueue,
    ) -> PendingRemote<dyn CacheEncryptionProvider> {
        let (pending_remote, pending_receiver) = pipe::<dyn CacheEncryptionProvider>(queue);
        let target: Rc<dyn CacheEncryptionProvider> = Rc::new(ReceiverTarget(Rc::downgrade(self)));
        self.receivers.add(target, pending_receiver);
        pending_remote
    }
}

/// The target of the receivers: forwards the calls to the implementation while
/// it lives.
struct ReceiverTarget(Weak<CacheEncryptionProviderImpl>);

impl CacheEncryptionProvider for ReceiverTarget {
    fn get_encrypted_cache_encryption_key(
        &self,
        callback: Box<dyn FnOnce(Vec<u8>, MojomEncryptor)>,
    ) {
        if let Some(provider) = self.0.upgrade() {
            provider.get_encrypted_cache_encryption_key_for_mojo(callback);
        }
    }
}

/// `OnEncryptorReadyForKey`. No borrow of the state is held while the store
/// callback or the reply runs.
fn on_encryptor_ready_for_key(
    state: &Rc<RefCell<State>>,
    callback: Box<dyn FnOnce(Vec<u8>, Arc<Encryptor>)>,
    encryptor: Arc<Encryptor>,
) {
    let (store_key_callback, histograms, random, existing_key) = {
        let st = state.borrow();
        (
            Rc::clone(&st.store_key_callback),
            st.histograms.clone(),
            Rc::clone(&st.random),
            st.encrypted_primary_key.clone(),
        )
    };

    let mut needs_new_key = true;
    if !existing_key.is_empty() {
        // Validate the key by trying to decrypt it.
        let mut flags = DecryptFlags::default();
        let decrypted = encryptor.decrypt_data(&existing_key, Some(&mut flags));
        match decrypted {
            Some(decrypted) if decrypted.len() == PRIMARY_KEY_SIZE_IN_BYTES => {
                histograms.record(KEY_RETRIEVAL_FROM_PREFS_SUCCESS, 1);
                needs_new_key = false;
                // If the key is valid, but needs to be re-encrypted, then do so.
                if flags.should_reencrypt {
                    match encryptor.encrypt_string(&decrypted) {
                        Some(encrypted) => {
                            state.borrow_mut().encrypted_primary_key = encrypted.clone();
                            store_key_callback(&encrypted);
                            histograms.record(KEY_REENCRYPTION_SUCCESS, 1);
                        }
                        None => {
                            histograms.record(KEY_REENCRYPTION_SUCCESS, 0);
                            state.borrow_mut().encrypted_primary_key.clear();
                        }
                    }
                }
            }
            _ => {
                histograms.record(KEY_RETRIEVAL_FROM_PREFS_SUCCESS, 0);
                // crbug.com/482044872: the flags of os_crypt are not checked
                // yet, so a temporarily unavailable key is reset as well.
                state.borrow_mut().encrypted_primary_key.clear();
            }
        }
    }

    if needs_new_key {
        let mut primary_key_bytes = vec![0u8; PRIMARY_KEY_SIZE_IN_BYTES];
        random.fill(&mut primary_key_bytes);
        match encryptor.encrypt_string(&primary_key_bytes) {
            Some(encrypted) => {
                state.borrow_mut().encrypted_primary_key = encrypted.clone();
                store_key_callback(&encrypted);
                histograms.record(KEY_CREATION_SUCCESS, 1);
            }
            None => {
                histograms.record(KEY_CREATION_SUCCESS, 0);
                state.borrow_mut().encrypted_primary_key.clear();
            }
        }
    }

    // In case key obtaining failed, return an empty key. It will result in cache
    // initialization failure and thus cache will be disabled.
    let key = state.borrow().encrypted_primary_key.clone();
    callback(key, encryptor);
}
