// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/private_insights/event_queue.h`.
//!
//! The C++ class is a template over the event proto. Here `E` is any type that
//! implements [`EventProto`], which is the one call the queue and the upload
//! code make on a proto (`SerializeAsString()`). The proto types of
//! `components/private_insights/events` are not in the crate, so the tests use
//! their own event types.
//!
//! The C++ `base::WeakPtr` is `std::rc::Weak`: the queue is handed out as an
//! `Rc`, and `get_weak_ptr` takes `self: &Rc<Self>`. The methods take `&self`,
//! and the entries sit in a `RefCell`, so that a `Weak` can still reach the
//! queue. The queue is bound to one thread, as the C++ is bound to one
//! sequence.
//!
//! The histograms go to the `Histograms` that the caller passes in, and the
//! time stamps come from the `Clock` that the caller passes in.

use std::cell::{Ref, RefCell};
use std::collections::VecDeque;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time};

/// The proto of one event. `serialize_as_string` is the C++
/// `SerializeAsString()`, which gives binary data.
pub trait EventProto {
    fn serialize_as_string(&self) -> Vec<u8>;
}

/// `EventQueue<EventProto>::Entry`: an event with the time it was pushed.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry<E> {
    pub timestamp: Time,
    pub event: E,
}

/// `EventQueue<EventProto>::Entries`.
pub type Entries<E> = VecDeque<Entry<E>>;

/// A bounded FIFO of timestamped events awaiting upload for a single
/// population. Each population owns one queue for its own `EventProto`, so the
/// upload machinery can treat populations uniformly while each population keeps
/// its own events, capacity and health histograms.
///
/// `histogram_prefix` names the population's health histograms, e.g.
/// "PrivateMetrics.PrivateInsights.ContextualCueEvents". The queue records:
///   <prefix>.Logging.QueuedCount       size after every Push()
///   <prefix>.Logging.RemovedCount      events evicted by a Push() (if any)
///   <prefix>.Requeuing.RequeuedCount   events put back by a Requeue()
///   <prefix>.Requeuing.DroppedCount    events that didn't fit on Requeue()
pub struct EventQueue<E> {
    queued_count_histogram: String,
    removed_count_histogram: String,
    requeued_count_histogram: String,
    dropped_count_histogram: String,

    entries: RefCell<Entries<E>>,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
}

/// `saturated_cast<size_t>(max_events)`: a negative value becomes 0.
fn capacity_of(max_events: i32) -> usize {
    usize::try_from(max_events).unwrap_or(0)
}

impl<E> EventQueue<E> {
    pub fn new(histogram_prefix: &str, clock: Rc<dyn Clock>, histograms: Histograms) -> Self {
        Self {
            queued_count_histogram: format!("{histogram_prefix}.Logging.QueuedCount"),
            removed_count_histogram: format!("{histogram_prefix}.Logging.RemovedCount"),
            requeued_count_histogram: format!("{histogram_prefix}.Requeuing.RequeuedCount"),
            dropped_count_histogram: format!("{histogram_prefix}.Requeuing.DroppedCount"),
            entries: RefCell::new(VecDeque::new()),
            clock,
            histograms,
        }
    }

    /// Appends `event`, stamped with the current time, then evicts from the
    /// front until the queue holds at most `max_events` entries. A non-positive
    /// `max_events` (e.g. a misconfigured Finch param) keeps nothing.
    pub fn push(&self, event: E, max_events: i32) {
        let mut entries = self.entries.borrow_mut();
        entries.push_back(Entry {
            timestamp: self.clock.now(),
            event,
        });
        let capacity = capacity_of(max_events);
        let mut removed_count: i64 = 0;
        while entries.len() > capacity {
            entries.pop_front();
            removed_count += 1;
        }
        let queued_count = entries.len();
        drop(entries);

        if removed_count > 0 {
            self.histograms
                .record(&self.removed_count_histogram, removed_count);
        }
        self.histograms.record(
            &self.queued_count_histogram,
            i64::try_from(queued_count).unwrap_or(i64::MAX),
        );
    }

    /// Detaches and returns every entry, leaving the queue empty and ready for
    /// new events.
    pub fn take_all(&self) -> Entries<E> {
        std::mem::take(&mut *self.entries.borrow_mut())
    }

    /// Prepends `events` (preserving their original order) without letting the
    /// queue grow beyond `max_events`. Events that don't fit are dropped, oldest
    /// first. Records nothing if `events` is empty. A non-positive `max_events`
    /// drops everything.
    pub fn requeue(&self, mut events: Entries<E>, max_events: i32) {
        if events.is_empty() {
            return;
        }

        let capacity = capacity_of(max_events);
        let mut requeued_count: i64 = 0;
        {
            let mut entries = self.entries.borrow_mut();
            while !events.is_empty() && entries.len() < capacity {
                if let Some(event) = events.pop_back() {
                    entries.push_front(event);
                    requeued_count += 1;
                }
            }
        }
        let dropped_count = i64::try_from(events.len()).unwrap_or(i64::MAX);

        self.histograms
            .record(&self.requeued_count_histogram, requeued_count);
        self.histograms
            .record(&self.dropped_count_histogram, dropped_count);
    }

    pub fn size(&self) -> usize {
        self.entries.borrow().len()
    }

    pub fn empty(&self) -> bool {
        self.entries.borrow().is_empty()
    }

    /// Read-only view of the queued entries, oldest first.
    pub fn entries(&self) -> Ref<'_, Entries<E>> {
        self.entries.borrow()
    }

    /// `GetWeakPtr()`: a weak handle that stops upgrading when the queue is
    /// dropped.
    pub fn get_weak_ptr(self: &Rc<Self>) -> Weak<Self> {
        Rc::downgrade(self)
    }
}

#[cfg(test)]
mod tests;
