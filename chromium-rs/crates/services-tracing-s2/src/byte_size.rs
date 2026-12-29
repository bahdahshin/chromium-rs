// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the part of `base/byte_size.h` that the tracing config uses:
//! `base::ByteSize` with `KiB()`, `MiB()` and `InKiB()`.

/// `base::ByteSize`. Like the C++ class, it holds a signed 64-bit byte count.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteSize(i64);

impl ByteSize {
    /// `base::ByteSize()`, which is zero.
    pub const ZERO: Self = Self(0);

    /// `base::ByteSize(bytes)`.
    ///
    /// # Panics
    ///
    /// Panics if `bytes` is negative. The C++ constructor CHECKs that too.
    pub const fn from_bytes(bytes: i64) -> Self {
        assert!(bytes >= 0, "ByteSize must not be negative");
        Self(bytes)
    }

    /// `base::KiB(n)`.
    ///
    /// # Panics
    ///
    /// Panics if the size does not fit in an `i64`, as the C++ checked math
    /// CHECKs.
    pub const fn kib(n: u64) -> Self {
        Self::from_u64_bytes(n.checked_mul(1024))
    }

    /// `base::MiB(n)`.
    ///
    /// # Panics
    ///
    /// Panics if the size does not fit in an `i64`.
    pub const fn mib(n: u64) -> Self {
        Self::from_u64_bytes(n.checked_mul(1024 * 1024))
    }

    const fn from_u64_bytes(bytes: Option<u64>) -> Self {
        match bytes {
            Some(bytes) if bytes <= i64::MAX as u64 => Self(bytes as i64),
            _ => panic!("ByteSize overflows"),
        }
    }

    /// `ByteSize::InBytes()`.
    pub fn in_bytes(self) -> i64 {
        self.0
    }

    /// `ByteSize::InKiB()`, rounded down.
    pub fn in_kib(self) -> i64 {
        self.0 / 1024
    }

    /// `ByteSize::is_zero()`.
    pub fn is_zero(self) -> bool {
        self.0 == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kib_and_mib_convert_to_bytes() {
        assert_eq!(ByteSize::kib(256).in_bytes(), 256 * 1024);
        assert_eq!(ByteSize::mib(200).in_bytes(), 200 * 1024 * 1024);
        assert_eq!(ByteSize::mib(200).in_kib(), 200 * 1024);
    }

    #[test]
    fn in_kib_rounds_down() {
        assert_eq!(ByteSize::from_bytes(1500).in_kib(), 1);
        assert!(ByteSize::ZERO.is_zero());
        assert!(!ByteSize::from_bytes(1).is_zero());
    }

    #[test]
    #[should_panic(expected = "ByteSize overflows")]
    fn kib_overflow_panics_like_the_checked_math() {
        let _ = ByteSize::kib(u64::MAX);
    }
}
