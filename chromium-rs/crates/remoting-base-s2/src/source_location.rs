// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Source code location: a function name, a file name and a line number.
//! Ports `remoting/base/source_location.{h,cc}`.
//!
//! The C++ class keeps raw pointers into static strings, or into a backing
//! store that it owns so that the location can be sent across a process
//! boundary. In Rust the names are `Cow<'static, str>`: a borrowed name is a
//! static string, and an owned name is the backing store. A location has a
//! backing store when both names are owned.

use std::borrow::Cow;
use std::fmt;

use remoting_base_s1::loggable::Location;

/// Source code location. Use [`source_location_here!`] to create one, which is
/// the port of `FROM_HERE`.
#[derive(Clone, Debug)]
pub struct SourceLocation {
    function_name: Option<Cow<'static, str>>,
    file_name: Option<Cow<'static, str>>,
    line_number: i32,
}

impl Default for SourceLocation {
    /// A null location, with no names and line -1.
    fn default() -> Self {
        Self {
            function_name: None,
            file_name: None,
            line_number: -1,
        }
    }
}

/// Creates a [`SourceLocation`] for the place of the macro call, with the name
/// of the enclosing function. This is `FROM_HERE`.
#[macro_export]
macro_rules! source_location_here {
    () => {{
        fn __source_location_here() {}
        $crate::source_location::SourceLocation::from_here_parts(
            std::any::type_name_of_val(&__source_location_here),
            file!(),
            line!(),
        )
    }};
}

impl SourceLocation {
    /// Used by [`source_location_here!`]. `function_path` is the path of a
    /// helper function declared in the enclosing function. The helper's name is
    /// removed, and the last part of the path is the function name.
    #[doc(hidden)]
    pub fn from_here_parts(
        function_path: &'static str,
        file_name: &'static str,
        line_number: u32,
    ) -> Self {
        let enclosing = function_path
            .strip_suffix("::__source_location_here")
            .unwrap_or(function_path);
        let function_name = enclosing.rsplit("::").next().unwrap_or(enclosing);
        Self {
            function_name: Some(Cow::Borrowed(function_name)),
            file_name: Some(Cow::Borrowed(file_name)),
            line_number: line_number as i32,
        }
    }

    /// Returns true if there is no source code location info, which is the case
    /// for a default-initialized location.
    pub fn is_null(&self) -> bool {
        self.function_name.is_none() || self.file_name.is_none()
    }

    /// The function name. `None` for a default-initialized location.
    pub fn function_name(&self) -> Option<&str> {
        self.function_name.as_deref()
    }

    /// The file name. `None` for a default-initialized location.
    pub fn file_name(&self) -> Option<&str> {
        self.file_name.as_deref()
    }

    /// The line number. -1 for a default-initialized location.
    pub fn line_number(&self) -> i32 {
        self.line_number
    }

    /// Returns true if the names are in a backing store owned by this location.
    pub fn has_backing_store_for_testing(&self) -> bool {
        matches!(self.function_name, Some(Cow::Owned(_)))
    }

    /// Creates a location whose names are copied into a backing store. If either
    /// name is missing, the location is null.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `line_number` is less than -1 for a non-null
    /// location (`DCHECK_GT(line_number, -1)`).
    pub fn create_with_backing_store_for_testing(
        function_name: Option<&str>,
        file_name: Option<&str>,
        line_number: i32,
    ) -> Self {
        let mut location = Self::default();
        location.initialize_with_backing_store(function_name, file_name, line_number);
        location
    }

    fn initialize_with_backing_store(
        &mut self,
        function_name: Option<&str>,
        file_name: Option<&str>,
        line_number: i32,
    ) {
        let (Some(function_name), Some(file_name)) = (function_name, file_name) else {
            return;
        };
        debug_assert!(line_number > -1);
        self.function_name = Some(Cow::Owned(function_name.to_string()));
        self.file_name = Some(Cow::Owned(file_name.to_string()));
        self.line_number = line_number;
    }
}

/// `SourceLocation(const base::Location&)`. The C++ `base::Location` has a
/// function name, which the port's `Location` does not have. The function name
/// here is therefore empty, and the location is not null.
impl From<Location> for SourceLocation {
    fn from(location: Location) -> Self {
        Self {
            function_name: Some(Cow::Borrowed("")),
            file_name: Some(Cow::Borrowed(location.file_name())),
            line_number: location.line_number() as i32,
        }
    }
}

/// Converts a possibly null `base::Location`. `None` stands for the null
/// `base::Location()` of C++, and gives the null `SourceLocation`.
impl From<Option<Location>> for SourceLocation {
    fn from(location: Option<Location>) -> Self {
        match location {
            Some(location) => Self::from(location),
            None => Self::default(),
        }
    }
}

impl PartialEq for SourceLocation {
    fn eq(&self, other: &Self) -> bool {
        if self.is_null() != other.is_null() {
            return false;
        }
        if self.is_null() && other.is_null() {
            return true;
        }
        self.function_name == other.function_name
            && self.file_name == other.file_name
            && self.line_number == other.line_number
    }
}

/// `ToString`: `function@file:line`, or `<null source info>`.
impl fmt::Display for SourceLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.function_name(), self.file_name()) {
            (Some(function_name), Some(file_name)) => {
                write!(f, "{function_name}@{file_name}:{}", self.line_number)
            }
            _ => write!(f, "<null source info>"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The C++ test uses `GetTestLocation`. Rust function names are snake case,
    // so the Rust test function has the snake case name.
    const TEST_FUNCTION_NAME: &str = "get_test_location";
    const TEST_FILE_NAME: &str = "source_location.rs";

    fn get_test_location() -> SourceLocation {
        source_location_here!()
    }

    fn get_test_location_with_backing_store() -> SourceLocation {
        let location_without_backing_store = get_test_location();
        SourceLocation::create_with_backing_store_for_testing(
            location_without_backing_store.function_name(),
            location_without_backing_store.file_name(),
            location_without_backing_store.line_number(),
        )
    }

    #[test]
    fn equality() {
        let null_location_1 = SourceLocation::default();
        let null_location_2 = SourceLocation::default();
        let non_null_location_1 = source_location_here!();
        let non_null_location_2 = source_location_here!();
        assert_eq!(null_location_1, null_location_1);
        assert_eq!(null_location_1, null_location_2);
        assert_eq!(non_null_location_1, non_null_location_1);
        assert_ne!(null_location_1, non_null_location_1);
        assert_ne!(non_null_location_1, non_null_location_2);
    }

    #[test]
    fn create_with_base_location() {
        let location = get_test_location();
        assert!(!location.is_null());
        assert!(!location.has_backing_store_for_testing());
        assert_eq!(location.function_name(), Some(TEST_FUNCTION_NAME));
        assert!(location
            .file_name()
            .is_some_and(|name| name.ends_with(TEST_FILE_NAME)));
        assert!(location.line_number() > -1);
        let location_string = location.to_string();
        assert!(location_string.contains(TEST_FUNCTION_NAME));
        assert!(location_string.contains(TEST_FILE_NAME));
    }

    #[test]
    fn create_with_backing_store() {
        let location = get_test_location_with_backing_store();
        assert!(!location.is_null());
        assert!(location.has_backing_store_for_testing());
        assert_eq!(location.function_name(), Some(TEST_FUNCTION_NAME));
        assert!(location
            .file_name()
            .is_some_and(|name| name.ends_with(TEST_FILE_NAME)));
        assert!(location.line_number() > -1);
        let location_string = location.to_string();
        assert!(location_string.contains(TEST_FUNCTION_NAME));
        assert!(location_string.contains(TEST_FILE_NAME));
    }

    #[test]
    fn create_with_null_base_location() {
        let location = SourceLocation::from(None::<Location>);
        assert!(location.is_null());
        assert!(!location.has_backing_store_for_testing());
        assert_eq!(location.function_name(), None);
        assert_eq!(location.file_name(), None);
        assert_eq!(location.line_number(), -1);
    }

    #[test]
    fn create_null_location_with_backing_store_backing_store_not_allocated() {
        let location = SourceLocation::create_with_backing_store_for_testing(None, None, -1);
        assert!(location.is_null());
        assert!(!location.has_backing_store_for_testing());
        assert_eq!(location.function_name(), None);
        assert_eq!(location.file_name(), None);
        assert_eq!(location.line_number(), -1);
    }

    #[test]
    fn move_without_backing_store() {
        let location_1 = get_test_location();
        assert!(!location_1.has_backing_store_for_testing());
        let function_name = location_1.function_name().map(str::as_ptr);
        let file_name = location_1.file_name().map(str::as_ptr);
        let line_number = location_1.line_number();
        let location_2 = location_1;
        assert!(!location_2.has_backing_store_for_testing());
        assert_eq!(location_2.function_name().map(str::as_ptr), function_name);
        assert_eq!(location_2.file_name().map(str::as_ptr), file_name);
        assert_eq!(location_2.line_number(), line_number);
    }

    #[test]
    fn move_with_backing_store() {
        let location_1 = get_test_location_with_backing_store();
        assert!(location_1.has_backing_store_for_testing());
        let function_name = location_1.function_name().map(str::as_ptr);
        let file_name = location_1.file_name().map(str::as_ptr);
        let line_number = location_1.line_number();
        let location_2 = location_1;
        assert!(location_2.has_backing_store_for_testing());
        assert_eq!(location_2.function_name().map(str::as_ptr), function_name);
        // The backing store ownership has been transferred, while its memory remains
        // unchanged.
        assert_eq!(location_2.file_name().map(str::as_ptr), file_name);
        assert_eq!(location_2.line_number(), line_number);
    }

    #[test]
    fn copy_without_backing_store() {
        let location_1 = get_test_location();
        assert!(!location_1.has_backing_store_for_testing());
        let location_2 = location_1.clone();
        assert!(!location_2.has_backing_store_for_testing());
        // They point to the same addresses.
        assert_eq!(
            location_2.function_name().map(str::as_ptr),
            location_1.function_name().map(str::as_ptr)
        );
        assert_eq!(
            location_2.file_name().map(str::as_ptr),
            location_1.file_name().map(str::as_ptr)
        );
        assert_eq!(location_2.line_number(), location_1.line_number());
    }

    #[test]
    fn copy_with_backing_store() {
        let location_1 = get_test_location_with_backing_store();
        assert!(location_1.has_backing_store_for_testing());
        let location_2 = location_1.clone();
        assert!(location_2.has_backing_store_for_testing());
        // The addresses are different but the strings are the same.
        assert_ne!(
            location_2.function_name().map(str::as_ptr),
            location_1.function_name().map(str::as_ptr)
        );
        assert_ne!(
            location_2.file_name().map(str::as_ptr),
            location_1.file_name().map(str::as_ptr)
        );
        assert_eq!(location_2.function_name(), location_1.function_name());
        assert_eq!(location_2.file_name(), location_1.file_name());
        assert_eq!(location_2.line_number(), location_1.line_number());
    }
}
