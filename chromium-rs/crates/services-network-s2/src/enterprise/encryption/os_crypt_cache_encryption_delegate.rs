// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/enterprise/encryption/os_crypt_cache_encryption_delegate.{h,cc}`.
//!
//! The delegate gets the encrypted primary key, and an encryptor, from the
//! `CacheEncryptionProvider` remote. It decrypts the key with the encryptor.
//!
//! The encryptor is the `os_crypt_async::Encryptor` of `components-services-s1`.
//! The reply of the mojom interface carries the mojom `Encryptor`, whose keys
//! are shared memory regions, and the conversion of those is left to the
//! caller. The delegate makes only two calls on the encryptor, so it takes
//! them as the [`CacheEncryptor`] trait.
//!
//! The C++ `OnceCallbackList` is a `Vec` of callbacks. They run after the
//! state has changed and every borrow has ended, so that a callback may call
//! the delegate again.
//!
//! The C++ delegate holds the file operations factory as a raw pointer that it
//! owns. Here the factory is an `Rc`, and the delegate keeps one reference.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_mojom::bindings::{PendingRemote, Remote};
use chromium_mojom::components::os_crypt::r#async::common::encryptor::Encryptor as MojomEncryptor;
use chromium_mojom::services::network::public::mojom::cache_encryption_provider::CacheEncryptionProvider;
use crypto_s1::primitives::Primitives;
use crypto_s1::process_bound_string::ProcessBoundString;
use crypto_s2::aead::AeadLibrary;
use net_base_s2::net_error_list::{ERR_CONNECTION_CLOSED, ERR_FAILED, OK};
use net_http_s4::cache_encryption_delegate::CacheEncryptionDelegate;
use net_http_s4::disk_cache::{
    BackendFileOperationsFactory, FileSystem, TrivialFileOperationsFactory,
};
use net_http_s4::trivial_cache_entry_hasher::CacheEntryHasher;
use services_network_s1::enterprise::encryption::encrypted_cache_entry_hasher::EncryptedCacheEntryHasher;

use super::encrypted_backend_file_operations_factory::EncryptedBackendFileOperationsFactory;
use super::encrypted_cache_file::CryptoDeps;

/// `Enterprise.EncryptedCache.FactoryCreationSuccess`.
const FACTORY_CREATION_SUCCESS: &str = "Enterprise.EncryptedCache.FactoryCreationSuccess";
/// `Enterprise.EncryptedCache.KeyHasherObtainSuccess`.
const KEY_HASHER_OBTAIN_SUCCESS: &str = "Enterprise.EncryptedCache.KeyHasherObtainSuccess";

/// The calls of `os_crypt_async::Encryptor` that the delegate makes.
pub trait CacheEncryptor: Sized + 'static {
    /// Makes the encryptor from the reply of `GetEncryptedCacheEncryptionKey`.
    /// The reply is never null, so the delegate has no null case.
    fn from_mojom(encryptor: MojomEncryptor) -> Self;

    /// `Encryptor::IsEncryptionAvailable`.
    fn is_encryption_available(&self) -> bool;

    /// `Encryptor::DecryptData`: `None` if the data cannot be decrypted.
    fn decrypt_data(&self, data: &[u8]) -> Option<Vec<u8>>;
}

/// The state of the delegate: `State` in C++.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Uninitialized,
    Initializing,
    Initialized,
}

/// The members of `OSCryptCacheEncryptionDelegate` that callbacks use.
struct Inner<L: AeadLibrary + 'static, E: CacheEncryptor> {
    instance: Option<E>,
    encrypted_primary_key: Vec<u8>,
    provider: Option<PendingRemote<dyn CacheEncryptionProvider>>,
    remote: Option<Rc<Remote<dyn CacheEncryptionProvider>>>,
    callbacks: Vec<Box<dyn FnOnce(i32)>>,
    state: State,
    encrypted_file_operations_factory: Option<Rc<EncryptedBackendFileOperationsFactory<L>>>,
    deps: CryptoDeps<L>,
    file_system: Rc<dyn FileSystem>,
}

/// `network::enterprise_encryption::OSCryptCacheEncryptionDelegate`.
pub struct OSCryptCacheEncryptionDelegate<L: AeadLibrary + 'static, E: CacheEncryptor> {
    inner: Rc<RefCell<Inner<L, E>>>,
}

impl<L: AeadLibrary + 'static, E: CacheEncryptor> OSCryptCacheEncryptionDelegate<L, E> {
    /// `OSCryptCacheEncryptionDelegate(provider)`. `file_system` is what a
    /// trivial file operations factory uses, when the caller gives none.
    pub fn new(
        provider: PendingRemote<dyn CacheEncryptionProvider>,
        deps: CryptoDeps<L>,
        file_system: Rc<dyn FileSystem>,
    ) -> Self {
        Self {
            inner: Rc::new(RefCell::new(Inner {
                instance: None,
                encrypted_primary_key: Vec::new(),
                provider: Some(provider),
                remote: None,
                callbacks: Vec::new(),
                state: State::Uninitialized,
                encrypted_file_operations_factory: None,
                deps,
                file_system,
            })),
        }
    }
}

/// `OnDisconnect`: the provider went away. The delegate forgets the encryptor
/// and the remote, and every waiting callback gets `ERR_CONNECTION_CLOSED`.
fn on_disconnect<L: AeadLibrary + 'static, E: CacheEncryptor>(weak: &Weak<RefCell<Inner<L, E>>>) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let (instance, remote, callbacks) = {
        let mut inner = inner.borrow_mut();
        inner.state = State::Uninitialized;
        let instance = inner.instance.take();
        let remote = inner.remote.take();
        let callbacks = std::mem::take(&mut inner.callbacks);
        (instance, remote, callbacks)
    };
    drop(instance);
    drop(remote);
    run_callbacks(callbacks, ERR_CONNECTION_CLOSED);
}

/// `OnKeyAndEncryptorReceived`: the provider replied.
fn on_key_and_encryptor_received<L: AeadLibrary + 'static, E: CacheEncryptor>(
    weak: &Weak<RefCell<Inner<L, E>>>,
    key: Vec<u8>,
    encryptor: MojomEncryptor,
) {
    let Some(inner) = weak.upgrade() else {
        return;
    };
    let (result, callbacks) = {
        let mut inner = inner.borrow_mut();
        if inner.state != State::Initializing {
            // OnDisconnect() ran during initialization, and the callbacks have
            // already been told that it failed.
            return;
        }
        inner.encrypted_primary_key = key;
        inner.instance = Some(E::from_mojom(encryptor));
        let usable = inner
            .instance
            .as_ref()
            .is_some_and(CacheEncryptor::is_encryption_available)
            && !inner.encrypted_primary_key.is_empty();
        let result = if usable {
            inner.state = State::Initialized;
            OK
        } else {
            inner.state = State::Uninitialized;
            inner.instance = None;
            ERR_FAILED
        };
        (result, std::mem::take(&mut inner.callbacks))
    };
    run_callbacks(callbacks, result);
}

/// Runs the callbacks in the order they were added, each with `error`.
fn run_callbacks(callbacks: Vec<Box<dyn FnOnce(i32)>>, error: i32) {
    for callback in callbacks {
        callback(error);
    }
}

/// `DecryptData` of the encrypted primary key, as a process bound string.
fn decrypt_primary_key<E: CacheEncryptor>(
    instance: &E,
    encrypted_primary_key: &[u8],
) -> Option<ProcessBoundString> {
    let plaintext = instance.decrypt_data(encrypted_primary_key)?;
    Some(ProcessBoundString::new(&plaintext, true))
}

impl<L: AeadLibrary + 'static, E: CacheEncryptor> CacheEncryptionDelegate
    for OSCryptCacheEncryptionDelegate<L, E>
{
    /// `Init`. The callback gets `OK` or an error code. If the delegate is
    /// already initialized the callback runs at once.
    fn init(&mut self, callback: Box<dyn FnOnce(i32)>) {
        let remote = {
            let mut inner = self.inner.borrow_mut();
            if inner.state == State::Initialized {
                drop(inner);
                callback(OK);
                return;
            }
            inner.callbacks.push(callback);
            if inner.state == State::Initializing {
                return;
            }
            inner.state = State::Initializing;
            let Some(provider) = inner.provider.take() else {
                // The provider was used by an earlier attempt that failed, so
                // there is no remote to ask.
                inner.state = State::Uninitialized;
                let callbacks = std::mem::take(&mut inner.callbacks);
                drop(inner);
                run_callbacks(callbacks, ERR_FAILED);
                return;
            };
            let remote = Rc::new(provider.bind());
            inner.remote = Some(Rc::clone(&remote));
            remote
        };
        // The handler can run at once, if the provider is already gone, so it
        // is set after the borrow has ended.
        let weak = Rc::downgrade(&self.inner);
        let disconnect_weak = weak.clone();
        remote.set_disconnect_handler(move || on_disconnect(&disconnect_weak));
        remote.call(move |provider| {
            provider.get_encrypted_cache_encryption_key(Box::new(move |key, encryptor| {
                on_key_and_encryptor_received(&weak, key, encryptor)
            }));
        });
    }

    /// `GetEncryptionFileOperationsFactory`. Returns `None` if the primary key
    /// cannot be decrypted.
    ///
    /// # Panics
    ///
    /// Panics if the delegate is not initialized, or if this is called a second
    /// time. Both are `CHECK`s in C++.
    fn get_encryption_file_operations_factory(
        &mut self,
        file_operations_factory: Option<Rc<dyn BackendFileOperationsFactory>>,
    ) -> Option<Rc<dyn BackendFileOperationsFactory>> {
        let mut inner = self.inner.borrow_mut();
        assert!(
            inner.instance.is_some(),
            "GetEncryptionFileOperationsFactory needs an initialized delegate"
        );
        assert!(
            inner.encrypted_file_operations_factory.is_none(),
            "GetEncryptionFileOperationsFactory is called only once"
        );
        // A caller that gives no factory gets a trivial one. C++ allows this
        // only in tests.
        let file_operations_factory: Rc<dyn BackendFileOperationsFactory> = file_operations_factory
            .unwrap_or_else(|| {
                Rc::new(TrivialFileOperationsFactory::new(Rc::clone(
                    &inner.file_system,
                )))
            });
        let primary_key = inner
            .instance
            .as_ref()
            .and_then(|instance| decrypt_primary_key(instance, &inner.encrypted_primary_key));
        let Some(primary_key) = primary_key else {
            inner.deps.histograms.record(FACTORY_CREATION_SUCCESS, 0);
            return None;
        };
        inner.deps.histograms.record(FACTORY_CREATION_SUCCESS, 1);
        let factory = Rc::new(EncryptedBackendFileOperationsFactory::new(
            file_operations_factory,
            &primary_key,
            inner.deps.clone(),
        ));
        inner.encrypted_file_operations_factory = Some(Rc::clone(&factory));
        Some(factory)
    }

    /// `GetCacheEntryHasher`. The hasher salts the entry hashes with the
    /// primary key. Returns `None` if the key cannot be decrypted.
    ///
    /// # Panics
    ///
    /// Panics if the delegate is not initialized, as the C++ `CHECK` does.
    fn get_cache_entry_hasher(&mut self) -> Option<Box<dyn CacheEntryHasher>> {
        let inner = self.inner.borrow();
        assert!(
            inner.instance.is_some(),
            "GetCacheEntryHasher needs an initialized delegate"
        );
        let primary_key = inner
            .instance
            .as_ref()
            .and_then(|instance| decrypt_primary_key(instance, &inner.encrypted_primary_key));
        let Some(primary_key) = primary_key else {
            inner.deps.histograms.record(KEY_HASHER_OBTAIN_SUCCESS, 0);
            return None;
        };
        inner.deps.histograms.record(KEY_HASHER_OBTAIN_SUCCESS, 1);
        Some(Box::new(EncryptedCacheEntryHasher::new(
            primary_key,
            Box::new(SharedPrimitives(Rc::clone(&inner.deps.primitives))),
        )))
    }
}

/// Lets a shared `Primitives` be used where a boxed one is needed.
struct SharedPrimitives(Rc<dyn Primitives>);

impl Primitives for SharedPrimitives {
    fn hash_start(
        &self,
        kind: crypto_s1::hash::HashKind,
    ) -> Box<dyn crypto_s1::primitives::HashState> {
        self.0.hash_start(kind)
    }

    fn hmac_start(
        &self,
        kind: crypto_s1::hash::HashKind,
        key: &[u8],
    ) -> Box<dyn crypto_s1::primitives::HmacState> {
        self.0.hmac_start(kind, key)
    }

    fn hkdf(
        &self,
        kind: crypto_s1::hash::HashKind,
        secret: &[u8],
        salt: &[u8],
        info: &[u8],
        out: &mut [u8],
    ) -> bool {
        self.0.hkdf(kind, secret, salt, info, out)
    }

    fn pbkdf2_hmac_sha1(
        &self,
        password: &[u8],
        salt: &[u8],
        iterations: u32,
        out: &mut [u8],
    ) -> bool {
        self.0.pbkdf2_hmac_sha1(password, salt, iterations, out)
    }

    fn scrypt(
        &self,
        password: &[u8],
        salt: &[u8],
        params: &crypto_s1::kdf::ScryptParams,
        out: &mut [u8],
    ) -> bool {
        self.0.scrypt(password, salt, params, out)
    }

    fn aes_cbc_encrypt(&self, key: &[u8], iv: &[u8; 16], plaintext: &[u8]) -> Vec<u8> {
        self.0.aes_cbc_encrypt(key, iv, plaintext)
    }

    fn aes_cbc_decrypt(&self, key: &[u8], iv: &[u8; 16], ciphertext: &[u8]) -> Option<Vec<u8>> {
        self.0.aes_cbc_decrypt(key, iv, ciphertext)
    }

    fn aes_ctr(&self, key: &[u8], counter: &[u8; 16], input: &[u8], output: &mut [u8]) -> bool {
        self.0.aes_ctr(key, counter, input, output)
    }

    fn clear_errors(&self) {
        self.0.clear_errors()
    }
}

#[cfg(test)]
mod tests {
    /// The callback waiting for the key and the encryptor from the provider.
    type PendingKeyCallback = Box<dyn FnOnce(Vec<u8>, MojomEncryptor)>;

    use std::cell::{Cell, RefCell};

    use chromium_base::metrics::Histograms;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{pipe, Receiver};
    use crypto_s1::hash::HashKind;
    use crypto_s1::kdf::ScryptParams;
    use crypto_s1::primitives::{HashState, HmacState};
    use crypto_s2::aead::Algorithm;
    use net_base_s2::net_error_list::OK as TEST_OK;
    use third_party_api::crypto::SecureRandom;

    use super::*;

    /// The XOR that the fake encryptor uses. It is its own inverse.
    fn xor(data: &[u8]) -> Vec<u8> {
        data.iter().map(|byte| byte ^ 0x5a).collect()
    }

    /// The `Encryptor` of the provider: it can encrypt and decrypt.
    fn available_encryptor() -> MojomEncryptor {
        MojomEncryptor {
            provider_for_encryption: "test".to_string(),
            ..Default::default()
        }
    }

    /// The encryptor that the C++ `GetTestEncryptorWithoutKeysForTesting` gives.
    fn encryptor_without_keys() -> MojomEncryptor {
        MojomEncryptor::default()
    }

    /// The `Encryptor` that the delegate gets from the reply. It decrypts with
    /// [`xor`] when it is available.
    struct FakeEncryptor {
        available: bool,
    }

    impl CacheEncryptor for FakeEncryptor {
        fn from_mojom(encryptor: MojomEncryptor) -> Self {
            Self {
                available: !encryptor.provider_for_encryption.is_empty(),
            }
        }

        fn is_encryption_available(&self) -> bool {
            self.available
        }

        fn decrypt_data(&self, data: &[u8]) -> Option<Vec<u8>> {
            self.available.then(|| xor(data))
        }
    }

    /// The provider of the tests. It replies at once, unless `call_immediately`
    /// is cleared. Then the reply waits for [`TestProvider::call_pending`].
    struct TestProvider {
        call_immediately: Cell<bool>,
        return_invalid_encryptor: Cell<bool>,
        return_empty_key: Cell<bool>,
        pending: RefCell<Option<PendingKeyCallback>>,
    }

    impl TestProvider {
        fn new() -> Self {
            Self {
                call_immediately: Cell::new(true),
                return_invalid_encryptor: Cell::new(false),
                return_empty_key: Cell::new(false),
                pending: RefCell::new(None),
            }
        }

        fn reply(&self) -> (Vec<u8>, MojomEncryptor) {
            if self.return_empty_key.get() {
                return (Vec::new(), encryptor_without_keys());
            }
            if self.return_invalid_encryptor.get() {
                return (vec![1, 2, 3], encryptor_without_keys());
            }
            (xor(b"my primary key"), available_encryptor())
        }

        /// Sends the reply that was held back.
        fn call_pending(&self) {
            let pending = self.pending.borrow_mut().take();
            if let Some(callback) = pending {
                let (key, encryptor) = self.reply();
                callback(key, encryptor);
            }
        }
    }

    impl CacheEncryptionProvider for TestProvider {
        fn get_encrypted_cache_encryption_key(
            &self,
            callback: Box<dyn FnOnce(Vec<u8>, MojomEncryptor)>,
        ) {
            if self.call_immediately.get() {
                let (key, encryptor) = self.reply();
                callback(key, encryptor);
            } else {
                *self.pending.borrow_mut() = Some(callback);
            }
        }
    }

    /// The AEAD library of the tests. The delegate does not encrypt in these
    /// tests, so the calls that encrypt are not made.
    struct UnusedAead;

    impl AeadLibrary for UnusedAead {
        type Context = Vec<u8>;

        fn key_length(&self, _algorithm: Algorithm) -> usize {
            32
        }

        fn nonce_length(&self, _algorithm: Algorithm) -> usize {
            12
        }

        fn max_overhead(&self, _algorithm: Algorithm) -> usize {
            16
        }

        fn init(&self, _algorithm: Algorithm, key: &[u8]) -> Option<Vec<u8>> {
            Some(key.to_vec())
        }

        fn seal(
            &self,
            _ctx: &Vec<u8>,
            _nonce: &[u8],
            _plaintext: &[u8],
            _additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            unreachable!("the delegate tests do not encrypt")
        }

        fn open(
            &self,
            _ctx: &Vec<u8>,
            _nonce: &[u8],
            _ciphertext: &[u8],
            _additional_data: &[u8],
        ) -> Option<Vec<u8>> {
            unreachable!("the delegate tests do not decrypt with the AEAD")
        }
    }

    /// The primitives of the tests. The entry hasher is made but not used.
    struct UnusedPrimitives;

    impl Primitives for UnusedPrimitives {
        fn hash_start(&self, _kind: HashKind) -> Box<dyn HashState> {
            unreachable!("the delegate tests do not hash")
        }

        fn hmac_start(&self, _kind: HashKind, _key: &[u8]) -> Box<dyn HmacState> {
            unreachable!("the delegate tests do not hash")
        }

        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _out: &mut [u8],
        ) -> bool {
            unreachable!("the delegate tests do not derive keys")
        }

        fn pbkdf2_hmac_sha1(
            &self,
            _password: &[u8],
            _salt: &[u8],
            _iterations: u32,
            _out: &mut [u8],
        ) -> bool {
            unreachable!("the delegate tests do not derive keys")
        }

        fn scrypt(
            &self,
            _password: &[u8],
            _salt: &[u8],
            _params: &ScryptParams,
            _out: &mut [u8],
        ) -> bool {
            unreachable!("the delegate tests do not derive keys")
        }

        fn aes_cbc_encrypt(&self, _key: &[u8], _iv: &[u8; 16], _plaintext: &[u8]) -> Vec<u8> {
            unreachable!("the delegate tests do not encrypt")
        }

        fn aes_cbc_decrypt(
            &self,
            _key: &[u8],
            _iv: &[u8; 16],
            _ciphertext: &[u8],
        ) -> Option<Vec<u8>> {
            unreachable!("the delegate tests do not decrypt")
        }

        fn aes_ctr(
            &self,
            _key: &[u8],
            _counter: &[u8; 16],
            _input: &[u8],
            _output: &mut [u8],
        ) -> bool {
            unreachable!("the delegate tests do not encrypt")
        }

        fn clear_errors(&self) {}
    }

    /// The random bytes of the tests. They are not read.
    struct UnusedRandom;

    impl SecureRandom for UnusedRandom {
        fn fill(&self, _out: &mut [u8]) {
            unreachable!("the delegate tests do not make headers")
        }
    }

    /// The file system of the tests. The trivial factory is made from it, but
    /// the tests do not open files.
    struct NoFileSystem;

    impl FileSystem for NoFileSystem {
        fn create_directory(&self, _path: &std::path::Path) -> bool {
            false
        }

        fn path_exists(&self, _path: &std::path::Path) -> bool {
            false
        }

        fn directory_exists(&self, _path: &std::path::Path) -> bool {
            false
        }

        fn open_file(
            &self,
            _path: &std::path::Path,
            _flags: u32,
        ) -> Box<dyn net_http_s4::cache_file::CacheFile> {
            unreachable!("the delegate tests do not open files")
        }

        fn delete_file(&self, _path: &std::path::Path) -> bool {
            false
        }

        fn simple_cache_delete_file(&self, _path: &std::path::Path) -> bool {
            false
        }

        fn replace_file(
            &self,
            _from_path: &std::path::Path,
            _to_path: &std::path::Path,
            _error: &mut net_http_s4::disk_cache::FileError,
        ) -> bool {
            false
        }

        fn get_file_info(
            &self,
            _path: &std::path::Path,
        ) -> Option<net_http_s4::disk_cache::FileInfo> {
            None
        }

        fn enumerate_files(
            &self,
            _path: &std::path::Path,
        ) -> Box<dyn net_http_s4::disk_cache::SimpleFileEnumerator> {
            unreachable!("the delegate tests do not enumerate files")
        }

        fn cleanup_directory(&self, _path: &std::path::Path, callback: Box<dyn FnOnce(bool)>) {
            callback(false);
        }
    }

    type Delegate = OSCryptCacheEncryptionDelegate<UnusedAead, FakeEncryptor>;

    /// A delegate, with the queue that delivers its calls to the provider.
    struct Harness {
        queue: TaskQueue,
        delegate: Delegate,
        _receiver: Receiver<dyn CacheEncryptionProvider>,
        histograms: Histograms,
    }

    impl Harness {
        fn new(provider: Rc<TestProvider>) -> Self {
            let queue = TaskQueue::default();
            let (remote, pending_receiver) = pipe::<dyn CacheEncryptionProvider>(&queue);
            let receiver = pending_receiver.bind(provider);
            let histograms = Histograms::default();
            let deps = CryptoDeps {
                lib: Rc::new(UnusedAead),
                primitives: Rc::new(UnusedPrimitives),
                rng: Rc::new(UnusedRandom),
                histograms: histograms.clone(),
            };
            let delegate = Delegate::new(remote, deps, Rc::new(NoFileSystem));
            Self {
                queue,
                delegate,
                _receiver: receiver,
                histograms,
            }
        }

        /// Calls `Init`, and returns the result once it is known.
        fn init(&mut self) -> Rc<Cell<Option<i32>>> {
            let result = Rc::new(Cell::new(None));
            let callback_result = Rc::clone(&result);
            self.delegate
                .init(Box::new(move |error| callback_result.set(Some(error))));
            self.queue.run_until_idle();
            result
        }
    }

    #[test]
    fn init() {
        let mut harness = Harness::new(Rc::new(TestProvider::new()));
        let result = harness.init();
        assert_eq!(result.get(), Some(TEST_OK));
    }

    #[test]
    fn init_fails_with_empty_key() {
        let provider = TestProvider::new();
        provider.return_empty_key.set(true);
        let mut harness = Harness::new(Rc::new(provider));
        let result = harness.init();
        assert_eq!(result.get(), Some(net_base_s2::net_error_list::ERR_FAILED));
    }

    #[test]
    fn init_after_init() {
        let mut harness = Harness::new(Rc::new(TestProvider::new()));
        assert_eq!(harness.init().get(), Some(TEST_OK));
        let result = Rc::new(Cell::new(None));
        let callback_result = Rc::clone(&result);
        harness
            .delegate
            .init(Box::new(move |error| callback_result.set(Some(error))));
        assert_eq!(result.get(), Some(TEST_OK));
    }

    #[test]
    fn init_while_initializing() {
        let provider = Rc::new(TestProvider::new());
        provider.call_immediately.set(false);
        let mut harness = Harness::new(Rc::clone(&provider));
        let result1 = Rc::new(Cell::new(None));
        let result2 = Rc::new(Cell::new(None));
        let callback1 = Rc::clone(&result1);
        let callback2 = Rc::clone(&result2);
        harness
            .delegate
            .init(Box::new(move |error| callback1.set(Some(error))));
        harness
            .delegate
            .init(Box::new(move |error| callback2.set(Some(error))));
        // Ensure that the Init() calls reach the provider.
        harness.queue.run_until_idle();
        provider.call_pending();
        assert_eq!(result1.get(), Some(TEST_OK));
        assert_eq!(result2.get(), Some(TEST_OK));
    }

    #[test]
    #[should_panic]
    fn not_initialized() {
        // The delegate should still be uninitialized.
        let mut harness = Harness::new(Rc::new(TestProvider::new()));
        harness.delegate.get_cache_entry_hasher();
    }

    #[test]
    fn init_encryptor_not_available() {
        let provider = TestProvider::new();
        provider.return_invalid_encryptor.set(true);
        let mut harness = Harness::new(Rc::new(provider));
        let result = harness.init();
        assert_eq!(result.get(), Some(net_base_s2::net_error_list::ERR_FAILED));
    }

    #[test]
    fn get_encryption_file_operations_factory() {
        let mut harness = Harness::new(Rc::new(TestProvider::new()));
        assert_eq!(harness.init().get(), Some(TEST_OK));
        assert!(harness
            .delegate
            .get_encryption_file_operations_factory(None)
            .is_some());
        assert_eq!(
            harness.histograms.samples(FACTORY_CREATION_SUCCESS),
            vec![1]
        );
    }

    #[test]
    fn get_cache_entry_hasher() {
        let mut harness = Harness::new(Rc::new(TestProvider::new()));
        assert_eq!(harness.init().get(), Some(TEST_OK));
        assert!(harness.delegate.get_cache_entry_hasher().is_some());
        assert_eq!(
            harness.histograms.samples(KEY_HASHER_OBTAIN_SUCCESS),
            vec![1]
        );
    }
}
