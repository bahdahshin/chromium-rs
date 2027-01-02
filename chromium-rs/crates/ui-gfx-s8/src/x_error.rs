// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `ui/gfx/x/error.h` and `.cc`: the base of the errors that the X server sends.
//!
//! The generated error types of the X protocol derive from [`Error`], and give
//! a non-zero type id through [`ErrorType`]. The base reports id 0.

use std::any::Any;

/// `x11::Error`.
pub trait Error: Any {
    /// `Error::ToString`.
    fn to_string_cc(&self) -> String;

    /// `Error::GetTypeId`: 0 for the base type.
    fn get_type_id(&self) -> u8 {
        0
    }
}

/// A generated error type, with its `kTypeId`.
pub trait ErrorType: Error {
    /// `T::kTypeId`. It must be greater than zero.
    const TYPE_ID: u8;
}

impl dyn Error {
    /// `Error::As<T>()`: this error as a `T`, if it has the type id of `T`.
    pub fn as_type<T: ErrorType>(&self) -> Option<&T> {
        const { assert!(T::TYPE_ID > 0) };
        if self.get_type_id() != T::TYPE_ID {
            return None;
        }
        let any: &dyn Any = self;
        any.downcast_ref::<T>()
    }

    /// The mutable form of [`dyn Error::as_type`].
    pub fn as_type_mut<T: ErrorType>(&mut self) -> Option<&mut T> {
        const { assert!(T::TYPE_ID > 0) };
        if self.get_type_id() != T::TYPE_ID {
            return None;
        }
        let any: &mut dyn Any = self;
        any.downcast_mut::<T>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for a generated error type.
    struct BadWindow {
        resource: u32,
    }

    impl Error for BadWindow {
        fn to_string_cc(&self) -> String {
            format!("BadWindow({})", self.resource)
        }

        fn get_type_id(&self) -> u8 {
            Self::TYPE_ID
        }
    }

    impl ErrorType for BadWindow {
        const TYPE_ID: u8 = 3;
    }

    /// An error whose type id is the base one.
    struct Unknown;

    impl Error for Unknown {
        fn to_string_cc(&self) -> String {
            "Unknown".to_string()
        }
    }

    #[test]
    fn base_type_id_is_zero() {
        assert_eq!(0, Unknown.get_type_id());
        assert_eq!("Unknown", Unknown.to_string_cc());
    }

    #[test]
    fn as_type_finds_the_right_type() {
        let error: Box<dyn Error> = Box::new(BadWindow { resource: 7 });
        let bad = error.as_type::<BadWindow>();
        assert_eq!(Some(7), bad.map(|b| b.resource));
        assert_eq!("BadWindow(7)", error.to_string_cc());

        let unknown: Box<dyn Error> = Box::new(Unknown);
        assert!(unknown.as_type::<BadWindow>().is_none());
    }

    #[test]
    fn as_type_mut_changes_the_error() {
        let mut error: Box<dyn Error> = Box::new(BadWindow { resource: 1 });
        if let Some(bad) = error.as_type_mut::<BadWindow>() {
            bad.resource = 9;
        }
        assert_eq!("BadWindow(9)", error.to_string_cc());
    }
}
