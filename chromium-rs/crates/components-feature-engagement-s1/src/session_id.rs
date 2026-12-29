// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `SessionID`, from `components/sessions/core/session_id.h` and `.cc`.
//!
//! A `SessionID` identifies a tab or a window for the length of a session. The
//! C++ `NewUnique()` reads a global generator. Here the caller supplies the
//! generator through [`SessionIdGenerator`].

use std::fmt;

/// `SessionID::id_type`.
pub type IdType = i32;

/// The generator that `SessionID::NewUnique()` uses in C++, which gives IDs that
/// have never been used locally, even across restarts.
pub trait SessionIdGenerator {
    /// `SessionIdGenerator::NewUnique()`.
    fn new_unique(&self) -> SessionID;
}

/// `SessionID`: a unique ID of a tab or window. Its only invalid value is the
/// one from [`SessionID::invalid_value`]. Zero is also invalid.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionID {
    id: IdType,
}

impl SessionID {
    /// `SessionID::InvalidValue()`: the null-like ID, the only one for which
    /// [`SessionID::is_valid`] is false.
    pub const fn invalid_value() -> Self {
        Self::new(-1)
    }

    /// `SessionID::FromSerializedValue()`. An invalid value gives the invalid ID.
    pub const fn from_serialized_value(value: IdType) -> Self {
        if Self::is_valid_value(value) {
            Self::new(value)
        } else {
            Self::invalid_value()
        }
    }

    /// `SessionID::IsValidValue()`: whether an underlying ID value is valid. Zero
    /// is not valid.
    pub const fn is_valid_value(value: IdType) -> bool {
        value > 0
    }

    /// `SessionID::is_valid()`: every ID is valid except the invalid value.
    pub const fn is_valid(self) -> bool {
        Self::is_valid_value(self.id)
    }

    /// `SessionID::id()`: the underlying ID.
    pub const fn id(self) -> IdType {
        self.id
    }

    /// `SessionID::NewUnique()`, with the generator passed in.
    pub fn new_unique(generator: &dyn SessionIdGenerator) -> Self {
        generator.new_unique()
    }

    /// `SessionID::SessionID(id_type)`, which is private in C++.
    const fn new(id: IdType) -> Self {
        Self { id }
    }
}

impl fmt::Display for SessionID {
    /// `operator<<` for `SessionID`: writes the underlying ID.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.id)
    }
}

/// `SessionID::Hasher`: hashes an ID by its underlying value. The value is
/// widened to `i64` first, as the C++ widens `int32_t` to `size_t`.
#[derive(Clone, Copy, Debug, Default)]
pub struct SessionIdHasher;

impl SessionIdHasher {
    /// `SessionID::Hasher::operator()`.
    pub fn hash(&self, id: SessionID) -> usize {
        i64::from(id.id()) as usize
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Counter(std::cell::Cell<IdType>);

    impl SessionIdGenerator for Counter {
        fn new_unique(&self) -> SessionID {
            let next = self.0.get() + 1;
            self.0.set(next);
            SessionID::from_serialized_value(next)
        }
    }

    #[test]
    fn invalid_value_is_not_valid() {
        assert!(!SessionID::invalid_value().is_valid());
        assert_eq!(-1, SessionID::invalid_value().id());
    }

    #[test]
    fn zero_and_negative_values_are_invalid() {
        assert!(!SessionID::is_valid_value(0));
        assert!(!SessionID::is_valid_value(-5));
        assert!(SessionID::is_valid_value(1));
        assert_eq!(
            SessionID::invalid_value(),
            SessionID::from_serialized_value(0)
        );
        assert_eq!(
            SessionID::invalid_value(),
            SessionID::from_serialized_value(-7)
        );
        assert_eq!(42, SessionID::from_serialized_value(42).id());
    }

    #[test]
    fn new_unique_uses_the_generator() {
        let generator = Counter(std::cell::Cell::new(0));
        let first = SessionID::new_unique(&generator);
        let second = SessionID::new_unique(&generator);
        assert_eq!(1, first.id());
        assert_eq!(2, second.id());
        assert!(first < second);
    }

    #[test]
    fn display_writes_the_id() {
        assert_eq!("17", SessionID::from_serialized_value(17).to_string());
        assert_eq!("-1", SessionID::invalid_value().to_string());
    }

    #[test]
    fn hasher_widens_the_id() {
        assert_eq!(9, SessionIdHasher.hash(SessionID::from_serialized_value(9)));
        assert_eq!(usize::MAX, SessionIdHasher.hash(SessionID::invalid_value()));
    }
}
