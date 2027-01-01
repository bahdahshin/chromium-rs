// Copyright 2015 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/console_message.h` and `.cc`.

use chromium_mojom::third_party::blink::public::mojom::devtools::console_message::{
    ConsoleMessageLevel, ConsoleMessageSource,
};
use url_s2::gurl::GURL;

/// `logging::LogSeverity` from `base/logging/log_severity.h`.
pub type LogSeverity = i32;

/// `logging::LOGGING_VERBOSE`.
pub const LOGGING_VERBOSE: LogSeverity = -1;
/// `logging::LOGGING_INFO`.
pub const LOGGING_INFO: LogSeverity = 0;
/// `logging::LOGGING_WARNING`.
pub const LOGGING_WARNING: LogSeverity = 1;
/// `logging::LOGGING_ERROR`.
pub const LOGGING_ERROR: LogSeverity = 2;

/// `content::MessageSourceToString`: the name of a message source, for logs.
pub fn message_source_to_string(source: ConsoleMessageSource) -> &'static str {
    match source {
        ConsoleMessageSource::kXml => "XML",
        ConsoleMessageSource::kJavaScript => "JS",
        ConsoleMessageSource::kNetwork => "Network",
        ConsoleMessageSource::kConsoleApi => "ConsoleAPI",
        ConsoleMessageSource::kStorage => "Storage",
        ConsoleMessageSource::kRendering => "Rendering",
        ConsoleMessageSource::kSecurity => "Security",
        ConsoleMessageSource::kOther => "Other",
        ConsoleMessageSource::kDeprecation => "Deprecation",
        ConsoleMessageSource::kWorker => "Worker",
        ConsoleMessageSource::kViolation => "Violation",
        ConsoleMessageSource::kIntervention => "Intervention",
        ConsoleMessageSource::kRecommendation => "Recommendation",
    }
}

/// `content::ConsoleMessageLevelToLogSeverity`.
pub fn console_message_level_to_log_severity(level: ConsoleMessageLevel) -> LogSeverity {
    match level {
        ConsoleMessageLevel::kVerbose => LOGGING_VERBOSE,
        ConsoleMessageLevel::kInfo => LOGGING_INFO,
        ConsoleMessageLevel::kWarning => LOGGING_WARNING,
        ConsoleMessageLevel::kError => LOGGING_ERROR,
    }
}

/// `content::ConsoleMessage`: a message that has been added to the console.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsoleMessage {
    /// The type of source this came from.
    pub source: ConsoleMessageSource,
    /// The severity of the console message.
    pub message_level: ConsoleMessageLevel,
    /// The message that was logged. UTF-16 code units, which may be unpaired
    /// surrogates, as `std::u16string` may hold them.
    pub message: Vec<u16>,
    /// The line in the script file that the log was emitted at.
    pub line_number: i32,
    /// The URL that emitted the log.
    pub source_url: GURL,
}

impl ConsoleMessage {
    /// `ConsoleMessage::ConsoleMessage`.
    pub fn new(
        source: ConsoleMessageSource,
        message_level: ConsoleMessageLevel,
        message: Vec<u16>,
        line_number: i32,
        source_url: GURL,
    ) -> Self {
        ConsoleMessage {
            source,
            message_level,
            message,
            line_number,
            source_url,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_names_match_the_cpp_strings() {
        assert_eq!(message_source_to_string(ConsoleMessageSource::kXml), "XML");
        assert_eq!(
            message_source_to_string(ConsoleMessageSource::kJavaScript),
            "JS"
        );
        assert_eq!(
            message_source_to_string(ConsoleMessageSource::kConsoleApi),
            "ConsoleAPI"
        );
        assert_eq!(
            message_source_to_string(ConsoleMessageSource::kDeprecation),
            "Deprecation"
        );
        assert_eq!(
            message_source_to_string(ConsoleMessageSource::kRecommendation),
            "Recommendation"
        );
    }

    #[test]
    fn levels_map_to_log_severities() {
        assert_eq!(
            console_message_level_to_log_severity(ConsoleMessageLevel::kVerbose),
            -1
        );
        assert_eq!(
            console_message_level_to_log_severity(ConsoleMessageLevel::kInfo),
            0
        );
        assert_eq!(
            console_message_level_to_log_severity(ConsoleMessageLevel::kWarning),
            1
        );
        assert_eq!(
            console_message_level_to_log_severity(ConsoleMessageLevel::kError),
            2
        );
    }

    #[test]
    fn message_keeps_its_fields() {
        let message = ConsoleMessage::new(
            ConsoleMessageSource::kNetwork,
            ConsoleMessageLevel::kError,
            vec![0x0041, 0xD800],
            12,
            GURL::default(),
        );
        assert_eq!(message.message, vec![0x0041, 0xD800]);
        assert_eq!(message.line_number, 12);
    }
}
