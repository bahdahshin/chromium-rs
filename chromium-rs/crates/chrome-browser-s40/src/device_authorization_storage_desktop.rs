// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/webauthn/device_authorization_storage_desktop.{h,cc}`.
//!
//! The synchronous storage of the device authorization keys of desktop. It keeps
//! the keys of each account in memory, and persists them in an encrypted
//! `DeviceAuthorizationLocalStorage` file. The C++ class lives on a background
//! blocking sequence, owned through `base::SequenceBound`. Here the caller owns
//! it, and its methods take `&self` or `&mut self`, so no sequence checker is
//! needed.
//!
//! The encrypted file is written with `ImportantFileWriter` in C++. It is
//! written here through a temporary file of its own name, created with mode
//! 0600, and renamed over the file. The protos are in
//! [`crate::device_authorization_protos`].

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use chromium_proto::wire::Message;
use components_services_s1::os_crypt_async::common::encryptor::{DecryptFlags, Encryptor};
use crypto_s1::secure_util::{secure_mem_equal, secure_zero_buffer};
use google_apis_gaia_s1::gaia_id::GaiaId;

use crate::device_authorization_protos::{
    CachedDeviceAuthorizationKeys, DeviceAuthorizationLocalStorage,
};

/// The file name within the profile directory that holds the encrypted keys.
pub const DEVICE_AUTHORIZATION_KEYS_FILE_NAME: &str = "device_authorization_keys.pb";

/// Zeroes the key bytes of `cached_keys`.
fn zero_cached_keys(cached_keys: &mut CachedDeviceAuthorizationKeys) {
    if !cached_keys.has_keys() {
        return;
    }
    if let Some(keys) = cached_keys.keys.as_mut() {
        for key in &mut keys.keys {
            if let Some(bytes) = key.key.as_mut() {
                secure_zero_buffer(bytes);
            }
        }
    }
}

/// Zeroes the key bytes of every account of `storage_proto`.
fn zero_local_storage_proto(storage_proto: &mut DeviceAuthorizationLocalStorage) {
    for cached_keys in storage_proto.keys_by_gaia_id.values_mut() {
        zero_cached_keys(cached_keys);
    }
}

/// Whether two cached keys have the same cache version and the same keys, by
/// constant-time comparison of the key bytes.
fn cached_keys_equal(
    lhs: &CachedDeviceAuthorizationKeys,
    rhs: &CachedDeviceAuthorizationKeys,
) -> bool {
    if lhs.cache_version() != rhs.cache_version() || lhs.keys().keys.len() != rhs.keys().keys.len()
    {
        return false;
    }
    for (lhs_key, rhs_key) in lhs.keys().keys.iter().zip(rhs.keys().keys.iter()) {
        if lhs_key.version.unwrap_or(0) != rhs_key.version.unwrap_or(0) {
            return false;
        }
        let lhs_bytes = lhs_key.key.as_deref().unwrap_or_default();
        let rhs_bytes = rhs_key.key.as_deref().unwrap_or_default();
        if lhs_bytes.len() != rhs_bytes.len() || !secure_mem_equal(lhs_bytes, rhs_bytes) {
            return false;
        }
    }
    true
}

/// The counter of the names of the temporary files of this process.
static NEXT_TEMPORARY_FILE: AtomicU64 = AtomicU64::new(0);

/// `ImportantFileWriter::WriteFileAtomically`: writes `content` to a temporary
/// file beside `path`, and renames it over `path`. Returns false if either step
/// fails. The temporary file is removed if the rename fails.
fn write_file_atomically(path: &Path, content: &[u8]) -> bool {
    let Some(file_name) = path.file_name() else {
        return false;
    };
    let directory = path.parent().unwrap_or_else(|| Path::new("."));
    for _ in 0..100 {
        let mut temporary_name = file_name.to_os_string();
        temporary_name.push(format!(
            ".tmp{}_{}",
            std::process::id(),
            NEXT_TEMPORARY_FILE.fetch_add(1, Ordering::Relaxed)
        ));
        let temporary_path = directory.join(temporary_name);
        let file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary_path);
        match file {
            Ok(mut file) => {
                let written = file
                    .write_all(content)
                    .and_then(|()| file.sync_all())
                    .is_ok();
                drop(file);
                if written && fs::rename(&temporary_path, path).is_ok() {
                    return true;
                }
                let _ = fs::remove_file(&temporary_path);
                return false;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(_) => return false,
        }
    }
    false
}

/// `base::DeleteFile`: removes a file, or an empty directory. A path that does
/// not exist counts as deleted.
fn delete_file(path: &Path) -> bool {
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(error) => return error.kind() == io::ErrorKind::NotFound,
    };
    let result = if metadata.is_dir() {
        fs::remove_dir(path)
    } else {
        fs::remove_file(path)
    };
    match result {
        Ok(()) => true,
        Err(error) => error.kind() == io::ErrorKind::NotFound,
    }
}

/// Encrypts `storage_proto` and writes it to `file_path`.
fn write_storage_proto_to_disk(
    file_path: &Path,
    encryptor: &Encryptor,
    storage_proto: &DeviceAuthorizationLocalStorage,
) -> bool {
    let mut serialized = storage_proto.encode();
    let encrypted_content = encryptor.encrypt_string(&serialized);
    secure_zero_buffer(&mut serialized);
    let Some(encrypted_content) = encrypted_content else {
        return false;
    };
    write_file_atomically(file_path, &encrypted_content)
}

/// The synchronous storage backend for desktop device authorization keys.
pub struct DeviceAuthorizationStorageDesktop {
    file_path: PathBuf,
    encryptor: Arc<Encryptor>,
    /// The keys of each account. The C++ type is `base::flat_map`, which is
    /// sorted by key, as a `BTreeMap` is.
    accounts: BTreeMap<GaiaId, CachedDeviceAuthorizationKeys>,
}

impl DeviceAuthorizationStorageDesktop {
    /// Makes the storage, and loads the keys that are persisted in `file_path`.
    /// The encryptor is required, so the C++ `CHECK` on it is the type here.
    pub fn new(file_path: PathBuf, encryptor: Arc<Encryptor>) -> Self {
        let mut storage = Self {
            file_path,
            encryptor,
            accounts: BTreeMap::new(),
        };
        storage.read_from_disk();
        storage
    }

    /// The cached keys of `gaia_id`, or `None` if none are cached.
    pub fn get_cached_keys(&self, gaia_id: &GaiaId) -> Option<CachedDeviceAuthorizationKeys> {
        self.accounts.get(gaia_id).cloned()
    }

    /// Persists `keys` for `gaia_id`, and updates the cache only if the write
    /// succeeds. Returns true, without writing, if `keys` match the cached keys
    /// of `gaia_id`. Returns false if `gaia_id` is empty, or if the encryption or
    /// the write fails.
    pub fn store_keys(&mut self, gaia_id: &GaiaId, keys: &CachedDeviceAuthorizationKeys) -> bool {
        if gaia_id.empty() {
            return false;
        }
        if let Some(existing) = self.accounts.get(gaia_id) {
            if cached_keys_equal(existing, keys) {
                return true;
            }
        }

        let mut storage_proto = DeviceAuthorizationLocalStorage::default();
        for (existing_gaia_id, cached_keys) in &self.accounts {
            if existing_gaia_id == gaia_id {
                continue;
            }
            storage_proto
                .keys_by_gaia_id
                .insert(existing_gaia_id.as_str().to_owned(), cached_keys.clone());
        }
        storage_proto
            .keys_by_gaia_id
            .insert(gaia_id.as_str().to_owned(), keys.clone());

        let written = write_storage_proto_to_disk(&self.file_path, &self.encryptor, &storage_proto);
        zero_local_storage_proto(&mut storage_proto);
        if written {
            // The old keys of the account are zeroed, then replaced.
            if let Some(mut old_keys) = self.accounts.insert(gaia_id.clone(), keys.clone()) {
                zero_cached_keys(&mut old_keys);
            }
        }
        written
    }

    /// Removes the cached keys of every account that is not in
    /// `active_gaia_ids`, and persists the rest. The file is deleted when no
    /// account remains. Nothing is written if no account was removed.
    pub fn retain_keys_for_accounts(&mut self, active_gaia_ids: &BTreeSet<GaiaId>) {
        let mut any_removed = false;
        for (gaia_id, cached_keys) in &mut self.accounts {
            if !active_gaia_ids.contains(gaia_id) {
                zero_cached_keys(cached_keys);
                any_removed = true;
            }
        }
        if !any_removed {
            return;
        }
        self.accounts
            .retain(|gaia_id, _| active_gaia_ids.contains(gaia_id));

        // If deleting the file fails, the file is overwritten with the empty
        // storage below, so that stale keys are not left on disk.
        if self.accounts.is_empty() && delete_file(&self.file_path) {
            return;
        }

        let mut storage_proto = DeviceAuthorizationLocalStorage::default();
        for (gaia_id, cached_keys) in &self.accounts {
            storage_proto
                .keys_by_gaia_id
                .insert(gaia_id.as_str().to_owned(), cached_keys.clone());
        }
        write_storage_proto_to_disk(&self.file_path, &self.encryptor, &storage_proto);
        zero_local_storage_proto(&mut storage_proto);
    }

    /// Loads the keys of the file, if it exists and can be read and decrypted.
    /// A file that is re-encrypted with the current key is written again.
    fn read_from_disk(&mut self) {
        // `base::PathExists`.
        if !self.file_path.exists() {
            return;
        }

        let Ok(ciphertext) = fs::read(&self.file_path) else {
            return;
        };

        let mut decrypt_flags = DecryptFlags::default();
        let Some(mut decrypted_content) = self
            .encryptor
            .decrypt_data(&ciphertext, Some(&mut decrypt_flags))
        else {
            return;
        };

        let mut storage_proto = DeviceAuthorizationLocalStorage::default();
        let parsed = storage_proto.merge_partial(&decrypted_content).is_ok();
        secure_zero_buffer(&mut decrypted_content);
        if !parsed {
            zero_local_storage_proto(&mut storage_proto);
            return;
        }

        if decrypt_flags.should_reencrypt {
            write_storage_proto_to_disk(&self.file_path, &self.encryptor, &storage_proto);
        }

        for (gaia_id_str, mut cached_keys) in std::mem::take(&mut storage_proto.keys_by_gaia_id) {
            if gaia_id_str.is_empty() {
                zero_cached_keys(&mut cached_keys);
                continue;
            }
            match self.accounts.entry(GaiaId::new(gaia_id_str)) {
                Entry::Vacant(entry) => {
                    entry.insert(cached_keys);
                }
                Entry::Occupied(_) => zero_cached_keys(&mut cached_keys),
            }
        }
    }
}

impl Drop for DeviceAuthorizationStorageDesktop {
    fn drop(&mut self) {
        for cached_keys in self.accounts.values_mut() {
            zero_cached_keys(cached_keys);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::Arc;

    use components_services_s1::os_crypt_async::common::encryptor::{
        Cipher, Encryptor, Key, KeyRing,
    };
    use crypto_s1::reference::{digest, hmac, Alg};
    use crypto_s1::secure_util::secure_mem_equal;
    use google_apis_gaia_s1::gaia_id::GaiaId;

    use super::{DeviceAuthorizationStorageDesktop, DEVICE_AUTHORIZATION_KEYS_FILE_NAME};
    use crate::device_authorization_protos::{
        CachedDeviceAuthorizationKeys, GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKey,
    };

    const GAIA_ID_1: &str = "gaia_id_1";
    const GAIA_ID_2: &str = "gaia_id_2";
    const KEY_MATERIAL_1: &str = "0123456789abcdef0123456789abcdef";
    const KEY_MATERIAL_2: &str = "fedcba9876543210fedcba9876543210";

    const TAG_LEN: usize = 16;
    const BLOCK_LEN: usize = 32;

    /// A stand-in for AES-256-GCM, for these tests only. It is NOT cryptography: it
    /// uses a keystream of SHA-256 and a truncated HMAC-SHA-256 tag. It has the
    /// properties that the encryptor relies on: a wrong key, nonce or tag fails to
    /// open, and random bytes differ between calls. The AES-128-CBC methods are not
    /// used, since these tests make only AES-256-GCM keys.
    struct FakeCipher {
        random_counter: AtomicU64,
    }

    fn xor_keystream(key: &[u8], nonce: &[u8], data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len());
        for (index, chunk) in data.chunks(BLOCK_LEN).enumerate() {
            let mut input = Vec::new();
            input.extend_from_slice(key);
            input.extend_from_slice(nonce);
            input.extend_from_slice(&(index as u64).to_le_bytes());
            let stream = digest(Alg::Sha256, &input);
            out.extend(chunk.iter().zip(stream.iter()).map(|(a, b)| a ^ b));
        }
        out
    }

    fn fake_tag(key: &[u8], nonce: &[u8], body: &[u8]) -> Vec<u8> {
        let mut input = Vec::new();
        input.extend_from_slice(nonce);
        input.extend_from_slice(body);
        hmac(Alg::Sha256, key, &input)[..TAG_LEN].to_vec()
    }

    impl Cipher for FakeCipher {
        fn aes_256_gcm_seal(&self, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
            let mut out = xor_keystream(key, nonce, plaintext);
            let tag = fake_tag(key, nonce, &out);
            out.extend_from_slice(&tag);
            out
        }

        fn aes_256_gcm_open(&self, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
            let split = ciphertext.len().checked_sub(TAG_LEN)?;
            let (body, tag) = ciphertext.split_at(split);
            if !secure_mem_equal(tag, &fake_tag(key, nonce, body)) {
                return None;
            }
            Some(xor_keystream(key, nonce, body))
        }

        fn aes_128_cbc_encrypt(&self, key: &[u8], iv: &[u8], plaintext: &[u8]) -> Vec<u8> {
            xor_keystream(key, iv, plaintext)
        }

        fn aes_128_cbc_decrypt(&self, key: &[u8], iv: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
            Some(xor_keystream(key, iv, ciphertext))
        }

        fn random_bytes(&self, out: &mut [u8]) {
            let counter = self.random_counter.fetch_add(1, Ordering::Relaxed);
            let mut seed = counter.to_le_bytes().to_vec();
            seed.extend_from_slice(b"random");
            let mut filled = 0;
            let mut block = 0_u64;
            while filled < out.len() {
                let mut input = seed.clone();
                input.extend_from_slice(&block.to_le_bytes());
                let stream = digest(Alg::Sha256, &input);
                let take = (out.len() - filled).min(stream.len());
                out[filled..filled + take].copy_from_slice(&stream[..take]);
                filled += take;
                block += 1;
            }
        }
    }

    fn fake_cipher() -> Arc<dyn Cipher> {
        Arc::new(FakeCipher {
            random_counter: AtomicU64::new(1),
        })
    }

    /// `GetTestEncryptorForTesting`: two keys. The first one is used for
    /// encryption, under the prefix "k1".
    fn test_encryptor() -> Arc<Encryptor> {
        let mut keys: KeyRing = KeyRing::new();
        keys.insert(
            "k1".to_owned(),
            Some(Key::new(&[0x11; Key::AES256_GCM_KEY_SIZE], chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm::kAES256GCM)),
        );
        keys.insert(
            "k2".to_owned(),
            Some(Key::new(&[0x22; Key::AES256_GCM_KEY_SIZE], chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm::kAES256GCM)),
        );
        Arc::new(Encryptor::new(keys, "k1", fake_cipher()))
    }

    /// `CreateEncryptorWithKeyProviders`: one key per provider. The last one is
    /// used for encryption.
    fn encryptor_with_key_providers(provider_names: &[&str]) -> Arc<Encryptor> {
        let mut keys: KeyRing = KeyRing::new();
        for (index, name) in provider_names.iter().enumerate() {
            let fill = 0x41 + index as u8;
            keys.insert(
                (*name).to_owned(),
                Some(Key::new(&[fill; Key::AES256_GCM_KEY_SIZE], chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm::kAES256GCM)),
            );
        }
        let provider_for_encryption = provider_names.last().copied().unwrap_or_default();
        Arc::new(Encryptor::new(keys, provider_for_encryption, fake_cipher()))
    }

    /// `GetTestEncryptorWithoutKeysForTesting`.
    fn encryptor_without_keys() -> Arc<Encryptor> {
        Arc::new(Encryptor::empty(fake_cipher()))
    }

    fn create_cached_keys(
        cache_version: i32,
        key_version: i32,
        key_material: &str,
    ) -> CachedDeviceAuthorizationKeys {
        let mut cached_keys = CachedDeviceAuthorizationKeys {
            cache_version: Some(cache_version),
            ..CachedDeviceAuthorizationKeys::default()
        };
        cached_keys.mutable_keys().keys.push(
            GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKey {
                version: Some(key_version),
                key: Some(key_material.as_bytes().to_vec()),
                ..GetDeviceAuthorizationKeyResponse_DeviceAuthorizationKey::default()
            },
        );
        cached_keys
    }

    fn key_version(cached_keys: &CachedDeviceAuthorizationKeys, index: usize) -> i32 {
        cached_keys.keys().keys[index].version.unwrap_or(0)
    }

    fn key_bytes(cached_keys: &CachedDeviceAuthorizationKeys, index: usize) -> Vec<u8> {
        cached_keys.keys().keys[index]
            .key
            .clone()
            .unwrap_or_default()
    }

    fn contains_bytes(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }

    /// `ScopedTempDir`: a directory under the temporary directory of the system,
    /// removed when dropped.
    struct ScopedTempDir {
        path: PathBuf,
    }

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    impl ScopedTempDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "chrome_browser_s40_device_auth_{}_{}",
                std::process::id(),
                NEXT_DIR.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir(&path).expect("create the temporary directory");
            Self { path }
        }
    }

    impl Drop for ScopedTempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    struct Fixture {
        temp_dir: ScopedTempDir,
        encryptor: Arc<Encryptor>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                temp_dir: ScopedTempDir::new(),
                encryptor: test_encryptor(),
            }
        }

        fn storage_file_path(&self) -> PathBuf {
            self.temp_dir.path.join(DEVICE_AUTHORIZATION_KEYS_FILE_NAME)
        }

        fn storage(&self) -> DeviceAuthorizationStorageDesktop {
            DeviceAuthorizationStorageDesktop::new(
                self.storage_file_path(),
                Arc::clone(&self.encryptor),
            )
        }
    }

    fn read_bytes(path: &Path) -> Vec<u8> {
        fs::read(path).expect("read the file")
    }

    #[test]
    fn should_store_and_read_encrypted_keys_across_restarts() {
        let fixture = Fixture::new();
        let path = fixture.storage_file_path();
        let gaia_1 = GaiaId::new(GAIA_ID_1.to_owned());
        {
            let mut storage = fixture.storage();
            assert!(storage.get_cached_keys(&gaia_1).is_none());
            assert!(storage.store_keys(&gaia_1, &create_cached_keys(2, 7, KEY_MATERIAL_1)));
        }

        assert!(path.exists());
        let raw_file_bytes = read_bytes(&path);
        assert!(!contains_bytes(&raw_file_bytes, GAIA_ID_1.as_bytes()));
        assert!(!contains_bytes(&raw_file_bytes, KEY_MATERIAL_1.as_bytes()));

        {
            let reloaded_storage = fixture.storage();
            let cached = reloaded_storage
                .get_cached_keys(&gaia_1)
                .expect("the keys were stored");
            assert_eq!(cached.cache_version(), 2);
            assert_eq!(cached.keys().keys.len(), 1);
            assert_eq!(key_version(&cached, 0), 7);
            assert_eq!(key_bytes(&cached, 0), KEY_MATERIAL_1.as_bytes());
        }
    }

    #[test]
    fn should_skip_disk_write_when_storing_identical_keys_and_write_updated_keys() {
        let fixture = Fixture::new();
        let path = fixture.storage_file_path();
        let gaia_1 = GaiaId::new(GAIA_ID_1.to_owned());
        let mut storage = fixture.storage();

        assert!(storage.store_keys(&gaia_1, &create_cached_keys(1, 5, KEY_MATERIAL_1)));
        let bytes_after_first_store = read_bytes(&path);

        // Storing identical keys should skip rewriting the file, which would
        // produce different ciphertext because of a fresh random nonce.
        assert!(storage.store_keys(&gaia_1, &create_cached_keys(1, 5, KEY_MATERIAL_1)));
        let bytes_after_identical_store = read_bytes(&path);
        assert_eq!(bytes_after_identical_store, bytes_after_first_store);

        // Storing updated keys should rewrite the file and update the cached value.
        assert!(storage.store_keys(&gaia_1, &create_cached_keys(1, 6, KEY_MATERIAL_2)));
        let bytes_after_updated_store = read_bytes(&path);
        assert_ne!(bytes_after_updated_store, bytes_after_first_store);

        let cached = storage
            .get_cached_keys(&gaia_1)
            .expect("the keys are cached");
        assert_eq!(cached.keys().keys.len(), 1);
        assert_eq!(key_version(&cached, 0), 6);
        assert_eq!(key_bytes(&cached, 0), KEY_MATERIAL_2.as_bytes());
    }

    #[test]
    fn should_retain_keys_only_for_active_accounts() {
        let fixture = Fixture::new();
        let path = fixture.storage_file_path();
        let gaia_1 = GaiaId::new(GAIA_ID_1.to_owned());
        let gaia_2 = GaiaId::new(GAIA_ID_2.to_owned());
        {
            let mut storage = fixture.storage();
            assert!(storage.store_keys(&gaia_1, &create_cached_keys(1, 1, KEY_MATERIAL_1)));
            assert!(storage.store_keys(&gaia_2, &create_cached_keys(1, 2, KEY_MATERIAL_2)));

            let bytes_before = read_bytes(&path);

            // Retaining both active accounts should not trigger a disk write.
            storage.retain_keys_for_accounts(&BTreeSet::from([gaia_1.clone(), gaia_2.clone()]));
            let bytes_after_noop = read_bytes(&path);
            assert_eq!(bytes_after_noop, bytes_before);

            // Retaining only `gaia_1` should remove `gaia_2` from memory and disk.
            storage.retain_keys_for_accounts(&BTreeSet::from([gaia_1.clone()]));
            assert!(storage.get_cached_keys(&gaia_1).is_some());
            assert!(storage.get_cached_keys(&gaia_2).is_none());
        }

        let reloaded_storage = fixture.storage();
        assert!(reloaded_storage.get_cached_keys(&gaia_1).is_some());
        assert!(reloaded_storage.get_cached_keys(&gaia_2).is_none());
    }

    #[test]
    fn should_delete_file_when_all_accounts_are_removed() {
        let fixture = Fixture::new();
        let path = fixture.storage_file_path();
        let gaia_1 = GaiaId::new(GAIA_ID_1.to_owned());
        {
            let mut storage = fixture.storage();
            assert!(storage.store_keys(&gaia_1, &create_cached_keys(1, 1, KEY_MATERIAL_1)));
            assert!(path.exists());

            storage.retain_keys_for_accounts(&BTreeSet::new());
            assert!(storage.get_cached_keys(&gaia_1).is_none());
            assert!(!path.exists());
        }

        let reloaded_storage = fixture.storage();
        assert!(reloaded_storage.get_cached_keys(&gaia_1).is_none());
    }

    #[test]
    fn should_reencrypt_file_when_decrypt_flags_indicate_reencryption_needed() {
        let fixture = Fixture::new();
        let path = fixture.storage_file_path();
        let gaia_1 = GaiaId::new(GAIA_ID_1.to_owned());

        let encryptor_v1 = encryptor_with_key_providers(&["v1"]);
        {
            let mut storage_v1 = DeviceAuthorizationStorageDesktop::new(path.clone(), encryptor_v1);
            assert!(storage_v1.store_keys(&gaia_1, &create_cached_keys(1, 1, KEY_MATERIAL_1)));
        }

        let bytes_before = read_bytes(&path);
        assert!(bytes_before.starts_with(b"v1"));

        let encryptor_v2 = encryptor_with_key_providers(&["v1", "v2"]);
        let storage_v2 = DeviceAuthorizationStorageDesktop::new(path.clone(), encryptor_v2);
        let cached = storage_v2
            .get_cached_keys(&gaia_1)
            .expect("the keys are read");
        assert_eq!(cached.keys().keys.len(), 1);
        assert_eq!(key_bytes(&cached, 0), KEY_MATERIAL_1.as_bytes());

        let bytes_after = read_bytes(&path);
        assert!(bytes_after.starts_with(b"v2"));
    }

    #[test]
    fn should_handle_file_read_error_when_path_is_directory() {
        let fixture = Fixture::new();
        fs::create_dir(fixture.storage_file_path()).expect("create the directory");

        let storage = fixture.storage();
        assert!(storage
            .get_cached_keys(&GaiaId::new(GAIA_ID_1.to_owned()))
            .is_none());
    }

    #[test]
    fn should_handle_decryption_failed_when_file_is_not_valid_ciphertext() {
        let fixture = Fixture::new();
        fs::write(fixture.storage_file_path(), "not_valid_ciphertext").expect("write the file");

        let storage = fixture.storage();
        assert!(storage
            .get_cached_keys(&GaiaId::new(GAIA_ID_1.to_owned()))
            .is_none());
    }

    #[test]
    fn should_handle_proto_parse_error_when_decrypted_content_is_not_valid_proto() {
        let fixture = Fixture::new();
        let encrypted_invalid_proto = fixture
            .encryptor
            .encrypt_string(b"invalid_proto_bytes")
            .expect("encryption succeeds");
        fs::write(fixture.storage_file_path(), encrypted_invalid_proto).expect("write the file");

        let storage = fixture.storage();
        assert!(storage
            .get_cached_keys(&GaiaId::new(GAIA_ID_1.to_owned()))
            .is_none());
    }

    #[test]
    fn should_not_cache_keys_in_memory_when_encryptor_has_no_keys() {
        let fixture = Fixture::new();
        let mut storage = DeviceAuthorizationStorageDesktop::new(
            fixture.storage_file_path(),
            encryptor_without_keys(),
        );
        let gaia_1 = GaiaId::new(GAIA_ID_1.to_owned());

        assert!(!storage.store_keys(&gaia_1, &create_cached_keys(1, 1, KEY_MATERIAL_1)));
        assert!(storage.get_cached_keys(&gaia_1).is_none());
    }

    #[test]
    fn should_not_cache_keys_in_memory_when_file_write_fails() {
        let fixture = Fixture::new();
        let path = fixture.storage_file_path();
        let gaia_1 = GaiaId::new(GAIA_ID_1.to_owned());
        let mut storage = fixture.storage();

        // Make the storage file path a non-empty directory so that the atomic
        // file replacement fails.
        fs::create_dir_all(path.join("subdir")).expect("create the directory");

        assert!(!storage.store_keys(&gaia_1, &create_cached_keys(1, 1, KEY_MATERIAL_1)));
        assert!(storage.get_cached_keys(&gaia_1).is_none());

        // Seed `gaia_1`, then fail an overwrite and verify that the cached key
        // stays intact.
        fs::remove_dir_all(&path).expect("remove the directory");
        assert!(storage.store_keys(&gaia_1, &create_cached_keys(1, 1, KEY_MATERIAL_1)));
        fs::remove_file(&path).expect("remove the file");
        fs::create_dir_all(path.join("subdir")).expect("create the directory");

        assert!(!storage.store_keys(&gaia_1, &create_cached_keys(2, 2, KEY_MATERIAL_2)));
        let cached = storage.get_cached_keys(&gaia_1).expect("the old keys stay");
        assert_eq!(cached.cache_version(), 1);
        assert_eq!(cached.keys().keys.len(), 1);
        assert_eq!(key_version(&cached, 0), 1);
        assert_eq!(key_bytes(&cached, 0), KEY_MATERIAL_1.as_bytes());
    }

    #[test]
    fn should_reject_empty_gaia_id_in_store_keys() {
        let fixture = Fixture::new();
        let mut storage = fixture.storage();
        assert!(!storage.store_keys(
            &GaiaId::default(),
            &create_cached_keys(1, 1, KEY_MATERIAL_1)
        ));
        assert!(!fixture.storage_file_path().exists());
        assert!(storage.get_cached_keys(&GaiaId::default()).is_none());
    }
}
