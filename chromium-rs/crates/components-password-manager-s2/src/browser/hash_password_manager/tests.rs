// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of [`super::HashPasswordManager`], ported from
//! `hash_password_manager_unittest.cc`.
//!
//! The C++ tests use the real `os_crypt_async` cipher and the real clock. These
//! tests use [`XorTestCipher`], which is NOT cryptography and is only for these
//! tests, and a [`TestClock`] that moves one second per save.

use super::test_support::{make_service, register};
use super::*;
use crate::browser::password_hash_data::calculate_password_hash;
use chromium_base::time::{TestClock, TimeDelta};
use chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm;
use components_prefs_s2::pref_service::PrefService;
use components_services_s1::os_crypt_async::common::encryptor::{Cipher, Key, KeyRing};
use crypto_s1::reference::ReferencePrimitives;
use std::cell::Cell;
use std::rc::Rc;

/// A cipher for these tests only. It XORs the data with a keystream and adds a
/// checksum tag. A wrong key or nonce, or a changed byte, fails to open. It
/// does not hide the data, and it is not secure.
struct XorTestCipher;

fn checksum(parts: &[&[u8]]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for &byte in *part {
            hash ^= u64::from(byte);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn keystream(key: &[u8], nonce: &[u8], len: usize) -> Vec<u8> {
    let mut state = checksum(&[key, nonce]) | 1;
    (0..len)
        .map(|_| {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        })
        .collect()
}

fn xor_with(data: &[u8], stream: &[u8]) -> Vec<u8> {
    data.iter().zip(stream).map(|(a, b)| a ^ b).collect()
}

fn tag(key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> [u8; 8] {
    checksum(&[key, nonce, ciphertext]).to_le_bytes()
}

impl Cipher for XorTestCipher {
    fn aes_256_gcm_seal(&self, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
        let mut out = xor_with(plaintext, &keystream(key, nonce, plaintext.len()));
        out.extend_from_slice(&tag(key, nonce, &out));
        out
    }

    fn aes_256_gcm_open(&self, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
        let split = ciphertext.len().checked_sub(8)?;
        let (body, received_tag) = ciphertext.split_at(split);
        if tag(key, nonce, body) != received_tag {
            return None;
        }
        Some(xor_with(body, &keystream(key, nonce, body.len())))
    }

    fn aes_128_cbc_encrypt(&self, key: &[u8], iv: &[u8], plaintext: &[u8]) -> Vec<u8> {
        xor_with(plaintext, &keystream(key, iv, plaintext.len()))
    }

    fn aes_128_cbc_decrypt(&self, key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
        Some(xor_with(ciphertext, &keystream(key, iv, ciphertext.len())))
    }

    fn random_bytes(&self, out: &mut [u8]) {
        thread_local! {
            static COUNTER: Cell<u64> = const { Cell::new(1) };
        }
        for byte in out.iter_mut() {
            let next = COUNTER.with(|counter| {
                let value = counter
                    .get()
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1);
                counter.set(value);
                value
            });
            *byte = (next >> 33) as u8;
        }
    }
}

/// The random bytes of the tests: `SecureRandom` that counts.
struct CountingRandom(Cell<u8>);

impl SecureRandom for CountingRandom {
    fn fill(&self, out: &mut [u8]) {
        for byte in out.iter_mut() {
            let next = self.0.get().wrapping_add(1);
            self.0.set(next);
            *byte = next;
        }
    }
}

fn test_encryptor() -> Arc<Encryptor> {
    let mut keys = KeyRing::new();
    keys.insert(
        "test".to_string(),
        Some(Key::new(&[7u8; 32], Algorithm::kAES256GCM)),
    );
    Arc::new(Encryptor::new(keys, "test", Arc::new(XorTestCipher)))
}

/// The state that the tests need, with the preference services.
struct Fixture {
    prefs: Rc<PrefService>,
    local_prefs: Rc<PrefService>,
    encryptor: Arc<Encryptor>,
    primitives: ReferencePrimitives,
    rng: CountingRandom,
    clock: TestClock,
}

impl Fixture {
    fn new() -> Self {
        let (prefs, _) = make_service(|registry| {
            register(registry, PASSWORD_HASH_DATA_LIST, Value::List(Vec::new()));
        });
        let (local_prefs, _) = make_service(|registry| {
            register(
                registry,
                LOCAL_PASSWORD_HASH_DATA_LIST,
                Value::List(Vec::new()),
            );
        });
        Self {
            prefs,
            local_prefs,
            encryptor: test_encryptor(),
            primitives: ReferencePrimitives,
            rng: CountingRandom(Cell::new(0)),
            clock: TestClock::default(),
        }
    }

    fn manager(&self) -> HashPasswordManager<'_> {
        let mut manager = HashPasswordManager::new(
            self.encryptor.clone(),
            &self.primitives,
            &self.rng,
            &self.clock,
        );
        manager.set_prefs(Some(&self.prefs));
        manager.set_local_prefs(Some(&self.local_prefs));
        manager
    }

    /// Moves the clock on by a second, so that the saves are in order.
    fn tick(&self) {
        self.clock.advance(TimeDelta::from_secs_f64(1.0));
    }
}

fn utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn encrypt_string(encryptor: &Encryptor, plain_text: &[u8]) -> String {
    match encryptor.encrypt_string(plain_text) {
        Some(encrypted) => base64_encode(&encrypted),
        None => String::new(),
    }
}

/// `EncryptAndSave` of the C++ tests: writes an entry to `pref_path` without the
/// manager, so that a test can make entries that the manager would not.
fn encrypt_and_save(
    encryptor: &Encryptor,
    data: &PasswordHashData,
    prefs: &PrefService,
    pref_path: &str,
) {
    let mut entry = Dict::new();
    entry.insert(
        "username".to_string(),
        Value::String(encrypt_string(
            encryptor,
            canonicalize_username(&data.username, data.is_gaia_password).as_bytes(),
        )),
    );
    entry.insert(
        "hash".to_string(),
        Value::String(encrypt_string(encryptor, data.hash.to_string().as_bytes())),
    );
    entry.insert(
        "salt_length".to_string(),
        Value::String(encrypt_string(
            encryptor,
            &length_and_salt_to_string(&data.salt, data.length),
        )),
    );
    entry.insert(
        "is_gaia".to_string(),
        Value::String(encrypt_string(
            encryptor,
            data.is_gaia_password.to_string().as_bytes(),
        )),
    );
    entry.insert("last_signin".to_string(), Value::Double(0.0));
    ScopedListPrefUpdate::new(prefs, pref_path).get(|list| list.push(Value::Dict(entry)));
}

fn list_len(prefs: &PrefService, path: &str) -> usize {
    prefs.get_list(path).len()
}

#[test]
fn saving_password_hash_data() {
    let fixture = Fixture::new();
    assert!(!fixture.prefs.has_pref_path(PASSWORD_HASH_DATA_LIST));
    let manager = fixture.manager();

    let password = utf16("password");
    let username = "user@example.com";
    // Saving the same password again changes neither the hash, the length nor
    // the salt.
    manager.save_password_hash(username, &password, true);
    assert!(fixture.prefs.has_pref_path(PASSWORD_HASH_DATA_LIST));
    let current = manager.retrieve_password_hash(username, true);
    fixture.tick();
    manager.save_password_hash(username, &password, true);
    let existing = manager.retrieve_password_hash(username, true);
    assert_eq!(
        current.as_ref().map(|d| d.hash),
        existing.as_ref().map(|d| d.hash)
    );
    assert_eq!(
        current.as_ref().map(|d| &d.salt),
        existing.as_ref().map(|d| &d.salt)
    );
    assert!(current.as_ref().is_some_and(|d| d.is_gaia_password));
    assert!(existing.as_ref().is_some_and(|d| d.is_gaia_password));

    // Saving a new password with force_update replaces the hash.
    let new_password = utf16("new_password");
    let new_password_data = PasswordHashData::new(
        username.to_string(),
        &new_password,
        true,
        true,
        &fixture.primitives,
        &fixture.rng,
    );
    assert!(manager.save_password_hash_data(&new_password_data));
    let replaced = manager.retrieve_password_hash(username, true);
    assert_ne!(
        current.map(|d| d.hash),
        replaced.map(|d| d.hash),
        "the hash was replaced"
    );
}

#[test]
fn saving_password_hash_data_not_canonicalized() {
    let fixture = Fixture::new();
    assert!(!fixture.prefs.has_pref_path(PASSWORD_HASH_DATA_LIST));
    let manager = fixture.manager();

    let password = utf16("password");
    let canonical_username = "user@gmail.com";
    let username = "US.ER@gmail.com";
    let gmail_prefix = "user";
    manager.save_password_hash(canonical_username, &password, true);
    assert!(fixture.prefs.has_pref_path(PASSWORD_HASH_DATA_LIST));
    assert_eq!(list_len(&fixture.prefs, PASSWORD_HASH_DATA_LIST), 1);
    assert_eq!(
        manager
            .retrieve_password_hash(canonical_username, true)
            .map(|d| d.username),
        Some(canonical_username.to_string())
    );

    // Saving the same password with a username that is not canonicalized does
    // not change the hash.
    let current = manager.retrieve_password_hash(username, true);
    fixture.tick();
    manager.save_password_hash(username, &password, true);
    let existing = manager.retrieve_password_hash(username, true);
    assert_eq!(
        current.as_ref().map(|d| d.hash),
        existing.as_ref().map(|d| d.hash)
    );
    assert_eq!(list_len(&fixture.prefs, PASSWORD_HASH_DATA_LIST), 1);
    assert_eq!(
        manager
            .retrieve_password_hash(username, true)
            .map(|d| d.username),
        Some(canonical_username.to_string())
    );

    manager.save_password_hash(gmail_prefix, &password, true);
    assert_eq!(
        manager
            .retrieve_password_hash(gmail_prefix, true)
            .map(|d| d.hash),
        current.as_ref().map(|d| d.hash)
    );
    assert_eq!(list_len(&fixture.prefs, PASSWORD_HASH_DATA_LIST), 1);
    assert_eq!(
        manager
            .retrieve_password_hash(gmail_prefix, true)
            .map(|d| d.username),
        Some(canonical_username.to_string())
    );

    // A password saved with only the gmail prefix is canonicalized into the full
    // gmail user name.
    manager.save_password_hash("user.name", &password, true);
    assert_eq!(list_len(&fixture.prefs, PASSWORD_HASH_DATA_LIST), 2);
    assert_eq!(
        manager
            .retrieve_password_hash("user.name", true)
            .map(|d| d.username),
        Some("username@gmail.com".to_string())
    );
}

#[test]
fn saving_gaia_password_and_non_gaia_password() {
    let fixture = Fixture::new();
    assert!(!fixture.prefs.has_pref_path(PASSWORD_HASH_DATA_LIST));
    let manager = fixture.manager();

    let password = utf16("password");
    let username = "user@example.com";
    manager.save_password_hash(username, &password, true);
    assert!(fixture.prefs.has_pref_path(PASSWORD_HASH_DATA_LIST));
    assert_eq!(manager.retrieve_all_password_hashes().len(), 1);

    // The same password, this time not a Gaia password: a second entry.
    fixture.tick();
    manager.save_password_hash(username, &password, false);
    assert_eq!(manager.retrieve_all_password_hashes().len(), 2);
}

#[test]
fn saving_multiple_hashes_and_retrieve_all() {
    let fixture = Fixture::new();
    assert!(!fixture.prefs.has_pref_path(PASSWORD_HASH_DATA_LIST));
    let manager = fixture.manager();

    let password = utf16("password");
    // Save the password hash of six different users.
    for name in [
        "username1",
        "username2",
        "username3",
        "username4",
        "username5",
        "username6",
    ] {
        fixture.tick();
        manager.save_password_hash(name, &password, true);
    }
    fixture.tick();
    manager.save_password_hash("username3", &password, false);

    // Only the five most recent Gaia password hashes are kept, and one
    // enterprise hash is kept: six in all.
    assert_eq!(manager.retrieve_all_password_hashes().len(), 6);
    assert!(!manager.has_password_hash("username1", true));
    assert!(!manager.has_password_hash("username1", false));
    assert!(manager.has_password_hash("username2", true));
    assert!(!manager.has_password_hash("username2", false));
    assert!(manager.has_password_hash("username3", true));
    assert!(manager.has_password_hash("username3", false));
    assert!(manager.has_password_hash("username4", true));
    assert!(!manager.has_password_hash("username4", false));
    assert!(manager.has_password_hash("username5", true));
    assert!(!manager.has_password_hash("username5", false));
    assert!(manager.has_password_hash("username6", true));
    assert!(!manager.has_password_hash("username6", false));
}

#[test]
fn clearing_password_hash_data() {
    let fixture = Fixture::new();
    assert!(!fixture.prefs.has_pref_path(PASSWORD_HASH_DATA_LIST));
    let manager = fixture.manager();

    manager.save_password_hash("username1", &utf16("sync_password"), true);
    manager.save_password_hash("username2", &utf16("sync_password"), true);
    manager.save_password_hash("username3", &utf16("enterprise_password"), false);
    manager.save_password_hash("username4", &utf16("enterprise_password"), false);
    manager.clear_saved_password_hash("other_username", true);
    assert_eq!(manager.retrieve_all_password_hashes().len(), 4);
    manager.clear_saved_password_hash("username2", false);
    assert_eq!(manager.retrieve_all_password_hashes().len(), 4);
    manager.clear_saved_password_hash("username3", false);
    assert!(!manager.has_password_hash("username3", false));
    assert_eq!(manager.retrieve_all_password_hashes().len(), 3);
    manager.clear_all_password_hash(true);
    assert_eq!(manager.retrieve_all_password_hashes().len(), 1);
    manager.clear_all_password_hash(false);
    assert_eq!(manager.retrieve_all_password_hashes().len(), 0);
}

#[test]
fn retrieving_password_hash_data() {
    let fixture = Fixture::new();
    assert!(!fixture.prefs.has_pref_path(PASSWORD_HASH_DATA_LIST));
    let manager = fixture.manager();

    manager.save_password_hash("username@gmail.com", &utf16("password"), true);
    assert_eq!(manager.retrieve_all_password_hashes().len(), 1);
    assert!(manager
        .retrieve_password_hash("username@gmail.com", false)
        .is_none());
    let Some(data) = manager.retrieve_password_hash("username@gmail.com", true) else {
        panic!("the saved hash should be found");
    };
    assert_eq!(data.length, 8);
    assert_eq!(data.salt.len(), 16);
    let expected_hash =
        calculate_password_hash(&fixture.primitives, &utf16("password"), &data.salt);
    assert_eq!(data.hash, expected_hash);

    // A username that is not canonicalized finds the same entry.
    assert!(manager
        .retrieve_password_hash("user.name@gmail.com", true)
        .is_some());
    assert!(manager
        .retrieve_password_hash("USER.NAME@gmail.com", true)
        .is_some());
    assert!(manager
        .retrieve_password_hash("non_existing_user", true)
        .is_none());
}

#[test]
fn enterprise_password_hashes_are_migrated_to_local_state() {
    let fixture = Fixture::new();
    let manager = fixture.manager();

    let password = utf16("password");
    let phd1 = PasswordHashData::new(
        "user1".into(),
        &password,
        true,
        true,
        &fixture.primitives,
        &fixture.rng,
    );
    let phd2 = PasswordHashData::new(
        "user2".into(),
        &password,
        true,
        false,
        &fixture.primitives,
        &fixture.rng,
    );
    let phd3 = PasswordHashData::new(
        "user3".into(),
        &password,
        true,
        true,
        &fixture.primitives,
        &fixture.rng,
    );
    let phd4 = PasswordHashData::new(
        "user4".into(),
        &password,
        true,
        false,
        &fixture.primitives,
        &fixture.rng,
    );
    encrypt_and_save(
        &fixture.encryptor,
        &phd1,
        &fixture.prefs,
        PASSWORD_HASH_DATA_LIST,
    );
    encrypt_and_save(
        &fixture.encryptor,
        &phd2,
        &fixture.prefs,
        PASSWORD_HASH_DATA_LIST,
    );
    encrypt_and_save(
        &fixture.encryptor,
        &phd3,
        &fixture.prefs,
        PASSWORD_HASH_DATA_LIST,
    );
    encrypt_and_save(
        &fixture.encryptor,
        &phd4,
        &fixture.prefs,
        PASSWORD_HASH_DATA_LIST,
    );
    // All four hashes are saved under the profile pref.
    assert_eq!(list_len(&fixture.prefs, PASSWORD_HASH_DATA_LIST), 4);

    manager.migrate_enterprise_password_hashes();
    // The enterprise hashes have been moved.
    assert_eq!(list_len(&fixture.prefs, PASSWORD_HASH_DATA_LIST), 2);
    assert_eq!(
        list_len(&fixture.local_prefs, LOCAL_PASSWORD_HASH_DATA_LIST),
        2
    );

    manager.clear_all_password_hash(false);
    assert_eq!(
        list_len(&fixture.local_prefs, LOCAL_PASSWORD_HASH_DATA_LIST),
        0
    );
}

#[test]
fn querying_default_empty_pref_list_does_not_crash() {
    let fixture = Fixture::new();
    let manager = fixture.manager();

    let username = "user@example.com";
    assert_eq!(manager.retrieve_all_password_hashes().len(), 0);
    assert!(manager.retrieve_password_hash(username, true).is_none());
    assert!(manager.retrieve_password_hash(username, false).is_none());
    assert!(!manager.has_password_hash(username, true));
    assert!(!manager.has_password_hash(username, false));
}

#[test]
fn state_callback_runs_only_for_a_changed_password() {
    let fixture = Fixture::new();
    let manager = fixture.manager();
    let seen: Rc<std::cell::RefCell<Vec<String>>> = Rc::new(std::cell::RefCell::new(Vec::new()));
    let sink = seen.clone();
    let _subscription =
        manager.register_state_callback(move |name| sink.borrow_mut().push(name.to_string()));

    let password = utf16("password");
    // The first sign-in is not a change.
    manager.save_password_hash("user@example.com", &password, true);
    assert!(seen.borrow().is_empty());
    // Saving the same password again is not a change either.
    manager.save_password_hash("user@example.com", &password, true);
    assert!(seen.borrow().is_empty());
    // A new password is a change.
    manager.save_password_hash("user@example.com", &utf16("new password"), true);
    assert_eq!(*seen.borrow(), vec!["user@example.com".to_string()]);
}
