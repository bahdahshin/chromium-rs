// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/sync_file_system/logger.{h,cc}`.
//!
//! The messages are kept in a process-wide event log, which the diagnostics
//! page shows. The console output of the C++ (`LogMessage`) is not ported, and
//! neither is the source location that the C++ passes for it.

use std::fmt;
use std::sync::OnceLock;

use components_mirroring_s1::event_logger::{
    Event, EventLogger, LogSeverity, DEFAULT_HISTORY_SIZE,
};

/// The event log of the process. The C++ `LazyInstance` is one object for all
/// threads, and `EventLogger` locks internally.
static LOGGER: OnceLock<EventLogger> = OnceLock::new();

fn logger() -> &'static EventLogger {
    LOGGER.get_or_init(EventLogger::new)
}

/// `LogSeverityToString`.
///
/// # Panics
///
/// Panics for `LogSeverity::Fatal`, as the C++ `NOTREACHED()` does.
fn log_severity_to_string(level: LogSeverity) -> &'static str {
    match level {
        LogSeverity::Error => "ERROR",
        LogSeverity::Warning => "WARNING",
        LogSeverity::Info => "INFO",
        LogSeverity::Verbose => "VERBOSE",
        LogSeverity::Fatal => panic!("Fatal is not a log level of the sync file system"),
    }
}

/// Resets the log. The history is cleared, and its size is set to the default.
pub fn clear_log() {
    logger().set_history_size(DEFAULT_HISTORY_SIZE);
}

/// Logs a message. The event text is `[SEVERITY] message`.
///
/// # Panics
///
/// Panics for `LogSeverity::Fatal`.
pub fn log(severity: LogSeverity, message: fmt::Arguments<'_>) {
    let what = message.to_string();
    // Log to the event log regardless of the severity, as the C++ does.
    let text = format!("[{}] {}", log_severity_to_string(severity), what);
    logger().log_raw_string(severity, text.as_bytes());
}

/// Returns the log history, oldest first.
pub fn get_log_history() -> Vec<Event> {
    logger().get_history()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The event log is one object for the whole process, so the tests that use it
    /// run one at a time.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn log_sample_events() {
        log(LogSeverity::Info, format_args!("Info test message"));
        log(LogSeverity::Warning, format_args!("Warning test message"));
        log(LogSeverity::Error, format_args!("Error test message"));
    }

    fn contains_string(contains_string: &str, event: &Event) -> bool {
        String::from_utf8_lossy(&event.what).contains(contains_string)
    }

    #[test]
    fn get_log_history() {
        let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        clear_log();
        log_sample_events();
        let log = super::get_log_history();
        assert_eq!(3, log.len());
        assert!(contains_string("Info test message", &log[0]));
        assert!(contains_string("Warning test message", &log[1]));
        assert!(contains_string("Error test message", &log[2]));
        assert!(contains_string("[INFO] ", &log[0]));
        assert!(contains_string("[WARNING] ", &log[1]));
        assert!(contains_string("[ERROR] ", &log[2]));
    }

    #[test]
    fn clear_log_test() {
        let _guard = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        clear_log();
        log_sample_events();
        assert_eq!(3, super::get_log_history().len());
        clear_log();
        assert_eq!(0, super::get_log_history().len());
    }
}
