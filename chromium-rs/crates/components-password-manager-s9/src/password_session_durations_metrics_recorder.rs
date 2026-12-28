// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/password_manager/core/browser/password_session_durations_metrics_recorder.{h,cc}`.
//!
//! The recorder tracks the active browsing time that the user spends in each
//! account storage user state, and records each duration as a histogram.
//!
//! The C++ class observes a `syncer::SyncService` and reads its state. No
//! crate has both, so the observer calls are the trait [`SyncServiceObservation`]
//! and the state query is the `SyncService` trait of
//! `components-password-manager-s8`. The histograms go to a
//! [`Histograms`] sink, since `base::UmaHistogramLongTimes` is not in
//! `chromium-base`.
//!
//! The elapsed timers are `std::time::Instant`, as `base::ElapsedTimer` reads
//! the clock of the process.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Instant;

use chromium_base::metrics::Histograms;
use chromium_base::time::TimeDelta;
use components_password_manager_s5::features_util::PasswordAccountStorageUserState as MetricsUserState;
use components_password_manager_s5::password_manager_metrics_util::get_password_account_storage_user_state_histogram_suffix;
use components_password_manager_s8::features::password_manager_features_util::{
    compute_password_account_storage_user_state, PasswordAccountStorageUserState,
};
use components_password_manager_s8::sync_service::SyncService;
use components_sync_s2::service::sync_service_observer::SyncServiceObserver;

/// The observer calls of `syncer::SyncService` that the recorder makes:
/// `ScopedObservation::Observe`, and the removal of the observation when the
/// recorder is destroyed.
pub trait SyncServiceObservation<S: ?Sized> {
    /// `AddObserver`: the service calls `observer` until it is removed.
    fn add_observer(&self, observer: Weak<dyn SyncServiceObserver<SyncService = S>>);
    /// `RemoveObserver`.
    fn remove_observer(&self, observer: &Weak<dyn SyncServiceObserver<SyncService = S>>);
}

/// The metrics name suffix and the value of a user state.
fn to_metrics_user_state(state: PasswordAccountStorageUserState) -> MetricsUserState {
    match state {
        PasswordAccountStorageUserState::SignedOutUser => MetricsUserState::SignedOutUser,
        PasswordAccountStorageUserState::SignedInUser => MetricsUserState::SignedInUser,
        PasswordAccountStorageUserState::SignedInAccountStoreUser => {
            MetricsUserState::SignedInAccountStoreUser
        }
        PasswordAccountStorageUserState::SyncUser => MetricsUserState::SyncUser,
    }
}

/// `LogStateDuration`: records `session_length` in the histogram of
/// `user_state`. The histogram takes milliseconds, as `UmaHistogramLongTimes`
/// does.
fn log_state_duration(
    histograms: &Histograms,
    user_state: PasswordAccountStorageUserState,
    session_length: TimeDelta,
) {
    let suffix =
        get_password_account_storage_user_state_histogram_suffix(to_metrics_user_state(user_state));
    let name = format!("PasswordManager.AccountStorageUserStateDuration.{suffix}");
    histograms.record(&name, session_length.in_millis());
}

/// The time since `start`, as a [`TimeDelta`].
fn elapsed(start: Instant) -> TimeDelta {
    TimeDelta::from_micros(i64::try_from(start.elapsed().as_micros()).unwrap_or(i64::MAX))
}

/// `PasswordSessionDurationsMetricsRecorder`. It is an observer of the sync
/// service, which it holds through `Rc`, and is shared through `Rc` as well.
pub struct PasswordSessionDurationsMetricsRecorder<
    S: SyncService + SyncServiceObservation<S> + ?Sized + 'static,
> {
    histograms: Histograms,
    /// `sync_service_`: `None` in incognito profiles or with a command line flag.
    sync_service: Option<Rc<S>>,
    /// The observation of `sync_service`, which is removed in `Drop`.
    observer: RefCell<Option<Weak<dyn SyncServiceObserver<SyncService = S>>>>,
    /// Elapsed active session time while the browser is open. `None` if there
    /// is no active session.
    total_session_timer: RefCell<Option<Instant>>,
    /// The current state of the user. Whenever it changes, duration metrics
    /// are recorded.
    user_state: Cell<PasswordAccountStorageUserState>,
    /// Elapsed active session time in the current state. `None` if there is no
    /// active session.
    user_state_session_timer: RefCell<Option<Instant>>,
}

impl<S: SyncService + SyncServiceObservation<S> + ?Sized + 'static>
    PasswordSessionDurationsMetricsRecorder<S>
{
    /// The constructor. `sync_service` may be `None` (in incognito profiles or
    /// due to a command line flag). If it is set, the recorder observes it.
    pub fn new(sync_service: Option<Rc<S>>, histograms: Histograms) -> Rc<Self> {
        let user_state = compute_password_account_storage_user_state(sync_service.as_deref());
        let recorder = Rc::new(Self {
            histograms,
            sync_service,
            observer: RefCell::new(None),
            total_session_timer: RefCell::new(None),
            user_state: Cell::new(user_state),
            user_state_session_timer: RefCell::new(None),
        });
        if let Some(service) = &recorder.sync_service {
            let weak: Weak<Self> = Rc::downgrade(&recorder);
            let observer: Weak<dyn SyncServiceObserver<SyncService = S>> = weak;
            service.add_observer(observer.clone());
            *recorder.observer.borrow_mut() = Some(observer);
        }
        recorder
    }

    /// `OnSessionStarted`: a browsing session started.
    pub fn on_session_started(&self, _session_start: chromium_base::time::TimeTicks) {
        *self.total_session_timer.borrow_mut() = Some(Instant::now());
        *self.user_state_session_timer.borrow_mut() = Some(Instant::now());
    }

    /// `OnSessionEnded`: a browsing session ended, with `session_length` of
    /// inactive time removed. A zero `session_length` means the session length
    /// is the time of the total session timer.
    pub fn on_session_ended(&self, session_length: TimeDelta) {
        // If there was no active session, just ignore this call.
        let total_session_timer = self.total_session_timer.borrow().as_ref().copied();
        let Some(total_start) = total_session_timer else {
            return;
        };
        let session_length = if session_length == TimeDelta::ZERO {
            // During Profile teardown, this method is called with a session
            // length of zero.
            elapsed(total_start)
        } else {
            session_length
        };

        // The user state timer is set with the total timer, so it is there.
        // If it is not, its elapsed time counts as zero.
        debug_assert!(self.user_state_session_timer.borrow().is_some());
        let total_session_time = elapsed(total_start);
        let user_state_session_time = self
            .user_state_session_timer
            .borrow()
            .map_or(TimeDelta::ZERO, elapsed);
        *self.total_session_timer.borrow_mut() = None;
        *self.user_state_session_timer.borrow_mut() = None;

        // Subtract any time the user was inactive from the session length. If
        // this gives a negative length, which can happen if the state changed
        // after the user became inactive, log the length as zero.
        let inactive_time = total_session_time - session_length;
        let effective_session_time = (user_state_session_time - inactive_time).max(TimeDelta::ZERO);
        log_state_duration(
            &self.histograms,
            self.user_state.get(),
            effective_session_time,
        );
    }

    /// `CheckForUserStateChange`: records the time of the old state if the
    /// state of the user has changed.
    fn check_for_user_state_change(&self) {
        let new_user_state =
            compute_password_account_storage_user_state(self.sync_service.as_deref());
        // If the state is unchanged, nothing to do.
        if new_user_state == self.user_state.get() {
            return;
        }
        // The state has changed. Record the time of the just-ended part of the
        // session, and start the time of the new state. If there is no active
        // session yet, there is nothing to record.
        if self.total_session_timer.borrow().is_some() {
            let started = *self.user_state_session_timer.borrow();
            if let Some(started) = started {
                log_state_duration(&self.histograms, self.user_state.get(), elapsed(started));
            }
            *self.user_state_session_timer.borrow_mut() = Some(Instant::now());
        }
        self.user_state.set(new_user_state);
    }

    /// The user state that the recorder currently has. The C++ code keeps it
    /// in the member `user_state_`.
    pub fn user_state(&self) -> PasswordAccountStorageUserState {
        self.user_state.get()
    }
}

impl<S: SyncService + SyncServiceObservation<S> + ?Sized + 'static> SyncServiceObserver
    for PasswordSessionDurationsMetricsRecorder<S>
{
    type SyncService = S;

    /// `OnStateChanged`: the state of the sync service changed.
    fn on_state_changed(&self, _sync: &S) {
        self.check_for_user_state_change();
    }

    /// `OnSyncShutdown`. It is unreachable: the service owning this instance is
    /// shut down before the sync service.
    fn on_sync_shutdown(&self, _sync: &S) {
        unreachable!("the sync service shuts down after the recorder that observes it");
    }
}

impl<S: SyncService + SyncServiceObservation<S> + ?Sized + 'static> Drop
    for PasswordSessionDurationsMetricsRecorder<S>
{
    /// The C++ destructor DCHECKs that `OnSessionEnded` was called, then ends
    /// the observation.
    fn drop(&mut self) {
        debug_assert!(
            self.total_session_timer.get_mut().is_none(),
            "Missing a call to OnSessionEnded()."
        );
        if let (Some(service), Some(observer)) =
            (&self.sync_service, self.observer.get_mut().take())
        {
            service.remove_observer(&observer);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use components_password_manager_s8::sync_service::{
        DisableReason, SyncUserSettingsView, TransportState, UserActionableError,
    };
    use components_signin_s5::account_info::CoreAccountInfo;
    use components_sync_base_2::DataTypeSet;
    use components_sync_s1::base::user_selectable_type::UserSelectableTypeSet;

    const SIGNED_OUT: &str = "PasswordManager.AccountStorageUserStateDuration.SignedOutUser";
    const SYNC: &str = "PasswordManager.AccountStorageUserStateDuration.SyncUser";

    /// The user settings of the fake. The recorder never reads them.
    struct NoSettings;

    impl SyncUserSettingsView for NoSettings {
        fn get_selected_types(&self) -> UserSelectableTypeSet {
            unreachable!("the recorder does not read the settings")
        }
        fn is_passphrase_required(&self) -> bool {
            false
        }
        fn is_trusted_vault_key_required(&self) -> bool {
            false
        }
        fn is_using_explicit_passphrase(&self) -> bool {
            false
        }
    }

    /// A sync service whose state the test sets. It keeps its observers and
    /// tells them when the state changes, as the service does.
    #[derive(Default)]
    struct FakeSync {
        sync_feature_enabled: Cell<bool>,
        not_signed_in: Cell<bool>,
        observers: RefCell<Vec<Weak<dyn SyncServiceObserver<SyncService = FakeSync>>>>,
    }

    impl FakeSync {
        /// Changes whether the sync feature is on, then calls the observers.
        fn set_sync_feature_enabled(&self, enabled: bool) {
            self.sync_feature_enabled.set(enabled);
            let observers: Vec<_> = self
                .observers
                .borrow()
                .iter()
                .filter_map(Weak::upgrade)
                .collect();
            for observer in observers {
                observer.on_state_changed(self);
            }
        }
    }

    impl SyncServiceObservation<FakeSync> for FakeSync {
        fn add_observer(&self, observer: Weak<dyn SyncServiceObserver<SyncService = FakeSync>>) {
            self.observers.borrow_mut().push(observer);
        }
        fn remove_observer(
            &self,
            observer: &Weak<dyn SyncServiceObserver<SyncService = FakeSync>>,
        ) {
            self.observers
                .borrow_mut()
                .retain(|other| !Weak::ptr_eq(other, observer));
        }
    }

    impl SyncService for FakeSync {
        type UserSettings = NoSettings;

        fn is_local_sync_enabled(&self) -> bool {
            false
        }
        fn is_sync_feature_enabled(&self) -> bool {
            self.sync_feature_enabled.get()
        }
        fn get_transport_state(&self) -> TransportState {
            TransportState::Disabled
        }
        fn has_disable_reason(&self, reason: DisableReason) -> bool {
            reason == DisableReason::NotSignedIn && self.not_signed_in.get()
        }
        fn get_disable_reasons(&self) -> Vec<DisableReason> {
            Vec::new()
        }
        fn get_user_settings(&self) -> &NoSettings {
            &NoSettings
        }
        fn get_active_data_types(&self) -> DataTypeSet {
            DataTypeSet::default()
        }
        fn get_account_info(&self) -> CoreAccountInfo {
            CoreAccountInfo::default()
        }
        fn is_engine_initialized(&self) -> bool {
            false
        }
        fn get_user_actionable_error(&self) -> UserActionableError {
            UserActionableError::Other
        }
    }

    /// A signed-out fake: the recorder starts in the signed-out state.
    fn signed_out_service() -> Rc<FakeSync> {
        let service = Rc::new(FakeSync::default());
        service.not_signed_in.set(true);
        service
    }

    #[test]
    fn ending_a_session_that_never_started_records_nothing() {
        let histograms = Histograms::default();
        let recorder =
            PasswordSessionDurationsMetricsRecorder::<FakeSync>::new(None, histograms.clone());
        recorder.on_session_ended(TimeDelta::ZERO);
        assert!(histograms.samples(SIGNED_OUT).is_empty());
    }

    #[test]
    fn session_without_inactive_time_records_its_length_in_the_state() {
        let histograms = Histograms::default();
        let recorder =
            PasswordSessionDurationsMetricsRecorder::<FakeSync>::new(None, histograms.clone());
        recorder.on_session_started(chromium_base::time::TimeTicks::default());
        recorder.on_session_ended(TimeDelta::ZERO);
        let samples = histograms.samples(SIGNED_OUT);
        assert_eq!(samples.len(), 1);
        // The test session takes a few milliseconds at most.
        assert!((0..60_000).contains(&samples[0]), "{samples:?}");
        // The session is over, so a second end is ignored.
        recorder.on_session_ended(TimeDelta::ZERO);
        assert_eq!(histograms.samples(SIGNED_OUT).len(), 1);
    }

    #[test]
    fn inactive_time_is_subtracted_from_the_session() {
        let histograms = Histograms::default();
        let recorder =
            PasswordSessionDurationsMetricsRecorder::<FakeSync>::new(None, histograms.clone());
        recorder.on_session_started(chromium_base::time::TimeTicks::default());
        // The session counts as one hour of activity, which is more than the
        // real time of the test. The inactive part is the difference, so the
        // recorded length is close to an hour.
        recorder.on_session_ended(TimeDelta::from_millis(3_600_000));
        let samples = histograms.samples(SIGNED_OUT);
        assert_eq!(samples.len(), 1);
        assert!((3_599_000..=3_600_000).contains(&samples[0]), "{samples:?}");
    }

    #[test]
    fn negative_effective_time_is_recorded_as_zero() {
        let histograms = Histograms::default();
        let recorder =
            PasswordSessionDurationsMetricsRecorder::<FakeSync>::new(None, histograms.clone());
        recorder.on_session_started(chromium_base::time::TimeTicks::default());
        // The inactive time is larger than the session: the length is clamped
        // at zero, as in C++.
        recorder.on_session_ended(TimeDelta::from_millis(-3_600_000));
        assert_eq!(histograms.samples(SIGNED_OUT), vec![0]);
    }

    #[test]
    fn change_of_state_records_the_old_state_and_starts_the_new_one() {
        let histograms = Histograms::default();
        let service = signed_out_service();
        let recorder =
            PasswordSessionDurationsMetricsRecorder::new(Some(service.clone()), histograms.clone());
        assert_eq!(
            recorder.user_state(),
            PasswordAccountStorageUserState::SignedOutUser
        );
        recorder.on_session_started(chromium_base::time::TimeTicks::default());

        service.set_sync_feature_enabled(true);
        assert_eq!(histograms.samples(SIGNED_OUT).len(), 1);
        assert!(histograms.samples(SYNC).is_empty());
        assert_eq!(
            recorder.user_state(),
            PasswordAccountStorageUserState::SyncUser
        );

        recorder.on_session_ended(TimeDelta::ZERO);
        assert_eq!(histograms.samples(SYNC).len(), 1);
        drop(recorder);
        assert!(service.observers.borrow().is_empty());
    }

    #[test]
    fn change_of_state_without_session_records_nothing() {
        let histograms = Histograms::default();
        let service = signed_out_service();
        let recorder =
            PasswordSessionDurationsMetricsRecorder::new(Some(service.clone()), histograms.clone());
        service.set_sync_feature_enabled(true);
        assert_eq!(
            recorder.user_state(),
            PasswordAccountStorageUserState::SyncUser
        );
        assert!(histograms.samples(SIGNED_OUT).is_empty());
        assert!(histograms.samples(SYNC).is_empty());
    }
}
