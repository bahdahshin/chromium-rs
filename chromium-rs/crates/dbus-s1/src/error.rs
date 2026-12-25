// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `dbus/error.h` and `dbus/error.cc`.

/// Represents D-Bus related errors.
///
/// An empty name means that the error is not valid. Some APIs return an empty
/// error to say that they failed without an error from libdbus.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Error {
    name: String,
    message: String,
}

impl Error {
    /// Creates an error instance with the given name and the message.
    pub fn new(name: String, message: String) -> Self {
        Self { name, message }
    }

    /// Returns true if the error is valid one.
    pub fn is_valid(&self) -> bool {
        !self.name.is_empty()
    }

    /// Returns the name of the D-Bus error, such as
    /// `org.freedesktop.DBus.Error.Failed`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the (human readable) error message attached to the D-Bus error.
    pub fn message(&self) -> &str {
        &self.message
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_is_invalid() {
        let error = Error::default();
        assert!(!error.is_valid());
        assert_eq!(error.name(), "");
        assert_eq!(error.message(), "");
    }

    #[test]
    fn new_keeps_name_and_message() {
        let error = Error::new("org.example.Failed".to_string(), "text".to_string());
        assert!(error.is_valid());
        assert_eq!(error.name(), "org.example.Failed");
        assert_eq!(error.message(), "text");
    }
}
