// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/filter/source_stream_type.h`: the types of content-coding
//! streams, and a set of them.
//!
//! `SourceStreamTypeSet` replaces `base::EnumSet<SourceStreamType, ...>`. It
//! is a bit set with the C++ `EnumSet` method names, and it holds only the
//! values from `kMinValue` to `kMaxValue`.

/// The type of a source stream. The numeric values match the C++ enum, with
/// `kMinValue` = `kBrotli` and `kMaxValue` = `kNone`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SourceStreamType {
    Brotli = 0,
    Deflate = 1,
    Gzip = 2,
    Zstd = 3,
    Unknown = 4,
    None = 5,
}

impl SourceStreamType {
    /// The first value, `kMinValue` in C++.
    pub const MIN_VALUE: SourceStreamType = SourceStreamType::Brotli;
    /// The last value, `kMaxValue` in C++.
    pub const MAX_VALUE: SourceStreamType = SourceStreamType::None;

    /// The bit for this value in a `SourceStreamTypeSet`.
    const fn bit(self) -> u32 {
        1u32 << (self as u32)
    }
}

/// A set of `SourceStreamType` values, as a bit set. Same as
/// `base::EnumSet<SourceStreamType, kMinValue, kMaxValue>`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SourceStreamTypeSet {
    bits: u32,
}

impl SourceStreamTypeSet {
    /// An empty set. The C++ `EnumSet` default constructor.
    pub const fn new() -> Self {
        SourceStreamTypeSet { bits: 0 }
    }

    /// Adds `value` to the set (`Put` in C++).
    pub fn put(&mut self, value: SourceStreamType) {
        self.bits |= value.bit();
    }

    /// Removes `value` from the set (`Remove` in C++).
    pub fn remove(&mut self, value: SourceStreamType) {
        self.bits &= !value.bit();
    }

    /// Returns true if `value` is in the set (`Has` in C++).
    pub const fn has(&self, value: SourceStreamType) -> bool {
        self.bits & value.bit() != 0
    }

    /// Removes all values (`Clear` in C++).
    pub fn clear(&mut self) {
        self.bits = 0;
    }

    /// Returns true if the set is empty (`Empty` in C++).
    pub const fn is_empty(&self) -> bool {
        self.bits == 0
    }

    /// Returns the number of values in the set (`Size` in C++).
    pub const fn size(&self) -> usize {
        self.bits.count_ones() as usize
    }
}

impl FromIterator<SourceStreamType> for SourceStreamTypeSet {
    fn from_iter<I: IntoIterator<Item = SourceStreamType>>(iter: I) -> Self {
        let mut set = SourceStreamTypeSet::new();
        for value in iter {
            set.put(value);
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn put_has_remove() {
        let mut set = SourceStreamTypeSet::new();
        assert!(set.is_empty());
        assert_eq!(set.size(), 0);
        set.put(SourceStreamType::Gzip);
        assert!(set.has(SourceStreamType::Gzip));
        assert!(!set.has(SourceStreamType::Brotli));
        assert_eq!(set.size(), 1);
        set.put(SourceStreamType::Gzip);
        assert_eq!(set.size(), 1);
        set.remove(SourceStreamType::Gzip);
        assert!(!set.has(SourceStreamType::Gzip));
        assert!(set.is_empty());
    }

    #[test]
    fn clear_and_collect() {
        let mut set: SourceStreamTypeSet = [SourceStreamType::Brotli, SourceStreamType::None]
            .into_iter()
            .collect();
        assert!(set.has(SourceStreamType::MIN_VALUE));
        assert!(set.has(SourceStreamType::MAX_VALUE));
        assert_eq!(set.size(), 2);
        set.clear();
        assert!(set.is_empty());
    }
}
