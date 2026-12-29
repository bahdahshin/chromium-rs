// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Rust port of `ui/gfx/generic_shared_memory_id.h` and `.cc`.
//!
//! `GetGenericSharedGpuMemoryGUIDForTracing` takes the SHA-256 of a string as
//! a `MemoryAllocatorDumpGuid`. The digest is the caller's [`Digest`], since
//! ports never implement cryptography themselves.

use third_party_api::crypto::{Digest, HashKind};

use chromium_base::hash::{hash_ints32, hash_ints64};

/// An id of a shared memory region that is not a GPU buffer. An id below zero
/// is invalid, as in `base::AtomicSequenceNumber`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GenericSharedMemoryId {
    /// The id. It is below zero when the id is invalid.
    pub id: i32,
}

impl Default for GenericSharedMemoryId {
    /// The default id is invalid: its value is -1.
    fn default() -> Self {
        Self { id: -1 }
    }
}

impl GenericSharedMemoryId {
    /// The id with the value `id`.
    pub const fn new(id: i32) -> Self {
        Self { id }
    }

    /// Whether the id is valid, that is, not below zero.
    pub const fn is_valid(&self) -> bool {
        self.id >= 0
    }
}

/// An integer that `base::HashInts` can hash: its size in bytes, and its
/// value as 64 bits, with the sign extended as C++ converts it.
pub trait HashIntsValue: Copy {
    /// `sizeof` the type, in bytes.
    const SIZE: usize;
    /// The value as the C++ conversion to `uint64_t` gives it.
    fn as_u64(self) -> u64;
}

macro_rules! impl_hash_ints_value {
    ($($ty:ty => $size:expr),* $(,)?) => {
        $(
            impl HashIntsValue for $ty {
                const SIZE: usize = $size;
                fn as_u64(self) -> u64 {
                    self as u64
                }
            }
        )*
    };
}

impl_hash_ints_value!(i32 => 4, u32 => 4, i64 => 8, u64 => 8, usize => 8);

/// `hash<std::pair<gfx::GenericSharedMemoryId, Second>>::operator()`: the
/// `base::HashInts` of the id and `second`. Both values are 32 bits when
/// `Second` is 32 bits or smaller, and 64 bits otherwise.
pub fn hash_pair<Second: HashIntsValue>(id: GenericSharedMemoryId, second: Second) -> u64 {
    // The id is an `int`, which is 4 bytes.
    if Second::SIZE > 4 {
        hash_ints64(id.id as u64, second.as_u64())
    } else {
        hash_ints32(id.id as u32, second.as_u64() as u32)
    }
}

/// `GetGenericSharedGpuMemoryGUIDForTracing`: the memory allocator dump guid
/// of the shared memory `id` in the process `tracing_process_id`. The guid is
/// the first eight bytes of the SHA-256 of the text, read as little endian.
/// `None` if the digest does not give at least eight bytes.
pub fn get_generic_shared_gpu_memory_guid_for_tracing(
    digest: &dyn Digest,
    tracing_process_id: u64,
    id: GenericSharedMemoryId,
) -> Option<u64> {
    let text = format!(
        "genericsharedmemory-x-process/{:x}/{}",
        tracing_process_id, id.id
    );
    let hash = digest.hash(HashKind::Sha256, text.as_bytes());
    let first: [u8; 8] = hash.get(..8)?.try_into().ok()?;
    Some(u64::from_le_bytes(first))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_invalid() {
        let id = GenericSharedMemoryId::default();
        assert_eq!(id.id, -1);
        assert!(!id.is_valid());
    }

    #[test]
    fn new_and_validity() {
        assert!(GenericSharedMemoryId::new(0).is_valid());
        assert!(GenericSharedMemoryId::new(7).is_valid());
        assert!(!GenericSharedMemoryId::new(-5).is_valid());
    }

    #[test]
    fn ordering_follows_the_id() {
        assert!(GenericSharedMemoryId::new(1) < GenericSharedMemoryId::new(2));
        assert!(GenericSharedMemoryId::default() < GenericSharedMemoryId::new(0));
        assert_eq!(GenericSharedMemoryId::new(3), GenericSharedMemoryId::new(3));
    }

    /// A digest that returns its input unchanged, to see the hashed text.
    struct EchoDigest;

    impl Digest for EchoDigest {
        fn hash(&self, _kind: HashKind, data: &[u8]) -> Vec<u8> {
            data.to_vec()
        }
        fn hmac(&self, _kind: HashKind, _key: &[u8], data: &[u8]) -> Vec<u8> {
            data.to_vec()
        }
        fn hkdf(
            &self,
            _kind: HashKind,
            _secret: &[u8],
            _salt: &[u8],
            _info: &[u8],
            _len: usize,
        ) -> Vec<u8> {
            Vec::new()
        }
    }

    #[test]
    fn hash_pair_uses_32_bits_for_small_seconds() {
        assert_eq!(
            hash_ints32(1, 2),
            hash_pair(GenericSharedMemoryId::new(1), 2u32)
        );
        // The id -1 is 0xffff_ffff as a 32-bit value.
        assert_eq!(
            hash_ints32(0xffff_ffff, 0),
            hash_pair(GenericSharedMemoryId::new(-1), 0u32)
        );
    }

    #[test]
    fn hash_pair_uses_64_bits_for_large_seconds() {
        assert_eq!(
            hash_ints64(1, 2),
            hash_pair(GenericSharedMemoryId::new(1), 2u64)
        );
        // The id -1 is sign extended to 64 bits.
        assert_eq!(
            hash_ints64(u64::MAX, 0),
            hash_pair(GenericSharedMemoryId::new(-1), 0u64)
        );
    }

    #[test]
    fn tracing_guid_is_the_first_eight_bytes_of_the_digest() {
        let guid = get_generic_shared_gpu_memory_guid_for_tracing(
            &EchoDigest,
            0x1f,
            GenericSharedMemoryId::new(7),
        );
        // The text starts with "generics".
        assert_eq!(Some(u64::from_le_bytes(*b"generics")), guid);
    }

    #[test]
    fn tracing_guid_needs_eight_digest_bytes() {
        struct ShortDigest;
        impl Digest for ShortDigest {
            fn hash(&self, _kind: HashKind, _data: &[u8]) -> Vec<u8> {
                vec![1, 2, 3]
            }
            fn hmac(&self, _kind: HashKind, _key: &[u8], _data: &[u8]) -> Vec<u8> {
                Vec::new()
            }
            fn hkdf(
                &self,
                _kind: HashKind,
                _secret: &[u8],
                _salt: &[u8],
                _info: &[u8],
                _len: usize,
            ) -> Vec<u8> {
                Vec::new()
            }
        }
        assert_eq!(
            None,
            get_generic_shared_gpu_memory_guid_for_tracing(
                &ShortDigest,
                1,
                GenericSharedMemoryId::new(1)
            )
        );
    }
}
