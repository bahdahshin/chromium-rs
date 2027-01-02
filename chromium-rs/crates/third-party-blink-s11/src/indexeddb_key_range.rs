// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/common/indexeddb/indexeddb_key_range.cc`.
//!
//! The struct `IndexedDBKeyRange` and its accessors are in
//! `third-party-blink-s8`, in `indexeddb_key_range`. Rust does not allow
//! methods to be added to a type of another crate, so the three methods that
//! are defined in this `.cc` file are an extension trait here.
//!
//! The constructors and the move operations of the C++ class are the defaults
//! of `IndexedDBKeyRange` in that crate.

use third_party_blink_s1::indexeddb_key::IndexedDBKey;
use third_party_blink_s8::indexeddb_key_range::IndexedDBKeyRange;

/// The methods of `blink::IndexedDBKeyRange` that are defined in
/// `indexeddb_key_range.cc`.
pub trait IndexedDBKeyRangeMethods {
    /// `IsOnlyKey()`: true if both ends are closed and the two keys are equal.
    fn is_only_key(&self) -> bool;

    /// `IsEmpty()`: true if neither key is valid.
    fn is_empty(&self) -> bool;

    /// `TakeOnlyKey() &&`: returns the lower key.
    ///
    /// # Panics
    ///
    /// Panics if `is_only_key()` is false, as the C++ `CHECK` does.
    fn take_only_key(self) -> IndexedDBKey;
}

impl IndexedDBKeyRangeMethods for IndexedDBKeyRange {
    fn is_only_key(&self) -> bool {
        if self.lower_open() || self.upper_open() {
            return false;
        }
        if self.is_empty() {
            return false;
        }
        self.lower().equals(self.upper())
    }

    fn is_empty(&self) -> bool {
        !self.lower().is_valid() && !self.upper().is_valid()
    }

    fn take_only_key(self) -> IndexedDBKey {
        assert!(self.is_only_key(), "TakeOnlyKey requires IsOnlyKey()");
        self.lower().clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::third_party::blink::public::mojom::indexeddb::indexeddb::IDBKeyType;

    fn number_key(n: f64) -> IndexedDBKey {
        IndexedDBKey::from_number(n, IDBKeyType::Number)
    }

    #[test]
    fn closed_equal_keys_are_only_key() {
        let range = IndexedDBKeyRange::new(number_key(1.0), number_key(1.0), false, false);
        assert!(range.is_only_key());
        assert!(!range.is_empty());
    }

    #[test]
    fn open_end_is_not_only_key() {
        let lower_open = IndexedDBKeyRange::new(number_key(1.0), number_key(1.0), true, false);
        assert!(!lower_open.is_only_key());
        let upper_open = IndexedDBKeyRange::new(number_key(1.0), number_key(1.0), false, true);
        assert!(!upper_open.is_only_key());
    }

    #[test]
    fn different_keys_are_not_only_key() {
        let range = IndexedDBKeyRange::new(number_key(1.0), number_key(2.0), false, false);
        assert!(!range.is_only_key());
        assert!(!range.is_empty());
    }

    #[test]
    fn both_keys_invalid_is_empty_and_not_only_key() {
        let range = IndexedDBKeyRange::default();
        assert!(range.is_empty());
        assert!(!range.is_only_key());
    }

    #[test]
    fn one_invalid_key_is_not_empty() {
        let range = IndexedDBKeyRange::new(number_key(1.0), IndexedDBKey::default(), false, false);
        assert!(!range.is_empty());
    }

    #[test]
    fn take_only_key_returns_lower_key() {
        let range = IndexedDBKeyRange::new(number_key(7.0), number_key(7.0), false, false);
        let key = range.take_only_key();
        assert_eq!(key.key_type(), IDBKeyType::Number);
        assert_eq!(key.number(), 7.0);
    }

    #[test]
    #[should_panic(expected = "TakeOnlyKey requires IsOnlyKey()")]
    fn take_only_key_panics_when_not_only_key() {
        let range = IndexedDBKeyRange::new(number_key(1.0), number_key(2.0), false, false);
        let _ = range.take_only_key();
    }
}
