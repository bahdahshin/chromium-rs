// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/preferences/tracked/pref_hash_store_impl_unittest.cc`.
//!
//! The encryptor of these tests uses a test cipher that is defined in this
//! file, not `os_crypt_async`'s AES-256-GCM: it is an HMAC-SHA-256 keystream
//! with an HMAC tag, so a ciphertext that was made with another key, or that
//! was changed, fails to open in the same way.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::{base64_decode, base64_encode};
use chromium_base::value::{Dict, Value};
use chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm;
use chromium_mojom::services::preferences::public::mojom::tracked_preference_validation_delegate::TrackedPreferenceValidationDelegate_ValueState as ValueState;
use components_services_s1::os_crypt_async::common::encryptor::{Cipher, Encryptor, Key, KeyRing};
use crypto_s1::reference::{hmac, Alg, ReferencePrimitives};
use services_preferences_tracked_1::dictionary_hash_store_contents::DictionaryHashStoreContents;
use services_preferences_tracked_1::features::{
    DISALLOW_LEGACY_PREF_MAC_FALLBACK, TREAT_UNDECRYPTABLE_ENCRYPTED_HASH_AS_MISSING,
};
use services_preferences_tracked_1::hash_store_contents::HashStoreContents;
use services_preferences_tracked_1::pref_hash_calculator::PrefHashCalculator;
use services_preferences_tracked_1::pref_hash_store::PrefHashStore;
use services_preferences_tracked_1::pref_hash_store_transaction::PrefHashStoreTransaction;

use super::{filter_encrypted_hashes_recursive, PrefHashStoreImpl};

const SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM: &str =
    "Settings.TrackedPreferences.SuperAuthenticatorCalculated";
const SUPER_ENCRYPTED_HASH_RESULT_HISTOGRAM: &str =
    "Settings.TrackedPreferenceSuperEncryptedHashResult3";
const KEY_LOSS_UNDECRYPTABLE_HISTOGRAM: &str =
    "Settings.TrackedPreferences.EncryptedHashKeyLoss.Undecryptable";

// Values of the SuperEncryptedHashResult enum.
const SUPER_ENCRYPTED_HASH_MATCH: i64 = 0;
const SUPER_ENCRYPTED_HASH_MISMATCH: i64 = 1;
const SUPER_ENCRYPTED_HASH_UNDECRYPTABLE: i64 = 3;

/// The key of `test_encryptor` in the tests. Its provider is "k1".
const KEY_A: [u8; 32] = [0x11; 32];
/// The key of `rotated_encryptor`: the same provider, but another key, as if
/// the OS key had been recreated.
const KEY_ROTATED: [u8; 32] = [0x22; 32];
/// A key for tests that need a second key.
const KEY_B: [u8; 32] = [0x33; 32];

/// The seed of the stores: 32 NUL bytes, as in the C++ tests.
fn null_seed() -> String {
    "\0".repeat(32)
}

// ---------------------------------------------------------------------------
// Test cipher and encryptors.

/// Authenticated test cipher. `aes_256_gcm_seal` makes the ciphertext with an
/// HMAC-SHA-256 keystream and appends a 16-byte HMAC tag over the nonce and the
/// ciphertext.
struct TestCipher;

thread_local! {
    static RANDOM_COUNTER: Cell<u64> = const { Cell::new(0) };
}

/// XORs `data` with a keystream derived from `key` and `nonce`.
fn keystream_xor(key: &[u8], nonce: &[u8], data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(data.len());
    for (index, chunk) in data.chunks(32).enumerate() {
        let mut message = b"keystream".to_vec();
        message.extend_from_slice(nonce);
        message.extend_from_slice(&u32::try_from(index).unwrap_or(u32::MAX).to_le_bytes());
        let block = hmac(Alg::Sha256, key, &message);
        out.extend(chunk.iter().zip(block).map(|(byte, mask)| byte ^ mask));
    }
    out
}

fn gcm_tag(key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Vec<u8> {
    let mut message = b"tag".to_vec();
    message.extend_from_slice(nonce);
    message.extend_from_slice(ciphertext);
    hmac(Alg::Sha256, key, &message)[..16].to_vec()
}

impl Cipher for TestCipher {
    fn aes_256_gcm_seal(&self, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
        let ciphertext = keystream_xor(key, nonce, plaintext);
        let tag = gcm_tag(key, nonce, &ciphertext);
        let mut sealed = ciphertext;
        sealed.extend_from_slice(&tag);
        sealed
    }

    fn aes_256_gcm_open(&self, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
        let split = ciphertext.len().checked_sub(16)?;
        let (body, tag) = ciphertext.split_at(split);
        if gcm_tag(key, nonce, body) != tag {
            return None;
        }
        Some(keystream_xor(key, nonce, body))
    }

    fn aes_128_cbc_encrypt(&self, key: &[u8], iv: &[u8], plaintext: &[u8]) -> Vec<u8> {
        keystream_xor(key, iv, plaintext)
    }

    fn aes_128_cbc_decrypt(&self, key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
        Some(keystream_xor(key, iv, ciphertext))
    }

    fn random_bytes(&self, out: &mut [u8]) {
        for chunk in out.chunks_mut(32) {
            let counter = RANDOM_COUNTER.with(|counter| {
                let next = counter.get().wrapping_add(1);
                counter.set(next);
                next
            });
            let block = hmac(Alg::Sha256, b"random", &counter.to_le_bytes());
            chunk.copy_from_slice(&block[..chunk.len()]);
        }
    }
}

/// A provider of the test encryptor, as `OSCryptAsync` would list it.
struct ProviderSpec {
    tag: &'static str,
    /// `None` means the key is temporarily unavailable.
    key: Option<[u8; 32]>,
    use_for_encryption: bool,
}

fn provider(tag: &'static str, key: Option<[u8; 32]>) -> ProviderSpec {
    ProviderSpec {
        tag,
        key,
        use_for_encryption: true,
    }
}

/// Builds an encryptor with `specs`. The first provider that is used for
/// encryption is the one that encrypts, as in `OSCryptAsync`.
fn make_encryptor(specs: &[ProviderSpec]) -> Arc<Encryptor> {
    let mut keys = KeyRing::new();
    let mut provider_for_encryption = "";
    for spec in specs {
        let key = spec.key.map(|key| Key::new(&key, Algorithm::kAES256GCM));
        keys.insert(spec.tag.to_owned(), key);
        if spec.use_for_encryption && provider_for_encryption.is_empty() {
            provider_for_encryption = spec.tag;
        }
    }
    Arc::new(Encryptor::new(
        keys,
        provider_for_encryption,
        Arc::new(TestCipher),
    ))
}

fn test_encryptor() -> Arc<Encryptor> {
    make_encryptor(&[provider("k1", Some(KEY_A))])
}

fn rotated_encryptor() -> Arc<Encryptor> {
    make_encryptor(&[provider("k1", Some(KEY_ROTATED))])
}

// ---------------------------------------------------------------------------
// Helpers for values, dictionaries and histograms.

fn sv(text: &str) -> Value {
    Value::String(text.to_owned())
}

fn dict_of(pairs: &[(&str, &str)]) -> Dict {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_owned(), sv(value)))
        .collect()
}

fn str_of(dict: &Dict, key: &str) -> String {
    dict.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

fn sorted(mut keys: Vec<String>) -> Vec<String> {
    keys.sort();
    keys
}

fn get_enc_key(path: &str) -> String {
    format!("{path}_encrypted_hash")
}

fn expect_total_count(histograms: &Histograms, name: &str, count: usize) {
    assert_eq!(histograms.total(name), count, "total count of {name}");
}

fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64, count: usize) {
    assert_eq!(
        histograms.samples(name),
        vec![sample; count],
        "samples of {name}"
    );
}

fn store_with(
    use_super_hmac: bool,
    use_super_encrypted_hash: bool,
    features: FeatureList,
    histograms: Histograms,
) -> PrefHashStoreImpl {
    PrefHashStoreImpl::new(
        &null_seed(),
        use_super_hmac,
        use_super_encrypted_hash,
        Rc::new(ReferencePrimitives),
        features,
        histograms,
    )
}

fn default_store(use_super_hmac: bool, use_super_encrypted_hash: bool) -> PrefHashStoreImpl {
    store_with(
        use_super_hmac,
        use_super_encrypted_hash,
        FeatureList::default(),
        Histograms::default(),
    )
}

fn features_with(feature: &chromium_base::feature::Feature, enabled: bool) -> FeatureList {
    let mut features = FeatureList::default();
    features.set_enabled(feature, enabled);
    features
}

/// Runs `f` in a transaction on `storage`. The transaction ends when `f`
/// returns, so its effects on the storage are visible afterwards.
fn with_tx<R>(
    storage: &mut Dict,
    store: &PrefHashStoreImpl,
    encryptor: Option<Arc<Encryptor>>,
    f: impl FnOnce(&mut dyn PrefHashStoreTransaction) -> R,
) -> R {
    let mut contents = DictionaryHashStoreContents::new(storage);
    let mut transaction = store.begin_transaction(&mut contents, encryptor);
    f(transaction.as_mut())
}

/// The fixture of the tests without an encryptor.
struct Fixture {
    storage: Dict,
    histograms: Histograms,
}

impl Fixture {
    fn new() -> Self {
        Self {
            storage: Dict::new(),
            histograms: Histograms::default(),
        }
    }

    fn contents(&mut self) -> DictionaryHashStoreContents<'_> {
        DictionaryHashStoreContents::new(&mut self.storage)
    }

    fn tx<R>(
        &mut self,
        store: &PrefHashStoreImpl,
        f: impl FnOnce(&mut dyn PrefHashStoreTransaction) -> R,
    ) -> R {
        with_tx(&mut self.storage, store, None, f)
    }
}

/// `DictionaryHashStoreContents` that does not support super authenticators,
/// like the Windows registry store.
struct NonSuperContents<'a> {
    inner: DictionaryHashStoreContents<'a>,
}

impl HashStoreContents for NonSuperContents<'_> {
    fn is_copyable(&self) -> bool {
        self.inner.is_copyable()
    }

    fn make_copy(&self) -> Box<dyn HashStoreContents> {
        self.inner.make_copy()
    }

    fn get_uma_suffix(&self) -> &'static str {
        self.inner.get_uma_suffix()
    }

    fn reset(&mut self) {
        self.inner.reset();
    }

    fn get_atomic_pref_authenticator(&self, path: &str) -> Option<String> {
        self.inner.get_atomic_pref_authenticator(path)
    }

    fn get_split_pref_authenticators(&self, path: &str) -> Option<BTreeMap<String, String>> {
        self.inner.get_split_pref_authenticators(path)
    }

    fn set_atomic_pref_authenticator(&mut self, path: &str, value: &str) {
        self.inner.set_atomic_pref_authenticator(path, value);
    }

    fn set_split_pref_authenticator(&mut self, path: &str, split_path: &str, value: &str) {
        self.inner
            .set_split_pref_authenticator(path, split_path, value);
    }

    fn import_authenticator(&mut self, path: &str, in_value: &Value) {
        self.inner.import_authenticator(path, in_value);
    }

    fn remove_authenticator(&mut self, path: &str) -> bool {
        self.inner.remove_authenticator(path)
    }

    fn supports_super_authenticator(&self) -> bool {
        false
    }

    fn get_contents(&self) -> Option<&Dict> {
        self.inner.get_contents()
    }

    fn get_super_hmac(&self) -> String {
        self.inner.get_super_hmac()
    }

    fn set_super_hmac(&mut self, super_hmac: &str) {
        self.inner.set_super_hmac(super_hmac);
    }

    fn get_super_encrypted_hash(&self) -> String {
        self.inner.get_super_encrypted_hash()
    }

    fn set_super_encrypted_hash(&mut self, super_encrypted_hash: &str) {
        self.inner.set_super_encrypted_hash(super_encrypted_hash);
    }
}

// ---------------------------------------------------------------------------
// Tests of the store without an encryptor.

#[test]
fn compute_hmac() {
    let string_1 = sv("string1");
    let string_2 = sv("string2");
    let store = default_store(true, true);

    let computed_hmac_1 = store.compute_hmac("path1", Some(&string_1));
    let computed_hmac_2 = store.compute_hmac("path1", Some(&string_2));
    let computed_hmac_3 = store.compute_hmac("path2", Some(&string_1));

    // Quick sanity checks here, see pref_hash_calculator_unittest.cc for more
    // complete tests.
    assert_eq!(
        computed_hmac_1,
        store.compute_hmac("path1", Some(&string_1))
    );
    assert_ne!(computed_hmac_1, computed_hmac_2);
    assert_ne!(computed_hmac_1, computed_hmac_3);
    assert_eq!(64, computed_hmac_1.len());
}

#[test]
fn compute_split_hmacs() {
    let dict = dict_of(&[
        ("a", "string1"),
        ("b", "string2"),
        // Verify that dictionary keys can contain a '.' delimiter.
        ("http://www.example.com", "string3"),
    ]);
    let store = default_store(true, true);

    let computed_hmacs = store.compute_split_hmacs("foo.bar", Some(&dict));

    let mac_1 = str_of(&computed_hmacs, "a");
    let mac_2 = str_of(&computed_hmacs, "b");
    let mac_3 = str_of(&computed_hmacs, "http://www.example.com");
    assert_eq!(3, computed_hmacs.len());

    let string_1 = sv("string1");
    let string_2 = sv("string2");
    let string_3 = sv("string3");
    assert_eq!(store.compute_hmac("foo.bar.a", Some(&string_1)), mac_1);
    assert_eq!(store.compute_hmac("foo.bar.b", Some(&string_2)), mac_2);
    assert_eq!(
        store.compute_hmac("foo.bar.http://www.example.com", Some(&string_3)),
        mac_3
    );
}

#[test]
fn compute_null_split_hmacs() {
    let store = default_store(true, true);
    let computed_hmacs = store.compute_split_hmacs("foo.bar", None);
    assert!(computed_hmacs.is_empty());
}

#[test]
fn filter_encrypted_hashes_recursive_test() {
    let mut src = Dict::new();
    src.insert("pref1".to_owned(), sv("value1"));
    src.insert("pref2_encrypted_hash".to_owned(), sv("hash2"));

    let mut nested = Dict::new();
    nested.insert("pref3".to_owned(), sv("value3"));
    nested.insert("pref4_encrypted_hash".to_owned(), sv("hash4"));
    src.insert("nested".to_owned(), Value::Dict(nested));

    let mut dest = Dict::new();
    filter_encrypted_hashes_recursive(&src, &mut dest);

    assert!(!dest.contains_key("pref1"));
    assert_eq!(Some(&sv("hash2")), dest.get("pref2_encrypted_hash"));

    let Some(Value::Dict(dest_nested)) = dest.get("nested") else {
        panic!("nested must be a dictionary");
    };
    assert!(!dest_nested.contains_key("pref3"));
    assert_eq!(Some(&sv("hash4")), dest_nested.get("pref4_encrypted_hash"));
}

#[test]
fn atomic_hash_store_and_check() {
    let mut fixture = Fixture::new();
    let string_1 = sv("string1");
    let string_2 = sv("string2");

    {
        // 32 NULL bytes is the seed that was used to generate the legacy hash.
        let store = default_store(true, true);
        fixture.tx(&store, |tx| {
            // Only NULL should be trusted in the absence of a hash.
            assert_eq!(
                ValueState::UNTRUSTED_UNKNOWN_VALUE,
                tx.check_value("path1", Some(&string_1), None)
            );
            assert_eq!(
                ValueState::TRUSTED_NULL_VALUE,
                tx.check_value("path1", None, None)
            );

            tx.store_hmac("path1", Some(&string_1));
            assert_eq!(
                ValueState::UNCHANGED_HMAC,
                tx.check_value("path1", Some(&string_1), None)
            );
            assert_eq!(
                ValueState::CLEARED_HMAC,
                tx.check_value("path1", None, None)
            );
            tx.store_hmac("path1", None);
            assert_eq!(
                ValueState::UNCHANGED_HMAC,
                tx.check_value("path1", None, None)
            );
            assert_eq!(
                ValueState::CHANGED_HMAC,
                tx.check_value("path1", Some(&string_2), None)
            );

            let dict_val = Value::Dict(dict_of(&[
                ("a", "foo"),
                ("d", "bad"),
                ("b", "bar"),
                ("c", "baz"),
            ]));
            tx.store_hmac("path1", Some(&dict_val));
            assert_eq!(
                ValueState::UNCHANGED_HMAC,
                tx.check_value("path1", Some(&dict_val), None)
            );
        });
    }

    assert!(!fixture.contents().get_super_hmac().is_empty());

    {
        // |pref_hash_store| should trust its initial hashes dictionary and thus
        // trust new unknown values.
        let store = default_store(true, true);
        fixture.tx(&store, |tx| {
            assert_eq!(
                ValueState::TRUSTED_UNKNOWN_VALUE,
                tx.check_value("new_path", Some(&string_1), None)
            );
            assert_eq!(
                ValueState::TRUSTED_UNKNOWN_VALUE,
                tx.check_value("new_path", Some(&string_2), None)
            );
            assert_eq!(
                ValueState::TRUSTED_NULL_VALUE,
                tx.check_value("new_path", None, None)
            );
        });
    }

    // Manually corrupt the super HMAC.
    fixture.contents().set_super_hmac(&"A".repeat(64));

    {
        // |pref_hash_store| should no longer trust its initial hashes dictionary
        // and thus shouldn't trust non-NULL unknown values.
        let store = default_store(true, true);
        fixture.tx(&store, |tx| {
            assert_eq!(
                ValueState::UNTRUSTED_UNKNOWN_VALUE,
                tx.check_value("new_path", Some(&string_1), None)
            );
            assert_eq!(
                ValueState::UNTRUSTED_UNKNOWN_VALUE,
                tx.check_value("new_path", Some(&string_2), None)
            );
            assert_eq!(
                ValueState::TRUSTED_NULL_VALUE,
                tx.check_value("new_path", None, None)
            );
        });
    }
}

#[test]
fn import_export_operations() {
    let mut fixture = Fixture::new();
    let string_1 = sv("string1");
    let string_2 = sv("string2");
    let store = default_store(true, true);

    // Initial state: no super HMAC.
    fixture.tx(&store, |tx| {
        assert!(!tx.is_super_hmac_valid());

        assert!(!tx.has_authenticator("path1"));

        // Storing a hash will stamp the super HMAC.
        tx.store_hmac("path1", Some(&string_1));

        assert!(tx.has_authenticator("path1"));
        assert_eq!(
            ValueState::UNCHANGED_HMAC,
            tx.check_value("path1", Some(&string_1), None)
        );
        assert_eq!(
            ValueState::CHANGED_HMAC,
            tx.check_value("path1", Some(&string_2), None)
        );
    });

    // Make a copy of the stored hash for future use.
    let path_1_string_1_hash_copy = fixture
        .contents()
        .get_contents()
        .and_then(|contents| contents.get("path1"))
        .cloned()
        .expect("path1 is stored");

    // Verify that the super HMAC was stamped.
    fixture.tx(&store, |tx| {
        assert!(tx.is_super_hmac_valid());
        assert!(tx.has_authenticator("path1"));

        // Clearing the hash should preserve validity.
        tx.clear_authenticators("path1");

        // The effects of the clear should be immediately visible.
        assert!(!tx.has_authenticator("path1"));
        assert_eq!(
            ValueState::TRUSTED_NULL_VALUE,
            tx.check_value("path1", None, None)
        );
        assert_eq!(
            ValueState::TRUSTED_UNKNOWN_VALUE,
            tx.check_value("path1", Some(&string_1), None)
        );
    });

    // Verify that validity was preserved and that the clear took effect.
    fixture.tx(&store, |tx| {
        assert!(tx.is_super_hmac_valid());
        assert!(!tx.has_authenticator("path1"));
    });

    // Invalidate the super HMAC.
    fixture.contents().set_super_hmac("");

    fixture.tx(&store, |tx| {
        assert!(!tx.is_super_hmac_valid());
        assert!(!tx.has_authenticator("path1"));

        // An import should preserve invalidity.
        tx.import_auth_data("path1", &path_1_string_1_hash_copy);

        assert!(tx.has_authenticator("path1"));

        // The imported hash should be usable for validating the original value.
        assert_eq!(
            ValueState::UNCHANGED_HMAC,
            tx.check_value("path1", Some(&string_1), None)
        );
    });

    // Verify that invalidity was preserved and that the import took effect.
    fixture.tx(&store, |tx| {
        assert!(!tx.is_super_hmac_valid());
        assert!(tx.has_authenticator("path1"));
        assert_eq!(
            ValueState::UNCHANGED_HMAC,
            tx.check_value("path1", Some(&string_1), None)
        );

        // After clearing the hash, non-null values are UNTRUSTED_UNKNOWN.
        tx.clear_authenticators("path1");

        assert_eq!(
            ValueState::TRUSTED_NULL_VALUE,
            tx.check_value("path1", None, None)
        );
        assert_eq!(
            ValueState::UNTRUSTED_UNKNOWN_VALUE,
            tx.check_value("path1", Some(&string_1), None)
        );
    });

    fixture.tx(&store, |tx| {
        assert!(!tx.is_super_hmac_valid());

        // Test StampSuperHmac.
        tx.stamp_super_hmac();
    });

    // Verify that the store is now valid.
    fixture.tx(&store, |tx| {
        assert!(tx.is_super_hmac_valid());

        // Store the hash of a different value to test an "over-import".
        tx.store_hmac("path1", Some(&string_2));
        assert_eq!(
            ValueState::CHANGED_HMAC,
            tx.check_value("path1", Some(&string_1), None)
        );
        assert_eq!(
            ValueState::UNCHANGED_HMAC,
            tx.check_value("path1", Some(&string_2), None)
        );
    });

    fixture.tx(&store, |tx| {
        assert!(tx.is_super_hmac_valid());

        // "Over-import". An import should preserve validity.
        tx.import_auth_data("path1", &path_1_string_1_hash_copy);
        assert_eq!(
            ValueState::UNCHANGED_HMAC,
            tx.check_value("path1", Some(&string_1), None)
        );
        assert_eq!(
            ValueState::CHANGED_HMAC,
            tx.check_value("path1", Some(&string_2), None)
        );
    });

    // Verify that validity was preserved and the "over-import" took effect.
    fixture.tx(&store, |tx| {
        assert!(tx.is_super_hmac_valid());
        assert_eq!(
            ValueState::UNCHANGED_HMAC,
            tx.check_value("path1", Some(&string_1), None)
        );
        assert_eq!(
            ValueState::CHANGED_HMAC,
            tx.check_value("path1", Some(&string_2), None)
        );
    });
}

#[test]
fn super_hmac_disabled() {
    let mut fixture = Fixture::new();
    let string_1 = sv("string1");
    let string_2 = sv("string2");

    {
        // Pass |use_super_hmac| => false.
        let store = default_store(false, false);
        fixture.tx(&store, |tx| {
            tx.store_hmac("path1", Some(&string_2));
            assert_eq!(
                ValueState::UNCHANGED_HMAC,
                tx.check_value("path1", Some(&string_2), None)
            );
        });
    }

    assert!(fixture.contents().get_super_hmac().is_empty());
    assert!(fixture.contents().get_super_encrypted_hash().is_empty());

    let store = default_store(false, false);
    fixture.tx(&store, |tx| {
        assert_eq!(
            ValueState::UNTRUSTED_UNKNOWN_VALUE,
            tx.check_value("new_path", Some(&string_1), None)
        );
    });
}

#[test]
fn super_encrypted_hash_disabled() {
    let mut fixture = Fixture::new();
    let string_1 = sv("string1");

    {
        // Pass |use_super_hmac| => true, |use_super_encrypted_hash| => false.
        let store = default_store(true, false);
        fixture.tx(&store, |tx| {
            tx.store_hmac("path1", Some(&string_1));
            assert_eq!(
                ValueState::UNCHANGED_HMAC,
                tx.check_value("path1", Some(&string_1), None)
            );
        });
    }

    // Super HMAC should be stored.
    assert!(!fixture.contents().get_super_hmac().is_empty());
    // SuperEncryptedHash should NOT be stored.
    assert!(fixture.contents().get_super_encrypted_hash().is_empty());
}

#[test]
fn split_hash_store_and_check() {
    let mut fixture = Fixture::new();
    let dict = dict_of(&[
        ("a", "to be replaced"),
        ("unchanged.path.with.dots", "same"),
        ("o", "old"),
    ]);
    let modified_dict = dict_of(&[
        ("a", "replaced"),
        ("unchanged.path.with.dots", "same"),
        ("c", "new"),
    ]);
    let empty_dict = Dict::new();
    let store = default_store(true, true);

    {
        fixture.tx(&store, |tx| {
            let mut invalid_keys = Vec::new();

            // No hashes stored yet and hashes dictionary is empty (and thus not
            // trusted).
            assert_eq!(
                ValueState::UNTRUSTED_UNKNOWN_VALUE,
                tx.check_split_value("path1", Some(&dict), &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());

            tx.store_split_hmac("path1", Some(&dict));

            // Verify match post storage.
            assert_eq!(
                ValueState::UNCHANGED_HMAC,
                tx.check_split_value("path1", Some(&dict), &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());

            // Verify new path is still unknown.
            assert_eq!(
                ValueState::UNTRUSTED_UNKNOWN_VALUE,
                tx.check_split_value("path2", Some(&dict), &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());

            // Verify NULL or empty dicts are declared as having been cleared.
            assert_eq!(
                ValueState::CLEARED_HMAC,
                tx.check_split_value("path1", None, &mut invalid_keys, None)
            );

            // invalid_keys should contain the keys that were removed.
            let expected_cleared_keys = sorted(vec![
                "a".to_owned(),
                "unchanged.path.with.dots".to_owned(),
                "o".to_owned(),
            ]);
            assert_eq!(expected_cleared_keys, sorted(invalid_keys.clone()));
            invalid_keys.clear();

            assert_eq!(
                ValueState::CLEARED_HMAC,
                tx.check_split_value("path1", Some(&empty_dict), &mut invalid_keys, None)
            );
            // The same keys should be reported as invalid/cleared for an empty dict.
            assert_eq!(expected_cleared_keys, sorted(invalid_keys.clone()));
            invalid_keys.clear();

            // Verify changes are properly detected.
            assert_eq!(
                ValueState::CHANGED_HMAC,
                tx.check_split_value("path1", Some(&modified_dict), &mut invalid_keys, None)
            );
            assert_eq!(
                sorted(vec!["a".to_owned(), "c".to_owned(), "o".to_owned()]),
                sorted(invalid_keys.clone())
            );
            invalid_keys.clear();

            // Verify |dict| still matches post check.
            assert_eq!(
                ValueState::UNCHANGED_HMAC,
                tx.check_split_value("path1", Some(&dict), &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());

            // Store hash for |modified_dict|.
            tx.store_split_hmac("path1", Some(&modified_dict));

            // Verify |modified_dict| is now the one that verifies correctly.
            assert_eq!(
                ValueState::UNCHANGED_HMAC,
                tx.check_split_value("path1", Some(&modified_dict), &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());

            // Verify old dict no longer matches.
            assert_eq!(
                ValueState::CHANGED_HMAC,
                tx.check_split_value("path1", Some(&dict), &mut invalid_keys, None)
            );
            assert_eq!(
                sorted(vec!["a".to_owned(), "o".to_owned(), "c".to_owned()]),
                sorted(invalid_keys.clone())
            );
            invalid_keys.clear();
        });
    }

    {
        // |pref_hash_store| should trust its initial hashes dictionary and thus
        // trust new unknown values.
        fixture.tx(&store, |tx| {
            let mut invalid_keys = Vec::new();
            assert_eq!(
                ValueState::TRUSTED_UNKNOWN_VALUE,
                tx.check_split_value("new_path", Some(&dict), &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());
        });
    }
    {
        // Check the same as above for a path with dots.
        fixture.tx(&store, |tx| {
            let mut invalid_keys = Vec::new();
            assert_eq!(
                ValueState::TRUSTED_UNKNOWN_VALUE,
                tx.check_split_value("path.with.dots", Some(&dict), &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());
        });
    }

    // Manually corrupt the super HMAC.
    fixture.contents().set_super_hmac(&"A".repeat(64));

    {
        // |pref_hash_store| should no longer trust its initial hashes dictionary
        // and thus shouldn't trust unknown values.
        fixture.tx(&store, |tx| {
            let mut invalid_keys = Vec::new();
            assert_eq!(
                ValueState::UNTRUSTED_UNKNOWN_VALUE,
                tx.check_split_value("new_path", Some(&dict), &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());
        });
    }
    {
        // Check the same as above for a path with dots.
        fixture.tx(&store, |tx| {
            let mut invalid_keys = Vec::new();
            assert_eq!(
                ValueState::UNTRUSTED_UNKNOWN_VALUE,
                tx.check_split_value("path.with.dots", Some(&dict), &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());
        });
    }
}

#[test]
fn empty_and_null_split_dict() {
    let mut fixture = Fixture::new();
    let empty_dict = Dict::new();
    let store = default_store(true, true);

    {
        fixture.tx(&store, |tx| {
            let mut invalid_keys = Vec::new();

            // Store hashes for a random dict to be overwritten below.
            let initial_dict = dict_of(&[("a", "foo")]);
            tx.store_split_hmac("path1", Some(&initial_dict));

            // Verify stored empty dictionary matches NULL and empty dictionary back.
            tx.store_split_hmac("path1", Some(&empty_dict));
            assert_eq!(
                ValueState::UNCHANGED_HMAC,
                tx.check_split_value("path1", None, &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());
            assert_eq!(
                ValueState::UNCHANGED_HMAC,
                tx.check_split_value("path1", Some(&empty_dict), &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());

            // Same when storing NULL directly.
            tx.store_split_hmac("path1", None);
            assert_eq!(
                ValueState::UNCHANGED_HMAC,
                tx.check_split_value("path1", None, &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());
            assert_eq!(
                ValueState::UNCHANGED_HMAC,
                tx.check_split_value("path1", Some(&empty_dict), &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());
        });
    }

    // |pref_hash_store| should trust its initial hashes dictionary (and thus
    // trust new unknown values) even though the last action done was to clear
    // the hashes for path1 by setting its value to NULL (this is a regression
    // test ensuring that the internal action of clearing some hashes does
    // update the stored hash of hashes).
    fixture.tx(&store, |tx| {
        let mut invalid_keys = Vec::new();
        let tested_dict = dict_of(&[("a", "foo"), ("b", "bar")]);
        assert_eq!(
            ValueState::TRUSTED_UNKNOWN_VALUE,
            tx.check_split_value("new_path", Some(&tested_dict), &mut invalid_keys, None)
        );
        assert!(invalid_keys.is_empty());
    });
}

/// Trust for a split preference when an atomic preference's hash is stored.
/// There is no migration path from atomic to split: TRUSTED_UNKNOWN_VALUE.
#[test]
fn trusted_unknown_split_value_from_existing_atomic() {
    let mut fixture = Fixture::new();
    let string = sv("string1");
    let dict = dict_of(&[("a", "foo"), ("d", "bad"), ("b", "bar"), ("c", "baz")]);

    {
        let store = default_store(true, true);
        fixture.tx(&store, |tx| {
            tx.store_hmac("path1", Some(&string));
            assert_eq!(
                ValueState::UNCHANGED_HMAC,
                tx.check_value("path1", Some(&string), None)
            );
        });
    }

    {
        // Load a new |pref_hash_store| in which the hashes dictionary is trusted.
        let store = default_store(true, true);
        fixture.tx(&store, |tx| {
            let mut invalid_keys = Vec::new();
            assert_eq!(
                ValueState::TRUSTED_UNKNOWN_VALUE,
                tx.check_split_value("path1", Some(&dict), &mut invalid_keys, None)
            );
            assert!(invalid_keys.is_empty());
        });
    }
}

#[test]
fn super_authenticator_calculated_histogram_super_authenticators_enabled() {
    let mut fixture = Fixture::new();
    let histograms = fixture.histograms.clone();
    let string_1 = sv("string1");
    let store = store_with(true, true, FeatureList::default(), histograms.clone());

    // Read-only transaction -> no histogram emission.
    fixture.tx(&store, |tx| {
        assert_eq!(
            ValueState::UNTRUSTED_UNKNOWN_VALUE,
            tx.check_value("path1", Some(&string_1), None)
        );
    });
    expect_total_count(&histograms, SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM, 0);

    // Mutating transaction for atomic pref -> histogram emits.
    fixture.tx(&store, |tx| tx.store_hmac("path1", Some(&string_1)));
    expect_unique_sample(&histograms, SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM, 1, 1);

    // Mutating transaction for split pref -> histogram emits.
    fixture.tx(&store, |tx| {
        let split_dict = dict_of(&[("k1", "v1")]);
        tx.store_split_hmac("path2", Some(&split_dict));
    });
    expect_unique_sample(&histograms, SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM, 1, 2);
}

#[test]
fn super_authenticator_calculated_histogram_super_authenticators_disabled() {
    let mut fixture = Fixture::new();
    let histograms = fixture.histograms.clone();
    let string_1 = sv("string1");
    let store = store_with(false, false, FeatureList::default(), histograms.clone());

    // Mutating transaction with super authenticators disabled -> no emission.
    fixture.tx(&store, |tx| tx.store_hmac("path", Some(&string_1)));
    expect_total_count(&histograms, SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM, 0);
}

#[test]
fn super_authenticator_calculated_histogram_super_authenticator_not_supported() {
    let histograms = Histograms::default();
    let mut storage = Dict::new();
    let store = store_with(true, true, FeatureList::default(), histograms.clone());
    let string_val = sv("value");

    // Mutating transaction for a store that doesn't support super authenticators
    // -> no emission.
    {
        let mut contents = NonSuperContents {
            inner: DictionaryHashStoreContents::new(&mut storage),
        };
        let mut transaction = store.begin_transaction(&mut contents, None);
        transaction.store_hmac("path", Some(&string_val));
    }
    expect_total_count(&histograms, SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM, 0);
}

// ---------------------------------------------------------------------------
// Tests of the store with an encryptor.

const ENCRYPTED_SEED: &str = "test_seed_store_encrypted";

fn seeded_store(
    seed: &str,
    use_super_hmac: bool,
    use_super_encrypted_hash: bool,
    features: FeatureList,
    histograms: Histograms,
) -> PrefHashStoreImpl {
    PrefHashStoreImpl::new(
        seed,
        use_super_hmac,
        use_super_encrypted_hash,
        Rc::new(ReferencePrimitives),
        features,
        histograms,
    )
}

/// The fixture of the tests with an encryptor: `hash_store_` with the
/// encryptors `test_encryptor_` and `rotated_encryptor_`.
struct Encrypted {
    fixture: Fixture,
    store: PrefHashStoreImpl,
    test: Arc<Encryptor>,
    rotated: Arc<Encryptor>,
}

impl Encrypted {
    fn new(features: FeatureList) -> Self {
        let fixture = Fixture::new();
        let store = seeded_store(
            ENCRYPTED_SEED,
            true,
            true,
            features,
            fixture.histograms.clone(),
        );
        Self {
            fixture,
            store,
            test: test_encryptor(),
            rotated: rotated_encryptor(),
        }
    }

    /// `BeginTransaction(with_encryptor)`.
    fn tx<R>(
        &mut self,
        with_encryptor: bool,
        f: impl FnOnce(&mut dyn PrefHashStoreTransaction) -> R,
    ) -> R {
        let encryptor = with_encryptor.then(|| Arc::clone(&self.test));
        with_tx(&mut self.fixture.storage, &self.store, encryptor, f)
    }

    /// `BeginTransaction(encryptor)` of `hash_store_`.
    fn tx_with<R>(
        &mut self,
        encryptor: Arc<Encryptor>,
        f: impl FnOnce(&mut dyn PrefHashStoreTransaction) -> R,
    ) -> R {
        with_tx(&mut self.fixture.storage, &self.store, Some(encryptor), f)
    }

    fn contents(&mut self) -> DictionaryHashStoreContents<'_> {
        self.fixture.contents()
    }

    fn verify_stored_hashes(
        &mut self,
        path: &str,
        expected_hmac: Option<&str>,
        expected_encrypted: Option<&str>,
    ) {
        let stored_hmac = self.contents().get_atomic_pref_authenticator(path);
        assert_eq!(expected_hmac, stored_hmac.as_deref(), "hmac of {path}");
        let stored_encrypted = self
            .contents()
            .get_atomic_pref_authenticator(&get_enc_key(path));
        assert_eq!(
            expected_encrypted,
            stored_encrypted.as_deref(),
            "encrypted hash of {path}"
        );
    }

    /// Makes the stored super HMAC invalid.
    fn make_super_hmac_invalid(&mut self) {
        self.contents().set_super_hmac("invalid");
    }

    /// Stores the super HMAC of the stored hashes, as the store computes it.
    fn make_super_hmac_valid(&mut self) {
        let macs = self.contents().get_contents().cloned();
        let super_hmac = PrefHashCalculator::new(ENCRYPTED_SEED, "", Rc::new(ReferencePrimitives))
            .calculate_hmac_dict("", macs.as_ref());
        self.contents().set_super_hmac(&super_hmac);
    }

    fn seed_atomic_hmac(&mut self, path: &str, hmac: &str) {
        self.contents().set_atomic_pref_authenticator(path, hmac);
    }

    fn seed_atomic_encrypted_hash(&mut self, path: &str, encrypted_b64: &str) {
        self.contents()
            .set_atomic_pref_authenticator(&get_enc_key(path), encrypted_b64);
    }

    fn seed_split_hmacs(&mut self, path: &str, dict_to_hash: Option<&Dict>) {
        // Remove any existing entry at this path (atomic or old split dict).
        self.contents().remove_authenticator(path);
        if let Some(dict_to_hash) = dict_to_hash {
            let hmacs = self.store.compute_split_hmacs(path, Some(dict_to_hash));
            for (key, value) in &hmacs {
                if let Some(mac) = value.as_str() {
                    self.contents().set_split_pref_authenticator(path, key, mac);
                }
            }
        }
    }

    fn seed_split_encrypted_hashes(&mut self, path: &str, computed_hashes: Option<&Dict>) {
        let enc_base_key = get_enc_key(path);
        // Remove potentially conflicting atomic entry, then any old split dict.
        self.contents().remove_authenticator(&enc_base_key);
        self.contents().remove_authenticator(&enc_base_key);
        if let Some(computed_hashes) = computed_hashes {
            for (key, value) in computed_hashes {
                if let Some(encrypted) = value.as_str() {
                    self.contents()
                        .set_split_pref_authenticator(&enc_base_key, key, encrypted);
                }
            }
        }
    }

    /// Seeds split encrypted hashes by computing them from `values_to_hash`.
    fn seed_split_encrypted_hashes_from_values(
        &mut self,
        path: &str,
        values_to_hash: Option<&Dict>,
    ) {
        let enc_base_key = get_enc_key(path);
        self.contents().remove_authenticator(&enc_base_key);
        if let Some(values_to_hash) = values_to_hash {
            let computed =
                self.store
                    .compute_split_encrypted_hashes(path, Some(values_to_hash), &self.test);
            for (key, value) in &computed {
                if let Some(encrypted) = value.as_str() {
                    self.contents()
                        .set_split_pref_authenticator(&enc_base_key, key, encrypted);
                }
            }
        }
    }

    fn store_initial_hashes(&mut self) {
        let value = sv("existing value");
        let split_value = dict_of(&[("key", "existing split value")]);
        self.tx(true, |tx| {
            tx.store_encrypted_hash("existing.pref", Some(&value));
            tx.store_split_encrypted_hash("existing.split", Some(&split_value));
            tx.store_hmac("legacy.pref", Some(&value));
        });
    }

    /// `ExpectUnknownValuesState`: with `encryptor`, a new value and a new split
    /// value are untrusted or trusted as `expected_state`, and the super
    /// encrypted hash result is recorded as `expected_sample`.
    fn expect_unknown_values_state(
        &mut self,
        expected_state: ValueState,
        expected_sample: i64,
        encryptor: Arc<Encryptor>,
    ) {
        let histograms = self.fixture.histograms.clone();
        let value = sv("new value");
        let split_value = dict_of(&[("key", "new split value")]);
        let mut invalid_keys = Vec::new();
        self.tx_with(encryptor, |tx| {
            // Beginning a transaction alone must not emit the histogram.
            expect_total_count(&histograms, SUPER_ENCRYPTED_HASH_RESULT_HISTOGRAM, 0);
            tx.record_super_encrypted_hash_result();
            assert!(tx.is_super_hmac_valid());
            assert_eq!(
                expected_state,
                tx.check_value("new.pref", Some(&value), None)
            );
            assert_eq!(
                expected_state,
                tx.check_split_value("new.split", Some(&split_value), &mut invalid_keys, None)
            );
        });
        assert!(invalid_keys.is_empty());
        expect_unique_sample(
            &self.fixture.histograms,
            SUPER_ENCRYPTED_HASH_RESULT_HISTOGRAM,
            expected_sample,
            1,
        );
    }

    /// `ExpectUnknownValuesState(state)` with `test_encryptor_`. The sample is
    /// the match for trusted values and the mismatch otherwise.
    fn expect_unknown_values_state_default(&mut self, expected_state: ValueState) {
        let sample = if expected_state == ValueState::TRUSTED_UNKNOWN_VALUE {
            SUPER_ENCRYPTED_HASH_MATCH
        } else {
            SUPER_ENCRYPTED_HASH_MISMATCH
        };
        let encryptor = Arc::clone(&self.test);
        self.expect_unknown_values_state(expected_state, sample, encryptor);
    }

    /// Changes the last byte of the stored super encrypted hash.
    fn tamper_super_encrypted_hash(&mut self) {
        let stored = self.contents().get_super_encrypted_hash();
        let mut encrypted_hash = base64_decode(&stored).expect("super encrypted hash is base64");
        assert!(!encrypted_hash.is_empty());
        if let Some(last) = encrypted_hash.last_mut() {
            *last ^= 1;
        }
        self.contents()
            .set_super_encrypted_hash(&base64_encode(&encrypted_hash));
    }
}

/// The fixture of the parameterized tests: `kDisallowLegacyPrefMacFallback` is
/// the parameter.
fn encrypted_with_disallow(disallow: bool) -> Encrypted {
    Encrypted::new(features_with(&DISALLOW_LEGACY_PREF_MAC_FALLBACK, disallow))
}

fn b64(bytes: &[u8]) -> String {
    base64_encode(bytes)
}

fn import_dict(pairs: &[(&str, &str)]) -> Value {
    Value::Dict(dict_of(pairs))
}

#[test]
fn store_and_get_hashes() {
    let mut e = Encrypted::new(FeatureList::default());
    let value = sv("test_value");
    let path = "test.pref";

    // Store both hashes using transaction with encryptor.
    let (stored_hmac, stored_enc) = e.tx(true, |tx| {
        tx.store_hmac(path, Some(&value));
        tx.store_encrypted_hash(path, Some(&value));
        (tx.get_hmac(path), tx.get_encrypted_hash(path))
    });

    // Verify the transaction stored non-empty hashes.
    let stored_hmac = stored_hmac.expect("hmac is stored");
    assert!(!stored_hmac.is_empty());
    let stored_enc = stored_enc.expect("encrypted hash is stored");
    assert!(!stored_enc.is_empty());

    // Verify storage in contents directly.
    e.verify_stored_hashes(path, Some(&stored_hmac), Some(&stored_enc));

    // Verify retrieval via a new transaction matches what was stored.
    e.tx(true, |tx| {
        assert!(tx.has_authenticator(path));
        assert!(tx.has_encrypted_hash(path));
        assert_eq!(Some(&stored_hmac), tx.get_hmac(path).as_ref());
        assert_eq!(Some(&stored_enc), tx.get_encrypted_hash(path).as_ref());
    });
}

#[test]
fn super_encrypted_hash_dual_write() {
    let mut e = Encrypted::new(FeatureList::default());
    let value = sv("test_value");
    let path = "test_pref";

    e.tx(true, |tx| tx.store_encrypted_hash(path, Some(&value)));
    assert!(!e.contents().get_super_encrypted_hash().is_empty());

    // Verify that it is NOT written if encryptor is missing and we start fresh.
    let mut fresh_store_contents = Dict::new();
    with_tx(&mut fresh_store_contents, &e.store, None, |tx| {
        tx.store_hmac(path, Some(&value));
    });
    let hash =
        DictionaryHashStoreContents::new(&mut fresh_store_contents).get_super_encrypted_hash();
    assert!(hash.is_empty(), "Hash was not empty! Value: {hash}");
}

#[test]
fn store_hash_only() {
    let mut e = Encrypted::new(FeatureList::default());
    let value = sv("mac_only_value");
    let path = "mac.only.pref";

    // Store only HMAC.
    let stored_hmac = e
        .tx(false, |tx| {
            tx.store_hmac(path, Some(&value));
            tx.get_hmac(path)
        })
        .expect("hmac is stored");
    assert!(!stored_hmac.is_empty());

    // Verify storage in contents.
    e.verify_stored_hashes(path, Some(&stored_hmac), None);

    // Verify retrieval via transaction.
    e.tx(true, |tx| {
        assert!(tx.has_authenticator(path));
        assert!(!tx.has_encrypted_hash(path));
        assert_eq!(Some(&stored_hmac), tx.get_hmac(path).as_ref());
        assert!(tx.get_encrypted_hash(path).is_none());
    });
}

#[test]
fn check_value_validation() {
    let mut e = Encrypted::new(FeatureList::default());
    let value = sv("test_value");
    let wrong_value = sv("wrong_value");
    let path = "check.pref";

    // The super HMAC is made invalid before the transaction. The transaction
    // reads it when it starts, and rewrites it when it ends.
    e.make_super_hmac_invalid();

    // Test with encryptor.
    e.tx(true, |tx| {
        // Scenario 1: Store both, check valid, check wrong, check null.
        tx.store_hmac(path, Some(&value));
        tx.store_encrypted_hash(path, Some(&value));
        assert_eq!(
            ValueState::UNCHANGED_ENCRYPTED,
            tx.check_value(path, Some(&value), None)
        );
        assert_eq!(
            ValueState::CHANGED_ENCRYPTED,
            tx.check_value(path, Some(&wrong_value), None)
        );
        assert_eq!(
            ValueState::CLEARED_ENCRYPTED,
            tx.check_value(path, None, None)
        );

        // Scenario 2: Store only HMAC, check valid, check wrong, check null.
        tx.clear_authenticators(path);
        tx.store_hmac(path, Some(&value));
        // Encrypted missing, fallback to HMAC.
        assert_eq!(
            ValueState::UNCHANGED_VIA_HMAC_FALLBACK,
            tx.check_value(path, Some(&value), None)
        );
        assert_eq!(
            ValueState::CHANGED_VIA_HMAC_FALLBACK,
            tx.check_value(path, Some(&wrong_value), None)
        );
        assert_eq!(
            ValueState::CLEARED_VIA_HMAC_FALLBACK,
            tx.check_value(path, None, None)
        );

        // Scenario 3: Store only Encrypted, check valid, check wrong, check null.
        tx.clear_authenticators(path);
        tx.store_encrypted_hash(path, Some(&value));
        // HMAC missing, Encrypted OK.
        assert_eq!(
            ValueState::UNCHANGED_ENCRYPTED,
            tx.check_value(path, Some(&value), None)
        );
        assert_eq!(
            ValueState::CHANGED_ENCRYPTED,
            tx.check_value(path, Some(&wrong_value), None)
        );
        assert_eq!(
            ValueState::CLEARED_ENCRYPTED,
            tx.check_value(path, None, None)
        );

        // Scenario 4: Store invalid Encrypted, valid HMAC -> CHANGED (Enc
        // preferred). The invalid encrypted hash is written with an import of
        // the HMAC that is already stored, so that the HMAC is kept.
        tx.clear_authenticators(path);
        tx.store_hmac(path, Some(&value));
        let mac = tx.get_hmac(path).expect("hmac is stored");
        let mut import = Dict::new();
        import.insert("mac".to_owned(), sv(&mac));
        import.insert("encrypted_hash".to_owned(), sv("Invalid Base64"));
        tx.import_auth_data(path, &Value::Dict(import));
        assert_eq!(
            ValueState::CHANGED_ENCRYPTED,
            tx.check_value(path, Some(&value), None)
        );

        // Scenario 5: Store HMAC for null, check null, check value.
        tx.clear_authenticators(path);
        tx.store_hmac(path, None);
        tx.store_encrypted_hash(path, None);
        assert_eq!(
            ValueState::UNCHANGED_ENCRYPTED,
            tx.check_value(path, None, None)
        );
        assert_eq!(
            ValueState::CHANGED_ENCRYPTED,
            tx.check_value(path, Some(&value), None)
        );

        // Scenario 6: No hashes stored, super HMAC invalid.
        tx.clear_authenticators(path);
        assert_eq!(
            ValueState::UNTRUSTED_UNKNOWN_VALUE,
            tx.check_value(path, Some(&value), None)
        );
        assert_eq!(
            ValueState::TRUSTED_NULL_VALUE,
            tx.check_value(path, None, None)
        );

        // Scenario 7: No hashes stored, super HMAC valid. The stamp is made on
        // the state of this transaction.
        assert!(tx.stamp_super_hmac());
        assert!(tx.is_super_hmac_valid());
        assert_eq!(
            ValueState::TRUSTED_UNKNOWN_VALUE,
            tx.check_value(path, Some(&value), None)
        );
        assert_eq!(
            ValueState::TRUSTED_NULL_VALUE,
            tx.check_value(path, None, None)
        );
    });

    // Test without encryptor.
    e.make_super_hmac_invalid();
    e.tx(false, |tx| {
        // Scenario 1: Store only HMAC (cannot store encrypted), check valid, check
        // wrong, check null.
        tx.store_hmac(path, Some(&value));
        assert_eq!(
            ValueState::UNCHANGED_HMAC,
            tx.check_value(path, Some(&value), None)
        );
        assert_eq!(
            ValueState::CHANGED_HMAC,
            tx.check_value(path, Some(&wrong_value), None)
        );
        assert_eq!(ValueState::CLEARED_HMAC, tx.check_value(path, None, None));

        // Scenario 2: Store HMAC for null, check null, check value.
        tx.clear_authenticators(path);
        tx.store_hmac(path, None);
        assert_eq!(ValueState::UNCHANGED_HMAC, tx.check_value(path, None, None));
        assert_eq!(
            ValueState::CHANGED_HMAC,
            tx.check_value(path, Some(&value), None)
        );

        // Scenario 3: Simulate Encrypted Hash only present (can't store this way
        // w/o encryptor).
        tx.clear_authenticators(path);
        let enc_only_hash = b64(b"OnlyEncryptedData");
        let mut import = Dict::new();
        import.insert("encrypted_hash".to_owned(), sv(&enc_only_hash));
        tx.import_auth_data(path, &Value::Dict(import));
        assert_eq!(
            ValueState::UNTRUSTED_UNKNOWN_VALUE,
            tx.check_value(path, Some(&value), None)
        );

        // Scenario 4: Simulate Invalid Enc, Valid HMAC present.
        tx.clear_authenticators(path);
        tx.store_hmac(path, Some(&value));
        let mac = tx.get_hmac(path).expect("hmac is stored");
        let mut import = Dict::new();
        import.insert("mac".to_owned(), sv(&mac));
        import.insert("encrypted_hash".to_owned(), sv("Invalid Base64"));
        tx.import_auth_data(path, &Value::Dict(import));
        assert_eq!(
            ValueState::UNCHANGED_HMAC,
            tx.check_value(path, Some(&value), None)
        );
    });
}

#[test]
fn check_value_disallow_legacy_pref_mac_fallback() {
    let mut e = Encrypted::new(features_with(&DISALLOW_LEGACY_PREF_MAC_FALLBACK, true));
    let value = sv("valid_value");
    let wrong_value = sv("wrong_value");
    let path = "check.pref";
    e.make_super_hmac_invalid();

    e.tx(true, |tx| {
        // Scenario 1: Store only HMAC (legacy). With fallback disallowed, this must
        // NOT return UNCHANGED_VIA_HMAC_FALLBACK and should be treated as untrusted.
        tx.clear_authenticators(path);
        tx.store_hmac(path, Some(&value));
        assert_eq!(
            ValueState::UNTRUSTED_UNKNOWN_VALUE,
            tx.check_value(path, Some(&value), None)
        );
        assert_eq!(
            ValueState::UNTRUSTED_UNKNOWN_VALUE,
            tx.check_value(path, Some(&wrong_value), None)
        );
        assert_eq!(
            ValueState::TRUSTED_NULL_VALUE,
            tx.check_value(path, None, None)
        );

        // Scenario 2: Store both HMAC and Encrypted Hash. Encrypted hash is valid.
        tx.clear_authenticators(path);
        tx.store_hmac(path, Some(&value));
        tx.store_encrypted_hash(path, Some(&value));
        assert_eq!(
            ValueState::UNCHANGED_ENCRYPTED,
            tx.check_value(path, Some(&value), None)
        );
        assert_eq!(
            ValueState::CHANGED_ENCRYPTED,
            tx.check_value(path, Some(&wrong_value), None)
        );
        assert_eq!(
            ValueState::CLEARED_ENCRYPTED,
            tx.check_value(path, None, None)
        );

        // Scenario 3: Store only Encrypted Hash (no HMAC).
        tx.clear_authenticators(path);
        tx.store_encrypted_hash(path, Some(&value));
        assert_eq!(
            ValueState::UNCHANGED_ENCRYPTED,
            tx.check_value(path, Some(&value), None)
        );
        assert_eq!(
            ValueState::CHANGED_ENCRYPTED,
            tx.check_value(path, Some(&wrong_value), None)
        );
        assert_eq!(
            ValueState::CLEARED_ENCRYPTED,
            tx.check_value(path, None, None)
        );
    });
}

#[test]
fn check_split_value_disallow_legacy_pref_mac_fallback() {
    let mut e = Encrypted::new(features_with(&DISALLOW_LEGACY_PREF_MAC_FALLBACK, true));
    let path = "my.split.pref.disallow_fallback";
    let current_prefs = dict_of(&[("key1", "value1"), ("key2", "value2")]);

    // Scenario 1: Store only split HMACs (legacy). With fallback disallowed, this
    // must NOT return UNCHANGED_VIA_HMAC_FALLBACK and should be treated as
    // untrusted.
    e.fixture.storage.clear();
    e.make_super_hmac_invalid();
    let computed_split_hmacs = e.store.compute_split_hmacs(path, Some(&current_prefs));
    e.seed_split_hmacs(path, Some(&computed_split_hmacs));
    let mut invalid_keys = Vec::new();
    let result_state = e.tx(true, |tx| {
        tx.check_split_value(path, Some(&current_prefs), &mut invalid_keys, None)
    });
    assert_eq!(ValueState::UNTRUSTED_UNKNOWN_VALUE, result_state);

    // Scenario 2: Store both split HMACs and split encrypted hashes.
    e.fixture.storage.clear();
    invalid_keys.clear();
    e.make_super_hmac_invalid();
    e.seed_split_hmacs(path, Some(&computed_split_hmacs));
    let computed_split_encrypted_hashes =
        e.store
            .compute_split_encrypted_hashes(path, Some(&current_prefs), &e.test);
    e.seed_split_encrypted_hashes(path, Some(&computed_split_encrypted_hashes));
    let result_state = e.tx(true, |tx| {
        tx.check_split_value(path, Some(&current_prefs), &mut invalid_keys, None)
    });
    assert_eq!(ValueState::UNCHANGED_ENCRYPTED, result_state);
    assert!(invalid_keys.is_empty());
}

#[test]
fn clear_hash_test() {
    let mut e = Encrypted::new(FeatureList::default());
    let value = sv("value");
    let path = "clear.test";

    // Store both using transaction.
    let (stored_hmac, stored_enc) = e.tx(true, |tx| {
        tx.store_hmac(path, Some(&value));
        tx.store_encrypted_hash(path, Some(&value));
        (tx.get_hmac(path), tx.get_encrypted_hash(path))
    });
    assert!(stored_hmac.is_some());
    assert!(stored_enc.is_some());
    assert!(e.contents().get_atomic_pref_authenticator(path).is_some());
    assert!(e
        .contents()
        .get_atomic_pref_authenticator(&get_enc_key(path))
        .is_some());

    // Clear via transaction.
    e.tx(false, |tx| tx.clear_authenticators(path));

    // Verify cleared from contents using direct check.
    assert!(e.contents().get_atomic_pref_authenticator(path).is_none());
    assert!(e
        .contents()
        .get_atomic_pref_authenticator(&get_enc_key(path))
        .is_none());
}

/// Runs one scenario of `CheckSplitValueEncryptedPathValidation`: the stored
/// encrypted hashes are those of `original`, and no HMACs are stored.
fn run_split_scenario(
    e: &mut Encrypted,
    path: &str,
    name: &str,
    current: Option<&Dict>,
    original: &Dict,
    expected_state: ValueState,
    expected_invalid_keys: &[&str],
) {
    e.fixture.storage.clear();
    e.make_super_hmac_invalid();

    // 1. Seed the encrypted hashes into the storage: these are the stored hashes.
    let computed = e
        .store
        .compute_split_encrypted_hashes(path, Some(original), &e.test);
    e.seed_split_encrypted_hashes(path, Some(&computed));

    // 2. Ensure no HMACs are present for this path, to isolate the encrypted path.
    e.seed_split_hmacs(path, None);

    // 3. Check the value with the encryptor.
    let mut invalid_keys = Vec::new();
    let result_state = e.tx(true, |tx| {
        tx.check_split_value(path, current, &mut invalid_keys, None)
    });

    // 4. Verify the results.
    assert_eq!(expected_state, result_state, "scenario {name}");
    let mut expected: Vec<String> = expected_invalid_keys
        .iter()
        .map(|key| (*key).to_owned())
        .collect();
    expected.sort();
    assert_eq!(expected, sorted(invalid_keys), "scenario {name}");
}

#[test]
fn check_split_value_encrypted_path_validation() {
    let path = "my.split.pref.encrypted";
    let mut e = Encrypted::new(FeatureList::default());

    // Scenario E1: All keys match, hashes valid.
    let s1 = dict_of(&[("key1", "value1"), ("key2", "value2")]);
    run_split_scenario(
        &mut e,
        path,
        "E1_AllValid",
        Some(&s1),
        &s1,
        ValueState::UNCHANGED_ENCRYPTED,
        &[],
    );

    // Scenario E2: Value changed for one key (hash invalid).
    let s2_current = dict_of(&[("key1", "value1_MODIFIED"), ("key2", "value2")]);
    let s2_original = dict_of(&[("key1", "value1"), ("key2", "value2")]);
    run_split_scenario(
        &mut e,
        path,
        "E2_OneValueChanged",
        Some(&s2_current),
        &s2_original,
        ValueState::CHANGED_ENCRYPTED,
        &["key1"],
    );

    // Scenario E3: Key added in value (not in stored hashes).
    let s3_current = dict_of(&[("key1", "value1"), ("key2", "value2")]);
    let s3_original = dict_of(&[("key1", "value1")]);
    run_split_scenario(
        &mut e,
        path,
        "E3_KeyAddedInValue",
        Some(&s3_current),
        &s3_original,
        ValueState::CHANGED_ENCRYPTED,
        &["key2"],
    );

    // Scenario E4: Key removed from value (present in stored hashes).
    let s4_current = dict_of(&[("key1", "value1")]);
    let s4_original = dict_of(&[("key1", "value1"), ("key2", "value2")]);
    run_split_scenario(
        &mut e,
        path,
        "E4_KeyRemovedFromValue",
        Some(&s4_current),
        &s4_original,
        ValueState::CHANGED_ENCRYPTED,
        &["key2"],
    );

    // Scenario E5: Multiple invalidities (value change, key added, key removed).
    let s5_current = dict_of(&[("keyA", "valueA_MODIFIED"), ("keyC", "valueC")]);
    let s5_original = dict_of(&[("keyA", "valueA"), ("keyB", "valueB")]);
    run_split_scenario(
        &mut e,
        path,
        "E5_MultipleInvalidities",
        Some(&s5_current),
        &s5_original,
        ValueState::CHANGED_ENCRYPTED,
        &["keyA", "keyB", "keyC"],
    );

    // Scenario E6: Initial value is empty, stored encrypted hashes exist.
    let s6_original = dict_of(&[("key1", "value1")]);
    let s6_empty_current = Dict::new();
    run_split_scenario(
        &mut e,
        path,
        "E6_EmptyValue_HashesExist",
        Some(&s6_empty_current),
        &s6_original,
        ValueState::CLEARED_ENCRYPTED,
        &["key1"],
    );

    // Scenario E6b: Initial value is null, stored encrypted hashes exist.
    run_split_scenario(
        &mut e,
        path,
        "E6b_NullValue_HashesExist",
        None,
        &s6_original,
        ValueState::CLEARED_ENCRYPTED,
        &["key1"],
    );

    // Scenario E7: Initial value exists, no stored encrypted hashes.
    let s7_current = dict_of(&[("key1", "value1")]);
    let s7_empty_original = Dict::new();
    run_split_scenario(
        &mut e,
        path,
        "E7_ValueExists_NoHashesStored",
        Some(&s7_current),
        &s7_empty_original,
        ValueState::UNTRUSTED_UNKNOWN_VALUE,
        &[],
    );

    // Scenario E8: Initial value exists, stored hash dictionary is empty.
    {
        e.fixture.storage.clear();
        e.make_super_hmac_invalid();
        let s8_current = dict_of(&[("keyA", "valueA"), ("keyB", "valueB")]);
        // An empty dictionary of split encrypted hashes at the path.
        e.contents()
            .import_authenticator(&get_enc_key(path), &Value::Dict(Dict::new()));
        e.seed_split_hmacs(path, None);
        let mut invalid_keys = Vec::new();
        let result_state = e.tx(true, |tx| {
            tx.check_split_value(path, Some(&s8_current), &mut invalid_keys, None)
        });
        // Expected: changed, because the current pref has keys but the stored
        // hash dictionary is empty.
        assert_eq!(ValueState::CHANGED_ENCRYPTED, result_state);
        assert_eq!(
            sorted(vec!["keyA".to_owned(), "keyB".to_owned()]),
            sorted(invalid_keys)
        );
    }
}

#[test]
fn compute_split_encrypted_hashes() {
    let base_path = "my.split.pref";
    let e = Encrypted::new(FeatureList::default());

    // Scenario 1: Null split values.
    assert!(e
        .store
        .compute_split_encrypted_hashes(base_path, None, &e.test)
        .is_empty());

    // Scenario 2: Empty split values dictionary.
    let empty_dict = Dict::new();
    assert!(e
        .store
        .compute_split_encrypted_hashes(base_path, Some(&empty_dict), &e.test)
        .is_empty());

    // Scenario 3: a null encryptor is not a parameter of the Rust function: the
    // caller always gives an encryptor, so there is no case to test.

    // Scenario 4: Valid split values and encryptor.
    let mut input_dict4 = dict_of(&[("sub1", "alpha")]);
    input_dict4.insert("sub2".to_owned(), Value::Int(123));
    let computed_hashes_for_dict4 =
        e.store
            .compute_split_encrypted_hashes(base_path, Some(&input_dict4), &e.test);
    assert_eq!(2, computed_hashes_for_dict4.len());
    let hash_sub1 = str_of(&computed_hashes_for_dict4, "sub1");
    let hash_sub2 = str_of(&computed_hashes_for_dict4, "sub2");
    assert!(!hash_sub1.is_empty());
    assert!(!hash_sub2.is_empty());

    // Verify these hashes are usable by CheckSplitValue.
    let mut e = e;
    e.seed_split_encrypted_hashes(base_path, Some(&computed_hashes_for_dict4));
    e.seed_split_hmacs(base_path, None);
    e.make_super_hmac_valid();
    let mut invalid_keys = Vec::new();
    let state = e.tx(true, |tx| {
        tx.check_split_value(base_path, Some(&input_dict4), &mut invalid_keys, None)
    });
    assert_eq!(ValueState::UNCHANGED_ENCRYPTED, state);
    assert!(invalid_keys.is_empty());

    // Scenario 5 (a binary sub-item) is not ported: `chromium_base::value::Value`
    // has no binary type to put in the dictionary.
}

#[test]
fn compute_encrypted_hash_for_dict_success() {
    let e = Encrypted::new(FeatureList::default());
    let path = "test.dict.pref.compute";
    let mut test_dict = dict_of(&[("d_key1", "d_value1")]);
    test_dict.insert("d_key2".to_owned(), Value::Int(456));

    let encrypted_hash = e
        .store
        .compute_encrypted_hash_dict(path, Some(&test_dict), &e.test);
    assert!(!encrypted_hash.is_empty());
    assert!(
        base64_decode(&encrypted_hash).is_some(),
        "result should be base64"
    );
}

#[test]
fn store_encrypted_hash_when_no_encryptor_does_not_store() {
    let mut e = Encrypted::new(FeatureList::default());
    let path = "test.no.encryptor.store.eh";
    let value = sv("value to try storing");
    e.seed_atomic_hmac(path, "some_existing_hmac");

    e.tx(false, |tx| tx.store_encrypted_hash(path, Some(&value)));

    // Encrypted hash should not be stored.
    assert!(e
        .contents()
        .get_atomic_pref_authenticator(&get_enc_key(path))
        .is_none());
    e.verify_stored_hashes(path, Some("some_existing_hmac"), None);
}

#[test]
fn check_split_value_encryptor_on_key_present_in_store_missing_in_value() {
    let mut e = Encrypted::new(FeatureList::default());
    let path = "split.eh.key_removed_from_value";
    let original_seeded_values = dict_of(&[("keyA", "valA"), ("keyB_in_store_only", "valB")]);
    e.seed_split_encrypted_hashes_from_values(path, Some(&original_seeded_values));
    e.seed_split_hmacs(path, None);

    let current_pref_dict = dict_of(&[("keyA", "valA")]);
    let mut invalid_keys = Vec::new();
    let state = e.tx(true, |tx| {
        tx.check_split_value(path, Some(&current_pref_dict), &mut invalid_keys, None)
    });
    assert_eq!(ValueState::CHANGED_ENCRYPTED, state);
    assert_eq!(vec!["keyB_in_store_only".to_owned()], invalid_keys);
}

#[test]
fn check_split_value_no_encryptor_eh_exists_no_macs_results_in_untrusted() {
    let mut e = Encrypted::new(FeatureList::default());
    let path = "split.no_encryptor.only_eh_unusable";
    let values_for_eh = dict_of(&[("key1", "value1")]);
    e.seed_split_encrypted_hashes_from_values(path, Some(&values_for_eh));
    e.seed_split_hmacs(path, None);
    e.make_super_hmac_invalid();

    let current_pref_dict = values_for_eh.clone();
    let mut invalid_keys = Vec::new();
    let state = e.tx(false, |tx| {
        tx.check_split_value(path, Some(&current_pref_dict), &mut invalid_keys, None)
    });
    assert_eq!(ValueState::UNTRUSTED_UNKNOWN_VALUE, state);
    assert!(invalid_keys.is_empty());
}

#[test]
fn check_split_value_no_encryptor_eh_and_hmacs_exist_uses_hmacs() {
    let mut e = Encrypted::new(FeatureList::default());
    let path = "split.no_encryptor.eh_and_hmacs";
    let base_values = dict_of(&[("key1", "value1"), ("key2", "value2")]);
    let eh_seed_values = dict_of(&[("key1", "value1")]);
    e.seed_split_encrypted_hashes_from_values(path, Some(&eh_seed_values));
    e.seed_split_hmacs(path, Some(&base_values));
    e.make_super_hmac_invalid();

    let current_pref_dict1 = base_values.clone();
    let mut invalid_keys = Vec::new();
    let state = e.tx(false, |tx| {
        tx.check_split_value(path, Some(&current_pref_dict1), &mut invalid_keys, None)
    });
    assert_eq!(
        ValueState::UNCHANGED_HMAC,
        state,
        "should rely on HMACs when encryptor is off"
    );
    assert!(invalid_keys.is_empty());

    let mut current_pref_dict2 = base_values.clone();
    current_pref_dict2.insert("key2".to_owned(), sv("value2_changed"));
    let mut invalid_keys = Vec::new();
    let state = e.tx(false, |tx| {
        tx.check_split_value(path, Some(&current_pref_dict2), &mut invalid_keys, None)
    });
    assert_eq!(ValueState::CHANGED_HMAC, state);
    assert_eq!(vec!["key2".to_owned()], invalid_keys);
}

#[test]
fn store_split_encrypted_via_iterated_atomic_stores_no_encryptor() {
    let mut e = Encrypted::new(FeatureList::default());
    let base_path = "my.split.base.noenc.store";
    let full_sub_path = format!("{base_path}.subkey1");
    let sub_value1 = sv("value1");

    e.tx(false, |tx| {
        tx.store_encrypted_hash(&full_sub_path, Some(&sub_value1));
        assert!(!tx.has_encrypted_hash(&full_sub_path));
    });
    e.verify_stored_hashes(&full_sub_path, None, None);
}

#[test]
fn store_split_encrypted_via_iterated_atomic_stores_clears_old_base_atomics() {
    let mut e = Encrypted::new(FeatureList::default());
    let base_path = "my.split.base.clearcheck";
    e.seed_atomic_encrypted_hash(base_path, "old_atomic_base_eh_b64");
    let full_sub_path = format!("{base_path}.subkey1");
    let sub_value1 = sv("value1_for_split_part");

    e.tx(true, |tx| {
        tx.store_encrypted_hash(&full_sub_path, Some(&sub_value1))
    });

    e.verify_stored_hashes(base_path, None, Some("old_atomic_base_eh_b64"));
    assert!(e.tx(true, |tx| tx.has_encrypted_hash(&full_sub_path)));
}

#[test]
fn import_auth_data_string_hmac_clears_old_eh_and_stamps_super_hmac_if_valid() {
    let mut e = Encrypted::new(FeatureList::default());
    let path = "import.string.mac.specific";
    e.seed_atomic_encrypted_hash(path, "eh_to_be_cleared_b64");
    e.make_super_hmac_valid();

    e.tx(true, |tx| {
        assert!(tx.is_super_hmac_valid());
        let hmac_to_import = sv("newly_imported_hmac");
        tx.import_auth_data(path, &hmac_to_import);
        assert!(tx.stamp_super_hmac());
        assert!(tx.is_super_hmac_valid());
    });
    e.verify_stored_hashes(path, Some("newly_imported_hmac"), None);
}

#[test]
fn import_auth_data_dict_hmac_only_clears_old_eh_and_stamps_super_hmac_if_valid() {
    let mut e = Encrypted::new(FeatureList::default());
    let path = "import.dict.hmaconly.specific";
    e.seed_atomic_encrypted_hash(path, "eh_to_be_cleared_b64");
    e.seed_atomic_hmac(path, "old_hmac_to_be_overwritten");
    e.make_super_hmac_valid();

    e.tx(true, |tx| {
        assert!(tx.is_super_hmac_valid());
        let value_for_import = import_dict(&[("mac", "imported_dict_hmac")]);
        tx.import_auth_data(path, &value_for_import);
        assert!(tx.stamp_super_hmac());
        assert!(tx.is_super_hmac_valid());
    });
    e.verify_stored_hashes(path, Some("imported_dict_hmac"), None);
}

#[test]
fn import_auth_data_dict_eh_only_clears_old_hmac_and_stamps_super_hmac_if_valid() {
    let mut e = Encrypted::new(FeatureList::default());
    let path = "import.dict.ehonly.specific";
    e.seed_atomic_hmac(path, "hmac_to_be_cleared");
    e.seed_atomic_encrypted_hash(path, "old_eh_to_be_overwritten_b64");
    e.make_super_hmac_valid();

    e.tx(true, |tx| {
        assert!(tx.is_super_hmac_valid());
        let value_for_import = import_dict(&[("encrypted_hash", "imported_dict_eh_b64")]);
        tx.import_auth_data(path, &value_for_import);
        assert!(tx.stamp_super_hmac());
        assert!(tx.is_super_hmac_valid());
    });
    e.verify_stored_hashes(path, None, Some("imported_dict_eh_b64"));
}

#[test]
fn import_auth_data_dict_no_relevant_keys_no_old_hashes_super_hmac_valid_stamps_super_hmac() {
    let mut e = Encrypted::new(FeatureList::default());
    let path = "import.dict.norelevant.noold";
    e.contents().remove_authenticator(path);
    e.contents().remove_authenticator(&get_enc_key(path));
    e.make_super_hmac_valid();

    e.tx(true, |tx| {
        assert!(tx.is_super_hmac_valid());
        // The first stamp is always true when use_super_hmac is on.
        assert!(tx.stamp_super_hmac());
        let value_for_import = import_dict(&[("some_other_key", "some_value")]);
        tx.import_auth_data(path, &value_for_import);
        // Importing a dictionary makes the super HMAC stampable again.
        assert!(tx.stamp_super_hmac());
        assert!(tx.is_super_hmac_valid());
    });
    e.verify_stored_hashes(path, None, None);
}

#[test]
fn import_auth_data_other_type_no_change_no_stamp_if_was_clean() {
    let mut e = Encrypted::new(FeatureList::default());
    let path = "import.othertype.nochange";
    e.seed_atomic_hmac(path, "old_hmac_data");
    e.make_super_hmac_valid();

    e.tx(true, |tx| {
        assert!(tx.is_super_hmac_valid());
        tx.stamp_super_hmac();
        tx.import_auth_data(path, &Value::Int(123));
        assert!(tx.stamp_super_hmac());
        assert!(tx.is_super_hmac_valid());
    });
    e.verify_stored_hashes(path, Some("old_hmac_data"), None);
}

#[test]
fn clear_auth_data_targeting_private_clear_encrypted_hash_logic() {
    let mut e = Encrypted::new(FeatureList::default());
    let path = "clear.eh.via.clearhashes";
    let enc_key = get_enc_key(path);

    // Scenario 1: both exist, super HMAC valid.
    e.seed_atomic_encrypted_hash(path, "eh_data_b64");
    e.seed_atomic_hmac(path, "hmac_data_also");
    e.make_super_hmac_valid();
    e.tx(true, |tx| {
        assert!(tx.is_super_hmac_valid());
        tx.clear_authenticators(path);
        assert!(tx.stamp_super_hmac());
        assert!(tx.is_super_hmac_valid());
    });
    assert!(e.contents().get_atomic_pref_authenticator(path).is_none());
    assert!(e
        .contents()
        .get_atomic_pref_authenticator(&enc_key)
        .is_none());

    // Scenario 2: both exist, super HMAC invalid.
    e.seed_atomic_encrypted_hash(path, "eh_data_b64_sm_invalid");
    e.seed_atomic_hmac(path, "mac_data_sm_invalid");
    e.make_super_hmac_invalid();
    e.tx(true, |tx| {
        assert!(!tx.is_super_hmac_valid());
        tx.clear_authenticators(path);
        assert!(tx.stamp_super_hmac());
        assert!(tx.is_super_hmac_valid());
    });
    assert!(e
        .contents()
        .get_atomic_pref_authenticator(&enc_key)
        .is_none());
    assert!(e.contents().get_atomic_pref_authenticator(path).is_none());

    // Scenario 3: neither exists, super HMAC valid.
    e.contents().remove_authenticator(path);
    e.contents().remove_authenticator(&enc_key);
    e.make_super_hmac_valid();
    e.tx(true, |tx| {
        assert!(tx.is_super_hmac_valid());
        tx.stamp_super_hmac();
        tx.clear_authenticators(path);
        assert!(tx.stamp_super_hmac());
    });
    e.verify_stored_hashes(path, None, None);
}

#[test]
fn store_split_encrypted_hash_clears_old_split_enc_hashes_keeps_legacy_hmac_stores_new() {
    let mut e = Encrypted::new(FeatureList::default());
    let path = "split.clear.old.split.keephmac";
    let enc_key = get_enc_key(path);

    // 1. Seed a legacy HMAC for the base path.
    let legacy_hmac_value = "legacy_hmac_for_split_test";
    e.seed_atomic_hmac(path, legacy_hmac_value);
    assert_eq!(
        Some(legacy_hmac_value.to_owned()),
        e.contents().get_atomic_pref_authenticator(path)
    );

    // 2. Seed old split encrypted hashes.
    let old_split_content = dict_of(&[
        ("old_subkey", "old_value"),
        ("common_subkey", "common_value_old_hash"),
    ]);
    let old_computed =
        e.store
            .compute_split_encrypted_hashes(path, Some(&old_split_content), &e.test);
    e.seed_split_encrypted_hashes(path, Some(&old_computed));

    // Verify old split encrypted hashes are present.
    let temp_split_ehs = e
        .contents()
        .get_split_pref_authenticators(&enc_key)
        .expect("old split hashes are stored");
    assert!(temp_split_ehs.contains_key("old_subkey"));

    // 3. Prepare the new split value.
    let new_split_content = dict_of(&[
        ("new_subkey", "new_value"),
        ("common_subkey", "common_value_new_hash"),
    ]);

    // 4. Store the split encrypted hash.
    e.tx(true, |tx| {
        tx.store_split_encrypted_hash(path, Some(&new_split_content))
    });

    // 5. The legacy HMAC is still present.
    assert_eq!(
        Some(legacy_hmac_value.to_owned()),
        e.contents().get_atomic_pref_authenticator(path)
    );

    // 6. New split encrypted hashes are stored and the old ones are gone.
    let stored_split_ehs = e
        .contents()
        .get_split_pref_authenticators(&enc_key)
        .expect("new split hashes are stored");
    assert!(!stored_split_ehs.contains_key("old_subkey"));
    assert!(stored_split_ehs
        .get("new_subkey")
        .is_some_and(|hash| !hash.is_empty()));
    assert!(stored_split_ehs.contains_key("common_subkey"));
    // The common subkey's hash has been updated.
    assert_ne!(
        temp_split_ehs.get("common_subkey"),
        stored_split_ehs.get("common_subkey")
    );
}

#[test]
fn super_authenticator_calculated_histogram_encrypted() {
    let mut e = Encrypted::new(FeatureList::default());
    let histograms = e.fixture.histograms.clone();
    let string_val = sv("value");

    // Read-only transaction with encryptor -> no emission.
    e.tx(true, |tx| {
        tx.check_value("path1", Some(&string_val), None);
    });
    expect_total_count(&histograms, SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM, 0);

    // StoreEncryptedHash transaction with encryptor -> emits.
    e.tx(true, |tx| {
        tx.store_encrypted_hash("path1", Some(&string_val))
    });
    expect_unique_sample(&histograms, SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM, 1, 1);

    // Consecutive read-only transaction -> no additional emission.
    e.tx(true, |tx| {
        tx.check_value("path1", Some(&string_val), None);
    });
    expect_total_count(&histograms, SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM, 1);

    // Split encrypted hash mutation -> increments emission count.
    let split_dict = dict_of(&[("k1", "v1")]);
    e.tx(true, |tx| {
        tx.store_split_encrypted_hash("split_path", Some(&split_dict))
    });
    expect_unique_sample(&histograms, SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM, 1, 2);

    // StoreHmac with both super HMAC and encryptor -> increments emission count.
    e.tx(true, |tx| tx.store_hmac("path2", Some(&string_val)));
    expect_unique_sample(&histograms, SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM, 1, 3);
}

#[test]
fn super_authenticator_calculated_histogram_super_encrypted_hash_only() {
    let mut e = Encrypted::new(FeatureList::default());
    let histograms = e.fixture.histograms.clone();
    let store_encrypted_only = seeded_store(
        ENCRYPTED_SEED,
        false,
        true,
        FeatureList::default(),
        histograms.clone(),
    );
    let string_val = sv("value");

    // Mutating authenticators with super encrypted hash enabled, super HMAC
    // disabled -> emits once.
    let test = Arc::clone(&e.test);
    with_tx(
        &mut e.fixture.storage,
        &store_encrypted_only,
        Some(test),
        |tx| {
            tx.store_encrypted_hash("path1", Some(&string_val));
            tx.store_hmac("path1", Some(&string_val));
        },
    );
    expect_unique_sample(&histograms, SUPER_AUTHENTICATOR_CALCULATED_HISTOGRAM, 1, 1);
}

#[test]
fn super_encrypted_hash_result_missing() {
    let mut e = Encrypted::new(FeatureList::default());
    e.tx(true, |tx| tx.record_super_encrypted_hash_result());
    expect_unique_sample(
        &e.fixture.histograms,
        SUPER_ENCRYPTED_HASH_RESULT_HISTOGRAM,
        2,
        1,
    );
}

#[test]
fn super_encrypted_hash_result_not_recorded_without_encryptor() {
    let mut e = Encrypted::new(FeatureList::default());
    e.tx(false, |tx| tx.record_super_encrypted_hash_result());
    expect_total_count(
        &e.fixture.histograms,
        SUPER_ENCRYPTED_HASH_RESULT_HISTOGRAM,
        0,
    );
}

/// The unprotected store does not use a super encrypted hash, so it neither
/// records the verification result nor writes a super encrypted hash.
#[test]
fn super_encrypted_hash_disabled_with_encryptor() {
    let mut e = Encrypted::new(FeatureList::default());
    let histograms = e.fixture.histograms.clone();
    let unprotected_store = seeded_store(
        ENCRYPTED_SEED,
        false,
        false,
        FeatureList::default(),
        histograms.clone(),
    );
    let value = sv("test_value");
    let test = Arc::clone(&e.test);
    {
        let test = Arc::clone(&test);
        with_tx(
            &mut e.fixture.storage,
            &unprotected_store,
            Some(test),
            |tx| {
                tx.record_super_encrypted_hash_result();
                tx.store_hmac("test.pref", Some(&value));
                tx.store_encrypted_hash("test.pref", Some(&value));
            },
        );
    }
    // A subsequent transaction should not record anything either.
    with_tx(
        &mut e.fixture.storage,
        &unprotected_store,
        Some(test),
        |tx| {
            tx.record_super_encrypted_hash_result();
        },
    );
    expect_total_count(&histograms, SUPER_ENCRYPTED_HASH_RESULT_HISTOGRAM, 0);
    assert!(e.contents().get_super_hmac().is_empty());
    assert!(e.contents().get_super_encrypted_hash().is_empty());
}

/// Stores that do not support super authenticators (e.g. the Windows registry)
/// never record the verification result.
#[test]
fn super_encrypted_hash_result_not_recorded_when_unsupported() {
    let e = Encrypted::new(FeatureList::default());
    let histograms = e.fixture.histograms.clone();
    let mut storage = Dict::new();
    {
        let mut contents = NonSuperContents {
            inner: DictionaryHashStoreContents::new(&mut storage),
        };
        let transaction = e
            .store
            .begin_transaction(&mut contents, Some(Arc::clone(&e.test)));
        transaction.record_super_encrypted_hash_result();
    }
    expect_total_count(&histograms, SUPER_ENCRYPTED_HASH_RESULT_HISTOGRAM, 0);
}

#[test]
fn super_encrypted_hash_only() {
    let mut e = Encrypted::new(FeatureList::default());
    let store_encrypted_only = seeded_store(
        ENCRYPTED_SEED,
        false,
        true,
        FeatureList::default(),
        e.fixture.histograms.clone(),
    );
    let value = sv("test_value");
    let path = "test.pref";
    let test = Arc::clone(&e.test);
    with_tx(
        &mut e.fixture.storage,
        &store_encrypted_only,
        Some(test),
        |tx| {
            tx.store_encrypted_hash(path, Some(&value));
        },
    );
    // Super HMAC should NOT be stored; super encrypted hash should be.
    assert!(e.contents().get_super_hmac().is_empty());
    assert!(!e.contents().get_super_encrypted_hash().is_empty());
}

// ---------------------------------------------------------------------------
// Parameterized tests: the parameter is `kDisallowLegacyPrefMacFallback`.

fn validates_persisted_hashes(disallow: bool) {
    let mut e = encrypted_with_disallow(disallow);
    e.store_initial_hashes();
    assert!(!e.contents().get_super_encrypted_hash().is_empty());
    e.expect_unknown_values_state_default(ValueState::TRUSTED_UNKNOWN_VALUE);
}

fn ignores_legacy_hmac_changes(disallow: bool) {
    let mut e = encrypted_with_disallow(disallow);
    e.store_initial_hashes();
    e.seed_atomic_hmac("legacy.pref", "changed legacy hmac");
    e.make_super_hmac_valid();
    e.expect_unknown_values_state_default(ValueState::TRUSTED_UNKNOWN_VALUE);
}

fn rejects_changed_encrypted_hashes(disallow: bool) {
    let mut e = encrypted_with_disallow(disallow);
    e.store_initial_hashes();
    e.seed_atomic_encrypted_hash("existing.pref", "changed encrypted hash");
    e.make_super_hmac_valid();
    e.expect_unknown_values_state_default(ValueState::UNTRUSTED_UNKNOWN_VALUE);
}

/// A super encrypted hash that fails authenticated decryption is treated as
/// missing, not as a mismatch. The legacy super HMAC is only trusted when the
/// legacy fallback is allowed.
fn undecryptable_super_encrypted_hash_treated_as_missing(disallow: bool) {
    let mut e = encrypted_with_disallow(disallow);
    e.store_initial_hashes();
    e.tamper_super_encrypted_hash();
    let expected = if disallow {
        ValueState::UNTRUSTED_UNKNOWN_VALUE
    } else {
        ValueState::TRUSTED_UNKNOWN_VALUE
    };
    let encryptor = Arc::clone(&e.test);
    e.expect_unknown_values_state(expected, SUPER_ENCRYPTED_HASH_UNDECRYPTABLE, encryptor);
}

/// Simulates the OS encryption key being recreated.
fn super_encrypted_hash_with_rotated_key(disallow: bool) {
    let mut e = encrypted_with_disallow(disallow);
    e.store_initial_hashes();
    let expected = if disallow {
        ValueState::UNTRUSTED_UNKNOWN_VALUE
    } else {
        ValueState::TRUSTED_UNKNOWN_VALUE
    };
    let encryptor = Arc::clone(&e.rotated);
    e.expect_unknown_values_state(expected, SUPER_ENCRYPTED_HASH_UNDECRYPTABLE, encryptor);
}

fn atomic_pref_with_rotated_key(disallow: bool) {
    let mut e = encrypted_with_disallow(disallow);
    let path = "atomic.pref";
    let value = sv("value");
    let tampered_value = sv("tampered value");
    e.tx(true, |tx| {
        tx.store_hmac(path, Some(&value));
        tx.store_encrypted_hash(path, Some(&value));
    });

    let histograms = e.fixture.histograms.clone();
    let rotated = Arc::clone(&e.rotated);
    e.tx_with(rotated, |tx| {
        if disallow {
            // Without the legacy fallback there is nothing left to trust the value.
            assert_eq!(
                ValueState::UNTRUSTED_UNKNOWN_VALUE,
                tx.check_value(path, Some(&value), Some(3))
            );
            assert_eq!(
                ValueState::UNTRUSTED_UNKNOWN_VALUE,
                tx.check_value(path, Some(&tampered_value), None)
            );
        } else {
            // The legacy HMAC is used, as if the encrypted hash was missing.
            assert_eq!(
                ValueState::UNCHANGED_VIA_HMAC_FALLBACK,
                tx.check_value(path, Some(&value), Some(3))
            );
            assert_eq!(
                ValueState::CHANGED_VIA_HMAC_FALLBACK,
                tx.check_value(path, Some(&tampered_value), None)
            );
        }
    });
    expect_unique_sample(&histograms, KEY_LOSS_UNDECRYPTABLE_HISTOGRAM, 3, 1);
}

fn split_pref_with_rotated_key(disallow: bool) {
    let mut e = encrypted_with_disallow(disallow);
    let path = "split.pref";
    let split_value = dict_of(&[("a", "value a"), ("b", "value b")]);
    e.tx(true, |tx| {
        tx.store_split_hmac(path, Some(&split_value));
        tx.store_split_encrypted_hash(path, Some(&split_value));
    });

    let histograms = e.fixture.histograms.clone();
    let rotated = Arc::clone(&e.rotated);
    let mut invalid_keys = Vec::new();
    let state = e.tx_with(rotated, |tx| {
        tx.check_split_value(path, Some(&split_value), &mut invalid_keys, Some(5))
    });
    let expected = if disallow {
        ValueState::UNTRUSTED_UNKNOWN_VALUE
    } else {
        ValueState::UNCHANGED_VIA_HMAC_FALLBACK
    };
    assert_eq!(expected, state);
    assert!(invalid_keys.is_empty());
    expect_unique_sample(&histograms, KEY_LOSS_UNDECRYPTABLE_HISTOGRAM, 5, 2);
}

fn split_pref_with_rotated_key_detects_tampered_entry(disallow: bool) {
    let mut e = encrypted_with_disallow(disallow);
    let path = "split.pref";
    let mut split_value = dict_of(&[("a", "value a"), ("b", "value b")]);
    e.tx(true, |tx| {
        tx.store_split_hmac(path, Some(&split_value));
        tx.store_split_encrypted_hash(path, Some(&split_value));
    });

    split_value.insert("b".to_owned(), sv("tampered value b"));
    let rotated = Arc::clone(&e.rotated);
    let mut invalid_keys = Vec::new();
    let state = e.tx_with(rotated, |tx| {
        tx.check_split_value(path, Some(&split_value), &mut invalid_keys, None)
    });
    if disallow {
        assert_eq!(ValueState::UNTRUSTED_UNKNOWN_VALUE, state);
        assert!(invalid_keys.is_empty());
    } else {
        assert_eq!(ValueState::CHANGED_VIA_HMAC_FALLBACK, state);
        assert_eq!(vec!["b".to_owned()], invalid_keys);
    }
}

/// When encryption is unavailable, an encrypted hash that can't be checked is
/// kept if the legacy fallback is disallowed. With the fallback allowed it is
/// removed.
fn encrypted_hash_kept_when_encryption_unavailable(disallow: bool) {
    let mut e = encrypted_with_disallow(disallow);
    let path = "atomic.pref";
    let value = sv("value");
    let healthy = make_encryptor(&[provider("k1", Some(KEY_B))]);
    let denied = make_encryptor(&[provider("k1", None)]);
    assert!(!denied.is_encryption_available());

    {
        let healthy = Arc::clone(&healthy);
        e.tx_with(healthy, |tx| {
            tx.store_hmac(path, Some(&value));
            tx.store_encrypted_hash(path, Some(&value));
        });
    }
    let super_encrypted_hash = e.contents().get_super_encrypted_hash();
    assert!(!super_encrypted_hash.is_empty());
    e.tx_with(denied, |tx| {
        tx.store_hmac(path, Some(&value));
        tx.store_encrypted_hash(path, Some(&value));
    });

    let histograms = e.fixture.histograms.clone();
    let check = e.tx_with(healthy, |tx| {
        tx.record_super_encrypted_hash_result();
        tx.check_value(path, Some(&value), None)
    });
    if disallow {
        assert!(e
            .contents()
            .get_atomic_pref_authenticator(&get_enc_key(path))
            .is_some());
        assert_eq!(
            super_encrypted_hash,
            e.contents().get_super_encrypted_hash()
        );
        expect_unique_sample(
            &histograms,
            SUPER_ENCRYPTED_HASH_RESULT_HISTOGRAM,
            SUPER_ENCRYPTED_HASH_MATCH,
            1,
        );
        assert_eq!(ValueState::UNCHANGED_ENCRYPTED, check);
    } else {
        assert!(e
            .contents()
            .get_atomic_pref_authenticator(&get_enc_key(path))
            .is_none());
        expect_unique_sample(
            &histograms,
            SUPER_ENCRYPTED_HASH_RESULT_HISTOGRAM,
            SUPER_ENCRYPTED_HASH_MISMATCH,
            1,
        );
        assert_eq!(ValueState::UNCHANGED_VIA_HMAC_FALLBACK, check);
    }
}

/// A value that changes while encryption is unavailable is still detected once
/// the key is back if the fallback is disallowed (the old hash is kept), and
/// heals through the legacy HMAC otherwise (the old hash is removed).
fn value_changed_while_encryption_unavailable(disallow: bool) {
    let mut e = encrypted_with_disallow(disallow);
    let path = "atomic.pref";
    let value = sv("value");
    let new_value = sv("new value");
    let healthy = make_encryptor(&[provider("k1", Some(KEY_B))]);
    {
        let healthy = Arc::clone(&healthy);
        e.tx_with(healthy, |tx| {
            tx.store_hmac(path, Some(&value));
            tx.store_encrypted_hash(path, Some(&value));
        });
    }
    e.tx_with(make_encryptor(&[provider("k1", None)]), |tx| {
        tx.store_hmac(path, Some(&new_value));
        tx.store_encrypted_hash(path, Some(&new_value));
    });
    let expected = if disallow {
        ValueState::CHANGED_ENCRYPTED
    } else {
        ValueState::UNCHANGED_VIA_HMAC_FALLBACK
    };
    let state = e.tx_with(healthy, |tx| tx.check_value(path, Some(&new_value), None));
    assert_eq!(expected, state);
}

/// An encrypted hash that is still valid for the value is kept in both arms
/// when encryption is unavailable but decryption works. The provider tag does
/// not look like "v10".
fn valid_encrypted_hash_kept_when_encryption_unavailable(disallow: bool) {
    let mut e = encrypted_with_disallow(disallow);
    let path = "atomic.pref";
    let value = sv("value");
    let split_value = dict_of(&[("a", "value a")]);
    let healthy = make_encryptor(&[provider("v20", Some(KEY_B))]);
    e.tx_with(healthy, |tx| {
        tx.store_hmac(path, Some(&value));
        tx.store_encrypted_hash(path, Some(&value));
        tx.store_split_hmac("split.pref", Some(&split_value));
        tx.store_split_encrypted_hash("split.pref", Some(&split_value));
    });

    let decrypt_only = make_encryptor(&[ProviderSpec {
        tag: "v20",
        key: Some(KEY_B),
        use_for_encryption: false,
    }]);
    assert!(!decrypt_only.is_encryption_available());
    {
        let decrypt_only = Arc::clone(&decrypt_only);
        e.tx_with(decrypt_only, |tx| {
            tx.store_hmac(path, Some(&value));
            tx.store_encrypted_hash(path, Some(&value));
            tx.store_split_hmac("split.pref", Some(&split_value));
            tx.store_split_encrypted_hash("split.pref", Some(&split_value));
        });
    }

    e.tx_with(decrypt_only, |tx| {
        assert_eq!(
            ValueState::UNCHANGED_ENCRYPTED,
            tx.check_value(path, Some(&value), None)
        );
        let mut invalid_keys = Vec::new();
        assert_eq!(
            ValueState::UNCHANGED_ENCRYPTED,
            tx.check_split_value("split.pref", Some(&split_value), &mut invalid_keys, None)
        );
    });
}

macro_rules! param_tests {
    ($($name:ident => $body:ident;)*) => {$(
        #[test]
        fn $name() {
            $body(false);
            $body(true);
        }
    )*};
}

param_tests! {
    validates_persisted_hashes_param => validates_persisted_hashes;
    ignores_legacy_hmac_changes_param => ignores_legacy_hmac_changes;
    rejects_changed_encrypted_hashes_param => rejects_changed_encrypted_hashes;
    undecryptable_super_encrypted_hash_treated_as_missing_param => undecryptable_super_encrypted_hash_treated_as_missing;
    super_encrypted_hash_with_rotated_key_param => super_encrypted_hash_with_rotated_key;
    atomic_pref_with_rotated_key_param => atomic_pref_with_rotated_key;
    split_pref_with_rotated_key_param => split_pref_with_rotated_key;
    split_pref_with_rotated_key_detects_tampered_entry_param => split_pref_with_rotated_key_detects_tampered_entry;
    encrypted_hash_kept_when_encryption_unavailable_param => encrypted_hash_kept_when_encryption_unavailable;
    value_changed_while_encryption_unavailable_param => value_changed_while_encryption_unavailable;
    valid_encrypted_hash_kept_when_encryption_unavailable_param => valid_encrypted_hash_kept_when_encryption_unavailable;
}

// Tests that set the feature state of a single test.

#[test]
fn undecryptable_super_encrypted_hash_rejected_with_kill_switch() {
    let mut e = Encrypted::new(features_with(
        &TREAT_UNDECRYPTABLE_ENCRYPTED_HASH_AS_MISSING,
        false,
    ));
    e.store_initial_hashes();
    e.tamper_super_encrypted_hash();
    let encryptor = Arc::clone(&e.test);
    e.expect_unknown_values_state(
        ValueState::UNTRUSTED_UNKNOWN_VALUE,
        SUPER_ENCRYPTED_HASH_UNDECRYPTABLE,
        encryptor,
    );
}

#[test]
fn atomic_pref_with_rotated_key_and_kill_switch() {
    let mut e = Encrypted::new(features_with(
        &TREAT_UNDECRYPTABLE_ENCRYPTED_HASH_AS_MISSING,
        false,
    ));
    let path = "atomic.pref";
    let value = sv("value");
    e.tx(true, |tx| {
        tx.store_hmac(path, Some(&value));
        tx.store_encrypted_hash(path, Some(&value));
    });
    let rotated = Arc::clone(&e.rotated);
    let state = e.tx_with(rotated, |tx| tx.check_value(path, Some(&value), None));
    assert_eq!(ValueState::CHANGED_ENCRYPTED, state);
}

/// A value that does not match an encrypted hash that can be decrypted is still
/// reported as changed, regardless of the legacy HMAC.
#[test]
fn atomic_pref_decryptable_mismatch_is_changed() {
    let mut e = Encrypted::new(FeatureList::default());
    let path = "atomic.pref";
    let value = sv("value");
    let tampered_value = sv("tampered value");
    e.tx(true, |tx| {
        tx.store_encrypted_hash(path, Some(&value));
        tx.store_hmac(path, Some(&tampered_value));
    });
    let state = e.tx(true, |tx| tx.check_value(path, Some(&tampered_value), None));
    assert_eq!(ValueState::CHANGED_ENCRYPTED, state);
}

/// If any entry of a split preference can be decrypted, the key is not lost, so
/// entries that can not be decrypted are not downgraded to the legacy HMAC.
#[test]
fn split_pref_with_partially_undecryptable_entries() {
    let mut e = Encrypted::new(FeatureList::default());
    let path = "split.pref";
    let split_value = dict_of(&[("a", "value a"), ("b", "value b")]);
    e.tx(true, |tx| {
        tx.store_split_hmac(path, Some(&split_value));
        tx.store_split_encrypted_hash(path, Some(&split_value));
    });

    // Re-encrypt the hash for "b" only with the rotated key.
    let value_b = sv("value b");
    let rotated_hash = e
        .store
        .compute_encrypted_hash("split.pref.b", Some(&value_b), &e.rotated);
    e.contents()
        .set_split_pref_authenticator(&get_enc_key(path), "b", &rotated_hash);

    let rotated = Arc::clone(&e.rotated);
    let mut invalid_keys = Vec::new();
    let state = e.tx_with(rotated, |tx| {
        tx.check_split_value(path, Some(&split_value), &mut invalid_keys, None)
    });
    assert_eq!(ValueState::CHANGED_ENCRYPTED, state);
    assert_eq!(vec!["a".to_owned()], invalid_keys);
}
