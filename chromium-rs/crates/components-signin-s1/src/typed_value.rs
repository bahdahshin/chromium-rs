// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/zucchini/typed_value.h`.

use std::fmt::{self, Debug, Display};
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;

/// A value of type `T` that is distinct from the values with other tags.
///
/// The tag is only a type: `TypedValue<A, i32>` and `TypedValue<B, i32>` cannot
/// be mixed up, and there is no implicit conversion to `T`. Use [`value`].
///
/// The C++ class also has `explicit operator T()`. Rust cannot write it: a generic
/// `impl<T> From<TypedValue<..>> for T` is rejected by the orphan and coherence rules,
/// because it would overlap with the blanket `impl<T> From<T> for T`. So the value is
/// read with [`value`] only.
///
/// [`value`]: TypedValue::value
pub struct TypedValue<Tag, T> {
    value: T,
    _tag: PhantomData<fn() -> Tag>,
}

impl<Tag, T> TypedValue<Tag, T> {
    /// The explicit constructor.
    pub const fn new(value: T) -> Self {
        TypedValue {
            value,
            _tag: PhantomData,
        }
    }
}

impl<Tag, T: Copy> TypedValue<Tag, T> {
    /// `value()`: the wrapped value.
    pub fn value(&self) -> T {
        self.value
    }
}

impl<Tag, T: Copy> Clone for TypedValue<Tag, T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Tag, T: Copy> Copy for TypedValue<Tag, T> {}

impl<Tag, T: Default> Default for TypedValue<Tag, T> {
    fn default() -> Self {
        TypedValue::new(T::default())
    }
}

impl<Tag, T: PartialEq> PartialEq for TypedValue<Tag, T> {
    fn eq(&self, other: &Self) -> bool {
        self.value == other.value
    }
}

impl<Tag, T: Eq> Eq for TypedValue<Tag, T> {}

impl<Tag, T: PartialOrd> PartialOrd for TypedValue<Tag, T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        self.value.partial_cmp(&other.value)
    }
}

impl<Tag, T: Ord> Ord for TypedValue<Tag, T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.value.cmp(&other.value)
    }
}

impl<Tag, T: Hash> Hash for TypedValue<Tag, T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.value.hash(state);
    }
}

impl<Tag, T: Debug> Debug for TypedValue<Tag, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Debug::fmt(&self.value, f)
    }
}

/// `operator<<`: writes the wrapped value.
impl<Tag, T: Display> Display for TypedValue<Tag, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.value, f)
    }
}

#[cfg(test)]
mod tests {
    use std::any::TypeId;

    use super::*;

    enum TagA {}
    enum TagB {}
    type ValueA = TypedValue<TagA, i32>;
    type ValueB = TypedValue<TagB, i32>;

    #[test]
    fn value() {
        assert_eq!(42, ValueA::new(42).value());
    }

    #[test]
    fn comparison() {
        assert!(ValueA::new(0) == ValueA::new(0));
        assert!(!(ValueA::new(0) == ValueA::new(42)));
        assert!(!(ValueA::new(0) != ValueA::new(0)));
        assert!(ValueA::new(0) != ValueA::new(42));
        assert!(ValueA::new(0) < ValueA::new(42));
        assert!(!(ValueA::new(0) < ValueA::new(0)));
        assert!(!(ValueA::new(42) < ValueA::new(0)));
        assert!(ValueA::new(42) > ValueA::new(0));
        assert!(!(ValueA::new(0) > ValueA::new(0)));
        assert!(!(ValueA::new(0) > ValueA::new(42)));
        assert!(ValueA::new(0) <= ValueA::new(42));
        assert!(ValueA::new(0) <= ValueA::new(0));
        assert!(!(ValueA::new(42) <= ValueA::new(0)));
        assert!(ValueA::new(42) >= ValueA::new(0));
        assert!(ValueA::new(0) >= ValueA::new(0));
        assert!(!(ValueA::new(0) >= ValueA::new(42)));
    }

    #[test]
    fn strong_type() {
        // The C++ test checks with static_assert that the types do not convert.
        // In Rust the two types are unrelated, so the check is that they are
        // different types.
        assert_ne!(TypeId::of::<ValueA>(), TypeId::of::<ValueB>());
    }
}
