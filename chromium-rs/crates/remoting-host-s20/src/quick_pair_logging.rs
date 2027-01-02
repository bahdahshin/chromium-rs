// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/quick_pair/common/logging.{h,cc}`, with its unit tests.
//!
//! `QP_LOG` writes a message to the Quick Pair log buffer of `ash-system-s3`,
//! and to the standard logging system. The standard logging system is
//! `chromeos_ash_s1::logging`, which has the `StandardLogging` trait and the
//! `LogSeverity` of `base/logging.h`.
//!
//! The Quick Pair log buffer has no VERBOSE level, so the messages that are
//! logged at VERBOSE are not added to it. See the crate documentation.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use ash_system_s3::log_buffer::{
    get_instance as log_buffer_instance, LogMessage as BufferLogMessage,
    LogSeverity as BufferLogSeverity,
};
use chromeos_ash_s1::logging::{set_standard_logging, LogSeverity, StandardLogging};
use chromium_base::time::{Time, TimeDelta};

thread_local! {
    /// `g_logging_enabled`. It is one per thread, so that the tests of several
    /// threads do not turn each other's logging off.
    static LOGGING_ENABLED: Cell<bool> = const { Cell::new(true) };
}

/// The standard logging system of this thread, if one is installed.
///
/// `chromeos_ash_s1::logging` has no getter, so the installed system is taken
/// out and put back. The thread-local value is the same before and after.
fn installed_standard_logging() -> Option<Rc<dyn StandardLogging>> {
    let current = set_standard_logging(None);
    set_standard_logging(current.clone());
    current
}

/// The current time, as `base::Time::Now()`.
fn now() -> Time {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros();
    Time::UNIX_EPOCH + TimeDelta::from_micros(i64::try_from(micros).unwrap_or(i64::MAX))
}

/// The severity of the Quick Pair log buffer for `severity`. `None` for VERBOSE,
/// which the buffer cannot hold.
fn buffer_severity(severity: LogSeverity) -> Option<BufferLogSeverity> {
    match severity {
        LogSeverity::Verbose => None,
        LogSeverity::Info => Some(BufferLogSeverity::Info),
        LogSeverity::Warning => Some(BufferLogSeverity::Warning),
        LogSeverity::Error => Some(BufferLogSeverity::Error),
        LogSeverity::Fatal => Some(BufferLogSeverity::Fatal),
    }
}

/// `ash::quick_pair::ScopedDisableLoggingForTesting`. Disables all logging of
/// this thread while it exists. Intended to be used only in test code.
///
/// Like the C++ destructor, dropping it turns logging on again, even when an
/// outer one had turned it off.
pub struct ScopedDisableLoggingForTesting;

impl ScopedDisableLoggingForTesting {
    /// The constructor.
    pub fn new() -> Self {
        LOGGING_ENABLED.with(|enabled| enabled.set(false));
        Self
    }
}

impl Default for ScopedDisableLoggingForTesting {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for ScopedDisableLoggingForTesting {
    fn drop(&mut self) {
        LOGGING_ENABLED.with(|enabled| enabled.set(true));
    }
}

/// `ash::quick_pair::ScopedLogMessage`. Collects the message in `stream`, and
/// logs it when dropped. Use the [`qp_log!`] macro instead of this type.
pub struct ScopedLogMessage {
    file: &'static str,
    line: i32,
    severity: LogSeverity,
    stream: String,
}

impl ScopedLogMessage {
    /// The constructor. `file` and `line` are the place of the `QP_LOG` call.
    pub fn new(file: &'static str, line: i32, severity: LogSeverity) -> Self {
        Self {
            file,
            line,
            severity,
            stream: String::new(),
        }
    }

    /// The stream that the message is written to.
    pub fn stream(&mut self) -> &mut String {
        &mut self.stream
    }
}

impl Drop for ScopedLogMessage {
    /// The destructor. Adds the message to the Quick Pair log buffer, and writes
    /// it to the standard logging system. A VERBOSE message is written to the
    /// standard logging system only when the verbose level of its file is above
    /// 0.
    ///
    /// # Panics
    ///
    /// Panics for a FATAL message, after it has been logged, as the C++ `LOG(FATAL)`
    /// does.
    fn drop(&mut self) {
        if !LOGGING_ENABLED.with(Cell::get) {
            return;
        }
        let string_from_stream = self.stream.as_str();
        if let Some(severity) = buffer_severity(self.severity) {
            log_buffer_instance().add_log_message(BufferLogMessage::new(
                string_from_stream,
                now(),
                self.file,
                self.line,
                severity,
            ));
        }
        if let Some(standard) = installed_standard_logging() {
            // Don't emit VERBOSE-level logging to the standard logging system
            // unless verbose logging is enabled for the source file.
            let skip = self.severity <= LogSeverity::Verbose && standard.vlog_level(self.file) <= 0;
            if !skip {
                standard.emit(self.severity, self.file, self.line, string_from_stream);
            }
        }
        if self.severity == LogSeverity::Fatal {
            panic!("{string_from_stream}");
        }
    }
}

/// `QP_LOG(severity)`, with the format arguments of `write!`. The message is
/// logged when the statement ends, and the file and line are those of the macro
/// call. The severities are `VERBOSE`, `INFO`, `WARNING`, `ERROR` and `FATAL`.
#[macro_export]
macro_rules! qp_log {
    (VERBOSE, $($arg:tt)*) => {
        $crate::qp_log!(@write $crate::quick_pair_logging::LogSeverity::Verbose, $($arg)*)
    };
    (INFO, $($arg:tt)*) => {
        $crate::qp_log!(@write $crate::quick_pair_logging::LogSeverity::Info, $($arg)*)
    };
    (WARNING, $($arg:tt)*) => {
        $crate::qp_log!(@write $crate::quick_pair_logging::LogSeverity::Warning, $($arg)*)
    };
    (ERROR, $($arg:tt)*) => {
        $crate::qp_log!(@write $crate::quick_pair_logging::LogSeverity::Error, $($arg)*)
    };
    (FATAL, $($arg:tt)*) => {
        $crate::qp_log!(@write $crate::quick_pair_logging::LogSeverity::Fatal, $($arg)*)
    };
    (@write $severity:expr, $($arg:tt)*) => {{
        use ::std::fmt::Write as _;
        let mut message = $crate::quick_pair_logging::ScopedLogMessage::new(
            file!(),
            line!() as i32,
            $severity,
        );
        let _ = write!(message.stream(), $($arg)*);
    }};
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    const LOG1: &str = "Mahogony destined to make a sturdy table";
    const LOG2: &str = "Construction grade cedar";
    const LOG3: &str = "Pine infested by hungry beetles";
    const LOG4: &str = "Unremarkable maple";

    /// The standard logging system of the test. It records the messages that
    /// reach the standard log, so that they do not flood stdout. The verbose
    /// level of every file is 0.
    #[derive(Default)]
    struct RecordingLogging {
        standard_logs: RefCell<Vec<String>>,
    }

    impl StandardLogging for RecordingLogging {
        fn vlog_level(&self, _file: &str) -> i32 {
            0
        }

        fn emit(&self, _severity: LogSeverity, _file: &str, _line: i32, message: &str) {
            self.standard_logs.borrow_mut().push(message.to_string());
        }
    }

    /// `QuickPairLoggingTest`: clears the buffer and installs the recording
    /// standard logging system, and restores the previous one at the end.
    struct QuickPairLoggingTest {
        recording: Rc<RecordingLogging>,
        previous: Option<Rc<dyn StandardLogging>>,
    }

    impl QuickPairLoggingTest {
        fn set_up() -> Self {
            log_buffer_instance().clear();
            let recording = Rc::new(RecordingLogging::default());
            let as_dyn: Rc<dyn StandardLogging> = recording.clone();
            let previous = set_standard_logging(Some(as_dyn));
            Self {
                recording,
                previous,
            }
        }
    }

    impl Drop for QuickPairLoggingTest {
        fn drop(&mut self) {
            set_standard_logging(self.previous.take());
        }
    }

    /// `QuickPairLoggingTest.LogsSavedToBuffer`. The VERBOSE entry that the C++
    /// test checks last is not in the buffer, see the crate documentation.
    #[test]
    fn logs_saved_to_buffer() {
        let _fixture = QuickPairLoggingTest::set_up();
        let base_line_number = line!() as i32;
        qp_log!(INFO, "{}", LOG1);
        qp_log!(WARNING, "{}", LOG2);
        qp_log!(ERROR, "{}", LOG3);
        qp_log!(VERBOSE, "{}", LOG3);
        let buffer = log_buffer_instance();
        let logs = buffer.logs();
        assert_eq!(3, logs.len());
        let log_message1 = &logs[0];
        assert_eq!(LOG1, log_message1.text);
        assert_eq!(file!(), log_message1.file);
        assert_eq!(base_line_number + 1, log_message1.line);
        assert_eq!(BufferLogSeverity::Info, log_message1.severity);
        let log_message2 = &logs[1];
        assert_eq!(LOG2, log_message2.text);
        assert_eq!(file!(), log_message2.file);
        assert_eq!(base_line_number + 2, log_message2.line);
        assert_eq!(BufferLogSeverity::Warning, log_message2.severity);
        let log_message3 = &logs[2];
        assert_eq!(LOG3, log_message3.text);
        assert_eq!(file!(), log_message3.file);
        assert_eq!(base_line_number + 3, log_message3.line);
        assert_eq!(BufferLogSeverity::Error, log_message3.severity);
    }

    /// `QuickPairLoggingTest.LogWhenBufferIsFull`.
    #[test]
    fn log_when_buffer_is_full() {
        let _fixture = QuickPairLoggingTest::set_up();
        let log_buffer = log_buffer_instance();
        assert_eq!(0, log_buffer.logs().len());
        for i in 0..log_buffer.max_buffer_size() {
            qp_log!(INFO, "log {}", i);
        }
        assert_eq!(log_buffer.max_buffer_size(), log_buffer.logs().len());
        qp_log!(INFO, "{}", LOG1);
        let logs = log_buffer.logs();
        assert_eq!(log_buffer.max_buffer_size(), logs.len());
        for (i, log) in logs
            .iter()
            .take(log_buffer.max_buffer_size() - 1)
            .enumerate()
        {
            assert_eq!(format!("log {}", i + 1), log.text);
        }
        assert_eq!(LOG1, logs[log_buffer.max_buffer_size() - 1].text);
    }

    /// `QuickPairLoggingTest.StandardLogsCreated`.
    #[test]
    fn standard_logs_created() {
        let fixture = QuickPairLoggingTest::set_up();
        qp_log!(INFO, "{}", LOG1);
        qp_log!(WARNING, "{}", LOG2);
        qp_log!(ERROR, "{}", LOG3);
        qp_log!(VERBOSE, "{}", LOG4);
        let standard_logs = fixture.recording.standard_logs.borrow();
        assert_eq!(3, standard_logs.len());
        assert!(standard_logs[0].contains(LOG1));
        assert!(standard_logs[1].contains(LOG2));
        assert!(standard_logs[2].contains(LOG3));
    }

    /// `ScopedDisableLoggingForTesting` turns the logging of the thread off,
    /// and its destructor turns it on again.
    #[test]
    fn scoped_disable_logging_for_testing() {
        let _fixture = QuickPairLoggingTest::set_up();
        {
            let _disabled = ScopedDisableLoggingForTesting::new();
            qp_log!(INFO, "{}", LOG1);
            assert!(log_buffer_instance().logs().is_empty());
        }
        qp_log!(INFO, "{}", LOG2);
        let buffer = log_buffer_instance();
        let logs = buffer.logs();
        assert_eq!(1, logs.len());
        assert_eq!(LOG2, logs[0].text);
    }

    /// `LOG(FATAL)` panics after the message is logged.
    #[test]
    #[should_panic(expected = "fatal message")]
    fn fatal_panics_after_logging() {
        let _fixture = QuickPairLoggingTest::set_up();
        qp_log!(FATAL, "fatal message");
    }
}
