// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/cross_device/logging/log_buffer.{h,cc}`.
//!
//! The C++ global instance is a `base::NoDestructor`. Here it is a thread-local
//! value that [`with_instance`] passes to a closure. The buffer takes `&self`,
//! and it keeps its messages in a `RefCell`, so an observer that calls back into
//! the buffer does not panic while the observers run.

use std::cell::{Ref, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::observers::ObserverList;
use chromium_base::time::Time;

/// The maximum number of messages, `kMaxBufferSize`.
pub const MAX_BUFFER_SIZE: usize = 10000;

/// `logging::LogSeverity`. The values are those of `base/logging/log_severity.h`,
/// and the severity is only stored here.
pub type LogSeverity = i32;

/// `CrossDeviceLogBuffer::Feature`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum Feature {
    /// `NS`.
    Ns = 0,
    /// `NEARBY_INFRA`.
    NearbyInfra = 1,
    /// `FP`.
    Fp = 2,
}

/// `CrossDeviceLogBuffer::LogMessage`. The text and the file name are bytes, as
/// a `std::string` holds them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogMessage {
    /// `text`.
    pub text: Vec<u8>,
    /// `feature`.
    pub feature: Feature,
    /// `time`.
    pub time: Time,
    /// `file`.
    pub file: Vec<u8>,
    /// `line`.
    pub line: i32,
    /// `severity`.
    pub severity: LogSeverity,
}

impl LogMessage {
    /// `LogMessage(text, feature, time, file, line, severity)`.
    pub fn new(
        text: Vec<u8>,
        feature: Feature,
        time: Time,
        file: Vec<u8>,
        line: i32,
        severity: LogSeverity,
    ) -> Self {
        Self {
            text,
            feature,
            time,
            file,
            line,
            severity,
        }
    }
}

/// `CrossDeviceLogBuffer::Observer`.
pub trait Observer {
    /// `OnLogMessageAdded`: called when a new message is added to the buffer.
    fn on_log_message_added(&self, log_message: &LogMessage);

    /// `OnCrossDeviceLogBufferCleared`: called when all messages are cleared.
    fn on_cross_device_log_buffer_cleared(&self);
}

/// `CrossDeviceLogBuffer`.
#[derive(Default)]
pub struct CrossDeviceLogBuffer {
    log_messages: RefCell<VecDeque<LogMessage>>,
    observers: ObserverList<dyn Observer>,
}

thread_local! {
    static INSTANCE: CrossDeviceLogBuffer = CrossDeviceLogBuffer::default();
}

/// `CrossDeviceLogBuffer::GetInstance()`: runs `f` with the buffer of this thread.
pub fn with_instance<R>(f: impl FnOnce(&CrossDeviceLogBuffer) -> R) -> R {
    INSTANCE.with(f)
}

impl CrossDeviceLogBuffer {
    /// `AddObserver`.
    pub fn add_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.add(observer);
    }

    /// `RemoveObserver`.
    pub fn remove_observer(&self, observer: &Rc<dyn Observer>) {
        self.observers.remove(observer);
    }

    /// `AddLogMessage`: adds the message. When there are more than
    /// [`MAX_BUFFER_SIZE`] messages, the earliest one is removed.
    pub fn add_log_message(&self, log_message: &LogMessage) {
        {
            let mut messages = self.log_messages.borrow_mut();
            messages.push_back(log_message.clone());
            if messages.len() > self.max_buffer_size() {
                messages.pop_front();
            }
        }
        self.observers
            .notify(|observer| observer.on_log_message_added(log_message));
    }

    /// `Clear`: removes all messages, then tells the observers.
    pub fn clear(&self) {
        self.log_messages.borrow_mut().clear();
        self.observers
            .notify(|observer| observer.on_cross_device_log_buffer_cleared());
    }

    /// `MaxBufferSize()`.
    pub fn max_buffer_size(&self) -> usize {
        MAX_BUFFER_SIZE
    }

    /// `logs()`: the messages in the buffer, oldest first.
    pub fn logs(&self) -> Ref<'_, VecDeque<LogMessage>> {
        self.log_messages.borrow()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use std::cell::Cell;

    fn message(text: &str) -> LogMessage {
        LogMessage::new(
            text.as_bytes().to_vec(),
            Feature::Ns,
            Time::UNIX_EPOCH,
            b"file.cc".to_vec(),
            12,
            0,
        )
    }

    #[derive(Default)]
    struct Recorder {
        added: RefCell<Vec<Vec<u8>>>,
        cleared: Cell<usize>,
    }

    impl Observer for Recorder {
        fn on_log_message_added(&self, log_message: &LogMessage) {
            self.added.borrow_mut().push(log_message.text.clone());
        }
        fn on_cross_device_log_buffer_cleared(&self) {
            self.cleared.set(self.cleared.get() + 1);
        }
    }

    #[test]
    fn add_and_clear_notify_observers() {
        let buffer = CrossDeviceLogBuffer::default();
        let recorder = Rc::new(Recorder::default());
        let observer: Rc<dyn Observer> = recorder.clone();
        buffer.add_observer(&observer);
        buffer.add_log_message(&message("one"));
        buffer.add_log_message(&message("two"));
        assert_eq!(
            vec![b"one".to_vec(), b"two".to_vec()],
            *recorder.added.borrow()
        );
        assert_eq!(2, buffer.logs().len());
        buffer.clear();
        assert!(buffer.logs().is_empty());
        assert_eq!(1, recorder.cleared.get());
        buffer.remove_observer(&observer);
        buffer.add_log_message(&message("three"));
        assert_eq!(2, recorder.added.borrow().len());
    }

    #[test]
    fn buffer_drops_the_earliest_message_when_full() {
        let buffer = CrossDeviceLogBuffer::default();
        for index in 0..=MAX_BUFFER_SIZE {
            buffer.add_log_message(&LogMessage::new(
                index.to_string().into_bytes(),
                Feature::Fp,
                Time::UNIX_EPOCH,
                Vec::new(),
                0,
                0,
            ));
        }
        let logs = buffer.logs();
        assert_eq!(MAX_BUFFER_SIZE, logs.len());
        assert_eq!(
            b"1".to_vec(),
            logs.front().map(|m| m.text.clone()).unwrap_or_default()
        );
    }

    #[test]
    fn max_buffer_size_and_thread_local_instance() {
        assert_eq!(10000, MAX_BUFFER_SIZE);
        with_instance(|buffer| {
            assert_eq!(MAX_BUFFER_SIZE, buffer.max_buffer_size());
            buffer.add_log_message(&message("shared"));
        });
        with_instance(|buffer| assert_eq!(1, buffer.logs().len()));
    }
}
