// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `HistorySyncSessionDurationsMetricsRecorder`, from
//! `components/sync/service/history_sync_session_durations_metrics_recorder.h`
//! and `.cc`.
//!
//! The C++ observes the sync service in its constructor, and removes the
//! observation in its destructor. Here the recorder implements
//! [`SyncServiceObserver`], and the owner adds it to the service and removes it
//! again. The C++ `base::ElapsedTimer` reads the time from a [`Clock`].
//!
//! The C++ `base::ElapsedTimer` uses `TimeTicks`, so the timers here are
//! `TimeTicks` read from the clock.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use components_optimization_guide_s1::profile_metrics_service::ProfileMetricsService;
use components_sync_s1::base::user_selectable_type::{UserSelectableType, UserSelectableTypeSet};
use components_sync_s2::service::sync_service_observer::SyncServiceObserver;
use components_sync_s6::service::sync_service::{SyncService, TransportState};

/// The calls that the recorder makes on the sync service: the selected types
/// (`GetUserSettings()->GetSelectedTypes()`), the transport state and the
/// cached persistent auth error. Every [`SyncService`] has them, so the
/// recorder can be built on a smaller fake of the service.
pub trait HistorySyncState {
    /// `GetUserSettings()->GetSelectedTypes()`.
    fn selected_types(&self) -> UserSelectableTypeSet;

    /// `GetTransportState()`.
    fn transport_state(&self) -> TransportState;

    /// `HasCachedPersistentAuthErrorForMetrics()`.
    fn has_cached_persistent_auth_error_for_metrics(&self) -> bool;
}

impl<T: SyncService + ?Sized> HistorySyncState for T {
    fn selected_types(&self) -> UserSelectableTypeSet {
        self.get_user_settings().get_selected_types()
    }

    fn transport_state(&self) -> TransportState {
        self.get_transport_state()
    }

    fn has_cached_persistent_auth_error_for_metrics(&self) -> bool {
        SyncService::has_cached_persistent_auth_error_for_metrics(self)
    }
}

/// `HistorySyncStatus`: whether history sync is on, and whether it has an
/// error.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HistorySyncStatus {
    Disabled,
    EnabledWithoutError,
    EnabledWithError,
}

/// `SubtractInactiveTime()`: the session length without the inactive time. A
/// negative result is logged as zero.
fn subtract_inactive_time(total_length: TimeDelta, inactive_time: TimeDelta) -> TimeDelta {
    // Subtract any time the user was inactive from our session length. If this
    // ends up giving the session negative length, which can happen if the
    // feature state changed after the user became inactive, log the length as
    // 0.
    let session_length = total_length - inactive_time;
    if session_length.in_micros() < 0 {
        TimeDelta::default()
    } else {
        session_length
    }
}

/// `LogDuration()`: one sample of the duration, in the histogram that has the
/// given suffix.
fn log_duration(
    histogram_suffix: &str,
    session_length: TimeDelta,
    profile_metrics_service: &ProfileMetricsService,
) {
    profile_metrics_service.uma_histogram_custom_times(
        &format!("Session.TotalDurationMax1Day.{histogram_suffix}"),
        session_length,
        TimeDelta::from_millis(1),
        TimeDelta::from_hours(24),
        50,
    );
}

/// `syncer::HistorySyncSessionDurationsMetricsRecorder`.
///
/// The sync service and the profile metrics service are owned by the caller,
/// and must outlive this object.
///
/// `S` is the sync service, `dyn SyncService` for the real one.
pub struct HistorySyncSessionDurationsMetricsRecorder<
    'a,
    S: HistorySyncState + ?Sized = dyn SyncService + 'a,
> {
    // Null when sync is disabled by a command line flag.
    sync_service: Option<&'a S>,
    profile_metrics_service: &'a ProfileMetricsService,
    clock: Rc<dyn Clock>,
    history_sync_status: Cell<HistorySyncStatus>,
    // Tracks the elapsed active session time while the browser is open. The
    // start is absent if there's no active session.
    total_session_timer: Cell<Option<TimeTicks>>,
    // Tracks the elapsed active session time in the current history-sync-enabled
    // state. The start is absent if there's no active session.
    history_sync_state_timer: Cell<Option<TimeTicks>>,
}

impl<'a, S: HistorySyncState + ?Sized> HistorySyncSessionDurationsMetricsRecorder<'a, S> {
    /// The constructor. It reads the initial state of history sync.
    pub fn new(
        sync_service: Option<&'a S>,
        profile_metrics_service: &'a ProfileMetricsService,
        clock: Rc<dyn Clock>,
    ) -> Self {
        let recorder = Self {
            sync_service,
            profile_metrics_service,
            clock,
            history_sync_status: Cell::new(HistorySyncStatus::Disabled),
            total_session_timer: Cell::new(None),
            history_sync_state_timer: Cell::new(None),
        };
        // Get the initial state.
        recorder
            .history_sync_status
            .set(recorder.determine_history_sync_status());
        recorder
    }

    /// `OnSessionStarted()`: informs this service that a session started.
    pub fn on_session_started(&self) {
        let now = self.clock.now_ticks();
        self.total_session_timer.set(Some(now));
        self.history_sync_state_timer.set(Some(now));
    }

    /// `OnSessionEnded(session_length)`. Without an active session this does
    /// nothing.
    ///
    /// # Panics
    ///
    /// Panics if a session is active but its history sync state timer is not,
    /// as the C++ `CHECK` does.
    pub fn on_session_ended(&self, session_length: TimeDelta) {
        let Some(total_start) = self.total_session_timer.get() else {
            // If there was no active session, just ignore this call.
            return;
        };
        let Some(history_start) = self.history_sync_state_timer.get() else {
            panic!("CHECK failed: history_sync_state_timer_");
        };
        let now = self.clock.now_ticks();
        let mut session_length = session_length;
        if session_length.in_micros() == 0 {
            // During Profile teardown, this method is called with a
            // `session_length` of zero.
            session_length = now - total_start;
        }

        let total_session_time = now - total_start;
        let history_sync_state_session_time = now - history_start;
        self.total_session_timer.set(None);
        self.history_sync_state_timer.set(None);

        let total_inactivity_time = total_session_time - session_length;
        self.log_history_sync_duration(
            self.history_sync_status.get(),
            subtract_inactive_time(history_sync_state_session_time, total_inactivity_time),
        );
    }

    /// `DetermineHistorySyncStatus()`.
    fn determine_history_sync_status(&self) -> HistorySyncStatus {
        let Some(sync_service) = self.sync_service else {
            return HistorySyncStatus::Disabled;
        };
        if !sync_service
            .selected_types()
            .contains(&UserSelectableType::History)
        {
            return HistorySyncStatus::Disabled;
        }
        if sync_service.transport_state() == TransportState::Paused
            || sync_service.has_cached_persistent_auth_error_for_metrics()
        {
            return HistorySyncStatus::EnabledWithError;
        }
        HistorySyncStatus::EnabledWithoutError
    }

    /// `LogHistorySyncDuration()`. "WithHistorySync" is logged whether or not
    /// there is an auth error.
    fn log_history_sync_duration(
        &self,
        history_sync_status: HistorySyncStatus,
        session_length: TimeDelta,
    ) {
        let profile = self.profile_metrics_service;
        match history_sync_status {
            HistorySyncStatus::Disabled => {
                log_duration("WithoutHistorySync", session_length, profile);
            }
            HistorySyncStatus::EnabledWithoutError => {
                log_duration("WithHistorySyncWithoutAuthError", session_length, profile);
                log_duration("WithHistorySync", session_length, profile);
            }
            HistorySyncStatus::EnabledWithError => {
                log_duration("WithHistorySyncAndAuthError", session_length, profile);
                log_duration("WithHistorySync", session_length, profile);
            }
        }
    }
}

impl<S: HistorySyncState + ?Sized> Drop for HistorySyncSessionDurationsMetricsRecorder<'_, S> {
    /// The destructor. The C++ `DCHECK`s that the session ended, and removes
    /// the observation, which the owner does here.
    fn drop(&mut self) {
        debug_assert!(
            self.total_session_timer.get().is_none(),
            "Missing a call to OnSessionEnded()."
        );
    }
}

impl<S: HistorySyncState + ?Sized> SyncServiceObserver
    for HistorySyncSessionDurationsMetricsRecorder<'_, S>
{
    type SyncService = S;

    /// `OnStateChanged()`: when the history sync status changes during a
    /// session, the time so far is logged and a new state timer starts.
    fn on_state_changed(&self, _sync: &Self::SyncService) {
        let new_history_sync_status = self.determine_history_sync_status();
        let old_history_sync_status = self.history_sync_status.get();
        if old_history_sync_status == new_history_sync_status {
            return;
        }
        // If there's an ongoing session, record it and start a new one.
        if let Some(history_start) = self.history_sync_state_timer.get() {
            let now = self.clock.now_ticks();
            self.log_history_sync_duration(old_history_sync_status, now - history_start);
            self.history_sync_state_timer.set(Some(now));
        }
        self.history_sync_status.set(new_history_sync_status);
    }

    /// `OnSyncShutdown()`. It is unreachable, since the service that owns this
    /// instance is shut down before the sync service.
    ///
    /// # Panics
    ///
    /// Panics, as the C++ `NOTREACHED()` does.
    fn on_sync_shutdown(&self, _sync: &Self::SyncService) {
        panic!("NOTREACHED: the owner of the recorder shuts down first");
    }
}

#[cfg(test)]
mod tests;
