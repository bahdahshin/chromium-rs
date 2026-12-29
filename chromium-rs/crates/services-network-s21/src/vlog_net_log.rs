// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/vlog_net_log.{h,cc}`: a NetLog observer that writes
//! each entry as JSON to the verbose log, at level 4.
//!
//! Differences from the C++:
//! - `VLOG(4)` is not in the crate. The caller says whether level 4 is on, and
//!   gives the function that writes each line.
//! - The C++ `NoDestructor` static is a `OnceLock`. As in C++, only the first
//!   call installs the observer.

use std::sync::{Arc, Mutex, OnceLock};

use chromium_base::value::Value;
use net_log_s1::net_log::{NetLog, SharedObserver, ThreadSafeObserver};
use net_log_s1::net_log_capture_mode::NetLogCaptureMode;
use net_log_s1::net_log_entry::NetLogEntry;

/// The function that receives each line of the log.
pub type LogSink = Box<dyn Fn(&str) + Send>;

/// `remoting::(anonymous)::VlogNetLogObserver`.
pub struct VlogNetLogObserver {
    /// Where `VLOG(4) << ...` writes.
    sink: LogSink,
}

impl VlogNetLogObserver {
    /// `VlogNetLogObserver::VlogNetLogObserver`, without the registration.
    pub fn new(sink: LogSink) -> Self {
        Self { sink }
    }

    /// The part of the constructor that adds the observer. It is added only
    /// if `VLOG_IS_ON(4)`, which the caller passes as `vlog_is_on_4`, and at the
    /// capture mode `kIncludeSensitive`.
    fn register(net_log: &NetLog, vlog_is_on_4: bool, observer: &SharedObserver) {
        if vlog_is_on_4 {
            net_log.add_observer(observer.clone(), NetLogCaptureMode::IncludeSensitive);
        }
    }
}

impl ThreadSafeObserver for VlogNetLogObserver {
    /// `VlogNetLogObserver::OnAddEntry`: writes the entry as JSON.
    fn on_add_entry(&mut self, entry: &NetLogEntry) {
        let value = Value::Dict(entry.to_dict());
        (self.sink)(&value.to_json());
    }
}

/// The static observer of `CreateVlogNetLogObserver`.
static OBSERVER: OnceLock<SharedObserver> = OnceLock::new();

/// `CreateVlogNetLogObserver`. Creates the observer for the process once, and
/// adds it to the global NetLog if `vlog_is_on_4` is set. Later calls do
/// nothing.
pub fn create_vlog_net_log_observer(vlog_is_on_4: bool, sink: LogSink) {
    OBSERVER.get_or_init(|| {
        let observer: SharedObserver = Arc::new(Mutex::new(VlogNetLogObserver::new(sink)));
        VlogNetLogObserver::register(NetLog::get(), vlog_is_on_4, &observer);
        observer
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use net_log_s1::net_log_event_type::NetLogEventType;

    /// Returns a sink, and the lines that it receives.
    fn collecting_sink() -> (LogSink, Arc<Mutex<Vec<String>>>) {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let writer = Arc::clone(&lines);
        let sink: LogSink = Box::new(move |line: &str| {
            if let Ok(mut lines) = writer.lock() {
                lines.push(line.to_owned());
            }
        });
        (sink, lines)
    }

    #[test]
    fn writes_each_entry_as_json_when_level_4_is_on() {
        let net_log = NetLog::new();
        let (sink, lines) = collecting_sink();
        let observer: SharedObserver = Arc::new(Mutex::new(VlogNetLogObserver::new(sink)));
        VlogNetLogObserver::register(&net_log, true, &observer);

        net_log.add_global_entry(NetLogEventType::Cancelled);

        let lines = lines.lock().map(|lines| lines.clone()).unwrap_or_default();
        assert_eq!(lines.len(), 1);
        assert!(lines[0].starts_with('{'), "{}", lines[0]);
        assert!(lines[0].contains("\"time\""), "{}", lines[0]);
    }

    #[test]
    fn is_not_added_when_level_4_is_off() {
        let net_log = NetLog::new();
        let (sink, lines) = collecting_sink();
        let observer: SharedObserver = Arc::new(Mutex::new(VlogNetLogObserver::new(sink)));
        VlogNetLogObserver::register(&net_log, false, &observer);

        net_log.add_global_entry(NetLogEventType::Cancelled);

        assert!(!net_log.has_observer(&observer));
        assert!(lines.lock().is_ok_and(|lines| lines.is_empty()));
    }
}
