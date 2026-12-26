// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/autofill/core/common/logging/stream_operator_util.h`.
//!
//! The C++ overloads of `operator<<` print a value to a stream. Strings and
//! origins are quoted. Integers, booleans and enums are not quoted. Optionals
//! print their value in `std::optional(...)`, or `std::nullopt`. The C++
//! template picks a printing function by type; here each type this crate prints
//! implements [`PrintValue`]. Types with an `operator<<` or a `ToString()` in C++
//! implement it in the same way. Enums print as their integer value in C++, so
//! they implement it with that value. Bytes that are not UTF-8 print as U+FFFD.

use std::fmt;

/// `PrintWrapper<T>`: prints the value with [`PrintValue`].
pub struct PrintWrapper<'a, T: ?Sized>(pub &'a T);

/// The printed form of a value, as the C++ `operator<<` writes it.
pub trait PrintValue {
    fn print_value(&self) -> String;
}

impl<T: PrintValue + ?Sized> fmt::Display for PrintWrapper<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0.print_value())
    }
}

macro_rules! print_integers {
    ($($ty:ty),*) => {
        $(
            impl PrintValue for $ty {
                fn print_value(&self) -> String {
                    self.to_string()
                }
            }
        )*
    };
}

print_integers!(i8, i16, i32, i64, i128, isize, u8, u16, u32, u64, u128, usize);

impl PrintValue for bool {
    fn print_value(&self) -> String {
        if *self { "true" } else { "false" }.to_owned()
    }
}

impl PrintValue for str {
    fn print_value(&self) -> String {
        format!("\"{self}\"")
    }
}

impl PrintValue for String {
    fn print_value(&self) -> String {
        self.as_str().print_value()
    }
}

impl<T: PrintValue> PrintValue for Option<T> {
    fn print_value(&self) -> String {
        match self {
            Some(value) => format!("std::optional({})", PrintWrapper(value)),
            None => "std::nullopt".to_owned(),
        }
    }
}

impl PrintValue for url_s3::origin::Origin {
    fn print_value(&self) -> String {
        // The serialized origin is printed as a string.
        String::from_utf8_lossy(&self.serialize())
            .as_ref()
            .print_value()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prints_values_like_the_stream_operators() {
        assert_eq!(PrintWrapper(&5i32).to_string(), "5");
        assert_eq!(PrintWrapper(&true).to_string(), "true");
        assert_eq!(PrintWrapper(&false).to_string(), "false");
        assert_eq!(PrintWrapper("abc").to_string(), "\"abc\"");
        assert_eq!(PrintWrapper(&String::from("abc")).to_string(), "\"abc\"");
    }

    #[test]
    fn prints_optionals() {
        assert_eq!(PrintWrapper(&Some(7u8)).to_string(), "std::optional(7)");
        assert_eq!(
            PrintWrapper(&Some(String::from("x"))).to_string(),
            "std::optional(\"x\")"
        );
        assert_eq!(PrintWrapper(&None::<u8>).to_string(), "std::nullopt");
    }
}
