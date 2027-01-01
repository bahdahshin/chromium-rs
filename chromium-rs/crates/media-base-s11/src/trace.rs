// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The trace calls of `base/trace_event` and `perfetto` that these files make.
//!
//! The trace output is not part of this crate. A [`TraceSink`] set on the
//! current thread receives the events. With no sink, every category is
//! disabled, as when tracing is off. Trace ids are unique within the process.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};

/// The track of an async trace event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TraceTrack {
    /// `perfetto::Track(id)`.
    Id(u64),
    /// `perfetto::NamedTrack(name, id)`.
    Named(&'static str, u64),
}

/// Receives the trace events of the current thread.
pub trait TraceSink {
    /// Whether the category is being recorded. The C++ name of the check is
    /// `TRACE_EVENT_CATEGORY_GROUP_ENABLED`.
    fn category_enabled(&self, category: &str) -> bool;

    /// The start of an async event.
    fn begin(&self, category: &str, name: &str, track: TraceTrack, args: &[(&str, &str)]);

    /// The end of an async event.
    fn end(&self, category: &str, track: TraceTrack, args: &[(&str, &str)]);
}

thread_local! {
    static SINK: RefCell<Option<Rc<dyn TraceSink>>> = const { RefCell::new(None) };
}

/// Sets the sink of the current thread, or removes it with `None`.
pub fn set_trace_sink(sink: Option<Rc<dyn TraceSink>>) {
    let old = SINK.with(|current| current.replace(sink));
    // The old sink is dropped outside the borrow.
    drop(old);
}

fn current_sink() -> Option<Rc<dyn TraceSink>> {
    SINK.with(|current| current.borrow().clone())
}

/// `TRACE_EVENT_CATEGORY_GROUP_ENABLED`.
pub fn category_enabled(category: &str) -> bool {
    current_sink().is_some_and(|sink| sink.category_enabled(category))
}

/// `TRACE_EVENT_BEGIN`.
pub fn trace_begin(category: &str, name: &str, track: TraceTrack, args: &[(&str, &str)]) {
    if let Some(sink) = current_sink() {
        sink.begin(category, name, track, args);
    }
}

/// `TRACE_EVENT_END`.
pub fn trace_end(category: &str, track: TraceTrack, args: &[(&str, &str)]) {
    if let Some(sink) = current_sink() {
        sink.end(category, track, args);
    }
}

static NEXT_GLOBAL_TRACE_ID: AtomicU64 = AtomicU64::new(1);

/// `base::trace_event::GetNextGlobalTraceId`.
pub fn next_global_trace_id() -> u64 {
    NEXT_GLOBAL_TRACE_ID.fetch_add(1, Ordering::Relaxed)
}
