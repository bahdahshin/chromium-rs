// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/indexed_db/indexed_db_value.{h,cc}`.
//!
//! The C++ `bits` is a `mojo_base::BigBuffer`. Here it is a `Vec<u8>`.
//! Move is the Rust move. The copy constructor is deleted in C++, and
//! [`IndexedDBValue::clone`] is the `Clone()` method of C++.

use crate::indexed_db_external_object::IndexedDBExternalObject;

/// `IndexedDBValue`: a serialized script value, and the external objects that
/// it refers to.
pub struct IndexedDBValue<B = (), T = ()> {
    /// The serialized script value. Its meaning is opaque to the browser
    /// process. Where it comes from the renderer, processing it is subject to
    /// the TOCTOU issues described in the C++ `big_buffer.h`.
    pub bits: Vec<u8>,
    pub external_objects: Vec<IndexedDBExternalObject<B, T>>,
}

impl<B, T> Default for IndexedDBValue<B, T> {
    fn default() -> Self {
        Self {
            bits: Vec::new(),
            external_objects: Vec::new(),
        }
    }
}

impl<B: Clone, T: Clone> IndexedDBValue<B, T> {
    /// `Clone()`. The bits are copied. The external objects are copied as
    /// the C++ copy constructor copies them, so their remotes are shared.
    #[must_use]
    pub fn clone_value(&self) -> Self {
        Self {
            bits: self.bits.clone(),
            external_objects: self.external_objects.clone(),
        }
    }
}

impl<B, T> IndexedDBValue<B, T> {
    /// The constructor for tests: `input_bits` and `external_objects`.
    ///
    /// # Panics
    ///
    /// Panics when there are external objects but no bits, as the C++
    /// `CHECK(external_objects.empty() || input_bits.size(),
    /// base::NotFatalUntil::M158)` does from milestone M158.
    #[must_use]
    pub fn from_bits_and_objects(
        input_bits: &[u8],
        external_objects: Vec<IndexedDBExternalObject<B, T>>,
    ) -> Self {
        assert!(external_objects.is_empty() || !input_bits.is_empty());
        Self {
            bits: input_bits.to_vec(),
            external_objects,
        }
    }

    /// `empty()`: there are no bits.
    #[must_use]
    pub fn empty(&self) -> bool {
        self.bits.is_empty()
    }

    /// `clear()`: removes the bits and the external objects.
    pub fn clear(&mut self) {
        self.bits = Vec::new();
        self.external_objects.clear();
    }

    /// `SizeEstimate()`: the bits, plus the size of each external object. The
    /// size of an object is `size_of` the Rust type, which differs from the C++
    /// `sizeof`.
    #[must_use]
    pub fn size_estimate(&self) -> usize {
        self.bits.len()
            + self.external_objects.len() * std::mem::size_of::<IndexedDBExternalObject<B, T>>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn objects_with_bits_are_accepted() {
        let object = IndexedDBExternalObject::<(), ()>::new_blob_number(Vec::new(), 4, 1);
        let value = IndexedDBValue::<(), ()>::from_bits_and_objects(b"abc", vec![object]);
        assert_eq!(value.bits, b"abc");
        assert_eq!(value.external_objects.len(), 1);
    }

    #[test]
    fn no_objects_without_bits_are_accepted() {
        let value = IndexedDBValue::<(), ()>::from_bits_and_objects(b"", Vec::new());
        assert!(value.empty());
    }

    #[test]
    #[should_panic(expected = "external_objects")]
    fn objects_without_bits_panic() {
        let object = IndexedDBExternalObject::<(), ()>::new_blob_number(Vec::new(), 4, 1);
        let _ = IndexedDBValue::<(), ()>::from_bits_and_objects(b"", vec![object]);
    }
}
