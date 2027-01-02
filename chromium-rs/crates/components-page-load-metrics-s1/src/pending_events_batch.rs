// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_insights/populations/pending_events_batch.h`.
//!
//! The C++ writes a `fcp::client::ExampleQueryResult` proto. That proto is not
//! in the source tree, so [`ExampleQueryResultSink`] has the calls that the
//! serialization makes, and the caller implements it for the real proto.
//!
//! `base::TimeFormatAsIso8601` is the function `format_time` that the batch is
//! given. The batch is owned by one thread, so `requeue` takes the batch by
//! `Box<Self>`: it is consumed, and it can run only once.

use chromium_base::time::Time;

use crate::event_queue::{Entries, EventProto};

/// The calls of `fcp::client::ExampleQueryResult` that the serialization makes.
pub trait ExampleQueryResultSink {
    /// `set_result_source(PRIVATE_LOGGER)`.
    fn set_result_source_private_logger(&mut self);
    /// `mutable_stats()->set_output_rows_count()`.
    fn set_output_rows_count(&mut self, count: i32);
    /// `(*mutable_vector_data()->mutable_vectors())["entry"].mutable_bytes_values()->add_value()`.
    fn add_entry_bytes(&mut self, value: Vec<u8>);
    /// `(*mutable_vector_data()->mutable_vectors())["confidential_compute_event_time"].mutable_string_values()->add_value()`.
    fn add_event_time(&mut self, value: String);
}

/// Serializes `events` into `query_result` in the format expected by the
/// private logger example query.
pub fn serialize_events_to_query_result<E: EventProto>(
    events: &Entries<E>,
    query_result: &mut dyn ExampleQueryResultSink,
    format_time: fn(Time) -> String,
) {
    query_result.set_result_source_private_logger();
    query_result.set_output_rows_count(i32::try_from(events.len()).unwrap_or(i32::MAX));

    for entry in events {
        query_result.add_entry_bytes(entry.event.serialize_as_string());
        query_result.add_event_time(format_time(entry.timestamp));
    }
}

/// A snapshot of unsent events for a single population, detached from the
/// queue they were logged to. The batch is created on the main sequence, moved
/// to the thread pool where it serializes itself, and moved back to the main
/// sequence where it can be requeued if the upload failed. It is owned by
/// exactly one sequence at a time, so no synchronization is needed.
///
/// The interface is type-erased so that the upload machinery in
/// `PrivateInsightsService` can be shared across event proto types /
/// populations.
pub trait PendingEventsBatch {
    /// Number of events in the batch.
    fn size(&self) -> usize;

    /// Serializes the events into `query_result`.
    fn serialize_to_query_result(&self, query_result: &mut dyn ExampleQueryResultSink);

    /// Puts the events back into the queue they came from. Consumes the events;
    /// it can be called at most once.
    fn requeue(self: Box<Self>);
}

/// A callback that takes the events back. `Entries` is the batch's events.
pub type RequeueCallback<E> = Box<dyn FnOnce(Entries<E>)>;

/// `PendingEventsBatch` for a concrete event proto.
pub struct TypedPendingEventsBatch<E> {
    events: Entries<E>,
    /// `None` is a null callback, which makes `requeue` a CHECK failure.
    requeue: Option<RequeueCallback<E>>,
    format_time: fn(Time) -> String,
}

impl<E> TypedPendingEventsBatch<E> {
    pub fn new(
        events: Entries<E>,
        requeue: Option<RequeueCallback<E>>,
        format_time: fn(Time) -> String,
    ) -> Self {
        Self {
            events,
            requeue,
            format_time,
        }
    }
}

impl<E: EventProto> PendingEventsBatch for TypedPendingEventsBatch<E> {
    fn size(&self) -> usize {
        self.events.len()
    }

    fn serialize_to_query_result(&self, query_result: &mut dyn ExampleQueryResultSink) {
        serialize_events_to_query_result(&self.events, query_result, self.format_time);
    }

    fn requeue(self: Box<Self>) {
        let mut this = *self;
        let Some(callback) = this.requeue.take() else {
            panic!("CHECK(requeue_) failed: the batch has no requeue callback");
        };
        callback(std::mem::take(&mut this.events));
    }
}

#[cfg(test)]
mod tests;
