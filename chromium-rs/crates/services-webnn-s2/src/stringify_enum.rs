// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/stringify_enum.h`, in part.
//!
//! The C++ finds the names of the enum values from the text of the compiler's
//! function name (`PRETTY_FUNCTION`). Rust has no such text, so the names come
//! from a table that the caller writes, as an implementation of [`EnumNames`].
//! The macro `enum_names!` writes that table. The table lookup, the
//! `Unknown (n)` output and the size limit are ported here. The compiler-based
//! derivation is not, see `lib.rs`.

use std::fmt::{self, Write};

/// `internal::kMaxMaxValue`: an enum whose maximum value is larger than this is
/// not stringified, to keep the tables small.
pub const MAX_MAX_VALUE: usize = 50;

/// The names of an enum's values. `name_of` returns `""` for a value that has no
/// name, as `GetEnumValueName` does.
pub trait EnumNames: Copy {
    /// `MaxValue<Enum>()`: the largest value of the enum that the table has.
    const MAX_VALUE: usize;

    /// The value as an integer, as `std::to_underlying` gives it. `i128` holds
    /// both the signed and the unsigned 64-bit underlying types.
    fn to_underlying(self) -> i128;

    /// The name of the value, or `""`.
    fn name_of(self) -> &'static str;
}

/// `GetEnumValueName(value)`: the name of the value, or `""` if it has none.
///
/// The `MAX_VALUE` limit of [`MAX_MAX_VALUE`] is a compile-time check in the C++
/// (a `requires` clause), and here it is a `const` assertion.
pub fn get_enum_value_name<E: EnumNames>(value: E) -> &'static str {
    const { assert!(E::MAX_VALUE <= MAX_MAX_VALUE) };
    value.name_of()
}

/// `GetEnumValueNameForGenericCode(value)`. The C++ returns `""` for an enum
/// that the requirements of `GetEnumValueName` do not allow. Here every
/// [`EnumNames`] type has a table, and an enum that is too large is not stringified
/// at all, which is the same result as `""`.
pub fn get_enum_value_name_for_generic_code<E: EnumNames>(value: E) -> &'static str {
    if E::MAX_VALUE <= MAX_MAX_VALUE {
        value.name_of()
    } else {
        ""
    }
}

/// `StreamEnumValueTo(os, value)`, for the table branch: writes the name of the
/// value, or `Unknown (n)` where `n` is the value. The C++ first uses an
/// `operator<<` that the enum defines, when there is one. Rust can not tell
/// whether such an operator exists, so that branch is not here.
pub fn stream_enum_value_to<E: EnumNames>(out: &mut impl Write, value: E) -> fmt::Result {
    let name = get_enum_value_name_for_generic_code(value);
    if name.is_empty() {
        write!(out, "Unknown ({})", value.to_underlying())
    } else {
        out.write_str(name)
    }
}

/// `EnumTable::GetNameForValue`: the name at `index` of a table, or `""` when
/// the index is past the table. A negative value is past it, as in C++, where it
/// is converted to `size_t`.
pub fn get_name_for_value(names: &[&'static str], value: i128) -> &'static str {
    match usize::try_from(value)
        .ok()
        .and_then(|index| names.get(index))
    {
        Some(name) => name,
        None => "",
    }
}

/// Writes an [`EnumNames`] implementation for an enum. Each entry gives a variant,
/// its integer value and its name. The names are written by hand, where the C++
/// derives them from the compiler's function name.
#[macro_export]
macro_rules! enum_names {
    ($enum:ty, max = $max:expr, { $($variant:path = $value:expr => $name:expr),* $(,)? }) => {
        impl $crate::stringify_enum::EnumNames for $enum {
            const MAX_VALUE: usize = $max;

            fn to_underlying(self) -> i128 {
                match self {
                    $( $variant => $value ),*
                }
            }

            fn name_of(self) -> &'static str {
                match self {
                    $( $variant => $name ),*
                }
            }
        }
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A test enum with a name for each value, and a maximum.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Small {
        Zero,
        One,
        Two,
    }

    impl EnumNames for Small {
        const MAX_VALUE: usize = 2;

        fn to_underlying(self) -> i128 {
            match self {
                Small::Zero => 0,
                Small::One => 1,
                Small::Two => 2,
            }
        }

        fn name_of(self) -> &'static str {
            match self {
                Small::Zero => "Small::kZero",
                Small::One => "Small::kOne",
                Small::Two => "Small::kTwo",
            }
        }
    }

    /// An enum whose names are missing for one value, as a value past the table
    /// is.
    #[derive(Clone, Copy)]
    struct Sparse(i128);

    impl EnumNames for Sparse {
        const MAX_VALUE: usize = 30;

        fn to_underlying(self) -> i128 {
            self.0
        }

        fn name_of(self) -> &'static str {
            if self.0 == 20 {
                "Sparse::kTwenty"
            } else {
                ""
            }
        }
    }

    fn streamed<E: EnumNames>(value: E) -> String {
        let mut out = String::new();
        let result = stream_enum_value_to(&mut out, value);
        assert!(result.is_ok());
        out
    }

    #[test]
    fn named_values_have_their_names() {
        assert_eq!(get_enum_value_name(Small::One), "Small::kOne");
        assert_eq!(
            get_enum_value_name_for_generic_code(Small::Two),
            "Small::kTwo"
        );
        assert_eq!(streamed(Small::Zero), "Small::kZero");
    }

    #[test]
    fn unnamed_values_stream_their_number() {
        assert_eq!(get_enum_value_name(Sparse(7)), "");
        assert_eq!(streamed(Sparse(7)), "Unknown (7)");
        assert_eq!(streamed(Sparse(-1)), "Unknown (-1)");
        assert_eq!(streamed(Sparse(20)), "Sparse::kTwenty");
    }

    #[derive(Clone, Copy)]
    enum Written {
        Alpha,
        Beta,
    }

    crate::enum_names!(Written, max = 1, {
        Written::Alpha = 0 => "Written::kAlpha",
        Written::Beta = 1 => "Written::kBeta",
    });

    #[test]
    fn the_macro_writes_the_table() {
        assert_eq!(get_enum_value_name(Written::Beta), "Written::kBeta");
        assert_eq!(Written::Alpha.to_underlying(), 0);
        assert_eq!(streamed(Written::Beta), "Written::kBeta");
    }

    #[test]
    fn table_lookup_is_bounded() {
        let names = ["a", "b"];
        assert_eq!(get_name_for_value(&names, 0), "a");
        assert_eq!(get_name_for_value(&names, 1), "b");
        assert_eq!(get_name_for_value(&names, 2), "");
        assert_eq!(get_name_for_value(&names, -1), "");
    }
}
