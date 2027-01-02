// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/log_console_message.{h,cc}`.

use chromium_base::feature::FeatureList;
use chromium_mojom::third_party::blink::public::mojom::devtools::console_message::ConsoleMessageLevel;
use content_public_s1::content_features::LOG_JS_CONSOLE_MESSAGES;
use content_public_s7::console_message::{console_message_level_to_log_severity, LogSeverity};

/// `logging::LOGGING_INFO`. The severity of messages from the page, which are
/// not builtin components.
pub const LOGGING_INFO: LogSeverity = content_public_s7::console_message::LOGGING_INFO;

/// The parts of the process logging that `LogConsoleMessage` reads and writes:
/// the minimum log level (`logging::GetMinLogLevel()`), the feature list
/// (`base::FeatureList`) and the `LogMessage` stream.
pub trait LogSink {
    /// `logging::GetMinLogLevel()`.
    fn min_log_level(&self) -> LogSeverity;

    /// The feature list that `base::FeatureList::IsEnabled` reads.
    fn feature_list(&self) -> &FeatureList;

    /// `logging::LogMessage(file, line, severity).stream() << text`, where the
    /// file is `"CONSOLE"`.
    fn log_message(&self, line_number: i32, severity: LogSeverity, text: &str);
}

/// `LogConsoleMessage`. Optionally logs a message from the console, depending
/// on the logging level, the incognito state and the feature
/// `LogJsConsoleMessages`.
///
/// The message and the source id are UTF-16, and are written as UTF-8 with
/// U+FFFD for unpaired surrogates, as the C++ stream operator does.
pub fn log_console_message<S: LogSink>(
    sink: &S,
    log_level: ConsoleMessageLevel,
    message: &[u16],
    line_number: i32,
    is_builtin_component: bool,
    is_off_the_record: bool,
    source_id: &[u16],
) {
    let resolved_level = if is_builtin_component {
        console_message_level_to_log_severity(log_level)
    } else {
        LOGGING_INFO
    };
    if sink.min_log_level() > resolved_level {
        return;
    }

    // Messages can be persisted, so they are not logged in incognito mode.
    // WebUI pages and other builtin components are the source code of Chrome,
    // so their messages are logged like native log messages.
    if is_off_the_record && !is_builtin_component {
        return;
    }

    if !sink.feature_list().is_enabled(&LOG_JS_CONSOLE_MESSAGES) {
        return;
    }

    let text = format!(
        "\"{}\", source: {} ({})",
        String::from_utf16_lossy(message),
        String::from_utf16_lossy(source_id),
        line_number
    );
    sink.log_message(line_number, resolved_level, &text);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// Records the messages that reach the log.
    struct Recorder {
        min_level: LogSeverity,
        features: FeatureList,
        lines: RefCell<Vec<(i32, LogSeverity, String)>>,
    }

    impl Recorder {
        fn new() -> Self {
            Self {
                min_level: content_public_s7::console_message::LOGGING_VERBOSE,
                features: FeatureList::default(),
                lines: RefCell::new(Vec::new()),
            }
        }
    }

    impl LogSink for Recorder {
        fn min_log_level(&self) -> LogSeverity {
            self.min_level
        }

        fn feature_list(&self) -> &FeatureList {
            &self.features
        }

        fn log_message(&self, line_number: i32, severity: LogSeverity, text: &str) {
            self.lines
                .borrow_mut()
                .push((line_number, severity, text.to_string()));
        }
    }

    fn utf16(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    #[test]
    fn logs_a_page_message_with_the_info_severity() {
        let recorder = Recorder::new();
        log_console_message(
            &recorder,
            ConsoleMessageLevel::kError,
            &utf16("boom"),
            12,
            false,
            false,
            &utf16("https://a.test/x.js"),
        );
        let lines = recorder.lines.borrow();
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].0, 12);
        assert_eq!(lines[0].1, LOGGING_INFO);
        assert_eq!(lines[0].2, "\"boom\", source: https://a.test/x.js (12)");
    }

    #[test]
    fn builtin_components_use_their_level_and_log_off_the_record() {
        let recorder = Recorder::new();
        log_console_message(
            &recorder,
            ConsoleMessageLevel::kWarning,
            &utf16("w"),
            3,
            true,
            true,
            &utf16("chrome://x"),
        );
        let lines = recorder.lines.borrow();
        assert_eq!(lines.len(), 1);
        assert_eq!(
            lines[0].1,
            content_public_s7::console_message::LOGGING_WARNING
        );
    }

    #[test]
    fn page_messages_off_the_record_are_not_logged() {
        let recorder = Recorder::new();
        log_console_message(
            &recorder,
            ConsoleMessageLevel::kInfo,
            &utf16("hidden"),
            1,
            false,
            true,
            &utf16("s"),
        );
        assert!(recorder.lines.borrow().is_empty());
    }

    #[test]
    fn messages_below_the_minimum_level_are_not_logged() {
        let mut recorder = Recorder::new();
        recorder.min_level = LOGGING_INFO + 1;
        log_console_message(
            &recorder,
            ConsoleMessageLevel::kInfo,
            &utf16("quiet"),
            1,
            true,
            false,
            &utf16("s"),
        );
        assert!(recorder.lines.borrow().is_empty());
    }

    #[test]
    fn nothing_is_logged_when_the_feature_is_disabled() {
        let mut recorder = Recorder::new();
        recorder
            .features
            .set_enabled(&LOG_JS_CONSOLE_MESSAGES, false);
        log_console_message(
            &recorder,
            ConsoleMessageLevel::kInfo,
            &utf16("off"),
            1,
            false,
            false,
            &utf16("s"),
        );
        assert!(recorder.lines.borrow().is_empty());
    }

    #[test]
    fn invalid_utf16_is_written_with_replacement_characters() {
        let recorder = Recorder::new();
        log_console_message(
            &recorder,
            ConsoleMessageLevel::kInfo,
            &[0x61, 0xD800, 0x62],
            1,
            false,
            false,
            &utf16("s"),
        );
        assert_eq!(
            recorder.lines.borrow()[0].2,
            "\"a\u{FFFD}b\", source: s (1)"
        );
    }
}
