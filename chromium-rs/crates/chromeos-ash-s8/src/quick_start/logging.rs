// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/quick_start/logging.h` and `.cc`.
//!
//! [`qs_log!`] is `QS_LOG`. A message goes to the standard logging system of the
//! thread, which the caller installs with `set_standard_logging`, when it is not
//! verbose, or when the verbose level of the file is above 0, or when the
//! command line has `--quick-start-verbose-logging`.
//!
//! `base::CommandLine::ForCurrentProcess()` is one command line per thread here,
//! see [`set_command_line_for_current_process`].

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s1::logging::{LogSeverity, StandardLogging};
use chromium_base::command_line::CommandLine;

/// The switch that forces the verbose logs of Quick Start to be emitted.
const VERBOSE_LOGGING_SWITCH: &str = "quick-start-verbose-logging";

thread_local! {
    /// `base::CommandLine::ForCurrentProcess()`, for this thread.
    static COMMAND_LINE: RefCell<CommandLine> = RefCell::new(CommandLine::from_argv(std::iter::empty()));
}

/// Replaces the command line of this thread. Returns the previous one.
pub fn set_command_line_for_current_process(command_line: CommandLine) -> CommandLine {
    COMMAND_LINE.with(|current| std::mem::replace(&mut *current.borrow_mut(), command_line))
}

/// Calls `f` with the command line of this thread.
pub fn with_command_line_for_current_process<R>(f: impl FnOnce(&CommandLine) -> R) -> R {
    COMMAND_LINE.with(|current| f(&current.borrow()))
}

/// The standard logging system of this thread, if one is installed.
fn installed_standard_logging() -> Option<Rc<dyn StandardLogging>> {
    crate::base_log::installed()
}

/// `ScopedLogMessage`. It collects a message, and writes it to the standard logging
/// system when it is dropped, if the rules above allow it.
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

    /// The stream of the message.
    pub fn stream(&mut self) -> &mut String {
        &mut self.stream
    }

    fn should_emit_to_standard_log(&self) -> bool {
        // Emit when the severity is INFO or more, when the verbose level of the
        // file is at least 1, or when the verbose logging switch is set.
        self.severity > LogSeverity::Verbose
            || installed_standard_logging()
                .is_some_and(|standard| standard.vlog_level(self.file) > 0)
            || with_command_line_for_current_process(|command_line| {
                command_line.has_switch(VERBOSE_LOGGING_SWITCH)
            })
    }
}

impl Drop for ScopedLogMessage {
    fn drop(&mut self) {
        if self.should_emit_to_standard_log() {
            if let Some(standard) = installed_standard_logging() {
                standard.emit(self.severity, self.file, self.line, &self.stream);
            }
        }
    }
}

/// `QS_LOG(severity) << ...`. The message is written when the statement ends.
#[macro_export]
macro_rules! qs_log {
    ($severity:ident, $($arg:tt)*) => {{
        use ::std::fmt::Write as _;
        let mut message = $crate::quick_start::logging::ScopedLogMessage::new(
            file!(),
            line!() as i32,
            chromeos_ash_s1::logging::LogSeverity::$severity,
        );
        let _ = write!(message.stream(), $($arg)*);
    }};
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use chromeos_ash_s1::logging::{set_standard_logging, StandardLogging};

    use super::*;

    const LOG1: &str = "Mahogony destined to make a sturdy table";
    const LOG2: &str = "Construction grade cedar";
    const LOG3: &str = "Pine infested by hungry beetles";
    const LOG4: &str = "Unremarkable maple";

    /// Records the standard log messages of the thread. The verbose level is 0.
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

    /// Installs a recording standard logger for this test thread.
    fn setup() -> Rc<RecordingLogging> {
        let recording = Rc::new(RecordingLogging::default());
        let as_dyn: Rc<dyn StandardLogging> = recording.clone();
        set_standard_logging(Some(as_dyn));
        recording
    }

    #[test]
    fn non_verbose_standard_logs_created() {
        let recording = setup();
        qs_log!(Info, "{}", LOG1);
        qs_log!(Warning, "{}", LOG2);
        qs_log!(Error, "{}", LOG3);
        qs_log!(Verbose, "{}", LOG4);
        let messages = recording.messages.borrow();
        assert_eq!(3, messages.len());
        assert!(messages[0].contains(LOG1));
        assert!(messages[1].contains(LOG2));
        assert!(messages[2].contains(LOG3));
    }

    #[test]
    fn verbose_standard_logs_created_with_flag_enabled() {
        let recording = setup();
        set_command_line_for_current_process(CommandLine::from_argv([
            "",
            "--quick-start-verbose-logging",
        ]));
        qs_log!(Info, "{}", LOG1);
        qs_log!(Warning, "{}", LOG2);
        qs_log!(Error, "{}", LOG3);
        qs_log!(Verbose, "{}", LOG4);
        let messages = recording.messages.borrow();
        assert_eq!(4, messages.len());
        assert!(messages[0].contains(LOG1));
        assert!(messages[1].contains(LOG2));
        assert!(messages[2].contains(LOG3));
        assert!(messages[3].contains(LOG4));
        drop(messages);
        set_command_line_for_current_process(CommandLine::from_argv(std::iter::empty()));
    }
}
