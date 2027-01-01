// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `ash/quick_pair/common/log_buffer.{h,cc}`.

use chromium_base::observers::ObserverList;
use chromium_base::time::Time;
use std::cell::{Ref, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

/// The maximum number of logs that can be stored in the buffer.
const MAX_BUFFER_SIZE: usize = 1000;

/// `logging::LogSeverity` of `base/logging.h`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LogSeverity {
    Info = 0,
    Warning = 1,
    Error = 2,
    Fatal = 3,
}

/// A single log entry in the log buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogMessage {
    pub text: String,
    pub time: Time,
    pub file: String,
    pub line: i32,
    pub severity: LogSeverity,
}

impl LogMessage {
    pub fn new(text: &str, time: Time, file: &str, line: i32, severity: LogSeverity) -> Self {
        Self {
            text: text.to_string(),
            time,
            file: file.to_string(),
            line,
            severity,
        }
    }
}

/// Receives the changes of the log buffer.
pub trait Observer {
    /// Called when a new message is added to the log buffer.
    fn on_log_message_added(&self, log_message: &LogMessage);
    /// Called when all messages in the log buffer are cleared.
    fn on_log_buffer_cleared(&self);
}

/// Contains logs specific to the Quick Pair implementations. The buffer has a
/// maximum size and discards entries in FIFO order. Use [`get_instance`] for
/// the instance of the thread.
pub struct LogBuffer {
    log_messages: RefCell<VecDeque<LogMessage>>,
    observers: ObserverList<dyn Observer>,
}

thread_local! {
    static INSTANCE: Rc<LogBuffer> = Rc::new(LogBuffer::new());
}

/// Returns the instance of this thread.
pub fn get_instance() -> Rc<LogBuffer> {
    INSTANCE.with(Rc::clone)
}

impl LogBuffer {
    fn new() -> Self {
        Self {
            log_messages: RefCell::new(VecDeque::new()),
            observers: ObserverList::default(),
        }
    }

    /// Adds an observer. The buffer keeps only a weak reference to it.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    /// Removes an observer.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// Adds a log message. If the number of messages exceeds the maximum, the
    /// earliest one is removed.
    pub fn add_log_message(&self, log_message: LogMessage) {
        {
            let mut messages = self.log_messages.borrow_mut();
            messages.push_back(log_message.clone());
            if messages.len() > self.max_buffer_size() {
                messages.pop_front();
            }
        }
        // The borrow is released first, so an observer may read the buffer.
        self.observers
            .notify(|observer| observer.on_log_message_added(&log_message));
    }

    /// Clears all logs in the buffer.
    pub fn clear(&self) {
        self.log_messages.borrow_mut().clear();
        self.observers
            .notify(|observer| observer.on_log_buffer_cleared());
    }

    /// The maximum number of logs that can be stored.
    pub fn max_buffer_size(&self) -> usize {
        MAX_BUFFER_SIZE
    }

    /// The logs in the buffer, oldest first.
    pub fn logs(&self) -> Ref<'_, VecDeque<LogMessage>> {
        self.log_messages.borrow()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Recorder {
        log_messages: RefCell<Vec<LogMessage>>,
    }

    impl Observer for Recorder {
        fn on_log_message_added(&self, log_message: &LogMessage) {
            self.log_messages.borrow_mut().push(log_message.clone());
        }

        fn on_log_buffer_cleared(&self) {
            self.log_messages.borrow_mut().clear();
        }
    }

    fn new_recorder() -> (Rc<Recorder>, Rc<dyn Observer>) {
        let recorder = Rc::new(Recorder {
            log_messages: RefCell::new(Vec::new()),
        });
        let observer: Rc<dyn Observer> = recorder.clone();
        (recorder, observer)
    }

    fn sample_message() -> LogMessage {
        LogMessage::new("text", Time::default(), "file", 0, LogSeverity::Warning)
    }

    #[test]
    fn observers_notified_when_logs_added() {
        let (recorder, observer) = new_recorder();
        let buffer = get_instance();
        buffer.add_observer(&observer);
        buffer.add_log_message(sample_message());
        assert_eq!(recorder.log_messages.borrow().len(), 1);
        buffer.remove_observer(&observer);
    }

    #[test]
    fn observers_notified_when_log_buffer_cleared() {
        let (recorder, observer) = new_recorder();
        let buffer = get_instance();
        buffer.add_observer(&observer);
        buffer.add_log_message(sample_message());
        buffer.clear();
        assert_eq!(recorder.log_messages.borrow().len(), 0);
        buffer.remove_observer(&observer);
    }

    #[test]
    fn buffer_drops_the_oldest_entries_over_the_maximum() {
        let buffer = get_instance();
        buffer.clear();
        for i in 0..=MAX_BUFFER_SIZE {
            buffer.add_log_message(LogMessage::new(
                &i.to_string(),
                Time::default(),
                "file",
                0,
                LogSeverity::Info,
            ));
        }
        let logs = buffer.logs();
        assert_eq!(logs.len(), MAX_BUFFER_SIZE);
        assert_eq!(logs.front().map(|m| m.text.as_str()), Some("1"));
        drop(logs);
        buffer.clear();
    }
}
