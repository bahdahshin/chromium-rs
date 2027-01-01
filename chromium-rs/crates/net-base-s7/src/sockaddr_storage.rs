// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/sockaddr_storage.{h,cc}`: a buffer that holds any socket
//! address.
//!
//! The C++ holds a `sockaddr_storage` and its length `socklen_t`. The buffer
//! is a byte array of `_SS_SIZE` bytes, which is 128 on Linux, and the length
//! starts at its size, as the C++ initializer does. The C++ `addr()` gives a
//! pointer to the bytes. Here it gives the bytes, and the caller reads the
//! address family and the rest from them.

/// `sizeof(sockaddr_storage)` on Linux: `_SS_SIZE`, from glibc's
/// `bits/sockaddr.h`.
pub const SOCKADDR_STORAGE_SIZE: usize = 128;

/// `net::SockaddrStorage`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SockaddrStorage {
    /// The bytes of `addr_storage`. The copy of the C++ copies all of them,
    /// including any padding.
    addr_storage: [u8; SOCKADDR_STORAGE_SIZE],
    /// `addr_len`, which starts at the size of `addr_storage`.
    pub addr_len: u32,
}

impl SockaddrStorage {
    /// `SockaddrStorage()`: zero bytes, and the length of the whole buffer.
    pub fn new() -> Self {
        Self {
            addr_storage: [0; SOCKADDR_STORAGE_SIZE],
            addr_len: SOCKADDR_STORAGE_SIZE as u32,
        }
    }

    /// `addr()`: the bytes of the address. The C++ `addr()` is a pointer to the
    /// same bytes.
    pub fn addr(&self) -> &[u8; SOCKADDR_STORAGE_SIZE] {
        &self.addr_storage
    }

    /// `addr()` for writing.
    pub fn addr_mut(&mut self) -> &mut [u8; SOCKADDR_STORAGE_SIZE] {
        &mut self.addr_storage
    }

    /// `copy_from(other)`: copies every byte and the length of `other`.
    pub fn copy_from(&mut self, other: &Self) {
        *self = *other;
    }
}

impl Default for SockaddrStorage {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_has_the_full_length() {
        let storage = SockaddrStorage::new();
        assert_eq!(storage.addr_len, 128);
        assert!(storage.addr().iter().all(|&byte| byte == 0));
    }

    #[test]
    fn copy_keeps_every_byte_and_the_length() {
        let mut original = SockaddrStorage::new();
        original.addr_mut()[127] = 0xAB;
        original.addr_len = 16;
        let copy = original;
        assert_eq!(copy.addr()[127], 0xAB);
        assert_eq!(copy.addr_len, 16);
        assert_eq!(copy, original);
    }
}
