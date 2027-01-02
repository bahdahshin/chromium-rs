// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/quick_pair/fast_pair_handshake/fast_pair_key_pair.{h,cc}`.

/// The size of a Fast Pair private key, in bytes.
pub const PRIVATE_KEY_BYTE_SIZE: usize = 16;

/// The size of a Fast Pair public key, in bytes.
pub const PUBLIC_KEY_BYTE_SIZE: usize = 64;

/// A key pair for the encryption and decryption of Fast Pair messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyPair {
    private_key: [u8; PRIVATE_KEY_BYTE_SIZE],
    public_key: [u8; PUBLIC_KEY_BYTE_SIZE],
}

impl KeyPair {
    pub fn new(
        private_key: [u8; PRIVATE_KEY_BYTE_SIZE],
        public_key: [u8; PUBLIC_KEY_BYTE_SIZE],
    ) -> Self {
        Self {
            private_key,
            public_key,
        }
    }

    pub fn private_key(&self) -> &[u8; PRIVATE_KEY_BYTE_SIZE] {
        &self.private_key
    }

    pub fn public_key(&self) -> &[u8; PUBLIC_KEY_BYTE_SIZE] {
        &self.public_key
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_both_keys() {
        let pair = KeyPair::new([1; PRIVATE_KEY_BYTE_SIZE], [2; PUBLIC_KEY_BYTE_SIZE]);
        let copy = pair.clone();
        assert_eq!(copy.private_key(), &[1; PRIVATE_KEY_BYTE_SIZE]);
        assert_eq!(copy.public_key(), &[2; PUBLIC_KEY_BYTE_SIZE]);
    }
}
