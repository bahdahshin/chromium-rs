// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/cryptohome/common_types.h`.
//!
//! The C++ `base::StrongAlias` types are newtypes here, so that a string of one
//! meaning cannot be passed where another is expected. Each one has `value()`,
//! which returns the wrapped value as `base::StrongAlias::value()` does.

/// Defines a newtype with the derives of `base::StrongAlias`: it is default
/// constructible, comparable, ordered, hashable and printable.
macro_rules! strong_alias {
    ($(#[$meta:meta])* $name:ident, $inner:ty) => {
        $(#[$meta])*
        #[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name($inner);

        impl $name {
            /// Wraps `value`.
            pub fn new(value: $inner) -> Self {
                Self(value)
            }

            /// `StrongAlias::value()`.
            pub fn value(&self) -> &$inner {
                &self.0
            }

            /// Takes the wrapped value out, as `std::move(*alias)` does.
            pub fn into_inner(self) -> $inner {
                self.0
            }
        }
    };
}

pub(crate) use strong_alias;

strong_alias!(
    /// The label that uniquely identifies a key among all keys configured for a
    /// user.
    KeyLabel,
    String
);

strong_alias!(
    /// The PIN as the user would enter it. Not salted or hashed.
    RawPin,
    String
);

strong_alias!(
    /// The salt we use for PINs.
    PinSalt,
    String
);

strong_alias!(
    /// The password as the user would enter it. Not salted or hashed.
    RawPassword,
    String
);

strong_alias!(
    /// Version of the software component (Chrome or ChromeOS) that was used to
    /// set up a factor.
    ComponentVersion,
    String
);

strong_alias!(
    /// The salt we use for passwords.
    SystemSalt,
    String
);

/// Maps to the `cryptohome::KnowledgeFactorHashAlgorithm` proto enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KnowledgeFactorHashAlgorithmWrapper {
    Sha256TopHalf,
    Pbkdf2Aes2561234,
}
