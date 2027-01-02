// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ui/base/identifier/unique_identifier.h` and `unique_identifier.cc`.
//!
//! A [`UniqueIdentifier`] is a named, opaque, copyable value. Its value is the
//! address of a `static` [`UniqueIdentifierProvider`], so two identifiers are
//! equal only when they come from the same provider. Identifiers are declared
//! with [`crate::unique_identifier_type!`] and [`crate::unique_identifier_value!`].
//!
//! The C++ keeps the set of known identifiers in a process-wide singleton. Here
//! the set is per thread, so tests that run on their own threads do not see
//! each other's identifiers.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt;

/// `ui::internal::UniqueIdentifierProvider`: the static data behind one
/// identifier. `name` is the name of the identifier, used for logging and for
/// [`UniqueIdentifier::from_name`]. Its value must not be used for anything else.
#[derive(Debug)]
pub struct UniqueIdentifierProvider {
    /// The unique name of the identifier, as given to the declaring macro.
    pub name: &'static str,
}

thread_local! {
    /// `UniqueIdentifier::GetKnownIdentifiers()`: the providers that were seen,
    /// keyed by address. Iteration is in address order, as the C++ set.
    static KNOWN_IDENTIFIERS: RefCell<BTreeMap<usize, &'static UniqueIdentifierProvider>> =
        const { RefCell::new(BTreeMap::new()) };
}

fn provider_address(provider: &'static UniqueIdentifierProvider) -> usize {
    std::ptr::from_ref(provider) as usize
}

/// `ui::internal::UniqueIdentifier`: a globally unique, value-typed identifier.
///
/// The default value is the null identifier, which is not set. Identifiers
/// order by address, so they can be keys of ordered maps.
#[derive(Clone, Copy, Default)]
pub struct UniqueIdentifier {
    handle: Option<&'static UniqueIdentifierProvider>,
}

impl UniqueIdentifier {
    /// `explicit constexpr UniqueIdentifier(const UniqueIdentifierProvider*)`.
    /// Use the declaring macros instead of calling this directly.
    pub const fn new(provider: &'static UniqueIdentifierProvider) -> Self {
        Self {
            handle: Some(provider),
        }
    }

    /// `constexpr UniqueIdentifier()`: the null identifier.
    pub const fn null() -> Self {
        Self { handle: None }
    }

    /// `operator bool`: whether the identifier is not null.
    pub fn is_set(&self) -> bool {
        self.handle.is_some()
    }

    /// `GetName()`: the name, or the empty string for a null identifier. The
    /// identifier becomes known.
    pub fn get_name(&self) -> String {
        match self.handle {
            None => String::new(),
            Some(provider) => {
                Self::register_known_identifier(*self);
                provider.name.to_string()
            }
        }
    }

    /// `FromName(const char* name)`: the known identifier with this name, or the
    /// null identifier. An identifier is known once its name or raw value was
    /// taken, or once it was registered.
    pub fn from_name(name: &str) -> Self {
        KNOWN_IDENTIFIERS.with(|known| {
            known
                .borrow()
                .values()
                .find(|provider| provider.name == name)
                .map_or(Self::null(), |provider| Self::new(provider))
        })
    }

    /// `FromRawValue(intptr_t value)`. A value of zero is the null identifier.
    /// Any other value must come from [`Self::get_raw_value`].
    ///
    /// # Panics
    ///
    /// Panics if `value` is not zero and does not name a known identifier. The
    /// C++ `CHECK` is strict in release builds too.
    pub fn from_raw_value(value: isize) -> Self {
        if value == 0 {
            return Self::null();
        }
        let provider = usize::try_from(value).ok().and_then(|address| {
            KNOWN_IDENTIFIERS.with(|known| known.borrow().get(&address).copied())
        });
        match provider {
            Some(provider) => Self::new(provider),
            None => panic!("FromRawValue: the value is not a known identifier"),
        }
    }

    /// `RegisterKnownIdentifier`: makes a non-null identifier known. Has no
    /// effect if it is already known.
    ///
    /// # Panics
    ///
    /// Panics if `identifier` is null (`CHECK(element_identifier)`). In debug
    /// builds, panics if another identifier with the same name is known
    /// (`DCHECK`).
    pub fn register_known_identifier(identifier: UniqueIdentifier) {
        let Some(provider) = identifier.handle else {
            panic!("RegisterKnownIdentifier: the identifier is null");
        };
        debug_assert!(
            {
                let existing = Self::from_name(provider.name);
                !existing.is_set() || existing == identifier
            },
            "Duplicate identifier: {}",
            provider.name
        );
        KNOWN_IDENTIFIERS.with(|known| {
            known
                .borrow_mut()
                .insert(provider_address(provider), provider);
        });
    }

    /// `ClearKnownIdentifiersForTesting()`.
    pub fn clear_known_identifiers_for_testing() {
        KNOWN_IDENTIFIERS.with(|known| known.borrow_mut().clear());
    }

    /// `GetRawValue()` of the untyped identifier, as an integer. Zero for the
    /// null identifier. The identifier becomes known.
    pub fn get_raw_value(&self) -> isize {
        match self.handle {
            None => 0,
            Some(provider) => {
                Self::register_known_identifier(*self);
                provider_address(provider) as isize
            }
        }
    }

    fn address(&self) -> usize {
        self.handle.map_or(0, provider_address)
    }
}

impl PartialEq for UniqueIdentifier {
    fn eq(&self, other: &Self) -> bool {
        self.address() == other.address()
    }
}

impl Eq for UniqueIdentifier {}

impl PartialOrd for UniqueIdentifier {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for UniqueIdentifier {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.address().cmp(&other.address())
    }
}

impl std::hash::Hash for UniqueIdentifier {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.address().hash(state);
    }
}

impl fmt::Debug for UniqueIdentifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.handle {
            None => write!(f, "UniqueIdentifier(null)"),
            Some(provider) => write!(f, "UniqueIdentifier({})", provider.name),
        }
    }
}

/// `PrintTo(UniqueIdentifier, std::ostream*)`: writes `UniqueIdentifier <name>`.
impl fmt::Display for UniqueIdentifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "UniqueIdentifier {}", self.get_name())
    }
}

/// `DECLARE_UNIQUE_IDENTIFIER_TYPE(IdentifierType, ...)`: declares a new
/// identifier type, a newtype over [`UniqueIdentifier`].
///
/// Rust has no `PassKey`, so the raw value and the untyped identifier are public.
///
/// ```text
/// unique_identifier_type!(pub ElementIdentifier);
/// ```
#[macro_export]
macro_rules! unique_identifier_type {
    ($(#[$meta:meta])* $vis:vis $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        $vis struct $name($crate::unique_identifier::UniqueIdentifier);

        impl $name {
            /// Creates the identifier from its provider. Use
            /// `unique_identifier_value!` instead.
            pub const fn new(
                provider: &'static $crate::unique_identifier::UniqueIdentifierProvider,
            ) -> Self {
                Self($crate::unique_identifier::UniqueIdentifier::new(provider))
            }

            /// `operator bool`: whether the identifier is not null.
            pub fn is_set(&self) -> bool {
                self.0.is_set()
            }

            /// `GetName()`: the name, or the empty string if null.
            pub fn get_name(&self) -> String {
                self.0.get_name()
            }

            /// `FromName(const char*)`: a known identifier by name.
            pub fn from_name(name: &str) -> Self {
                Self($crate::unique_identifier::UniqueIdentifier::from_name(name))
            }

            /// `FromRawValue(intptr_t)`. See
            /// [`UniqueIdentifier::from_raw_value`](
            /// $crate::unique_identifier::UniqueIdentifier::from_raw_value).
            pub fn from_raw_value(value: isize) -> Self {
                Self($crate::unique_identifier::UniqueIdentifier::from_raw_value(value))
            }

            /// `GetRawValue(PassKey)`. The C++ restricts it with a `PassKey`; Rust
            /// does not, so it is public here.
            pub fn raw_value(&self) -> isize {
                self.0.get_raw_value()
            }

            /// `GetIdentifier(PassKey)`. Public for the same reason as `raw_value`.
            pub fn identifier(&self) -> $crate::unique_identifier::UniqueIdentifier {
                self.0
            }
        }

        impl ::std::fmt::Debug for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                write!(f, "{}({:?})", stringify!($name), self.0)
            }
        }

        /// `PrintTo` of a typed identifier: `N << ": " << GetName()`, where `N`
        /// is the type name, such as `TestIdentifier: kFoo`.
        impl ::std::fmt::Display for $name {
            fn fmt(&self, f: &mut ::std::fmt::Formatter<'_>) -> ::std::fmt::Result {
                write!(f, "{}: {}", stringify!($name), self.0.get_name())
            }
        }

        impl $crate::typed_identifier::UntypedIdentifier for $name {
            fn is_set(&self) -> bool {
                self.0.is_set()
            }

            fn get_name(&self) -> String {
                self.0.get_name()
            }
        }
    };
}

/// `DECLARE_UNIQUE_IDENTIFIER_VALUE` and `DEFINE_UNIQUE_IDENTIFIER_VALUE`: a
/// constant identifier of a type made by [`unique_identifier_type!`].
///
/// The name is a string literal, since Rust constants are written in upper
/// case and the C++ name, such as `kFoo`, is what logs and
/// [`UniqueIdentifier::from_name`] use.
///
/// ```text
/// unique_identifier_value!(pub ElementIdentifier, MY_ID, "kMyId");
/// ```
#[macro_export]
macro_rules! unique_identifier_value {
    ($(#[$meta:meta])* $vis:vis $type:ty, $name:ident, $literal:literal) => {
        $(#[$meta])*
        $vis const $name: $type = {
            static PROVIDER: $crate::unique_identifier::UniqueIdentifierProvider =
                $crate::unique_identifier::UniqueIdentifierProvider { name: $literal };
            <$type>::new(&PROVIDER)
        };
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    crate::unique_identifier_type!(TestIdentifier);

    crate::unique_identifier_value!(
        TestIdentifier,
        TEST_UNIQUE_IDENTIFIER,
        "kTestUniqueIdentifier"
    );

    crate::unique_identifier_value!(
        TestIdentifier,
        TEST_LOCAL_UNIQUE_IDENTIFIER,
        "unique_identifier_unittest::kTestLocalUniqueIdentifier"
    );

    /// `UniqueIdentifierTest`: an identifier declared inside a class.
    struct UniqueIdentifierTestClass;

    impl UniqueIdentifierTestClass {
        crate::unique_identifier_value!(
            TestIdentifier,
            TEST_CLASS_UNIQUE_IDENTIFIER,
            "UniqueIdentifierTest::kTestClassUniqueIdentifier"
        );
    }

    const TEST_UNIQUE_IDENTIFIER_NAME: &str = "kTestUniqueIdentifier";

    fn id_equal(e1: TestIdentifier, e2: TestIdentifier) -> bool {
        e1 == e2
    }

    fn raw_value(id: TestIdentifier) -> isize {
        id.raw_value()
    }

    #[test]
    fn constexpr() {
        UniqueIdentifier::clear_known_identifiers_for_testing();
        assert!(id_equal(TEST_UNIQUE_IDENTIFIER, TEST_UNIQUE_IDENTIFIER));
        assert!(!id_equal(
            UniqueIdentifierTestClass::TEST_CLASS_UNIQUE_IDENTIFIER,
            TEST_LOCAL_UNIQUE_IDENTIFIER
        ));
    }

    #[test]
    fn from_name() {
        UniqueIdentifier::clear_known_identifiers_for_testing();
        assert!(!TestIdentifier::from_name(TEST_UNIQUE_IDENTIFIER_NAME).is_set());
        assert_eq!(
            TEST_UNIQUE_IDENTIFIER_NAME,
            TEST_UNIQUE_IDENTIFIER.get_name()
        );
        assert_eq!(
            TEST_UNIQUE_IDENTIFIER,
            TestIdentifier::from_name(TEST_UNIQUE_IDENTIFIER_NAME)
        );
    }

    #[test]
    fn from_raw_value() {
        UniqueIdentifier::clear_known_identifiers_for_testing();
        assert!(!TestIdentifier::from_raw_value(0).is_set());
        let raw = raw_value(TEST_UNIQUE_IDENTIFIER);
        assert_ne!(0, raw);
        assert_eq!(TEST_UNIQUE_IDENTIFIER, TestIdentifier::from_raw_value(raw));
    }

    #[test]
    fn print_to_writes_name() {
        UniqueIdentifier::clear_known_identifiers_for_testing();
        assert_eq!(
            "TestIdentifier: kTestUniqueIdentifier",
            TEST_UNIQUE_IDENTIFIER.to_string()
        );
        assert_eq!(
            "UniqueIdentifier kTestUniqueIdentifier",
            TEST_UNIQUE_IDENTIFIER.identifier().to_string()
        );
        assert_eq!("", TestIdentifier::default().get_name());
        assert_eq!(
            TEST_UNIQUE_IDENTIFIER.identifier(),
            UniqueIdentifier::from_name(TEST_UNIQUE_IDENTIFIER_NAME)
        );
        assert!(TEST_UNIQUE_IDENTIFIER.is_set());
    }
}
