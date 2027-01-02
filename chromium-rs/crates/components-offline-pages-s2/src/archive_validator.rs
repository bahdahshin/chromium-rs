// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/offline_pages/core/archive_validator.h` and `.cc`.
//!
//! The SHA-256 computation is the `crypto::hash` of the C++ code. Here it is
//! [`crypto_s1::hash::Hasher`], which runs on the [`Primitives`] that the caller
//! supplies. Every constructor and function that hashes takes that argument,
//! because the C++ default constructor had the BoringSSL primitives built in.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use crypto_s1::hash::{HashKind, Hasher, SHA256_SIZE};
use crypto_s1::primitives::Primitives;

/// Size of the read buffer of `GetSizeAndComputeDigest`.
const READ_BUFFER_SIZE: usize = 1024;

/// Computes the SHA-256 digest of an archive that is read in pieces.
pub struct ArchiveValidator {
    hash: Hasher,
}

impl ArchiveValidator {
    /// `ArchiveValidator()`. `primitives` supplies the SHA-256 implementation.
    pub fn new(primitives: &dyn Primitives) -> Self {
        Self {
            hash: Hasher::new(primitives, HashKind::Sha256),
        }
    }

    /// `Update(base::span<const uint8_t>)`. The `std::string_view` overload of C++
    /// is this same method, called with `as_bytes()`.
    pub fn update(&mut self, buffer: &[u8]) {
        self.hash.update(buffer);
    }

    /// `Finish()`. Returns the 32 bytes of the digest, which are binary data.
    pub fn finish(&mut self) -> Vec<u8> {
        let mut result = vec![0u8; SHA256_SIZE];
        self.hash.finish(&mut result);
        result
    }

    /// Computes a SHA-256 digest of the specified file. An empty digest is
    /// returned if it cannot be computed.
    pub fn compute_digest(primitives: &dyn Primitives, file_path: &Path) -> Vec<u8> {
        let (_, digest) = Self::get_size_and_compute_digest(primitives, file_path);
        digest
    }

    /// Retrieves the file size and computes a SHA-256 digest for the specified
    /// file. `(0, [])` is returned if the size and digest cannot be obtained.
    pub fn get_size_and_compute_digest(
        primitives: &dyn Primitives,
        file_path: &Path,
    ) -> (i64, Vec<u8>) {
        let Ok(mut file) = File::open(file_path) else {
            return (0, Vec::new());
        };

        let mut archive_validator = ArchiveValidator::new(primitives);

        let mut buffer = [0u8; READ_BUFFER_SIZE];
        let mut total_read: i64 = 0;
        loop {
            let Some(bytes_read) = read_some(&mut file, &mut buffer) else {
                return (0, Vec::new());
            };
            if bytes_read == 0 {
                return (total_read, archive_validator.finish());
            }
            total_read += bytes_read as i64;
            archive_validator.update(buffer.get(..bytes_read).unwrap_or(&buffer));
        }
    }

    /// Returns true if the specified file has `expected_file_size` and
    /// `expected_digest`.
    pub fn validate_file(
        primitives: &dyn Primitives,
        file_path: &Path,
        expected_file_size: i64,
        expected_digest: &[u8],
    ) -> bool {
        let Ok(metadata) = std::fs::metadata(file_path) else {
            return false;
        };
        let Ok(actual_file_size) = i64::try_from(metadata.len()) else {
            return false;
        };
        if expected_file_size != actual_file_size {
            return false;
        }

        let actual_digest = Self::compute_digest(primitives, file_path);
        expected_digest == actual_digest
    }
}

/// One `ReadAtCurrentPos` call: retries when interrupted, as `base::File` does.
/// `None` is an error.
fn read_some(file: &mut File, buffer: &mut [u8]) -> Option<usize> {
    loop {
        match file.read(buffer) {
            Ok(n) => return Some(n),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    const TEST_DATA_1: &[u8] = b"This is a test. ";
    const TEST_DATA_2: &[u8] = b"Hello World!";

    const SMALL_FILE_SIZE: usize = 2 * 1024;
    const BIG_FILE_SIZE: usize = 3 * 1024 * 1024;

    const EXPECTED_DIGEST_FOR_TEST_DATA: [u8; 32] = [
        0x9D, 0xBF, 0xED, 0xE4, 0x54, 0x16, 0xA6, 0xA3, 0x36, 0x2C, 0x88, 0xD8, 0xA8, 0x2A, 0x3A,
        0xF3, 0x51, 0x1A, 0x6E, 0x34, 0x7E, 0xEF, 0xA4, 0xD5, 0x1D, 0xDE, 0x2A, 0xD0, 0xFE, 0x39,
        0xE8, 0xA8,
    ];
    const EXPECTED_DIGEST_FOR_SMALL_FILE: [u8; 32] = [
        0x10, 0xFC, 0x3C, 0x51, 0xA1, 0x52, 0xE9, 0x0E, 0x5B, 0x90, 0x31, 0x9B, 0x60, 0x1D, 0x92,
        0xCC, 0xF3, 0x72, 0x90, 0xEF, 0x53, 0xC3, 0x5F, 0xF9, 0x25, 0x07, 0x68, 0x7D, 0x8A, 0x91,
        0x1A, 0x08,
    ];
    const EXPECTED_DIGEST_FOR_BIG_FILE: [u8; 32] = [
        0xF6, 0xDD, 0x7F, 0xEC, 0x85, 0x84, 0xAD, 0x00, 0x21, 0x9A, 0x44, 0x70, 0x71, 0xC1, 0xFA,
        0x36, 0x8A, 0x1C, 0xAE, 0xE4, 0xD9, 0xC1, 0x46, 0x08, 0x3D, 0x23, 0x37, 0x13, 0xDD, 0xCC,
        0xD2, 0xC0,
    ];

    fn make_content_of_size(size: usize) -> Vec<u8> {
        (0..size).map(|i| (i % 256) as u8).collect()
    }

    /// `ScopedTempDir`: a directory that is removed when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let name = format!(
                "archive_validator_test_{}_{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            );
            let path = std::env::temp_dir().join(name);
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    struct Fixture {
        dir: TempDir,
        primitives: ReferencePrimitives,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                dir: TempDir::new(),
                primitives: ReferencePrimitives,
            }
        }

        fn primitives(&self) -> &dyn Primitives {
            &self.primitives
        }

        /// `CreateFileWithContent(content)`.
        fn create_file_with_content(&self, content: &[u8]) -> PathBuf {
            let path = self.dir.0.join("foo.txt");
            std::fs::write(&path, content).expect("write test file");
            path
        }
    }

    #[test]
    fn compute_digest_on_data() {
        let f = Fixture::new();
        let mut archive_validator = ArchiveValidator::new(f.primitives());
        archive_validator.update(TEST_DATA_1);
        archive_validator.update(TEST_DATA_2);
        let actual_digest = archive_validator.finish();
        assert_eq!(EXPECTED_DIGEST_FOR_TEST_DATA.as_slice(), actual_digest);
    }

    #[test]
    fn get_size_and_compute_digest_on_tiny_file() {
        let f = Fixture::new();
        let mut expected_data = TEST_DATA_1.to_vec();
        expected_data.extend_from_slice(TEST_DATA_2);
        let temp_file_path = f.create_file_with_content(&expected_data);
        let (size, digest) =
            ArchiveValidator::get_size_and_compute_digest(f.primitives(), &temp_file_path);
        assert_eq!(expected_data.len() as i64, size);
        assert_eq!(EXPECTED_DIGEST_FOR_TEST_DATA.as_slice(), digest);
    }

    #[test]
    fn get_size_and_compute_digest_on_small_file() {
        let f = Fixture::new();
        let expected_data = make_content_of_size(SMALL_FILE_SIZE);
        let temp_file_path = f.create_file_with_content(&expected_data);
        let (size, digest) =
            ArchiveValidator::get_size_and_compute_digest(f.primitives(), &temp_file_path);
        assert_eq!(SMALL_FILE_SIZE as i64, size);
        assert_eq!(EXPECTED_DIGEST_FOR_SMALL_FILE.as_slice(), digest);
    }

    #[test]
    fn get_size_and_compute_digest_on_big_file() {
        let f = Fixture::new();
        let expected_data = make_content_of_size(BIG_FILE_SIZE);
        let temp_file_path = f.create_file_with_content(&expected_data);
        let (size, digest) =
            ArchiveValidator::get_size_and_compute_digest(f.primitives(), &temp_file_path);
        assert_eq!(BIG_FILE_SIZE as i64, size);
        assert_eq!(EXPECTED_DIGEST_FOR_BIG_FILE.as_slice(), digest);
    }

    #[test]
    fn get_size_and_compute_digest_on_missing_file() {
        let f = Fixture::new();
        let missing = f.dir.0.join("missing.txt");
        let (size, digest) =
            ArchiveValidator::get_size_and_compute_digest(f.primitives(), &missing);
        assert_eq!(0, size);
        assert!(digest.is_empty());
        assert!(ArchiveValidator::compute_digest(f.primitives(), &missing).is_empty());
    }

    #[test]
    fn validate_small_file() {
        let f = Fixture::new();
        let expected_data = make_content_of_size(SMALL_FILE_SIZE);
        let temp_file_path = f.create_file_with_content(&expected_data);
        assert!(ArchiveValidator::validate_file(
            f.primitives(),
            &temp_file_path,
            SMALL_FILE_SIZE as i64,
            &EXPECTED_DIGEST_FOR_SMALL_FILE,
        ));
    }

    #[test]
    fn validate_big_file() {
        let f = Fixture::new();
        let expected_data = make_content_of_size(BIG_FILE_SIZE);
        let temp_file_path = f.create_file_with_content(&expected_data);
        assert!(ArchiveValidator::validate_file(
            f.primitives(),
            &temp_file_path,
            BIG_FILE_SIZE as i64,
            &EXPECTED_DIGEST_FOR_BIG_FILE,
        ));
    }

    #[test]
    fn validate_rejects_wrong_size_and_wrong_digest() {
        let f = Fixture::new();
        let expected_data = make_content_of_size(SMALL_FILE_SIZE);
        let temp_file_path = f.create_file_with_content(&expected_data);
        assert!(!ArchiveValidator::validate_file(
            f.primitives(),
            &temp_file_path,
            SMALL_FILE_SIZE as i64 + 1,
            &EXPECTED_DIGEST_FOR_SMALL_FILE,
        ));
        assert!(!ArchiveValidator::validate_file(
            f.primitives(),
            &temp_file_path,
            SMALL_FILE_SIZE as i64,
            &EXPECTED_DIGEST_FOR_BIG_FILE,
        ));
    }
}
