// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/device_signals/core/system_signals/hashing_utils.{h,cc}`.

use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::Path;

use crypto_s1::hash::{hash_file, FileLike, HashKind, SHA256_SIZE};
use crypto_s1::primitives::Primitives;

/// Wraps a `std::fs::File` as the `base::File` of `crypto::hash::HashFile`.
struct OpenFile {
    file: File,
}

impl FileLike for OpenFile {
    fn is_valid(&self) -> bool {
        true
    }

    /// Reads into `buffer`, retrying on interrupts as `base::File` does. Any
    /// other error is `None`.
    fn read_at_current_pos(&mut self, buffer: &mut [u8]) -> Option<usize> {
        loop {
            match self.file.read(buffer) {
                Ok(bytes_read) => return Some(bytes_read),
                Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                Err(_) => return None,
            }
        }
    }
}

/// `HashFile`: the SHA-256 digest of the file at `file_path`, as raw bytes.
/// Returns `None` when the file cannot be opened or read.
///
/// `primitives` supplies the SHA-256 implementation.
pub fn hash_file_at_path(primitives: &dyn Primitives, file_path: &Path) -> Option<Vec<u8>> {
    let file = File::open(file_path).ok()?;
    let mut file = OpenFile { file };
    let mut digest = [0u8; SHA256_SIZE];
    if !hash_file(primitives, HashKind::Sha256, &mut file, &mut digest) {
        return None;
    }
    Some(digest.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;

    fn write_temp_file(name: &str, contents: &[u8]) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "components-services-s6-hashing-{}-{}",
            std::process::id(),
            name
        ));
        std::fs::create_dir_all(&dir).expect("create test directory");
        let path = dir.join("file.bin");
        std::fs::write(&path, contents).expect("write test file");
        path
    }

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn hashes_empty_file() {
        let path = write_temp_file("empty", b"");
        let digest = hash_file_at_path(&ReferencePrimitives, &path).expect("digest");
        assert_eq!(
            hex(&digest),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn hashes_abc() {
        let path = write_temp_file("abc", b"abc");
        let digest = hash_file_at_path(&ReferencePrimitives, &path).expect("digest");
        assert_eq!(digest.len(), 32);
        assert_eq!(
            hex(&digest),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn hashes_more_than_one_buffer() {
        let data = vec![0x61u8; 10_000];
        let path = write_temp_file("long", &data);
        let digest = hash_file_at_path(&ReferencePrimitives, &path).expect("digest");
        let expected = crypto_s1::hash::sha256(&ReferencePrimitives, &data);
        assert_eq!(digest, expected.to_vec());
    }

    #[test]
    fn missing_file_has_no_digest() {
        let path = std::env::temp_dir().join("components-services-s6-no-such-file.bin");
        assert_eq!(hash_file_at_path(&ReferencePrimitives, &path), None);
    }

    #[test]
    fn directory_has_no_digest() {
        let path = std::env::temp_dir();
        assert_eq!(hash_file_at_path(&ReferencePrimitives, &path), None);
    }
}
