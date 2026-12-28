// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/sync/service/sync_session_durations_metrics_recorder.h`
//! and `.cc`.
//!
//! The C++ observes the sync service and the identity manager with
//! `ScopedObservation`s. Here the owner forwards the events: the recorder
//! implements [`SyncServiceObserver`], and its identity manager events are the
//! methods `on_*` of the same names as the C++ observer methods. The owner
//! calls them from the observers of the identity manager.
//!
//! `base::ElapsedTimer` reads `TimeTicks` from a [`Clock`]. The `UmaHistogram*`
//! calls go to a [`Histograms`], and the per-profile histograms go to the
//! [`ProfileMetricsService`]. The feature list is copied at construction.

use std::cell::Cell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use components_optimization_guide_s1::profile_metrics_service::ProfileMetricsService;
use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s5::account_info::CoreAccountInfo;
use components_sync_s17::history_sync_session_durations_metrics_recorder::HistorySyncSessionDurationsMetricsRecorder;
use components_sync_s2::service::sync_service_observer::SyncServiceObserver;
use components_sync_s6::service::sync_service::{SyncService, TransportState};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};

use components_sync_s1::base::features::SYNC_SESSION_DURATIONS_WAIT_FOR_REFRESH_TOKENS;

/// The signin status that the recorder reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SigninStatus {
    SignedIn = 0,
    SignedInWithError = 1,
    SignedOut = 2,
}

/// `FeatureState`: the state starts as `Unknown`. After it moves out of
/// `Unknown`, it can alternate between `Off` and `On`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FeatureState {
    Unknown = 0,
    Off = 1,
    On = 2,
}

/// `InternalSigninStatus`: the same as [`SigninStatus`], with the extra state
/// `TokensNotLoaded` for a primary account whose refresh tokens are not loaded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InternalSigninStatus {
    TokensNotLoaded,
    SignedIn,
    SignedInWithError,
    SignedOut,
}

/// The identity manager calls that the recorder makes. `IdentityManager` of
/// `components-signin-s6` implements it.
pub trait IdentityManagerForSessionDurations {
    /// `HasPrimaryAccount(consent)`.
    fn has_primary_account(&self, consent: ConsentLevel) -> bool;
    /// `AreRefreshTokensLoaded()`.
    fn are_refresh_tokens_loaded(&self) -> bool;
    /// `GetPrimaryAccountId(consent)`.
    fn get_primary_account_id(&self, consent: ConsentLevel) -> CoreAccountId;
    /// `HasAccountWithRefreshToken(account_id)`.
    fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool;
    /// `HasAccountWithRefreshTokenInPersistentErrorState(account_id)`.
    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool;
    /// `GetAccountsInCookieJar()`.
    fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo;
    /// `GetCachedAccountsInCookieJar()`.
    fn get_cached_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo;
}

impl<S> IdentityManagerForSessionDurations
    for components_signin_s6::identity_manager::IdentityManager<S>
where
    S: components_signin_s6::identity_manager::IdentityManagerServices,
{
    fn has_primary_account(&self, consent: ConsentLevel) -> bool {
        components_signin_s6::identity_manager::IdentityManager::has_primary_account(self, consent)
    }
    fn are_refresh_tokens_loaded(&self) -> bool {
        components_signin_s6::identity_manager::IdentityManager::are_refresh_tokens_loaded(self)
    }
    fn get_primary_account_id(&self, consent: ConsentLevel) -> CoreAccountId {
        components_signin_s6::identity_manager::IdentityManager::get_primary_account_id(
            self, consent,
        )
    }
    fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool {
        components_signin_s6::identity_manager::IdentityManager::has_account_with_refresh_token(
            self, account_id,
        )
    }
    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool {
        components_signin_s6::identity_manager::IdentityManager::has_account_with_refresh_token_in_persistent_error_state(
            self, account_id,
        )
    }
    fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo {
        components_signin_s6::identity_manager::IdentityManager::get_accounts_in_cookie_jar(self)
    }
    fn get_cached_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo {
        components_signin_s6::identity_manager::IdentityManager::get_cached_accounts_in_cookie_jar(
            self,
        )
    }
}

/// `GetFeatureStates()`: one number for a pair of signin and sync states, for
/// the switch in `LogSyncAndAccountDuration`.
fn get_feature_states(signin_status: SigninStatus, sync_status: FeatureState) -> i32 {
    100 * (signin_status as i32) + (sync_status as i32)
}

/// `SubtractInactiveTime()`: the session length without the inactive time, and
/// zero if that is negative.
fn subtract_inactive_time(total_length: TimeDelta, inactive_time: TimeDelta) -> TimeDelta {
    let session_length = total_length - inactive_time;
    if session_length.in_micros() < 0 {
        TimeDelta::default()
    } else {
        session_length
    }
}

/// `LogDuration()`: the per-profile custom-times histogram and the UMA long
/// times histogram, each with one sample.
fn log_duration(
    histogram_suffix: &str,
    session_length: TimeDelta,
    profile_metrics_service: &ProfileMetricsService,
    histograms: &Histograms,
) {
    profile_metrics_service.uma_histogram_custom_times(
        &format!("Session.TotalDurationMax1Day.{histogram_suffix}"),
        session_length,
        TimeDelta::from_millis(1),
        TimeDelta::from_hours(24),
        50,
    );
    histograms.record(
        &format!("Session.TotalDuration.{histogram_suffix}"),
        session_length.in_millis(),
    );
}

/// `syncer::SyncSessionDurationsMetricsRecorder`.
///
/// The sync service, the identity manager and the profile metrics service are
/// owned by the caller, and must outlive this object.
pub struct SyncSessionDurationsMetricsRecorder<'a> {
    // Null when sync is disabled by a command line flag.
    sync_service: Option<&'a dyn SyncService>,
    identity_manager: &'a dyn IdentityManagerForSessionDurations,
    history_sync_recorder: HistorySyncSessionDurationsMetricsRecorder<'a>,
    profile_metrics_service: &'a ProfileMetricsService,
    clock: Rc<dyn Clock>,
    histograms: Histograms,
    features: FeatureList,

    // Elapsed-time timers. Each is absent if there's no active session.
    total_session_timer: Cell<Option<TimeTicks>>,
    signin_session_timer: Cell<Option<TimeTicks>>,
    sync_account_session_timer: Cell<Option<TimeTicks>>,

    // Whether there is a signed-in account in Gaia cookies.
    cookie_signin_status: Cell<FeatureState>,
    // Whether Chrome currently has a primary account and whether its refresh
    // token is loaded and valid.
    signin_status: Cell<InternalSigninStatus>,
    // Whether or not sync is currently active. Sync is considered to be ON even
    // when paused.
    sync_status: Cell<FeatureState>,
}

impl<'a> SyncSessionDurationsMetricsRecorder<'a> {
    /// The constructor. It reads the initial sync and account state, and logs
    /// nothing until a session starts.
    pub fn new(
        sync_service: Option<&'a dyn SyncService>,
        identity_manager: &'a dyn IdentityManagerForSessionDurations,
        profile_metrics_service: &'a ProfileMetricsService,
        clock: Rc<dyn Clock>,
        histograms: Histograms,
        features: FeatureList,
    ) -> Self {
        let history_sync_recorder = HistorySyncSessionDurationsMetricsRecorder::new(
            sync_service,
            profile_metrics_service,
            clock.clone(),
        );
        let recorder = Self {
            sync_service,
            identity_manager,
            history_sync_recorder,
            profile_metrics_service,
            clock,
            histograms,
            features,
            total_session_timer: Cell::new(None),
            signin_session_timer: Cell::new(None),
            sync_account_session_timer: Cell::new(None),
            cookie_signin_status: Cell::new(FeatureState::Unknown),
            signin_status: Cell::new(InternalSigninStatus::TokensNotLoaded),
            sync_status: Cell::new(FeatureState::Unknown),
        };
        recorder
            .signin_status
            .set(recorder.determine_browser_signin_status());
        recorder.sync_status.set(recorder.determine_sync_status());
        let accounts_in_cookie_jar_info = identity_manager.get_accounts_in_cookie_jar();
        if accounts_in_cookie_jar_info.are_accounts_fresh() {
            recorder.on_accounts_in_cookie_updated(
                &accounts_in_cookie_jar_info,
                &GoogleServiceAuthError::auth_error_none(),
            );
        }
        recorder
    }

    /// `GetSigninStatus()`: whether the user is signed in. While the refresh
    /// tokens of a primary account are not loaded, and the feature
    /// `SyncSessionDurationsWaitForRefreshTokens` is on, it is `SignedIn`.
    pub fn get_signin_status(&self) -> SigninStatus {
        to_signin_status(self.signin_status.get(), &self.features)
    }

    /// `IsSyncing()`. This is not the same as `sync_status_`: sync is ON even
    /// when it is paused because the user signed out, and `is_syncing` is false
    /// in those cases.
    pub fn is_syncing(&self) -> bool {
        self.signin_status.get() == InternalSigninStatus::SignedIn
            && self.sync_status.get() == FeatureState::On
    }

    /// `OnSessionStarted(session_start)`. The start time is not used: the
    /// timers read the clock, as in C++.
    pub fn on_session_started(&self, _session_start: TimeTicks) {
        let now = self.clock.now_ticks();
        self.total_session_timer.set(Some(now));
        self.signin_session_timer.set(Some(now));
        self.sync_account_session_timer.set(Some(now));
        self.history_sync_recorder.on_session_started();
    }

    /// `OnSessionEnded(session_length)`. Without an active session only the
    /// history sync recorder reacts. A zero `session_length` is replaced by the
    /// elapsed time of the total session timer.
    pub fn on_session_ended(&self, session_length: TimeDelta) {
        self.history_sync_recorder.on_session_ended(session_length);
        let Some(total_start) = self.total_session_timer.get() else {
            return;
        };
        let now = self.clock.now_ticks();
        let session_length = if session_length.in_micros() == 0 {
            now - total_start
        } else {
            session_length
        };
        let total_session_time = now - total_start;
        let signin_session_time = self.elapsed(&self.signin_session_timer, now);
        let sync_account_session_time = self.elapsed(&self.sync_account_session_timer, now);
        self.total_session_timer.set(None);
        self.signin_session_timer.set(None);
        self.sync_account_session_timer.set(None);

        let total_inactivity_time = total_session_time - session_length;
        self.log_signin_duration(subtract_inactive_time(
            signin_session_time,
            total_inactivity_time,
        ));
        self.log_sync_and_account_duration(subtract_inactive_time(
            sync_account_session_time,
            total_inactivity_time,
        ));
    }

    /// The elapsed time of a timer that is set, or zero if it is absent. In C++
    /// the timers are always set when a session is active.
    fn elapsed(&self, timer: &Cell<Option<TimeTicks>>, now: TimeTicks) -> TimeDelta {
        match timer.get() {
            Some(start) => now - start,
            None => TimeDelta::default(),
        }
    }

    /// `OnAccountsInCookieUpdated(info, error)`, called by the owner for the
    /// identity manager event of the same name. An error ignores the update.
    pub fn on_accounts_in_cookie_updated(
        &self,
        accounts_in_cookie_jar_info: &AccountsInCookieJarInfo,
        error: &GoogleServiceAuthError,
    ) {
        if error.state() != State::None {
            return;
        }
        debug_assert!(accounts_in_cookie_jar_info.are_accounts_fresh());
        let new_cookie_signin_status = determine_cookie_signin_status(accounts_in_cookie_jar_info);
        let old_status = self.cookie_signin_status.get();
        if old_status != FeatureState::Unknown
            && new_cookie_signin_status != old_status
            && self.signin_session_timer.get().is_some()
        {
            let now = self.clock.now_ticks();
            self.log_signin_duration(self.elapsed(&self.signin_session_timer, now));
            self.signin_session_timer.set(Some(now));
        }
        self.cookie_signin_status.set(new_cookie_signin_status);
    }

    /// `OnIdentityManagerShutdown()`. The owner stops forwarding events, as the
    /// C++ resets its observation.
    pub fn on_identity_manager_shutdown(&self) {}

    /// `OnStateChanged()` of the sync service observer.
    pub fn on_state_changed(&self) {
        self.handle_sync_and_account_change();
    }

    /// `OnPrimaryAccountChanged(event)`, from the identity manager.
    pub fn on_primary_account_changed(&self) {
        self.handle_sync_and_account_change();
    }

    /// `OnRefreshTokenUpdatedForAccount(account_info)`, from the identity manager.
    pub fn on_refresh_token_updated_for_account(&self, _account_info: &CoreAccountInfo) {
        self.handle_sync_and_account_change();
    }

    /// `OnRefreshTokenRemovedForAccount(account_id)`, from the identity manager.
    pub fn on_refresh_token_removed_for_account(&self, _account_id: &CoreAccountId) {
        self.handle_sync_and_account_change();
    }

    /// `OnRefreshTokensLoaded()`, from the identity manager.
    pub fn on_refresh_tokens_loaded(&self) {
        self.handle_sync_and_account_change();
    }

    /// `OnErrorStateOfRefreshTokenUpdatedForAccount(...)`, from the identity
    /// manager.
    pub fn on_error_state_of_refresh_token_updated_for_account(
        &self,
        _account_info: &CoreAccountInfo,
        _error: &GoogleServiceAuthError,
    ) {
        self.handle_sync_and_account_change();
    }

    /// `ShouldLogUpdate()`: a status changed while a session is active, and the
    /// old status was known.
    fn should_log_update(
        &self,
        new_sync_status: FeatureState,
        new_signin_status: InternalSigninStatus,
    ) -> bool {
        let sync_status_changed = new_sync_status != self.sync_status.get();
        let signin_status_changed = new_signin_status != self.signin_status.get();
        let status_changed = sync_status_changed || signin_status_changed;
        let was_unknown = self.sync_status.get() == FeatureState::Unknown
            || self.signin_status.get() == InternalSigninStatus::TokensNotLoaded;
        self.sync_account_session_timer.get().is_some() && status_changed && !was_unknown
    }

    /// `UpdateSyncAndAccountStatus()`: logs the time in the old state if the
    /// state changed, then stores the new state.
    fn update_sync_and_account_status(
        &self,
        new_sync_status: FeatureState,
        new_signin_status: InternalSigninStatus,
    ) {
        if self.should_log_update(new_sync_status, new_signin_status) {
            let now = self.clock.now_ticks();
            self.log_sync_and_account_duration(self.elapsed(&self.sync_account_session_timer, now));
            self.sync_account_session_timer.set(Some(now));
        }
        self.sync_status.set(new_sync_status);
        self.signin_status.set(new_signin_status);
    }

    /// `HandleSyncAndAccountChange()`.
    fn handle_sync_and_account_change(&self) {
        self.update_sync_and_account_status(
            self.determine_sync_status(),
            self.determine_browser_signin_status(),
        );
    }

    /// `LogSigninDuration()`: the time in the current cookie signin status. If
    /// that status is unknown, the cached cookie jar decides.
    fn log_signin_duration(&self, session_length: TimeDelta) {
        let mut cookie_status_to_log = self.cookie_signin_status.get();
        if cookie_status_to_log == FeatureState::Unknown {
            self.histograms.record(
                "Signin.SessionWithCookieSigninStatusUnknown.Duration",
                session_length.in_millis(),
            );
            cookie_status_to_log = determine_cookie_signin_status(
                &self.identity_manager.get_cached_accounts_in_cookie_jar(),
            );
        }
        match cookie_status_to_log {
            FeatureState::On => log_duration(
                "WithAccount",
                session_length,
                self.profile_metrics_service,
                &self.histograms,
            ),
            FeatureState::Off => log_duration(
                "WithoutAccount",
                session_length,
                self.profile_metrics_service,
                &self.histograms,
            ),
            // C++ `NOTREACHED()`: the status is ON or OFF here.
            FeatureState::Unknown => panic!("cookie_status_to_log should be ON or OFF."),
        }
    }

    /// `LogSyncAndAccountDuration()`: logs the time in the current sync and
    /// account state, under the name for that state.
    fn log_sync_and_account_duration(&self, session_length: TimeDelta) {
        let signin_status_to_log = to_signin_status(self.signin_status.get(), &self.features);
        let key = get_feature_states(signin_status_to_log, self.sync_status.get());
        let is = |signin: SigninStatus, sync: FeatureState| key == get_feature_states(signin, sync);
        let suffix = if is(SigninStatus::SignedIn, FeatureState::On) {
            "OptedInToSyncWithAccount"
        } else if is(SigninStatus::SignedIn, FeatureState::Unknown)
            || is(SigninStatus::SignedIn, FeatureState::Off)
        {
            "NotOptedInToSyncWithAccount"
        } else if is(SigninStatus::SignedInWithError, FeatureState::On) {
            "OptedInToSyncWithoutAccount"
        } else if is(SigninStatus::SignedInWithError, FeatureState::Unknown)
            || is(SigninStatus::SignedInWithError, FeatureState::Off)
        {
            "NotOptedInToSyncWithAccountInAuthError"
        } else if is(SigninStatus::SignedOut, FeatureState::Unknown)
            || is(SigninStatus::SignedOut, FeatureState::Off)
        {
            "NotOptedInToSyncWithoutAccount"
        } else if is(SigninStatus::SignedOut, FeatureState::On) {
            // Signed out with sync on is not logged.
            return;
        } else {
            panic!(
                "Unexpected feature states: {}",
                get_feature_states(signin_status_to_log, self.sync_status.get())
            );
        };
        log_duration(
            suffix,
            session_length,
            self.profile_metrics_service,
            &self.histograms,
        );
    }

    /// `DetermineBrowserSigninStatus()`.
    fn determine_browser_signin_status(&self) -> InternalSigninStatus {
        if !self
            .identity_manager
            .has_primary_account(ConsentLevel::Signin)
        {
            return InternalSigninStatus::SignedOut;
        }
        if !self.identity_manager.are_refresh_tokens_loaded()
            && self
                .features
                .is_enabled(&SYNC_SESSION_DURATIONS_WAIT_FOR_REFRESH_TOKENS)
        {
            return InternalSigninStatus::TokensNotLoaded;
        }
        let primary_account_id = self
            .identity_manager
            .get_primary_account_id(ConsentLevel::Signin);
        if self
            .identity_manager
            .has_account_with_refresh_token(&primary_account_id)
            && !self
                .identity_manager
                .has_account_with_refresh_token_in_persistent_error_state(&primary_account_id)
        {
            InternalSigninStatus::SignedIn
        } else {
            InternalSigninStatus::SignedInWithError
        }
    }

    /// `DetermineSyncStatus()`. A paused or fully active sync is ON. Without a
    /// sync service, or if the sync feature cannot start, it is OFF. Otherwise
    /// the status stays as it was.
    fn determine_sync_status(&self) -> FeatureState {
        let Some(sync_service) = self.sync_service else {
            return FeatureState::Off;
        };
        if !sync_service.can_sync_feature_start() {
            return FeatureState::Off;
        }
        if sync_service.get_transport_state() == TransportState::Paused {
            return FeatureState::On;
        }
        if sync_service.is_sync_feature_active() && sync_service.has_completed_sync_cycle() {
            return FeatureState::On;
        }
        self.sync_status.get()
    }
}

/// `ToSigninStatus()`. `TokensNotLoaded` is `SignedIn`, which is allowed only
/// when the feature `SyncSessionDurationsWaitForRefreshTokens` is on, as the C++
/// `CHECK` requires.
///
/// # Panics
///
/// Panics if `TokensNotLoaded` is given and the feature is off.
fn to_signin_status(status: InternalSigninStatus, features: &FeatureList) -> SigninStatus {
    match status {
        InternalSigninStatus::SignedIn => SigninStatus::SignedIn,
        InternalSigninStatus::SignedInWithError => SigninStatus::SignedInWithError,
        InternalSigninStatus::SignedOut => SigninStatus::SignedOut,
        InternalSigninStatus::TokensNotLoaded => {
            assert!(
                features.is_enabled(&SYNC_SESSION_DURATIONS_WAIT_FOR_REFRESH_TOKENS),
                "CHECK failed: kSyncSessionDurationsWaitForRefreshTokens"
            );
            SigninStatus::SignedIn
        }
    }
}

/// `DetermineCookieSigninStatus()`: ON if the cookie jar has a signed-in account
/// that is potentially invalid, else OFF.
fn determine_cookie_signin_status(
    accounts_in_cookie_jar_info: &AccountsInCookieJarInfo,
) -> FeatureState {
    if accounts_in_cookie_jar_info
        .get_potentially_invalid_signed_in_accounts()
        .is_empty()
    {
        FeatureState::Off
    } else {
        FeatureState::On
    }
}

impl SyncServiceObserver for SyncSessionDurationsMetricsRecorder<'_> {
    type SyncService = dyn SyncService;

    /// `OnStateChanged()`.
    fn on_state_changed(&self, _sync: &Self::SyncService) {
        SyncSessionDurationsMetricsRecorder::on_state_changed(self);
    }

    /// `OnSyncShutdown()`. It is unreachable, since the owner of the recorder
    /// shuts down first.
    ///
    /// # Panics
    ///
    /// Panics, as the C++ `NOTREACHED()` does.
    fn on_sync_shutdown(&self, _sync: &Self::SyncService) {
        panic!("NOTREACHED: the owner of the recorder shuts down first");
    }
}

impl Drop for SyncSessionDurationsMetricsRecorder<'_> {
    fn drop(&mut self) {
        debug_assert!(
            self.total_session_timer.get().is_none(),
            "Missing a call to OnSessionEnded()."
        );
    }
}

#[cfg(test)]
mod tests;
