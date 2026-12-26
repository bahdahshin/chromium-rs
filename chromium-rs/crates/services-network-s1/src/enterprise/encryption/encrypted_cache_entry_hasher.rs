// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/enterprise/encryption/encrypted_cache_entry_hasher.{h,cc}`.
//!
//! `EncryptedCacheEntryHasher` maps a cache key to the first 8 bytes of its
//! HMAC-SHA256, under a process-bound primary key. The HMAC is computed by the
//! primitives that the caller supplies, through `crypto::hmac`.

use crypto_s1::hmac::sign_sha256;
use crypto_s1::primitives::Primitives;
use crypto_s1::process_bound_string::ProcessBoundString;
use net_disk_cache_s1::cache_entry_hasher::CacheEntryHasher;

/// `network::enterprise_encryption::EncryptedCacheEntryHasher`.
pub struct EncryptedCacheEntryHasher {
    primary_key: ProcessBoundString,
    primitives: Box<dyn Primitives>,
}

impl EncryptedCacheEntryHasher {
    /// `EncryptedCacheEntryHasher(crypto::ProcessBoundString primary_key)`.
    /// `primitives` supplies the HMAC-SHA256 that the C++ calls directly.
    pub fn new(primary_key: ProcessBoundString, primitives: Box<dyn Primitives>) -> Self {
        Self {
            primary_key,
            primitives,
        }
    }
}

impl CacheEntryHasher for EncryptedCacheEntryHasher {
    /// `GetEntryHashKey`: the first 8 bytes of
    /// `HMAC-SHA256(primary_key, key)`, read as a little-endian `u64`.
    fn get_entry_hash_key(&self, key: &[u8]) -> u64 {
        let secret = self.primary_key.secure_value();
        let digest = sign_sha256(self.primitives.as_ref(), secret.as_slice(), key);
        u64::from_le_bytes([
            digest[0], digest[1], digest[2], digest[3], digest[4], digest[5], digest[6], digest[7],
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::hash::HashKind;
    use crypto_s1::primitives::{HashState, HmacState};
    use std::cell::RefCell;
    use std::rc::Rc;

    /// The (key, data) pairs that the fake MACs were computed over.
    type KeyLog = Rc<RefCell<Vec<(Vec<u8>, Vec<u8>)>>>;

    /// The MAC that the fake returns: the digest is the key bytes, then the
    /// data bytes, cut or padded to 32 bytes. It is not HMAC, and it is only
    /// used to check what the hasher passes and how it reads the result.
    struct FakeHmac {
        key: Vec<u8>,
        data: Vec<u8>,
        log: KeyLog,
    }

    impl HmacState for FakeHmac {
        fn update(&mut self, data: &[u8]) {
            self.data.extend_from_slice(data);
        }

        fn finish(&mut self) -> Vec<u8> {
            self.log
                .borrow_mut()
                .push((self.key.clone(), self.data.clone()));
            let mut mac = vec![0u8; 32];
            for (slot, byte) in mac.iter_mut().zip(self.key.iter().chain(self.data.iter())) {
                *slot = *byte;
            }
            mac
        }
    }

    struct FakeHash;

    impl HashState for FakeHash {
        fn update(&mut self, _data: &[u8]) {}

        fn finish(&mut self) -> Vec<u8> {
            Vec::new()
        }

        fn digest_size(&self) -> usize {
            0
        }

        fn clone_state(&self) -> Box<dyn HashState> {
            Box::new(FakeHash)
        }
    }

    struct FakePrimitives {
        log: KeyLog,
    }

    impl Primitives for FakePrimitives {
        fn hash_start(&self, _kind: HashKind) -> Box<dyn HashState> {
            Box::new(FakeHash)
        }

        fn hmac_start(&self, kind: HashKind, key: &[u8]) -> Box<dyn HmacState> {
            assert_eq!(kind, HashKind::Sha256);
            Box::new(FakeHmac {
                key: key.to_vec(),
                data: Vec::new(),
                log: Rc::clone(&self.log),
            })
        }

        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _out: &mut [u8],
        ) -> bool {
            false
        }

        fn pbkdf2_hmac_sha1(
            &self,
            _password: &[u8],
            _salt: &[u8],
            _iterations: u32,
            _out: &mut [u8],
        ) -> bool {
            false
        }

        fn scrypt(
            &self,
            _password: &[u8],
            _salt: &[u8],
            _params: &crypto_s1::kdf::ScryptParams,
            _out: &mut [u8],
        ) -> bool {
            false
        }

        fn aes_cbc_encrypt(&self, _key: &[u8], _iv: &[u8; 16], _plaintext: &[u8]) -> Vec<u8> {
            Vec::new()
        }

        fn aes_cbc_decrypt(
            &self,
            _key: &[u8],
            _iv: &[u8; 16],
            _ciphertext: &[u8],
        ) -> Option<Vec<u8>> {
            None
        }

        fn aes_ctr(
            &self,
            _key: &[u8],
            _counter: &[u8; 16],
            _input: &[u8],
            _output: &mut [u8],
        ) -> bool {
            false
        }

        fn clear_errors(&self) {}
    }

    fn hasher(key: &[u8]) -> (EncryptedCacheEntryHasher, KeyLog) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let primitives = FakePrimitives {
            log: Rc::clone(&log),
        };
        let hasher = EncryptedCacheEntryHasher::new(
            ProcessBoundString::new(key, false),
            Box::new(primitives),
        );
        (hasher, log)
    }

    #[test]
    fn hashes_the_key_under_the_primary_key() {
        let (hasher, log) = hasher(b"primary");
        let hash = hasher.get_entry_hash_key(b"entry");
        assert_eq!(
            log.borrow().as_slice(),
            &[(b"primary".to_vec(), b"entry".to_vec())]
        );
        // The fake MAC is the key ("primary") then the data ("entry"), so its
        // first eight bytes are "primarye", read little-endian.
        assert_eq!(hash, u64::from_le_bytes(*b"primarye"));
    }

    #[test]
    fn reads_only_the_first_eight_bytes_little_endian() {
        let (hasher, _log) = hasher(&[0x01, 0x02]);
        // Key [01 02] then data [03 04 05 06 07 08 09 0a ...]: the first eight
        // bytes are 01 02 03 04 05 06 07 08, so the value is 0x0807060504030201.
        assert_eq!(
            hasher.get_entry_hash_key(&[0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a]),
            0x0807_0605_0403_0201
        );
    }

    #[test]
    fn empty_key_and_empty_data_hash() {
        let (hasher, log) = hasher(&[]);
        assert_eq!(hasher.get_entry_hash_key(&[]), 0);
        assert_eq!(log.borrow().as_slice(), &[(Vec::new(), Vec::new())]);
    }
}
