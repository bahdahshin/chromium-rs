// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `cache_encryption_provider_impl.rs`: the TESTs of
//! `cache_encryption_provider_impl_unittest.cc`. As in the C++ tests, the key
//! is requested through the mojo binding (`bind_new_remote`).
//!
//! The cipher is a stand-in for AES-256-GCM. It is NOT cryptography and is
//! used only here. It keeps the properties that the checks rely on: a wrong
//! key, nonce or tag does not open the data, a changed byte does not open it,
//! and the random bytes differ between calls.
//!
//! The mojom `Encryptor` of the reply is made by a typemap of the tests, which
//! counts the conversions and gives an empty struct: the keys of an
//! `Encryptor` are private to `components-services-s1`. The checks on the
//! encryptor are therefore that it was converted once per reply.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm;
use chromium_mojom::components::os_crypt::r#async::common::encryptor::Encryptor as MojomEncryptor;
use components_services_s1::os_crypt_async::common::encryptor::{Cipher, Encryptor, Key};
use third_party_api::crypto::SecureRandom;

use crate::cache_encryption_provider_impl::{
    CacheEncryptionProviderImpl, EncryptorToMojom, OsCryptAsyncSource, StoreKeyCallback,
};

const TAG_LENGTH: usize = 16;

/// FNV-1a over each part, with a separator after each one.
fn fnv1a(parts: &[&[u8]]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for &byte in *part {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// A stream of `len` bytes that depends on `key` and `nonce`.
fn keystream(key: &[u8], nonce: &[u8], len: usize) -> Vec<u8> {
    let mut state = fnv1a(&[b"stream", key, nonce]) | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

/// A tag over the key, nonce and ciphertext.
fn tag(key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> [u8; TAG_LENGTH] {
    let first = fnv1a(&[b"tag", key, nonce, ciphertext]).to_le_bytes();
    let second = fnv1a(&[b"tag2", ciphertext, key, nonce]).to_le_bytes();
    let mut out = [0u8; TAG_LENGTH];
    out[..8].copy_from_slice(&first);
    out[8..].copy_from_slice(&second);
    out
}

fn xor_with(data: &[u8], stream: &[u8]) -> Vec<u8> {
    data.iter().zip(stream).map(|(a, b)| a ^ b).collect()
}

/// The AES-256-GCM stand-in. The CBC functions are not used by these tests.
#[derive(Debug)]
struct TestCipher;

impl Cipher for TestCipher {
    fn aes_256_gcm_seal(&self, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
        let mut out = xor_with(plaintext, &keystream(key, nonce, plaintext.len()));
        let tag = tag(key, nonce, &out);
        out.extend_from_slice(&tag);
        out
    }

    fn aes_256_gcm_open(&self, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
        if ciphertext.len() < TAG_LENGTH {
            return None;
        }
        let (body, received_tag) = ciphertext.split_at(ciphertext.len() - TAG_LENGTH);
        if tag(key, nonce, body).as_slice() != received_tag {
            return None;
        }
        Some(xor_with(body, &keystream(key, nonce, body.len())))
    }

    fn aes_128_cbc_encrypt(&self, _key: &[u8], _iv: &[u8], _plaintext: &[u8]) -> Vec<u8> {
        panic!("AES-128-CBC is not used by these tests");
    }

    fn aes_128_cbc_decrypt(&self, _key: &[u8], _iv: &[u8], _ciphertext: &[u8]) -> Option<Vec<u8>> {
        panic!("AES-128-CBC is not used by these tests");
    }

    fn random_bytes(&self, out: &mut [u8]) {
        CountingRandom::default().fill(out);
    }
}

/// A `SecureRandom` whose bytes differ between calls.
#[derive(Default)]
struct CountingRandom {
    calls: Cell<u64>,
}

impl SecureRandom for CountingRandom {
    fn fill(&self, out: &mut [u8]) {
        let call = self.calls.get();
        self.calls.set(call + 1);
        let mut state = fnv1a(&[b"random", &call.to_le_bytes()]) | 1;
        for byte in out {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *byte = (state >> 24) as u8;
        }
    }
}

/// An `OSCryptAsync` stand-in. It gives `encryptor` to the callback at once, and
/// counts the calls. A call with no encryptor set fails the test.
struct FakeOsCryptAsync {
    encryptor: RefCell<Option<Arc<Encryptor>>>,
    calls: Cell<usize>,
}

impl FakeOsCryptAsync {
    fn new(encryptor: Arc<Encryptor>) -> Self {
        Self {
            encryptor: RefCell::new(Some(encryptor)),
            calls: Cell::new(0),
        }
    }
}

impl OsCryptAsyncSource for FakeOsCryptAsync {
    fn get_instance(&self, callback: Box<dyn FnOnce(Arc<Encryptor>)>) {
        self.calls.set(self.calls.get() + 1);
        let encryptor = self
            .encryptor
            .borrow_mut()
            .take()
            .expect("GetInstance was called more than once");
        callback(encryptor);
    }
}

/// An encryptor with one AES-256-GCM key `key_byte` under `provider`.
fn make_encryptor(provider: &str, key_byte: u8, encrypt_with: &str) -> Arc<Encryptor> {
    let mut keys = BTreeMap::new();
    keys.insert(
        provider.to_string(),
        Some(Key::new(&[key_byte; 32], Algorithm::kAES256GCM)),
    );
    Arc::new(Encryptor::new(keys, encrypt_with, Arc::new(TestCipher)))
}

/// An encryptor with several keys.
fn make_encryptor_with_keys(keys: &[(&str, u8)], encrypt_with: &str) -> Arc<Encryptor> {
    let mut map = BTreeMap::new();
    for (provider, key_byte) in keys {
        map.insert(
            (*provider).to_string(),
            Some(Key::new(&[*key_byte; 32], Algorithm::kAES256GCM)),
        );
    }
    Arc::new(Encryptor::new(map, encrypt_with, Arc::new(TestCipher)))
}

/// Records the keys that the provider stores.
fn recording_store() -> (StoreKeyCallback, Rc<RefCell<Vec<u8>>>) {
    let stored = Rc::new(RefCell::new(Vec::new()));
    let sink = Rc::clone(&stored);
    let callback: StoreKeyCallback = Rc::new(move |key: &[u8]| {
        *sink.borrow_mut() = key.to_vec();
    });
    (callback, stored)
}

/// The typemap of the tests: it counts the conversions, and gives an empty
/// mojom encryptor. See the crate documentation of the test module.
fn counting_typemap(conversions: Rc<Cell<usize>>) -> EncryptorToMojom {
    Rc::new(move |_encryptor: &Encryptor| {
        conversions.set(conversions.get() + 1);
        MojomEncryptor::default()
    })
}

/// The reply of one call of `GetEncryptedCacheEncryptionKey` over the mojo
/// binding: the key and the mojom encryptor.
type MojoReply = Option<(Vec<u8>, MojomEncryptor)>;

/// Binds the provider like `mojo::Remote` of the C++ test, calls
/// `GetEncryptedCacheEncryptionKey` through it, and runs the queue until the
/// reply came back.
fn get_key_over_mojo(provider: &Rc<CacheEncryptionProviderImpl>) -> MojoReply {
    let queue = TaskQueue::default();
    let remote = provider.bind_new_remote(&queue).bind();
    let reply: Rc<RefCell<MojoReply>> = Rc::new(RefCell::new(None));
    let sink = Rc::clone(&reply);
    remote.call(move |target| {
        target.get_encrypted_cache_encryption_key(Box::new(move |key, encryptor| {
            *sink.borrow_mut() = Some((key, encryptor));
        }));
    });
    queue.run_until_idle();
    let taken = reply.borrow_mut().take();
    taken
}

#[test]
fn get_encrypted_cache_encryption_key_key_exists() {
    // Create an encryptor and encrypt a dummy key with it.
    let encryptor = make_encryptor("test_provider", 1, "test_provider");
    let key = encryptor
        .encrypt_string(&[2u8; 32])
        .expect("encrypting the dummy key succeeds");

    let source = Rc::new(FakeOsCryptAsync::new(make_encryptor(
        "test_provider",
        1,
        "test_provider",
    )));
    let histograms = Histograms::default();
    let (store, stored) = recording_store();
    let conversions = Rc::new(Cell::new(0));
    let provider = Rc::new(CacheEncryptionProviderImpl::new(
        Rc::clone(&source) as Rc<dyn OsCryptAsyncSource>,
        key.clone(),
        store,
        histograms.clone(),
        Rc::new(CountingRandom::default()),
        counting_typemap(Rc::clone(&conversions)),
    ));

    let reply = get_key_over_mojo(&provider);

    assert_eq!(source.calls.get(), 1);
    let (returned_key, _returned_encryptor) = reply.expect("the reply arrives");
    assert_eq!(conversions.get(), 1);
    assert_eq!(returned_key, key);
    // The key was valid and did not need re-encryption: nothing is stored.
    assert!(stored.borrow().is_empty());
    assert_eq!(
        histograms.samples("Enterprise.EncryptedCache.KeyRetrievalFromPrefsSuccess"),
        vec![1]
    );
    assert!(histograms
        .samples("Enterprise.EncryptedCache.KeyCreationSuccess")
        .is_empty());
}

#[test]
fn get_encrypted_cache_encryption_key_key_decryption_fails() {
    // Create an encryptor and encrypt a dummy key with it.
    let encryptor = make_encryptor("test_provider", 1, "test_provider");
    let key = encryptor
        .encrypt_string(&[2u8; 32])
        .expect("encrypting the dummy key succeeds");

    // The encryptor of the reply CANNOT decrypt the key.
    let source = Rc::new(FakeOsCryptAsync::new(make_encryptor(
        "test_provider",
        99,
        "test_provider",
    )));
    let histograms = Histograms::default();
    let (store, stored) = recording_store();
    let conversions = Rc::new(Cell::new(0));
    let provider = Rc::new(CacheEncryptionProviderImpl::new(
        Rc::clone(&source) as Rc<dyn OsCryptAsyncSource>,
        key.clone(),
        store,
        histograms.clone(),
        Rc::new(CountingRandom::default()),
        counting_typemap(Rc::clone(&conversions)),
    ));

    let reply = get_key_over_mojo(&provider);

    assert_eq!(source.calls.get(), 1);
    let (returned_key, _returned_encryptor) = reply.expect("the reply arrives");
    assert_eq!(conversions.get(), 1);
    // A new key should have been generated and returned.
    assert!(!returned_key.is_empty());
    assert_ne!(returned_key, key);
    assert_eq!(returned_key, *stored.borrow());
    assert_eq!(
        histograms.samples("Enterprise.EncryptedCache.KeyRetrievalFromPrefsSuccess"),
        vec![0]
    );
    assert_eq!(
        histograms.samples("Enterprise.EncryptedCache.KeyCreationSuccess"),
        vec![1]
    );
}

#[test]
fn get_encrypted_cache_encryption_key_create_new_key() {
    let source = Rc::new(FakeOsCryptAsync::new(make_encryptor(
        "test_provider",
        1,
        "test_provider",
    )));
    let histograms = Histograms::default();
    let (store, stored) = recording_store();
    let conversions = Rc::new(Cell::new(0));
    let provider = Rc::new(CacheEncryptionProviderImpl::new(
        Rc::clone(&source) as Rc<dyn OsCryptAsyncSource>,
        Vec::new(),
        store,
        histograms.clone(),
        Rc::new(CountingRandom::default()),
        counting_typemap(Rc::clone(&conversions)),
    ));

    let reply = get_key_over_mojo(&provider);

    assert_eq!(source.calls.get(), 1);
    let (returned_key, _returned_encryptor) = reply.expect("the reply arrives");
    assert_eq!(conversions.get(), 1);
    assert!(!returned_key.is_empty());
    assert_eq!(returned_key, *stored.borrow());
    assert_eq!(
        histograms.samples("Enterprise.EncryptedCache.KeyCreationSuccess"),
        vec![1]
    );

    // Now verify that the key can be decrypted.
    let encryptor = make_encryptor("test_provider", 1, "test_provider");
    let decrypted = encryptor
        .decrypt_data(&returned_key, None)
        .expect("the new key decrypts");
    assert_eq!(decrypted.len(), 32);
}

#[test]
fn get_encrypted_cache_encryption_key_reencrypt() {
    // Create an encryptor with an "old" key and encrypt a dummy key with it.
    let old_encryptor = make_encryptor("test_provider", 1, "test_provider");
    let old_encrypted_key = old_encryptor
        .encrypt_string(&[2u8; 32])
        .expect("encrypting the dummy key succeeds");

    // The "new" encryptor can decrypt the old key, but encryption is done with
    // a new provider.
    let new_encryptor =
        make_encryptor_with_keys(&[("test_provider", 1), ("new_provider", 3)], "new_provider");
    let source = Rc::new(FakeOsCryptAsync::new(new_encryptor));
    let histograms = Histograms::default();
    let (store, stored) = recording_store();
    let conversions = Rc::new(Cell::new(0));
    let provider = Rc::new(CacheEncryptionProviderImpl::new(
        Rc::clone(&source) as Rc<dyn OsCryptAsyncSource>,
        old_encrypted_key.clone(),
        store,
        histograms.clone(),
        Rc::new(CountingRandom::default()),
        counting_typemap(Rc::clone(&conversions)),
    ));

    let reply = get_key_over_mojo(&provider);

    assert_eq!(source.calls.get(), 1);
    // The key should have been re-encrypted with the new provider and stored.
    let (returned_key, _returned_encryptor) = reply.expect("the reply arrives");
    assert_eq!(conversions.get(), 1);
    assert_ne!(returned_key, old_encrypted_key);
    assert_eq!(returned_key, *stored.borrow());
    assert_eq!(
        histograms.samples("Enterprise.EncryptedCache.KeyReencryptionSuccess"),
        vec![1]
    );

    // Verify that the new key can be decrypted with the new encryptor.
    let verify = make_encryptor("new_provider", 3, "new_provider");
    let decrypted = verify
        .decrypt_data(&returned_key, None)
        .expect("the re-encrypted key decrypts");
    assert_eq!(decrypted, vec![2u8; 32]);
}
