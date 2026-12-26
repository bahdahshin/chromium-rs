// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/multidevice/logging/log_buffer.h` and `.cc`.
//!
//! The C++ buffer is one process-wide object. Here each thread has its own
//! buffer, returned by [`LogBuffer::get_instance`], so that tests on several
//! threads do not see each other's logs. Observers are called after the lock on
//! the buffer is released, so an observer may add a log or change observers.
//! [`LogBuffer::logs`] returns a copy of the list.

use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::{Mutex, PoisonError};

use chromium_base::observers::ObserverList;
use chromium_base::time::Time;

use crate::logging::LogSeverity;

/// `kMaxBufferSize`.
const MAX_BUFFER_SIZE: usize = 1000;

thread_local! {
    /// `LogBuffer::GetInstance`'s object, one per thread.
    static INSTANCE: Rc<LogBuffer> = Rc::new(LogBuffer::new());
}

/// `LogBuffer::LogMessage`. Represents a single log entry in the log buffer.
#[derive(Clone, Debug, PartialEq)]
pub struct LogMessage {
    pub text: String,
    pub time: Time,
    pub file: String,
    pub line: i32,
    pub severity: LogSeverity,
}

impl LogMessage {
    /// The constructor.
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

/// `LogBuffer::Observer`.
pub trait LogBufferObserver {
    /// Called when a new message is added to the log buffer.
    fn on_log_message_added(&self, log_message: &LogMessage);

    /// Called when all messages in the log buffer are cleared.
    fn on_log_buffer_cleared(&self);
}

/// `ash::multidevice::LogBuffer`.
pub struct LogBuffer {
    /// The messages currently in the buffer. `get_lock` returns this lock.
    log_messages: Mutex<VecDeque<LogMessage>>,
    /// List of observers.
    observers: ObserverList<dyn LogBufferObserver>,
}

impl Default for LogBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl LogBuffer {
    /// The constructor. Creates an empty buffer that is not the shared one.
    pub fn new() -> Self {
        Self {
            log_messages: Mutex::new(VecDeque::new()),
            observers: ObserverList::default(),
        }
    }

    /// Returns the buffer of the current thread.
    pub fn get_instance() -> Rc<LogBuffer> {
        INSTANCE.with(Rc::clone)
    }

    /// The lock that guards the list of messages.
    pub fn get_lock(&self) -> &Mutex<VecDeque<LogMessage>> {
        &self.log_messages
    }

    /// Adds a log buffer observer.
    pub fn add_observer(&self, observer: &Rc<dyn LogBufferObserver>) {
        self.observers.add(observer);
    }

    /// Removes a log buffer observer.
    pub fn remove_observer(&self, observer: &Rc<dyn LogBufferObserver>) {
        self.observers.remove(observer);
    }

    /// Adds a new log message to the buffer. If the number of log messages exceeds
    /// the maximum, then the earliest added log will be removed.
    pub fn add_log_message(&self, log_message: &LogMessage) {
        {
            let mut messages = self
                .get_lock()
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            // Note: We may want to sort the messages by timestamp if there are cases
            // where logs are not added chronologically.
            messages.push_back(log_message.clone());
            if messages.len() > self.max_buffer_size() {
                messages.pop_front();
            }
        }
        self.observers
            .notify(|observer| observer.on_log_message_added(log_message));
    }

    /// Clears all logs in the buffer.
    pub fn clear(&self) {
        self.get_lock()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.observers
            .notify(|observer| observer.on_log_buffer_cleared());
    }

    /// Returns the maximum number of logs that can be stored.
    pub fn max_buffer_size(&self) -> usize {
        MAX_BUFFER_SIZE
    }

    /// Returns a copy of the logs in the buffer, sorted chronologically.
    pub fn logs(&self) -> Vec<LogMessage> {
        self.get_lock()
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }
}
