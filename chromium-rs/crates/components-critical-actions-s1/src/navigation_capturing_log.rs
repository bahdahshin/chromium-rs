// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/webapps/browser/navigation_capturing_log.h` and `.cc`.

use std::collections::VecDeque;

use chromium_base::value::{Dict, Value};

/// `web_app::NavigationCapturingLog`: debug information shown in
/// chrome://web-app-internals and printed by failing tests.
#[derive(Clone, Debug, PartialEq)]
pub struct NavigationCapturingLog {
    max_log_entries: usize,
    /// The newest entry is first.
    debug_log: VecDeque<Value>,
}

impl NavigationCapturingLog {
    /// `NavigationCapturingLog(size_t max_log_entries)`.
    pub fn new(max_log_entries: usize) -> Self {
        Self {
            max_log_entries,
            debug_log: VecDeque::new(),
        }
    }

    /// `LogData`: adds an entry with "source", "navigation_id" and "value". The
    /// navigation id is -1 if unknown, and is saturated to the range of `int`.
    pub fn log_data(&mut self, source: &str, value: Value, navigation_handle_id: Option<i64>) {
        let navigation_id = navigation_handle_id
            .unwrap_or(-1)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        let mut log_entry = Dict::new();
        log_entry.insert("source".to_owned(), Value::String(source.to_owned()));
        log_entry.insert("navigation_id".to_owned(), Value::Int(navigation_id as i32));
        log_entry.insert("value".to_owned(), value);
        self.debug_log.push_front(Value::Dict(log_entry));
        self.debug_log.truncate(self.max_log_entries);
    }

    /// `GetLog()`: the entries, newest first. Only for debugging, not for
    /// production logic.
    pub fn get_log(&self) -> Value {
        Value::List(self.debug_log.iter().cloned().collect())
    }
}
