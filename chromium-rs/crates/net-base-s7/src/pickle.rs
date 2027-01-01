// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/base/pickle.h`: writing and reading several values of a
//! `base::Pickle` in one call.
//!
//! The trait `PickleTraits` and the implementations for the common types are
//! in [`sandbox_linux_s3::pickle_traits`]. This module has the entry points:
//!
//! - `WriteToPickle(pickle, args...)` is [`write_to_pickle`] for one value, and
//!   the macro `write_to_pickle!` for several values, written in order.
//! - `ReadValueFromPickle<T>(iter)` is [`read_value_from_pickle`].
//! - `ReadValuesFromPickle<Args...>(iter)` is [`read_values_from_pickle`]: the
//!   values are read as a tuple, which is how the C++ reads them too.
//! - `ReadPickleInto(iter, args...)` is [`read_pickle_into`]. In Rust the
//!   destinations are one `&mut` value, a tuple for several values, and they
//!   are written only if every value reads.
//! - The overloads that take a whole `base::Pickle` are
//!   [`read_value_from_complete_pickle`], [`read_values_from_complete_pickle`]
//!   and [`read_pickle_into_complete`]. They fail if the pickle is not read to
//!   its end.
//!
//! The `CallWithPickleIterator` of the C++ is [`call_with_pickle_iterator`].
//! The `reserve` of `WriteToPickle` is not done, since `base::Pickle` in
//! `chromium-base` grows as it is written, and the output is the same.

use chromium_base::pickle::{Pickle, PickleIterator};

pub use sandbox_linux_s3::pickle_traits::{estimate_pickle_size, PickleTraits};

/// `WriteToPickle(pickle, value)`: writes one value to `pickle`.
pub fn write_to_pickle<T: PickleTraits>(pickle: &mut Pickle, value: &T) {
    value.serialize(pickle);
}

/// `WriteToPickle(pickle, args...)` for several values: each one is written
/// in order, with no length, as the C++ does. The first argument is a
/// `&mut Pickle`, and each value is borrowed, so it must implement
/// `PickleTraits`.
#[macro_export]
macro_rules! write_to_pickle {
    ($pickle:expr, $($value:expr),+ $(,)?) => {{
        let pickle: &mut ::chromium_base::pickle::Pickle = $pickle;
        $( $crate::pickle::write_to_pickle(pickle, &$value); )+
    }};
}

/// `ReadValueFromPickle<T>(iter)`: reads one value, or returns `None` if the
/// input is invalid.
pub fn read_value_from_pickle<T: PickleTraits>(iter: &mut PickleIterator) -> Option<T> {
    T::deserialize(iter)
}

/// `ReadValuesFromPickle<Args...>(iter)`: reads the values as a tuple, in
/// order. Returns `None` on failure. Use a tuple type such as `(i32, Vec<u8>)`.
pub fn read_values_from_pickle<T: PickleTraits>(iter: &mut PickleIterator) -> Option<T> {
    T::deserialize(iter)
}

/// `ReadPickleInto(iter, args...)`: reads a value of type `T`, which is a
/// tuple for several values, and stores it in `dest`. Returns `false` and
/// leaves `dest` unchanged if the input is invalid.
#[must_use]
pub fn read_pickle_into<T: PickleTraits>(iter: &mut PickleIterator, dest: &mut T) -> bool {
    match T::deserialize(iter) {
        Some(value) => {
            *dest = value;
            true
        }
        None => false,
    }
}

/// `internal::CallWithPickleIterator`: runs `f` on an iterator over `pickle`.
/// The result is returned only if `f` read the whole pickle. Otherwise the
/// result is `None`, even if `f` succeeded.
pub fn call_with_pickle_iterator<R>(
    pickle: &Pickle,
    f: impl FnOnce(&mut PickleIterator) -> Option<R>,
) -> Option<R> {
    let mut iter = pickle.iter();
    let result = f(&mut iter);
    if !iter.reached_end() {
        return None;
    }
    result
}

/// `ReadValueFromPickle<T>(pickle)`: reads one value and expects that the
/// pickle is read completely.
pub fn read_value_from_complete_pickle<T: PickleTraits>(pickle: &Pickle) -> Option<T> {
    call_with_pickle_iterator(pickle, read_value_from_pickle::<T>)
}

/// `ReadValuesFromPickle<Args...>(pickle)`: reads the values as a tuple and
/// expects that the pickle is read completely.
pub fn read_values_from_complete_pickle<T: PickleTraits>(pickle: &Pickle) -> Option<T> {
    call_with_pickle_iterator(pickle, read_values_from_pickle::<T>)
}

/// `ReadPickleInto(pickle, args...)`: reads a value into `dest` and expects
/// that the pickle is read completely. Returns `false` otherwise.
#[must_use]
pub fn read_pickle_into_complete<T: PickleTraits>(pickle: &Pickle, dest: &mut T) -> bool {
    let mut iter = pickle.iter();
    let ok = read_pickle_into(&mut iter, dest);
    ok && iter.reached_end()
}

#[cfg(test)]
mod tests;
