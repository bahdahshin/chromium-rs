// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/common/indexeddb/indexeddb_key_range.h`.
//!
//! The methods `IsOnlyKey`, `IsEmpty` and `TakeOnlyKey` are defined in the
//! `.cc` file of another slice, so they are not here.

use third_party_blink_s1::indexeddb_key::IndexedDBKey;

/// `blink::IndexedDBKeyRange`: a range of keys, with open or closed ends.
#[derive(Clone, Debug, PartialEq)]
pub struct IndexedDBKeyRange {
    lower: IndexedDBKey,
    upper: IndexedDBKey,
    lower_open: bool,
    upper_open: bool,
}

impl Default for IndexedDBKeyRange {
    /// The C++ default constructor: both keys are of type `None`.
    fn default() -> Self {
        Self::new(
            IndexedDBKey::default(),
            IndexedDBKey::default(),
            false,
            false,
        )
    }
}

impl IndexedDBKeyRange {
    /// `IndexedDBKeyRange(IndexedDBKey lower, IndexedDBKey upper, bool lower_open,
    /// bool upper_open)`.
    pub fn new(
        lower: IndexedDBKey,
        upper: IndexedDBKey,
        lower_open: bool,
        upper_open: bool,
    ) -> Self {
        Self {
            lower,
            upper,
            lower_open,
            upper_open,
        }
    }

    /// `lower()`: the lower key.
    pub fn lower(&self) -> &IndexedDBKey {
        &self.lower
    }

    /// `upper()`: the upper key.
    pub fn upper(&self) -> &IndexedDBKey {
        &self.upper
    }

    /// `lower_open()`.
    pub fn lower_open(&self) -> bool {
        self.lower_open
    }

    /// `upper_open()`.
    pub fn upper_open(&self) -> bool {
        self.upper_open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::third_party::blink::public::mojom::indexeddb::indexeddb::IDBKeyType;

    #[test]
    fn default_range_has_none_keys_and_closed_ends() {
        let range = IndexedDBKeyRange::default();
        assert_eq!(range.lower().key_type(), IDBKeyType::None);
        assert_eq!(range.upper().key_type(), IDBKeyType::None);
        assert!(!range.lower_open());
        assert!(!range.upper_open());
    }

    #[test]
    fn accessors_return_the_given_values() {
        let lower = IndexedDBKey::from_number(1.0, IDBKeyType::Number);
        let upper = IndexedDBKey::from_number(5.0, IDBKeyType::Number);
        let range = IndexedDBKeyRange::new(lower.clone(), upper.clone(), true, false);
        assert!(range.lower().equals(&lower));
        assert!(range.upper().equals(&upper));
        assert!(range.lower_open());
        assert!(!range.upper_open());
    }
}
