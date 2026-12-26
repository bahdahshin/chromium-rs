// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/services/sharing/nearby/platform/log_message.{h,cc}`.
//!
//! The `api::LogMessage` class of Nearby is not in any crate, so its
//! `Severity` is a stand-in with the same values, in the same order. The
//! C++ `logging::LogMessage` writes the text to Chromium's log when it is
//! destroyed. `LOG` is not ported, so this port keeps the text in the message,
//! and [`LogMessage::message`] returns it. Nothing is written when the message
//! is dropped, and a `Fatal` message does not abort, unlike the C++ message
//! with `LOGGING_FATAL`.
//!
//! `printf`-style formatting (`Print(const char* format, ...)`) is done by the
//! caller, with `format_args!`: [`LogMessage::print`] takes the formatted text.

use std::cell::Cell;
use std::fmt::Write as _;

/// `api::LogMessage::Severity`, in the order of the Nearby header.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// `kVerbose`.
    Verbose,
    /// `kInfo`.
    Info,
    /// `kWarning`.
    Warning,
    /// `kError`.
    Error,
    /// `kFatal`.
    Fatal,
}

/// `logging::LogSeverity`, with the values of `base/logging.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogSeverity {
    /// `LOGGING_VERBOSE`.
    Verbose = -1,
    /// `LOGGING_INFO`.
    Info = 0,
    /// `LOGGING_WARNING`.
    Warning = 1,
    /// `LOGGING_ERROR`.
    Error = 2,
    /// `LOGGING_FATAL`.
    Fatal = 3,
}

thread_local! {
    /// The minimum severity of messages that are created. It is a global in
    /// C++. Here it is per thread, so that tests do not depend on each other.
    /// The default is kInfo.
    static MIN_LOG_SEVERITY: Cell<Severity> = const { Cell::new(Severity::Info) };
}

/// `ConvertSeverity()`.
pub fn convert_severity(severity: Severity) -> LogSeverity {
    match severity {
        Severity::Verbose => LogSeverity::Verbose,
        Severity::Info => LogSeverity::Info,
        Severity::Warning => LogSeverity::Warning,
        Severity::Error => LogSeverity::Error,
        Severity::Fatal => LogSeverity::Fatal,
    }
}

/// `api::LogMessage::SetMinLogSeverity()`.
pub fn set_min_log_severity(severity: Severity) {
    MIN_LOG_SEVERITY.with(|min| min.set(severity));
}

/// `api::LogMessage::ShouldCreateLogMessage()`.
pub fn should_create_log_message(severity: Severity) -> bool {
    severity >= MIN_LOG_SEVERITY.with(Cell::get)
}

/// `nearby::chrome::LogMessage`.
#[derive(Debug)]
pub struct LogMessage {
    /// The file the message was logged from.
    file: String,
    /// The line the message was logged from.
    line: i32,
    /// The severity, as Chromium's logging uses it.
    severity: LogSeverity,
    /// The text written with `print` and `stream`.
    text: String,
}

impl LogMessage {
    /// `LogMessage(file, line, severity)`.
    pub fn new(file: &str, line: i32, severity: Severity) -> Self {
        Self {
            file: file.to_string(),
            line,
            severity: convert_severity(severity),
            text: String::new(),
        }
    }

    /// `Print(format, ...)`: appends text that the caller already formatted.
    pub fn print(&mut self, formatted: &str) {
        self.text.push_str(formatted);
    }

    /// `Stream()`: the text the message holds. A `write!` to it is the C++
    /// `operator<<` on the stream.
    pub fn stream(&mut self) -> &mut String {
        &mut self.text
    }

    /// Writes `args` to the message, as `stream() << value` does.
    pub fn write_fmt(&mut self, args: std::fmt::Arguments<'_>) {
        // Writing to a String cannot fail.
        let _ = self.text.write_fmt(args);
    }

    /// The text of the message.
    pub fn message(&self) -> &str {
        &self.text
    }

    /// The file the message was logged from.
    pub fn file(&self) -> &str {
        &self.file
    }

    /// The line the message was logged from.
    pub fn line(&self) -> i32 {
        self.line
    }

    /// The severity, as the logging library sees it.
    pub fn severity(&self) -> LogSeverity {
        self.severity
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convert_severity_maps_each_value() {
        assert_eq!(convert_severity(Severity::Verbose), LogSeverity::Verbose);
        assert_eq!(convert_severity(Severity::Info), LogSeverity::Info);
        assert_eq!(convert_severity(Severity::Warning), LogSeverity::Warning);
        assert_eq!(convert_severity(Severity::Error), LogSeverity::Error);
        assert_eq!(convert_severity(Severity::Fatal), LogSeverity::Fatal);
        assert_eq!(LogSeverity::Verbose as i32, -1);
        assert_eq!(LogSeverity::Fatal as i32, 3);
    }

    #[test]
    fn print_and_stream_keep_the_text() {
        let mut message = LogMessage::new("file.cc", 42, Severity::Warning);
        message.print("value=5");
        message.stream().push_str(" more");
        message.write_fmt(format_args!(" {}", 7));
        assert_eq!(message.message(), "value=5 more 7");
        assert_eq!(message.file(), "file.cc");
        assert_eq!(message.line(), 42);
        assert_eq!(message.severity(), LogSeverity::Warning);
    }

    #[test]
    fn min_severity_filters_messages() {
        set_min_log_severity(Severity::Warning);
        assert!(!should_create_log_message(Severity::Info));
        assert!(should_create_log_message(Severity::Warning));
        assert!(should_create_log_message(Severity::Fatal));
        set_min_log_severity(Severity::Info);
        assert!(should_create_log_message(Severity::Info));
        assert!(!should_create_log_message(Severity::Verbose));
    }
}
