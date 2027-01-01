// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/data_sharing/public/logger.h` and `logger.cc`.

use std::rc::Rc;

use chromium_base::time::Time;

/// `logger_common::mojom::LogSource`, from `logger_common.mojom`. No crate
/// generates it yet, so it is written out here with the same values.
#[repr(i32)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LogSource {
    #[default]
    Unknown = 0,
    CollaborationService = 1,
    DataSharingService = 2,
    TabGroupSyncService = 3,
    Ui = 4,
}

/// `Logger::Entry`: a message log with its metadata.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub event_time: Time,
    pub log_source: LogSource,
    pub source_file: String,
    pub source_line: i32,
    pub message: String,
}

impl Entry {
    /// `Logger::Entry::Entry()`.
    pub fn new(
        event_time: Time,
        log_source: LogSource,
        source_file: &str,
        source_line: i32,
        message: &str,
    ) -> Self {
        Self {
            event_time,
            log_source,
            source_file: source_file.to_owned(),
            source_line,
            message: message.to_owned(),
        }
    }
}

/// `Logger::Observer`: notified when new logs are added.
pub trait Observer {
    /// Called when a new log is available (or when a new Observer is
    /// registered, with any queued up logs).
    fn on_new_log(&self, entry: &Entry);
}

/// `Logger`: saves message logs related to Data Sharing.
pub trait Logger {
    /// `AddObserver()`. The list of observers holds the observer as a `Weak`
    /// reference, so it is the caller's `Rc` that keeps it alive.
    fn add_observer(&self, observer: &Rc<dyn Observer>);

    /// `RemoveObserver()`.
    fn remove_observer(&self, observer: &Rc<dyn Observer>);

    /// Whether or not logs are enabled.
    fn should_enable_debug_logs(&self) -> bool;

    /// Saves a message log related to Data Sharing along with associated
    /// metadata.
    fn log(
        &self,
        event_time: Time,
        log_source: LogSource,
        source_file: &str,
        source_line: i32,
        message: &str,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entry_keeps_its_fields() {
        let entry = Entry::new(Time::UNIX_EPOCH, LogSource::Ui, "file.cc", 12, "message");
        assert_eq!(entry.event_time, Time::UNIX_EPOCH);
        assert_eq!(entry.log_source, LogSource::Ui);
        assert_eq!(entry.source_file, "file.cc");
        assert_eq!(entry.source_line, 12);
        assert_eq!(entry.message, "message");
        assert_eq!(entry, entry.clone());
    }
}
