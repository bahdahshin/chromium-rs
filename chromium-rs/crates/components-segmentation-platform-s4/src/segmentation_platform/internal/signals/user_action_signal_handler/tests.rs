// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `user_action_signal_handler_unittest.cc`.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::rc::Rc;

use chromium_base::time::TimeTicks;
use chromium_proto::components::segmentation_platform::public::proto::types::SignalType;
use components_segmentation_platform_s1::internal::metadata::metadata_writer::MetricNameHasher;
use components_segmentation_platform_s2::internal::database::signal_database::SignalDatabase;
use components_segmentation_platform_s2::internal::database::ukm_database::UkmDatabase;

use super::super::test_util::{
    test_hash, FakeSignalDatabase, FakeUkmDatabase, FakeUserActionRecorder, TestHasher,
};
use super::UserActionSignalHandler;

const PROFILE_ID: &str = "12";
const EXPECTED_USER_ACTION: &str = "some_event";

struct Fixture {
    db: Rc<RefCell<FakeSignalDatabase>>,
    ukm_db: Rc<RefCell<FakeUkmDatabase>>,
    recorder: Rc<FakeUserActionRecorder>,
    handler: UserActionSignalHandler,
}

impl Fixture {
    fn new() -> Self {
        let db = Rc::new(RefCell::new(FakeSignalDatabase::default()));
        let ukm_db = Rc::new(RefCell::new(FakeUkmDatabase::default()));
        // The test task environment has a task runner for recording actions.
        let recorder = Rc::new(FakeUserActionRecorder::new(true));
        let db_dyn: Rc<RefCell<dyn SignalDatabase>> = db.clone();
        let ukm_dyn: Rc<RefCell<dyn UkmDatabase>> = ukm_db.clone();
        let hasher: Rc<dyn MetricNameHasher> = Rc::new(TestHasher);
        let handler = UserActionSignalHandler::new(
            PROFILE_ID,
            db_dyn,
            Some(ukm_dyn),
            recorder.clone(),
            hasher,
        );
        Fixture {
            db,
            ukm_db,
            recorder,
            handler,
        }
    }

    /// `SetupUserActions`: the expected action is relevant.
    fn setup_user_actions(&mut self) {
        let mut actions = BTreeSet::new();
        actions.insert(test_hash(EXPECTED_USER_ACTION));
        self.handler.set_relevant_user_actions(actions);
    }

    fn writes(&self) -> Vec<(SignalType, u64, Option<i32>)> {
        self.db.borrow().writes.clone()
    }

    fn uma_metrics(&self) -> Vec<(String, SignalType, u64, i32)> {
        self.ukm_db.borrow().uma_metrics.clone()
    }
}

#[test]
fn user_actions_are_recorded() {
    let mut fixture = Fixture::new();
    // Initialize and register the list of user actions we are listening to.
    fixture.handler.enable_metrics(true);
    fixture.setup_user_actions();

    // A registered user action is recorded.
    fixture
        .recorder
        .record_computed_action_at(EXPECTED_USER_ACTION, TimeTicks::default());
    assert_eq!(
        fixture.writes(),
        vec![(
            SignalType::USER_ACTION,
            test_hash(EXPECTED_USER_ACTION),
            None
        )]
    );
    assert_eq!(
        fixture.uma_metrics(),
        vec![(
            PROFILE_ID.to_string(),
            SignalType::USER_ACTION,
            test_hash(EXPECTED_USER_ACTION),
            0
        )]
    );

    // An unrelated user action is ignored.
    fixture
        .recorder
        .record_computed_action_at("unrelated_event", TimeTicks::default());
    assert_eq!(fixture.writes().len(), 1);
    assert_eq!(fixture.uma_metrics().len(), 1);
}

#[test]
fn disable_metrics() {
    let mut fixture = Fixture::new();
    fixture.setup_user_actions();
    let time = TimeTicks::default();

    // Metrics is disabled on startup.
    fixture
        .recorder
        .record_computed_action_at(EXPECTED_USER_ACTION, time);
    assert!(fixture.writes().is_empty());
    assert!(fixture.uma_metrics().is_empty());

    // Enable metrics.
    fixture.handler.enable_metrics(true);
    fixture
        .recorder
        .record_computed_action_at(EXPECTED_USER_ACTION, time);
    assert_eq!(fixture.writes().len(), 1);
    assert_eq!(fixture.uma_metrics().len(), 1);

    // Disable metrics again.
    fixture.handler.enable_metrics(false);
    fixture
        .recorder
        .record_computed_action_at(EXPECTED_USER_ACTION, time);
    assert_eq!(fixture.writes().len(), 1);
    assert_eq!(fixture.uma_metrics().len(), 1);

    // Enable metrics again.
    fixture.handler.enable_metrics(true);
    fixture
        .recorder
        .record_computed_action_at(EXPECTED_USER_ACTION, time);
    assert_eq!(fixture.writes().len(), 2);
    assert_eq!(fixture.uma_metrics().len(), 2);
}

#[test]
fn enable_metrics_needs_a_task_runner() {
    let db: Rc<RefCell<dyn SignalDatabase>> = Rc::new(RefCell::new(FakeSignalDatabase::default()));
    let recorder = Rc::new(FakeUserActionRecorder::new(false));
    let mut handler =
        UserActionSignalHandler::new(PROFILE_ID, db, None, recorder.clone(), Rc::new(TestHasher));
    handler.enable_metrics(true);
    assert_eq!(recorder.callback_count(), 0);
}
