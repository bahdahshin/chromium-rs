// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `SigninMetricsService`: the port of `signin_metrics_service_unittest.cc`.
//!
//! The C++ fixture uses an `IdentityTestEnvironment`, which no crate provides.
//! Here the identity manager is [`FakeIdentity`]. It keeps the primary accounts
//! and the accounts with refresh tokens, and sends the observer calls that the
//! identity manager sends for the same changes. Accounts are keyed by their
//! email. The prefs come from an in-memory store, as in `components-signin-s8`.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::observers::ObserverList;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TestClock, Time, TimeDelta};
use chromium_base::value::{Dict, Value};
use components_optimization_guide_s1::profile_metrics_service::ProfileMetricsService;
use components_prefs_s1::dotted_path::{
    find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
};
use components_prefs_s1::persistent_pref_store::{PersistentPrefStore, PrefReadError};
use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType, NO_REGISTRATION_FLAGS};
use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::pref_service_factory::PrefServiceFactory;
use components_prefs_s2::value_conv::{time_to_value, value_to_time};
use components_signin_s1::account_managed_status_finder_outcome::AccountManagedStatusFinderOutcome;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::tribool::Tribool;
use components_signin_s2::signin_metrics::{
    AccessPoint, ProfileSignout, SourceForRefreshTokenOperation,
};
use components_signin_s4::active_primary_accounts_metrics_recorder::ActivePrimaryAccountsMetricsRecorder;
use components_signin_s5::account_info::{
    AccountCapabilitiesApi, AccountInfo, AccountInfoBuilder, CoreAccountInfo,
};
use components_signin_s6::identity_manager::{Observer, PrimaryAccountChangeEvent};
use components_signin_s6::primary_account_change_event::{
    EventSource, PrimaryAccountChangeEvent as ChangeEvent, State,
};
use components_signin_s8::signin_prefs::{ChromeSigninUserChoice, SigninPrefs};
use components_signin_s9::account_management_type_metrics_recorder::{
    AccountManagedStatusFinder, AccountManagedStatusFinderFactory,
};
use crypto_s1::reference::ReferencePrimitives;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::{
    GoogleServiceAuthError, InvalidGaiaCredentialsReason,
};

use super::{PendingResolutionSource, SigninIdentityManager, SigninMetricsService};

/// A user pref store that keeps its values in memory. It is always loaded.
#[derive(Default)]
pub struct MemoryPrefStore {
    values: RefCell<Dict>,
    observers: ObserverList<dyn PrefStoreObserver>,
}

impl PrefStore for MemoryPrefStore {
    fn add_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.add(observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn PrefStoreObserver>) {
        self.observers.remove(observer);
    }

    fn has_observers(&self) -> bool {
        !self.observers.is_empty()
    }

    fn get_value(&self, key: &str) -> Option<Value> {
        find_by_dotted_path(&self.values.borrow(), key).cloned()
    }

    fn get_values(&self) -> Dict {
        self.values.borrow().clone()
    }
}

impl WriteablePrefStore for MemoryPrefStore {
    fn set_value(&self, key: &str, value: Value, flags: u32) {
        self.set_value_silently(key, value, flags);
        self.report_value_changed(key, flags);
    }

    fn remove_value(&self, key: &str, flags: u32) {
        // Only a value that was there is a change, as in the C++ stores.
        if remove_by_dotted_path(&mut self.values.borrow_mut(), key) {
            self.report_value_changed(key, flags);
        }
    }

    fn get_mutable_value(&self, key: &str, visit: &mut dyn FnMut(&mut Value)) -> bool {
        match find_by_dotted_path_mut(&mut self.values.borrow_mut(), key) {
            Some(value) => {
                visit(value);
                true
            }
            None => false,
        }
    }

    fn report_value_changed(&self, key: &str, _flags: u32) {
        self.observers
            .notify(|observer| observer.on_pref_value_changed(key));
    }

    fn set_value_silently(&self, key: &str, value: Value, _flags: u32) {
        set_by_dotted_path(&mut self.values.borrow_mut(), key, value);
    }

    fn remove_values_by_prefix_silently(&self, prefix: &str) {
        let dotted = format!("{prefix}.");
        self.values
            .borrow_mut()
            .retain(|key, _| key != prefix && !key.starts_with(&dotted));
    }
}

impl PersistentPrefStore for MemoryPrefStore {
    fn read_only(&self) -> bool {
        false
    }

    fn get_read_error(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs(&self) -> PrefReadError {
        PrefReadError::None
    }

    fn read_prefs_async(
        &self,
        _error_delegate: Option<
            Box<dyn components_prefs_s1::persistent_pref_store::ReadErrorDelegate>,
        >,
    ) {
    }

    fn schedule_pending_lossy_writes(&self) {}

    fn on_store_deletion_from_disk(&self) {}

    fn has_read_error_delegate(&self) -> bool {
        false
    }
}

/// A service with the preferences that `setup` registers, and an in-memory user
/// store. Returns the store too, so that a test can look at it.
pub fn make_service(setup: impl FnOnce(&PrefRegistry)) -> (Rc<PrefService>, Rc<MemoryPrefStore>) {
    let registry = Rc::new(PrefRegistry::new());
    setup(&registry);
    let store = Rc::new(MemoryPrefStore::default());
    let mut factory = PrefServiceFactory::default();
    factory.set_user_prefs(Some(store.clone()));
    let service = factory.create(registry);
    (service, store)
}

/// The single-account dictionary pref of `SigninPrefsAccessor`.
pub const SIGNIN_ACCOUNT_PREFS: &str = "signin.accounts_metadata_dict";
/// The multi-account list pref of `SigninPrefsAccessor`.
pub const MULTIPLE_ACCOUNTS_METADATA_LIST: &str = "signin.multiple_accounts_metadata_list";

/// Registers the prefs of `SigninPrefs::RegisterProfilePrefs` on `registry`.
///
/// `PrefRegistrySimple` owns its registry and cannot make a service, so the
/// same prefs are registered here, with the same names, defaults and types. The
/// names are private constants of `components-signin-s7` and of
/// `components-signin-s8`, so they are written out.
pub fn register_signin_profile_prefs(registry: &PrefRegistry) {
    registry.register_preference(
        SIGNIN_ACCOUNT_PREFS,
        Value::Dict(Dict::new()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        MULTIPLE_ACCOUNTS_METADATA_LIST,
        Value::List(Vec::new()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        components_signin_s1::signin_pref_names::HISTORY_SYNC_SUCCESSIVE_DECLINE_COUNT,
        Value::Int(0),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
    registry.register_preference(
        components_signin_s1::signin_pref_names::HISTORY_SYNC_LAST_DECLINED_TIMESTAMP,
        Value::String("0".to_string()),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Int64,
    );
    registry.register_preference(
        components_signin_s8::signin_prefs::ACCOUNT_METRICS_NEXT_UNASSIGNED_ID,
        Value::Int(0),
        NO_REGISTRATION_FLAGS,
        RegisteredPrefType::Other,
    );
}

/// A service with the sign-in profile prefs and the per-profile promo counts
/// registered, and an in-memory user store.
fn make_profile_service() -> Rc<PrefService> {
    let (service, _store) = make_service(|registry| {
        // `SigninMetricsService::RegisterProfilePrefs`.
        registry.register_preference(
            SIGNIN_PENDING_START_TIME_PREF,
            time_to_value(Time::default()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Time,
        );
        registry.register_preference(
            WEB_SIGNIN_ACCOUNT_START_TIMES_PREF,
            Value::Dict(Dict::new()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Other,
        );
        registry.register_preference(
            SYNC_PAUSED_START_TIME_PREF,
            time_to_value(Time::default()),
            NO_REGISTRATION_FLAGS,
            RegisteredPrefType::Time,
        );
        register_signin_profile_prefs(registry);
        // The promo show counts, registered as `signin_promo` does in the
        // C++ fixture.
        for name in [
            ADDRESS_PROMO_PER_PROFILE,
            PASSWORD_PROMO_PER_PROFILE,
            BOOKMARK_PROMO_PER_PROFILE,
        ] {
            registry.register_preference(
                name,
                Value::Int(0),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Other,
            );
        }
    });
    service
}

const ADDRESS_PROMO_PER_PROFILE: &str =
    components_signin_s1::signin_pref_names::ADDRESS_SIGN_IN_PROMO_SHOWN_COUNT_PER_PROFILE;
const PASSWORD_PROMO_PER_PROFILE: &str =
    components_signin_s1::signin_pref_names::PASSWORD_SIGN_IN_PROMO_SHOWN_COUNT_PER_PROFILE;
const BOOKMARK_PROMO_PER_PROFILE: &str =
    components_signin_s1::signin_pref_names::BOOKMARK_SIGN_IN_PROMO_SHOWN_COUNT_PER_PROFILE;

const ACTIVE_ACCOUNTS_PREF_NAME: &str = "signin.active_accounts";
const ACTIVE_ACCOUNTS_MANAGED_PREF_NAME: &str = "signin.active_accounts_managed";
const TIMER_PREF_NAME: &str = "signin.active_accounts_last_emitted";

const SIGNIN_PENDING_START_TIME_PREF: &str = "signin.signin_pending_start_time";
const SYNC_PAUSED_START_TIME_PREF: &str = "signin.sync_paused_start_time";
const WEB_SIGNIN_ACCOUNT_START_TIMES_PREF: &str = "signin.web_signin_accounts_start_time_dict";

/// The capabilities of the fake accounts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FakeCapabilities;

impl AccountCapabilitiesApi for FakeCapabilities {
    fn update_with(&mut self, _other: &Self) -> bool {
        false
    }

    fn is_subject_to_enterprise_features(&self) -> Tribool {
        Tribool::Unknown
    }

    fn can_use_edu_features(&self) -> Tribool {
        Tribool::Unknown
    }

    fn can_have_email_address_displayed(&self) -> Tribool {
        Tribool::Unknown
    }
}

/// A fake account of the identity manager.
struct FakeAccount {
    core: CoreAccountInfo,
    info: AccountInfo<FakeCapabilities>,
    has_refresh_token: bool,
}

/// The identity manager of the tests. It keeps the primary accounts and the
/// accounts with refresh tokens, and sends the observer calls that the
/// identity manager sends when they change. Accounts are keyed by their email.
struct FakeIdentity {
    features: FeatureList,
    accounts: RefCell<Vec<FakeAccount>>,
    primary_signin: RefCell<Option<CoreAccountId>>,
    primary_sync: RefCell<Option<CoreAccountId>>,
    observers: RefCell<Vec<Rc<dyn Observer<FakeCapabilities>>>>,
}

/// The primary account change event of the tests.
struct FakeEvent(ChangeEvent);

impl PrimaryAccountChangeEvent for FakeEvent {
    fn current_primary_account_id(&self) -> CoreAccountId {
        self.0
            .get_current_state()
            .primary_account
            .account_id
            .clone()
    }

    fn current_consent_level(&self) -> ConsentLevel {
        self.0.get_current_state().consent_level
    }

    fn to_event(&self) -> ChangeEvent {
        self.0.clone()
    }
}

impl FakeIdentity {
    fn new() -> Self {
        FakeIdentity {
            features: FeatureList::default(),
            accounts: RefCell::new(Vec::new()),
            primary_signin: RefCell::new(None),
            primary_sync: RefCell::new(None),
            observers: RefCell::new(Vec::new()),
        }
    }

    fn observers(&self) -> Vec<Rc<dyn Observer<FakeCapabilities>>> {
        self.observers.borrow().clone()
    }

    fn account_core(&self, email: &str, gaia: &GaiaId) -> CoreAccountInfo {
        CoreAccountInfo {
            account_id: CoreAccountId::from_gaia_id(gaia),
            gaia: gaia.clone(),
            email: email.to_string(),
            is_under_advanced_protection: false,
        }
    }

    fn core_of(&self, id: &CoreAccountId) -> CoreAccountInfo {
        self.accounts
            .borrow()
            .iter()
            .find(|account| account.core.account_id == *id)
            .map(|account| account.core.clone())
            .unwrap_or_default()
    }

    fn primary_core(&self, consent: ConsentLevel) -> CoreAccountInfo {
        let id = match consent {
            ConsentLevel::Signin => self.primary_signin.borrow().clone(),
            ConsentLevel::Sync => self.primary_sync.borrow().clone(),
        };
        id.map(|id| self.core_of(&id)).unwrap_or_default()
    }

    /// The state of the primary account, as the identity manager reports it.
    fn current_state(&self) -> State {
        let sync = self.primary_sync.borrow().clone();
        let signin = self.primary_signin.borrow().clone();
        match (sync, signin) {
            (Some(id), _) => State::new(self.core_of(&id), ConsentLevel::Sync),
            (None, Some(id)) => State::new(self.core_of(&id), ConsentLevel::Signin),
            (None, None) => State::default(),
        }
    }

    fn emit_primary_change(&self, previous: State, source: EventSource) {
        let current = self.current_state();
        let event = ChangeEvent::new(previous, current, source);
        for observer in self.observers() {
            observer.on_primary_account_changed(&FakeEvent(event.clone()));
        }
    }

    fn emit_error_state(
        &self,
        core: &CoreAccountInfo,
        error: &GoogleServiceAuthError,
        source: SourceForRefreshTokenOperation,
    ) {
        for observer in self.observers() {
            observer.on_error_state_of_refresh_token_updated_for_account(core, error, source);
        }
    }

    fn emit_extended_info(&self, info: &AccountInfo<FakeCapabilities>) {
        for observer in self.observers() {
            observer.on_extended_account_info_updated(info);
        }
    }

    /// `MakeAccountAvailable`: adds or updates the account, with its access
    /// point and gaia ID. When `primary` is set, the account becomes the
    /// primary account at that consent level.
    fn make_available(
        &self,
        email: &str,
        gaia: &GaiaId,
        access_point: AccessPoint,
        primary: Option<ConsentLevel>,
    ) -> AccountInfo<FakeCapabilities> {
        // An account without a gaia ID gets the test environment's gaia ID for
        // its email: `gaia_id_for_` and the email, with `@` replaced by `_`. With
        // the Gaia account ID enforcement, the account ID comes from it.
        let gaia = &if gaia.empty() {
            GaiaId::new(format!("gaia_id_for_{}", email.replace('@', "_")))
        } else {
            gaia.clone()
        };
        let core = self.account_core(email, gaia);
        let info = AccountInfoBuilder::<FakeCapabilities>::new(gaia, email)
            .set_account_id(&core.account_id)
            .set_last_authentication_access_point(access_point)
            .build(&self.features);
        {
            let mut accounts = self.accounts.borrow_mut();
            match accounts
                .iter_mut()
                .find(|account| account.core.account_id == core.account_id)
            {
                Some(account) => {
                    account.core = core.clone();
                    account.info = info.clone();
                    account.has_refresh_token = true;
                }
                None => accounts.push(FakeAccount {
                    core: core.clone(),
                    info: info.clone(),
                    has_refresh_token: true,
                }),
            }
        }
        self.emit_extended_info(&info);

        if let Some(consent) = primary {
            let previous = self.current_state();
            match consent {
                ConsentLevel::Signin => {
                    *self.primary_signin.borrow_mut() = Some(core.account_id.clone());
                }
                ConsentLevel::Sync => {
                    if self.primary_signin.borrow().is_none() {
                        *self.primary_signin.borrow_mut() = Some(core.account_id.clone());
                    }
                    *self.primary_sync.borrow_mut() = Some(core.account_id.clone());
                }
            }
            self.emit_primary_change(previous, EventSource::AccessPoint(access_point));
        }
        info
    }

    /// `ClearPrimaryAccount`.
    fn clear_primary_account(&self) {
        let previous = self.current_state();
        *self.primary_signin.borrow_mut() = None;
        *self.primary_sync.borrow_mut() = None;
        self.emit_primary_change(
            previous,
            EventSource::ProfileSignout(ProfileSignout::UserClickedSignoutSettings),
        );
    }

    /// `RemoveRefreshTokenForAccount`.
    fn remove_refresh_token(&self, id: &CoreAccountId) {
        self.accounts
            .borrow_mut()
            .retain(|account| account.core.account_id != *id);
        for observer in self.observers() {
            observer.on_refresh_token_removed_for_account(id);
        }
    }

    /// The error of a refresh token that became invalid (persistent).
    fn invalid_token_error() -> GoogleServiceAuthError {
        GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            InvalidGaiaCredentialsReason::CredentialsRejectedByServer,
        )
    }

    /// `SetInvalidRefreshTokenForAccount`.
    fn set_invalid_refresh_token(&self, id: &CoreAccountId) {
        let core = self.core_of(id);
        self.emit_error_state(
            &core,
            &Self::invalid_token_error(),
            SourceForRefreshTokenOperation::Unknown,
        );
    }

    /// `SetRefreshTokenForAccount`: the token is valid again.
    fn set_refresh_token(&self, id: &CoreAccountId) {
        let core = self.core_of(id);
        self.emit_error_state(
            &core,
            &GoogleServiceAuthError::auth_error_none(),
            SourceForRefreshTokenOperation::Unknown,
        );
    }

    /// `UpdateAccountInfoForAccount`.
    fn update_account_info(&self, info: AccountInfo<FakeCapabilities>) {
        if let Some(account) = self
            .accounts
            .borrow_mut()
            .iter_mut()
            .find(|account| account.core.account_id == *info.get_account_id())
        {
            account.info = info.clone();
        }
        self.emit_extended_info(&info);
    }
}

impl SigninIdentityManager for FakeIdentity {
    type Capabilities = FakeCapabilities;

    fn has_primary_account(&self, consent_level: ConsentLevel) -> bool {
        match consent_level {
            ConsentLevel::Signin => self.primary_signin.borrow().is_some(),
            ConsentLevel::Sync => self.primary_sync.borrow().is_some(),
        }
    }

    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo {
        self.primary_core(consent_level)
    }

    fn find_extended_account_info(
        &self,
        account_info: &CoreAccountInfo,
    ) -> AccountInfo<FakeCapabilities> {
        self.accounts
            .borrow()
            .iter()
            .find(|account| account.core.account_id == account_info.account_id)
            .map(|account| account.info.clone())
            .unwrap_or_else(|| {
                AccountInfoBuilder::<FakeCapabilities>::new(&GaiaId::default(), "")
                    .build(&self.features)
            })
    }

    fn get_extended_account_info_for_accounts_with_refresh_token(
        &self,
    ) -> Vec<AccountInfo<FakeCapabilities>> {
        self.accounts
            .borrow()
            .iter()
            .filter(|account| account.has_refresh_token)
            .map(|account| account.info.clone())
            .collect()
    }

    fn are_refresh_tokens_loaded(&self) -> bool {
        true
    }

    fn get_accounts_with_refresh_tokens(&self) -> Vec<CoreAccountInfo> {
        self.accounts
            .borrow()
            .iter()
            .filter(|account| account.has_refresh_token)
            .map(|account| account.core.clone())
            .collect()
    }

    fn add_observer(&self, observer: &Rc<dyn Observer<FakeCapabilities>>) {
        self.observers.borrow_mut().push(observer.clone());
    }

    fn remove_observer(&self, observer: &Rc<dyn Observer<FakeCapabilities>>) {
        self.observers
            .borrow_mut()
            .retain(|registered| !Rc::ptr_eq(registered, observer));
    }
}

/// The finder of the account types. The fake never finishes a query, so the
/// recorder keeps the account pending, as a finder that waits for the network
/// does. A finder that finished at once would call back before the recorder
/// stores it.
struct NoFinders;

struct PendingFinder;

impl AccountManagedStatusFinder for PendingFinder {
    fn get_outcome(&self) -> AccountManagedStatusFinderOutcome {
        AccountManagedStatusFinderOutcome::Pending
    }
}

impl AccountManagedStatusFinderFactory for NoFinders {
    type Finder = PendingFinder;

    fn create(&self, _account: &CoreAccountInfo, _on_done: Box<dyn FnOnce()>) -> PendingFinder {
        PendingFinder
    }
}

/// `HistogramTester`: the samples that were recorded after it was created.
struct HistogramTester {
    histograms: Histograms,
    start: BTreeMap<String, usize>,
}

impl HistogramTester {
    fn new(histograms: &Histograms, names: &[&str]) -> Self {
        HistogramTester {
            histograms: histograms.clone(),
            start: names
                .iter()
                .map(|name| (name.to_string(), histograms.total(name)))
                .collect(),
        }
    }

    fn samples(&self, name: &str) -> Vec<i64> {
        let start = self.start.get(name).copied().unwrap_or(0);
        self.histograms
            .samples(name)
            .into_iter()
            .skip(start)
            .collect()
    }

    fn total(&self, name: &str) -> usize {
        self.samples(name).len()
    }

    fn bucket(&self, name: &str, sample: i64) -> usize {
        self.samples(name).iter().filter(|&&s| s == sample).count()
    }

    /// `GetTotalCountsForPrefix(prefix)` over the histograms that the service
    /// records with that prefix.
    fn total_for_prefix(&self, prefix: &str) -> usize {
        PREFIX_NAMES
            .iter()
            .filter(|name| name.starts_with(prefix))
            .map(|name| self.total(name))
            .sum()
    }
}

/// Every histogram name that the service can record. `GetTotalCountsForPrefix`
/// is answered over this list.
const PREFIX_NAMES: &[&str] = &[
    "Signin.SigninPending.Resolution",
    "Signin.SigninPending.Resolution.Profile1",
    "Signin.SigninPending.ResolutionTime.Reauth",
    "Signin.SigninPending.ResolutionTime.Signout",
    "Signin.SigninPending.ResolutionSourceStarted",
    "Signin.SigninPending.ResolutionSourceCompleted",
    "Signin.SyncPaused.ResolutionTime.Reauth",
    "Signin.SyncPaused.ResolutionTime.Signout",
    "Signin.WebSignin.SourceToChromeSignin",
    "Signin.WebSignin.TimeToChromeSignin.ProfileMenu",
    "Signin.WebSignin.TimeToChromeSignin.PasswordSigninPromo",
    "Signin.WebSignin.TimeToChromeSignin.AddressSigninPromo",
    "Signin.WebSignin.TimeToChromeSignin.BookmarkSigninPromo",
    "Signin.Settings.ChromeSignin.OnSignin",
    "Signin.ShowCountAtSignin.AddressSigninPromo",
    "Signin.ShowCountAtSignin.PasswordSigninPromo",
    "Signin.ShowCountAtSignin.BookmarkSigninPromo",
    "Signin.ShowCountAtSignin.UnoBubbleReprompt",
];

/// The resolution of an auth error in the tests.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Resolution {
    Reauth,
    WebSignin,
    Signout,
}

/// The fixture of the tests: the prefs, the recorders and the identity manager,
/// and the service once it is created.
struct Fixture {
    histograms: Histograms,
    clock: TestClock,
    pref_service: Rc<PrefService>,
    recorder: Rc<ActivePrimaryAccountsMetricsRecorder>,
    profile_metrics: Rc<ProfileMetricsService>,
    identity: Rc<FakeIdentity>,
    service: Option<Rc<SigninMetricsService<FakeIdentity, NoFinders>>>,
}

impl Fixture {
    fn new() -> Self {
        let clock = TestClock::default();
        let histograms = Histograms::default();
        let pref_service = make_profile_service();
        // The same prefs as `register_local_state_prefs`, on the registry of a
        // `PrefService`, which needs an `Rc` of its registry.
        let (local_state, _store) = make_service(|registry| {
            for name in [ACTIVE_ACCOUNTS_PREF_NAME, ACTIVE_ACCOUNTS_MANAGED_PREF_NAME] {
                registry.register_preference(
                    name,
                    Value::Dict(Default::default()),
                    NO_REGISTRATION_FLAGS,
                    RegisteredPrefType::Other,
                );
            }
            registry.register_preference(
                TIMER_PREF_NAME,
                time_to_value(Time::default()),
                NO_REGISTRATION_FLAGS,
                RegisteredPrefType::Time,
            );
        });
        let recorder = ActivePrimaryAccountsMetricsRecorder::new(
            local_state.clone(),
            TaskQueue::default(),
            Rc::new(clock.clone()),
            Rc::new(ReferencePrimitives),
            Histograms::default(),
        );
        let profile_metrics = Rc::new(ProfileMetricsService::new(Some(1), histograms.clone()));
        Fixture {
            histograms,
            clock,
            pref_service,
            recorder,
            profile_metrics,
            identity: Rc::new(FakeIdentity::new()),
            service: None,
        }
    }

    fn create_signin_metrics_service(&mut self) {
        self.service = Some(SigninMetricsService::new(
            self.identity.clone(),
            self.pref_service.clone(),
            Some(self.recorder.clone()),
            self.profile_metrics.clone(),
            self.histograms.clone(),
            Rc::new(self.clock.clone()),
            NoFinders,
        ));
    }

    /// `DestroySigninMetricsService`.
    fn destroy_signin_metrics_service(&mut self) {
        if let Some(service) = self.service.take() {
            service.shutdown();
        }
    }

    fn tester(&self) -> HistogramTester {
        HistogramTester::new(&self.histograms, PREFIX_NAMES)
    }

    fn signin(
        &self,
        email: &str,
        access_point: AccessPoint,
        gaia_id: &GaiaId,
    ) -> AccountInfo<FakeCapabilities> {
        self.identity
            .make_available(email, gaia_id, access_point, Some(ConsentLevel::Signin))
    }

    fn signin_default(&self, email: &str) -> AccountInfo<FakeCapabilities> {
        self.signin(email, DEFAULT_TEST_ACCESS_POINT, &GaiaId::default())
    }

    fn signout(&self) {
        self.identity.clear_primary_account();
    }

    fn enable_sync(&self, email: &str) {
        self.identity.make_available(
            email,
            &GaiaId::default(),
            AccessPoint::Settings,
            Some(ConsentLevel::Sync),
        );
    }

    fn web_signin(&self, email: &str) -> AccountInfo<FakeCapabilities> {
        self.identity
            .make_available(email, &GaiaId::default(), AccessPoint::WebSignin, None)
    }

    fn remove_account(&self, id: &CoreAccountId) {
        self.identity.remove_refresh_token(id);
    }

    fn primary_signin_core(&self) -> CoreAccountInfo {
        self.identity.primary_core(ConsentLevel::Signin)
    }

    fn trigger_signin_pending(&self) {
        assert!(self.identity.has_primary_account(ConsentLevel::Signin));
        self.identity
            .set_invalid_refresh_token(&self.primary_signin_core().account_id);
    }

    fn trigger_error_state_in_secondary_account(&self, account: &AccountInfo<FakeCapabilities>) {
        assert_ne!(
            account.get_core_account_info(),
            &self.identity.primary_core(ConsentLevel::Signin)
        );
        self.identity
            .set_invalid_refresh_token(account.get_account_id());
    }

    fn resolve_auth_error_state(&self, resolution: Resolution) {
        let core = self.primary_signin_core();
        assert!(!core.is_empty());
        match resolution {
            Resolution::Reauth => self.identity.set_refresh_token(&core.account_id),
            Resolution::WebSignin => {
                let info = self.identity.find_extended_account_info(&core);
                let info = AccountInfoBuilder::from_account_info(&info)
                    .set_last_authentication_access_point(AccessPoint::WebSignin)
                    .build(&self.identity.features);
                self.identity.update_account_info(info);
                self.identity.set_refresh_token(&core.account_id);
            }
            Resolution::Signout => self.signout(),
        }
    }

    fn trigger_primary_refresh_token(&self, _token: &str) {
        assert!(self.identity.has_primary_account(ConsentLevel::Signin));
        self.identity
            .set_refresh_token(&self.primary_signin_core().account_id);
    }

    /// Simulates the client restarting, with no error stored.
    fn trigger_loading_credentials_with_no_error(&self) {
        let core = self.primary_signin_core();
        assert!(!core.is_empty());
        self.identity.emit_error_state(
            &core,
            &GoogleServiceAuthError::auth_error_none(),
            SourceForRefreshTokenOperation::TokenServiceLoadCredentials,
        );
    }

    fn trigger_sync_paused(&self) {
        assert!(self.identity.has_primary_account(ConsentLevel::Sync));
        self.identity
            .set_invalid_refresh_token(&self.primary_signin_core().account_id);
    }

    fn web_signin_start_time(&self, id: &CoreAccountId) -> Time {
        assert!(self
            .pref_service
            .has_pref_path(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF));
        let dict = self
            .pref_service
            .get_dict(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF);
        let start_time = dict
            .get(&id.to_string())
            .and_then(value_to_time)
            .expect("the account has a web signin start time");
        start_time
    }

    fn has_web_signin_start_time_pref(&self, id: &CoreAccountId) -> bool {
        self.pref_service
            .has_pref_path(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF)
            && self
                .pref_service
                .get_dict(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF)
                .contains_key(&id.to_string())
    }
}

/// `kDefaultTestAccessPoint`.
const DEFAULT_TEST_ACCESS_POINT: AccessPoint = AccessPoint::Settings;

#[test]
fn signin_pending_resolution_reauth() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    f.signin_default("test@gmail.com");
    f.trigger_signin_pending();
    f.resolve_auth_error_state(Resolution::Reauth);

    assert_eq!(
        histograms.samples("Signin.SigninPending.Resolution"),
        vec![PendingResolutionSource::Reauth as i64]
    );
    assert_eq!(
        histograms.samples("Signin.SigninPending.Resolution.Profile1"),
        vec![PendingResolutionSource::Reauth as i64]
    );
    assert_eq!(
        histograms.total("Signin.SigninPending.ResolutionTime.Reauth"),
        1
    );

    // Started histogram is not expected to be recorded through this part of the
    // flow.
    assert_eq!(
        histograms.total("Signin.SigninPending.ResolutionSourceStarted"),
        0
    );
    assert_eq!(
        histograms.bucket(
            "Signin.SigninPending.ResolutionSourceCompleted",
            DEFAULT_TEST_ACCESS_POINT as i64
        ),
        1
    );

    assert_eq!(histograms.total_for_prefix("Signin.SyncPaused"), 0);
}

#[test]
fn signin_pending_resolution_signout() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    f.signin_default("test@gmail.com");
    f.trigger_signin_pending();
    f.resolve_auth_error_state(Resolution::Signout);

    assert_eq!(
        histograms.samples("Signin.SigninPending.Resolution"),
        vec![PendingResolutionSource::Signout as i64]
    );
    assert_eq!(
        histograms.samples("Signin.SigninPending.Resolution.Profile1"),
        vec![PendingResolutionSource::Signout as i64]
    );
    assert_eq!(
        histograms.total("Signin.SigninPending.ResolutionTime.Signout"),
        1
    );
    assert_eq!(histograms.total_for_prefix("Signin.SyncPaused"), 0);
}

#[test]
fn signin_pending_resolution_after_restart() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    f.signin_default("test@gmail.com");
    f.trigger_signin_pending();

    // Destroy and recreate the `SigninMetricsService` to simulate a restart.
    f.destroy_signin_metrics_service();
    f.create_signin_metrics_service();

    f.resolve_auth_error_state(Resolution::Signout);

    // Histograms should still be recorded.
    assert_eq!(
        histograms.samples("Signin.SigninPending.Resolution"),
        vec![PendingResolutionSource::Signout as i64]
    );
    assert_eq!(
        histograms.samples("Signin.SigninPending.Resolution.Profile1"),
        vec![PendingResolutionSource::Signout as i64]
    );
    assert_eq!(
        histograms.total("Signin.SigninPending.ResolutionTime.Signout"),
        1
    );
}

#[test]
fn signin_pending_with_loading_credentials() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    f.signin_default("test@gmail.com");
    f.trigger_signin_pending();

    assert!(f.pref_service.has_pref_path(SIGNIN_PENDING_START_TIME_PREF));
    let signin_pending_start_time = f.pref_service.get_time(SIGNIN_PENDING_START_TIME_PREF);

    // This simulates restarting the client, where the error may not necessarily
    // be stored properly.
    f.trigger_loading_credentials_with_no_error();

    // Error time still exists and is not modified.
    assert!(f.pref_service.has_pref_path(SIGNIN_PENDING_START_TIME_PREF));
    assert_eq!(
        signin_pending_start_time,
        f.pref_service.get_time(SIGNIN_PENDING_START_TIME_PREF)
    );

    // Reauth should not be recorded, even though we were in SyncPaused state.
    assert_eq!(
        histograms.total("Signin.SigninPending.ResolutionTime.Reauth"),
        0
    );
    assert_eq!(histograms.total_for_prefix("Signin.SyncPaused"), 0);

    // In practice after a while, the client will notify the actual correct error
    // when attempting to use the token.
    f.trigger_signin_pending();

    // Make sure the initial error time is not modified.
    assert!(f.pref_service.has_pref_path(SIGNIN_PENDING_START_TIME_PREF));
    assert_eq!(
        signin_pending_start_time,
        f.pref_service.get_time(SIGNIN_PENDING_START_TIME_PREF)
    );

    // And still no values are recorded.
    assert_eq!(
        histograms.total("Signin.SigninPending.ResolutionTime.Reauth"),
        0
    );
    assert_eq!(histograms.total_for_prefix("Signin.SyncPaused"), 0);
}

#[test]
fn receiving_new_token_while_not_in_error() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    f.signin_default("test@gmail.com");

    // Receiving new token or resolving a pending state while not in error should
    // not record or store anything.
    f.trigger_primary_refresh_token("new_token_value");
    f.resolve_auth_error_state(Resolution::Reauth);

    assert!(!f.pref_service.has_pref_path(SIGNIN_PENDING_START_TIME_PREF));
    assert_eq!(
        histograms.total("Signin.SigninPending.ResolutionTime.Reauth"),
        0
    );
    assert_eq!(
        histograms.total("Signin.SigninPending.ResolutionTime.Signout"),
        0
    );
}

#[test]
fn receiving_multiple_errors_does_not_reset_pref() {
    let mut f = Fixture::new();
    f.create_signin_metrics_service();

    let primary_email = "primary_test@gmail.com";
    f.signin_default(primary_email);

    f.trigger_signin_pending();

    assert!(f.pref_service.has_pref_path(SIGNIN_PENDING_START_TIME_PREF));
    let signin_pending_start_time = f.pref_service.get_time(SIGNIN_PENDING_START_TIME_PREF);

    f.trigger_signin_pending();
    // Second error should not affect the pref time.
    assert_eq!(
        signin_pending_start_time,
        f.pref_service.get_time(SIGNIN_PENDING_START_TIME_PREF)
    );

    let secondary_email = "secondary_test@gmail.com";
    assert_ne!(primary_email, secondary_email);
    let secondary_account = f.web_signin(secondary_email);
    f.trigger_error_state_in_secondary_account(&secondary_account);

    // Secondary accounts errors should not affect the pref time.
    assert_eq!(
        signin_pending_start_time,
        f.pref_service.get_time(SIGNIN_PENDING_START_TIME_PREF)
    );
}

#[test]
fn secondary_accounts_error_do_not_trigger_pending_pref_start_time() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    let primary_email = "primary_test@gmail.com";
    f.signin_default(primary_email);

    let secondary_email = "secondary_test@gmail.com";
    assert_ne!(primary_email, secondary_email);
    let secondary_account = f.web_signin(secondary_email);
    f.trigger_error_state_in_secondary_account(&secondary_account);

    // Secondary accounts error should not set the pref.
    assert!(!f.pref_service.has_pref_path(SIGNIN_PENDING_START_TIME_PREF));
    assert_eq!(histograms.total_for_prefix("Signin.SigninPending"), 0);
}

/// `AccessPointParam`: the access point and the histogram that its time
/// records, empty for no histogram expectations.
struct AccessPointParam {
    access_point: AccessPoint,
    histogram_time_name: &'static str,
}

fn check_web_signin_to_chrome_signin(param: AccessPointParam) {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    let account = f.web_signin("test@gmail.com");

    f.signin(account.get_email(), param.access_point, &GaiaId::default());

    if !param.histogram_time_name.is_empty() {
        assert_eq!(histograms.total(param.histogram_time_name), 1);
    } else {
        assert_eq!(
            histograms.total_for_prefix("Signin.WebSignin.TimeToChromeSignin"),
            0
        );
    }

    assert_eq!(
        histograms.samples("Signin.WebSignin.SourceToChromeSignin"),
        vec![param.access_point as i64]
    );

    // No metrics should be recorded from Signin to Sync.
    let histograms_sync = f.tester();
    f.enable_sync(account.get_email());
    assert_eq!(histograms_sync.total_for_prefix("Signin.WebSignin"), 0);
}

#[test]
fn web_signin_to_chrome_signin_profile_menu() {
    check_web_signin_to_chrome_signin(AccessPointParam {
        access_point: AccessPoint::ProfileMenuPrimaryButton,
        histogram_time_name: "Signin.WebSignin.TimeToChromeSignin.ProfileMenu",
    });
}

#[test]
fn web_signin_to_chrome_signin_password_bubble() {
    check_web_signin_to_chrome_signin(AccessPointParam {
        access_point: AccessPoint::PasswordBubble,
        histogram_time_name: "Signin.WebSignin.TimeToChromeSignin.PasswordSigninPromo",
    });
}

#[test]
fn web_signin_to_chrome_signin_address_bubble() {
    check_web_signin_to_chrome_signin(AccessPointParam {
        access_point: AccessPoint::AddressBubble,
        histogram_time_name: "Signin.WebSignin.TimeToChromeSignin.AddressSigninPromo",
    });
}

#[test]
fn web_signin_to_chrome_signin_bookmark_bubble() {
    check_web_signin_to_chrome_signin(AccessPointParam {
        access_point: AccessPoint::BookmarkBubble,
        histogram_time_name: "Signin.WebSignin.TimeToChromeSignin.BookmarkSigninPromo",
    });
}

#[test]
fn web_signin_to_chrome_signin_settings() {
    check_web_signin_to_chrome_signin(AccessPointParam {
        access_point: AccessPoint::Settings,
        histogram_time_name: "",
    });
}

#[test]
fn web_signin_to_chrome_signin_after_restart() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    let account = f.web_signin("test@gmail.com");

    // Destroy and recreate the `SigninMetricsService` to simulate a restart.
    f.destroy_signin_metrics_service();
    f.create_signin_metrics_service();

    f.signin(
        account.get_email(),
        AccessPoint::ProfileMenuPrimaryButton,
        &GaiaId::default(),
    );

    assert_eq!(
        histograms.total("Signin.WebSignin.TimeToChromeSignin.ProfileMenu"),
        1
    );
}

#[test]
fn web_signin_with_multiple_accounts() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    let first_account = f.web_signin("first_test@gmail.com");
    assert!(f
        .pref_service
        .has_pref_path(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF));
    let first_web_signin_start_time = f.web_signin_start_time(first_account.get_account_id());

    // The C++ test runs on the real clock, so the two sign-ins are at different
    // times. The test clock moves on instead.
    f.clock.advance(TimeDelta::from_secs(1));
    let second_account = f.web_signin("second_test@gmail.com");
    assert_ne!(first_account.get_email(), second_account.get_email());
    let second_web_signin_start_time = f.web_signin_start_time(second_account.get_account_id());
    assert_ne!(first_web_signin_start_time, second_web_signin_start_time);

    // Secondary accounts through the settings page, this is a real use case.
    let access_point = AccessPoint::Settings;
    f.signin(second_account.get_email(), access_point, &GaiaId::default());

    // Pref should be cleared and metrics should be measured even with the
    // secondary account signing in.
    assert!(!f
        .pref_service
        .has_pref_path(WEB_SIGNIN_ACCOUNT_START_TIMES_PREF));

    assert_eq!(
        histograms.samples("Signin.WebSignin.SourceToChromeSignin"),
        vec![access_point as i64]
    );
}

#[test]
fn web_signin_to_signout() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    let account = f.web_signin("test@gmail.com");
    assert!(f.has_web_signin_start_time_pref(account.get_account_id()));

    f.remove_account(account.get_account_id());
    assert!(!f.has_web_signin_start_time_pref(account.get_account_id()));

    assert_eq!(histograms.total("Signin.WebSignin.SourceToChromeSignin"), 0);
    assert_eq!(histograms.total_for_prefix("Signin.WebSignin."), 0);
}

#[test]
fn web_signin_for_signin_pending_resolution() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    f.signin_default("test@gmail.com");
    f.trigger_signin_pending();
    f.resolve_auth_error_state(Resolution::WebSignin);

    assert_eq!(
        histograms.bucket(
            "Signin.SigninPending.ResolutionSourceStarted",
            AccessPoint::WebSignin as i64
        ),
        1
    );
    assert_eq!(
        histograms.bucket(
            "Signin.SigninPending.ResolutionSourceCompleted",
            AccessPoint::WebSignin as i64
        ),
        1
    );
}

#[test]
fn chrome_signin_setting_on_signin() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    let access_point = AccessPoint::ProfileMenuPrimaryButton;
    let account = f.signin("test@gmail.com", access_point, &GaiaId::default());

    // Default user choice is no choice.
    assert_eq!(
        histograms.samples("Signin.Settings.ChromeSignin.OnSignin"),
        vec![ChromeSigninUserChoice::NoChoice as i64]
    );

    f.signout();

    // Repeat with an explicit user choice.
    let user_choice1 = ChromeSigninUserChoice::AlwaysAsk;
    let signin_prefs = SigninPrefs::new(&f.pref_service);
    signin_prefs.set_chrome_signin_interception_user_choice(account.get_gaia_id(), user_choice1);
    f.signin("test@gmail.com", access_point, &GaiaId::default());

    assert_eq!(
        histograms.bucket("Signin.Settings.ChromeSignin.OnSignin", user_choice1 as i64),
        1
    );

    f.signout();

    // Repeat with choice `kDoNotSignin`.
    let user_choice2 = ChromeSigninUserChoice::DoNotSignin;
    signin_prefs.set_chrome_signin_interception_user_choice(account.get_gaia_id(), user_choice2);
    f.signin("test@gmail.com", access_point, &GaiaId::default());

    assert_eq!(
        histograms.bucket("Signin.Settings.ChromeSignin.OnSignin", user_choice2 as i64),
        1
    );
}

#[test]
fn updates_account_last_active_time_on_signin() {
    let gaia_id = GaiaId::new("gaia_id".to_string());

    let mut f = Fixture::new();
    f.create_signin_metrics_service();

    // Sanity check: Before signing in, there's no last-active timestamp for the
    // account.
    assert!(f
        .recorder
        .get_last_active_time_for_account(&gaia_id)
        .is_none());

    let before_signin = f.clock.now();
    f.signin("test@gmail.com", DEFAULT_TEST_ACCESS_POINT, &gaia_id);

    // After signin, the last-active timestamp should've been updated.
    let last_active = f.recorder.get_last_active_time_for_account(&gaia_id);
    assert!(last_active.is_some());
    assert!(last_active.unwrap_or_default() >= before_signin);
}

#[test]
fn sync_paused_resolution_time_reauth() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    let email = "test@gmail.com";
    f.signin_default(email);
    f.enable_sync(email);

    f.trigger_sync_paused();

    f.resolve_auth_error_state(Resolution::Reauth);

    assert_eq!(
        histograms.total("Signin.SyncPaused.ResolutionTime.Reauth"),
        1
    );
    assert_eq!(histograms.total_for_prefix("Signin.SigninPending"), 0);
}

#[test]
fn sync_paused_resolution_time_signout() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    let email = "test@gmail.com";
    f.signin_default(email);
    f.enable_sync(email);

    f.trigger_sync_paused();

    f.resolve_auth_error_state(Resolution::Signout);

    assert_eq!(
        histograms.total("Signin.SyncPaused.ResolutionTime.Signout"),
        1
    );
    assert_eq!(histograms.total_for_prefix("Signin.SigninPending"), 0);
}

#[test]
fn sync_paused_with_loading_credentials() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    let email = "test@gmail.com";
    f.signin_default(email);
    f.enable_sync(email);

    f.trigger_sync_paused();

    assert!(f.pref_service.has_pref_path(SYNC_PAUSED_START_TIME_PREF));
    let sync_paused_start_time = f.pref_service.get_time(SYNC_PAUSED_START_TIME_PREF);

    // This simulates restarting the client, where the error may not necessarily
    // be stored properly.
    f.trigger_loading_credentials_with_no_error();

    // Error time still exists and is not modified.
    assert!(f.pref_service.has_pref_path(SYNC_PAUSED_START_TIME_PREF));
    assert_eq!(
        sync_paused_start_time,
        f.pref_service.get_time(SYNC_PAUSED_START_TIME_PREF)
    );

    // Reauth should not be recorded, even though we are in SyncPaused state.
    assert_eq!(
        histograms.total("Signin.SyncPaused.ResolutionTime.Reauth"),
        0
    );
    assert_eq!(histograms.total_for_prefix("Signin.SigninPending"), 0);

    // Make sure the initial error time is not modified.
    assert!(f.pref_service.has_pref_path(SYNC_PAUSED_START_TIME_PREF));
    assert_eq!(
        sync_paused_start_time,
        f.pref_service.get_time(SYNC_PAUSED_START_TIME_PREF)
    );

    // And still no values are recorded.
    assert_eq!(
        histograms.total("Signin.SyncPaused.ResolutionTime.Reauth"),
        0
    );
    assert_eq!(histograms.total_for_prefix("Signin.SigninPending"), 0);
}

// Regression test for: crbug.com/363401501.
#[test]
fn error_notification_empty_account() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    assert!(!f.identity.has_primary_account(ConsentLevel::Signin));

    f.identity.emit_error_state(
        &CoreAccountInfo::default(),
        &GoogleServiceAuthError::auth_error_none(),
        SourceForRefreshTokenOperation::Unknown,
    );

    assert_eq!(histograms.total_for_prefix("Signin.SigninPending"), 0);
    assert_eq!(histograms.total_for_prefix("Signin.SyncPaused"), 0);
}

/// Sets the per-profile promo count, as the C++ `SetInteger` does.
fn set_profile_count(f: &Fixture, name: &str, value: i32) {
    f.pref_service.set_integer(name, value);
}

#[test]
fn address_promo_shown_count_at_signin_from_web_signin() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    // Set a random profile value, to ensure that this is not the value being
    // recorded.
    let unexpected_value = 8;
    set_profile_count(&f, ADDRESS_PROMO_PER_PROFILE, unexpected_value);

    let signin_prefs = SigninPrefs::new(&f.pref_service);
    let gaia_id = GaiaId::new("gaia_id_for_test_gmail.com".to_string());
    let email = "test@gmail.com";
    f.web_signin(email);

    let show_count = 3;
    assert_ne!(show_count, unexpected_value);
    for _ in 0..show_count {
        signin_prefs.increment_address_signin_promo_impression_count(&gaia_id);
    }

    f.signin(email, AccessPoint::AddressBubble, &gaia_id);

    assert_eq!(
        histograms.samples("Signin.ShowCountAtSignin.AddressSigninPromo"),
        vec![i64::from(show_count)]
    );
}

#[test]
fn address_promo_shown_count_at_signin_from_signed_out() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    let show_count = 3;
    set_profile_count(&f, ADDRESS_PROMO_PER_PROFILE, show_count);

    let email = "test@gmail.com";
    f.signin(email, AccessPoint::AddressBubble, &GaiaId::default());

    assert_eq!(
        histograms.samples("Signin.ShowCountAtSignin.AddressSigninPromo"),
        vec![i64::from(show_count)]
    );
}

#[test]
fn password_promo_shown_count_at_signin_from_web_signin() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    // Set a random profile value, to ensure that this is not the value being
    // recorded.
    let unexpected_value = 8;
    set_profile_count(&f, PASSWORD_PROMO_PER_PROFILE, unexpected_value);

    let signin_prefs = SigninPrefs::new(&f.pref_service);
    let gaia_id = GaiaId::new("gaia_id_for_test_gmail.com".to_string());
    let email = "test@gmail.com";
    f.web_signin(email);

    let show_count = 3;
    assert_ne!(show_count, unexpected_value);
    for _ in 0..show_count {
        signin_prefs.increment_password_signin_promo_impression_count(&gaia_id);
    }

    f.signin(email, AccessPoint::PasswordBubble, &gaia_id);

    assert_eq!(
        histograms.samples("Signin.ShowCountAtSignin.PasswordSigninPromo"),
        vec![i64::from(show_count)]
    );
}

#[test]
fn password_promo_shown_count_at_signin_from_signed_out() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    let show_count = 3;
    set_profile_count(&f, PASSWORD_PROMO_PER_PROFILE, show_count);

    let email = "test@gmail.com";
    f.signin(email, AccessPoint::PasswordBubble, &GaiaId::default());

    assert_eq!(
        histograms.samples("Signin.ShowCountAtSignin.PasswordSigninPromo"),
        vec![i64::from(show_count)]
    );
}

#[test]
fn bookmark_promo_shown_count_at_signin_from_web_signin() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    // Set a random profile value, to ensure that this is not the value being
    // recorded.
    let unexpected_value = 8;
    set_profile_count(&f, BOOKMARK_PROMO_PER_PROFILE, unexpected_value);

    let signin_prefs = SigninPrefs::new(&f.pref_service);
    let gaia_id = GaiaId::new("gaia_id_for_test_gmail.com".to_string());
    let email = "test@gmail.com";
    f.web_signin(email);

    let show_count = 3;
    assert_ne!(show_count, unexpected_value);
    for _ in 0..show_count {
        signin_prefs.increment_bookmark_signin_promo_impression_count(&gaia_id);
    }

    f.signin(email, AccessPoint::BookmarkBubble, &gaia_id);

    assert_eq!(
        histograms.samples("Signin.ShowCountAtSignin.BookmarkSigninPromo"),
        vec![i64::from(show_count)]
    );
}

#[test]
fn bookmark_promo_shown_count_at_signin_from_signed_out() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    let show_count = 3;
    set_profile_count(&f, BOOKMARK_PROMO_PER_PROFILE, show_count);

    let email = "test@gmail.com";
    f.signin(email, AccessPoint::BookmarkBubble, &GaiaId::default());

    assert_eq!(
        histograms.samples("Signin.ShowCountAtSignin.BookmarkSigninPromo"),
        vec![i64::from(show_count)]
    );
}

#[test]
fn uno_bubble_reprompt_count_at_signin_from_web_signin() {
    let mut f = Fixture::new();
    let histograms = f.tester();
    f.create_signin_metrics_service();

    let signin_prefs = SigninPrefs::new(&f.pref_service);
    let gaia_id = GaiaId::new("gaia_id_for_test_gmail.com".to_string());

    let email = "test@gmail.com";
    f.web_signin(email);

    let show_count = 3;
    for _ in 0..show_count {
        signin_prefs.increment_chrome_signin_bubble_reprompt_count(&gaia_id);
    }

    f.signin(email, AccessPoint::ChromeSigninInterceptBubble, &gaia_id);

    assert_eq!(
        histograms.samples("Signin.ShowCountAtSignin.UnoBubbleReprompt"),
        vec![i64::from(show_count)]
    );
}
