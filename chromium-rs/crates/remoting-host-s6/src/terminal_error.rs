// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Describes a failure in a terminal session operation. Ports
//! `remoting/host/terminal_error.{h,cc}`.

use std::fmt::{self, Display};

use remoting_base_s1::loggable::Location;

/// `logging::SystemErrorCodeToString` on POSIX: the `strerror` text followed by
/// the error number in parentheses, for example `No such file or directory (2)`.
pub fn system_error_code_to_string(error_code: i32) -> String {
    let text = std::io::Error::from_raw_os_error(error_code).to_string();
    // The standard library appends " (os error N)". Keep only the message.
    let suffix = format!(" (os error {error_code})");
    let message = text.strip_suffix(suffix.as_str()).unwrap_or(&text);
    format!("{message} ({error_code})")
}

/// Describes a failure in a terminal session operation, with enough detail to
/// be reported to the client.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TerminalError {
    /// Where the error occurred. An empty file name means no location, as with
    /// a default-constructed `base::Location`.
    pub location: Location,
    /// The category of the error.
    pub reason: Reason,
    /// A human-readable description of the error.
    pub message: String,
    /// The platform error code, if the error was caused by a failed system call.
    pub system_error_code: Option<i32>,
}

/// Broad category of the failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// An unexpected error occurred.
    InternalError,
    /// The operation could not be performed now, but may succeed if retried.
    Busy,
    /// A pseudo-terminal could not be allocated.
    PtyError,
    /// tmux is not installed.
    TmuxMissing,
    /// The terminal process could not be launched.
    LaunchFailed,
}

impl TerminalError {
    /// Creates an error with a location, a reason, a message and an optional
    /// platform error code.
    pub fn new(
        location: Location,
        reason: Reason,
        message: impl Into<String>,
        system_error_code: Option<i32>,
    ) -> Self {
        Self {
            location,
            reason,
            message: message.into(),
            system_error_code,
        }
    }

    /// Creates an error for a failed system call. `operation` is a short
    /// description of what failed (e.g. "posix_openpt"), and `system_error_code`
    /// is interpreted as an errno value. The description of the error code is
    /// appended to the message.
    pub fn from_system_error(
        location: Location,
        reason: Reason,
        operation: &str,
        system_error_code: i32,
    ) -> Self {
        Self::new(
            location,
            reason,
            format!(
                "{operation} failed: {}",
                system_error_code_to_string(system_error_code)
            ),
            Some(system_error_code),
        )
    }
}

impl Display for TerminalError {
    /// Writes the message, then the file and line of the location if there is
    /// one (`operator<<` in C++).
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)?;
        // A default-constructed base::Location has no file name.
        if !self.location.file_name().is_empty() {
            write!(
                f,
                " [{}:{}]",
                self.location.file_name(),
                self.location.line_number()
            )?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use remoting_base_s1::from_here;

    #[test]
    fn from_system_error_includes_code_and_description() {
        let error = TerminalError::from_system_error(
            from_here!(),
            Reason::PtyError,
            "posix_openpt",
            2, // ENOENT on Linux.
        );
        assert_eq!(error.reason, Reason::PtyError);
        assert_eq!(error.system_error_code, Some(2));
        assert_eq!(
            error.message,
            "posix_openpt failed: No such file or directory (2)"
        );
    }

    #[test]
    fn stream_operator_includes_message_and_location() {
        let location = from_here!();
        let error = TerminalError::new(
            location,
            Reason::InternalError,
            "something went wrong",
            None,
        );
        assert_eq!(error.system_error_code, None);
        assert_eq!(
            error.to_string(),
            format!(
                "something went wrong [{}:{}]",
                location.file_name(),
                location.line_number()
            )
        );
    }

    #[test]
    fn stream_operator_omits_missing_location() {
        let error = TerminalError::new(
            Location::new("", 0),
            Reason::InternalError,
            "something went wrong",
            None,
        );
        assert_eq!(error.to_string(), "something went wrong");
    }
}
