// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `components/metrics/structured/lib/event_storage.h`: the interface of the
//! storage of structured metrics events.
//!
//! The C++ template takes the event type `T` and a container template, which
//! defaults to `RepeatedPtrField`. Here the container is the type parameter `C`,
//! which defaults to `Vec<T>`.

use chromium_proto::components::metrics::structured::proto::event_storage::EventsProto;

/// Storage for structured metrics events. Events are added, taken out for
/// upload, and counted.
pub trait EventStorage<T, C = Vec<T>> {
    /// Returns whether the storage is ready to be used. It is ready by default.
    fn is_ready(&self) -> bool {
        true
    }

    /// Called when the storage is ready. Does nothing by default.
    fn on_ready(&mut self) {}

    /// Adds a new event to be stored.
    fn add_event(&mut self, event: T);

    /// Removes the events from the storage. The removed events are passed to
    /// `consumer`. The consumer may be called asynchronously.
    fn take_events(&mut self, consumer: Box<dyn FnOnce(C)>);

    /// The number of events that have been recorded.
    fn recorded_events_count(&self) -> i32;

    /// Returns whether events have been stored.
    fn has_events(&self) -> bool {
        self.recorded_events_count() > 0
    }

    /// Deletes all events.
    fn purge(&mut self);

    /// Copies the events out of the storage into `events_proto`. Does nothing by
    /// default.
    fn copy_events(&self, _events_proto: &mut EventsProto) {}

    /// Adds a batch of events. This is a temporary API for external metrics.
    /// Does nothing by default.
    fn add_batch_events(&mut self, _events: &C) {}
}
