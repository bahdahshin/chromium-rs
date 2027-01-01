// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `pending_events_batch`. The C++ has no unit test file for it. These
//! check the serialization calls and the requeue through a fake proto.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::Time;

use super::*;
use crate::event_queue::Entry;

#[derive(Clone, Debug, Default, PartialEq)]
struct Event {
    name: String,
}

impl EventProto for Event {
    fn serialize_as_string(&self) -> Vec<u8> {
        self.name.as_bytes().to_vec()
    }
}

#[derive(Debug, Default)]
struct RecordingSink {
    calls: Vec<String>,
    entries: Vec<Vec<u8>>,
    times: Vec<String>,
}

impl ExampleQueryResultSink for RecordingSink {
    fn set_result_source_private_logger(&mut self) {
        self.calls.push("source".to_owned());
    }
    fn set_output_rows_count(&mut self, count: i32) {
        self.calls.push(format!("rows {count}"));
    }
    fn add_entry_bytes(&mut self, value: Vec<u8>) {
        self.entries.push(value);
    }
    fn add_event_time(&mut self, value: String) {
        self.times.push(value);
    }
}

fn format_time(time: Time) -> String {
    format!("time {}", time.to_time_t())
}

fn entry(name: &str, secs: i64) -> Entry<Event> {
    Entry {
        timestamp: Time::from_time_t(secs),
        event: Event {
            name: name.to_owned(),
        },
    }
}

#[test]
fn serialize_writes_source_count_entries_and_times() {
    let events: Entries<Event> = VecDeque::from([entry("a", 1), entry("b", 2)]);
    let mut sink = RecordingSink::default();

    serialize_events_to_query_result(&events, &mut sink, format_time);

    assert_eq!(sink.calls, ["source", "rows 2"]);
    assert_eq!(sink.entries, [b"a".to_vec(), b"b".to_vec()]);
    assert_eq!(sink.times, ["time 1", "time 2"]);
}

#[test]
fn typed_batch_reports_size_and_serializes() {
    let events: Entries<Event> = VecDeque::from([entry("a", 1)]);
    let batch: Box<dyn PendingEventsBatch> =
        Box::new(TypedPendingEventsBatch::new(events, None, format_time));
    assert_eq!(batch.size(), 1);

    let mut sink = RecordingSink::default();
    batch.serialize_to_query_result(&mut sink);
    assert_eq!(sink.calls, ["source", "rows 1"]);
}

#[test]
fn requeue_hands_back_the_events_once() {
    let requeued: Rc<RefCell<Option<Entries<Event>>>> = Rc::new(RefCell::new(None));
    let out = Rc::clone(&requeued);
    let events: Entries<Event> = VecDeque::from([entry("a", 1), entry("b", 2)]);
    let batch: Box<dyn PendingEventsBatch> = Box::new(TypedPendingEventsBatch::new(
        events,
        Some(Box::new(move |events| {
            *out.borrow_mut() = Some(events);
        })),
        format_time,
    ));

    batch.requeue();

    let requeued = requeued.borrow();
    let requeued = requeued.as_ref().expect("requeue callback ran");
    assert_eq!(requeued.len(), 2);
    assert_eq!(requeued[0].event.name, "a");
    assert_eq!(requeued[1].event.name, "b");
}

#[test]
#[should_panic]
fn requeue_without_callback_fails() {
    let events: Entries<Event> = VecDeque::from([entry("a", 1)]);
    let batch: Box<dyn PendingEventsBatch> =
        Box::new(TypedPendingEventsBatch::new(events, None, format_time));
    batch.requeue();
}
