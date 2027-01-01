// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `base::Location`: where a request was made. `FROM_HERE` is [`from_here!`].

use std::fmt;

/// The source position of a call, as `base::Location` records it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Location {
    file: &'static str,
    line: u32,
    function: &'static str,
}

impl Location {
    /// `base::Location::Current()` with the given parts.
    pub const fn new(file: &'static str, line: u32, function: &'static str) -> Self {
        Self {
            file,
            line,
            function,
        }
    }

    /// `base::Location::function_name()`.
    pub fn function_name(&self) -> &'static str {
        self.function
    }

    /// `base::Location::file_name()`.
    pub fn file_name(&self) -> &'static str {
        self.file
    }

    /// `base::Location::line_number()`.
    pub fn line_number(&self) -> u32 {
        self.line
    }
}

impl fmt::Display for Location {
    /// `base::Location::ToString()`: `function@file:line`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}:{}", self.function, self.file, self.line)
    }
}

/// `FROM_HERE`: the location of the macro call, with the name of the function
/// that calls it.
#[macro_export]
macro_rules! from_here {
    () => {{
        fn __from_here() {}
        let name = ::std::any::type_name_of_val(&__from_here);
        $crate::location::Location::new(
            file!(),
            line!(),
            name.strip_suffix("::__from_here").unwrap_or(name),
        )
    }};
}
