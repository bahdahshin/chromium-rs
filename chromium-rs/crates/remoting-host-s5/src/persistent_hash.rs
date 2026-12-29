// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::PersistentHash` of `base/hash/hash.cc`: SuperFastHash, from
//! `base/third_party/superfasthash`. The value must not change, since it is
//! meant to be stored.

/// `base::PersistentHash(data)`.
pub(crate) fn persistent_hash(data: &[u8]) -> u32 {
    fn get16(bytes: &[u8], at: usize) -> u32 {
        let lo = u32::from(bytes.get(at).copied().unwrap_or(0));
        let hi = u32::from(bytes.get(at + 1).copied().unwrap_or(0));
        (hi << 8).wrapping_add(lo)
    }
    if data.is_empty() {
        return 0;
    }
    let len = data.len();
    let mut hash = len as u32;
    let rem = len & 3;
    let blocks = len >> 2;
    for block in 0..blocks {
        let at = block * 4;
        hash = hash.wrapping_add(get16(data, at));
        let tmp = (get16(data, at + 2) << 11) ^ hash;
        hash = (hash << 16) ^ tmp;
        hash = hash.wrapping_add(hash >> 11);
    }
    // The end cases read the bytes after the last full block.
    let tail = blocks * 4;
    let byte = |i: usize| data.get(tail + i).copied().unwrap_or(0);
    match rem {
        3 => {
            hash = hash.wrapping_add(get16(data, tail));
            hash ^= hash << 16;
            // The byte is signed, as in the C code.
            hash ^= (i32::from(byte(2) as i8) as u32) << 18;
            hash = hash.wrapping_add(hash >> 11);
        }
        2 => {
            hash = hash.wrapping_add(get16(data, tail));
            hash ^= hash << 11;
            hash = hash.wrapping_add(hash >> 17);
        }
        1 => {
            hash = hash.wrapping_add(i32::from(byte(0) as i8) as u32);
            hash ^= hash << 10;
            hash = hash.wrapping_add(hash >> 1);
        }
        _ => {}
    }
    // Forces the avalanching of the final bits.
    hash ^= hash << 3;
    hash = hash.wrapping_add(hash >> 5);
    hash ^= hash << 4;
    hash = hash.wrapping_add(hash >> 17);
    hash ^= hash << 25;
    hash = hash.wrapping_add(hash >> 6);
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_input_hashes_to_zero() {
        assert_eq!(persistent_hash(b""), 0);
    }

    #[test]
    fn same_input_gives_same_hash_and_different_input_differs() {
        assert_eq!(persistent_hash(b"abc"), persistent_hash(b"abc"));
        assert_ne!(persistent_hash(b"abc"), persistent_hash(b"abd"));
        assert_ne!(persistent_hash(b"a"), persistent_hash(b"b"));
    }
}
