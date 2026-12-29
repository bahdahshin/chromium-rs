// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/engine/cycle/nudge_tracker_unittest.cc`.

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, TimeDelta};
use chromium_proto::components::sync::protocol::data_type_progress_marker::GetUpdateTriggers;
use chromium_proto::components::sync::protocol::sync_enums::SyncEnums_GetUpdatesOrigin;
use components_sync_base_2::{DataType, DataTypeSet};
use components_sync_s1::base::features::SYNC_INCREASE_NUDGE_DELAY_FOR_SINGLE_CLIENT;

use super::super::data_type_tracker::BlockingMode;
use super::NudgeTracker;

/// The fixture of the C++ `NudgeTrackerTest`: a tracker that reads a test clock,
/// with the invalidations in sync.
struct Fixture {
    nudge_tracker: NudgeTracker<TestClock>,
    clock: TestClock,
    features: FeatureList,
    histograms: Histograms,
}

impl Fixture {
    fn new() -> Self {
        let clock = TestClock::default();
        let mut fixture = Self {
            nudge_tracker: NudgeTracker::with_clock(clock.clone()),
            clock,
            features: FeatureList::default(),
            histograms: Histograms::default(),
        };
        // As the C++ SetInvalidationsInSync(): enable the invalidations, then
        // complete a sync cycle, which brings them into sync.
        fixture.nudge_tracker.on_invalidations_enabled();
        fixture
            .nudge_tracker
            .record_successful_sync_cycle_if_not_blocked(DataTypeSet::new());
        fixture
    }

    fn invalidations_out_of_sync(&self) -> bool {
        let mut gu_trigger = GetUpdateTriggers::default();
        self.nudge_tracker
            .fill_proto_message(DataType::Bookmarks, &mut gu_trigger);
        gu_trigger.invalidations_out_of_sync.unwrap_or(false)
    }

    fn proto_locally_modified_count(&self, data_type: DataType) -> i64 {
        let mut gu_trigger = GetUpdateTriggers::default();
        self.nudge_tracker
            .fill_proto_message(data_type, &mut gu_trigger);
        gu_trigger.local_modification_nudges.unwrap_or(0)
    }

    fn proto_refresh_requested_count(&self, data_type: DataType) -> i64 {
        let mut gu_trigger = GetUpdateTriggers::default();
        self.nudge_tracker
            .fill_proto_message(data_type, &mut gu_trigger);
        gu_trigger.datatype_refresh_nudges.unwrap_or(0)
    }

    fn is_type_throttled(&self, data_type: DataType) -> bool {
        self.nudge_tracker.get_type_blocking_mode(data_type) == BlockingMode::Throttled
    }

    fn is_type_backed_off(&self, data_type: DataType) -> bool {
        self.nudge_tracker.get_type_blocking_mode(data_type) == BlockingMode::ExponentialBackoff
    }

    fn record_local_change(&mut self, data_type: DataType, is_single_client: bool) -> TimeDelta {
        self.nudge_tracker.record_local_change(
            data_type,
            is_single_client,
            &self.features,
            &self.histograms,
        )
    }

    fn record_successful_sync_cycle(&mut self, types: DataTypeSet) {
        self.nudge_tracker
            .record_successful_sync_cycle_if_not_blocked(types);
    }

    fn is_sync_required(&self, types: DataTypeSet) -> bool {
        self.nudge_tracker.is_sync_required(types)
    }

    fn is_get_updates_required(&self, types: DataTypeSet) -> bool {
        self.nudge_tracker.is_get_updates_required(types)
    }
}

fn types(list: &[DataType]) -> DataTypeSet {
    DataTypeSet::from_types(list)
}

#[test]
fn empty_nudge_tracker() {
    let fixture = Fixture::new();
    // Now we're at the normal, "idle" state.
    assert!(!fixture.is_sync_required(DataTypeSet::all()));
    assert!(!fixture.is_get_updates_required(DataTypeSet::all()));
    assert_eq!(
        SyncEnums_GetUpdatesOrigin::UNKNOWN_ORIGIN,
        fixture.nudge_tracker.get_origin()
    );
    let mut gu_trigger = GetUpdateTriggers::default();
    fixture
        .nudge_tracker
        .fill_proto_message(DataType::Bookmarks, &mut gu_trigger);
    assert_eq!(
        SyncEnums_GetUpdatesOrigin::UNKNOWN_ORIGIN,
        fixture.nudge_tracker.get_origin()
    );
}

/// Checks the behaviour of the invalidations-out-of-sync flag.
#[test]
fn enable_disable_invalidations() {
    let mut fixture = Fixture::new();
    // Start with invalidations offline.
    fixture.nudge_tracker.on_invalidations_disabled();
    assert!(fixture.invalidations_out_of_sync());
    assert!(fixture.is_get_updates_required(DataTypeSet::all()));

    // Simply enabling invalidations does not bring us back into sync.
    fixture.nudge_tracker.on_invalidations_enabled();
    assert!(fixture.invalidations_out_of_sync());
    assert!(fixture.is_get_updates_required(DataTypeSet::all()));

    // A successful sync cycle while invalidations are enabled brings us into sync.
    fixture.record_successful_sync_cycle(DataTypeSet::all());
    assert!(!fixture.invalidations_out_of_sync());
    assert!(!fixture.is_get_updates_required(DataTypeSet::all()));

    // If the invalidator malfunctions, we become unsynced again.
    fixture.nudge_tracker.on_invalidations_disabled();
    assert!(fixture.invalidations_out_of_sync());
    assert!(fixture.is_get_updates_required(DataTypeSet::all()));

    // A sync cycle while invalidations are disabled does not reset the flag.
    fixture.record_successful_sync_cycle(DataTypeSet::all());
    assert!(fixture.invalidations_out_of_sync());
    assert!(fixture.is_get_updates_required(DataTypeSet::all()));

    // Nor does re-enabling invalidations, even after a successful sync cycle.
    fixture.record_successful_sync_cycle(DataTypeSet::all());
    assert!(fixture.invalidations_out_of_sync());
    assert!(fixture.is_get_updates_required(DataTypeSet::all()));
}

/// Locally modified types are written out to the GetUpdateTriggers proto.
#[test]
fn write_locally_modified_types_to_proto() {
    let mut fixture = Fixture::new();
    // Should not be locally modified by default.
    assert_eq!(
        0,
        fixture.proto_locally_modified_count(DataType::Preferences)
    );
    // Record a local change. Verify it was registered correctly.
    fixture.record_local_change(DataType::Preferences, false);
    assert_eq!(
        1,
        fixture.proto_locally_modified_count(DataType::Preferences)
    );
    // Record a successful sync cycle. Verify the count is cleared.
    fixture.record_successful_sync_cycle(DataTypeSet::all());
    assert_eq!(
        0,
        fixture.proto_locally_modified_count(DataType::Preferences)
    );
}

/// Refresh requested types are written out to the GetUpdateTriggers proto.
#[test]
fn write_refresh_requested_types_to_proto() {
    let mut fixture = Fixture::new();
    // There should be no refresh requested by default.
    assert_eq!(0, fixture.proto_refresh_requested_count(DataType::Sessions));
    // Record a local refresh request. Verify it was registered correctly.
    fixture
        .nudge_tracker
        .record_local_refresh_request(types(&[DataType::Sessions]));
    assert_eq!(1, fixture.proto_refresh_requested_count(DataType::Sessions));
    // Record a successful sync cycle. Verify the count is cleared.
    fixture.record_successful_sync_cycle(DataTypeSet::all());
    assert_eq!(0, fixture.proto_refresh_requested_count(DataType::Sessions));
}

/// Basic tests for the IsSyncRequired() flag.
#[test]
fn is_sync_required() {
    let mut fixture = Fixture::new();
    let nudge = &mut fixture.nudge_tracker;
    assert!(!nudge.is_sync_required(DataTypeSet::all()));

    nudge.record_initial_sync_required(DataType::Bookmarks);
    assert!(nudge.is_sync_required(DataTypeSet::all()));

    nudge.record_initial_sync_done(types(&[DataType::Extensions]));
    assert!(nudge.is_sync_required(DataTypeSet::all()));

    nudge.record_initial_sync_done(types(&[DataType::Bookmarks]));
    assert!(!nudge.is_sync_required(DataTypeSet::all()));

    nudge.record_commit_conflict(DataType::Bookmarks);
    assert!(nudge.is_sync_required(DataTypeSet::all()));
    assert!(nudge.is_sync_required(types(&[DataType::Bookmarks])));
    assert!(!nudge.is_sync_required(types(&[DataType::Sessions])));

    nudge.record_successful_sync_cycle_if_not_blocked(types(&[DataType::Sessions]));
    assert!(nudge.is_sync_required(DataTypeSet::all()));

    nudge.record_successful_sync_cycle_if_not_blocked(DataTypeSet::all());
    assert!(!nudge.is_sync_required(DataTypeSet::all()));

    fixture.record_local_change(DataType::Sessions, false);
    assert!(fixture.is_sync_required(DataTypeSet::all()));
    fixture.record_successful_sync_cycle(DataTypeSet::all());
    assert!(!fixture.is_sync_required(DataTypeSet::all()));

    fixture
        .nudge_tracker
        .record_local_refresh_request(types(&[DataType::Sessions]));
    assert!(fixture.is_sync_required(DataTypeSet::all()));
    fixture.record_successful_sync_cycle(DataTypeSet::all());
    assert!(!fixture.is_sync_required(DataTypeSet::all()));

    fixture
        .nudge_tracker
        .set_has_pending_invalidations(DataType::Preferences, true);
    assert!(fixture.is_sync_required(DataTypeSet::all()));
    fixture.record_successful_sync_cycle(DataTypeSet::all());
    fixture
        .nudge_tracker
        .set_has_pending_invalidations(DataType::Preferences, false);
    assert!(!fixture.is_sync_required(DataTypeSet::all()));
}

#[test]
fn is_get_updates_required() {
    let mut fixture = Fixture::new();
    assert!(!fixture.is_get_updates_required(DataTypeSet::all()));

    fixture
        .nudge_tracker
        .record_initial_sync_required(DataType::Bookmarks);
    assert!(fixture.is_get_updates_required(DataTypeSet::all()));
    fixture
        .nudge_tracker
        .record_initial_sync_done(DataTypeSet::all());
    assert!(!fixture.is_get_updates_required(DataTypeSet::all()));

    fixture.record_local_change(DataType::Sessions, false);
    assert!(!fixture.is_get_updates_required(DataTypeSet::all()));
    fixture.record_successful_sync_cycle(DataTypeSet::all());
    assert!(!fixture.is_get_updates_required(DataTypeSet::all()));

    fixture
        .nudge_tracker
        .record_local_refresh_request(types(&[DataType::Sessions]));
    assert!(fixture.is_get_updates_required(DataTypeSet::all()));
    fixture.record_successful_sync_cycle(DataTypeSet::all());
    assert!(!fixture.is_get_updates_required(DataTypeSet::all()));

    fixture
        .nudge_tracker
        .set_has_pending_invalidations(DataType::Preferences, true);
    assert!(fixture.is_get_updates_required(DataTypeSet::all()));
    fixture.record_successful_sync_cycle(DataTypeSet::all());
    fixture
        .nudge_tracker
        .set_has_pending_invalidations(DataType::Preferences, false);
    assert!(!fixture.is_get_updates_required(DataTypeSet::all()));
}

#[test]
fn is_sync_required_throttling_backoff() {
    let mut fixture = Fixture::new();
    let now = fixture.clock.now_ticks();
    let throttle_length = TimeDelta::ZERO;

    assert!(!fixture.is_sync_required(DataTypeSet::all()));
    fixture.record_local_change(DataType::Sessions, false);
    assert!(fixture.is_sync_required(DataTypeSet::all()));

    fixture.nudge_tracker.set_types_throttled_until(
        types(&[DataType::Sessions]),
        throttle_length,
        now,
    );
    assert!(fixture.is_type_throttled(DataType::Sessions));
    assert!(!fixture.is_sync_required(DataTypeSet::all()));

    fixture
        .nudge_tracker
        .record_local_refresh_request(types(&[DataType::Bookmarks]));
    assert!(fixture.is_sync_required(DataTypeSet::all()));

    fixture
        .nudge_tracker
        .set_type_backed_off(DataType::Bookmarks, throttle_length, now);
    assert!(fixture.is_type_throttled(DataType::Sessions));
    assert!(fixture.is_type_backed_off(DataType::Bookmarks));
    assert!(!fixture.is_sync_required(DataTypeSet::all()));

    fixture
        .nudge_tracker
        .record_local_refresh_request(types(&[DataType::Preferences]));
    assert!(fixture.is_sync_required(DataTypeSet::all()));
    fixture.record_successful_sync_cycle(DataTypeSet::all());
    assert!(!fixture.is_sync_required(DataTypeSet::all()));

    fixture
        .nudge_tracker
        .update_type_throttling_and_backoff_state();
    assert!(!fixture.nudge_tracker.is_type_blocked(DataType::Sessions));
    assert!(!fixture.nudge_tracker.is_type_blocked(DataType::Bookmarks));
    assert!(fixture.is_sync_required(DataTypeSet::all()));
}

#[test]
fn is_get_updates_required_throttling_backoff() {
    let mut fixture = Fixture::new();
    let now = fixture.clock.now_ticks();
    let throttle_length = TimeDelta::ZERO;

    assert!(!fixture.is_get_updates_required(DataTypeSet::all()));
    fixture
        .nudge_tracker
        .record_local_refresh_request(types(&[DataType::Sessions]));
    assert!(fixture.is_get_updates_required(DataTypeSet::all()));

    fixture.nudge_tracker.set_types_throttled_until(
        types(&[DataType::Sessions]),
        throttle_length,
        now,
    );
    assert!(!fixture.is_get_updates_required(DataTypeSet::all()));

    fixture
        .nudge_tracker
        .record_local_refresh_request(types(&[DataType::Bookmarks]));
    assert!(fixture.is_get_updates_required(DataTypeSet::all()));

    fixture
        .nudge_tracker
        .set_type_backed_off(DataType::Bookmarks, throttle_length, now);
    assert!(fixture.is_type_throttled(DataType::Sessions));
    assert!(fixture.is_type_backed_off(DataType::Bookmarks));
    assert!(!fixture.is_get_updates_required(DataTypeSet::all()));

    fixture
        .nudge_tracker
        .record_local_refresh_request(types(&[DataType::Preferences]));
    assert!(fixture.is_get_updates_required(DataTypeSet::all()));
    fixture.record_successful_sync_cycle(DataTypeSet::all());
    assert!(!fixture.is_get_updates_required(DataTypeSet::all()));

    fixture
        .nudge_tracker
        .update_type_throttling_and_backoff_state();
    assert!(!fixture.nudge_tracker.is_type_blocked(DataType::Sessions));
    assert!(!fixture.nudge_tracker.is_type_blocked(DataType::Bookmarks));
    assert!(fixture.is_get_updates_required(DataTypeSet::all()));
}

#[test]
fn no_types_blocked() {
    let fixture = Fixture::new();
    assert!(!fixture.nudge_tracker.is_any_type_blocked());
    assert!(!fixture.nudge_tracker.is_type_blocked(DataType::Sessions));
    assert!(fixture.nudge_tracker.get_blocked_types().empty());
}

#[test]
fn throttle_and_unthrottle() {
    let mut fixture = Fixture::new();
    let now = fixture.clock.now_ticks();
    let throttle_length = TimeDelta::ZERO;

    fixture.nudge_tracker.set_types_throttled_until(
        types(&[DataType::Sessions, DataType::Preferences]),
        throttle_length,
        now,
    );
    assert!(fixture.nudge_tracker.is_any_type_blocked());
    assert!(fixture.is_type_throttled(DataType::Sessions));
    assert!(fixture.is_type_throttled(DataType::Preferences));
    assert!(!fixture.nudge_tracker.get_blocked_types().empty());
    assert_eq!(
        throttle_length,
        fixture.nudge_tracker.get_time_until_next_unblock()
    );

    fixture
        .nudge_tracker
        .update_type_throttling_and_backoff_state();
    assert!(!fixture.nudge_tracker.is_any_type_blocked());
    assert!(!fixture.nudge_tracker.is_type_blocked(DataType::Sessions));
    assert!(fixture.nudge_tracker.get_blocked_types().empty());
}

#[test]
fn backoff_and_unbackoff() {
    let mut fixture = Fixture::new();
    let now = fixture.clock.now_ticks();
    let backoff_length = TimeDelta::ZERO;

    fixture
        .nudge_tracker
        .set_type_backed_off(DataType::Sessions, backoff_length, now);
    fixture
        .nudge_tracker
        .set_type_backed_off(DataType::Preferences, backoff_length, now);
    assert!(fixture.nudge_tracker.is_any_type_blocked());
    assert!(fixture.is_type_backed_off(DataType::Sessions));
    assert!(fixture.is_type_backed_off(DataType::Preferences));
    assert!(!fixture.nudge_tracker.get_blocked_types().empty());
    assert_eq!(
        backoff_length,
        fixture.nudge_tracker.get_time_until_next_unblock()
    );

    fixture
        .nudge_tracker
        .update_type_throttling_and_backoff_state();
    assert!(!fixture.nudge_tracker.is_any_type_blocked());
    assert!(!fixture.nudge_tracker.is_type_blocked(DataType::Sessions));
    assert!(fixture.nudge_tracker.get_blocked_types().empty());
}

#[test]
fn overlapping_throttle_intervals() {
    let mut fixture = Fixture::new();
    let now = fixture.clock.now_ticks();
    let throttle1_length = TimeDelta::ZERO;
    let throttle2_length = TimeDelta::from_minutes(20);

    fixture.nudge_tracker.set_types_throttled_until(
        types(&[DataType::Sessions, DataType::Preferences]),
        throttle2_length,
        now,
    );
    assert_eq!(
        types(&[DataType::Sessions, DataType::Preferences]),
        fixture.nudge_tracker.get_blocked_types()
    );
    assert!(fixture.is_type_throttled(DataType::Sessions));
    assert!(fixture.is_type_throttled(DataType::Preferences));
    assert!(throttle2_length >= fixture.nudge_tracker.get_time_until_next_unblock());

    fixture.nudge_tracker.set_types_throttled_until(
        types(&[DataType::Sessions, DataType::Bookmarks]),
        throttle1_length,
        now,
    );
    assert_eq!(
        types(&[
            DataType::Sessions,
            DataType::Preferences,
            DataType::Bookmarks
        ]),
        fixture.nudge_tracker.get_blocked_types()
    );
    assert!(fixture.is_type_throttled(DataType::Sessions));
    assert!(fixture.is_type_throttled(DataType::Preferences));
    assert!(fixture.is_type_throttled(DataType::Bookmarks));
    assert!(throttle1_length >= fixture.nudge_tracker.get_time_until_next_unblock());

    fixture
        .nudge_tracker
        .update_type_throttling_and_backoff_state();
    assert_eq!(
        types(&[DataType::Sessions, DataType::Preferences]),
        fixture.nudge_tracker.get_blocked_types()
    );
    assert!(fixture.is_type_throttled(DataType::Sessions));
    assert!(fixture.is_type_throttled(DataType::Preferences));
    assert!(!fixture.is_type_throttled(DataType::Bookmarks));
    assert!(
        throttle2_length - throttle1_length >= fixture.nudge_tracker.get_time_until_next_unblock()
    );
}

#[test]
fn overlapping_backoff_intervals() {
    let mut fixture = Fixture::new();
    let now = fixture.clock.now_ticks();
    let backoff1_length = TimeDelta::ZERO;
    let backoff2_length = TimeDelta::from_minutes(20);

    fixture
        .nudge_tracker
        .set_type_backed_off(DataType::Sessions, backoff2_length, now);
    fixture
        .nudge_tracker
        .set_type_backed_off(DataType::Preferences, backoff2_length, now);
    assert_eq!(
        types(&[DataType::Sessions, DataType::Preferences]),
        fixture.nudge_tracker.get_blocked_types()
    );
    assert!(fixture.is_type_backed_off(DataType::Sessions));
    assert!(fixture.is_type_backed_off(DataType::Preferences));
    assert!(backoff2_length >= fixture.nudge_tracker.get_time_until_next_unblock());

    fixture
        .nudge_tracker
        .set_type_backed_off(DataType::Sessions, backoff1_length, now);
    fixture
        .nudge_tracker
        .set_type_backed_off(DataType::Bookmarks, backoff1_length, now);
    assert_eq!(
        types(&[
            DataType::Sessions,
            DataType::Preferences,
            DataType::Bookmarks
        ]),
        fixture.nudge_tracker.get_blocked_types()
    );
    assert!(fixture.is_type_backed_off(DataType::Sessions));
    assert!(fixture.is_type_backed_off(DataType::Preferences));
    assert!(fixture.is_type_backed_off(DataType::Bookmarks));
    assert!(backoff1_length >= fixture.nudge_tracker.get_time_until_next_unblock());

    fixture
        .nudge_tracker
        .update_type_throttling_and_backoff_state();
    assert_eq!(
        types(&[DataType::Sessions, DataType::Preferences]),
        fixture.nudge_tracker.get_blocked_types()
    );
    assert!(fixture.is_type_backed_off(DataType::Sessions));
    assert!(fixture.is_type_backed_off(DataType::Preferences));
    assert!(!fixture.is_type_backed_off(DataType::Bookmarks));
    assert!(
        backoff2_length - backoff1_length >= fixture.nudge_tracker.get_time_until_next_unblock()
    );
}

#[test]
fn nudge_delay_test() {
    let mut fixture = Fixture::new();
    assert_eq!(
        fixture.record_local_change(DataType::ContactInfo, false),
        fixture.record_local_change(DataType::Passwords, false)
    );
    assert_eq!(
        fixture.record_local_change(DataType::ContactInfo, false),
        fixture.record_local_change(DataType::Extensions, false)
    );
    assert!(
        fixture.record_local_change(DataType::Bookmarks, false)
            > fixture.record_local_change(DataType::ContactInfo, false)
    );
    assert_eq!(
        fixture.record_local_change(DataType::Bookmarks, false),
        fixture.record_local_change(DataType::Preferences, false)
    );
    assert!(
        fixture.record_local_change(DataType::Sessions, false)
            > fixture.record_local_change(DataType::Bookmarks, false)
    );
    assert!(
        fixture.record_local_change(DataType::History, false)
            > fixture.record_local_change(DataType::Bookmarks, false)
    );
    assert!(
        fixture.record_local_change(DataType::Autofill, false)
            > fixture.record_local_change(DataType::Sessions, false)
    );
    assert!(fixture.record_local_change(DataType::Autofill, false) > TimeDelta::from_hours(1));
    assert_eq!(
        fixture.record_local_change(DataType::Autofill, false),
        fixture.record_local_change(DataType::UserEvents, false)
    );
}

#[test]
fn custom_delay_test() {
    let mut fixture = Fixture::new();
    fixture
        .nudge_tracker
        .set_local_change_delay_ignoring_min_for_test(
            DataType::Bookmarks,
            TimeDelta::from_secs(10),
        );
    fixture
        .nudge_tracker
        .set_local_change_delay_ignoring_min_for_test(DataType::Sessions, TimeDelta::from_secs(2));
    assert_ne!(
        fixture.record_local_change(DataType::Bookmarks, false),
        fixture.record_local_change(DataType::Preferences, false)
    );
    assert_eq!(
        TimeDelta::from_secs(10),
        fixture.record_local_change(DataType::Bookmarks, false)
    );
    assert_eq!(
        TimeDelta::from_secs(2),
        fixture.record_local_change(DataType::Sessions, false)
    );
}

#[test]
fn do_not_update_delay_if_too_small() {
    let mut fixture = Fixture::new();
    let initial_delay = fixture.record_local_change(DataType::Bookmarks, false);
    fixture
        .nudge_tracker
        .update_local_change_delay(DataType::Bookmarks, TimeDelta::from_micros(100));
    assert_eq!(
        initial_delay,
        fixture.record_local_change(DataType::Bookmarks, false)
    );
}

#[test]
fn nudge_delays_for_single_client_user_feature_disabled() {
    let mut fixture = Fixture::new();
    fixture
        .features
        .set_enabled(&SYNC_INCREASE_NUDGE_DELAY_FOR_SINGLE_CLIENT, false);
    assert_eq!(
        fixture.record_local_change(DataType::Sessions, true),
        fixture.record_local_change(DataType::Sessions, false)
    );
    assert_eq!(
        fixture.record_local_change(DataType::History, true),
        fixture.record_local_change(DataType::History, false)
    );
    assert_eq!(
        fixture.record_local_change(DataType::Passwords, true),
        fixture.record_local_change(DataType::Passwords, false)
    );
    assert_eq!(
        fixture.record_local_change(DataType::Bookmarks, true),
        fixture.record_local_change(DataType::Bookmarks, false)
    );
}

#[test]
fn nudge_delays_for_single_client_user_feature_enabled() {
    let mut fixture = Fixture::new();
    fixture
        .features
        .set_enabled(&SYNC_INCREASE_NUDGE_DELAY_FOR_SINGLE_CLIENT, true);
    assert!(
        fixture.record_local_change(DataType::Sessions, true)
            > fixture.record_local_change(DataType::Sessions, false)
    );
    assert!(
        fixture.record_local_change(DataType::History, true)
            > fixture.record_local_change(DataType::History, false)
    );
    assert!(
        fixture.record_local_change(DataType::Passwords, true)
            > fixture.record_local_change(DataType::Passwords, false)
    );
    assert!(
        fixture.record_local_change(DataType::Bookmarks, true)
            > fixture.record_local_change(DataType::Bookmarks, false)
    );
}
