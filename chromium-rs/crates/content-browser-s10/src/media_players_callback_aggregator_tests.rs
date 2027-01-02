// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/media/session/media_players_callback_aggregator_unittest.cc`.
//!
//! The C++ test posts the visibility callbacks to a task environment and runs
//! a `RunLoop`. Here the callbacks run in the order they were created, which is
//! the order of the posted tasks, and the loop stops at the same point.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::media_players_callback_aggregator::{
    MediaPlayersCallbackAggregator, VisibilityChangedCb,
};

/// `FakeMediaSession`: one player per entry, with the visibility it reports.
struct FakeMediaSession {
    fake_players: BTreeMap<usize, bool>,
    total_players_count: usize,
    callbacks_executed_count: usize,
}

impl FakeMediaSession {
    fn new(desired_visibilities: &[bool]) -> Self {
        let fake_players = desired_visibilities
            .iter()
            .enumerate()
            .map(|(index, visible)| (index, *visible))
            .collect();
        Self {
            fake_players,
            total_players_count: 0,
            callbacks_executed_count: 0,
        }
    }

    /// `SimulateGetVisibility`.
    fn simulate_get_visibility(&mut self, aggregator: Rc<MediaPlayersCallbackAggregator>) {
        self.total_players_count = self.fake_players.len();
        self.callbacks_executed_count = 0;
        let pending: Vec<(usize, VisibilityChangedCb)> = self
            .fake_players
            .keys()
            .map(|player_id| (*player_id, aggregator.create_visibility_callback()))
            .collect();
        // The callbacks run in the order they were created, and the loop stops
        // at the first player that is visible. The rest are dropped.
        for (player_id, task) in pending {
            if self.on_request_visibility(player_id, task) {
                break;
            }
        }
    }

    /// `OnRequestVisibility`. Returns true when the wait is over.
    fn on_request_visibility(
        &mut self,
        player_id: usize,
        get_visibility_cb: VisibilityChangedCb,
    ) -> bool {
        let Some(desired_visibility) = self.fake_players.get(&player_id).copied() else {
            panic!("unknown player");
        };
        get_visibility_cb(desired_visibility);
        self.callbacks_executed_count += 1;
        desired_visibility || self.callbacks_executed_count == self.total_players_count
    }

    fn total_players_count(&self) -> usize {
        self.total_players_count
    }

    fn callbacks_executed_count(&self) -> usize {
        self.callbacks_executed_count
    }
}

/// `MediaPlayersCallbackAggregatorTest`: the report callback records its result.
struct Fixture {
    report: Rc<RefCell<Option<bool>>>,
    executed: Rc<Cell<bool>>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            report: Rc::new(RefCell::new(None)),
            executed: Rc::new(Cell::new(false)),
        }
    }

    fn create_aggregator(&self) -> Rc<MediaPlayersCallbackAggregator> {
        let report = Rc::clone(&self.report);
        let executed = Rc::clone(&self.executed);
        MediaPlayersCallbackAggregator::new(Box::new(move |meets_visibility| {
            *report.borrow_mut() = Some(meets_visibility);
            executed.set(true);
        }))
    }

    fn report_visibility_cb_executed(&self) -> bool {
        self.executed.get()
    }

    fn meets_visibility(&self) -> bool {
        self.report.borrow().unwrap_or(false)
    }
}

#[test]
fn does_not_crash_with_empty_players() {
    let fixture = Fixture::new();
    // Create fake media session with no players.
    let mut fake_media_session = FakeMediaSession::new(&[]);
    // Simulate get visibility: no players were created and no callbacks ran.
    fake_media_session.simulate_get_visibility(fixture.create_aggregator());
    assert_eq!(0, fake_media_session.total_players_count());
    assert_eq!(0, fake_media_session.callbacks_executed_count());
    // The report runs when the aggregator is released.
    assert!(fixture.report_visibility_cb_executed());
    assert!(!fixture.meets_visibility());
}

#[test]
fn multiple_players_all_meet_visibility() {
    let fixture = Fixture::new();
    let mut fake_media_session = FakeMediaSession::new(&[true, true, true]);
    fake_media_session.simulate_get_visibility(fixture.create_aggregator());
    assert_eq!(3, fake_media_session.total_players_count());
    assert_eq!(1, fake_media_session.callbacks_executed_count());
    assert!(fixture.report_visibility_cb_executed());
    assert!(fixture.meets_visibility());
}

#[test]
fn multiple_players_all_do_not_meet_visibility() {
    let fixture = Fixture::new();
    let mut fake_media_session = FakeMediaSession::new(&[false, false, false]);
    fake_media_session.simulate_get_visibility(fixture.create_aggregator());
    assert_eq!(3, fake_media_session.total_players_count());
    assert_eq!(3, fake_media_session.callbacks_executed_count());
    assert!(fixture.report_visibility_cb_executed());
    assert!(!fixture.meets_visibility());
}

#[test]
fn multiple_players_some_meet_visibility() {
    let fixture = Fixture::new();
    let mut fake_media_session = FakeMediaSession::new(&[false, false, false, true, true]);
    fake_media_session.simulate_get_visibility(fixture.create_aggregator());
    assert_eq!(5, fake_media_session.total_players_count());
    assert_eq!(4, fake_media_session.callbacks_executed_count());
    assert!(fixture.report_visibility_cb_executed());
    assert!(fixture.meets_visibility());
}

#[test]
fn multiple_players_stops_at_first_meet_visibility() {
    let fixture = Fixture::new();
    let mut fake_media_session = FakeMediaSession::new(&[true, false, false, false, false]);
    fake_media_session.simulate_get_visibility(fixture.create_aggregator());
    assert_eq!(5, fake_media_session.total_players_count());
    assert_eq!(1, fake_media_session.callbacks_executed_count());
    assert!(fixture.report_visibility_cb_executed());
    assert!(fixture.meets_visibility());
}
