// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/omnibox/common/logger.{h,cc}`.
//!
//! The logger keeps the recent debug messages of the omnibox, and passes each
//! message to its observers. The C++ singleton is one object per thread here,
//! as the tests run on several threads. `DVLOG` in the message builder is not
//! ported, and neither is the sequence check.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::observers::ObserverList;
use chromium_base::strings::base64_encode;
use chromium_base::time::{Clock, Time};
use components_omnibox_s1::omnibox_features::OMNIBOX_DEBUG_LOGS;
use url_s2::gurl::GURL;

use crate::clock::SystemClock;
use crate::features;

/// The number of recent messages that are kept.
const MAX_RECENT_LOG_MESSAGES: usize = 700;

/// `Logger::Observer`.
pub trait Observer {
    /// Called for every message, and for the recent messages when an observer
    /// is added.
    #[allow(clippy::too_many_arguments)]
    fn on_log_message_added(
        &self,
        event_time: Time,
        tag: &str,
        source_file: &str,
        source_line: u32,
        message: &str,
        proto_type: Option<&str>,
        proto_base64: Option<&str>,
    );
}

/// The part of `google::protobuf::MessageLite` that the logger uses. A
/// generated message of this port implements it.
pub trait MessageLite {
    /// `GetTypeName()`: the full name of the message type.
    fn type_name(&self) -> String;

    /// `SerializeAsString()`.
    fn serialize_as_string(&self) -> Vec<u8>;
}

/// One stored message.
#[derive(Clone, Debug)]
struct LogMessage {
    event_time: Time,
    tag: String,
    source_file: String,
    source_line: u32,
    message: String,
    proto_type: Option<String>,
    proto_base64: Option<String>,
}

/// `omnibox::Logger`.
pub struct Logger {
    /// The most recent messages. Only kept when logging is enabled.
    recent_log_messages: RefCell<VecDeque<LogMessage>>,
    observers: ObserverList<dyn Observer>,
    logging_enabled: bool,
}

thread_local! {
    static INSTANCE: Rc<Logger> = Logger::new();
}

impl Logger {
    /// `Logger::GetInstance()`: the logger of this thread.
    pub fn get_instance() -> Rc<Logger> {
        INSTANCE.with(Rc::clone)
    }

    /// `Logger::Logger()`. Logging is enabled by the `OmniboxDebugLogs` feature
    /// of the current feature list.
    pub fn new() -> Rc<Self> {
        let logging_enabled = features::current().is_enabled(&OMNIBOX_DEBUG_LOGS);
        let recent = if logging_enabled {
            VecDeque::with_capacity(MAX_RECENT_LOG_MESSAGES)
        } else {
            VecDeque::new()
        };
        Rc::new(Self {
            recent_log_messages: RefCell::new(recent),
            observers: ObserverList::default(),
            logging_enabled,
        })
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }

    /// `AddObserver`. When logging is enabled, the recent messages are sent to
    /// every observer, as the C++ does.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
        if self.logging_enabled {
            let recent: Vec<LogMessage> =
                self.recent_log_messages.borrow().iter().cloned().collect();
            for message in &recent {
                self.notify(message);
            }
        }
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// `OnLogMessageAdded`: stores the message when logging is enabled, and
    /// passes it to the observers.
    #[allow(clippy::too_many_arguments)]
    pub fn on_log_message_added(
        &self,
        event_time: Time,
        tag: String,
        source_file: String,
        source_line: u32,
        message: String,
        proto_type: Option<String>,
        proto_base64: Option<String>,
    ) {
        let entry = LogMessage {
            event_time,
            tag,
            source_file,
            source_line,
            message,
            proto_type,
            proto_base64,
        };
        if self.logging_enabled {
            // The observers get the stored copy, so the store is not borrowed
            // while they run.
            let stored = {
                let mut recent = self.recent_log_messages.borrow_mut();
                recent.push_back(entry);
                if recent.len() > MAX_RECENT_LOG_MESSAGES {
                    recent.pop_front();
                }
                recent.back().cloned()
            };
            if let Some(stored) = stored {
                self.notify(&stored);
            }
        } else {
            self.notify(&entry);
        }
    }

    /// `ShouldEnableDebugLogs`: whether debug messages are worth creating.
    pub fn should_enable_debug_logs(&self) -> bool {
        !self.observers.is_empty() || self.logging_enabled
    }

    fn notify(&self, message: &LogMessage) {
        self.observers.notify(|observer| {
            observer.on_log_message_added(
                message.event_time,
                &message.tag,
                &message.source_file,
                message.source_line,
                &message.message,
                message.proto_type.as_deref(),
                message.proto_base64.as_deref(),
            );
        });
    }
}

/// A value that the message builder can stream, as the `operator<<` overloads
/// of `Logger::LogMessageBuilder` accept.
pub trait LogOperand {
    /// The text of the value.
    fn to_log_text(self) -> String;
}

impl LogOperand for &str {
    fn to_log_text(self) -> String {
        self.to_owned()
    }
}

impl LogOperand for String {
    fn to_log_text(self) -> String {
        self
    }
}

impl LogOperand for i32 {
    fn to_log_text(self) -> String {
        self.to_string()
    }
}

impl LogOperand for usize {
    fn to_log_text(self) -> String {
        self.to_string()
    }
}

impl LogOperand for &GURL {
    fn to_log_text(self) -> String {
        // The spec of a canonical URL is ASCII.
        String::from_utf8_lossy(self.spec()).into_owned()
    }
}

/// `Logger::LogMessageBuilder`. The message is sent to the logger when the
/// builder is dropped.
pub struct LogMessageBuilder {
    tag: String,
    source_file: String,
    source_line: u32,
    messages: Vec<String>,
    proto_type: Option<String>,
    proto_base64: Option<String>,
    logger: Rc<Logger>,
}

impl LogMessageBuilder {
    /// `LogMessageBuilder(tag, source_file, source_line, logger)`.
    pub fn new(tag: &str, source_file: &str, source_line: u32, logger: Rc<Logger>) -> Self {
        Self {
            tag: tag.to_owned(),
            source_file: source_file.to_owned(),
            source_line,
            messages: Vec::new(),
            proto_type: None,
            proto_base64: None,
            logger,
        }
    }

    /// `operator<<`. Returns the builder, so that calls can be chained.
    pub fn stream(&mut self, value: impl LogOperand) -> &mut Self {
        self.messages.push(value.to_log_text());
        self
    }

    /// `WithProto`. `type_name` replaces the type name that the message reports
    /// when it is `Some`. The message is stored base64 encoded.
    pub fn with_proto(&mut self, proto: &impl MessageLite, type_name: Option<&str>) -> &mut Self {
        self.proto_type = Some(match type_name {
            Some(name) => name.to_owned(),
            None => proto.type_name(),
        });
        self.proto_base64 = Some(base64_encode(&proto.serialize_as_string()));
        self
    }
}

impl Drop for LogMessageBuilder {
    fn drop(&mut self) {
        let message = self.messages.concat();
        self.logger.on_log_message_added(
            SystemClock.now(),
            std::mem::take(&mut self.tag),
            std::mem::take(&mut self.source_file),
            self.source_line,
            message,
            self.proto_type.take(),
            self.proto_base64.take(),
        );
    }
}

/// `OMNIBOX_LOG(tag)`: a builder for a message from this line.
#[macro_export]
macro_rules! omnibox_log {
    ($tag:expr) => {
        $crate::logger::LogMessageBuilder::new(
            $tag,
            file!(),
            line!(),
            $crate::logger::Logger::get_instance(),
        )
    };
}

/// `OMNIBOX_LOG_WITH_PROTO(tag, proto)`: a builder for a message from this
/// line, with the proto. The type name is the one the proto reports.
/// `OMNIBOX_LOG_WITH_PROTO(tag, proto, type_name)` replaces the type name.
#[macro_export]
macro_rules! omnibox_log_with_proto {
    ($tag:expr, $proto:expr) => {{
        let mut builder = $crate::omnibox_log!($tag);
        builder.with_proto(&$proto, None);
        builder
    }};
    ($tag:expr, $proto:expr, $type_name:expr) => {{
        let mut builder = $crate::omnibox_log!($tag);
        builder.with_proto(&$proto, Some($type_name));
        builder
    }};
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeDelta;

    /// A stand-in for `lens::ClientToAimMessage`. The generated class is not
    /// in the source tree, so the stand-in reports the same full name.
    #[derive(Default)]
    struct ClientToAimMessage;

    impl MessageLite for ClientToAimMessage {
        fn type_name(&self) -> String {
            "lens.ClientToAimMessage".to_owned()
        }

        fn serialize_as_string(&self) -> Vec<u8> {
            // An empty payload, with the field open_threads_view set and
            // empty, as the test sets it.
            vec![0x0a, 0x00]
        }
    }

    /// `MockLoggerObserver`: records each message it gets.
    #[derive(Default)]
    struct RecordingObserver {
        messages: RefCell<Vec<Recorded>>,
    }

    #[derive(Debug, PartialEq)]
    struct Recorded {
        tag: String,
        message: String,
        proto_type: Option<String>,
        proto_base64: Option<String>,
    }

    impl Observer for RecordingObserver {
        fn on_log_message_added(
            &self,
            _event_time: Time,
            tag: &str,
            _source_file: &str,
            _source_line: u32,
            message: &str,
            proto_type: Option<&str>,
            proto_base64: Option<&str>,
        ) {
            self.messages.borrow_mut().push(Recorded {
                tag: tag.to_owned(),
                message: message.to_owned(),
                proto_type: proto_type.map(str::to_owned),
                proto_base64: proto_base64.map(str::to_owned),
            });
        }
    }

    fn observer() -> Rc<RecordingObserver> {
        Rc::new(RecordingObserver::default())
    }

    fn as_dyn(observer: &Rc<RecordingObserver>) -> Rc<dyn Observer> {
        observer.clone()
    }

    #[test]
    fn log_message_with_proto() {
        let logger = Logger::new();
        let observer = observer();
        logger.add_observer(&as_dyn(&observer));

        logger.on_log_message_added(
            SystemClock.now(),
            "TestTag".to_owned(),
            "test_file.cc".to_owned(),
            123,
            "Test message".to_owned(),
            Some("lens.chrome.ClientToAimMessage".to_owned()),
            Some("base64data".to_owned()),
        );

        assert_eq!(
            *observer.messages.borrow(),
            vec![Recorded {
                tag: "TestTag".to_owned(),
                message: "Test message".to_owned(),
                proto_type: Some("lens.chrome.ClientToAimMessage".to_owned()),
                proto_base64: Some("base64data".to_owned()),
            }]
        );
        logger.remove_observer(&as_dyn(&observer));
    }

    #[test]
    fn log_message_builder_with_proto() {
        let logger = Logger::new();
        let observer = observer();
        logger.add_observer(&as_dyn(&observer));

        let proto = ClientToAimMessage;
        let type_name = "lens.ClientToAimMessage".to_owned();
        {
            LogMessageBuilder::new("BuilderTag", "file.cc", 1, logger.clone())
                .with_proto(&proto, Some(&type_name))
                .stream("Hello ")
                .stream("world");
        }

        let messages = observer.messages.borrow();
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].tag, "BuilderTag");
        assert_eq!(messages[0].message, "Hello world");
        assert_eq!(
            messages[0].proto_type.as_deref(),
            Some("lens.ClientToAimMessage")
        );
        assert!(messages[0].proto_base64.is_some());
        drop(messages);
        logger.remove_observer(&as_dyn(&observer));
    }

    #[test]
    fn log_message_builder_with_proto_default_type() {
        let logger = Logger::get_instance();
        let observer = observer();
        logger.add_observer(&as_dyn(&observer));

        let proto = ClientToAimMessage;
        {
            omnibox_log_with_proto!("MacroTag", proto).stream("Macro message");
        }

        let messages = observer.messages.borrow();
        // The test thread has its own logger, so this is the only message.
        assert_eq!(messages.len(), 1);
        assert_eq!(messages[0].tag, "MacroTag");
        assert_eq!(messages[0].message, "Macro message");
        assert_eq!(
            messages[0].proto_type.as_deref(),
            Some("lens.ClientToAimMessage")
        );
        assert!(messages[0].proto_base64.is_some());
        drop(messages);
        logger.remove_observer(&as_dyn(&observer));
    }

    #[test]
    fn omnibox_log_with_proto_replaces_the_type_name() {
        let logger = Logger::get_instance();
        let observer = observer();
        logger.add_observer(&as_dyn(&observer));

        let proto = ClientToAimMessage;
        {
            omnibox_log_with_proto!("MacroTag", proto, "lens.chrome.ClientToAimMessage")
                .stream("Macro message");
        }

        let messages = observer.messages.borrow();
        assert_eq!(messages.len(), 1);
        assert_eq!(
            messages[0].proto_type.as_deref(),
            Some("lens.chrome.ClientToAimMessage")
        );
        drop(messages);
        logger.remove_observer(&as_dyn(&observer));
    }

    #[test]
    fn operands_are_streamed_as_text() {
        let logger = Logger::new();
        let observer = observer();
        logger.add_observer(&as_dyn(&observer));
        let url = url_parse_s1::gurl("https://a.com/");
        {
            LogMessageBuilder::new("T", "f.cc", 2, logger.clone())
                .stream(42_i32)
                .stream(" ")
                .stream(7_usize)
                .stream(&url);
        }
        assert_eq!(observer.messages.borrow()[0].message, "42 7https://a.com/");
        logger.remove_observer(&as_dyn(&observer));
    }

    #[test]
    fn recent_messages_are_replayed_to_a_new_observer() {
        let _features = features::ScopedFeatureList::new();
        _features.enable(&OMNIBOX_DEBUG_LOGS);
        let logger = Logger::new();
        logger.on_log_message_added(
            SystemClock.now(),
            "Early".to_owned(),
            "f.cc".to_owned(),
            1,
            "before".to_owned(),
            None,
            None,
        );

        let observer = observer();
        logger.add_observer(&as_dyn(&observer));
        assert_eq!(observer.messages.borrow()[0].message, "before");
        assert!(logger.should_enable_debug_logs());
        logger.remove_observer(&as_dyn(&observer));
    }

    #[test]
    fn recent_messages_are_limited() {
        let _features = features::ScopedFeatureList::new();
        _features.enable(&OMNIBOX_DEBUG_LOGS);
        let logger = Logger::new();
        for index in 0..=MAX_RECENT_LOG_MESSAGES {
            logger.on_log_message_added(
                Time::UNIX_EPOCH + TimeDelta::from_secs(i64::try_from(index).unwrap_or(0)),
                "T".to_owned(),
                "f.cc".to_owned(),
                1,
                index.to_string(),
                None,
                None,
            );
        }
        let observer = observer();
        logger.add_observer(&as_dyn(&observer));
        let messages = observer.messages.borrow();
        assert_eq!(messages.len(), MAX_RECENT_LOG_MESSAGES);
        assert_eq!(messages[0].message, "1");
        drop(messages);
        logger.remove_observer(&as_dyn(&observer));
    }
}
