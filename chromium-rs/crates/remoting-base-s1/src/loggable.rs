// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! An error value with a message and context. Ports `remoting/base/loggable.{h,cc}`.

use std::fmt::{self, Display};

/// A source location: `base::Location`, which chromium-base does not have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    file_name: &'static str,
    line_number: u32,
}

impl Location {
    /// A location in a file. Used by `from_here!`.
    pub const fn new(file_name: &'static str, line_number: u32) -> Self {
        Self {
            file_name,
            line_number,
        }
    }

    pub fn file_name(&self) -> &'static str {
        self.file_name
    }

    pub fn line_number(&self) -> u32 {
        self.line_number
    }
}

/// `FROM_HERE`: the location of the macro call.
#[macro_export]
macro_rules! from_here {
    () => {
        $crate::loggable::Location::new(file!(), line!())
    };
}

/// The data of a `Loggable` that is not empty.
#[derive(Clone, Debug)]
struct Inner {
    from_here: Location,
    message: String,
    context: Vec<(Location, String)>,
}

/// `Loggable`: an error message, with context that higher levels add. It is
/// printed as a chain: the message, then one line per context entry.
///
/// Use it as the error type of a `Result` when a structured error type is not
/// useful. Print it with `Display`, in place of `LOG(ERROR) << loggable`.
#[derive(Clone, Debug, Default)]
pub struct Loggable {
    /// Stored out of line, as in C++, so that the error type is small.
    inner: Option<Box<Inner>>,
}

impl Loggable {
    /// A loggable with a location and a message.
    pub fn new(from_here: Location, message: String) -> Self {
        Self {
            inner: Some(Box::new(Inner {
                from_here,
                message,
                context: Vec::new(),
            })),
        }
    }

    /// Adds a context entry.
    ///
    /// # Panics
    ///
    /// Panics if this is an empty loggable (`CHECK` in C++).
    pub fn add_context(&mut self, from_here: Location, context: String) {
        let Some(inner) = self.inner.as_mut() else {
            panic!("AddContext on an empty Loggable");
        };
        inner.context.push((from_here, context));
    }

    /// Adds a context entry and returns this as the error value. C++ wraps
    /// the result in `base::unexpected`. Here the caller wraps it in `Err`.
    ///
    /// # Panics
    ///
    /// Panics if this is an empty loggable.
    pub fn unexpected_with_context(mut self, from_here: Location, context: String) -> Loggable {
        self.add_context(from_here, context);
        self
    }

    /// The text of the loggable, as `operator<<` writes it.
    pub fn to_log_string(&self) -> String {
        self.to_string()
    }
}

impl Display for Loggable {
    /// `operator<<`: `[file:line] message`, then `... [file:line] context` for
    /// each context entry, each on its own line.
    ///
    /// # Panics
    ///
    /// Panics if this is an empty loggable (`CHECK` in C++).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(inner) = self.inner.as_ref() else {
            panic!("Display of an empty Loggable");
        };
        write!(
            f,
            "[{}:{}] {}",
            inner.from_here.file_name(),
            inner.from_here.line_number(),
            inner.message
        )?;
        for (location, context) in &inner.context {
            write!(
                f,
                "\n... [{}:{}] {}",
                location.file_name(),
                location.line_number(),
                context
            )?;
        }
        Ok(())
    }
}
