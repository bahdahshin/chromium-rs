// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/enum_traits.h`.
//!
//! C++ uses `EnumTraits<T>` to give the first and last enumerator, and
//! `CheckedCastToEnum` casts an integer to `T` only when it is in that range.
//! In Rust, an enum implements [`EnumTraits`] with its first and last
//! enumerators, the integer value of each enumerator, and the conversion back
//! from an integer. [`checked_cast_to_enum`] checks the range first, as the C++
//! does, and then asks the enum to convert. Where the C++ casts any integer in
//! the range, the Rust conversion can refuse a value that is not an enumerator.

/// `EnumTraits<T>`, which an enum implements to be used with
/// [`checked_cast_to_enum`].
pub trait EnumTraits: Copy {
    /// The integer type of the enum (`std::underlying_type_t<T>`).
    type Underlying: Copy + PartialOrd;
    /// `EnumTraits<T>::first_elem`.
    const FIRST_ELEM: Self;
    /// `EnumTraits<T>::last_elem`.
    const LAST_ELEM: Self;
    /// `std::to_underlying`.
    fn to_underlying(self) -> Self::Underlying;
    /// `static_cast<T>(v)` for a value that the range check has accepted.
    /// Returns `None` if `v` is not an enumerator.
    fn from_underlying(value: Self::Underlying) -> Option<Self>;
}

/// `CheckedCastToEnum<T>`: the enumerator with the value `v`, or `None` if `v`
/// is outside the first and last enumerators.
pub fn checked_cast_to_enum<T: EnumTraits>(v: T::Underlying) -> Option<T> {
    if T::FIRST_ELEM.to_underlying() <= v && v <= T::LAST_ELEM.to_underlying() {
        T::from_underlying(v)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum MyEnum {
        Val1 = -1,
        Val2 = 0,
        Val3 = 1,
    }

    impl EnumTraits for MyEnum {
        type Underlying = i32;
        const FIRST_ELEM: Self = MyEnum::Val1;
        const LAST_ELEM: Self = MyEnum::Val3;

        fn to_underlying(self) -> i32 {
            self as i32
        }

        fn from_underlying(value: i32) -> Option<Self> {
            match value {
                -1 => Some(MyEnum::Val1),
                0 => Some(MyEnum::Val2),
                1 => Some(MyEnum::Val3),
                _ => None,
            }
        }
    }

    #[test]
    fn checked_integral_to_enum() {
        assert_eq!(checked_cast_to_enum::<MyEnum>(-1), Some(MyEnum::Val1));
        assert_eq!(checked_cast_to_enum::<MyEnum>(0), Some(MyEnum::Val2));
        assert_eq!(checked_cast_to_enum::<MyEnum>(1), Some(MyEnum::Val3));
        assert_eq!(checked_cast_to_enum::<MyEnum>(-2), None);
        assert_eq!(checked_cast_to_enum::<MyEnum>(2), None);
    }
}
