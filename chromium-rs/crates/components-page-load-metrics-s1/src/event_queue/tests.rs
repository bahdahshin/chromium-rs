// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `event_queue`, ported from `event_queue_unittest.cc`. The C++
//! tests use the protos `ContextualCueLogEvent` and `StorageAccessLogEvent`,
//! which are not in the crate, so the fakes below stand in for them: a cue
//! event with a `cue_id` and a storage access event with a `domain`.
//! `MOCK_TIME` becomes a `TestClock`, and `HistogramTester` becomes the
//! `Histograms` that the queues record into.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, TimeDelta};

use super::{Entries, EventProto, EventQueue};

const PREFIX: &str = "PrivateMetrics.PrivateInsights.TestEvents";
const QUEUED_COUNT_HISTOGRAM: &str =
    "PrivateMetrics.PrivateInsights.TestEvents.Logging.QueuedCount";
const REMOVED_COUNT_HISTOGRAM: &str =
    "PrivateMetrics.PrivateInsights.TestEvents.Logging.RemovedCount";
const REQUEUED_COUNT_HISTOGRAM: &str =
    "PrivateMetrics.PrivateInsights.TestEvents.Requeuing.RequeuedCount";
const DROPPED_COUNT_HISTOGRAM: &str =
    "PrivateMetrics.PrivateInsights.TestEvents.Requeuing.DroppedCount";

/// Stands in for `events::ContextualCueLogEvent`.
#[derive(Clone, Debug, Default, PartialEq)]
struct CueEvent {
    cue_id: String,
}

impl EventProto for CueEvent {
    fn serialize_as_string(&self) -> Vec<u8> {
        self.cue_id.as_bytes().to_vec()
    }
}

/// Stands in for `events::StorageAccessLogEvent`.
#[derive(Clone, Debug, Default, PartialEq)]
struct StorageAccessEvent {
    domain: String,
}

impl EventProto for StorageAccessEvent {
    fn serialize_as_string(&self) -> Vec<u8> {
        self.domain.as_bytes().to_vec()
    }
}

fn make_cue_event(cue_id: &str) -> CueEvent {
    CueEvent {
        cue_id: cue_id.to_owned(),
    }
}

/// Returns the cue ids of `entries`, oldest first.
fn cue_ids(entries: &Entries<CueEvent>) -> Vec<String> {
    entries
        .iter()
        .map(|entry| entry.event.cue_id.clone())
        .collect()
}

fn ids(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

/// `HistogramTester::ExpectUniqueSample`.
fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64, count: usize) {
    assert_eq!(histograms.total(name), count, "total count of {name}");
    assert_eq!(
        histograms.count(name, sample),
        count,
        "count of {sample} in {name}"
    );
}

/// `HistogramTester::ExpectBucketCount`.
fn expect_bucket_count(histograms: &Histograms, name: &str, sample: i64, count: usize) {
    assert_eq!(
        histograms.count(name, sample),
        count,
        "count of {sample} in {name}"
    );
}

/// `HistogramTester::ExpectTotalCount`.
fn expect_total_count(histograms: &Histograms, name: &str, count: usize) {
    assert_eq!(histograms.total(name), count, "total count of {name}");
}

struct Fixture {
    clock: TestClock,
    histograms: Histograms,
    queue: EventQueue<CueEvent>,
}

fn fixture() -> Fixture {
    let clock = TestClock::default();
    let histograms = Histograms::default();
    let queue = EventQueue::new(
        PREFIX,
        Rc::new(clock.clone()) as Rc<dyn Clock>,
        histograms.clone(),
    );
    Fixture {
        clock,
        histograms,
        queue,
    }
}

#[test]
fn starts_empty() {
    let f = fixture();
    assert!(f.queue.empty());
    assert_eq!(f.queue.size(), 0);
    assert!(f.queue.entries().is_empty());
}

#[test]
fn push_appends_and_stamps_time() {
    let f = fixture();
    let time1 = f.clock.now();
    f.queue.push(make_cue_event("cue_1"), 10);

    f.clock.advance(TimeDelta::from_minutes(5));
    let time2 = f.clock.now();
    f.queue.push(make_cue_event("cue_2"), 10);

    assert_eq!(f.queue.size(), 2);
    assert_eq!(cue_ids(&f.queue.entries()), ids(&["cue_1", "cue_2"]));
    assert_eq!(f.queue.entries()[0].timestamp, time1);
    assert_eq!(f.queue.entries()[1].timestamp, time2);

    expect_bucket_count(&f.histograms, QUEUED_COUNT_HISTOGRAM, 1, 1);
    expect_bucket_count(&f.histograms, QUEUED_COUNT_HISTOGRAM, 2, 1);
    expect_total_count(&f.histograms, REMOVED_COUNT_HISTOGRAM, 0);
}

#[test]
fn push_evicts_oldest_beyond_max_events() {
    let f = fixture();
    f.queue.push(make_cue_event("cue_1"), 2);
    f.queue.push(make_cue_event("cue_2"), 2);
    f.queue.push(make_cue_event("cue_3"), 2);

    assert_eq!(cue_ids(&f.queue.entries()), ids(&["cue_2", "cue_3"]));
    expect_bucket_count(&f.histograms, QUEUED_COUNT_HISTOGRAM, 2, 2);
    expect_unique_sample(&f.histograms, REMOVED_COUNT_HISTOGRAM, 1, 1);
}

#[test]
fn push_evicts_multiple_when_max_events_shrinks() {
    let f = fixture();
    f.queue.push(make_cue_event("cue_1"), 10);
    f.queue.push(make_cue_event("cue_2"), 10);
    f.queue.push(make_cue_event("cue_3"), 10);

    // A smaller cap on a later push (e.g. a Finch param change) evicts as many
    // of the oldest events as needed.
    f.queue.push(make_cue_event("cue_4"), 2);

    assert_eq!(cue_ids(&f.queue.entries()), ids(&["cue_3", "cue_4"]));
    expect_unique_sample(&f.histograms, REMOVED_COUNT_HISTOGRAM, 2, 1);
}

// `max_events` comes from a Finch param, which could be misconfigured to zero
// or a negative value. Both must keep nothing rather than crash.
#[test]
fn push_with_non_positive_max_events_keeps_nothing() {
    let f = fixture();
    f.queue.push(make_cue_event("cue_1"), 0);
    assert!(f.queue.empty());
    expect_bucket_count(&f.histograms, REMOVED_COUNT_HISTOGRAM, 1, 1);
    expect_bucket_count(&f.histograms, QUEUED_COUNT_HISTOGRAM, 0, 1);

    f.queue.push(make_cue_event("cue_2"), -1);
    assert!(f.queue.empty());
    expect_bucket_count(&f.histograms, REMOVED_COUNT_HISTOGRAM, 1, 2);
    expect_bucket_count(&f.histograms, QUEUED_COUNT_HISTOGRAM, 0, 2);

    // A negative cap on a non-empty queue evicts everything that was there.
    f.queue.push(make_cue_event("cue_3"), 10);
    f.queue.push(make_cue_event("cue_4"), 10);
    f.queue.push(make_cue_event("cue_5"), -5);
    assert!(f.queue.empty());
    expect_bucket_count(&f.histograms, REMOVED_COUNT_HISTOGRAM, 3, 1);
}

#[test]
fn requeue_with_non_positive_max_events_drops_everything() {
    let f = fixture();
    f.queue.push(make_cue_event("cue_1"), 10);
    f.queue.push(make_cue_event("cue_2"), 10);
    let in_flight = f.queue.take_all();

    f.queue.requeue(in_flight, -1);
    assert!(f.queue.empty());
    expect_unique_sample(&f.histograms, REQUEUED_COUNT_HISTOGRAM, 0, 1);
    expect_unique_sample(&f.histograms, DROPPED_COUNT_HISTOGRAM, 2, 1);
}

#[test]
fn take_all_detaches_and_leaves_queue_reusable() {
    let f = fixture();
    f.queue.push(make_cue_event("cue_1"), 10);
    f.queue.push(make_cue_event("cue_2"), 10);

    let taken = f.queue.take_all();
    assert_eq!(cue_ids(&taken), ids(&["cue_1", "cue_2"]));
    assert!(f.queue.empty());

    // The queue keeps working after being drained.
    f.queue.push(make_cue_event("cue_3"), 10);
    assert_eq!(cue_ids(&f.queue.entries()), ids(&["cue_3"]));
    assert_eq!(cue_ids(&f.queue.take_all()), ids(&["cue_3"]));

    // TakeAll() on an empty queue returns an empty batch.
    assert!(f.queue.empty());
    assert!(f.queue.take_all().is_empty());
}

#[test]
fn take_all_does_not_record_histograms() {
    let f = fixture();
    f.queue.push(make_cue_event("cue_1"), 10);
    expect_total_count(&f.histograms, QUEUED_COUNT_HISTOGRAM, 1);

    let _ = f.queue.take_all();
    expect_total_count(&f.histograms, QUEUED_COUNT_HISTOGRAM, 1);
    expect_total_count(&f.histograms, REMOVED_COUNT_HISTOGRAM, 0);
    expect_total_count(&f.histograms, REQUEUED_COUNT_HISTOGRAM, 0);
    expect_total_count(&f.histograms, DROPPED_COUNT_HISTOGRAM, 0);
}

#[test]
fn requeue_empty_is_no_op() {
    let f = fixture();
    f.queue.push(make_cue_event("cue_1"), 10);

    f.queue.requeue(Entries::new(), 10);

    assert_eq!(cue_ids(&f.queue.entries()), ids(&["cue_1"]));
    expect_total_count(&f.histograms, REQUEUED_COUNT_HISTOGRAM, 0);
    expect_total_count(&f.histograms, DROPPED_COUNT_HISTOGRAM, 0);
}

#[test]
fn requeue_prepends_preserving_order() {
    let f = fixture();
    f.queue.push(make_cue_event("cue_1"), 10);
    f.queue.push(make_cue_event("cue_2"), 10);
    let in_flight = f.queue.take_all();

    // New events arrive while the batch is in flight.
    f.queue.push(make_cue_event("cue_3"), 10);
    f.queue.push(make_cue_event("cue_4"), 10);

    f.queue.requeue(in_flight, 10);

    assert_eq!(
        cue_ids(&f.queue.entries()),
        ids(&["cue_1", "cue_2", "cue_3", "cue_4"])
    );
    expect_unique_sample(&f.histograms, REQUEUED_COUNT_HISTOGRAM, 2, 1);
    expect_unique_sample(&f.histograms, DROPPED_COUNT_HISTOGRAM, 0, 1);
}

#[test]
fn requeue_drops_oldest_when_exceeding_max_events() {
    let f = fixture();
    f.queue.push(make_cue_event("cue_1"), 2);
    f.queue.push(make_cue_event("cue_2"), 2);
    let in_flight = f.queue.take_all();

    f.queue.push(make_cue_event("cue_3"), 2);

    f.queue.requeue(in_flight, 2);

    // Only one slot is free; the newest in-flight event ("cue_2") takes it and
    // the oldest ("cue_1") is dropped.
    assert_eq!(cue_ids(&f.queue.entries()), ids(&["cue_2", "cue_3"]));
    expect_unique_sample(&f.histograms, REQUEUED_COUNT_HISTOGRAM, 1, 1);
    expect_unique_sample(&f.histograms, DROPPED_COUNT_HISTOGRAM, 1, 1);
}

#[test]
fn requeue_into_full_queue_drops_everything() {
    let f = fixture();
    f.queue.push(make_cue_event("cue_1"), 1);
    let in_flight = f.queue.take_all();

    f.queue.push(make_cue_event("cue_2"), 1);

    f.queue.requeue(in_flight, 1);

    assert_eq!(cue_ids(&f.queue.entries()), ids(&["cue_2"]));
    expect_unique_sample(&f.histograms, REQUEUED_COUNT_HISTOGRAM, 0, 1);
    expect_unique_sample(&f.histograms, DROPPED_COUNT_HISTOGRAM, 1, 1);
}

#[test]
fn weak_ptr_invalidated_on_destruction() {
    let clock = TestClock::default();
    let histograms = Histograms::default();
    let queue = Rc::new(EventQueue::<CueEvent>::new(
        PREFIX,
        Rc::new(clock) as Rc<dyn Clock>,
        histograms,
    ));
    let weak = queue.get_weak_ptr();
    assert!(weak.upgrade().is_some());

    queue.push(make_cue_event("cue_1"), 10);
    let in_flight = queue.take_all();
    assert_eq!(in_flight.len(), 1);

    // Mirrors the upload pipeline: the owner goes away while a batch is in
    // flight, so the requeue callback must observe an invalid WeakPtr.
    drop(queue);
    assert!(weak.upgrade().is_none());
}

// Two populations with different event protos each own an independent queue
// with independent histograms.
#[test]
fn queues_for_different_protos_are_independent() {
    let f = fixture();
    let storage_access_queue: EventQueue<StorageAccessEvent> = EventQueue::new(
        "PrivateMetrics.PrivateInsights.StorageAccessEvents",
        Rc::new(f.clock.clone()) as Rc<dyn Clock>,
        f.histograms.clone(),
    );

    storage_access_queue.push(
        StorageAccessEvent {
            domain: "example.com".to_owned(),
        },
        1,
    );
    storage_access_queue.push(StorageAccessEvent::default(), 1);

    f.queue.push(make_cue_event("cue_1"), 10);

    assert_eq!(f.queue.size(), 1);
    assert_eq!(storage_access_queue.size(), 1);

    expect_unique_sample(&f.histograms, QUEUED_COUNT_HISTOGRAM, 1, 1);
    expect_total_count(&f.histograms, REMOVED_COUNT_HISTOGRAM, 0);
    expect_bucket_count(
        &f.histograms,
        "PrivateMetrics.PrivateInsights.StorageAccessEvents.Logging.QueuedCount",
        1,
        2,
    );
    expect_unique_sample(
        &f.histograms,
        "PrivateMetrics.PrivateInsights.StorageAccessEvents.Logging.RemovedCount",
        1,
        1,
    );
}
