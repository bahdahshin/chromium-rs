// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/ash/arc/tracing/arc_value_event_trimmer.h` and `.cc`.
//!
//! The C++ class keeps a pointer to the event list. Here the trimmer borrows
//! the list mutably for as long as it lives, and [`ArcValueEventTrimmer::events`]
//! reads it while the trimmer exists.

use crate::arc_value_event::{ArcValueEvent, ArcValueEventType, ValueEvents};

/// Helper that prevents adding events with the same value.
///
/// For example event values (value:timestamp)
/// `1:100 2:101 2:102 2:103 2:104 1:105 2:106`
/// would be trimmed to
/// `1:100 2:101 2:104 1:105 2:106`.
///
/// The last trimmed event of a run of equal values is added when the value
/// changes, or when the trimmer is dropped.
pub struct ArcValueEventTrimmer<'a> {
    events: &'a mut ValueEvents,
    r#type: ArcValueEventType,
    /// Indicate if this is first event that would never be trimmed.
    first_event: bool,
    /// Set to true in case last event was trimmed.
    was_trimmed: bool,
    /// Timestamp of the last trimmed event.
    last_trimmed_timestamp: i64,
    /// Value of the last event.
    last_value: i32,
}

impl<'a> ArcValueEventTrimmer<'a> {
    /// Creates a trimmer that adds events of `type` to `events`.
    pub fn new(events: &'a mut ValueEvents, r#type: ArcValueEventType) -> Self {
        Self {
            events,
            r#type,
            first_event: true,
            was_trimmed: false,
            last_trimmed_timestamp: 0,
            last_value: 0,
        }
    }

    /// The events of the list, including the ones added by this trimmer.
    pub fn events(&self) -> &ValueEvents {
        self.events
    }

    /// May be add the next event, in case it is not trimmed out.
    pub fn maybe_add(&mut self, timestamp: i64, value: i32) {
        if !self.first_event && self.last_value == value {
            self.last_trimmed_timestamp = timestamp;
            self.was_trimmed = true;
            return;
        }

        self.flush();
        self.events
            .push(ArcValueEvent::new(timestamp, self.r#type, value));
        self.last_value = value;
        self.first_event = false;
        self.was_trimmed = false;
    }

    /// Resets values it they represent the constant `value`. That is the case
    /// when the list holds exactly one event with `value`: the list is then
    /// emptied.
    pub fn reset_if_constant(&mut self, value: i32) {
        let is_constant = match self.events.as_slice() {
            [only] => only.value == value,
            _ => false,
        };
        if !is_constant {
            return;
        }
        self.was_trimmed = false;
        self.events.clear();
    }

    /// In case value has changed, insert last trimmed value.
    fn flush(&mut self) {
        if self.was_trimmed {
            self.events.push(ArcValueEvent::new(
                self.last_trimmed_timestamp,
                self.r#type,
                self.last_value,
            ));
        }
        self.was_trimmed = false;
    }
}

impl Drop for ArcValueEventTrimmer<'_> {
    fn drop(&mut self) {
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Type = ArcValueEventType;

    fn event(timestamp: i64, value: i32) -> ArcValueEvent {
        ArcValueEvent::new(timestamp, Type::MemUsed, value)
    }

    #[test]
    fn trimmer() {
        let mut events = ValueEvents::new();
        {
            let mut trimmer = ArcValueEventTrimmer::new(&mut events, Type::MemUsed);
            trimmer.maybe_add(100 /* timestamp */, 1 /* value */);
            assert_eq!(trimmer.events().len(), 1);
            assert_eq!(trimmer.events().first(), Some(&event(100, 1)));

            trimmer.maybe_add(101, 2);
            assert_eq!(trimmer.events().len(), 2);
            assert_eq!(trimmer.events().get(1), Some(&event(101, 2)));

            trimmer.maybe_add(102, 2);
            assert_eq!(trimmer.events().len(), 2);
            trimmer.maybe_add(103, 2);
            assert_eq!(trimmer.events().len(), 2);
            trimmer.maybe_add(104, 2);
            assert_eq!(trimmer.events().len(), 2);

            trimmer.maybe_add(105, 1);
            assert_eq!(trimmer.events().len(), 4);
            assert_eq!(trimmer.events().get(2), Some(&event(104, 2)));
            assert_eq!(trimmer.events().get(3), Some(&event(105, 1)));

            trimmer.maybe_add(106, 2);
            assert_eq!(trimmer.events().len(), 5);
            assert_eq!(trimmer.events().get(4), Some(&event(106, 2)));

            trimmer.maybe_add(107, 2);
            assert_eq!(trimmer.events().len(), 5);
        }
        // Check auto-close, last trimmed is added.
        assert_eq!(events.len(), 6);
        assert_eq!(events.get(5), Some(&event(107, 2)));
    }

    #[test]
    fn trimmer_reset_constant() {
        let mut events = ValueEvents::new();
        {
            let mut trimmer = ArcValueEventTrimmer::new(&mut events, Type::MemUsed);
            trimmer.maybe_add(100 /* timestamp */, 0 /* value */);
            trimmer.maybe_add(200 /* timestamp */, 0 /* value */);
            assert_eq!(trimmer.events().len(), 1);

            trimmer.reset_if_constant(1 /* value */);
            assert_eq!(trimmer.events().len(), 1);

            trimmer.reset_if_constant(0 /* value */);
            assert!(trimmer.events().is_empty());
        }
        // Flush does not change latest state.
        assert!(events.is_empty());
    }

    #[test]
    fn reset_constant_ignores_longer_lists() {
        let mut events = ValueEvents::new();
        {
            let mut trimmer = ArcValueEventTrimmer::new(&mut events, Type::MemUsed);
            trimmer.maybe_add(1, 5);
            trimmer.maybe_add(2, 6);
            trimmer.reset_if_constant(6);
            assert_eq!(trimmer.events().len(), 2);
        }
        assert_eq!(events.len(), 2);
    }

    #[test]
    fn drop_adds_the_last_trimmed_event_of_a_run() {
        let mut events = ValueEvents::new();
        {
            let mut trimmer = ArcValueEventTrimmer::new(&mut events, Type::SwapWait);
            trimmer.maybe_add(10, 4);
            trimmer.maybe_add(11, 4);
            trimmer.maybe_add(12, 4);
        }
        assert_eq!(
            events,
            vec![
                ArcValueEvent::new(10, Type::SwapWait, 4),
                ArcValueEvent::new(12, Type::SwapWait, 4)
            ]
        );
    }
}
