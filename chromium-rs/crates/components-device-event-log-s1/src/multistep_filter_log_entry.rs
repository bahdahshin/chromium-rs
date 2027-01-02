// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/multistep_filter/core/logging/log_entry.{h,cc}`: one
//! entry of the Multistep Filter log, and its conversion to a value for
//! Mojo and IPC.

use std::collections::BTreeMap;

use chromium_base::time::{Clock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};

use crate::device_event_log_impl::SystemClock;

/// `multistep_filter::LogEventType`: the kinds of event that the Multistep
/// Filter logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LogEventType {
    NavigationStarted,
    UrlEligibilityCheck,
    AnnotationExtractionStarted,
    AnnotationsExtracted,
    SuggestionGenerationStarted,
    NoSupportedTasks,
    NoRelevantAnnotations,
    ServerRequestSent,
    ServerResponseReceived,
    SuggestionGenerated,
    SuggestionSuppressed,
    SuggestionCleared,
    SuggestionPreserved,
    SuggestionShown,
    SuggestionAccepted,
    SuggestionApplied,
    SuggestionDismissed,
    SuggestionIgnored,
    ServerRequestFailed,
    ServerResponseMalformed,
}

/// `LogEventTypeToString`: the name that the log writes for `event_type`.
pub fn log_event_type_to_string(event_type: LogEventType) -> &'static str {
    match event_type {
        LogEventType::NavigationStarted => "NavigationStarted",
        LogEventType::UrlEligibilityCheck => "UrlEligibilityCheck",
        LogEventType::AnnotationExtractionStarted => "AnnotationExtractionStarted",
        LogEventType::AnnotationsExtracted => "AnnotationsExtracted",
        LogEventType::SuggestionGenerationStarted => "SuggestionGenerationStarted",
        LogEventType::NoSupportedTasks => "NoSupportedTasks",
        LogEventType::NoRelevantAnnotations => "NoRelevantAnnotations",
        LogEventType::ServerRequestSent => "ServerRequestSent",
        LogEventType::ServerResponseReceived => "ServerResponseReceived",
        LogEventType::SuggestionGenerated => "SuggestionGenerated",
        LogEventType::SuggestionSuppressed => "SuggestionSuppressed",
        LogEventType::SuggestionCleared => "SuggestionCleared",
        LogEventType::SuggestionPreserved => "SuggestionPreserved",
        LogEventType::SuggestionShown => "SuggestionShown",
        LogEventType::SuggestionAccepted => "SuggestionAccepted",
        LogEventType::SuggestionApplied => "SuggestionApplied",
        LogEventType::SuggestionDismissed => "SuggestionDismissed",
        LogEventType::SuggestionIgnored => "SuggestionIgnored",
        LogEventType::ServerRequestFailed => "ServerRequestFailed",
        LogEventType::ServerResponseMalformed => "ServerResponseMalformed",
    }
}

/// `multistep_filter::LogEntry`: one logged event of a navigation.
#[derive(Clone, Debug, PartialEq)]
pub struct LogEntry {
    /// The time when the logged event occurred.
    pub timestamp: Time,
    /// A unique identifier for the navigation this event belongs to.
    pub navigation_id: i64,
    /// The type of event that occurred.
    pub event_type: LogEventType,
    /// The host of the page where the event occurred.
    pub host: String,
    /// Additional key-value details associated with the event.
    pub details: Dict,
}

impl LogEntry {
    /// The C++ constructor. The time is `base::Time::Now()`.
    pub fn new(navigation_id: i64, event_type: LogEventType, host: &str) -> Self {
        Self::with_time(SystemClock.now(), navigation_id, event_type, host)
    }

    /// The private C++ constructor that takes the time. It is used for
    /// cloning.
    fn with_time(
        timestamp: Time,
        navigation_id: i64,
        event_type: LogEventType,
        host: &str,
    ) -> Self {
        Self {
            timestamp,
            navigation_id,
            event_type,
            host: host.to_owned(),
            details: BTreeMap::new(),
        }
    }

    /// `LogEntry::Clone`: a copy with the same time, navigation, type, host
    /// and details. The C++ class has no copy constructor, so the copy is made
    /// by this method.
    pub fn clone_entry(&self) -> Self {
        Self {
            timestamp: self.timestamp,
            navigation_id: self.navigation_id,
            event_type: self.event_type,
            host: self.host.clone(),
            details: self.details.clone(),
        }
    }

    /// `LogEntry::ToValue`: a dictionary with the keys `timestamp` (seconds
    /// since the Unix epoch), `navigation_id`, `event_type`, `host` and
    /// `details`.
    pub fn to_value(&self) -> Value {
        let since_epoch = self.timestamp.since_origin() - Time::UNIX_EPOCH.since_origin();
        let mut dict = Dict::new();
        dict.insert(
            "timestamp".to_owned(),
            Value::Double(TimeDelta::in_secs_f64(since_epoch)),
        );
        dict.insert(
            "navigation_id".to_owned(),
            Value::String(self.navigation_id.to_string()),
        );
        dict.insert(
            "event_type".to_owned(),
            Value::String(log_event_type_to_string(self.event_type).to_owned()),
        );
        dict.insert("host".to_owned(), Value::String(self.host.clone()));
        dict.insert("details".to_owned(), Value::Dict(self.details.clone()));
        Value::Dict(dict)
    }
}

/// A test-only constructor of an entry at a given time, which the C++ tests
/// reach by setting `timestamp` on an entry.
#[cfg(test)]
pub(crate) fn entry_at(
    timestamp: Time,
    navigation_id: i64,
    event_type: LogEventType,
    host: &str,
) -> LogEntry {
    LogEntry::with_time(timestamp, navigation_id, event_type, host)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_NAVIGATION_ID: i64 = 12345;

    #[test]
    fn all_event_types() {
        let test_cases = [
            (LogEventType::NavigationStarted, "NavigationStarted"),
            (LogEventType::UrlEligibilityCheck, "UrlEligibilityCheck"),
            (
                LogEventType::AnnotationExtractionStarted,
                "AnnotationExtractionStarted",
            ),
            (LogEventType::AnnotationsExtracted, "AnnotationsExtracted"),
            (
                LogEventType::SuggestionGenerationStarted,
                "SuggestionGenerationStarted",
            ),
            (LogEventType::NoSupportedTasks, "NoSupportedTasks"),
            (LogEventType::NoRelevantAnnotations, "NoRelevantAnnotations"),
            (LogEventType::ServerRequestSent, "ServerRequestSent"),
            (
                LogEventType::ServerResponseReceived,
                "ServerResponseReceived",
            ),
            (LogEventType::SuggestionGenerated, "SuggestionGenerated"),
            (LogEventType::SuggestionSuppressed, "SuggestionSuppressed"),
            (LogEventType::SuggestionCleared, "SuggestionCleared"),
            (LogEventType::SuggestionShown, "SuggestionShown"),
            (LogEventType::SuggestionAccepted, "SuggestionAccepted"),
            (LogEventType::SuggestionDismissed, "SuggestionDismissed"),
            (LogEventType::SuggestionIgnored, "SuggestionIgnored"),
            (LogEventType::ServerRequestFailed, "ServerRequestFailed"),
            (
                LogEventType::ServerResponseMalformed,
                "ServerResponseMalformed",
            ),
        ];
        for (event_type, expected_string) in test_cases {
            let entry = LogEntry::new(TEST_NAVIGATION_ID, event_type, "");
            let value = entry.to_value();
            let event_type_str = value.as_dict().and_then(|dict| dict.get("event_type"));
            assert_eq!(
                Some(&Value::String(expected_string.to_owned())),
                event_type_str
            );
        }
    }

    /// `SuggestionPreserved` is not in the case list of the C++ test. This
    /// checks it on its own.
    #[test]
    fn suggestion_preserved_name() {
        assert_eq!(
            "SuggestionPreserved",
            log_event_type_to_string(LogEventType::SuggestionPreserved)
        );
    }

    #[test]
    fn to_value_conversion() {
        let mut entry = LogEntry::new(
            TEST_NAVIGATION_ID,
            LogEventType::UrlEligibilityCheck,
            "example.com",
        );
        entry.timestamp = Time::UNIX_EPOCH + TimeDelta::from_millis(123_456_789);
        entry
            .details
            .insert("key".to_owned(), Value::String("value".to_owned()));
        let value = entry.clone_entry().to_value();
        let dict = value.as_dict().expect("the value is a dictionary");

        let timestamp = dict.get("timestamp").and_then(Value::as_double);
        assert_eq!(Some(123_456.789), timestamp);

        assert_eq!(
            Some(&Value::String(TEST_NAVIGATION_ID.to_string())),
            dict.get("navigation_id")
        );
        assert_eq!(
            Some(&Value::String("UrlEligibilityCheck".to_owned())),
            dict.get("event_type")
        );
        assert_eq!(
            Some(&Value::String("example.com".to_owned())),
            dict.get("host")
        );
        let details = dict.get("details").and_then(Value::as_dict);
        assert_eq!(
            Some(&Value::String("value".to_owned())),
            details.and_then(|details| details.get("key"))
        );
    }

    #[test]
    fn clone_entry_copies_time_and_details() {
        let timestamp = Time::UNIX_EPOCH + TimeDelta::from_millis(5_000);
        let mut entry = entry_at(timestamp, 7, LogEventType::SuggestionShown, "a.test");
        entry.details.insert("k".to_owned(), Value::Int(3));
        let copy = entry.clone_entry();
        assert_eq!(entry, copy);
        assert_eq!(timestamp, copy.timestamp);
    }

    #[test]
    fn navigation_id_is_written_as_a_decimal_string() {
        let entry = LogEntry::new(-42, LogEventType::NoSupportedTasks, "");
        let value = entry.to_value();
        let dict = value.as_dict().expect("the value is a dictionary");
        assert_eq!(
            Some(&Value::String("-42".to_owned())),
            dict.get("navigation_id")
        );
    }
}
