// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The part of `base::IdType` (`base/types/id_type.h`) that the files of this
//! crate use, for a 32-bit signed ID with a chosen invalid value. The other
//! crate, `content-public-s4`, has only the invalid value 0. The ID generator
//! and the extra invalid values are not ported.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

/// `base::IdType<Tag, int32_t, INVALID>`. `Tag` only tells IDs of different
/// kinds apart, so that one cannot be assigned to another. The default value
/// is the invalid value `INVALID`, as in C++.
pub struct IdType<Tag, const INVALID: i32> {
    value: i32,
    _tag: PhantomData<fn() -> Tag>,
}

impl<Tag, const INVALID: i32> IdType<Tag, INVALID> {
    /// `IdType::FromUnsafeValue`.
    pub const fn from_unsafe_value(value: i32) -> Self {
        IdType {
            value,
            _tag: PhantomData,
        }
    }

    /// `IdType::GetUnsafeValue`.
    pub const fn get_unsafe_value(self) -> i32 {
        self.value
    }

    /// `IdType::value`: the same number as [`Self::get_unsafe_value`].
    pub const fn value(self) -> i32 {
        self.value
    }

    /// `explicit operator bool`: true unless the value is the invalid value.
    pub const fn is_valid(self) -> bool {
        self.value != INVALID
    }
}

// The traits are written by hand so that `Tag` needs no bounds: the tag is
// never stored.

impl<Tag, const INVALID: i32> Default for IdType<Tag, INVALID> {
    /// The C++ default constructor gives the invalid value.
    fn default() -> Self {
        IdType::from_unsafe_value(INVALID)
    }
}

impl<Tag, const INVALID: i32> Clone for IdType<Tag, INVALID> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag, const INVALID: i32> Copy for IdType<Tag, INVALID> {}

impl<Tag, const INVALID: i32> PartialEq for IdType<Tag, INVALID> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<Tag, const INVALID: i32> Eq for IdType<Tag, INVALID> {}

impl<Tag, const INVALID: i32> PartialOrd for IdType<Tag, INVALID> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl<Tag, const INVALID: i32> Ord for IdType<Tag, INVALID> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.value.cmp(&other.value)
    }
}

impl<Tag, const INVALID: i32> Hash for IdType<Tag, INVALID> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value.hash(state);
    }
}

impl<Tag, const INVALID: i32> fmt::Debug for IdType<Tag, INVALID> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(&self.value, f)
    }
}

/// `operator<<` of `base::IdType`: prints the number.
impl<Tag, const INVALID: i32> fmt::Display for IdType<Tag, INVALID> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.value, f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Tag;

    #[test]
    fn default_is_the_invalid_value() {
        let id = IdType::<Tag, -1>::default();
        assert_eq!(id.get_unsafe_value(), -1);
        assert!(!id.is_valid());
    }

    #[test]
    fn generated_values_are_valid_and_ordered() {
        let one = IdType::<Tag, -1>::from_unsafe_value(1);
        let two = IdType::<Tag, -1>::from_unsafe_value(2);
        assert!(one.is_valid());
        assert!(one < two);
        assert_eq!(one.value(), 1);
        assert_eq!(format!("{two}"), "2");
    }
}
