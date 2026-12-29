// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `base::IdType32` (`base/types/id_type.h`) that the files of
//! this crate use. No crate has the rest yet: the generator and the other
//! invalid values.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

/// `base::IdType32<TypeMarker>`: a 32-bit signed ID, which is null (invalid)
/// when it is 0. `Tag` only tells IDs of different kinds apart, so that one
/// cannot be assigned to another.
pub struct IdType32<Tag> {
    value: i32,
    _tag: PhantomData<fn() -> Tag>,
}

impl<Tag> IdType32<Tag> {
    /// `IdType::FromUnsafeValue`.
    pub const fn from_unsafe_value(value: i32) -> Self {
        IdType32 {
            value,
            _tag: PhantomData,
        }
    }

    /// `IdType::GetUnsafeValue`.
    pub const fn get_unsafe_value(self) -> i32 {
        self.value
    }

    /// `IdType::is_null`: true for the invalid value 0.
    pub const fn is_null(self) -> bool {
        self.value == 0
    }

    /// `explicit operator bool`: true unless the ID is null.
    pub const fn is_valid(self) -> bool {
        !self.is_null()
    }
}

// The traits are written by hand so that `Tag` needs no bounds: the tag is
// never stored.

impl<Tag> Default for IdType32<Tag> {
    /// The C++ default constructor gives the invalid value.
    fn default() -> Self {
        IdType32::from_unsafe_value(0)
    }
}

impl<Tag> Clone for IdType32<Tag> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag> Copy for IdType32<Tag> {}

impl<Tag> PartialEq for IdType32<Tag> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<Tag> Eq for IdType32<Tag> {}

impl<Tag> PartialOrd for IdType32<Tag> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<Tag> Ord for IdType32<Tag> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.value.cmp(&other.value)
    }
}

impl<Tag> Hash for IdType32<Tag> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value.hash(state);
    }
}

impl<Tag> fmt::Debug for IdType32<Tag> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "IdType32({})", self.value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TagA;
    struct TagB;

    #[test]
    fn default_is_null_and_invalid() {
        let id: IdType32<TagA> = IdType32::default();
        assert_eq!(0, id.get_unsafe_value());
        assert!(id.is_null());
        assert!(!id.is_valid());
    }

    #[test]
    fn unsafe_value_round_trips() {
        let id = IdType32::<TagA>::from_unsafe_value(-7);
        assert_eq!(-7, id.get_unsafe_value());
        assert!(!id.is_null());
        assert!(id.is_valid());
        assert!(id < IdType32::<TagA>::from_unsafe_value(1));
    }

    #[test]
    fn tags_do_not_mix_but_values_compare() {
        let a = IdType32::<TagA>::from_unsafe_value(3);
        let b = IdType32::<TagB>::from_unsafe_value(3);
        assert_eq!(3, a.get_unsafe_value());
        assert_eq!(3, b.get_unsafe_value());
    }
}
