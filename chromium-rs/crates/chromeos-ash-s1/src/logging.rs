// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/multidevice/logging/logging.h` and `.cc`.
//!
//! `base/logging.h` is not in this crate. The standard logging system is taken
//! as the trait [`StandardLogging`], which the caller installs for the thread
//! with [`set_standard_logging`]. Without one, messages only go to the
//! [`LogBuffer`]. The `PA_LOG` macro is [`pa_log!`].

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};

use crate::log_buffer::{LogBuffer, LogMessage};

/// `logging::LogSeverity`, the severities of `base/logging.h` that are used here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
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

/// The standard logging system of `base/logging.h`. `logging::GetVlogLevelHelper`
/// is `vlog_level`, and the output of a `logging::LogMessage` is `emit`.
pub trait StandardLogging {
    /// The verbose level of `file`. Verbose messages are logged if it is above 0.
    fn vlog_level(&self, file: &str) -> i32;

    /// Writes a message to the standard log.
    fn emit(&self, severity: LogSeverity, file: &str, line: i32, message: &str);
}

thread_local! {
    /// `g_logging_enabled`, one per thread.
    static LOGGING_ENABLED: Cell<bool> = const { Cell::new(true) };
    /// The standard logging system of this thread.
    static STANDARD_LOGGING: RefCell<Option<Rc<dyn StandardLogging>>> = const { RefCell::new(None) };
}

/// Installs the standard logging system for this thread, or removes it with
/// `None`. Returns the one that was installed before.
pub fn set_standard_logging(
    logging: Option<Rc<dyn StandardLogging>>,
) -> Option<Rc<dyn StandardLogging>> {
    STANDARD_LOGGING.with(|current| current.replace(logging))
}

/// Gets the standard logging system of this thread, if one is installed.
fn standard_logging() -> Option<Rc<dyn StandardLogging>> {
    STANDARD_LOGGING.with(|current| current.borrow().clone())
}

/// The current time, as `base::Time::Now()`.
fn now() -> Time {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros();
    Time::UNIX_EPOCH + TimeDelta::from_micros(i64::try_from(micros).unwrap_or(i64::MAX))
}

/// `PA_LOG(severity)`. Writes a message with `write!` format arguments.
/// The message is logged when the statement ends, as with the C++ macro, and
/// the file and line are those of the macro call.
#[macro_export]
macro_rules! pa_log {
    ($severity:ident, $($arg:tt)*) => {{
        use ::std::fmt::Write as _;
        let mut message = $crate::logging::ScopedLogMessage::new(
            file!(),
            line!() as i32,
            $crate::logging::LogSeverity::$severity,
        );
        let _ = write!(message.stream(), $($arg)*);
    }};
}

/// `ash::multidevice::ScopedDisableLoggingForTesting`. While one exists in a
/// thread, log messages of that thread are not added to the buffer. The flag is
/// set again to true when it is dropped, as in C++.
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

/// `ash::multidevice::ScopedLogMessage`. Collects the message in `stream`, and
/// logs it when dropped.
pub struct ScopedLogMessage {
    file: &'static str,
    line: i32,
    severity: LogSeverity,
    stream: String,
}

impl ScopedLogMessage {
    /// The constructor.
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
    /// The destructor. Adds the message to the buffer, and writes it to the
    /// standard logging system unless it is verbose and the verbose level of the
    /// file is 0 or less.
    fn drop(&mut self) {
        if !LOGGING_ENABLED.with(Cell::get) {
            return;
        }
        let string_from_stream = self.stream.as_str();
        LogBuffer::get_instance().add_log_message(&LogMessage::new(
            string_from_stream,
            now(),
            self.file,
            self.line,
            self.severity,
        ));
        let Some(standard) = standard_logging() else {
            return;
        };
        // Don't emit VERBOSE-level logging to the standard logging system unless
        // verbose logging is enabled for the source file.
        if self.severity <= LogSeverity::Verbose && standard.vlog_level(self.file) <= 0 {
            return;
        }
        standard.emit(self.severity, self.file, self.line, string_from_stream);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG1: &str = "Mahogony destined to make a sturdy table";
    const LOG2: &str = "Construction grade cedar";
    const LOG3: &str = "Pine infested by hungry beetles";
    const LOG4: &str = "Unremarkable maple";

    /// Records the standard log messages of the thread. Verbose level 0.
    #[derive(Default)]
    struct RecordingLogging {
        messages: RefCell<Vec<String>>,
    }

    impl StandardLogging for RecordingLogging {
        fn vlog_level(&self, _file: &str) -> i32 {
            0
        }

        fn emit(&self, _severity: LogSeverity, _file: &str, _line: i32, message: &str) {
            self.messages.borrow_mut().push(message.to_string());
        }
    }

    /// Sets up a clean buffer and a recording standard logger for one test.
    fn setup() -> Rc<RecordingLogging> {
        LogBuffer::get_instance().clear();
        let recording = Rc::new(RecordingLogging::default());
        let as_dyn: Rc<dyn StandardLogging> = recording.clone();
        set_standard_logging(Some(as_dyn));
        recording
    }

    #[test]
    fn logs_saved_to_buffer() {
        let _recording = setup();
        let base_line_number = line!();
        pa_log!(Info, "{}", LOG1);
        pa_log!(Warning, "{}", LOG2);
        pa_log!(Error, "{}", LOG3);
        pa_log!(Verbose, "{}", LOG3);
        let logs = LogBuffer::get_instance().logs();
        assert_eq!(logs.len(), 4);
        let log_message1 = &logs[0];
        assert_eq!(LOG1, log_message1.text);
        assert_eq!(file!(), log_message1.file);
        assert_eq!(base_line_number as i32 + 1, log_message1.line);
        assert_eq!(LogSeverity::Info, log_message1.severity);
        let log_message2 = &logs[1];
        assert_eq!(LOG2, log_message2.text);
        assert_eq!(file!(), log_message2.file);
        assert_eq!(base_line_number as i32 + 2, log_message2.line);
        assert_eq!(LogSeverity::Warning, log_message2.severity);
        let log_message3 = &logs[2];
        assert_eq!(LOG3, log_message3.text);
        assert_eq!(file!(), log_message3.file);
        assert_eq!(base_line_number as i32 + 3, log_message3.line);
        assert_eq!(LogSeverity::Error, log_message3.severity);
        let log_message4 = &logs[3];
        assert_eq!(LOG3, log_message4.text);
        assert_eq!(file!(), log_message4.file);
        assert_eq!(base_line_number as i32 + 4, log_message4.line);
        assert_eq!(LogSeverity::Verbose, log_message4.severity);
    }

    #[test]
    fn log_when_buffer_is_full() {
        let _recording = setup();
        let log_buffer = LogBuffer::get_instance();
        assert_eq!(0, log_buffer.logs().len());
        for i in 0..log_buffer.max_buffer_size() {
            pa_log!(Info, "log {}", i);
        }
        assert_eq!(log_buffer.max_buffer_size(), log_buffer.logs().len());
        pa_log!(Info, "{}", LOG1);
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

    #[test]
    fn standard_logs_created() {
        let recording = setup();
        pa_log!(Info, "{}", LOG1);
        pa_log!(Warning, "{}", LOG2);
        pa_log!(Error, "{}", LOG3);
        pa_log!(Verbose, "{}", LOG4);
        let messages = recording.messages.borrow();
        assert_eq!(3, messages.len());
        assert!(messages[0].contains(LOG1));
        assert!(messages[1].contains(LOG2));
        assert!(messages[2].contains(LOG3));
    }

    #[test]
    fn disabled_logging_adds_no_messages() {
        let _recording = setup();
        {
            let _disabled = ScopedDisableLoggingForTesting::new();
            pa_log!(Info, "{}", LOG1);
        }
        pa_log!(Info, "{}", LOG2);
        let logs = LogBuffer::get_instance().logs();
        assert_eq!(1, logs.len());
        assert_eq!(LOG2, logs[0].text);
    }
}
