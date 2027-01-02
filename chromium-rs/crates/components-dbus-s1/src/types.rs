// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/dbus/utils/types.h`.
//!
//! The C++ concept `IsSupportedDBusType` becomes the [`DBusType`] trait. The
//! trait also converts values to and from the internal [`Variant`] state, so
//! that [`Variant::wrap`] and [`Variant::take`] work for every supported type.

use std::collections::BTreeMap;

use dbus_s1::object_path::ObjectPath;

use crate::variant::{State, Variant};

/// Distinguishes D-Bus type signatures ("g") from plain strings ("s").
///
/// This is `base::StrongAlias<SignatureTag, std::string>` in C++.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Signature(String);

impl Signature {
    /// Creates a signature from its text. The text is not checked.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Returns the text of the signature.
    pub fn value(&self) -> &str {
        &self.0
    }
}

/// A file descriptor, as `base::ScopedFD` holds one.
///
/// The value -1 means no descriptor, as in C++. The type does not close the
/// descriptor when it is dropped, because safe Rust cannot own a raw
/// descriptor. The code that receives one from D-Bus closes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScopedFd(i32);

impl ScopedFd {
    /// Wraps a raw descriptor.
    pub fn new(fd: i32) -> Self {
        Self(fd)
    }

    /// Returns the raw descriptor, or -1 if there is none.
    pub fn get(&self) -> i32 {
        self.0
    }
}

impl Default for ScopedFd {
    fn default() -> Self {
        Self(-1)
    }
}

/// A C++ type that has a D-Bus type signature. Implemented for the types that
/// `IsSupportedDBusType` accepts.
///
/// `signature` gives the D-Bus signature of the type. `into_state` and
/// `from_state` convert between the value and the state held by a [`Variant`].
/// `from_state` is only called after the signature has been checked, so a state
/// of another kind is an internal error and panics, as the C++ `CHECK` does.
pub trait DBusType: Sized {
    /// Returns the D-Bus signature of the type, such as "a{si}".
    fn signature() -> String;

    /// Converts the value to the state of a variant.
    #[doc(hidden)]
    fn into_state(self) -> State;

    /// Converts a variant state back to the value. Returns `None` if a nested
    /// value does not convert.
    ///
    /// # Panics
    ///
    /// Panics if `state` is of another kind than the signature promises. That
    /// cannot happen for states made by this crate.
    #[doc(hidden)]
    fn from_state(state: State) -> Option<Self>;
}

/// Panics with a message for a state of the wrong kind. The C++ code uses
/// `CHECK` here.
///
/// # Panics
///
/// Always.
#[doc(hidden)]
pub fn state_mismatch(expected: &str, state: &State) -> ! {
    panic!("variant holds {state:?}, expected {expected}");
}

macro_rules! impl_primitive {
    ($ty:ty, $sig:expr, $variant:ident) => {
        impl DBusType for $ty {
            fn signature() -> String {
                $sig.to_string()
            }

            fn into_state(self) -> State {
                State::$variant(self)
            }

            fn from_state(state: State) -> Option<Self> {
                match state {
                    State::$variant(value) => Some(value),
                    other => state_mismatch(stringify!($variant), &other),
                }
            }
        }
    };
}

impl_primitive!(bool, "b", Bool);
impl_primitive!(u8, "y", Byte);
impl_primitive!(i16, "n", Int16);
impl_primitive!(u16, "q", Uint16);
impl_primitive!(i32, "i", Int32);
impl_primitive!(u32, "u", Uint32);
impl_primitive!(i64, "x", Int64);
impl_primitive!(u64, "t", Uint64);
impl_primitive!(f64, "d", Double);
impl_primitive!(String, "s", String);
impl_primitive!(ObjectPath, "o", ObjectPath);
impl_primitive!(Signature, "g", Signature);
impl_primitive!(ScopedFd, "h", UnixFd);

impl DBusType for Variant {
    fn signature() -> String {
        "v".to_string()
    }

    fn into_state(self) -> State {
        State::Nested(Box::new(self))
    }

    fn from_state(state: State) -> Option<Self> {
        match state {
            State::Nested(value) => Some(*value),
            other => state_mismatch("Nested", &other),
        }
    }
}

impl<E: DBusType> DBusType for Vec<E> {
    fn signature() -> String {
        format!("a{}", E::signature())
    }

    fn into_state(self) -> State {
        State::Sequence(self.into_iter().map(Variant::wrap::<E>).collect())
    }

    fn from_state(state: State) -> Option<Self> {
        match state {
            State::Sequence(members) => members
                .into_iter()
                .map(|mut member| member.take::<E>())
                .collect(),
            other => state_mismatch("Sequence", &other),
        }
    }
}

// Like `std::map`, the keys are ordered. The key must be `Ord`, so `f64` keys
// are not supported.
impl<K: DBusType + Ord, V: DBusType> DBusType for BTreeMap<K, V> {
    fn signature() -> String {
        format!("a{{{}{}}}", K::signature(), V::signature())
    }

    fn into_state(self) -> State {
        State::Dictionary(
            self.into_iter()
                .map(|(key, value)| (Variant::wrap(key), Variant::wrap(value)))
                .collect(),
        )
    }

    fn from_state(state: State) -> Option<Self> {
        let entries = match state {
            State::Dictionary(entries) => entries,
            other => state_mismatch("Dictionary", &other),
        };
        let mut map = BTreeMap::new();
        for (mut key, mut value) in entries {
            let key = key.take::<K>()?;
            let value = value.take::<V>()?;
            // As `std::map::emplace`, a later entry with the same key is dropped.
            map.entry(key).or_insert(value);
        }
        Some(map)
    }
}

impl DBusType for () {
    fn signature() -> String {
        "()".to_string()
    }

    fn into_state(self) -> State {
        State::Sequence(Vec::new())
    }

    fn from_state(state: State) -> Option<Self> {
        match state {
            State::Sequence(members) if members.is_empty() => Some(()),
            State::Sequence(_) => None,
            other => state_mismatch("Sequence", &other),
        }
    }
}

macro_rules! impl_tuple {
    ($($name:ident $idx:tt),+) => {
        impl<$($name: DBusType),+> DBusType for ($($name,)+) {
            fn signature() -> String {
                format!("({})", [$($name::signature()),+].concat())
            }

            fn into_state(self) -> State {
                State::Sequence(vec![$(Variant::wrap(self.$idx)),+])
            }

            fn from_state(state: State) -> Option<Self> {
                let members = match state {
                    State::Sequence(members) => members,
                    other => state_mismatch("Sequence", &other),
                };
                // The C++ code checks the number of members before it reads them.
                if members.len() != [$($idx),+].len() {
                    return None;
                }
                let mut members = members.into_iter();
                Some(($({
                    let mut member = members.next()?;
                    member.take::<$name>()?
                },)+))
            }
        }
    };
}

impl_tuple!(A 0);
impl_tuple!(A 0, B 1);
impl_tuple!(A 0, B 1, C 2);
impl_tuple!(A 0, B 1, C 2, D 3);
impl_tuple!(A 0, B 1, C 2, D 3, E 4);
impl_tuple!(A 0, B 1, C 2, D 3, E 4, F 5);
impl_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6);
impl_tuple!(A 0, B 1, C 2, D 3, E 4, F 5, G 6, H 7);

#[cfg(test)]
mod tests {
    use super::*;

    // The trait bound `DBusType` is the C++ concept `IsSupportedDBusType`. A
    // type that is not supported does not compile, so the unsupported cases of
    // the C++ test are not in Rust. Every supported type has a signature.
    fn assert_supported<T: DBusType>() {
        assert!(!T::signature().is_empty());
    }

    // Port of `DBusTypesTraitTest.IsSupportedDBusType`. The unsupported cases
    // of the C++ test are compile errors in Rust.
    #[test]
    fn is_supported_dbus_type() {
        // Primitives.
        assert_supported::<bool>();
        assert_supported::<u8>();
        assert_supported::<i16>();
        assert_supported::<u16>();
        assert_supported::<i32>();
        assert_supported::<u32>();
        assert_supported::<i64>();
        assert_supported::<u64>();
        assert_supported::<f64>();
        assert_supported::<String>();
        assert_supported::<ObjectPath>();
        assert_supported::<Signature>();
        assert_supported::<ScopedFd>();
        assert_supported::<Variant>();

        // Simple containers.
        assert_supported::<Vec<i32>>();
        assert_supported::<Vec<String>>();
        assert_supported::<BTreeMap<String, u64>>();

        // Simple tuples.
        assert_supported::<(i32, String)>();
        assert_supported::<()>();
        assert_supported::<(bool, Vec<i32>)>();

        // Nested containers.
        assert_supported::<Vec<Vec<bool>>>();
        assert_supported::<Vec<BTreeMap<String, u32>>>();
        assert_supported::<Vec<(i16, f64)>>();
        assert_supported::<Vec<Variant>>();
        assert_supported::<BTreeMap<i16, Vec<f64>>>();
        assert_supported::<BTreeMap<String, BTreeMap<u8, bool>>>();
        assert_supported::<BTreeMap<u32, (ObjectPath, i32)>>();
        assert_supported::<BTreeMap<String, (bool, Signature, Vec<Variant>)>>();
        assert_supported::<BTreeMap<String, Variant>>();
        assert_supported::<(Vec<i32>, bool)>();
        assert_supported::<(BTreeMap<String, u64>, i16)>();
        assert_supported::<((bool, f64), i32)>();
        assert_supported::<(Variant, i32)>();
        assert_supported::<Vec<Vec<String>>>();
        assert_supported::<Vec<Vec<Vec<i32>>>>();
        assert_supported::<BTreeMap<String, Vec<Variant>>>();
        assert_supported::<(String, Vec<BTreeMap<i32, String>>, bool)>();
        assert_supported::<BTreeMap<String, (i32, Vec<Vec<bool>>)>>();
    }
}
