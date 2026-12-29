// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/nigori/nigori_storage_impl.h` and `.cc`: stores
//! the local Nigori data in a file, encrypted with an `os_crypt_async`
//! encryptor.
//!
//! The C++ file uses `base::ImportantFileWriter::WriteFileAtomically`, which
//! writes a temporary file and renames it. [`write_file_atomically`] does the
//! same, with a temporary name that is unique to the process, so two writers
//! never share a temporary file.
//!
//! The C++ `DCHECK_CALLED_ON_VALID_SEQUENCE` is a debug assertion here, on the
//! thread that made the object.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::ThreadId;

use chromium_proto::components::sync::protocol::nigori_local_data::NigoriLocalData;
use chromium_proto::wire::Message;
use components_services_s1::os_crypt_async::common::encryptor::Encryptor;
use components_sync_s4::nigori::nigori_storage::NigoriStorage;

/// `NigoriStorageImpl`: keeps the `NigoriLocalData` in the file at `path`.
pub struct NigoriStorageImpl {
    /// `path_`: the file that holds the encrypted data.
    path: PathBuf,
    /// `encryptor_`: encrypts and decrypts the data. It is never absent. The C++
    /// `CHECK`s that it is not null, and here the type guarantees it.
    encryptor: Arc<Encryptor>,
    /// The thread that made the object, for the `DCHECK_CALLED_ON_VALID_SEQUENCE`.
    thread: ThreadId,
}

impl NigoriStorageImpl {
    /// `NigoriStorageImpl(path, encryptor)`.
    pub fn new(path: &Path, encryptor: Arc<Encryptor>) -> Self {
        Self {
            path: path.to_path_buf(),
            encryptor,
            thread: std::thread::current().id(),
        }
    }

    /// `DCHECK_CALLED_ON_VALID_SEQUENCE(sequence_checker_)`.
    fn check_called_on_valid_thread(&self) {
        debug_assert_eq!(self.thread, std::thread::current().id());
    }
}

impl Drop for NigoriStorageImpl {
    /// `~NigoriStorageImpl`: only the sequence check, which is a `DCHECK`.
    fn drop(&mut self) {
        self.check_called_on_valid_thread();
    }
}

impl NigoriStorage for NigoriStorageImpl {
    /// Encrypts `data` and atomically stores it in the file. Nothing is written
    /// when the data cannot be serialized, or cannot be encrypted, or the file
    /// cannot be written. The C++ logs each of these errors, and the log is not
    /// ported.
    fn store_data(&mut self, data: &NigoriLocalData) {
        self.check_called_on_valid_thread();

        let serialized_data = data.encode();
        if serialized_data.is_empty() {
            return;
        }

        let mut encrypted_data = Vec::new();
        if !self
            .encryptor
            .encrypt_string_to(&serialized_data, &mut encrypted_data)
        {
            return;
        }

        write_file_atomically(&self.path, &encrypted_data);
    }

    /// Reads and decrypts the file. Returns `None` when the file does not
    /// exist, or cannot be read, decrypted or parsed.
    fn restore_data(&mut self) -> Option<NigoriLocalData> {
        self.check_called_on_valid_thread();
        if !self.path.exists() {
            return None;
        }

        let encrypted_data = std::fs::read(&self.path).ok()?;

        let mut serialized_data = Vec::new();
        if !self
            .encryptor
            .decrypt_string(&encrypted_data, &mut serialized_data, None)
        {
            return None;
        }

        NigoriLocalData::decode(&serialized_data).ok()
    }

    /// Deletes the file. Errors are ignored, as in `base::DeleteFile`.
    fn clear_data(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Counts the temporary files made by this process, so that their names differ.
static NEXT_TEMPORARY: AtomicU64 = AtomicU64::new(0);

/// Writes `data` to `path` through a temporary file next to it, which is then
/// renamed to `path`, so that the file is never half written. Returns whether
/// the file was written. The temporary file is removed when a step fails.
pub fn write_file_atomically(path: &Path, data: &[u8]) -> bool {
    let number = NEXT_TEMPORARY.fetch_add(1, Ordering::Relaxed);
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(format!(".{}.{number}.tmp", std::process::id()));
    let temporary = PathBuf::from(temporary);

    // mkstemp, which the C++ uses, makes the file readable by its owner only.
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let written = options.open(&temporary).and_then(|mut file| {
        file.write_all(data)?;
        file.sync_all()
    });
    let renamed = written.is_ok() && std::fs::rename(&temporary, path).is_ok();
    if !renamed {
        let _ = std::fs::remove_file(&temporary);
    }
    renamed
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_proto::components::sync::protocol::data_type_state::{
        DataTypeState, DataTypeState_InitialSyncState,
    };
    use chromium_proto::components::sync::protocol::entity_metadata::EntityMetadata;
    use chromium_proto::components::sync::protocol::nigori_local_data::NigoriModel;
    use components_services_s1::os_crypt_async::common::encryptor::{Cipher, Key, KeyRing};
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};

    /// A stand-in cipher for these tests only. It is NOT cryptography: it does
    /// not hide data. It keeps what the encryptor needs: a wrong key, nonce or
    /// tag fails to open, and a changed byte fails. The tests use the AES-256-GCM
    /// key only, so the CBC methods are never called.
    struct TestOnlyCipher;

    /// A hash of `parts` and `counter`, for the stand-in keystream and tag.
    fn hash_of(parts: &[&[u8]], counter: u64) -> u64 {
        let mut hasher = DefaultHasher::new();
        for part in parts {
            part.hash(&mut hasher);
        }
        counter.hash(&mut hasher);
        hasher.finish()
    }

    fn keystream(key: &[u8], nonce: &[u8], len: usize) -> Vec<u8> {
        let mut stream = Vec::with_capacity(len + 8);
        let mut counter = 0u64;
        while stream.len() < len {
            stream.extend_from_slice(&hash_of(&[key, nonce], counter).to_le_bytes());
            counter += 1;
        }
        stream.truncate(len);
        stream
    }

    fn xor_with(data: &[u8], stream: &[u8]) -> Vec<u8> {
        data.iter().zip(stream).map(|(a, b)| a ^ b).collect()
    }

    /// The 16-byte tag over `ciphertext`.
    fn tag(key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Vec<u8> {
        let mut tag = hash_of(&[key, nonce, ciphertext], 0).to_le_bytes().to_vec();
        tag.extend_from_slice(&hash_of(&[key, nonce, ciphertext], 1).to_le_bytes());
        tag
    }

    impl Cipher for TestOnlyCipher {
        fn aes_256_gcm_seal(&self, key: &[u8], nonce: &[u8], plaintext: &[u8]) -> Vec<u8> {
            let mut out = xor_with(plaintext, &keystream(key, nonce, plaintext.len()));
            let tag = tag(key, nonce, &out);
            out.extend_from_slice(&tag);
            out
        }

        fn aes_256_gcm_open(&self, key: &[u8], nonce: &[u8], ciphertext: &[u8]) -> Option<Vec<u8>> {
            let split = ciphertext.len().checked_sub(16)?;
            let (body, tag_bytes) = ciphertext.split_at(split);
            if tag(key, nonce, body) != tag_bytes {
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
            for (index, chunk) in out.chunks_mut(8).enumerate() {
                let bytes = hash_of(&[b"random"], index as u64).to_le_bytes();
                let len = chunk.len();
                chunk.copy_from_slice(&bytes[..len]);
            }
        }
    }

    /// An encryptor with one AES-256-GCM key, for `os_crypt_async` provider "TEST".
    fn make_encryptor() -> Arc<Encryptor> {
        let mut keys = KeyRing::new();
        keys.insert(
            "TEST".to_owned(),
            Some(Key::new(
                &[7u8; 32],
                chromium_mojom::components::os_crypt::r#async::common::algorithm::Algorithm::kAES256GCM,
            )),
        );
        Arc::new(Encryptor::new(keys, "TEST", Arc::new(TestOnlyCipher)))
    }

    /// A folder that is removed when the test ends.
    struct TestDir(PathBuf);

    impl TestDir {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir()
                .join(format!("nigori-storage-impl-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).ok();
            Self(path)
        }

        fn file_path(&self) -> PathBuf {
            self.0.join("some_file")
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn make_some_nigori_local_data() -> NigoriLocalData {
        NigoriLocalData {
            data_type_state: Some(DataTypeState {
                initial_sync_state: Some(DataTypeState_InitialSyncState::INITIAL_SYNC_DONE),
                ..Default::default()
            }),
            entity_metadata: Some(EntityMetadata {
                sequence_number: Some(1),
                ..Default::default()
            }),
            nigori_model: Some(NigoriModel {
                encrypt_everything: Some(true),
                ..Default::default()
            }),
            ..Default::default()
        }
    }

    #[test]
    fn should_be_able_to_restore_after_write() {
        let dir = TestDir::new("restore");
        let mut writer_storage = NigoriStorageImpl::new(&dir.file_path(), make_encryptor());
        let write_data = make_some_nigori_local_data();
        writer_storage.store_data(&write_data);

        // A different storage object reads, as after a browser restart.
        let mut reader_storage = NigoriStorageImpl::new(&dir.file_path(), make_encryptor());
        let read_data = reader_storage.restore_data();
        assert!(read_data.is_some());
        assert_eq!(
            read_data.map(|data| data.encode()),
            Some(write_data.encode())
        );
    }

    #[test]
    fn should_return_none_when_file_not_exists() {
        let dir = TestDir::new("missing");
        let mut storage = NigoriStorageImpl::new(&dir.file_path(), make_encryptor());
        assert_eq!(storage.restore_data(), None);
    }

    #[cfg(unix)]
    #[test]
    fn should_write_file_readable_by_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = TestDir::new("permissions");
        let mut storage = NigoriStorageImpl::new(&dir.file_path(), make_encryptor());
        storage.store_data(&make_some_nigori_local_data());
        let mode = std::fs::metadata(dir.file_path())
            .map(|metadata| metadata.permissions().mode() & 0o777)
            .unwrap_or(0);
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn should_remove_file() {
        let dir = TestDir::new("remove");
        let mut storage = NigoriStorageImpl::new(&dir.file_path(), make_encryptor());
        storage.store_data(&make_some_nigori_local_data());
        assert!(dir.file_path().exists());
        storage.clear_data();
        assert!(!dir.file_path().exists());
    }
}
