// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `dpapi_key_provider`. The C++ tests call the real DPAPI and OSCrypt.
//! Here `FakeDpapi` stands for `CryptProtectData` and `CryptUnprotectData`: it
//! decrypts only what it encrypted with the same machine key, and it checks
//! a tag. `FakeCipher` stands for AES-256-GCM. Neither is real cryptography.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use chromium_base::metrics::Histograms;
use chromium_base::strings::base64_encode;
use chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm;
use components_services_s1::os_crypt_async::browser::key_provider::{
    KeyCallback, KeyError, KeyProvider,
};
use components_services_s1::os_crypt_async::browser::os_crypt_async::OSCryptAsync;
use components_services_s1::os_crypt_async::common::encryptor::{
    Cipher, DecryptFlags, Encryptor, Key,
};
use crypto_s1::reference::{digest, hmac, Alg};
use crypto_s1::secure_util::secure_mem_equal;

use super::*;

static RANDOM_COUNTER: AtomicU64 = AtomicU64::new(1);

const MAGIC: &[u8] = b"FAKE-DPAPI-1";
const MAC_LEN: usize = 32;
const MACHINE_KEY: &[u8] = b"machine key of the fake DPAPI";

/// The two pref calls of the local state. The clones share the same values.
#[derive(Clone, Default)]
struct FakeLocalState(Rc<RefCell<BTreeMap<String, String>>>);

impl FakeLocalState {
    fn set_string(&self, path: &str, value: &str) {
        self.0
            .borrow_mut()
            .insert(path.to_string(), value.to_string());
    }

    fn clear_pref(&self, path: &str) {
        self.0.borrow_mut().remove(path);
    }
}

impl LocalStatePrefs for FakeLocalState {
    fn has_pref_path(&self, path: &str) -> bool {
        self.0.borrow().contains_key(path)
    }

    fn get_string(&self, path: &str) -> String {
        self.0.borrow().get(path).cloned().unwrap_or_default()
    }
}

/// The DPAPI of one user. Its ciphertext is the magic, the XOR with a
/// keystream, and a tag over those bytes. The tag is checked before decryption.
#[derive(Clone, Copy, Default)]
struct FakeDpapi;

fn fake_keystream(data_len: usize) -> Vec<u8> {
    let mut stream = Vec::with_capacity(data_len);
    let mut block = 0u64;
    while stream.len() < data_len {
        let mut input = MACHINE_KEY.to_vec();
        input.extend_from_slice(&block.to_le_bytes());
        stream.extend(digest(Alg::Sha256, &input));
        block += 1;
    }
    stream.truncate(data_len);
    stream
}

/// `CryptProtectData` of the fake.
fn fake_protect(plaintext: &[u8]) -> Vec<u8> {
    let body: Vec<u8> = plaintext
        .iter()
        .zip(fake_keystream(plaintext.len()))
        .map(|(p, k)| p ^ k)
        .collect();
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&body);
    let tag = hmac(Alg::Sha256, MACHINE_KEY, &out);
    out.extend_from_slice(&tag[..MAC_LEN]);
    out
}

impl DpapiUnprotect for FakeDpapi {
    fn unprotect_data(&self, ciphertext: &[u8]) -> Option<Vec<u8>> {
        let rest = ciphertext.strip_prefix(MAGIC)?;
        let split = rest.len().checked_sub(MAC_LEN)?;
        let (body, tag) = rest.split_at(split);
        let mut authenticated = MAGIC.to_vec();
        authenticated.extend_from_slice(body);
        let expected = hmac(Alg::Sha256, MACHINE_KEY, &authenticated);
        if !secure_mem_equal(tag, &expected[..MAC_LEN]) {
            return None;
        }
        Some(
            body.iter()
                .zip(fake_keystream(body.len()))
                .map(|(c, k)| c ^ k)
                .collect(),
        )
    }
}

/// A stand-in for AES-256-GCM, for the tests only. It has the properties that
/// the encryptor relies on: a wrong key, nonce or tag fails to open.
struct FakeCipher;

fn xor_keystream(key: &[u8], nonce: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for (index, chunk) in data.chunks(32).enumerate() {
        let mut input = key.to_vec();
        input.extend_from_slice(nonce);
        input.extend_from_slice(&(index as u64).to_le_bytes());
        let stream = digest(Alg::Sha256, &input);
        out.extend(chunk.iter().zip(stream.iter()).map(|(a, b)| a ^ b));
    }
    out
}

fn fake_gcm_tag(key: &[u8], nonce: &[u8], body: &[u8]) -> Vec<u8> {
    let mut input = nonce.to_vec();
    input.extend_from_slice(body);
    hmac(Alg::Sha256, key, &input)[..16].to_vec()
}

impl Cipher for FakeCipher {
    fn aes_256_gcm_seal(&self, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
        let mut out = xor_keystream(key, nonce, plaintext);
        let tag = fake_gcm_tag(key, nonce, &out);
        out.extend_from_slice(&tag);
        out
    }

    fn aes_256_gcm_open(&self, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
        let split = ciphertext.len().checked_sub(16)?;
        let (body, tag) = ciphertext.split_at(split);
        if !secure_mem_equal(tag, &fake_gcm_tag(key, nonce, body)) {
            return None;
        }
        Some(xor_keystream(key, nonce, body))
    }

    fn aes_128_cbc_encrypt(&self, _key: &[u8], _iv: &[u8], _plaintext: &[u8]) -> Vec<u8> {
        Vec::new()
    }

    fn aes_128_cbc_decrypt(&self, _key: &[u8], _iv: &[u8], _ciphertext: &[u8]) -> Option<Vec<u8>> {
        None
    }

    fn random_bytes(&self, out: &mut [u8]) {
        for byte in out.iter_mut() {
            let n = RANDOM_COUNTER.fetch_add(1, Ordering::Relaxed);
            *byte = (n.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 24) as u8;
        }
    }
}

/// A key provider with a new random key each time. It is not used for
/// decryption of data that the DPAPI provider encrypted.
struct RandomKeyProvider {
    use_for_encryption: bool,
}

impl RandomKeyProvider {
    fn new(use_for_encryption: bool) -> Self {
        Self { use_for_encryption }
    }
}

impl KeyProvider for RandomKeyProvider {
    fn get_key(&self, callback: KeyCallback) {
        let mut key = vec![0u8; Key::AES256_GCM_KEY_SIZE];
        FakeCipher.random_bytes(&mut key);
        callback("_".to_string(), Ok(Key::new(&key, Algorithm::kAES256GCM)));
    }

    fn use_for_encryption(&self) -> bool {
        self.use_for_encryption
    }
}

/// The DPAPI key provider of a test, which reads `prefs`.
fn dpapi_provider(prefs: &FakeLocalState, histograms: &Histograms) -> Box<dyn KeyProvider> {
    Box::new(DPAPIKeyProvider::new(
        Rc::new(prefs.clone()),
        FakeDpapi,
        histograms.clone(),
    ))
}

/// `GetInstanceSync`: the encryptor of `factory`, which is ready when this
/// returns.
fn get_instance_sync(factory: &OSCryptAsync) -> Arc<Encryptor> {
    let slot: Rc<RefCell<Option<Arc<Encryptor>>>> = Rc::new(RefCell::new(None));
    let slot_in_callback = Rc::clone(&slot);
    factory.get_instance(Box::new(move |encryptor| {
        *slot_in_callback.borrow_mut() = Some(encryptor);
    }));
    let encryptor = slot.borrow_mut().take();
    encryptor.expect("the encryptor is ready")
}

/// The fixture of the C++ `DPAPIKeyProviderTestBase`.
struct Fixture {
    prefs: FakeLocalState,
    histograms: Histograms,
    expected_histogram: Option<KeyStatus>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            prefs: FakeLocalState::default(),
            histograms: Histograms::default(),
            expected_histogram: Some(KeyStatus::Success),
        }
    }

    /// The fixture of the C++ `DPAPIKeyProviderTest`: a DPAPI key is stored.
    fn with_dpapi_key() -> Self {
        let fixture = Self::new();
        let key: Vec<u8> = (0u8..32).collect();
        let mut encrypted_key = DPAPI_KEY_PREFIX.to_vec();
        encrypted_key.extend_from_slice(&fake_protect(&key));
        fixture.prefs.set_string(
            OS_CRYPT_ENCRYPTED_KEY_PREF_NAME,
            &base64_encode(&encrypted_key),
        );
        fixture
    }

    fn get_instance_with_dpapi(&self) -> Arc<Encryptor> {
        let factory = OSCryptAsync::new(
            vec![(10, dpapi_provider(&self.prefs, &self.histograms))],
            Arc::new(FakeCipher),
            self.histograms.clone(),
        );
        get_instance_sync(&factory)
    }

    /// `TearDown`: the status histogram was recorded once, with the expected value.
    fn verify_histogram(&self) {
        if let Some(expected) = self.expected_histogram {
            assert_eq!(
                self.histograms
                    .count("OSCrypt.DPAPIProvider.Status", expected as i64),
                1
            );
        }
    }
}

#[test]
fn basic() {
    let fixture = Fixture::with_dpapi_key();
    let encryptor = fixture.get_instance_with_dpapi();
    assert!(encryptor.is_encryption_available());
    assert!(encryptor.is_decryption_available());

    let plaintext = b"secrets";
    let mut ciphertext = Vec::new();
    assert!(encryptor.encrypt_string_to(plaintext, &mut ciphertext));
    let mut decrypted = Vec::new();
    assert!(encryptor.decrypt_string(&ciphertext, &mut decrypted, None));
    assert_eq!(plaintext.as_slice(), decrypted.as_slice());
    fixture.verify_histogram();
}

#[test]
fn should_reencrypt() {
    let mut fixture = Fixture::with_dpapi_key();
    let mut ciphertext = Vec::new();
    // This test re-initializes the DPAPIKeyProvider a few times, so ignore
    // histogram results. These histograms are tested elsewhere.
    fixture.expected_histogram = None;
    {
        let encryptor = fixture.get_instance_with_dpapi();
        assert!(encryptor.encrypt_string_to(b"oscryptsecrets", &mut ciphertext));
    }
    {
        let encryptor = fixture.get_instance_with_dpapi();
        let mut flags = DecryptFlags::default();
        let mut plaintext = Vec::new();
        assert!(encryptor.decrypt_string(&ciphertext, &mut plaintext, Some(&mut flags)));
        // This should not require re-encryption because the only provider
        // registered, the DPAPI one, successfully decrypted the data, even though
        // it was originally encrypted by OSCrypt Sync.
        assert!(!flags.should_reencrypt);
    }
    {
        let factory = OSCryptAsync::new(
            vec![(15, Box::new(RandomKeyProvider::new(true)))],
            Arc::new(FakeCipher),
            fixture.histograms.clone(),
        );
        let encryptor = get_instance_sync(&factory);
        let mut flags = DecryptFlags::default();
        let mut plaintext = Vec::new();
        assert!(!encryptor.decrypt_string(&ciphertext, &mut plaintext, Some(&mut flags)));
        // In fact, without fallback, this just fails to decrypt.
    }
    {
        let factory = OSCryptAsync::new(
            vec![
                (10, dpapi_provider(&fixture.prefs, &fixture.histograms)),
                (15, Box::new(RandomKeyProvider::new(true))),
            ],
            Arc::new(FakeCipher),
            fixture.histograms.clone(),
        );
        let encryptor = get_instance_sync(&factory);
        let mut flags = DecryptFlags::default();
        let mut plaintext = Vec::new();
        assert!(encryptor.decrypt_string(&ciphertext, &mut plaintext, Some(&mut flags)));
        // This decryption used the DPAPI key provider, but there is also a
        // RandomKeyProvider registered so data should be re-encrypted.
        assert!(flags.should_reencrypt);
    }
    {
        let factory = OSCryptAsync::new(
            vec![
                (10, dpapi_provider(&fixture.prefs, &fixture.histograms)),
                (15, Box::new(RandomKeyProvider::new(false))),
            ],
            Arc::new(FakeCipher),
            fixture.histograms.clone(),
        );
        let encryptor = get_instance_sync(&factory);
        let mut flags = DecryptFlags::default();
        let mut plaintext = Vec::new();
        assert!(encryptor.decrypt_string(&ciphertext, &mut plaintext, Some(&mut flags)));
        // This decryption used the DPAPI key provider. The RandomKeyProvider is not
        // to be used for encryption, so the data can remain encrypted OSCrypt Sync
        // compatible.
        assert!(!flags.should_reencrypt);
    }
    {
        let factory = OSCryptAsync::new(
            vec![
                (10, dpapi_provider(&fixture.prefs, &fixture.histograms)),
                (5, Box::new(RandomKeyProvider::new(true))),
            ],
            Arc::new(FakeCipher),
            fixture.histograms.clone(),
        );
        let encryptor = get_instance_sync(&factory);
        let mut flags = DecryptFlags::default();
        let mut plaintext = Vec::new();
        assert!(encryptor.decrypt_string(&ciphertext, &mut plaintext, Some(&mut flags)));
        // In this test, both key providers are enabled for encryption but the
        // RandomKeyProvider is a lower precedence than the DPAPI key provider, so
        // will not be the default for encryption, therefore since the data is
        // already encrypted with DPAPI, a re-encryption should not be requested.
        assert!(!flags.should_reencrypt);
    }
    {
        let factory = OSCryptAsync::new(
            vec![(10, dpapi_provider(&fixture.prefs, &fixture.histograms))],
            Arc::new(FakeCipher),
            fixture.histograms.clone(),
        );
        let encryptor = get_instance_sync(&factory);
        let dpapi_ciphertext = fake_protect(b"dpapisecret");
        let mut flags = DecryptFlags::default();
        let mut plaintext = Vec::new();
        // Without OSCrypt/sync fallback, raw pre-m79 DPAPI ciphertext (no provider
        // tag) cannot be routed to a key and decryption should fail.
        assert!(!encryptor.decrypt_string(&dpapi_ciphertext, &mut plaintext, Some(&mut flags)));
        assert!(!flags.should_reencrypt);
    }
}

// Only test a few scenarios here, just to verify the error histogram is always
// logged.
#[test]
fn os_crypt_not_init() {
    let mut fixture = Fixture::with_dpapi_key();
    fixture.prefs.clear_pref(OS_CRYPT_ENCRYPTED_KEY_PREF_NAME);
    let encryptor = fixture.get_instance_with_dpapi();

    // Encryption is not available because no key was loaded.
    assert!(!encryptor.is_encryption_available());
    assert!(!encryptor.is_decryption_available());
    fixture.expected_histogram = Some(KeyStatus::KeyNotFound);
    fixture.verify_histogram();
}

#[test]
fn os_crypt_bad_key_header() {
    let mut fixture = Fixture::with_dpapi_key();
    fixture
        .prefs
        .set_string(OS_CRYPT_ENCRYPTED_KEY_PREF_NAME, "badkeybadkey");
    let _encryptor = fixture.get_instance_with_dpapi();
    fixture.expected_histogram = Some(KeyStatus::InvalidKeyHeader);
    fixture.verify_histogram();
}

#[test]
fn no_os_crypt() {
    let mut fixture = Fixture::new();
    let encryptor = fixture.get_instance_with_dpapi();
    assert!(!encryptor.is_encryption_available());
    assert!(!encryptor.is_decryption_available());
    fixture.expected_histogram = Some(KeyStatus::KeyNotFound);
    fixture.verify_histogram();
}

#[test]
fn dpapi_failing() {
    // This first part obtains an encryptor with the DPAPI Key provider, then
    // encrypts some data with it.
    let mut fixture = Fixture::with_dpapi_key();
    let ciphertext;
    {
        let encryptor = fixture.get_instance_with_dpapi();
        ciphertext = encryptor.encrypt_string(b"secret").expect("encrypted");
    }

    // Now, break the DPAPI key provider by storing a key that will not decrypt
    // with DPAPI.
    fixture.prefs.set_string(
        OS_CRYPT_ENCRYPTED_KEY_PREF_NAME,
        &base64_encode(b"DPAPIBadKey"),
    );
    fixture.expected_histogram = Some(KeyStatus::DpapiDecryptFailure);
    {
        let encryptor = fixture.get_instance_with_dpapi();
        let mut flags = DecryptFlags::default();
        // Decryption should now fail as no key is available.
        let decrypted = encryptor.decrypt_data(&ciphertext, Some(&mut flags));
        assert!(decrypted.is_none());
        assert!(flags.temporarily_unavailable);
    }
    fixture.verify_histogram();
}

#[test]
fn key_error_for_dpapi_decrypt_failure_is_temporary() {
    let fixture = Fixture::with_dpapi_key();
    fixture.prefs.set_string(
        OS_CRYPT_ENCRYPTED_KEY_PREF_NAME,
        &base64_encode(b"DPAPIBadKey"),
    );
    let provider = DPAPIKeyProvider::new(
        Rc::new(fixture.prefs.clone()),
        FakeDpapi,
        fixture.histograms.clone(),
    );
    let result: Rc<RefCell<Option<Result<(), KeyError>>>> = Rc::new(RefCell::new(None));
    let slot = Rc::clone(&result);
    provider.get_key(Box::new(move |tag, key| {
        assert_eq!(tag, "v10");
        *slot.borrow_mut() = Some(key.map(|_| ()));
    }));
    assert_eq!(
        *result.borrow(),
        Some(Err(KeyError::TemporarilyUnavailable))
    );
    assert!(provider.use_for_encryption());
    assert_eq!(
        fixture
            .histograms
            .count(STATUS_HISTOGRAM, KeyStatus::DpapiDecryptFailure as i64),
        1
    );
    assert_eq!(KEY_STATUS_MAX_VALUE, KeyStatus::InvalidKeyLength as i64);
}
