// Copyright 2025 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/app_mode/kiosk_app_level_logs_saver.{h,cc}`.
//!
//! Formats the console messages of the kiosk app and passes them to a logger,
//! up to a limit of [`MAXIMUM_LOG_ENTRIES_TO_BE_SAVED`] entries. Messages are
//! UTF-16 text, as in C++, so they are `Vec<u16>`.
//!
//! The C++ default logger writes to the system log (`SYSLOG`). Logging is not
//! ported, so [`KioskAppLevelLogsSaver::new`] uses a logger that drops the
//! messages. The level that C++ picks for each severity is given by
//! [`syslog_level_for`].

use chromium_mojom::third_party::blink::public::mojom::devtools::console_message::ConsoleMessageLevel;

/// `kMaximumLogEntriesToBeSaved`: the logs after this many are discarded.
pub const MAXIMUM_LOG_ENTRIES_TO_BE_SAVED: usize = 3000;

/// The logger of the saver: it gets the formatted message and its severity.
pub type LoggerCallback = Box<dyn Fn(&[u16], ConsoleMessageLevel)>;

/// The level of the system log that C++ `SaveLogAccordingToSeverity` uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyslogLevel {
    Error,
    Warning,
    Info,
}

/// `SaveLogAccordingToSeverity`: the system log level for `severity`. Verbose
/// messages and unknown severities are at the info level.
pub fn syslog_level_for(severity: ConsoleMessageLevel) -> SyslogLevel {
    match severity {
        ConsoleMessageLevel::kError => SyslogLevel::Error,
        ConsoleMessageLevel::kWarning => SyslogLevel::Warning,
        ConsoleMessageLevel::kVerbose | ConsoleMessageLevel::kInfo => SyslogLevel::Info,
    }
}

/// `base::ReplaceStringPlaceholders` (not strict), for UTF-16 text, with the
/// rules of the UTF-8 version: `$1` to `$9` give the value or nothing, a run of
/// `n` dollar signs gives `n - 1`, and `$` followed by another character, or at
/// the end, gives nothing. Each value is copied as it is.
fn replace_string_placeholders(template: &[u16], subst: &[&[u16]]) -> Vec<u16> {
    const DOLLAR: u16 = b'$' as u16;
    let mut out = Vec::with_capacity(template.len());
    let mut chars = template.iter().copied().peekable();
    while let Some(c) = chars.next() {
        if c != DOLLAR {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some(DOLLAR) => {
                out.push(DOLLAR);
                while chars.next_if_eq(&DOLLAR).is_some() {
                    out.push(DOLLAR);
                }
            }
            Some(digit @ 0x31..=0x39) => {
                let index = usize::from(digit - 0x31);
                if let Some(value) = subst.get(index) {
                    out.extend_from_slice(value);
                }
            }
            _ => {}
        }
    }
    out
}

/// `l10n_util::FormatString` for the formats of this file.
fn format_string(format: &str, replacements: &[&[u16]]) -> Vec<u16> {
    let format: Vec<u16> = format.encode_utf16().collect();
    replace_string_placeholders(&format, replacements)
}

/// One console message of the kiosk app.
#[derive(Clone, Debug, PartialEq)]
pub struct KioskLogMessage {
    /// `message_`.
    message: Vec<u16>,
    /// `severity_`.
    severity: ConsoleMessageLevel,
    /// `line_no_`: set only with the location.
    line_no: Option<i32>,
    /// `source_`: set only with the location.
    source: Option<Vec<u16>>,
    /// `untrusted_stack_trace_`.
    untrusted_stack_trace: Option<Vec<u16>>,
}

impl KioskLogMessage {
    /// `KioskLogMessage(message, severity)`: a message with no location.
    pub fn new(message: Vec<u16>, severity: ConsoleMessageLevel) -> Self {
        Self {
            message,
            severity,
            line_no: None,
            source: None,
            untrusted_stack_trace: None,
        }
    }

    /// `KioskLogMessage(message, severity, line_no, source,
    /// untrusted_stack_trace)`.
    pub fn with_location(
        message: Vec<u16>,
        severity: ConsoleMessageLevel,
        line_no: i32,
        source: Vec<u16>,
        untrusted_stack_trace: Option<Vec<u16>>,
    ) -> Self {
        Self {
            message,
            severity,
            line_no: Some(line_no),
            source: Some(source),
            untrusted_stack_trace,
        }
    }

    /// `message()`.
    pub fn message(&self) -> &[u16] {
        &self.message
    }

    /// `severity()`.
    pub fn severity(&self) -> ConsoleMessageLevel {
        self.severity
    }

    /// `line_no()`.
    pub fn line_no(&self) -> Option<i32> {
        self.line_no
    }

    /// `source()`.
    pub fn source(&self) -> Option<&[u16]> {
        self.source.as_deref()
    }

    /// `untrusted_stack_trace()`.
    pub fn untrusted_stack_trace(&self) -> Option<&[u16]> {
        self.untrusted_stack_trace.as_deref()
    }
}

/// `FormatLogMessage`: the message with its location, and its stack trace.
fn format_log_message(log: &KioskLogMessage) -> Vec<u16> {
    let formatted_message = match (log.source(), log.line_no()) {
        (Some(source), Some(line_no)) => {
            let line: Vec<u16> = line_no.to_string().encode_utf16().collect();
            format_string("$1:$2 \"$3\"", &[source, &line, log.message()])
        }
        _ => log.message().to_vec(),
    };
    match log.untrusted_stack_trace() {
        None => formatted_message,
        Some(stack_trace) => {
            format_string("$1\nstack_trace: $2", &[&formatted_message, stack_trace])
        }
    }
}

/// Passes the console messages of the kiosk app to a logger.
pub struct KioskAppLevelLogsSaver {
    /// `total_logs_saved_`: never more than [`MAXIMUM_LOG_ENTRIES_TO_BE_SAVED`].
    total_logs_saved: usize,
    /// `logger_callback_`.
    logger_callback: LoggerCallback,
}

impl Default for KioskAppLevelLogsSaver {
    fn default() -> Self {
        Self::new()
    }
}

impl KioskAppLevelLogsSaver {
    /// `KioskAppLevelLogsSaver()`: the default logger drops the messages, since
    /// the system log is not ported.
    pub fn new() -> Self {
        Self::with_logger(Box::new(|_message, _severity| {}))
    }

    /// `KioskAppLevelLogsSaver(logger)`: the constructor for tests.
    pub fn with_logger(logger_callback: LoggerCallback) -> Self {
        Self {
            total_logs_saved: 0,
            logger_callback,
        }
    }

    /// `SaveLog(log)`: formats `log` and passes it to the logger. After the
    /// maximum number of entries, the logs are discarded.
    pub fn save_log(&mut self, log: &KioskLogMessage) {
        if self.total_logs_saved >= MAXIMUM_LOG_ENTRIES_TO_BE_SAVED {
            return;
        }
        self.total_logs_saved += 1;
        (self.logger_callback)(&format_log_message(log), log.severity());
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    /// The maximum number of entries of the C++ test, which is the same.
    const MAX_LOG_ENTRIES_ALLOWED: usize = 3000;
    const DEFAULT_LINE_NUMBER: i32 = 100;
    const DEFAULT_MESSAGE: &str = "This is a log from the extension console.";
    const DEFAULT_SOURCE: &str =
        "chrome-extension://efdahhfldoeikfglgolhibmdidbnpneo/background.js";
    const DEFAULT_STACK_TRACE: &str = "method1\nmethod2\nmethod3";
    const DEFAULT_FORMATTED_MESSAGE: &str =
        "chrome-extension://efdahhfldoeikfglgolhibmdidbnpneo/background.js:100 \
         \"This is a log from the extension console.\"";
    const DEFAULT_FORMATTED_MESSAGE_WITH_STACK_TRACE: &str =
        "chrome-extension://efdahhfldoeikfglgolhibmdidbnpneo/background.js:100 \
         \"This is a log from the extension console.\"\nstack_trace: \
         method1\nmethod2\nmethod3";

    fn u16s(text: &str) -> Vec<u16> {
        text.encode_utf16().collect()
    }

    /// The test fixture: a saver whose logger counts the messages and keeps the
    /// last one.
    struct Fixture {
        saver: KioskAppLevelLogsSaver,
        total_logs_saved: Rc<RefCell<usize>>,
        last_saved_log: Rc<RefCell<Vec<u16>>>,
    }

    impl Fixture {
        fn new() -> Self {
            let total_logs_saved = Rc::new(RefCell::new(0usize));
            let last_saved_log = Rc::new(RefCell::new(Vec::new()));
            let (total, last) = (Rc::clone(&total_logs_saved), Rc::clone(&last_saved_log));
            let saver = KioskAppLevelLogsSaver::with_logger(Box::new(move |log, _severity| {
                *total.borrow_mut() += 1;
                *last.borrow_mut() = log.to_vec();
            }));
            Self {
                saver,
                total_logs_saved,
                last_saved_log,
            }
        }

        fn total_logs_saved(&self) -> usize {
            *self.total_logs_saved.borrow()
        }

        fn last_saved_log(&self) -> Vec<u16> {
            self.last_saved_log.borrow().clone()
        }
    }

    #[test]
    fn should_not_save_log_after_maximum_limit() {
        let mut fixture = Fixture::new();
        let log = KioskLogMessage::with_location(
            u16s(DEFAULT_MESSAGE),
            ConsoleMessageLevel::kInfo,
            DEFAULT_LINE_NUMBER,
            u16s(DEFAULT_SOURCE),
            None,
        );
        assert_eq!(fixture.total_logs_saved(), 0);
        for i in 0..MAX_LOG_ENTRIES_ALLOWED {
            assert_eq!(fixture.total_logs_saved(), i);
            fixture.saver.save_log(&log);
        }
        assert_eq!(fixture.total_logs_saved(), MAX_LOG_ENTRIES_ALLOWED);
        fixture.saver.save_log(&log);
        // Total logs saved should not increase by the maximum value.
        assert_eq!(fixture.total_logs_saved(), MAX_LOG_ENTRIES_ALLOWED);
    }

    #[test]
    fn should_log_with_proper_format() {
        let mut fixture = Fixture::new();
        let log = KioskLogMessage::with_location(
            u16s(DEFAULT_MESSAGE),
            ConsoleMessageLevel::kInfo,
            DEFAULT_LINE_NUMBER,
            u16s(DEFAULT_SOURCE),
            None,
        );
        fixture.saver.save_log(&log);
        assert_eq!(fixture.last_saved_log(), u16s(DEFAULT_FORMATTED_MESSAGE));
    }

    #[test]
    fn should_log_with_stack_trace_with_proper_format() {
        let mut fixture = Fixture::new();
        let log = KioskLogMessage::with_location(
            u16s(DEFAULT_MESSAGE),
            ConsoleMessageLevel::kInfo,
            DEFAULT_LINE_NUMBER,
            u16s(DEFAULT_SOURCE),
            Some(u16s(DEFAULT_STACK_TRACE)),
        );
        fixture.saver.save_log(&log);
        assert_eq!(
            fixture.last_saved_log(),
            u16s(DEFAULT_FORMATTED_MESSAGE_WITH_STACK_TRACE)
        );
    }

    #[test]
    fn should_log_message_without_log_source() {
        let mut fixture = Fixture::new();
        let log = KioskLogMessage::new(u16s(DEFAULT_MESSAGE), ConsoleMessageLevel::kInfo);
        fixture.saver.save_log(&log);
        assert_eq!(fixture.last_saved_log(), u16s(DEFAULT_MESSAGE));
    }

    #[test]
    fn placeholders_follow_the_base_rules() {
        assert_eq!(
            replace_string_placeholders(&u16s("a$1b$$c$$$d$e$2"), &[&u16s("X")]),
            u16s("aXb$c$$d")
        );
    }

    #[test]
    fn syslog_levels_follow_the_severity() {
        assert_eq!(
            syslog_level_for(ConsoleMessageLevel::kError),
            SyslogLevel::Error
        );
        assert_eq!(
            syslog_level_for(ConsoleMessageLevel::kWarning),
            SyslogLevel::Warning
        );
        assert_eq!(
            syslog_level_for(ConsoleMessageLevel::kVerbose),
            SyslogLevel::Info
        );
        assert_eq!(
            syslog_level_for(ConsoleMessageLevel::kInfo),
            SyslogLevel::Info
        );
    }
}
