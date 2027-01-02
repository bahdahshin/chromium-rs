// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/common/trace_utils.h`.
//!
//! `TRACE_EVENT_BEGIN` and `TRACE_EVENT_END` are in the trait
//! [`TraceEventSink`], which the caller supplies. The value that the end event
//! carries is [`TracedValue`], which keeps the string entries that this file
//! writes.

use std::rc::Rc;

/// The trace categories of the content module.
pub mod tracing_category {
    /// `tracing_category::kNavigation`.
    pub const NAVIGATION: &str = "navigation";
}

/// `base::trace_event::TracedValue`, for the entries that this file writes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TracedValue {
    entries: Vec<(String, String)>,
}

impl TracedValue {
    /// `SetString(name, value)`.
    pub fn set_string(&mut self, name: &str, value: &str) {
        self.entries.push((name.to_owned(), value.to_owned()));
    }

    /// The entries that were set, in order.
    pub fn entries(&self) -> &[(String, String)] {
        &self.entries
    }
}

/// The trace events that the slice writes: `TRACE_EVENT_BEGIN` and
/// `TRACE_EVENT_END`.
pub trait TraceEventSink {
    /// `TRACE_EVENT_BEGIN(category, name)`.
    fn begin(&self, category: &str, name: &str);
    /// `TRACE_EVENT_END(category, name, value)`.
    fn end(&self, category: &str, name: &str, value: TracedValue);
}

/// `content::TraceReturnReason`: a trace event that starts when it is created
/// and ends when it is dropped. It must have a return reason set by then.
pub struct TraceReturnReason {
    sink: Rc<dyn TraceEventSink>,
    category: &'static str,
    reason_set: bool,
    traced_value: TracedValue,
}

/// The name of the end event that carries the return reason.
const RETURN_EVENT_NAME: &str = "return";

impl TraceReturnReason {
    /// Begins the event `name` in `category`.
    pub fn new(sink: Rc<dyn TraceEventSink>, category: &'static str, name: &str) -> Self {
        sink.begin(category, name);
        Self {
            sink,
            category,
            reason_set: false,
            traced_value: TracedValue::default(),
        }
    }

    /// `set_return_reason(reason)`.
    pub fn set_return_reason(&mut self, reason: &str) {
        self.reason_set = true;
        self.traced_value.set_string("reason", reason);
    }

    /// `traced_value()`: the value that the end event carries, so that more data
    /// can be added to it.
    pub fn traced_value(&mut self) -> &mut TracedValue {
        &mut self.traced_value
    }
}

impl Drop for TraceReturnReason {
    fn drop(&mut self) {
        assert!(
            self.reason_set,
            "TraceReturnReason dropped without a return reason"
        );
        let value = std::mem::take(&mut self.traced_value);
        self.sink.end(self.category, RETURN_EVENT_NAME, value);
    }
}
