// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `base/byte_size.h`: a number of bytes, with the KiB, MiB and GiB
//! constructors and conversions that the manifest broker uses.

use std::ops::Add;

const KIB: i64 = 1024;
const MIB: i64 = KIB * 1024;
const GIB: i64 = MIB * 1024;

/// `base::ByteSize`. Signed, as in C++. Addition saturates instead of
/// overflowing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ByteSize(i64);

impl ByteSize {
    /// `base::ByteSize(bytes)`.
    pub const fn new(bytes: i64) -> Self {
        Self(bytes)
    }

    /// `ByteSize::InBytes()`.
    pub const fn in_bytes(self) -> i64 {
        self.0
    }

    /// `ByteSize::InMiB()`: whole mebibytes, rounded towards zero.
    pub const fn in_mib(self) -> i64 {
        self.0 / MIB
    }

    /// `ByteSize::InGiB()`: whole gibibytes, rounded towards zero.
    pub const fn in_gib(self) -> i64 {
        self.0 / GIB
    }
}

impl Add for ByteSize {
    type Output = ByteSize;

    fn add(self, rhs: ByteSize) -> ByteSize {
        ByteSize(self.0.saturating_add(rhs.0))
    }
}

/// `base::KiB(n)`.
pub const fn kib(n: i64) -> ByteSize {
    ByteSize(n.saturating_mul(KIB))
}

/// `base::MiB(n)`.
pub const fn mib(n: i64) -> ByteSize {
    ByteSize(n.saturating_mul(MIB))
}

/// `base::GiB(n)`.
pub const fn gib(n: i64) -> ByteSize {
    ByteSize(n.saturating_mul(GIB))
}
