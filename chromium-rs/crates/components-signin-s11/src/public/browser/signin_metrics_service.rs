// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/browser/signin_metrics_service.{h,cc}`.
//!
//! The service records the sign-in metrics that depend on events of the
//! identity manager. It is an observer of the identity manager, and the
//! identity manager is the trait [`SigninIdentityManager`] here: the port
//! takes only the calls that the service makes, and the real
//! `IdentityManager` implements it below.
//!
//! The C++ class keeps non-owning pointers to its collaborators. The port
//! keeps `Rc` handles instead, so that the forwarder that the identity
//! manager holds can be `'static`. The observer is a [`Forwarder`] that holds
//! a `Weak` to the service, so there is no reference cycle.
//!
//! The Dice branches (`BUILDFLAG(ENABLE_DICE_SUPPORT)`) are ported as taken on
//! desktop platforms, where Dice is enabled.
//!
//! Histograms are recorded in `chromium_base::metrics::Histograms`. Times are
//! recorded in milliseconds, as `UmaHistogramCustomTimes` does. The bucket
//! limits and bucket counts of the C++ `UmaHistogramCustom*` calls are not
//! kept, since the test histograms store the samples only.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time};
use components_optimization_guide_s1::profile_metrics_service::ProfileMetricsService;
use components_prefs_s1::pref_registry::NO_REGISTRATION_FLAGS;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::tribool::{tribool_to_bool_or_die, Tribool};
use components_signin_s2::signin_metrics::{AccessPoint, SourceForRefreshTokenOperation};
use components_signin_s4::active_primary_accounts_metrics_recorder::ActivePrimaryAccountsMetricsRecorder;
use components_signin_s5::account_info::{AccountCapabilitiesApi, AccountInfo, CoreAccountInfo};
use components_signin_s6::identity_manager::{
    IdentityManager, IdentityManagerServices, Observer, PrimaryAccountChangeEvent,
};
use components_signin_s6::primary_account_change_event::{
    PrimaryAccountChangeEvent as ChangeEvent, Type as ChangeType,
};
use components_signin_s8::signin_prefs::{ChromeSigninUserChoice, SigninPrefs};
use components_signin_s9::account_management_type_metrics_recorder::{
    AccountManagedStatusFinderFactory, AccountManagementTypeMetricsRecorder,
    IdentityManagerForMetrics,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

/// The pref that holds the start time of the sign-in that is pending.
const SIGNIN_PENDING_START_TIME_PREF: &str = "signin.signin_pending_start_time";

/// The pref that holds the start time of the paused sync.
const SYNC_PAUSED_START_TIME_PREF: &str = "signin.sync_paused_start_time";

/// The pref that holds, per account, the web sign-in start time. The pref is a
/// dictionary from the account IDs to the start times. It is cleared on the
/// first sign-in to Chrome.
const WEB_SIGNIN_ACCOUNT_START_TIMES_PREF: &str = "signin.web_signin_accounts_start_time_dict";

const SIGNING_PENDING_RESOLUTION_TIME_BASE_HISTOGRAM: &str = "Signin.SigninPending.ResolutionTime.";

const SYNC_PAUSED_RESOLUTION_TIME_BASE_HISTOGRAM: &str = "Signin.SyncPaused.ResolutionTime.";

/// `PendingResolutionSource`. The values are persisted to logs, and must not
/// be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PendingResolutionSource {
    Reauth = 0,
    Signout = 1,
}

impl PendingResolutionSource {
    /// The suffix of the histogram names, as the C++ `resolution_string`.
    fn histogram_suffix(self) -> &'static str {
        match self {
            PendingResolutionSource::Reauth => "Reauth",
            PendingResolutionSource::Signout => "Signout",
        }
    }
}

/// `RecordPendingResolutionTime`.
fn record_pending_resolution_time(
    histograms: &Histograms,
    clock: &dyn Clock,
    histogram_base_name: &str,
    resolution: PendingResolutionSource,
    start_time: Time,
) {
    let name = format!("{histogram_base_name}{}", resolution.histogram_suffix());
    let time_in_pending_state = clock.now() - start_time;
    histograms.record(&name, time_in_pending_state.in_millis());
}

/// `RecordSigninPendingResolution`.
fn record_signin_pending_resolution(
    histograms: &Histograms,
    clock: &dyn Clock,
    resolution: PendingResolutionSource,
    signin_pending_start_time: Time,
    profile_metrics_service: &ProfileMetricsService,
) {
    profile_metrics_service
        .uma_histogram_enumeration("Signin.SigninPending.Resolution", resolution as i64);
    record_pending_resolution_time(
        histograms,
        clock,
        SIGNING_PENDING_RESOLUTION_TIME_BASE_HISTOGRAM,
        resolution,
        signin_pending_start_time,
    );
}

/// `MaybeRecordWebSigninToChromeSigninTimes`. The metric is recorded for some
/// access points only.
fn maybe_record_web_signin_to_chrome_signin_times(
    histograms: &Histograms,
    clock: &dyn Clock,
    web_signin_start_time: Time,
    access_point: AccessPoint,
) {
    let access_point_string = match access_point {
        AccessPoint::ProfileMenuPrimaryButton => "ProfileMenu",
        AccessPoint::PasswordBubble => "PasswordSigninPromo",
        AccessPoint::AddressBubble => "AddressSigninPromo",
        AccessPoint::BookmarkBubble => "BookmarkSigninPromo",
        // All other access point should not record this metric.
        _ => return,
    };
    let name = format!("Signin.WebSignin.TimeToChromeSignin.{access_point_string}");
    let time_in_web_signin_only_until_chrome_signin = clock.now() - web_signin_start_time;
    histograms.record(
        &name,
        time_in_web_signin_only_until_chrome_signin.in_millis(),
    );
}

/// `HasExistingAuthError`. Also ignores refresh token sources from
/// `TokenService_LoadCredentials`, since the state may not be fully
/// initialized yet.
fn has_existing_auth_error(
    auth_error_pref_recorded: bool,
    token_operation_source: SourceForRefreshTokenOperation,
) -> bool {
    auth_error_pref_recorded
        && token_operation_source != SourceForRefreshTokenOperation::TokenServiceLoadCredentials
}

/// The identity manager calls that the metrics service makes. The real
/// `IdentityManager` implements it, and so do the fakes of the tests.
pub trait SigninIdentityManager {
    /// The account capabilities of the extended account info.
    type Capabilities: AccountCapabilitiesApi;

    /// `IdentityManager::HasPrimaryAccount`.
    fn has_primary_account(&self, consent_level: ConsentLevel) -> bool;

    /// `IdentityManager::GetPrimaryAccountInfo`.
    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo;

    /// `IdentityManager::FindExtendedAccountInfo`.
    fn find_extended_account_info(
        &self,
        account_info: &CoreAccountInfo,
    ) -> AccountInfo<Self::Capabilities>;

    /// `IdentityManager::GetExtendedAccountInfoForAccountsWithRefreshToken`.
    fn get_extended_account_info_for_accounts_with_refresh_token(
        &self,
    ) -> Vec<AccountInfo<Self::Capabilities>>;

    /// `IdentityManager::AreRefreshTokensLoaded`.
    fn are_refresh_tokens_loaded(&self) -> bool;

    /// `IdentityManager::GetAccountsWithRefreshTokens`.
    fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo>;

    /// `IdentityManager::AddObserver`.
    fn add_observer(&self, observer: &Rc<dyn Observer<Self::Capabilities>>);

    /// `IdentityManager::RemoveObserver`.
    fn remove_observer(&self, observer: &Rc<dyn Observer<Self::Capabilities>>);
}

impl<S: IdentityManagerServices> SigninIdentityManager for IdentityManager<S> {
    type Capabilities = S::Capabilities;

    fn has_primary_account(&self, consent_level: ConsentLevel) -> bool {
        IdentityManager::has_primary_account(self, consent_level)
    }

    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo {
        IdentityManager::get_primary_account_info(self, consent_level)
    }

    fn find_extended_account_info(
        &self,
        account_info: &CoreAccountInfo,
    ) -> AccountInfo<Self::Capabilities> {
        IdentityManager::find_extended_account_info(self, account_info)
    }

    fn get_extended_account_info_for_accounts_with_refresh_token(
        &self,
    ) -> Vec<AccountInfo<Self::Capabilities>> {
        IdentityManager::get_extended_account_info_for_accounts_with_refresh_token(self)
    }

    fn are_refresh_tokens_loaded(&self) -> bool {
        IdentityManager::are_refresh_tokens_loaded(self)
    }

    fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo> {
        IdentityManager::get_accounts_with_refresh_tokens(self)
    }

    fn add_observer(&self, observer: &Rc<dyn Observer<Self::Capabilities>>) {
        IdentityManager::add_observer(self, observer)
    }

    fn remove_observer(&self, observer: &Rc<dyn Observer<Self::Capabilities>>) {
        IdentityManager::remove_observer(self, observer)
    }
}

/// The view of the identity manager that the account management recorder
/// reads.
struct MetricsView<'a, I: SigninIdentityManager>(&'a I);

impl<I: SigninIdentityManager> IdentityManagerForMetrics for MetricsView<'_, I> {
    fn are_refresh_tokens_loaded(&self) -> bool {
        self.0.are_refresh_tokens_loaded()
    }

    fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo> {
        self.0.get_accounts_with_refresh_tokens()
    }
}

/// `SigninMetricsService`: records the sign-in metrics of the events of the
/// identity manager.
pub struct SigninMetricsService<I, F>
where
    I: SigninIdentityManager,
    F: AccountManagedStatusFinderFactory,
{
    identity_manager: Rc<I>,
    pref_service: Rc<PrefService>,
    /// May be absent. This happens only in tests.
    active_primary_accounts_metrics_recorder: Option<Rc<ActivePrimaryAccountsMetricsRecorder>>,
    profile_metrics_service: Rc<ProfileMetricsService>,
    management_type_recorder: RefCell<AccountManagementTypeMetricsRecorder<F>>,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    /// `identity_manager_scoped_observation_`: set while the service observes
    /// the identity manager.
    observer: RefCell<Option<Rc<dyn Observer<I::Capabilities>>>>,
}

/// The observer that the identity manager holds for a service. It forwards to
/// the service while the service is alive.
struct Forwarder<I, F>(Weak<SigninMetricsService<I, F>>)
where
    I: SigninIdentityManager,
    F: AccountManagedStatusFinderFactory;

impl<I, F> Observer<I::Capabilities> for Forwarder<I, F>
where
    I: SigninIdentityManager + 'static,
    F: AccountManagedStatusFinderFactory + 'static,
{
    fn on_primary_account_changed(&self, event_details: &dyn PrimaryAccountChangeEvent) {
        if let Some(service) = self.0.upgrade() {
            service.on_primary_account_changed(&event_details.to_event());
        }
    }

    fn on_error_state_of_refresh_token_updated_for_account(
        &self,
        account_info: &CoreAccountInfo,
        error: &GoogleServiceAuthError,
        token_operation_source: SourceForRefreshTokenOperation,
    ) {
        if let Some(service) = self.0.upgrade() {
            service.on_error_state_of_refresh_token_updated_for_account(
                account_info,
                error,
                token_operation_source,
            );
        }
    }

    fn on_extended_account_info_updated(&self, info: &AccountInfo<I::Capabilities>) {
        if let Some(service) = self.0.upgrade() {
            service.on_extended_account_info_updated(info);
        }
    }

    fn on_refresh_token_removed_for_account(&self, account_id: &CoreAccountId) {
        if let Some(service) = self.0.upgrade() {
            service.on_refresh_token_removed_for_account(account_id);
        }
    }

    fn on_refresh_tokens_loaded(&self) {
        if let Some(service) = self.0.upgrade() {
            service.on_refresh_tokens_loaded();
        }
    }

    fn on_identity_manager_shutdown(&self) {
        if let Some(service) = self.0.upgrade() {
            service
                .management_type_recorder
                .borrow_mut()
                .on_identity_manager_shutdown();
        }
    }
}

impl<I, F> SigninMetricsService<I, F>
where
    I: SigninIdentityManager + 'static,
    F: AccountManagedStatusFinderFactory + 'static,
{
    /// The constructor. The service starts observing the identity manager, and
    /// then records the managed status of the accounts that are known.
    ///
    /// `active_primary_accounts_metrics_recorder` may be `None` (this should
    /// happen only in tests).
    ///
    /// The service is returned in an `Rc`, because the identity manager holds
    /// an observer that refers back to it.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        identity_manager: Rc<I>,
        pref_service: Rc<PrefService>,
        active_primary_accounts_metrics_recorder: Option<Rc<ActivePrimaryAccountsMetricsRecorder>>,
        profile_metrics_service: Rc<ProfileMetricsService>,
        histograms: Histograms,
        clock: Rc<dyn Clock>,
        account_management_finder_factory: F,
    ) -> Rc<Self> {
        let management_type_recorder = AccountManagementTypeMetricsRecorder::new(
            &MetricsView(identity_manager.as_ref()),
            account_management_finder_factory,
        );
        let service = Rc::new(SigninMetricsService {
            identity_manager,
            pref_service,
            active_primary_accounts_metrics_recorder,
            profile_metrics_service,
            management_type_recorder: RefCell::new(management_type_recorder),
            histograms,
            clock,
            observer: RefCell::new(None),
        });
        let forwarder: Rc<dyn Observer<I::Capabilities>> =
            Rc::new(Forwarder(Rc::downgrade(&service)));
        service.identity_manager.add_observer(&forwarder);
        *service.observer.borrow_mut() = Some(forwarder);

        service.update_is_managed_for_all_accounts();
        service
    }
}

impl<I, F> SigninMetricsService<I, F>
where
    I: SigninIdentityManager,
    F: AccountManagedStatusFinderFactory,
{
    /// `RegisterProfilePrefs`.
    pub fn register_profile_prefs(registry: &PrefRegistrySimple) {
        registry.register_time_pref(
            SIGNIN_PENDING_START_TIME_PREF,
            Time::default(),
            NO_REGISTRATION_FLAGS,
        );
        registry
            .register_dictionary_pref(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF, NO_REGISTRATION_FLAGS);
        registry.register_time_pref(
            SYNC_PAUSED_START_TIME_PREF,
            Time::default(),
            NO_REGISTRATION_FLAGS,
        );
    }

    /// `KeyedService::Shutdown`: `SigninMetricsService::Shutdown` stops
    /// observing the identity manager.
    pub fn shutdown(&self) {
        let observer = self.observer.borrow_mut().take();
        if let Some(observer) = observer {
            self.identity_manager.remove_observer(&observer);
        }
    }

    /// `signin::IdentityManager::Observer::OnPrimaryAccountChanged`.
    ///
    /// # Panics
    ///
    /// Panics if the event is a set of the primary account without an access
    /// point (`CHECK`).
    fn on_primary_account_changed(&self, event_details: &ChangeEvent) {
        match event_details.get_event_type_for(ConsentLevel::Signin) {
            ChangeType::None => {}
            ChangeType::Set => {
                let access_point = event_details.get_set_primary_account_access_point();
                let Some(access_point) = access_point else {
                    panic!("CHECK failed: access_point.has_value()");
                };
                let primary_account = &event_details.get_current_state().primary_account;

                self.maybe_record_metrics_for_promo_show_count_at_signin(
                    primary_account,
                    access_point,
                );
                self.maybe_record_web_signin_to_chrome_signin_metrics(
                    &primary_account.account_id,
                    access_point,
                );

                // Clear all related web signin information on the first Chrome
                // signin event.
                self.pref_service
                    .clear_pref(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF);

                self.record_signin_interception_metrics(&primary_account.gaia);

                if let Some(recorder) = &self.active_primary_accounts_metrics_recorder {
                    let account = &event_details.get_current_state().primary_account;
                    let extended_info = self.identity_manager.find_extended_account_info(account);

                    recorder.mark_account_as_active_now(&account.gaia, extended_info.is_managed());
                }
            }
            ChangeType::Cleared => {
                if self
                    .pref_service
                    .has_pref_path(SIGNIN_PENDING_START_TIME_PREF)
                {
                    record_signin_pending_resolution(
                        &self.histograms,
                        self.clock.as_ref(),
                        PendingResolutionSource::Signout,
                        self.pref_service.get_time(SIGNIN_PENDING_START_TIME_PREF),
                        &self.profile_metrics_service,
                    );
                    self.pref_service.clear_pref(SIGNIN_PENDING_START_TIME_PREF);
                }
            }
        }

        if event_details.get_event_type_for(ConsentLevel::Sync) == ChangeType::Cleared
            && self.pref_service.has_pref_path(SYNC_PAUSED_START_TIME_PREF)
        {
            record_pending_resolution_time(
                &self.histograms,
                self.clock.as_ref(),
                SYNC_PAUSED_RESOLUTION_TIME_BASE_HISTOGRAM,
                PendingResolutionSource::Signout,
                self.pref_service.get_time(SYNC_PAUSED_START_TIME_PREF),
            );
            self.pref_service.clear_pref(SYNC_PAUSED_START_TIME_PREF);
        }
    }

    /// `OnErrorStateOfRefreshTokenUpdatedForAccount`.
    fn on_error_state_of_refresh_token_updated_for_account(
        &self,
        core_account_info: &CoreAccountInfo,
        error: &GoogleServiceAuthError,
        token_operation_source: SourceForRefreshTokenOperation,
    ) {
        // Not recording information for Signed out users.
        //
        // The account is not supposed to be empty, but it can be (crbug.com/41434401).
        // In that case no metric is recorded.
        if *core_account_info
            != self
                .identity_manager
                .get_primary_account_info(ConsentLevel::Signin)
            || core_account_info.is_empty()
        {
            return;
        }

        // Check the Sync case first, in order not to record for both Sync Paused
        // and Signin Pending.
        if *core_account_info
            == self
                .identity_manager
                .get_primary_account_info(ConsentLevel::Sync)
        {
            self.handle_sync_errors(error, token_operation_source);
            return;
        }

        // Signin errors only exists with Explicit browser sign in -- SigninPending.
        self.handle_signin_errors(error, token_operation_source);
    }

    /// `OnExtendedAccountInfoUpdated`.
    fn on_extended_account_info_updated(&self, info: &AccountInfo<I::Capabilities>) {
        if info.get_last_authentication_access_point() == Some(AccessPoint::WebSignin)
            && !self
                .identity_manager
                .has_primary_account(ConsentLevel::Signin)
        {
            let account_key = info.get_account_id().to_string();
            let mut dict = self
                .pref_service
                .get_dict(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF);
            dict.insert(account_key, time_to_value(self.clock.now()));
            self.pref_service
                .set_dict(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF, dict);
        }

        if let Some(recorder) = &self.active_primary_accounts_metrics_recorder {
            if info.is_managed() != Tribool::Unknown {
                recorder.mark_account_as_managed(
                    info.get_gaia_id(),
                    tribool_to_bool_or_die(info.is_managed()),
                );
            }
        }
    }

    /// `OnRefreshTokenRemovedForAccount`.
    fn on_refresh_token_removed_for_account(&self, core_account_id: &CoreAccountId) {
        if self
            .pref_service
            .has_pref_path(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF)
        {
            let account_key = core_account_id.to_string();
            let mut dict = self
                .pref_service
                .get_dict(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF);
            dict.remove(&account_key);
            self.pref_service
                .set_dict(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF, dict);
        }
    }

    /// `OnRefreshTokensLoaded`. The account management recorder also observes
    /// the identity manager, and is told here.
    fn on_refresh_tokens_loaded(&self) {
        self.management_type_recorder
            .borrow_mut()
            .on_refresh_tokens_loaded(&MetricsView(self.identity_manager.as_ref()));
        self.update_is_managed_for_all_accounts();
    }

    /// `HandleSyncErrors`.
    ///
    /// # Panics
    ///
    /// Panics if there is no primary account with sync consent (`CHECK`).
    fn handle_sync_errors(
        &self,
        error: &GoogleServiceAuthError,
        token_operation_source: SourceForRefreshTokenOperation,
    ) {
        assert!(
            self.identity_manager
                .has_primary_account(ConsentLevel::Sync),
            "CHECK failed: identity_manager_->HasPrimaryAccount(kSync)"
        );

        // Detecting first error.
        if error.is_persistent_error() {
            if !self.pref_service.has_pref_path(SYNC_PAUSED_START_TIME_PREF) {
                self.pref_service
                    .set_time(SYNC_PAUSED_START_TIME_PREF, self.clock.now());
            }
            return;
        }

        // Detecting if a sync error existed and is being resolved.
        if has_existing_auth_error(
            self.pref_service.has_pref_path(SYNC_PAUSED_START_TIME_PREF),
            token_operation_source,
        ) {
            record_pending_resolution_time(
                &self.histograms,
                self.clock.as_ref(),
                SYNC_PAUSED_RESOLUTION_TIME_BASE_HISTOGRAM,
                PendingResolutionSource::Reauth,
                self.pref_service.get_time(SYNC_PAUSED_START_TIME_PREF),
            );
            self.pref_service.clear_pref(SYNC_PAUSED_START_TIME_PREF);
        }
    }

    /// `HandleSigninErrors`.
    ///
    /// # Panics
    ///
    /// Panics if there is a primary account with sync consent (`CHECK`).
    fn handle_signin_errors(
        &self,
        error: &GoogleServiceAuthError,
        token_operation_source: SourceForRefreshTokenOperation,
    ) {
        assert!(
            !self
                .identity_manager
                .has_primary_account(ConsentLevel::Sync),
            "CHECK failed: !identity_manager_->HasPrimaryAccount(kSync)"
        );

        // Detecting first error.
        if error.is_persistent_error() {
            if !self
                .pref_service
                .has_pref_path(SIGNIN_PENDING_START_TIME_PREF)
            {
                self.pref_service
                    .set_time(SIGNIN_PENDING_START_TIME_PREF, self.clock.now());
            }
            return;
        }

        // Detecting if a signin error existed and is being resolved.
        if has_existing_auth_error(
            self.pref_service
                .has_pref_path(SIGNIN_PENDING_START_TIME_PREF),
            token_operation_source,
        ) {
            record_signin_pending_resolution(
                &self.histograms,
                self.clock.as_ref(),
                PendingResolutionSource::Reauth,
                self.pref_service.get_time(SIGNIN_PENDING_START_TIME_PREF),
                &self.profile_metrics_service,
            );
            self.pref_service.clear_pref(SIGNIN_PENDING_START_TIME_PREF);

            let account_info = self.identity_manager.find_extended_account_info(
                &self
                    .identity_manager
                    .get_primary_account_info(ConsentLevel::Signin),
            );
            if let Some(access_point) = account_info.get_last_authentication_access_point() {
                // Only record `Started` from WEB_SIGNIN, since there is no way to
                // know that a WebSignin resolution has started until it was
                // completed. Other access points are client access points which can
                // be tracked at the real started event.
                if access_point == AccessPoint::WebSignin {
                    self.histograms.record(
                        "Signin.SigninPending.ResolutionSourceStarted",
                        access_point as i64,
                    );
                }
                self.histograms.record(
                    "Signin.SigninPending.ResolutionSourceCompleted",
                    access_point as i64,
                );
            }
        }
    }

    /// `GetTimeOfWebSignin`: the time of the web sign-in of the account, or
    /// `None` if the account was not signed in on the web.
    fn get_time_of_web_signin(&self, account_id: &CoreAccountId) -> Option<Time> {
        if !self
            .pref_service
            .has_pref_path(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF)
        {
            return None;
        }
        let dict = self
            .pref_service
            .get_dict(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF);
        // This value only exists if the initial signin was from a web signin
        // source.
        dict.get(&account_id.to_string()).and_then(value_to_time)
    }

    /// `MaybeRecordMetricsForPromoShowCountAtSignin`.
    fn maybe_record_metrics_for_promo_show_count_at_signin(
        &self,
        account_info: &CoreAccountInfo,
        access_point: AccessPoint,
    ) {
        let is_from_web_signin = self
            .get_time_of_web_signin(&account_info.account_id)
            .is_some();
        let prefs = SigninPrefs::new(&self.pref_service);
        let gaia = &account_info.gaia;
        let per_profile = |name: &str| i64::from(self.pref_service.get_integer(name));
        match access_point {
            AccessPoint::AddressBubble => {
                let value = if is_from_web_signin {
                    i64::from(prefs.get_address_signin_promo_impression_count(gaia))
                } else {
                    per_profile(
                        components_signin_s1::signin_pref_names::ADDRESS_SIGN_IN_PROMO_SHOWN_COUNT_PER_PROFILE,
                    )
                };
                self.histograms
                    .record("Signin.ShowCountAtSignin.AddressSigninPromo", value);
            }
            AccessPoint::PasswordBubble => {
                let value = if is_from_web_signin {
                    i64::from(prefs.get_password_signin_promo_impression_count(gaia))
                } else {
                    per_profile(
                        components_signin_s1::signin_pref_names::PASSWORD_SIGN_IN_PROMO_SHOWN_COUNT_PER_PROFILE,
                    )
                };
                self.histograms
                    .record("Signin.ShowCountAtSignin.PasswordSigninPromo", value);
            }
            AccessPoint::BookmarkBubble => {
                let value = if is_from_web_signin {
                    i64::from(prefs.get_bookmark_signin_promo_impression_count(gaia))
                } else {
                    per_profile(
                        components_signin_s1::signin_pref_names::BOOKMARK_SIGN_IN_PROMO_SHOWN_COUNT_PER_PROFILE,
                    )
                };
                self.histograms
                    .record("Signin.ShowCountAtSignin.BookmarkSigninPromo", value);
            }
            AccessPoint::ChromeSigninInterceptBubble => {
                let uno_bubble_reprompt_count = prefs.get_chrome_signin_bubble_reprompt_count(gaia);
                if uno_bubble_reprompt_count > 0 {
                    self.histograms.record(
                        "Signin.ShowCountAtSignin.UnoBubbleReprompt",
                        i64::from(uno_bubble_reprompt_count),
                    );
                }
            }
            // No other access points are relevant.
            _ => {}
        }
    }

    /// `MaybeRecordWebSigninToChromeSigninMetrics`.
    fn maybe_record_web_signin_to_chrome_signin_metrics(
        &self,
        account_id: &CoreAccountId,
        access_point: AccessPoint,
    ) {
        if let Some(web_signin_start_time) = self.get_time_of_web_signin(account_id) {
            maybe_record_web_signin_to_chrome_signin_times(
                &self.histograms,
                self.clock.as_ref(),
                web_signin_start_time,
                access_point,
            );

            self.histograms
                .record("Signin.WebSignin.SourceToChromeSignin", access_point as i64);
        }
    }

    /// `RecordSigninInterceptionMetrics`.
    fn record_signin_interception_metrics(&self, gaia_id: &GaiaId) {
        let signin_choice: ChromeSigninUserChoice = SigninPrefs::new(&self.pref_service)
            .get_chrome_signin_interception_user_choice(gaia_id);
        self.histograms.record(
            "Signin.Settings.ChromeSignin.OnSignin",
            signin_choice as i64,
        );
    }

    /// `UpdateIsManagedForAllAccounts`: records the managed status of every
    /// account with a refresh token. Does nothing without the recorder.
    fn update_is_managed_for_all_accounts(&self) {
        let Some(recorder) = &self.active_primary_accounts_metrics_recorder else {
            return;
        };
        let accounts = self
            .identity_manager
            .get_extended_account_info_for_accounts_with_refresh_token();
        for extended_info in accounts {
            if extended_info.is_managed() != Tribool::Unknown {
                recorder.mark_account_as_managed(
                    extended_info.get_gaia_id(),
                    tribool_to_bool_or_die(extended_info.is_managed()),
                );
            }
        }
    }
}

impl<I, F> Drop for SigninMetricsService<I, F>
where
    I: SigninIdentityManager,
    F: AccountManagedStatusFinderFactory,
{
    /// The C++ `ScopedObservation` stops observing when the service is
    /// destroyed.
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod unittest;
