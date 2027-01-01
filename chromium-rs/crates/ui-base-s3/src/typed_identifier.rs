// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/identifier/typed_identifier.h`.
//!
//! A [`TypedIdentifier`] adds a Rust type `T` to an untyped identifier `U`. It
//! has no value of `T`; `T` is only a marker, as the C++ template parameter is.

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

/// The operations of the untyped identifiers that a [`TypedIdentifier`] needs.
/// Implemented by every type made with [`crate::unique_identifier_type!`].
pub trait UntypedIdentifier: Copy + Eq + Ord + Hash + fmt::Debug {
    /// `operator bool`: whether the identifier is not null.
    fn is_set(&self) -> bool;
    /// `GetName()`.
    fn get_name(&self) -> String;
}

/// `ui::TypedIdentifier<U, T>`: an untyped identifier that stands for values of
/// type `T`. The default value is null.
pub struct TypedIdentifier<U, T> {
    identifier: U,
    _type: PhantomData<fn() -> T>,
}

impl<U: Copy, T> TypedIdentifier<U, T> {
    /// `explicit constexpr TypedIdentifier(UntypedIdentifier)`.
    pub const fn new(identifier: U) -> Self {
        Self {
            identifier,
            _type: PhantomData,
        }
    }

    /// `identifier()`: the untyped identifier.
    pub const fn identifier(&self) -> U {
        self.identifier
    }
}

impl<U: UntypedIdentifier, T> TypedIdentifier<U, T> {
    /// `operator bool`: whether the identifier is not null.
    pub fn is_set(&self) -> bool {
        self.identifier.is_set()
    }
}

impl<U: Default + Copy, T> Default for TypedIdentifier<U, T> {
    fn default() -> Self {
        Self::new(U::default())
    }
}

impl<U: Copy, T> Clone for TypedIdentifier<U, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<U: Copy, T> Copy for TypedIdentifier<U, T> {}

impl<U: PartialEq, T> PartialEq for TypedIdentifier<U, T> {
    fn eq(&self, other: &Self) -> bool {
        self.identifier == other.identifier
    }
}

impl<U: Eq, T> Eq for TypedIdentifier<U, T> {}

impl<U: PartialOrd, T> PartialOrd for TypedIdentifier<U, T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.identifier.partial_cmp(&other.identifier)
    }
}

impl<U: Ord, T> Ord for TypedIdentifier<U, T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.identifier.cmp(&other.identifier)
    }
}

impl<U: Hash, T> Hash for TypedIdentifier<U, T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.identifier.hash(state);
    }
}

impl<U: UntypedIdentifier, T> fmt::Debug for TypedIdentifier<U, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TypedIdentifier [{}]", self.identifier.get_name())
    }
}

/// `PrintTo(TypedIdentifier, std::ostream*)`: writes `TypedIdentifier [name]`.
impl<U: UntypedIdentifier, T> fmt::Display for TypedIdentifier<U, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TypedIdentifier [{}]", self.identifier.get_name())
    }
}

/// `DECLARE_TYPED_IDENTIFIER_VALUE` and `DEFINE_TYPED_IDENTIFIER_VALUE`: a
/// constant [`TypedIdentifier`] of the untyped identifier type `$untyped` and
/// the marker type `$type`. The name is a string literal, as in
/// [`crate::unique_identifier_value!`].
///
/// ```text
/// typed_identifier_value!(pub ElementIdentifier, MyType, MY_ID, "kMyId");
/// ```
#[macro_export]
macro_rules! typed_identifier_value {
    ($(#[$meta:meta])* $vis:vis $untyped:ty, $type:ty, $name:ident, $literal:literal) => {
        $(#[$meta])*
        $vis const $name: $crate::typed_identifier::TypedIdentifier<$untyped, $type> = {
            static PROVIDER: $crate::unique_identifier::UniqueIdentifierProvider =
                $crate::unique_identifier::UniqueIdentifierProvider { name: $literal };
            $crate::typed_identifier::TypedIdentifier::new(<$untyped>::new(&PROVIDER))
        };
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unique_identifier::UniqueIdentifierProvider;

    crate::unique_identifier_type!(TestUntyped);

    crate::typed_identifier_value!(TestUntyped, u32, TYPED_VALUE, "kTypedValue");

    #[test]
    fn typed_identifier_value_macro_declares_a_constant() {
        assert!(TYPED_VALUE.is_set());
        assert_eq!("kTypedValue", TYPED_VALUE.identifier().get_name());
        assert_eq!(
            TYPED_VALUE.identifier(),
            TestUntyped::from_name("kTypedValue")
        );
    }

    static TYPED_PROVIDER: UniqueIdentifierProvider = UniqueIdentifierProvider {
        name: "kTypedTestValue",
    };

    #[test]
    fn typed_identifier_wraps_untyped_value() {
        let untyped = TestUntyped::new(&TYPED_PROVIDER);
        let typed: TypedIdentifier<TestUntyped, u32> = TypedIdentifier::new(untyped);
        assert!(typed.is_set());
        assert_eq!(untyped, typed.identifier());
        assert_eq!("TypedIdentifier [kTypedTestValue]", typed.to_string());
        assert!(!TypedIdentifier::<TestUntyped, u32>::default().is_set());
    }

    #[test]
    fn untyped_identifier_exposes_its_name_and_raw_value() {
        let untyped = TestUntyped::new(&TYPED_PROVIDER);
        assert!(untyped.is_set());
        assert_eq!("kTypedTestValue", untyped.get_name());
        assert_eq!(untyped, TestUntyped::from_name("kTypedTestValue"));
        assert_eq!(untyped, TestUntyped::from_raw_value(untyped.raw_value()));
        assert_eq!(untyped.identifier(), untyped.identifier());
    }
}
