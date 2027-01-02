// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/payments/core/error_logger.{h,cc}`.

/// `payments::ErrorLogger`, with its two virtual methods as a trait.
///
/// `DeveloperConsoleLogger` implements the trait too, so that callers can
/// hold either kind of logger.
pub trait ErrorLog {
    /// Warns the web developer of a potential problem.
    fn warn(&self, warning_message: &str);

    /// Lets the web developer know that an error has been encountered.
    fn error(&self, error_message: &str);
}

/// Logs messages to stderr. See `DeveloperConsoleLogger` for an implementation
/// that logs messages to the developer console instead.
///
/// ```
/// use components_payments_s2::error_logger::{ErrorLog, ErrorLogger};
///
/// let log = ErrorLogger::new();
/// log.warn("Something's wrong.");
/// ```
#[derive(Clone, Debug)]
pub struct ErrorLogger {
    /// `enabled_`: cleared by `disable_in_test`.
    pub(crate) enabled: bool,
}

impl Default for ErrorLogger {
    fn default() -> Self {
        Self::new()
    }
}

impl ErrorLogger {
    /// `ErrorLogger::ErrorLogger()`.
    pub fn new() -> Self {
        Self { enabled: true }
    }

    /// Disables logs for tests to keep test output clean.
    pub fn disable_in_test(&mut self) {
        self.enabled = false;
    }

    /// Whether messages are written. Cleared by `disable_in_test`.
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }
}

impl ErrorLog for ErrorLogger {
    /// `ErrorLogger::Warn`: `LOG(WARNING)` to stderr when enabled.
    fn warn(&self, warning_message: &str) {
        if self.enabled {
            eprintln!("WARNING: {warning_message}");
        }
    }

    /// `ErrorLogger::Error`: `LOG(ERROR)` to stderr when enabled.
    fn error(&self, error_message: &str) {
        if self.enabled {
            eprintln!("ERROR: {error_message}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disable_in_test_clears_enabled() {
        let mut log = ErrorLogger::new();
        assert!(log.is_enabled());
        log.disable_in_test();
        assert!(!log.is_enabled());
        // Disabled logging writes nothing and does not panic.
        log.warn("warning");
        log.error("error");
    }
}
