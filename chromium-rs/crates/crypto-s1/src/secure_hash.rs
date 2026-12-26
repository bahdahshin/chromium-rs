// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Hashes whose state can be copied, for example to hash a stream in pieces.

use crate::hash::HashKind;
use crate::primitives::{HashState, Primitives};

/// `crypto::SecureHash::Algorithm`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Algorithm {
    Sha256,
    Sha512,
}

/// `crypto::SecureHash`.
pub trait SecureHash {
    fn update(&mut self, input: &[u8]);
    /// Writes the digest to `output`. If `output` is shorter than the digest,
    /// only its length is written. If it is longer, the rest is not changed.
    fn finish(&mut self, output: &mut [u8]);
    fn get_hash_length(&self) -> usize;
    /// `SecureHash::Clone`.
    fn clone_box(&self) -> Box<dyn SecureHash>;
}

/// The state of `SecureHashSHA256` and `SecureHashSHA512`, which differ only in
/// the algorithm.
pub struct SecureHashImpl {
    kind: HashKind,
    state: Box<dyn HashState>,
}

impl SecureHashImpl {
    /// Starts a hash of `kind`.
    pub fn new(primitives: &dyn Primitives, kind: HashKind) -> Self {
        Self {
            kind,
            state: primitives.hash_start(kind),
        }
    }
}

impl Clone for SecureHashImpl {
    fn clone(&self) -> Self {
        Self {
            kind: self.kind,
            state: self.state.clone_state(),
        }
    }
}

impl SecureHash for SecureHashImpl {
    fn update(&mut self, input: &[u8]) {
        self.state.update(input);
    }

    fn finish(&mut self, output: &mut [u8]) {
        let digest = self.state.finish();
        for (out, value) in output.iter_mut().zip(digest) {
            *out = value;
        }
    }

    fn get_hash_length(&self) -> usize {
        self.state.digest_size()
    }

    fn clone_box(&self) -> Box<dyn SecureHash> {
        Box::new(self.clone())
    }
}

/// `crypto::SecureHash::Create`.
#[must_use]
pub fn create(primitives: &dyn Primitives, algorithm: Algorithm) -> Box<dyn SecureHash> {
    let kind = match algorithm {
        Algorithm::Sha256 => HashKind::Sha256,
        Algorithm::Sha512 => HashKind::Sha512,
    };
    Box::new(SecureHashImpl::new(primitives, kind))
}
