// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `cc/paint/element_id.h`: an opaque 64-bit id for an element. The compositor
//! does not interpret its bits.

use std::fmt;

/// `kElementIdReservedBitCount`.
pub const ELEMENT_ID_RESERVED_BIT_COUNT: i32 = 1;

/// `cc::ElementId`. Zero is the invalid id and `u64::MAX` marks a deleted
/// element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ElementId {
    id: u64,
}

impl ElementId {
    /// `InternalValue`.
    pub const INVALID_ELEMENT_ID: u64 = 0;
    /// `kDeletedElementId`.
    pub const DELETED_ELEMENT_ID: u64 = u64::MAX;

    /// Makes an element id from `id`. The C++ checks with a DCHECK that the
    /// value is neither the invalid nor the deleted id, and so does this port,
    /// in debug builds.
    pub fn new(id: u64) -> Self {
        debug_assert!(Self::is_valid_internal_value(id));
        Self { id }
    }

    /// `DeletedValue()`: the id that marks a deleted element.
    pub fn deleted_value() -> Self {
        Self {
            id: Self::DELETED_ELEMENT_ID,
        }
    }

    /// Returns true if the id has been initialized with a valid value.
    pub fn is_valid(&self) -> bool {
        Self::is_valid_internal_value(self.id)
    }

    /// Returns the internal id. Use this with caution, so as not to break the
    /// opaqueness of the id.
    pub fn get_internal_value(&self) -> u64 {
        self.id
    }

    /// `IsValidInternalValue`.
    pub const fn is_valid_internal_value(value: u64) -> bool {
        value != Self::INVALID_ELEMENT_ID && value != Self::DELETED_ELEMENT_ID
    }

    /// `AddToTracedValue`. Only adds a trace argument, which is not ported, so
    /// this does nothing.
    pub fn add_to_traced_value(&self) {}
}

/// The invalid element id, as the C++ default constructor gives.
impl Default for ElementId {
    fn default() -> Self {
        Self {
            id: Self::INVALID_ELEMENT_ID,
        }
    }
}

/// `ToString()`, and `operator<<` through it.
impl fmt::Display for ElementId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({})", self.id)
    }
}

/// `LayerIdToElementIdForTesting`. The id is different from the layer id, so
/// that tests do not depend on the UI compositor using the layer id as the
/// element id. The C++ computes `std::numeric_limits<int>::max() - layer_id` in
/// `int`, and this port computes it in 64 bits.
pub fn layer_id_to_element_id_for_testing(layer_id: i32) -> ElementId {
    let id = i64::from(i32::MAX) - i64::from(layer_id);
    ElementId::new(id as u64)
}

/// `RemapElementIdToCcNamespace`. The id must be even: this panics if the low
/// bit is set, as the C++ CHECK does. The result has the low bit set.
///
/// # Panics
///
/// Panics if the low bit of `element_id` is set.
pub fn remap_element_id_to_cc_namespace(element_id: ElementId) -> ElementId {
    let value = element_id.get_internal_value();
    assert!((value & 1) == 0);
    ElementId::new(value | 1)
}

/// `ElementIdHash`: the hash of an element id. As `std::hash<uint64_t>` does on
/// the usual C++ libraries, it is the id itself, truncated to `usize`.
#[derive(Clone, Copy, Debug, Default)]
pub struct ElementIdHash;

impl ElementIdHash {
    /// `operator()`.
    pub fn hash_of(&self, key: ElementId) -> usize {
        key.get_internal_value() as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_invalid() {
        let id = ElementId::default();
        assert!(!id.is_valid());
        assert_eq!(0, id.get_internal_value());
    }

    #[test]
    fn deleted_value_is_not_valid() {
        let id = ElementId::deleted_value();
        assert!(!id.is_valid());
        assert_eq!(u64::MAX, id.get_internal_value());
    }

    #[test]
    fn valid_values() {
        assert!(ElementId::new(1).is_valid());
        assert!(ElementId::new(u64::MAX - 1).is_valid());
        assert!(!ElementId::is_valid_internal_value(0));
        assert!(!ElementId::is_valid_internal_value(u64::MAX));
        assert!(ElementId::is_valid_internal_value(12345));
    }

    #[test]
    fn to_string_wraps_the_value_in_parentheses() {
        assert_eq!("(5)", ElementId::new(5).to_string());
        assert_eq!(
            "(18446744073709551614)",
            ElementId::new(u64::MAX - 1).to_string()
        );
        assert_eq!("(0)", ElementId::default().to_string());
    }

    #[test]
    fn ordering_and_equality_use_the_value() {
        assert!(ElementId::new(3) < ElementId::new(4));
        assert_eq!(ElementId::new(3), ElementId::new(3));
        assert_ne!(ElementId::new(3), ElementId::new(4));
    }

    #[test]
    fn layer_id_maps_to_a_different_id() {
        assert_eq!(
            i32::MAX as u64,
            layer_id_to_element_id_for_testing(0).get_internal_value()
        );
        assert_eq!(
            (i32::MAX - 7) as u64,
            layer_id_to_element_id_for_testing(7).get_internal_value()
        );
        assert_ne!(ElementId::new(7), layer_id_to_element_id_for_testing(7));
    }

    #[test]
    fn remap_sets_the_low_bit() {
        assert_eq!(
            ElementId::new(9),
            remap_element_id_to_cc_namespace(ElementId::new(8))
        );
        assert_eq!(
            ElementId::new(3),
            remap_element_id_to_cc_namespace(ElementId::new(2))
        );
    }

    #[test]
    #[should_panic]
    fn remap_rejects_an_odd_id() {
        remap_element_id_to_cc_namespace(ElementId::new(3));
    }

    #[test]
    fn hash_is_the_identity_for_small_values() {
        let hash = ElementIdHash;
        assert_eq!(42, hash.hash_of(ElementId::new(42)));
        assert_eq!(0, ElementIdHash.hash_of(ElementId::default()));
    }

    #[test]
    fn reserved_bit_count_is_one() {
        assert_eq!(1, ELEMENT_ID_RESERVED_BIT_COUNT);
    }
}
