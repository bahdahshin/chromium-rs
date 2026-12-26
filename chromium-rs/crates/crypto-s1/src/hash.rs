// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! SHA-2 hashes, one-shot and incremental.

use crate::primitives::{HashState, Primitives};

pub const SHA256_SIZE: usize = 32;
pub const SHA384_SIZE: usize = 48;
pub const SHA512_SIZE: usize = 64;

/// The SHA-2 algorithms. `kSha256` and the other C++ enumerators are `Sha256`
/// and so on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HashKind {
    Sha256,
    Sha384,
    Sha512,
}

/// Returns the digest size of `kind` in bytes.
pub const fn digest_size_for_hash_kind(kind: HashKind) -> usize {
    match kind {
        HashKind::Sha256 => SHA256_SIZE,
        HashKind::Sha384 => SHA384_SIZE,
        HashKind::Sha512 => SHA512_SIZE,
    }
}

/// `crypto::hash::Sha256`. The C++ `std::string_view` overload takes the same
/// bytes, so both are this function.
pub fn sha256(primitives: &dyn Primitives, data: &[u8]) -> [u8; SHA256_SIZE] {
    let mut result = [0; SHA256_SIZE];
    hash_into(primitives, HashKind::Sha256, data, &mut result);
    result
}

/// `crypto::hash::Sha512`. The C++ `std::string_view` overload is this function.
pub fn sha512(primitives: &dyn Primitives, data: &[u8]) -> [u8; SHA512_SIZE] {
    let mut result = [0; SHA512_SIZE];
    hash_into(primitives, HashKind::Sha512, data, &mut result);
    result
}

/// `crypto::hash::Hash`, which returns the digest. The C++ `std::string_view`
/// overload is this function too.
#[must_use]
pub fn hash(primitives: &dyn Primitives, kind: HashKind, data: &[u8]) -> Vec<u8> {
    let mut result = vec![0; digest_size_for_hash_kind(kind)];
    hash_into(primitives, kind, data, &mut result);
    result
}

/// `crypto::hash::Hash` with a caller-provided digest. The digest must have the
/// size of `kind`.
///
/// # Panics
///
/// Panics if `digest` does not have the digest size of `kind`.
pub fn hash_into(primitives: &dyn Primitives, kind: HashKind, data: &[u8], digest: &mut [u8]) {
    let mut hasher = Hasher::new(primitives, kind);
    hasher.update(data);
    hasher.finish(digest);
}

/// `crypto::hash::Hasher`: a hash that takes its input in pieces.
///
/// The C++ move constructor and move assignment copy the state. Here a move moves
/// it, which has the same result because the source cannot be used afterwards.
pub struct Hasher {
    /// `None` after `finish`.
    state: Option<Box<dyn HashState>>,
}

impl Hasher {
    /// Starts a hash of `kind`.
    pub fn new(primitives: &dyn Primitives, kind: HashKind) -> Self {
        Self {
            state: Some(primitives.hash_start(kind)),
        }
    }

    /// Adds `data` to the hash.
    ///
    /// # Panics
    ///
    /// Panics if called after `finish`.
    pub fn update(&mut self, data: &[u8]) {
        match self.state.as_mut() {
            Some(state) => state.update(data),
            None => panic!("Hasher::Update() called after Hasher::Finish()"),
        }
    }

    /// Writes the digest to `digest` and ends the hash.
    ///
    /// # Panics
    ///
    /// Panics if called twice, or if `digest` does not have the digest size.
    pub fn finish(&mut self, digest: &mut [u8]) {
        let Some(state) = self.state.as_mut() else {
            panic!("Hasher::Finish() called multiple times");
        };
        assert_eq!(digest.len(), state.digest_size());
        let result = state.finish();
        self.state = None;
        for (out, value) in digest.iter_mut().zip(result) {
            *out = value;
        }
    }
}

impl Clone for Hasher {
    /// Copies the state of the hash. Panics if the hash has been finished.
    fn clone(&self) -> Self {
        let Some(state) = self.state.as_ref() else {
            panic!("Hasher copied after Hasher::Finish()");
        };
        Self {
            state: Some(state.clone_state()),
        }
    }
}

/// A file that can be read at its current position. `base::File` in C++.
pub trait FileLike {
    fn is_valid(&self) -> bool;
    /// Reads into `buffer` and returns the number of bytes read, or `None` on an
    /// error.
    fn read_at_current_pos(&mut self, buffer: &mut [u8]) -> Option<usize>;
}

/// `crypto::hash::HashFile`: hashes the rest of `file`. On failure the digest is
/// set to zeros.
#[must_use]
pub fn hash_file(
    primitives: &dyn Primitives,
    kind: HashKind,
    file: &mut dyn FileLike,
    digest: &mut [u8],
) -> bool {
    if !file.is_valid() {
        digest.fill(0);
        return false;
    }
    let mut hasher = Hasher::new(primitives, kind);
    loop {
        let mut buffer = [0u8; 4096];
        let Some(bytes_read) = file.read_at_current_pos(&mut buffer) else {
            digest.fill(0);
            return false;
        };
        if bytes_read == 0 {
            hasher.finish(digest);
            return true;
        }
        let read = buffer.get(..bytes_read).unwrap_or(&buffer);
        hasher.update(read);
    }
}
