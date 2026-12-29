// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `histogram_signal_handler_unittest.cc`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s2::internal::database::signal_database::SignalDatabase;
use components_segmentation_platform_s2::internal::database::ukm_database::UkmDatabase;

use super::super::test_util::{
    test_hash, FakeHistogramRecorder, FakeSignalDatabase, FakeUkmDatabase,
    RecordingHistogramObserver,
};
use super::{HistogramSignalHandler, HistogramSignalHandlerObserver, RelevantHistograms};

const PROFILE_ID: &str = "1";
const EXPECTED_HISTOGRAM: &str = "some_histogram";
const EXPECTED_HISTOGRAM2: &str = "other_histogram";
const EXPECTED_HISTOGRAM3: &str = "another_histogram";

struct Fixture {
    db: Rc<RefCell<FakeSignalDatabase>>,
    ukm_db: Rc<RefCell<FakeUkmDatabase>>,
    recorder: Rc<FakeHistogramRecorder>,
    handler: HistogramSignalHandler,
}

impl Fixture {
    fn new() -> Self {
        let db = Rc::new(RefCell::new(FakeSignalDatabase::default()));
        let ukm_db = Rc::new(RefCell::new(FakeUkmDatabase::default()));
        let recorder = Rc::new(FakeHistogramRecorder::default());
        let db_dyn: Rc<RefCell<dyn SignalDatabase>> = db.clone();
        let ukm_dyn: Rc<RefCell<dyn UkmDatabase>> = ukm_db.clone();
        let handler =
            HistogramSignalHandler::new(PROFILE_ID, db_dyn, Some(ukm_dyn), recorder.clone());
        Fixture {
            db,
            ukm_db,
            recorder,
            handler,
        }
    }

    /// `SetupHistograms`: the first histogram as enum, the second as value.
    fn setup_histograms(&mut self) {
        let mut histograms = RelevantHistograms::new();
        histograms.insert((EXPECTED_HISTOGRAM.to_string(), SignalType::HISTOGRAM_ENUM));
        histograms.insert((EXPECTED_HISTOGRAM2.to_string(), SignalType::HISTOGRAM_VALUE));
        self.handler.set_relevant_histograms(&histograms);
    }

    /// `RunUntilIdle`: runs the write callbacks that are waiting.
    fn run_until_idle(&self) {
        self.db.borrow_mut().run_pending_writes(true);
    }

    fn writes(&self) -> Vec<(SignalType, u64, Option<i32>)> {
        self.db.borrow().writes.clone()
    }

    fn uma_metrics(&self) -> Vec<(String, SignalType, u64, i32)> {
        self.ukm_db.borrow().uma_metrics.clone()
    }
}

fn enum_pair(name: &str) -> (String, SignalType) {
    (name.to_string(), SignalType::HISTOGRAM_ENUM)
}

#[test]
fn histograms_are_recorded() {
    let mut fixture = Fixture::new();
    // Initialize and register the list of histograms we are listening to.
    fixture.handler.enable_metrics(true);
    fixture.setup_histograms();

    // A registered histogram sample is recorded.
    fixture.recorder.record(EXPECTED_HISTOGRAM, 1);
    fixture.run_until_idle();
    assert_eq!(
        fixture.writes(),
        vec![(
            SignalType::HISTOGRAM_ENUM,
            test_hash(EXPECTED_HISTOGRAM),
            Some(1)
        )]
    );
    assert_eq!(
        fixture.uma_metrics(),
        vec![(
            PROFILE_ID.to_string(),
            SignalType::HISTOGRAM_ENUM,
            test_hash(EXPECTED_HISTOGRAM),
            1
        )]
    );

    // An unrelated histogram sample is ignored.
    fixture.recorder.record("unrelated_histogram", 1);
    fixture.run_until_idle();
    assert_eq!(fixture.writes().len(), 1);
    assert_eq!(fixture.uma_metrics().len(), 1);

    // The relevant histograms change: the first one is no longer observed,
    // and the other two are.
    let mut histograms = RelevantHistograms::new();
    histograms.insert(enum_pair(EXPECTED_HISTOGRAM2));
    histograms.insert(enum_pair(EXPECTED_HISTOGRAM3));
    fixture.handler.set_relevant_histograms(&histograms);
    assert_eq!(fixture.recorder.observation_count(), 2);

    let writes_before = fixture.writes().len();
    fixture.recorder.record(EXPECTED_HISTOGRAM, 1);
    fixture.recorder.record(EXPECTED_HISTOGRAM2, 1);
    fixture.recorder.record(EXPECTED_HISTOGRAM3, 1);
    fixture.run_until_idle();
    let new_writes = &fixture.writes()[writes_before..];
    assert_eq!(
        new_writes,
        &[
            (
                SignalType::HISTOGRAM_ENUM,
                test_hash(EXPECTED_HISTOGRAM2),
                Some(1)
            ),
            (
                SignalType::HISTOGRAM_ENUM,
                test_hash(EXPECTED_HISTOGRAM3),
                Some(1)
            ),
        ]
    );
    let metrics = fixture.uma_metrics();
    assert_eq!(metrics.len(), 3);
    assert_eq!(metrics[1].2, test_hash(EXPECTED_HISTOGRAM2));
    assert_eq!(metrics[2].2, test_hash(EXPECTED_HISTOGRAM3));
}

#[test]
fn histogram_as_value_and_enum() {
    let mut fixture = Fixture::new();
    fixture.handler.enable_metrics(true);

    // The same histogram as enum and as value: the handler writes 2 samples.
    let mut histograms = RelevantHistograms::new();
    histograms.insert(enum_pair(EXPECTED_HISTOGRAM));
    histograms.insert((EXPECTED_HISTOGRAM.to_string(), SignalType::HISTOGRAM_VALUE));
    fixture.handler.set_relevant_histograms(&histograms);

    fixture.recorder.record(EXPECTED_HISTOGRAM, 1);
    fixture.run_until_idle();

    let hash = test_hash(EXPECTED_HISTOGRAM);
    let writes = fixture.writes();
    assert_eq!(writes.len(), 2);
    assert!(writes.contains(&(SignalType::HISTOGRAM_ENUM, hash, Some(1))));
    assert!(writes.contains(&(SignalType::HISTOGRAM_VALUE, hash, Some(1))));
    let metrics = fixture.uma_metrics();
    assert!(metrics.contains(&(PROFILE_ID.to_string(), SignalType::HISTOGRAM_ENUM, hash, 1)));
    assert!(metrics.contains(&(PROFILE_ID.to_string(), SignalType::HISTOGRAM_VALUE, hash, 1)));
}

#[test]
fn disable_metrics() {
    let mut fixture = Fixture::new();
    fixture.setup_histograms();

    // Metrics is disabled on startup.
    fixture.recorder.record(EXPECTED_HISTOGRAM, 1);
    fixture.run_until_idle();
    assert!(fixture.writes().is_empty());
    assert!(fixture.uma_metrics().is_empty());

    // Enable metrics.
    fixture.handler.enable_metrics(true);
    fixture.recorder.record(EXPECTED_HISTOGRAM, 1);
    fixture.run_until_idle();
    assert_eq!(fixture.writes().len(), 1);
    assert_eq!(fixture.uma_metrics().len(), 1);

    // Disable metrics again.
    fixture.handler.enable_metrics(false);
    fixture.recorder.record(EXPECTED_HISTOGRAM, 1);
    fixture.run_until_idle();
    assert_eq!(fixture.writes().len(), 1);
    assert_eq!(fixture.uma_metrics().len(), 1);

    // Enable metrics again.
    fixture.handler.enable_metrics(true);
    fixture.recorder.record(EXPECTED_HISTOGRAM, 1);
    fixture.run_until_idle();
    assert_eq!(fixture.writes().len(), 2);
    assert_eq!(fixture.uma_metrics().len(), 2);
}

#[test]
fn observers_notified() {
    let mut fixture = Fixture::new();
    fixture.handler.enable_metrics(true);
    fixture.setup_histograms();
    fixture.db.borrow_mut().run_writes_immediately = true;

    let observer = Rc::new(RecordingHistogramObserver::default());
    let observer_dyn: Rc<dyn HistogramSignalHandlerObserver> = observer.clone();
    fixture.handler.add_observer(&observer_dyn);

    // A registered histogram sample notifies the observer.
    fixture.recorder.record(EXPECTED_HISTOGRAM, 1);
    assert_eq!(
        *observer.calls.borrow(),
        vec![(EXPECTED_HISTOGRAM.to_string(), 1)]
    );

    fixture.handler.remove_observer(&observer_dyn);
    fixture.recorder.record(EXPECTED_HISTOGRAM, 1);
    assert_eq!(observer.calls.borrow().len(), 1);
}

#[test]
fn relevant_histograms_are_a_set_of_pairs() {
    let mut fixture = Fixture::new();
    let histograms: BTreeSet<(String, SignalType)> =
        [enum_pair(EXPECTED_HISTOGRAM)].into_iter().collect();
    fixture.handler.set_relevant_histograms(&histograms);
    fixture.handler.set_relevant_histograms(&histograms);
    assert_eq!(fixture.recorder.observation_count(), 1);
}
