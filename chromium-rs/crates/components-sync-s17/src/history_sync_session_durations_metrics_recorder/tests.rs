// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `history_sync_session_durations_metrics_recorder_unittest.cc`.
//!
//! The fake sync service implements [`HistorySyncState`], the calls that the
//! recorder makes. The C++ `HistogramTester` reports only the samples that were
//! recorded after it was created, so [`HistogramTester`] keeps the number of
//! samples of each name at its creation.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TestClock, TimeDelta};
use components_optimization_guide_s1::profile_metrics_service::ProfileMetricsService;
use components_sync_s1::base::user_selectable_type::{UserSelectableType, UserSelectableTypeSet};
use components_sync_s2::service::sync_service_observer::SyncServiceObserver;
use components_sync_s6::service::sync_service::TransportState;

use super::{HistorySyncSessionDurationsMetricsRecorder, HistorySyncState};

/// `kSessionTime`.
const SESSION_TIME: TimeDelta = TimeDelta::from_secs(10);

const METRIC_NAME_WITHOUT_HISTORY_SYNC: &str = "Session.TotalDurationMax1Day.WithoutHistorySync";
const METRIC_NAME_WITH_HISTORY_SYNC: &str = "Session.TotalDurationMax1Day.WithHistorySync";
const METRIC_NAME_WITH_HISTORY_SYNC_WITHOUT_AUTH_ERROR: &str =
    "Session.TotalDurationMax1Day.WithHistorySyncWithoutAuthError";
const METRIC_NAME_WITH_HISTORY_SYNC_AND_AUTH_ERROR: &str =
    "Session.TotalDurationMax1Day.WithHistorySyncAndAuthError";

/// The profile index of the fixture's `ProfileMetricsService{1}`.
const PROFILE_SUFFIX: &str = ".Profile1";

const ALL_METRIC_NAMES: [&str; 4] = [
    METRIC_NAME_WITHOUT_HISTORY_SYNC,
    METRIC_NAME_WITH_HISTORY_SYNC,
    METRIC_NAME_WITH_HISTORY_SYNC_WITHOUT_AUTH_ERROR,
    METRIC_NAME_WITH_HISTORY_SYNC_AND_AUTH_ERROR,
];

/// A sync service with the state that the tests change. It mirrors the parts of
/// `TestSyncService` that the recorder reads: signed in or out, the history
/// selection and the persistent auth error.
struct FakeSyncService {
    signed_in: Cell<bool>,
    history_selected: Cell<bool>,
    persistent_auth_error: Cell<bool>,
}

impl FakeSyncService {
    /// The fixture's `TestSyncService` starts signed in.
    fn new() -> Self {
        Self {
            signed_in: Cell::new(true),
            history_selected: Cell::new(false),
            persistent_auth_error: Cell::new(false),
        }
    }

    /// `SetSignedIn(kSignin)`.
    fn set_signed_in(&self) {
        self.signed_in.set(true);
    }

    /// `SetSignedOut()`: also resets the auth error.
    fn set_signed_out(&self) {
        self.signed_in.set(false);
        self.persistent_auth_error.set(false);
    }

    /// `SetPersistentAuthError()`. It needs a signed in account.
    fn set_persistent_auth_error(&self) {
        assert!(
            self.signed_in.get(),
            "Attempting to set persistent auth error when there is no signed-in account"
        );
        self.persistent_auth_error.set(true);
    }

    /// `ClearAuthError()`.
    fn clear_auth_error(&self) {
        self.persistent_auth_error.set(false);
    }

    /// `GetUserSettings()->SetSelectedType(kHistory, on)`.
    fn set_history_selected(&self, on: bool) {
        self.history_selected.set(on);
    }
}

impl HistorySyncState for FakeSyncService {
    /// `GetUserSettings()->GetSelectedTypes()`: nothing without a signed in
    /// account, as `TestSyncUserSettings::GetSelectedTypes` does.
    fn selected_types(&self) -> UserSelectableTypeSet {
        let mut types = UserSelectableTypeSet::new();
        if self.signed_in.get() && self.history_selected.get() {
            types.insert(UserSelectableType::History);
        }
        types
    }

    /// `TestSyncService::GetTransportState()`: DISABLED when signed out, PAUSED
    /// with a persistent auth error, otherwise ACTIVE.
    fn transport_state(&self) -> TransportState {
        if !self.signed_in.get() {
            return TransportState::Disabled;
        }
        if self.persistent_auth_error.get() {
            return TransportState::Paused;
        }
        TransportState::Active
    }

    /// `TestSyncService::HasCachedPersistentAuthErrorForMetrics()`.
    fn has_cached_persistent_auth_error_for_metrics(&self) -> bool {
        self.transport_state() == TransportState::Paused
    }
}

/// The C++ `HistogramTester`: it reports the samples recorded after it was
/// created.
struct HistogramTester {
    histograms: Histograms,
    // The number of samples of each name when the tester was created.
    baseline: BTreeMap<String, usize>,
}

impl HistogramTester {
    fn new(histograms: &Histograms) -> Self {
        let mut baseline = BTreeMap::new();
        for name in ALL_METRIC_NAMES {
            for full_name in [name.to_string(), format!("{name}{PROFILE_SUFFIX}")] {
                baseline.insert(full_name.clone(), histograms.samples(&full_name).len());
            }
        }
        Self {
            histograms: histograms.clone(),
            baseline,
        }
    }

    /// The samples of `name` that were recorded since this tester was created.
    fn new_samples(&self, name: &str) -> Vec<i64> {
        let all = self.histograms.samples(name);
        let start = self.baseline.get(name).copied().unwrap_or(0);
        all.get(start..).map(<[i64]>::to_vec).unwrap_or_default()
    }

    /// `ExpectUniqueTimeSample(name, duration, count)`.
    fn expect_unique_time_sample(&self, name: &str, duration: TimeDelta, count: usize) {
        let expected = vec![duration.in_millis(); count];
        assert_eq!(self.new_samples(name), expected, "histogram {name}");
    }

    /// `ExpectTotalCount(name, count)`.
    fn expect_total_count(&self, name: &str, count: usize) {
        assert_eq!(self.new_samples(name).len(), count, "histogram {name}");
    }
}

/// The fixture: the recorder's services, and the histogram tester's
/// histograms.
struct Fixture {
    clock: TestClock,
    histograms: Histograms,
    profile_metrics_service: ProfileMetricsService,
    sync_service: FakeSyncService,
}

impl Fixture {
    fn new() -> Self {
        let histograms = Histograms::default();
        Self {
            clock: TestClock::default(),
            profile_metrics_service: ProfileMetricsService::new(Some(1), histograms.clone()),
            histograms,
            sync_service: FakeSyncService::new(),
        }
    }

    fn recorder(&self) -> HistorySyncSessionDurationsMetricsRecorder<'_, FakeSyncService> {
        HistorySyncSessionDurationsMetricsRecorder::new(
            Some(&self.sync_service),
            &self.profile_metrics_service,
            Rc::new(self.clock.clone()) as Rc<dyn Clock>,
        )
    }

    /// `SignIn(history_sync_enabled)`, without the state change notification.
    fn sign_in(&self, history_sync_enabled: bool) {
        self.sync_service.set_signed_in();
        self.sync_service.set_history_selected(history_sync_enabled);
    }

    /// `FireStateChanged()`: the recorder is the observer.
    fn fire_state_changed(
        &self,
        recorder: &HistorySyncSessionDurationsMetricsRecorder<'_, FakeSyncService>,
    ) {
        recorder.on_state_changed(&self.sync_service);
    }

    fn histogram_tester(&self) -> HistogramTester {
        HistogramTester::new(&self.histograms)
    }
}

/// `ExpectUniqueTimeSample(ht, metric_name, duration, count)`: checks the
/// metric and its `.Profile1` histogram.
fn expect_unique_time_sample(
    ht: &HistogramTester,
    metric_name: &str,
    duration: TimeDelta,
    count: usize,
) {
    ht.expect_unique_time_sample(metric_name, duration, count);
    ht.expect_unique_time_sample(&format!("{metric_name}{PROFILE_SUFFIX}"), duration, count);
}

/// `ExpectTotalCount(ht, metric_name, count)`: checks the metric and its
/// `.Profile1` histogram.
fn expect_total_count(ht: &HistogramTester, metric_name: &str, count: usize) {
    ht.expect_total_count(metric_name, count);
    ht.expect_total_count(&format!("{metric_name}{PROFILE_SUFFIX}"), count);
}

#[test]
fn initially_signed_out() {
    let fixture = Fixture::new();
    fixture.sync_service.set_signed_out();

    let ht = fixture.histogram_tester();
    let recorder = fixture.recorder();

    recorder.on_session_started();
    recorder.on_session_ended(SESSION_TIME);

    expect_unique_time_sample(&ht, METRIC_NAME_WITHOUT_HISTORY_SYNC, SESSION_TIME, 1);
    expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC, 0);
    expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_WITHOUT_AUTH_ERROR, 0);
    expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_AND_AUTH_ERROR, 0);
}

#[test]
fn initially_signed_in_without_history_sync() {
    let fixture = Fixture::new();
    fixture.sign_in(false);

    let ht = fixture.histogram_tester();
    let recorder = fixture.recorder();

    recorder.on_session_started();
    recorder.on_session_ended(SESSION_TIME);

    expect_unique_time_sample(&ht, METRIC_NAME_WITHOUT_HISTORY_SYNC, SESSION_TIME, 1);
    expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC, 0);
    expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_WITHOUT_AUTH_ERROR, 0);
    expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_AND_AUTH_ERROR, 0);
}

#[test]
fn initially_signed_in_with_history_sync() {
    let fixture = Fixture::new();
    fixture.sign_in(true);

    let ht = fixture.histogram_tester();
    let recorder = fixture.recorder();

    recorder.on_session_started();
    recorder.on_session_ended(SESSION_TIME);

    expect_unique_time_sample(&ht, METRIC_NAME_WITH_HISTORY_SYNC, SESSION_TIME, 1);
    expect_unique_time_sample(
        &ht,
        METRIC_NAME_WITH_HISTORY_SYNC_WITHOUT_AUTH_ERROR,
        SESSION_TIME,
        1,
    );
    expect_total_count(&ht, METRIC_NAME_WITHOUT_HISTORY_SYNC, 0);
    expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_AND_AUTH_ERROR, 0);
}

#[test]
fn initially_signed_in_with_history_sync_and_auth_error() {
    let fixture = Fixture::new();
    fixture.sign_in(true);
    fixture.sync_service.set_persistent_auth_error();

    let ht = fixture.histogram_tester();
    let recorder = fixture.recorder();

    recorder.on_session_started();
    recorder.on_session_ended(SESSION_TIME);

    expect_unique_time_sample(&ht, METRIC_NAME_WITH_HISTORY_SYNC, SESSION_TIME, 1);
    expect_unique_time_sample(
        &ht,
        METRIC_NAME_WITH_HISTORY_SYNC_AND_AUTH_ERROR,
        SESSION_TIME,
        1,
    );
    expect_total_count(&ht, METRIC_NAME_WITHOUT_HISTORY_SYNC, 0);
    expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_WITHOUT_AUTH_ERROR, 0);
}

#[test]
fn sign_in_and_enable_history_sync() {
    let fixture = Fixture::new();
    fixture.sync_service.set_signed_out();
    let recorder = fixture.recorder();

    {
        let ht = fixture.histogram_tester();
        recorder.on_session_started();

        fixture.sign_in(true);
        fixture.fire_state_changed(&recorder);

        expect_total_count(&ht, METRIC_NAME_WITHOUT_HISTORY_SYNC, 1);
        expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC, 0);
        expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_WITHOUT_AUTH_ERROR, 0);
        expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_AND_AUTH_ERROR, 0);
    }

    {
        let ht = fixture.histogram_tester();
        recorder.on_session_ended(SESSION_TIME);

        ht.expect_unique_time_sample(METRIC_NAME_WITH_HISTORY_SYNC, SESSION_TIME, 1);
        ht.expect_unique_time_sample(
            METRIC_NAME_WITH_HISTORY_SYNC_WITHOUT_AUTH_ERROR,
            SESSION_TIME,
            1,
        );
        ht.expect_total_count(METRIC_NAME_WITHOUT_HISTORY_SYNC, 0);
        ht.expect_total_count(METRIC_NAME_WITH_HISTORY_SYNC_AND_AUTH_ERROR, 0);
    }
}

#[test]
fn enter_auth_error() {
    let fixture = Fixture::new();
    fixture.sign_in(true);
    let recorder = fixture.recorder();

    {
        let ht = fixture.histogram_tester();
        recorder.on_session_started();
        fixture.sync_service.set_persistent_auth_error();
        fixture.fire_state_changed(&recorder);

        expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC, 1);
        expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_WITHOUT_AUTH_ERROR, 1);
        expect_total_count(&ht, METRIC_NAME_WITHOUT_HISTORY_SYNC, 0);
        expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_AND_AUTH_ERROR, 0);
    }

    {
        let ht = fixture.histogram_tester();
        recorder.on_session_ended(SESSION_TIME);

        expect_unique_time_sample(&ht, METRIC_NAME_WITH_HISTORY_SYNC, SESSION_TIME, 1);
        expect_unique_time_sample(
            &ht,
            METRIC_NAME_WITH_HISTORY_SYNC_AND_AUTH_ERROR,
            SESSION_TIME,
            1,
        );
        expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_WITHOUT_AUTH_ERROR, 0);
        expect_total_count(&ht, METRIC_NAME_WITHOUT_HISTORY_SYNC, 0);
    }
}

#[test]
fn fix_auth_error() {
    let fixture = Fixture::new();
    fixture.sign_in(true);
    fixture.sync_service.set_persistent_auth_error();
    let recorder = fixture.recorder();

    {
        let ht = fixture.histogram_tester();
        recorder.on_session_started();
        fixture.sync_service.clear_auth_error();
        fixture.fire_state_changed(&recorder);

        expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC, 1);
        expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_AND_AUTH_ERROR, 1);
        expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_WITHOUT_AUTH_ERROR, 0);
        expect_total_count(&ht, METRIC_NAME_WITHOUT_HISTORY_SYNC, 0);
    }

    {
        let ht = fixture.histogram_tester();
        recorder.on_session_ended(SESSION_TIME);

        expect_unique_time_sample(&ht, METRIC_NAME_WITH_HISTORY_SYNC, SESSION_TIME, 1);
        expect_unique_time_sample(
            &ht,
            METRIC_NAME_WITH_HISTORY_SYNC_WITHOUT_AUTH_ERROR,
            SESSION_TIME,
            1,
        );
        expect_total_count(&ht, METRIC_NAME_WITHOUT_HISTORY_SYNC, 0);
        expect_total_count(&ht, METRIC_NAME_WITH_HISTORY_SYNC_AND_AUTH_ERROR, 0);
    }
}
