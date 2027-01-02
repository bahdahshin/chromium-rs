// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/drive/event_logger.{h,cc}`.
//!
//! The logger keeps the latest events, and they are shown on a diagnostics page.
//! The messages are bytes, since a C++ `std::string` may hold any bytes.
//! `DVLOG(1)` is not ported.

use std::collections::VecDeque;
use std::fmt;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use chromium_base::time::{Time, TimeDelta};

/// `logging::LogSeverity` from `base/logging/log_severity.h`. The values are those
/// of the C++ header. The type is defined here, as only this file uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogSeverity {
    Verbose = -1,
    Info = 0,
    Warning = 1,
    Error = 2,
    Fatal = 3,
}

/// `kDefaultHistorySize`: the number of events that are kept by default.
pub const DEFAULT_HISTORY_SIZE: usize = 1000;

/// One logged event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    /// Increases by one for each event, starting from 0.
    pub id: i32,
    /// The severity of the event.
    pub severity: LogSeverity,
    /// When the event occurred.
    pub when: Time,
    /// What happened.
    pub what: Vec<u8>,
}

impl Event {
    /// `Event(int id, LogSeverity severity, const std::string& what)`. The time is
    /// the time of the system clock now.
    pub fn new(id: i32, severity: LogSeverity, what: &[u8]) -> Self {
        Self {
            id,
            severity,
            when: system_time_now(),
            what: what.to_vec(),
        }
    }
}

/// `base::Time::Now()`, from the system clock. A clock before 1970 gives the
/// epoch.
fn system_time_now() -> Time {
    let micros = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_micros()).ok())
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(micros)
}

struct State {
    history: VecDeque<Event>,
    history_size: usize,
    next_event_id: i32,
}

/// Collects and exposes text messages for diagnosing the behaviour of the Google
/// APIs. The messages are shown to the user on a diagnostics page.
pub struct EventLogger {
    state: Mutex<State>,
}

impl Default for EventLogger {
    fn default() -> Self {
        Self::new()
    }
}

impl EventLogger {
    /// Creates an event logger that keeps the latest `DEFAULT_HISTORY_SIZE` events.
    pub fn new() -> Self {
        Self {
            state: Mutex::new(State {
                history: VecDeque::new(),
                history_size: DEFAULT_HISTORY_SIZE,
                next_event_id: 0,
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        // A poisoned lock still holds a consistent history, since every update is
        // one operation. Its contents are used as they are.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `LogRawString(LogSeverity, const std::string&)`: logs a message. It can be
    /// called from any thread.
    pub fn log_raw_string(&self, severity: LogSeverity, what: &[u8]) {
        let mut state = self.lock();
        let event = Event::new(state.next_event_id, severity, what);
        state.history.push_back(event);
        state.next_event_id = state.next_event_id.wrapping_add(1);
        if state.history.len() > state.history_size {
            state.history.pop_front();
        }
    }

    /// `Log(LogSeverity, format, args...)`: logs a formatted message.
    pub fn log(&self, severity: LogSeverity, message: fmt::Arguments<'_>) {
        self.log_raw_string(severity, message.to_string().as_bytes());
    }

    /// `SetHistorySize(size_t)`: sets the number of events to keep. The existing
    /// history is cleared.
    pub fn set_history_size(&self, history_size: usize) {
        let mut state = self.lock();
        state.history.clear();
        state.history_size = history_size;
    }

    /// `GetHistory()`: the latest events, with the oldest first.
    pub fn get_history(&self) -> Vec<Event> {
        self.lock().history.iter().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_logging() {
        let logger = EventLogger::new();
        // At most 3 events are kept.
        logger.set_history_size(3);
        assert_eq!(0, logger.get_history().len());

        logger.log(LogSeverity::Info, format_args!("first"));
        logger.log(LogSeverity::Info, format_args!("{}nd", 2));
        logger.log(LogSeverity::Info, format_args!("third"));

        // Events are recorded in the chronological order with sequential IDs.
        let mut history = logger.get_history();
        assert_eq!(3, history.len());
        assert_eq!(0, history[0].id);
        assert_eq!(b"first".as_slice(), history[0].what.as_slice());
        assert_eq!(1, history[1].id);
        assert_eq!(b"2nd".as_slice(), history[1].what.as_slice());
        assert_eq!(2, history[2].id);
        assert_eq!(b"third".as_slice(), history[2].what.as_slice());

        logger.log(LogSeverity::Info, format_args!("fourth"));
        // No more than the specified number of events is kept.
        history = logger.get_history();
        assert_eq!(3, history.len());
        // The oldest event is pushed out.
        assert_eq!(1, history[0].id);
        assert_eq!(b"2nd".as_slice(), history[0].what.as_slice());
        assert_eq!(2, history[1].id);
        assert_eq!(b"third".as_slice(), history[1].what.as_slice());
        assert_eq!(3, history[2].id);
        assert_eq!(b"fourth".as_slice(), history[2].what.as_slice());
    }

    #[test]
    fn raw_bytes_are_kept_as_they_are() {
        let logger = EventLogger::new();
        logger.log_raw_string(LogSeverity::Error, b"\xff\x00text");
        let history = logger.get_history();
        assert_eq!(1, history.len());
        assert_eq!(LogSeverity::Error, history[0].severity);
        assert_eq!(b"\xff\x00text".as_slice(), history[0].what.as_slice());
    }

    #[test]
    fn set_history_size_clears_the_history() {
        let logger = EventLogger::new();
        logger.log(LogSeverity::Warning, format_args!("kept?"));
        logger.set_history_size(10);
        assert!(logger.get_history().is_empty());
    }

    #[test]
    fn default_history_size_is_a_thousand() {
        assert_eq!(1000, DEFAULT_HISTORY_SIZE);
        let logger = EventLogger::new();
        for _ in 0..DEFAULT_HISTORY_SIZE + 5 {
            logger.log(LogSeverity::Info, format_args!("x"));
        }
        let history = logger.get_history();
        assert_eq!(DEFAULT_HISTORY_SIZE, history.len());
        assert_eq!(5, history[0].id);
    }
}
