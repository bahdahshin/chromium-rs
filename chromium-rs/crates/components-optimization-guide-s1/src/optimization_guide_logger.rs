// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/optimization_guide_logger.h` and
//! `optimization_guide_logger.cc`.
//!
//! The C++ `OptimizationGuideLogger::GetInstance()` is a process-wide singleton.
//! Here it is one per thread, and it latches the command line that is given on
//! the first call, as the C++ latches the process command line. The
//! `LogMessageBuilder` takes the place of the `<<` chain: each `push` appends a
//! part, and the message is sent to the logger when the builder is dropped.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};
use std::time::SystemTime;

use chromium_base::command_line::CommandLine;
use chromium_base::observers::ObserverList;
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::components::optimization_guide::core::optimization_guide_common::LogSource;
use chromium_proto::components::optimization_guide::proto::common_types::RequestContext;
use chromium_proto::components::optimization_guide::proto::models::OptimizationTarget;
use url_s2::gurl::GURL;

use crate::feature_keys::ModelBasedCapabilityKey;

/// Enables debug logs for the optimization guide to be displayed in the
/// internals page.
pub const DEBUG_LOGGING_ENABLED_SWITCH: &str = "enable-optimization-guide-debug-logs";

/// The file that the warning about dropped messages is recorded from, in C++.
const WARNING_SOURCE_FILE: &str = "components/optimization_guide/core/optimization_guide_logger.cc";
/// The line of the warning call in the C++ file.
const WARNING_SOURCE_LINE: i32 = 129;

/// `OptimizationGuideLogger::kMaxRecentLogMessages`: capacity limit for the
/// recent log messages.
pub const MAX_RECENT_LOG_MESSAGES: usize = 700;

/// `OPTIMIZATION_GUIDE_LOGGER(log_source, logger)`. The file and the line are
/// those of the Rust call site. Pass `Some(&logger)`, or `None` for no logger.
#[macro_export]
macro_rules! optimization_guide_logger {
    ($log_source:expr, $logger:expr $(,)?) => {
        $crate::optimization_guide_logger::LogMessageBuilder::new(
            $log_source,
            file!(),
            line!() as i32,
            $logger,
        )
    };
}

/// The current time, as `base::Time::Now()`, from the system clock.
fn now() -> Time {
    let elapsed = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let micros = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

/// `OptimizationGuideLogger::Observer`.
pub trait Observer {
    /// `OnLogMessageAdded`. The message is bytes, as in C++.
    fn on_log_message_added(
        &self,
        event_time: Time,
        log_source: LogSource,
        source_file: &str,
        source_line: i32,
        message: &[u8],
    );
}

/// One recorded message, `OptimizationGuideLogger::LogMessage`.
#[derive(Clone, Debug)]
struct LogMessage {
    event_time: Time,
    log_source: LogSource,
    source_file: String,
    source_line: i32,
    message: Vec<u8>,
}

/// A part of a log message: what `operator<<` accepts.
pub trait LogPart {
    /// Appends the text of the part.
    fn append_to(&self, out: &mut Vec<u8>);
}

impl<T: LogPart + ?Sized> LogPart for &T {
    fn append_to(&self, out: &mut Vec<u8>) {
        (**self).append_to(out);
    }
}

impl LogPart for str {
    fn append_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self.as_bytes());
    }
}

impl LogPart for String {
    fn append_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self.as_bytes());
    }
}

impl LogPart for [u8] {
    fn append_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self);
    }
}

impl LogPart for GURL {
    fn append_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self.possibly_invalid_spec());
    }
}

impl LogPart for RequestContext {
    fn append_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self.name().as_bytes());
    }
}

impl LogPart for OptimizationTarget {
    fn append_to(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self.name().as_bytes());
    }
}

impl LogPart for ModelBasedCapabilityKey {
    fn append_to(&self, out: &mut Vec<u8>) {
        let feature = self.to_model_execution_feature_proto();
        out.extend_from_slice(feature.name().as_bytes());
    }
}

/// `OptimizationGuideLogger::LogMessageBuilder`: collects the parts of one
/// message and sends it to the logger when it is dropped.
pub struct LogMessageBuilder {
    log_source: LogSource,
    source_file: String,
    source_line: i32,
    messages: Vec<u8>,
    optimization_guide_logger: Option<Rc<OptimizationGuideLogger>>,
}

impl LogMessageBuilder {
    /// `LogMessageBuilder(log_source, source_file, source_line, logger)`. In C++
    /// the logger may be null in tests, and then nothing is recorded.
    pub fn new(
        log_source: LogSource,
        source_file: &str,
        source_line: i32,
        optimization_guide_logger: Option<&Rc<OptimizationGuideLogger>>,
    ) -> Self {
        Self {
            log_source,
            source_file: source_file.to_owned(),
            source_line,
            messages: Vec::new(),
            optimization_guide_logger: optimization_guide_logger.cloned(),
        }
    }

    /// `operator<<`: appends one part to the message.
    pub fn push(&mut self, part: impl LogPart) -> &mut Self {
        part.append_to(&mut self.messages);
        self
    }
}

impl Drop for LogMessageBuilder {
    fn drop(&mut self) {
        let Some(logger) = &self.optimization_guide_logger else {
            // It is possible for this to not be available in tests.
            return;
        };
        logger.on_log_message_added(
            now(),
            self.log_source,
            &self.source_file,
            self.source_line,
            &self.messages,
        );
    }
}

/// `OptimizationGuideLogger`: records the debug logs and sends them to the
/// observers, such as the internals page.
pub struct OptimizationGuideLogger {
    weak_self: Weak<Self>,
    // Contains the most recent log messages. Messages are queued up only when
    // the debug logging switch is on. This allows the messages at startup to be
    // saved and shown in the internals page later.
    recent_log_messages: RefCell<VecDeque<LogMessage>>,
    // Total number of messages dropped from `recent_log_messages` when the
    // buffer capacity is exceeded before observers are attached.
    recent_log_messages_dropped_count: Cell<usize>,
    observers: ObserverList<dyn Observer>,
    command_line_flag_enabled: Cell<bool>,
}

thread_local! {
    static INSTANCE: OnceCell<Rc<OptimizationGuideLogger>> = const { OnceCell::new() };
}

impl OptimizationGuideLogger {
    /// `OptimizationGuideLogger()`. The debug logging switch is read from
    /// `command_line` here.
    pub fn new(command_line: &CommandLine) -> Rc<Self> {
        let enabled = command_line.has_switch(DEBUG_LOGGING_ENABLED_SWITCH);
        Rc::new_cyclic(|weak| Self {
            weak_self: weak.clone(),
            recent_log_messages: RefCell::new(VecDeque::new()),
            recent_log_messages_dropped_count: Cell::new(0),
            observers: ObserverList::default(),
            command_line_flag_enabled: Cell::new(enabled),
        })
    }

    /// `GetInstance()`: the logger of this thread. `command_line` is read by the
    /// first call only.
    pub fn get_instance(command_line: &CommandLine) -> Rc<Self> {
        INSTANCE.with(|instance| instance.get_or_init(|| Self::new(command_line)).clone())
    }

    /// `AddObserver`. When the debug logging switch is on, the observer first
    /// gets a warning about dropped messages, if any, and then the recent
    /// messages.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
        if self.command_line_flag_enabled.get() {
            self.maybe_emit_buffer_overflow_warning(observer.as_ref());
            // Copied first, so that no borrow is held while the observer runs.
            let recent: Vec<LogMessage> =
                self.recent_log_messages.borrow().iter().cloned().collect();
            for message in &recent {
                observer.on_log_message_added(
                    message.event_time,
                    message.log_source,
                    &message.source_file,
                    message.source_line,
                    &message.message,
                );
            }
        }
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// `OnLogMessageAdded`: records the message when the switch is on, and sends
    /// it to the observers.
    pub fn on_log_message_added(
        &self,
        event_time: Time,
        log_source: LogSource,
        source_file: &str,
        source_line: i32,
        message: &[u8],
    ) {
        if self.command_line_flag_enabled.get() {
            let mut recent = self.recent_log_messages.borrow_mut();
            recent.push_back(LogMessage {
                event_time,
                log_source,
                source_file: source_file.to_owned(),
                source_line,
                message: message.to_vec(),
            });
            if recent.len() > MAX_RECENT_LOG_MESSAGES {
                recent.pop_front();
                if self.observers.is_empty() {
                    self.recent_log_messages_dropped_count
                        .set(self.recent_log_messages_dropped_count.get() + 1);
                }
            }
        }
        self.observers.notify(|observer| {
            observer.on_log_message_added(
                event_time,
                log_source,
                source_file,
                source_line,
                message,
            );
        });
    }

    /// `ShouldEnableDebugLogs()`: whether debug logs should be recorded.
    pub fn should_enable_debug_logs(&self) -> bool {
        !self.observers.is_empty() || self.command_line_flag_enabled.get()
    }

    /// `OverrideCommandLineFlagEnabledForTesting`. Disabling also drops the
    /// messages recorded so far.
    pub fn override_command_line_flag_enabled_for_testing(&self, enabled: bool) {
        self.command_line_flag_enabled.set(enabled);
        if !enabled {
            self.recent_log_messages.borrow_mut().clear();
            self.recent_log_messages_dropped_count.set(0);
        }
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> Weak<Self> {
        self.weak_self.clone()
    }

    /// `MaybeEmitBufferOverflowWarning`: tells a new observer how many startup
    /// messages were dropped, if any.
    fn maybe_emit_buffer_overflow_warning(&self, observer: &dyn Observer) {
        let dropped = self.recent_log_messages_dropped_count.get();
        if dropped == 0 {
            return;
        }
        let event_time = match self.recent_log_messages.borrow().front() {
            None => now(),
            Some(front) => front.event_time - TimeDelta::from_micros(1),
        };
        let message = format!(
            "⚠️ [WARNING]: {dropped} earlier startup debug log message(s) were dropped \
             because the buffer limit ({MAX_RECENT_LOG_MESSAGES}) was exceeded. Consider \
             increasing kMaxRecentLogMessages in optimization_guide_logger.cc."
        );
        observer.on_log_message_added(
            event_time,
            LogSource::SERVICE_AND_SETTINGS,
            WARNING_SOURCE_FILE,
            WARNING_SOURCE_LINE,
            message.as_bytes(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `LoggerTestObserver`: keeps the messages it is sent.
    #[derive(Default)]
    struct LoggerTestObserver {
        messages: RefCell<Vec<Vec<u8>>>,
    }

    impl Observer for LoggerTestObserver {
        fn on_log_message_added(
            &self,
            _event_time: Time,
            _log_source: LogSource,
            _source_file: &str,
            _source_line: i32,
            message: &[u8],
        ) {
            self.messages.borrow_mut().push(message.to_vec());
        }
    }

    #[test]
    fn buffer_overflow_generates_warning_on_observer_add() {
        let command_line =
            CommandLine::from_argv(["chrome", "--enable-optimization-guide-debug-logs"]);
        let logger = OptimizationGuideLogger::new(&command_line);
        assert!(logger.should_enable_debug_logs());

        let max_messages = MAX_RECENT_LOG_MESSAGES;
        // Emit max_messages + 5 messages to overflow the limit by 5.
        for i in 0..max_messages + 5 {
            optimization_guide_logger!(LogSource::SERVICE_AND_SETTINGS, Some(&logger))
                .push("Message ")
                .push(i.to_string());
        }

        let observer = Rc::new(LoggerTestObserver::default());
        let observer_dyn: Rc<dyn Observer> = observer.clone();
        logger.add_observer(&observer_dyn);

        // Should receive 1 warning message + max_messages preserved messages.
        let messages = observer.messages.borrow();
        assert_eq!(max_messages + 1, messages.len());
        let warning = messages
            .first()
            .map(|m| String::from_utf8_lossy(m).into_owned())
            .unwrap_or_default();
        assert!(
            warning.contains("⚠️ [WARNING]: 5 earlier startup debug log message(s) were dropped"),
            "{warning}"
        );
        assert_eq!(messages.get(1).map(Vec::as_slice), Some(&b"Message 5"[..]));
        assert_eq!(
            messages.get(max_messages).map(Vec::as_slice),
            Some(format!("Message {}", max_messages + 4).as_bytes())
        );
        drop(messages);
        logger.remove_observer(&observer_dyn);
    }

    #[test]
    fn no_logger_records_nothing() {
        // A builder without a logger is allowed, as in tests in C++.
        optimization_guide_logger!(LogSource::HINTS, None)
            .push("ignored")
            .push(GURL::default());
    }
}
