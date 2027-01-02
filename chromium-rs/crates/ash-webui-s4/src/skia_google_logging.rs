// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `skia/ext/google_logging.cc`.
//!
//! The C++ functions take a C `printf` format and variable arguments and
//! format them with `base::StringAppendV`. In Rust the caller formats the
//! message, so each function takes the finished message. The logging itself
//! is a trait, [`LogSink`], which the caller supplies. The minimum log level
//! and the `DCHECK_IS_ON()` state are parameters too, because the C++ reads
//! them from the global `logging::GetMinLogLevel()` and from the build.

/// `SkLogPriority`: the priority of a Skia log message. The C++ switch names
/// `kError`, `kWarning` and `kDebug`; `kInfo` is the default of the switch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SkLogPriority {
    Error,
    Warning,
    Info,
    Debug,
}

/// `logging::LOGGING_INFO`, from `base/logging/log_severity.h`.
pub const LOGGING_INFO: i32 = 0;
/// `logging::LOGGING_WARNING`.
pub const LOGGING_WARNING: i32 = 1;
/// `logging::LOGGING_ERROR`.
pub const LOGGING_ERROR: i32 = 2;
/// `logging::LOGGING_FATAL`.
pub const LOGGING_FATAL: i32 = 3;

/// The logging back end: `logging::GetMinLogLevel()` and
/// `logging::LogMessage(file, line, severity).stream() << msg`.
pub trait LogSink {
    /// `logging::GetMinLogLevel()`.
    fn min_log_level(&self) -> i32;

    /// Writes `message` with the source location and severity, as the C++
    /// `logging::LogMessage` does when it is destroyed.
    fn log_message(&self, file: &str, line: i32, severity: i32, message: &str);
}

/// `SkLog_FileLine()`: logs a Skia message of the given priority.
///
/// `dcheck_is_on` is `DCHECK_IS_ON()`. Without it every message has the
/// `LOGGING_INFO` severity.
pub fn sk_log_file_line(
    sink: &dyn LogSink,
    dcheck_is_on: bool,
    file: &str,
    line: i32,
    priority: SkLogPriority,
    message: &str,
) {
    let severity = if dcheck_is_on {
        match priority {
            SkLogPriority::Error => LOGGING_ERROR,
            SkLogPriority::Warning => LOGGING_WARNING,
            SkLogPriority::Debug => LOGGING_INFO,
            SkLogPriority::Info => LOGGING_INFO,
        }
    } else {
        LOGGING_INFO
    };
    if severity < sink.min_log_level() {
        return;
    }
    sink.log_message(file, line, severity, message);
}

/// `SkDebugf_FileLine()`: logs a Skia debug message. With `DCHECK_IS_ON()` it
/// has the `LOGGING_ERROR` severity, and without it `LOGGING_INFO`.
pub fn sk_debugf_file_line(
    sink: &dyn LogSink,
    dcheck_is_on: bool,
    file: &str,
    line: i32,
    message: &str,
) {
    let severity = if dcheck_is_on {
        LOGGING_ERROR
    } else {
        LOGGING_INFO
    };
    if severity < sink.min_log_level() {
        return;
    }
    sink.log_message(file, line, severity, message);
}

/// `SkAbort_FileLine()`: logs the message with `LOGGING_FATAL` severity and
/// then stops the program. The minimum log level does not apply.
///
/// # Panics
///
/// Always panics after the message is logged, as the C++ function aborts.
pub fn sk_abort_file_line(sink: &dyn LogSink, file: &str, line: i32, message: &str) -> ! {
    sink.log_message(file, line, LOGGING_FATAL, message);
    panic!("SkAbort_FileLine: {file}:{line}: {message}");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct RecordingSink {
        min_level: i32,
        records: RefCell<Vec<(String, i32, i32, String)>>,
    }

    impl RecordingSink {
        fn new(min_level: i32) -> Self {
            Self {
                min_level,
                records: RefCell::new(Vec::new()),
            }
        }
    }

    impl LogSink for RecordingSink {
        fn min_log_level(&self) -> i32 {
            self.min_level
        }

        fn log_message(&self, file: &str, line: i32, severity: i32, message: &str) {
            self.records
                .borrow_mut()
                .push((file.to_string(), line, severity, message.to_string()));
        }
    }

    #[test]
    fn log_priorities_map_to_severities_with_dcheck() {
        let sink = RecordingSink::new(LOGGING_INFO);
        sk_log_file_line(&sink, true, "f.cc", 1, SkLogPriority::Error, "e");
        sk_log_file_line(&sink, true, "f.cc", 2, SkLogPriority::Warning, "w");
        sk_log_file_line(&sink, true, "f.cc", 3, SkLogPriority::Debug, "d");
        sk_log_file_line(&sink, true, "f.cc", 4, SkLogPriority::Info, "i");
        let records = sink.records.borrow();
        let severities: Vec<i32> = records.iter().map(|r| r.2).collect();
        assert_eq!(
            vec![LOGGING_ERROR, LOGGING_WARNING, LOGGING_INFO, LOGGING_INFO],
            severities
        );
        assert_eq!(
            ("f.cc".to_string(), 1, LOGGING_ERROR, "e".to_string()),
            records[0]
        );
    }

    #[test]
    fn log_without_dcheck_is_info() {
        let sink = RecordingSink::new(LOGGING_INFO);
        sk_log_file_line(&sink, false, "f.cc", 1, SkLogPriority::Error, "e");
        assert_eq!(LOGGING_INFO, sink.records.borrow()[0].2);
    }

    #[test]
    fn messages_below_min_log_level_are_dropped() {
        let sink = RecordingSink::new(LOGGING_ERROR);
        sk_log_file_line(&sink, true, "f.cc", 1, SkLogPriority::Warning, "w");
        sk_log_file_line(&sink, true, "f.cc", 2, SkLogPriority::Error, "e");
        sk_debugf_file_line(&sink, false, "f.cc", 3, "d");
        let records = sink.records.borrow();
        assert_eq!(1, records.len());
        assert_eq!("e", records[0].3);
    }

    #[test]
    fn debugf_severity_depends_on_dcheck() {
        let sink = RecordingSink::new(LOGGING_INFO);
        sk_debugf_file_line(&sink, true, "f.cc", 1, "a");
        sk_debugf_file_line(&sink, false, "f.cc", 2, "b");
        let records = sink.records.borrow();
        assert_eq!(LOGGING_ERROR, records[0].2);
        assert_eq!(LOGGING_INFO, records[1].2);
        assert_eq!(2, records[1].1);
    }

    #[test]
    fn abort_logs_fatal_even_above_min_level_and_then_panics() {
        let sink = RecordingSink::new(LOGGING_FATAL);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            sk_abort_file_line(&sink, "f.cc", 9, "boom");
        }));
        assert!(result.is_err());
        let records = sink.records.borrow();
        assert_eq!(
            vec![("f.cc".to_string(), 9, LOGGING_FATAL, "boom".to_string())],
            *records
        );
    }
}
