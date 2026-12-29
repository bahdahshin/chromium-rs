// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/os_crypt/async/browser/os_crypt_async.{h,cc}`.
//!
//! Callbacks that wait for the encryptor are queued and run in order when
//! initialization finishes. Each `RefCell` borrow ends before a key provider
//! or a callback runs, so either may call back into this object.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::metrics::Histograms;

use super::key_provider::{KeyError, KeyProvider};
use crate::os_crypt_async::common::encryptor::{Cipher, Encryptor, Key, KeyRing};

/// Higher precedence providers are used for encryption over lower ones.
pub type Precedence = usize;

/// Receives the encryptor once it is ready. `base::OnceCallback` in C++.
pub type InitCallback = Box<dyn FnOnce(Arc<Encryptor>)>;

/// Vends `Encryptor`s. Create it with the key providers, and call
/// [`OSCryptAsync::get_instance`] to get an encryptor.
///
/// Each provider with a key that is available is added to the keyring. The
/// provider with the highest precedence that gives a key and that is used for
/// encryption is the one that encrypts new data. A provider that is not used for
/// encryption still gives a key for decryption.
pub struct OSCryptAsync {
    state: Rc<RefCell<State>>,
}

/// The state shared with the callbacks that providers hold. They refer to it
/// through a `Weak`, so they do nothing once the `OSCryptAsync` is dropped.
struct State {
    encryptor_instance: Option<Arc<Encryptor>>,
    is_initialized: bool,
    is_initializing: bool,
    /// Sorted from the lowest precedence to the highest.
    providers: Vec<Rc<dyn KeyProvider>>,
    callbacks: VecDeque<Box<dyn FnOnce()>>,
    key_ring: KeyRing,
    provider_for_encryption: String,
    number_of_failing_key_providers: usize,
    cipher: Arc<dyn Cipher>,
    histograms: Histograms,
}

/// What `handle_key` does after it has stored a key.
enum Next {
    /// Ask the next provider for its key.
    Provider(Rc<dyn KeyProvider>),
    /// Initialization is done. Run these callbacks.
    Done(VecDeque<Box<dyn FnOnce()>>),
}

impl OSCryptAsync {
    /// Creates the object with `providers`. `cipher` does the encryption, and the
    /// `histograms` receive the `OSCrypt.EncryptorKeyCount` samples.
    ///
    /// # Panics
    ///
    /// Panics if two providers have the same precedence. In C++ this is a
    /// `CHECK_NE`.
    pub fn new(
        providers: Vec<(Precedence, Box<dyn KeyProvider>)>,
        cipher: Arc<dyn Cipher>,
        histograms: Histograms,
    ) -> Self {
        let providers = sort_providers(providers);
        let no_providers = providers.is_empty();
        let state = Rc::new(RefCell::new(State {
            encryptor_instance: None,
            is_initialized: false,
            is_initializing: false,
            providers,
            callbacks: VecDeque::new(),
            key_ring: KeyRing::new(),
            provider_for_encryption: String::new(),
            number_of_failing_key_providers: 0,
            cipher,
            histograms,
        }));
        if no_providers {
            let mut st = state.borrow_mut();
            let encryptor = Arc::new(Encryptor::empty(Arc::clone(&st.cipher)));
            set_encryptor_instance(&mut st, encryptor, 0, 0);
        }
        Self { state }
    }

    /// Gives an encryptor to `callback`. If the encryptor is ready, the callback
    /// runs before this returns. Otherwise it runs when initialization finishes.
    ///
    /// # Panics
    ///
    /// Panics if the keys are being loaded and the state is inconsistent. See
    /// [`OSCryptAsync::new`] for the checks on the providers.
    pub fn get_instance(&self, callback: InitCallback) {
        let is_initialized = self.state.borrow().is_initialized;
        if is_initialized {
            let instance = {
                let st = self.state.borrow();
                assert!(
                    !st.is_initializing,
                    "GetInstance: initialization is still running"
                );
                st.encryptor_instance.clone()
            };
            if let Some(instance) = instance {
                callback(instance);
            }
            return;
        }

        // The callback runs only if this object still exists when initialization
        // finishes.
        let weak = Rc::downgrade(&self.state);
        let first_provider = {
            let mut st = self.state.borrow_mut();
            st.callbacks
                .push_back(Box::new(move || run_init_callback(&weak, callback)));
            if st.is_initializing {
                return;
            }
            assert!(
                st.key_ring.is_empty(),
                "GetInstance: the keyring is not empty"
            );
            st.is_initializing = true;
            st.providers.first().cloned()
        };
        let Some(first_provider) = first_provider else {
            // Not initialized and no providers is not a state that `new` can make.
            return;
        };
        let weak = Rc::downgrade(&self.state);
        first_provider.get_key(Box::new(move |tag: String, key: Result<Key, KeyError>| {
            handle_key(&weak, 0, tag, key);
        }));
    }
}

/// Sorts the providers from the lowest precedence to the highest. Returns the
/// providers in that order.
fn sort_providers(mut input: Vec<(Precedence, Box<dyn KeyProvider>)>) -> Vec<Rc<dyn KeyProvider>> {
    input.sort_by_key(|entry| entry.0);
    for pair in input.windows(2) {
        if let [a, b] = pair {
            assert_ne!(a.0, b.0, "Cannot have two providers with same precedence.");
        }
    }
    input
        .into_iter()
        .map(|(_, provider)| Rc::from(provider))
        .collect()
}

/// Runs an `InitCallback` with the encryptor, if the `OSCryptAsync` still exists.
fn run_init_callback(state: &Weak<RefCell<State>>, callback: InitCallback) {
    let Some(state) = state.upgrade() else {
        return;
    };
    let instance = state.borrow().encryptor_instance.clone();
    // Released first, so that the callback may destroy the OSCryptAsync.
    drop(state);
    if let Some(instance) = instance {
        callback(instance);
    }
}

/// Handles the key that provider `current` gave. Asks the next provider, or
/// finishes initialization after the last one.
fn handle_key(
    state_weak: &Weak<RefCell<State>>,
    current: usize,
    tag: String,
    key: Result<Key, KeyError>,
) {
    let Some(state) = state_weak.upgrade() else {
        return;
    };
    let provider = state.borrow().providers.get(current).cloned();
    let Some(provider) = provider else {
        return;
    };
    // Called with no borrow held: the provider is an interface.
    let use_for_encryption = key.is_ok() && provider.use_for_encryption();

    let next = {
        let mut st = state.borrow_mut();
        assert!(!tag.is_empty(), "Tag cannot be empty.");
        for key_name in st.key_ring.keys() {
            // A tag must not be a prefix of another tag. Two providers named TEST and
            // TEST2 would try to decrypt each other's data.
            if tag.len() > key_name.len() {
                assert!(
                    !tag.starts_with(key_name.as_str()),
                    "Tags must not overlap."
                );
            } else {
                assert!(
                    !key_name.starts_with(tag.as_str()),
                    "Tags must not overlap."
                );
            }
        }
        match key {
            Ok(key) => {
                st.key_ring.entry(tag.clone()).or_insert(Some(key));
                if use_for_encryption {
                    st.provider_for_encryption = tag;
                }
            }
            Err(KeyError::PermanentlyUnavailable) => {
                // A permanently failing provider is not added to the keyring.
                st.number_of_failing_key_providers += 1;
            }
            Err(KeyError::TemporarilyUnavailable) => {
                st.key_ring.entry(tag).or_insert(None);
            }
        }

        let next_index = current + 1;
        match st.providers.get(next_index).cloned() {
            Some(next_provider) => Next::Provider(next_provider),
            None => {
                st.is_initializing = false;
                let (available, unavailable) = count_keys(&st.key_ring);
                let key_ring = std::mem::take(&mut st.key_ring);
                let encryptor = Arc::new(Encryptor::new(
                    key_ring,
                    &st.provider_for_encryption,
                    Arc::clone(&st.cipher),
                ));
                set_encryptor_instance(&mut st, encryptor, available, unavailable);
                Next::Done(std::mem::take(&mut st.callbacks))
            }
        }
    };

    match next {
        Next::Provider(next_provider) => {
            // The borrow is ended, and so is this strong reference, before the
            // provider runs.
            drop(state);
            let weak = state_weak.clone();
            let next_index = current + 1;
            next_provider.get_key(Box::new(move |tag: String, key: Result<Key, KeyError>| {
                handle_key(&weak, next_index, tag, key);
            }));
        }
        Next::Done(callbacks) => {
            // Released before the callbacks run, so that a callback that drops the
            // OSCryptAsync leaves the rest of them with nothing to run on.
            drop(state);
            for callback in callbacks {
                callback();
            }
        }
    }
}

/// `SetEncryptorInstance`: stores the encryptor and records the key counts.
///
/// # Panics
///
/// Panics if the encryptor is already set, or initialization is still running.
fn set_encryptor_instance(
    st: &mut State,
    encryptor: Arc<Encryptor>,
    available_keys: usize,
    unavailable_keys: usize,
) {
    assert!(
        !st.is_initialized,
        "SetEncryptorInstance: already initialized"
    );
    assert!(
        !st.is_initializing,
        "SetEncryptorInstance: still initializing"
    );
    st.is_initialized = true;
    st.encryptor_instance = Some(encryptor);
    let failing = st.number_of_failing_key_providers;
    st.histograms.record(
        "OSCrypt.EncryptorKeyCount",
        (failing + available_keys + unavailable_keys) as i64,
    );
    st.histograms
        .record("OSCrypt.EncryptorKeyCount.Available", available_keys as i64);
    st.histograms.record(
        "OSCrypt.EncryptorKeyCount.TemporarilyUnavailable",
        unavailable_keys as i64,
    );
    st.histograms.record(
        "OSCrypt.EncryptorKeyCount.PermanentlyUnavailable",
        failing as i64,
    );
}

/// The number of keys that are available, and the number that are temporarily
/// unavailable.
fn count_keys(key_ring: &KeyRing) -> (usize, usize) {
    let available = key_ring.values().filter(|key| key.is_some()).count();
    (available, key_ring.len() - available)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use crate::os_crypt_async::browser::key_provider::KeyCallback;
    use crate::os_crypt_async::common::encryptor::DecryptFlags;
    use chromium_base::task::{RunLoop, TaskQueue};
    use chromium_base::time::TimeDelta;
    use chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm;

    use super::*;
    use crate::os_crypt_async::common::test_support::{derive_aes256_key, test_cipher};

    /// A provider that gives a key derived from its name at once.
    struct TestKeyProvider {
        name: String,
        use_for_encryption: bool,
    }

    impl TestKeyProvider {
        fn boxed(name: &str, use_for_encryption: bool) -> Box<dyn KeyProvider> {
            Box::new(Self {
                name: name.to_owned(),
                use_for_encryption,
            })
        }
    }

    impl KeyProvider for TestKeyProvider {
        fn get_key(&self, callback: KeyCallback) {
            let key = Key::new(
                &derive_aes256_key(self.name.as_bytes()),
                Algorithm::kAES256GCM,
            );
            callback(self.name.clone(), Ok(key));
        }

        fn use_for_encryption(&self) -> bool {
            self.use_for_encryption
        }
    }

    /// A provider that gives an error with the given tag.
    struct FailingKeyProvider {
        name: String,
        reason: KeyError,
    }

    impl FailingKeyProvider {
        fn boxed(reason: KeyError, name: &str) -> Box<dyn KeyProvider> {
            Box::new(Self {
                name: name.to_owned(),
                reason,
            })
        }
    }

    impl KeyProvider for FailingKeyProvider {
        fn get_key(&self, callback: KeyCallback) {
            callback(self.name.clone(), Err(self.reason));
        }

        fn use_for_encryption(&self) -> bool {
            true
        }
    }

    /// A provider that gives its key after a delay, on the task queue.
    struct SlowTestKeyProvider {
        queue: TaskQueue,
        sleep_time: TimeDelta,
    }

    impl KeyProvider for SlowTestKeyProvider {
        fn get_key(&self, callback: KeyCallback) {
            let key = Key::new(&derive_aes256_key(b"TEST"), Algorithm::kAES256GCM);
            self.queue.post_delayed(self.sleep_time, move || {
                callback("TEST".to_owned(), Ok(key));
            });
        }

        fn use_for_encryption(&self) -> bool {
            true
        }
    }

    /// A provider whose `get_key` stores the callback, which the test calls later.
    struct DeferredKeyProvider {
        pending: Rc<RefCell<Option<KeyCallback>>>,
    }

    impl KeyProvider for DeferredKeyProvider {
        fn get_key(&self, callback: KeyCallback) {
            *self.pending.borrow_mut() = Some(callback);
        }

        fn use_for_encryption(&self) -> bool {
            true
        }
    }

    fn boxed_dyn<P: KeyProvider + 'static>(provider: P) -> Box<dyn KeyProvider> {
        Box::new(provider)
    }

    fn test_os_crypt(
        providers: Vec<(Precedence, Box<dyn KeyProvider>)>,
    ) -> (OSCryptAsync, Histograms) {
        let histograms = Histograms::default();
        (
            OSCryptAsync::new(providers, test_cipher(), histograms.clone()),
            histograms,
        )
    }

    /// Calls `get_instance` and returns the encryptor it gave. Only for providers
    /// that give their keys at once.
    fn get_instance_sync(factory: &OSCryptAsync) -> Arc<Encryptor> {
        let slot: Rc<RefCell<Option<Arc<Encryptor>>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&slot);
        factory.get_instance(Box::new(move |encryptor| {
            *sink.borrow_mut() = Some(encryptor);
        }));
        let taken = slot.borrow_mut().take();
        taken.expect("GetInstance gave no encryptor")
    }

    #[test]
    fn encrypt_header() {
        let (factory, _) = test_os_crypt(vec![(10, TestKeyProvider::boxed("TEST", true))]);
        let encryptor = get_instance_sync(&factory);
        let ciphertext = encryptor.encrypt_string(b"secrets").expect("encrypts");
        assert!(ciphertext.starts_with(b"TEST"));
    }

    #[test]
    fn two_providers_both_enabled() {
        let ciphertext;
        {
            let (factory, _) = test_os_crypt(vec![
                (10, TestKeyProvider::boxed("FOO", true)),
                (5, TestKeyProvider::boxed("BAR", true)),
            ]);
            let encryptor = get_instance_sync(&factory);
            ciphertext = encryptor.encrypt_string(b"secrets").expect("encrypts");
            // The provider with the higher precedence is used for encryption.
            assert!(ciphertext.starts_with(b"FOO"));
        }
        // The precedence of providers does not matter for decryption.
        {
            let (factory, _) = test_os_crypt(vec![
                (5, TestKeyProvider::boxed("FOO", true)),
                // BAR has the higher precedence.
                (10, TestKeyProvider::boxed("BAR", true)),
            ]);
            let encryptor = get_instance_sync(&factory);
            assert_eq!(
                Some(b"secrets".to_vec()),
                encryptor.decrypt_data(&ciphertext, None)
            );
        }
        // The order of the providers does not affect which one encrypts.
        {
            let (factory, _) = test_os_crypt(vec![
                (5, TestKeyProvider::boxed("BAR", true)),
                (10, TestKeyProvider::boxed("FOO", true)),
            ]);
            let encryptor = get_instance_sync(&factory);
            let ciphertext = encryptor.encrypt_string(b"secrets").expect("encrypts");
            assert!(ciphertext.starts_with(b"FOO"));
        }
    }

    #[test]
    fn two_providers_one_enabled() {
        let ciphertext;
        {
            let (factory, _) = test_os_crypt(vec![
                (10, TestKeyProvider::boxed("FOO", false)),
                (5, TestKeyProvider::boxed("BAR", true)),
            ]);
            let encryptor = get_instance_sync(&factory);
            ciphertext = encryptor.encrypt_string(b"secrets").expect("encrypts");
            // BAR is chosen, since FOO is not enabled for encryption.
            assert!(ciphertext.starts_with(b"BAR"));
        }
        // With no provider enabled for encryption, any registered provider can
        // still decrypt.
        {
            let (factory, _) = test_os_crypt(vec![
                (5, TestKeyProvider::boxed("FOO", false)),
                (10, TestKeyProvider::boxed("BAR", false)),
            ]);
            let encryptor = get_instance_sync(&factory);
            assert_eq!(
                Some(b"secrets".to_vec()),
                encryptor.decrypt_data(&ciphertext, None)
            );
        }
    }

    #[test]
    fn precedence_switched_false() {
        precedence_case("TEST", "BLAH");
    }

    #[test]
    fn precedence_switched_true() {
        // The map ordering of the names does not matter.
        precedence_case("BLAH", "TEST");
    }

    fn precedence_case(first_name: &str, second_name: &str) {
        let (factory, _) = test_os_crypt(vec![
            (10, TestKeyProvider::boxed(first_name, true)),
            (5, TestKeyProvider::boxed(second_name, true)),
        ]);
        let encryptor = get_instance_sync(&factory);
        let ciphertext = encryptor.encrypt_string(b"secrets").expect("encrypts");
        // The first provider has the higher precedence, so it is used.
        assert!(ciphertext.starts_with(first_name.as_bytes()));
    }

    #[test]
    fn multiple_calls() {
        let queue = TaskQueue::default();
        let (factory, _) = test_os_crypt(vec![(
            10,
            boxed_dyn(SlowTestKeyProvider {
                queue: queue.clone(),
                sleep_time: TimeDelta::from_secs(1),
            }),
        )]);

        let calls = Rc::new(Cell::new(0usize));
        let expected_calls = 10usize;
        let run_loop = RunLoop::default();
        for _ in 0..expected_calls {
            let calls = Rc::clone(&calls);
            let quit = run_loop.quit_closure();
            factory.get_instance(Box::new(move |_encryptor| {
                calls.set(calls.get() + 1);
                if calls.get() == expected_calls {
                    quit();
                }
            }));
        }
        assert!(run_loop.run(&queue));
        assert_eq!(calls.get(), expected_calls);
    }

    #[test]
    fn empty() {
        let (factory, histograms) = test_os_crypt(Vec::new());
        let encryptor = get_instance_sync(&factory);
        // Encryption fails: there are no providers.
        assert!(encryptor.encrypt_string(b"secrets").is_none());
        assert_eq!(histograms.count("OSCrypt.EncryptorKeyCount", 0), 1);
        assert_eq!(
            histograms.count("OSCrypt.EncryptorKeyCount.Available", 0),
            1
        );
        assert_eq!(
            histograms.count("OSCrypt.EncryptorKeyCount.TemporarilyUnavailable", 0),
            1
        );
        assert_eq!(
            histograms.count("OSCrypt.EncryptorKeyCount.PermanentlyUnavailable", 0),
            1
        );
    }

    #[test]
    fn failing_key_provider() {
        let (factory, histograms) = test_os_crypt(vec![(
            10,
            FailingKeyProvider::boxed(KeyError::PermanentlyUnavailable, "BLAH"),
        )]);
        let encryptor = get_instance_sync(&factory);
        // Encryption fails, because an empty encryptor is made.
        assert!(encryptor.encrypt_string(b"secrets").is_none());

        // A permanently failing provider never gets into the keyring.
        assert_eq!(histograms.count("OSCrypt.EncryptorKeyCount", 1), 1);
        assert_eq!(
            histograms.count("OSCrypt.EncryptorKeyCount.Available", 0),
            1
        );
        assert_eq!(
            histograms.count("OSCrypt.EncryptorKeyCount.TemporarilyUnavailable", 0),
            1
        );
        assert_eq!(
            histograms.count("OSCrypt.EncryptorKeyCount.PermanentlyUnavailable", 1),
            1
        );
    }

    #[test]
    fn temporarily_failing_key_provider() {
        // First, encrypt some data with the BLAH key provider.
        let ciphertext;
        {
            let (factory, _) = test_os_crypt(vec![(10, TestKeyProvider::boxed("BLAH", true))]);
            let encryptor = get_instance_sync(&factory);
            ciphertext = encryptor.encrypt_string(b"secrets").expect("encrypts");
        }

        // Next, the BLAH provider fails temporarily. Decryption fails with
        // temporarily_unavailable set.
        {
            let (factory, histograms) = test_os_crypt(vec![(
                10,
                FailingKeyProvider::boxed(KeyError::TemporarilyUnavailable, "BLAH"),
            )]);
            let encryptor = get_instance_sync(&factory);
            let mut flags = DecryptFlags::default();
            assert_eq!(None, encryptor.decrypt_data(&ciphertext, Some(&mut flags)));
            assert!(flags.temporarily_unavailable);

            // Encryption fails: no provider is available.
            assert!(encryptor.encrypt_string(b"secret").is_none());

            assert_eq!(histograms.count("OSCrypt.EncryptorKeyCount", 1), 1);
            assert_eq!(
                histograms.count("OSCrypt.EncryptorKeyCount.Available", 0),
                1
            );
            assert_eq!(
                histograms.count("OSCrypt.EncryptorKeyCount.TemporarilyUnavailable", 1),
                1
            );
            assert_eq!(
                histograms.count("OSCrypt.EncryptorKeyCount.PermanentlyUnavailable", 0),
                1
            );
        }

        // Permanently unavailable: there is no key, so there is no fallback.
        {
            let (factory, _) = test_os_crypt(vec![(
                10,
                FailingKeyProvider::boxed(KeyError::PermanentlyUnavailable, "BLAH"),
            )]);
            let encryptor = get_instance_sync(&factory);
            let mut flags = DecryptFlags::default();
            assert_eq!(None, encryptor.decrypt_data(&ciphertext, Some(&mut flags)));
            assert!(!flags.temporarily_unavailable);
            assert!(encryptor.encrypt_string(b"secret").is_none());
        }
    }

    #[test]
    fn multiple_keys_some_temporarily_unavailable() {
        let ciphertext;
        {
            let (factory, _) = test_os_crypt(vec![
                (10, TestKeyProvider::boxed("BLAH", true)),
                // TEST has the higher precedence, but it is unavailable.
                (
                    15,
                    FailingKeyProvider::boxed(KeyError::TemporarilyUnavailable, "TEST"),
                ),
            ]);
            let encryptor = get_instance_sync(&factory);
            ciphertext = encryptor.encrypt_string(b"secret data").expect("encrypts");
        }
        // A new encryptor with only BLAH decrypts the data.
        {
            let (factory, _) = test_os_crypt(vec![(10, TestKeyProvider::boxed("BLAH", true))]);
            let encryptor = get_instance_sync(&factory);
            assert_eq!(
                Some(b"secret data".to_vec()),
                encryptor.decrypt_data(&ciphertext, None)
            );
        }
    }

    #[test]
    fn should_reencrypt() {
        let ciphertext;
        {
            let (factory, _) = test_os_crypt(vec![
                (5, TestKeyProvider::boxed("BAR", true)),
                (8, TestKeyProvider::boxed("FOO", true)),
            ]);
            let encryptor = get_instance_sync(&factory);
            let encrypted = encryptor.encrypt_string(b"secrets").expect("encrypts");
            // FOO is used, as it has the higher precedence.
            assert!(encrypted.starts_with(b"FOO"));
            let mut plaintext = Vec::new();
            let mut flags = DecryptFlags::default();
            assert!(encryptor.decrypt_string(&encrypted, &mut plaintext, Some(&mut flags)));
            assert_eq!(plaintext, b"secrets");
            assert!(!flags.should_reencrypt);
            ciphertext = encrypted;
        }
        {
            let (factory, _) = test_os_crypt(vec![
                (5, TestKeyProvider::boxed("FOO", true)),
                (8, TestKeyProvider::boxed("BAR", true)),
            ]);
            let encryptor = get_instance_sync(&factory);
            let mut plaintext = Vec::new();
            let mut flags = DecryptFlags::default();
            assert!(encryptor.decrypt_string(&ciphertext, &mut plaintext, Some(&mut flags)));
            assert_eq!(plaintext, b"secrets");
            assert!(flags.should_reencrypt);
        }
    }

    #[test]
    #[should_panic(expected = "Cannot have two providers with same precedence.")]
    fn same_precedence() {
        let _ = test_os_crypt(vec![
            (5, TestKeyProvider::boxed("A", true)),
            (20, TestKeyProvider::boxed("B", true)),
            (5, TestKeyProvider::boxed("C", true)),
            (10, TestKeyProvider::boxed("D", true)),
        ]);
    }

    #[test]
    #[should_panic(expected = "Tags must not overlap.")]
    fn same_name() {
        let (factory, _) = test_os_crypt(vec![
            (5, TestKeyProvider::boxed("TEST", true)),
            (10, TestKeyProvider::boxed("TEST", true)),
        ]);
        let _ = get_instance_sync(&factory);
    }

    #[test]
    #[should_panic(expected = "Tags must not overlap.")]
    fn overlapping_names() {
        let (factory, _) = test_os_crypt(vec![
            (5, TestKeyProvider::boxed("TEST", true)),
            (10, TestKeyProvider::boxed("TEST2", true)),
        ]);
        let _ = get_instance_sync(&factory);
    }

    #[test]
    #[should_panic(expected = "Tags must not overlap.")]
    fn overlapping_names_backwards() {
        let (factory, _) = test_os_crypt(vec![
            (5, TestKeyProvider::boxed("TEST2", true)),
            (10, TestKeyProvider::boxed("TEST", true)),
        ]);
        let _ = get_instance_sync(&factory);
    }

    #[test]
    #[should_panic(expected = "Tag cannot be empty.")]
    fn empty_provider_name() {
        let (factory, _) = test_os_crypt(vec![(10, TestKeyProvider::boxed("", true))]);
        let _ = get_instance_sync(&factory);
    }

    #[test]
    fn no_crash_with_long_names() {
        let (factory, _) = test_os_crypt(vec![
            (10, TestKeyProvider::boxed("ABC", true)),
            (
                5,
                TestKeyProvider::boxed("TEST_REALLY_LOOOOOOOOOOOOOOOOOOOOOOOOOOOOONG_NAME", true),
            ),
            (15, TestKeyProvider::boxed("XYZ", true)),
        ]);
        let _ = get_instance_sync(&factory);
    }

    #[test]
    fn metrics() {
        let (factory, histograms) = test_os_crypt(vec![
            (10, TestKeyProvider::boxed("ABC", true)),
            (15, TestKeyProvider::boxed("DEF", true)),
            (
                20,
                FailingKeyProvider::boxed(KeyError::PermanentlyUnavailable, "GHI"),
            ),
            (
                25,
                FailingKeyProvider::boxed(KeyError::TemporarilyUnavailable, "JKL"),
            ),
        ]);
        let _ = get_instance_sync(&factory);
        assert_eq!(histograms.count("OSCrypt.EncryptorKeyCount", 4), 1);
        assert_eq!(
            histograms.count("OSCrypt.EncryptorKeyCount.Available", 2),
            1
        );
        assert_eq!(
            histograms.count("OSCrypt.EncryptorKeyCount.TemporarilyUnavailable", 1),
            1
        );
        assert_eq!(
            histograms.count("OSCrypt.EncryptorKeyCount.PermanentlyUnavailable", 1),
            1
        );
    }

    #[test]
    fn reentrant_get_instance_sync() {
        let (factory, _) = test_os_crypt(vec![(10, TestKeyProvider::boxed("TEST", true))]);
        let factory = Rc::new(factory);
        let encryptor1: Rc<RefCell<Option<Arc<Encryptor>>>> = Rc::new(RefCell::new(None));
        let encryptor2: Rc<RefCell<Option<Arc<Encryptor>>>> = Rc::new(RefCell::new(None));

        let sink1 = Rc::clone(&encryptor1);
        let sink2 = Rc::clone(&encryptor2);
        let factory_for_callback = Rc::clone(&factory);
        factory.get_instance(Box::new(move |encryptor| {
            *sink1.borrow_mut() = Some(encryptor);
            factory_for_callback.get_instance(Box::new(move |reentrant| {
                *sink2.borrow_mut() = Some(reentrant);
            }));
        }));

        let first = encryptor1.borrow().clone().expect("first encryptor");
        let second = encryptor2.borrow().clone().expect("reentrant encryptor");
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(second.provider_for_encryption(), Some("TEST"));
    }

    #[test]
    fn reentrant_get_instance_async() {
        let pending: Rc<RefCell<Option<KeyCallback>>> = Rc::new(RefCell::new(None));
        let (factory, _) = test_os_crypt(vec![(
            10,
            boxed_dyn(DeferredKeyProvider {
                pending: Rc::clone(&pending),
            }),
        )]);
        let factory = Rc::new(factory);

        let encryptor1: Rc<RefCell<Option<Arc<Encryptor>>>> = Rc::new(RefCell::new(None));
        let encryptor2: Rc<RefCell<Option<Arc<Encryptor>>>> = Rc::new(RefCell::new(None));
        let reentrant: Rc<RefCell<Option<Arc<Encryptor>>>> = Rc::new(RefCell::new(None));

        let sink1 = Rc::clone(&encryptor1);
        let sink_reentrant = Rc::clone(&reentrant);
        let factory_for_callback = Rc::clone(&factory);
        factory.get_instance(Box::new(move |encryptor| {
            *sink1.borrow_mut() = Some(encryptor);
            factory_for_callback.get_instance(Box::new(move |nested| {
                *sink_reentrant.borrow_mut() = Some(nested);
            }));
        }));
        let sink2 = Rc::clone(&encryptor2);
        factory.get_instance(Box::new(move |encryptor| {
            *sink2.borrow_mut() = Some(encryptor);
        }));

        assert!(pending.borrow().is_some());
        assert!(encryptor1.borrow().is_none());
        assert!(encryptor2.borrow().is_none());
        assert!(reentrant.borrow().is_none());

        let callback = pending.borrow_mut().take().expect("key callback");
        callback(
            "TEST".to_owned(),
            Ok(Key::new(
                &[0u8; Key::AES256_GCM_KEY_SIZE],
                Algorithm::kAES256GCM,
            )),
        );

        let first = encryptor1.borrow().clone().expect("first encryptor");
        let second = encryptor2.borrow().clone().expect("second encryptor");
        let third = reentrant.borrow().clone().expect("reentrant encryptor");
        assert!(Arc::ptr_eq(&first, &second));
        assert!(Arc::ptr_eq(&first, &third));
        assert_eq!(third.provider_for_encryption(), Some("TEST"));
    }

    #[test]
    fn destroy_during_init_callbacks() {
        let pending: Rc<RefCell<Option<KeyCallback>>> = Rc::new(RefCell::new(None));
        let factory = Rc::new(RefCell::new(Some(
            test_os_crypt(vec![(
                10,
                boxed_dyn(DeferredKeyProvider {
                    pending: Rc::clone(&pending),
                }),
            )])
            .0,
        )));

        let first_called = Rc::new(Cell::new(false));
        let second_called = Rc::new(Cell::new(false));

        {
            // The borrow ends before the key callback runs.
            let guard = factory.borrow();
            let getter = guard.as_ref().expect("factory");
            let first_flag = Rc::clone(&first_called);
            let factory_for_callback = Rc::clone(&factory);
            getter.get_instance(Box::new(move |encryptor| {
                first_flag.set(true);
                assert!(encryptor.provider_for_encryption().is_some());
                // Destroys the OSCryptAsync while its callbacks are running.
                let destroyed = factory_for_callback.borrow_mut().take();
                drop(destroyed);
            }));
            let second_flag = Rc::clone(&second_called);
            getter.get_instance(Box::new(move |_encryptor| {
                second_flag.set(true);
            }));
        }

        let callback = pending.borrow_mut().take().expect("key callback");
        callback(
            "TEST".to_owned(),
            Ok(Key::new(
                &[0u8; Key::AES256_GCM_KEY_SIZE],
                Algorithm::kAES256GCM,
            )),
        );

        assert!(first_called.get());
        assert!(!second_called.get());
    }
}
