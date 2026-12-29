// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/signin/public/browser/account_investigator.{h,cc}`.
//!
//! The C++ class observes the `IdentityManager` and reports how the Gaia
//! cookie jar relates to the signed-in account. The identity manager is
//! generic here, see [`IdentityManagerForAccountInvestigator`]. The C++
//! `signin::PersistentRepeatingTimer` and the observer registration are used
//! as they are. `base::Time::Now()` is the [`Clock`] that the caller passes:
//! the task queue, which is a clock.
//!
//! The C++ `crypto::obsolete::Sha1` is a trait ([`ObsoletePrimitives`]), since
//! BoringSSL is not in any crate.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use chromium_base::strings::base64_encode;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, Time, TimeDelta};
use components_metrics_s2::persistent_repeating_timer::PersistentRepeatingTimer;
use components_prefs_s1::pref_registry_simple::PrefRegistrySimple;
use components_prefs_s2::pref_service::PrefService;
use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::signin_pref_names::{
    GAIA_COOKIE_CHANGED_TIME, GAIA_COOKIE_HASH, GAIA_COOKIE_PERIODIC_REPORT_TIME,
};
use components_signin_s1::tribool::Tribool;
use components_signin_s2::signin_metrics::{self, AccountRelation, ReportingType};
use components_signin_s5::account_info::{AccountCapabilitiesApi, AccountInfo, CoreAccountInfo};
use components_signin_s6::identity_manager::{IdentityManager, IdentityManagerServices, Observer};
use crypto_obsolete_s1::primitives::ObsoletePrimitives;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_auth_util::ListedAccount;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

/// The prefix of a signed-in account in the cookie jar hash, which tells it
/// apart from a signed-out one.
const SIGNED_IN_HASH_PREFIX: &str = "i";

/// The prefix of a signed-out account in the cookie jar hash.
const SIGNED_OUT_HASH_PREFIX: &str = "o";

/// The part of `signin::IdentityManager` that the investigator calls, and the
/// observer registration that `Initialize()` and `Shutdown()` do.
pub trait IdentityManagerForAccountInvestigator: 'static {
    /// The capabilities of the accounts.
    type Capabilities: AccountCapabilitiesApi;

    /// `GetPrimaryAccountId(consent_level)`.
    fn get_primary_account_id(&self, consent_level: ConsentLevel) -> CoreAccountId;

    /// `GetPrimaryAccountInfo(consent_level)`.
    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo;

    /// `HasPrimaryAccount(consent_level)`.
    fn has_primary_account(&self, consent_level: ConsentLevel) -> bool;

    /// `FindExtendedAccountInfoByAccountId(account_id)`.
    fn find_extended_account_info_by_account_id(
        &self,
        account_id: &CoreAccountId,
    ) -> AccountInfo<Self::Capabilities>;

    /// `GetAccountsInCookieJar()`.
    fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo;

    /// `AddObserver(observer)`.
    fn add_observer(&self, observer: &Rc<dyn Observer<Self::Capabilities>>);

    /// `RemoveObserver(observer)`.
    fn remove_observer(&self, observer: &Rc<dyn Observer<Self::Capabilities>>);
}

impl<S: IdentityManagerServices + 'static> IdentityManagerForAccountInvestigator
    for IdentityManager<S>
{
    type Capabilities = S::Capabilities;

    fn get_primary_account_id(&self, consent_level: ConsentLevel) -> CoreAccountId {
        IdentityManager::get_primary_account_id(self, consent_level)
    }

    fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo {
        IdentityManager::get_primary_account_info(self, consent_level)
    }

    fn has_primary_account(&self, consent_level: ConsentLevel) -> bool {
        IdentityManager::has_primary_account(self, consent_level)
    }

    fn find_extended_account_info_by_account_id(
        &self,
        account_id: &CoreAccountId,
    ) -> AccountInfo<S::Capabilities> {
        IdentityManager::find_extended_account_info_by_account_id(self, account_id)
    }

    fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo {
        IdentityManager::get_accounts_in_cookie_jar(self)
    }

    fn add_observer(&self, observer: &Rc<dyn Observer<S::Capabilities>>) {
        IdentityManager::add_observer(self, observer);
    }

    fn remove_observer(&self, observer: &Rc<dyn Observer<S::Capabilities>>) {
        IdentityManager::remove_observer(self, observer);
    }
}

/// The observer that the investigator registers with the identity manager. It
/// holds a [`Weak`] reference, so that the identity manager does not keep the
/// investigator alive.
pub struct AccountInvestigatorObserver<I: IdentityManagerForAccountInvestigator> {
    investigator: Weak<AccountInvestigator<I>>,
}

impl<I: IdentityManagerForAccountInvestigator> Observer<I::Capabilities>
    for AccountInvestigatorObserver<I>
{
    fn on_accounts_in_cookie_updated(
        &self,
        accounts_in_cookie_jar_info: &AccountsInCookieJarInfo,
        error: &GoogleServiceAuthError,
    ) {
        if let Some(investigator) = self.investigator.upgrade() {
            investigator.on_accounts_in_cookie_updated(accounts_in_cookie_jar_info, error);
        }
    }

    fn on_extended_account_info_updated(&self, _info: &AccountInfo<I::Capabilities>) {
        if let Some(investigator) = self.investigator.upgrade() {
            investigator.on_extended_account_info_updated();
        }
    }
}

/// `AccountInvestigator`: watches for changes in the relation between the
/// signed-in account of Chrome and the accounts of the content area.
pub struct AccountInvestigator<I: IdentityManagerForAccountInvestigator> {
    pref_service: Rc<PrefService>,
    identity_manager: Rc<I>,
    primitives: Rc<dyn ObsoletePrimitives>,
    clock: Rc<dyn Clock>,
    // Handles invoking the periodic logic at the right time.
    timer: Rc<PersistentRepeatingTimer>,
    observer: Rc<dyn Observer<I::Capabilities>>,
    // Set when the periodic reporting waits for the cookie data. Then the
    // reporting is done when the cookie data changes.
    periodic_pending: Cell<bool>,
    // Set on initialization and on each cookie jar change. It allows the
    // account relation metrics to be emitted during a sign-in that does not
    // change the cookie jar.
    previously_authenticated: Cell<bool>,
}

impl<I: IdentityManagerForAccountInvestigator> AccountInvestigator<I> {
    /// The targeted interval to perform periodic reporting. If Chrome is not
    /// active at the end of an interval, reporting is done as soon as
    /// possible.
    pub const PERIODIC_REPORTING_INTERVAL: TimeDelta = TimeDelta::from_days(1);

    /// `AccountInvestigator(pref_service, identity_manager)`. `queue` runs the
    /// periodic timer, and it is also the clock of the investigator.
    pub fn new(
        pref_service: Rc<PrefService>,
        identity_manager: Rc<I>,
        primitives: Rc<dyn ObsoletePrimitives>,
        queue: TaskQueue,
    ) -> Rc<Self> {
        let clock: Rc<dyn Clock> = Rc::new(queue.clone());
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let weak_for_task = weak.clone();
            let task: Rc<dyn Fn()> = Rc::new(move || {
                if let Some(investigator) = weak_for_task.upgrade() {
                    investigator.try_periodic_report();
                }
            });
            let timer = PersistentRepeatingTimer::new(
                Rc::clone(&pref_service),
                GAIA_COOKIE_PERIODIC_REPORT_TIME,
                Self::PERIODIC_REPORTING_INTERVAL,
                task,
                queue,
                None,
            );
            let observer: Rc<dyn Observer<I::Capabilities>> =
                Rc::new(AccountInvestigatorObserver {
                    investigator: weak.clone(),
                });
            Self {
                pref_service,
                identity_manager,
                primitives,
                clock,
                timer,
                observer,
                periodic_pending: Cell::new(false),
                previously_authenticated: Cell::new(false),
            }
        })
    }

    /// `RegisterPrefs(registry)`.
    pub fn register_prefs(registry: &PrefRegistrySimple) {
        registry.register_string_pref(GAIA_COOKIE_HASH, "", 0);
        registry.register_double_pref(GAIA_COOKIE_CHANGED_TIME, 0.0, 0);
        registry.register_time_pref(GAIA_COOKIE_PERIODIC_REPORT_TIME, Time::default(), 0);
    }

    /// `Initialize()`: starts observing and starts the periodic timer.
    pub fn initialize(&self) {
        self.identity_manager.add_observer(&self.observer);
        self.previously_authenticated.set(
            self.identity_manager
                .has_primary_account(ConsentLevel::Signin),
        );
        self.timer.start();
    }

    /// `Shutdown()`: stops observing the identity manager.
    pub fn shutdown(&self) {
        self.identity_manager.remove_observer(&self.observer);
    }

    /// `OnAccountsInCookieUpdated`.
    pub fn on_accounts_in_cookie_updated(
        &self,
        accounts_in_cookie_jar_info: &AccountsInCookieJarInfo,
        error: &GoogleServiceAuthError,
    ) {
        if *error != GoogleServiceAuthError::auth_error_none() {
            // If we are pending periodic reporting, leave the flag set, and we
            // will continue next time the ListAccounts call succeeds.
            return;
        }

        let signed_in_accounts =
            accounts_in_cookie_jar_info.get_potentially_invalid_signed_in_accounts();
        let signed_out_accounts = accounts_in_cookie_jar_info.get_signed_out_accounts();

        // There could be a change, or periodic reporting could have been tried
        // without a valid cached ListAccounts response. Both can happen at once,
        // although this is rare.
        let old_hash = self.pref_service.get_string(GAIA_COOKIE_HASH);
        let new_hash = Self::hash_accounts(
            self.primitives.as_ref(),
            signed_in_accounts,
            signed_out_accounts,
        );
        let currently_authenticated = self
            .identity_manager
            .has_primary_account(ConsentLevel::Signin);

        if old_hash != new_hash {
            self.shared_cookie_jar_report(
                signed_in_accounts,
                signed_out_accounts,
                self.clock.now(),
                ReportingType::OnChange,
            );
            self.pref_service.set_string(GAIA_COOKIE_HASH, &new_hash);
            self.pref_service.set_double(
                GAIA_COOKIE_CHANGED_TIME,
                seconds_since_unix_epoch(self.clock.now()),
            );
        } else if currently_authenticated && !self.previously_authenticated.get() {
            self.signed_in_account_relation_report(
                signed_in_accounts,
                signed_out_accounts,
                ReportingType::OnChange,
            );
        }

        // Handling periodic after on change means that if both report, there
        // had to be a change, which means a stable age of 0 is reported. This
        // also guarantees that on a fresh install there is a cookie changed
        // pref.
        if self.periodic_pending.get() {
            self.try_periodic_report();
        }

        self.previously_authenticated.set(currently_authenticated);
    }

    /// `OnExtendedAccountInfoUpdated`.
    pub fn on_extended_account_info_updated(&self) {
        if self.periodic_pending.get() {
            self.try_periodic_report();
        }
    }

    /// `CalculatePeriodicDelay(previous, now, interval)`: the time to wait
    /// until `interval` has passed since `previous`.
    pub fn calculate_periodic_delay(previous: Time, now: Time, interval: TimeDelta) -> TimeDelta {
        // Do not allow negatives in case `previous` is in the future.
        let age = (now - previous).max(TimeDelta::ZERO);
        // Do not allow negative intervals for very old things.
        (interval - age).max(TimeDelta::ZERO)
    }

    /// `HashAccounts(signed_in_accounts, signed_out_accounts)`. The order of
    /// the accounts does not change the hash, but the signed-in and signed-out
    /// state does.
    pub fn hash_accounts(
        primitives: &dyn ObsoletePrimitives,
        signed_in_accounts: &[ListedAccount],
        signed_out_accounts: &[ListedAccount],
    ) -> String {
        let mut sorted_ids: Vec<String> = signed_in_accounts
            .iter()
            .map(|account| format!("{SIGNED_IN_HASH_PREFIX}{}", account.id))
            .chain(
                signed_out_accounts
                    .iter()
                    .map(|account| format!("{SIGNED_OUT_HASH_PREFIX}{}", account.id)),
            )
            .collect();
        sorted_ids.sort();
        let stream: String = sorted_ids.concat();

        // PrefService slightly mangles some undisplayable characters. Encoding
        // in Base64 keeps only the characters that PrefService accepts.
        Self::sha1_as_base64(primitives, stream.as_bytes())
    }

    /// `signin::Sha1AsBase64ForAccountInvestigator(data)`.
    fn sha1_as_base64(primitives: &dyn ObsoletePrimitives, data: &[u8]) -> String {
        let mut state = primitives.sha1_start();
        state.update(data);
        base64_encode(&state.finish())
    }

    /// `DiscernRelation(info, signed_in_accounts, signed_out_accounts)`:
    /// compares `info`, the account of Chrome, with the accounts of the cookie
    /// jar.
    pub fn discern_relation(
        info: &CoreAccountInfo,
        signed_in_accounts: &[ListedAccount],
        signed_out_accounts: &[ListedAccount],
    ) -> AccountRelation {
        let are_same = |account: &ListedAccount| info.account_id == account.id;

        if signed_in_accounts.is_empty() && signed_out_accounts.is_empty() {
            return AccountRelation::EmptyCookieJar;
        }
        if signed_in_accounts.iter().any(are_same) {
            if signed_in_accounts.len() == 1 {
                return if signed_out_accounts.is_empty() {
                    AccountRelation::SingleSignedInMatchNoSignedOut
                } else {
                    AccountRelation::SingleSingedInMatchWithSignedOut
                };
            }
            return AccountRelation::OneOfSignedInMatchAnySignedOut;
        }
        if signed_out_accounts.iter().any(are_same) {
            if signed_in_accounts.is_empty() {
                return if signed_out_accounts.len() == 1 {
                    AccountRelation::NoSignedInSingleSignedOutMatch
                } else {
                    AccountRelation::NoSignedInOneOfSignedOutMatch
                };
            }
            return AccountRelation::WithSignedInOneOfSignedOutMatch;
        }
        if signed_in_accounts.is_empty() {
            AccountRelation::NoSignedInWithSignedOutNoMatch
        } else {
            AccountRelation::WithSignedInNoMatch
        }
    }

    /// `TryPeriodicReport()`: reports now if the cookie data is cached,
    /// otherwise waits for it.
    pub fn try_periodic_report(&self) {
        let accounts_in_cookie_jar_info = self.identity_manager.get_accounts_in_cookie_jar();
        if accounts_in_cookie_jar_info.are_accounts_fresh() && !self.waiting_for_extended_info() {
            self.do_periodic_report(
                accounts_in_cookie_jar_info.get_potentially_invalid_signed_in_accounts(),
                accounts_in_cookie_jar_info.get_signed_out_accounts(),
            );
        } else {
            self.periodic_pending.set(true);
        }
    }

    /// `DoPeriodicReport(signed_in_accounts, signed_out_accounts)`.
    fn do_periodic_report(
        &self,
        signed_in_accounts: &[ListedAccount],
        signed_out_accounts: &[ListedAccount],
    ) {
        self.shared_cookie_jar_report(
            signed_in_accounts,
            signed_out_accounts,
            self.clock.now(),
            ReportingType::Periodic,
        );

        // Report extra metrics only for signed-in accounts that are split by
        // the primary account type.
        if self
            .identity_manager
            .has_primary_account(ConsentLevel::Signin)
        {
            let is_syncing = self
                .identity_manager
                .has_primary_account(ConsentLevel::Sync);
            let info = self.get_extended_account_info();
            signin_metrics::log_signed_in_cookies_counts_per_primary_account_type(
                signed_in_accounts.len() as i32,
                is_syncing,
                info.is_managed() == Tribool::True,
            );
        }
        self.periodic_pending.set(false);
    }

    /// `SharedCookieJarReport`: the reporting that the periodic case and the
    /// on-change case share.
    fn shared_cookie_jar_report(
        &self,
        signed_in_accounts: &[ListedAccount],
        signed_out_accounts: &[ListedAccount],
        now: Time,
        reporting_type: ReportingType,
    ) {
        let last_changed = Self::time_from_seconds_since_unix_epoch(
            self.pref_service.get_double(GAIA_COOKIE_CHANGED_TIME),
        );
        let mut stable_age = TimeDelta::default();
        if !last_changed.is_null() {
            stable_age = (now - last_changed).max(TimeDelta::ZERO);
        }
        signin_metrics::log_cookie_jar_stable_age(stable_age, reporting_type);

        let signed_in_count = signed_in_accounts.len() as i32;
        let signed_out_count = signed_out_accounts.len() as i32;
        signin_metrics::log_cookie_jar_counts(
            signed_in_count,
            signed_out_count,
            signed_in_count + signed_out_count,
            reporting_type,
        );

        if self
            .identity_manager
            .has_primary_account(ConsentLevel::Signin)
        {
            self.signed_in_account_relation_report(
                signed_in_accounts,
                signed_out_accounts,
                reporting_type,
            );
        }
    }

    /// `SignedInAccountRelationReport`: compares the signed-in account with the
    /// accounts of the cookie jar.
    fn signed_in_account_relation_report(
        &self,
        signed_in_accounts: &[ListedAccount],
        signed_out_accounts: &[ListedAccount],
        reporting_type: ReportingType,
    ) {
        let primary = self
            .identity_manager
            .get_primary_account_info(ConsentLevel::Signin);
        let relation = Self::discern_relation(&primary, signed_in_accounts, signed_out_accounts);
        signin_metrics::log_account_relation(relation, reporting_type);
    }

    /// `GetExtendedAccountInfo()`: the extended info of the primary account
    /// (no consent required), if there is one.
    fn get_extended_account_info(&self) -> AccountInfo<I::Capabilities> {
        let account_id = self
            .identity_manager
            .get_primary_account_id(ConsentLevel::Signin);
        if account_id.empty() {
            return AccountInfo::default();
        }
        self.identity_manager
            .find_extended_account_info_by_account_id(&account_id)
    }

    /// `WaitingForExtendedInfo()`: whether there is a primary account but no
    /// extended info yet.
    fn waiting_for_extended_info(&self) -> bool {
        if !self
            .identity_manager
            .has_primary_account(ConsentLevel::Signin)
        {
            return false;
        }
        self.get_extended_account_info().is_empty()
    }

    /// `base::Time::FromSecondsSinceUnixEpoch`.
    fn time_from_seconds_since_unix_epoch(seconds: f64) -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_secs_f64(seconds)
    }
}

/// `base::Time::InSecondsFSinceUnixEpoch`.
fn seconds_since_unix_epoch(time: Time) -> f64 {
    (time - Time::UNIX_EPOCH).in_secs_f64()
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use chromium_base::observers::ObserverList;
    use chromium_base::task::TaskQueue;
    use chromium_base::time::{Time, TimeDelta};
    use chromium_base::value::{Dict, Value};
    use components_prefs_s1::dotted_path::{
        find_by_dotted_path, find_by_dotted_path_mut, remove_by_dotted_path, set_by_dotted_path,
    };
    use components_prefs_s1::persistent_pref_store::{
        PersistentPrefStore, PrefReadError, ReadErrorDelegate,
    };
    use components_prefs_s1::pref_registry::{PrefRegistry, RegisteredPrefType};
    use components_prefs_s1::pref_store::{PrefStore, PrefStoreObserver};
    use components_prefs_s1::writeable_pref_store::WriteablePrefStore;
    use components_prefs_s2::pref_service::PrefService;
    use components_prefs_s2::pref_service_factory::PrefServiceFactory;
    use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
    use components_signin_s1::consent_level::ConsentLevel;
    use components_signin_s1::tribool::Tribool;
    use components_signin_s2::signin_metrics::{self, AccountRelation, ReportingType};
    use components_signin_s5::account_info::{
        AccountCapabilitiesApi, AccountInfo, CoreAccountInfo,
    };
    use components_signin_s6::identity_manager::Observer;
    use google_apis_gaia_s1::core_account_id::CoreAccountId;
    use google_apis_gaia_s1::gaia_auth_util::ListedAccount;
    use google_apis_gaia_s1::gaia_id::GaiaId;
    use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

    use super::{AccountInvestigator, IdentityManagerForAccountInvestigator};
    use crate::test_support::TestPrimitives;

    use components_signin_s1::signin_pref_names::{
        GAIA_COOKIE_CHANGED_TIME, GAIA_COOKIE_HASH, GAIA_COOKIE_PERIODIC_REPORT_TIME,
    };

    const RELATION_HISTOGRAM: &str = "Signin.CookieJar.ChromeAccountRelation2";

    /// The Gaia ID of an account, as `signin::GetTestGaiaIdForEmail` makes it.
    fn test_gaia_id_for_email(email: &str) -> GaiaId {
        GaiaId::new(format!("gaia_id_for_{}", email.to_lowercase()).replace('@', "_"))
    }

    fn account(email: &str) -> ListedAccount {
        ListedAccount {
            id: CoreAccountId::from_gaia_id(&test_gaia_id_for_email(email)),
            email: email.to_owned(),
            gaia_id: test_gaia_id_for_email(email),
            raw_email: email.to_owned(),
            ..ListedAccount::default()
        }
    }

    fn account1() -> ListedAccount {
        account("1@mail.com")
    }

    fn account2() -> ListedAccount {
        account("2@mail.com")
    }

    fn account3() -> ListedAccount {
        account("3@mail.com")
    }

    fn signed_out_account1() -> ListedAccount {
        ListedAccount {
            signed_out: true,
            ..account1()
        }
    }

    fn to_account_info(account: &ListedAccount) -> CoreAccountInfo {
        CoreAccountInfo {
            account_id: account.id.clone(),
            gaia: account.gaia_id.clone(),
            email: account.email.clone(),
            ..CoreAccountInfo::default()
        }
    }

    /// The capabilities of the fake accounts.
    /// The capabilities of the fake accounts. Only the enterprise capability
    /// is settable, since it is the one the tests set.
    #[derive(Clone, Debug)]
    struct FakeCapabilities {
        is_subject_to_enterprise_features: Tribool,
    }

    impl Default for FakeCapabilities {
        fn default() -> Self {
            Self {
                is_subject_to_enterprise_features: Tribool::Unknown,
            }
        }
    }

    impl AccountCapabilitiesApi for FakeCapabilities {
        fn update_with(&mut self, _other: &Self) -> bool {
            false
        }

        fn is_subject_to_enterprise_features(&self) -> Tribool {
            self.is_subject_to_enterprise_features
        }

        fn can_use_edu_features(&self) -> Tribool {
            Tribool::Unknown
        }

        fn can_have_email_address_displayed(&self) -> Tribool {
            Tribool::Unknown
        }
    }

    /// An identity manager whose state the test sets, in place of
    /// `IdentityTestEnvironment`. A change of the cookie jar notifies the
    /// observers, as the real identity manager does.
    #[derive(Default)]
    struct FakeIdentityManager {
        primary: RefCell<Option<CoreAccountInfo>>,
        primary_is_synced: Cell<bool>,
        extended: RefCell<AccountInfo<FakeCapabilities>>,
        cookie_jar: RefCell<AccountsInCookieJarInfo>,
        observers: RefCell<Vec<Rc<dyn Observer<FakeCapabilities>>>>,
    }

    impl IdentityManagerForAccountInvestigator for FakeIdentityManager {
        type Capabilities = FakeCapabilities;

        fn get_primary_account_id(&self, consent_level: ConsentLevel) -> CoreAccountId {
            if !self.has_primary_account(consent_level) {
                return CoreAccountId::default();
            }
            self.primary
                .borrow()
                .as_ref()
                .map(|info| info.account_id.clone())
                .unwrap_or_default()
        }

        fn get_primary_account_info(&self, consent_level: ConsentLevel) -> CoreAccountInfo {
            if !self.has_primary_account(consent_level) {
                return CoreAccountInfo::default();
            }
            self.primary.borrow().clone().unwrap_or_default()
        }

        fn has_primary_account(&self, consent_level: ConsentLevel) -> bool {
            let has_primary = self.primary.borrow().is_some();
            match consent_level {
                ConsentLevel::Signin => has_primary,
                ConsentLevel::Sync => has_primary && self.primary_is_synced.get(),
            }
        }

        fn find_extended_account_info_by_account_id(
            &self,
            account_id: &CoreAccountId,
        ) -> AccountInfo<FakeCapabilities> {
            let extended = self.extended.borrow();
            if extended.get_account_id() == account_id {
                extended.clone()
            } else {
                AccountInfo::default()
            }
        }

        fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo {
            self.cookie_jar.borrow().clone()
        }

        fn add_observer(&self, observer: &Rc<dyn Observer<FakeCapabilities>>) {
            self.observers.borrow_mut().push(Rc::clone(observer));
        }

        fn remove_observer(&self, observer: &Rc<dyn Observer<FakeCapabilities>>) {
            self.observers
                .borrow_mut()
                .retain(|existing| !Rc::ptr_eq(existing, observer));
        }
    }

    impl FakeIdentityManager {
        /// `SetPrimaryAccount(email, kSignin)`: a signed-in account whose
        /// extended info is not there yet.
        fn set_primary_account(&self, email: &str) {
            *self.primary.borrow_mut() = Some(to_account_info(&account(email)));
        }

        /// `MakePrimaryAccountAvailable(email, consent)`: a primary account
        /// with extended info, which is returned.
        fn make_primary_account_available(
            &self,
            email: &str,
            consent: ConsentLevel,
        ) -> AccountInfo<FakeCapabilities> {
            let core = to_account_info(&account(email));
            *self.primary.borrow_mut() = Some(core.clone());
            self.primary_is_synced.set(consent == ConsentLevel::Sync);
            let info = self.info_for(email, None);
            *self.extended.borrow_mut() = info.clone();
            info
        }

        /// The extended info of `email`, with `hosted_domain` if it is set.
        fn info_for(
            &self,
            email: &str,
            hosted_domain: Option<&str>,
        ) -> AccountInfo<FakeCapabilities> {
            self.info_with_capabilities(email, hosted_domain, &FakeCapabilities::default())
        }

        /// The extended info of `email`, with `hosted_domain` if it is set and
        /// the given capabilities.
        fn info_with_capabilities(
            &self,
            email: &str,
            hosted_domain: Option<&str>,
            capabilities: &FakeCapabilities,
        ) -> AccountInfo<FakeCapabilities> {
            let features = chromium_base::feature::FeatureList::default();
            let builder =
                components_signin_s5::account_info::AccountInfoBuilder::<FakeCapabilities>::new(
                    &test_gaia_id_for_email(email),
                    email,
                )
                .set_account_capabilities(capabilities);
            let builder = match hosted_domain {
                Some(domain) => builder.set_hosted_domain(domain),
                None => builder,
            };
            builder.build(&features)
        }

        /// `SetCookieAccounts`: the cookie jar lists these accounts, and the
        /// observers are told of it without an error.
        fn set_cookie_accounts(&self, accounts: &[ListedAccount]) {
            *self.cookie_jar.borrow_mut() = AccountsInCookieJarInfo::new(true, accounts);
            self.notify_cookie_updated();
        }

        /// `UpdateAccountInfoForAccount`: replaces the extended info.
        fn update_account_info(&self, info: AccountInfo<FakeCapabilities>) {
            *self.extended.borrow_mut() = info;
        }

        /// `SetFreshnessOfAccountsInGaiaCookie(fresh)`.
        fn set_freshness_of_accounts_in_gaia_cookie(&self, fresh: bool) {
            let accounts = self.cookie_jar.borrow().get_all_accounts().to_vec();
            *self.cookie_jar.borrow_mut() = AccountsInCookieJarInfo::new(fresh, &accounts);
        }

        fn notify_cookie_updated(&self) {
            let observers: Vec<_> = self.observers.borrow().clone();
            let info = self.cookie_jar.borrow().clone();
            for observer in observers {
                observer.on_accounts_in_cookie_updated(
                    &info,
                    &GoogleServiceAuthError::auth_error_none(),
                );
            }
        }
    }

    /// The fixture of the C++ `AccountInvestigatorTest`.
    struct Fixture {
        prefs: Rc<PrefService>,
        identity: Rc<FakeIdentityManager>,
        investigator: Rc<AccountInvestigator<FakeIdentityManager>>,
    }

    impl Fixture {
        fn new() -> Self {
            let queue = TaskQueue::default();
            let registry = Rc::new(PrefRegistry::new());
            for (name, value) in [
                (GAIA_COOKIE_HASH, Value::String(String::new())),
                (GAIA_COOKIE_CHANGED_TIME, Value::Double(0.0)),
            ] {
                registry.register_preference(name, value, 0, RegisteredPrefType::Other);
            }
            // `RegisterTimePref`: the time is stored as microseconds in a string.
            registry.register_preference(
                GAIA_COOKIE_PERIODIC_REPORT_TIME,
                Value::String(Time::default().since_origin().in_micros().to_string()),
                0,
                RegisteredPrefType::Time,
            );
            let mut factory = PrefServiceFactory::default();
            factory.set_user_prefs(Some(Rc::new(MemoryPrefStore::default())));
            let prefs = factory.create(registry);
            // Until the cookie jar is read, the accounts are not fresh.
            let identity = Rc::new(FakeIdentityManager::default());
            *identity.cookie_jar.borrow_mut() = AccountsInCookieJarInfo::new(false, &[]);
            let investigator = AccountInvestigator::new(
                Rc::clone(&prefs),
                Rc::clone(&identity),
                Rc::new(TestPrimitives),
                queue.clone(),
            );
            Self {
                prefs,
                identity,
                investigator,
            }
        }
    }

    /// An in-memory user pref store, as `components/prefs` test fixtures keep
    /// their values. The pref-store test support of `components-prefs-s2` is
    /// private to that crate, so the same fixture is here.
    #[derive(Default)]
    struct MemoryPrefStore {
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

        fn read_prefs_async(&self, _error_delegate: Option<Box<dyn ReadErrorDelegate>>) {}

        fn schedule_pending_lossy_writes(&self) {}

        fn on_store_deletion_from_disk(&self) {}

        fn has_read_error_delegate(&self) -> bool {
            false
        }
    }

    /// The histogram names that the cookie jar reports can use.
    fn cookie_jar_histogram_names() -> Vec<String> {
        let mut names = Vec::new();
        for suffix in ["_Periodic", "_OnChange"] {
            for base in [
                "Signin.CookieJar.StableAge",
                "Signin.CookieJar.SignedInCount",
                "Signin.CookieJar.SignedOutCount",
                "Signin.CookieJar.TotalCount",
                RELATION_HISTOGRAM,
            ] {
                names.push(format!("{base}{suffix}"));
            }
        }
        for name in [
            "Signin.CookieJar.SignedInCountWithPrimary.SyncEnterprise",
            "Signin.CookieJar.SignedInCountWithPrimary.SyncConsumer",
            "Signin.CookieJar.SignedInCountWithPrimary.NoSyncEnterprise",
            "Signin.CookieJar.SignedInCountWithPrimary.NoSyncConsumer",
        ] {
            names.push(name.to_owned());
        }
        names
    }

    /// `base::HistogramTester`: looks at the samples recorded after it was
    /// made.
    struct HistogramTester {
        before: Vec<usize>,
    }

    impl HistogramTester {
        fn new() -> Self {
            let histograms = signin_metrics::histograms();
            Self {
                before: cookie_jar_histogram_names()
                    .iter()
                    .map(|name| histograms.total(name))
                    .collect(),
            }
        }

        /// The samples of `name` since this tester was made.
        fn new_samples(&self, name: &str) -> Vec<i64> {
            let index = cookie_jar_histogram_names()
                .iter()
                .position(|known| known == name)
                .expect("histogram name is one of the cookie jar names");
            signin_metrics::histograms()
                .samples(name)
                .split_off(self.before[index])
        }

        /// `ExpectUniqueSample(name, sample, 1)`.
        fn expect_unique_sample(&self, name: &str, sample: i64) {
            assert_eq!(self.new_samples(name), vec![sample], "histogram {name}");
        }

        /// `ExpectTotalCount(name, count)`.
        fn expect_total_count(&self, name: &str, count: usize) {
            assert_eq!(self.new_samples(name).len(), count, "histogram {name}");
        }

        /// The number of cookie jar histograms with samples since this tester
        /// was made. C++ `GetTotalCountsForPrefix("Signin.CookieJar.").size()`.
        fn cookie_jar_histogram_count(&self) -> usize {
            cookie_jar_histogram_names()
                .iter()
                .filter(|name| !self.new_samples(name).is_empty())
                .count()
        }

        /// `ExpectSharedReportHistograms`. `stable_age` of `None` means that
        /// the age is not checked, but it must have been recorded once.
        fn expect_shared_report(
            &self,
            reporting_type: ReportingType,
            stable_age: Option<TimeDelta>,
            counts: (i64, i64, i64),
            relation: Option<AccountRelation>,
        ) {
            let suffix = suffix(reporting_type);
            match stable_age {
                Some(age) => self.expect_unique_sample(
                    &format!("Signin.CookieJar.StableAge{suffix}"),
                    age.in_secs_floored(),
                ),
                None => self.expect_total_count(&format!("Signin.CookieJar.StableAge{suffix}"), 1),
            }
            self.expect_unique_sample(&format!("Signin.CookieJar.SignedInCount{suffix}"), counts.0);
            self.expect_unique_sample(
                &format!("Signin.CookieJar.SignedOutCount{suffix}"),
                counts.1,
            );
            self.expect_unique_sample(&format!("Signin.CookieJar.TotalCount{suffix}"), counts.2);
            match relation {
                Some(relation) => self.expect_unique_sample(
                    &format!("{RELATION_HISTOGRAM}{suffix}"),
                    relation as i64,
                ),
                None => self.expect_total_count(&format!("{RELATION_HISTOGRAM}{suffix}"), 0),
            }
        }

        /// `ExpectRelationReport(type, tester, expected)`.
        fn expect_relation_report(&self, reporting_type: ReportingType, expected: AccountRelation) {
            self.expect_unique_sample(
                &format!("{RELATION_HISTOGRAM}{}", suffix(reporting_type)),
                expected as i64,
            );
        }
    }

    /// The histogram suffix of a reporting type.
    fn suffix(reporting_type: ReportingType) -> &'static str {
        match reporting_type {
            ReportingType::Periodic => "_Periodic",
            ReportingType::OnChange => "_OnChange",
        }
    }

    type Investigator = AccountInvestigator<FakeIdentityManager>;

    /// The hash of the accounts, through the static method.
    fn hash(signed_in: &[ListedAccount], signed_out: &[ListedAccount]) -> String {
        Investigator::hash_accounts(&TestPrimitives, signed_in, signed_out)
    }

    /// The seconds since the Unix epoch of `time`, as the pref stores them.
    fn seconds(time: Time) -> f64 {
        super::seconds_since_unix_epoch(time)
    }

    /// `base::Time::Now()` of the tests: a whole number of seconds after the
    /// epoch, so that the stored seconds are exact.
    fn test_now() -> Time {
        Time::UNIX_EPOCH + TimeDelta::from_days(30)
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            self.investigator.shutdown();
        }
    }

    #[test]
    fn calculate_periodic_delay() {
        let epoch = Time::default();
        let day = TimeDelta::from_days(1);
        let big = TimeDelta::from_days(1000);
        assert_eq!(
            day,
            Investigator::calculate_periodic_delay(epoch, epoch, day)
        );
        assert_eq!(
            day,
            Investigator::calculate_periodic_delay(epoch + big, epoch + big, day)
        );
        assert_eq!(
            TimeDelta::default(),
            Investigator::calculate_periodic_delay(epoch, epoch + big, day)
        );
        assert_eq!(
            day,
            Investigator::calculate_periodic_delay(epoch + big, epoch, day)
        );
        assert_eq!(
            day,
            Investigator::calculate_periodic_delay(epoch, epoch + day, TimeDelta::from_days(2))
        );
    }

    #[test]
    fn hash_accounts() {
        let (a1, a2) = (account1(), account2());
        assert_eq!(hash(&[], &[]), hash(&[], &[]));
        assert_eq!(
            hash(std::slice::from_ref(&a1), std::slice::from_ref(&a2)),
            hash(std::slice::from_ref(&a1), std::slice::from_ref(&a2))
        );
        assert_eq!(
            hash(&[a1.clone(), a2.clone()], &[]),
            hash(&[a1.clone(), a2.clone()], &[])
        );
        assert_eq!(
            hash(&[], &[a1.clone(), a2.clone()]),
            hash(&[], &[a1.clone(), a2.clone()])
        );
        // The order of the accounts does not change the hash.
        assert_eq!(
            hash(&[a1.clone(), a2.clone()], &[]),
            hash(&[a2.clone(), a1.clone()], &[])
        );
        assert_eq!(
            hash(&[], &[a1.clone(), a2.clone()]),
            hash(&[], &[a2.clone(), a1.clone()])
        );
        // The signed-in state does change it.
        assert_ne!(hash(&[], &[]), hash(std::slice::from_ref(&a1), &[]));
        assert_ne!(hash(&[], &[]), hash(&[], std::slice::from_ref(&a1)));
        assert_ne!(
            hash(std::slice::from_ref(&a1), &[]),
            hash(std::slice::from_ref(&a2), &[])
        );
        assert_ne!(
            hash(std::slice::from_ref(&a1), &[]),
            hash(&[a1.clone(), a2.clone()], &[])
        );
        assert_ne!(
            hash(std::slice::from_ref(&a1), &[]),
            hash(&[], std::slice::from_ref(&a1))
        );
    }

    #[test]
    fn discern_relation() {
        let relation =
            |info: &ListedAccount, signed_in: &[ListedAccount], signed_out: &[ListedAccount]| {
                Investigator::discern_relation(&to_account_info(info), signed_in, signed_out)
            };
        let (a1, a2, a3) = (account1(), account2(), account3());
        assert_eq!(AccountRelation::EmptyCookieJar, relation(&a1, &[], &[]));
        assert_eq!(
            AccountRelation::SingleSignedInMatchNoSignedOut,
            relation(&a1, std::slice::from_ref(&a1), &[])
        );
        assert_eq!(
            AccountRelation::SingleSingedInMatchWithSignedOut,
            relation(&a1, std::slice::from_ref(&a1), std::slice::from_ref(&a2))
        );
        assert_eq!(
            AccountRelation::WithSignedInNoMatch,
            relation(&a1, std::slice::from_ref(&a2), &[])
        );
        assert_eq!(
            AccountRelation::OneOfSignedInMatchAnySignedOut,
            relation(&a1, &[a1.clone(), a2.clone()], std::slice::from_ref(&a1))
        );
        assert_eq!(
            AccountRelation::OneOfSignedInMatchAnySignedOut,
            relation(&a1, &[a1.clone(), a2.clone()], &[])
        );
        assert_eq!(
            AccountRelation::NoSignedInOneOfSignedOutMatch,
            relation(&a1, &[], &[a1.clone(), a2.clone()])
        );
        assert_eq!(
            AccountRelation::NoSignedInSingleSignedOutMatch,
            relation(&a1, &[], std::slice::from_ref(&a1))
        );
        assert_eq!(
            AccountRelation::WithSignedInOneOfSignedOutMatch,
            relation(&a1, std::slice::from_ref(&a2), std::slice::from_ref(&a1))
        );
        assert_eq!(
            AccountRelation::NoSignedInWithSignedOutNoMatch,
            relation(&a3, &[], &[a1.clone(), a2.clone()])
        );
    }

    #[test]
    fn signed_in_account_relation_report() {
        let f = Fixture::new();
        let tester = HistogramTester::new();
        f.investigator.signed_in_account_relation_report(
            &[account1()],
            &[],
            ReportingType::Periodic,
        );
        tester.expect_relation_report(
            ReportingType::Periodic,
            AccountRelation::WithSignedInNoMatch,
        );

        f.identity.set_primary_account("1@mail.com");
        let tester = HistogramTester::new();
        f.investigator.signed_in_account_relation_report(
            &[account1()],
            &[],
            ReportingType::Periodic,
        );
        tester.expect_relation_report(
            ReportingType::Periodic,
            AccountRelation::SingleSignedInMatchNoSignedOut,
        );

        let tester = HistogramTester::new();
        f.investigator.signed_in_account_relation_report(
            &[account2()],
            &[],
            ReportingType::OnChange,
        );
        tester.expect_relation_report(
            ReportingType::OnChange,
            AccountRelation::WithSignedInNoMatch,
        );
    }

    #[test]
    fn shared_cookie_jar_report_empty() {
        let f = Fixture::new();
        let tester = HistogramTester::new();
        f.investigator
            .shared_cookie_jar_report(&[], &[], Time::default(), ReportingType::Periodic);
        tester.expect_shared_report(
            ReportingType::Periodic,
            Some(TimeDelta::default()),
            (0, 0, 0),
            None,
        );
    }

    #[test]
    fn shared_cookie_jar_report_with_account() {
        let f = Fixture::new();
        f.identity.set_primary_account("1@mail.com");
        let now = test_now();
        f.prefs.set_double(GAIA_COOKIE_CHANGED_TIME, seconds(now));

        let tester = HistogramTester::new();
        f.investigator.shared_cookie_jar_report(
            &[account1(), account2()],
            &[],
            now + TimeDelta::from_days(1),
            ReportingType::OnChange,
        );
        tester.expect_shared_report(
            ReportingType::OnChange,
            Some(TimeDelta::from_days(1)),
            (2, 0, 2),
            Some(AccountRelation::OneOfSignedInMatchAnySignedOut),
        );
    }

    #[test]
    fn on_gaia_accounts_in_cookie_updated_error() {
        let f = Fixture::new();
        let tester = HistogramTester::new();
        f.investigator.on_accounts_in_cookie_updated(
            &AccountsInCookieJarInfo::new(true, &[account1()]),
            &GoogleServiceAuthError::from_service_unavailable("fake service unavailable"),
        );
        assert_eq!(0, tester.cookie_jar_histogram_count());
    }

    #[test]
    fn on_gaia_accounts_in_cookie_updated_on_change() {
        let f = Fixture::new();
        let tester = HistogramTester::new();
        f.investigator.on_accounts_in_cookie_updated(
            &AccountsInCookieJarInfo::new(true, &[account1()]),
            &GoogleServiceAuthError::auth_error_none(),
        );
        tester.expect_shared_report(ReportingType::OnChange, None, (1, 0, 1), None);
    }

    #[test]
    fn on_gaia_accounts_in_cookie_updated_signin_only() {
        let f = Fixture::new();
        // Initial update to simulate the update on first-time-run.
        f.investigator.on_accounts_in_cookie_updated(
            &AccountsInCookieJarInfo::default(),
            &GoogleServiceAuthError::auth_error_none(),
        );

        let tester = HistogramTester::new();
        f.identity.set_primary_account("1@mail.com");
        f.prefs
            .set_string(GAIA_COOKIE_HASH, &hash(&[account1()], &[]));
        f.investigator.on_accounts_in_cookie_updated(
            &AccountsInCookieJarInfo::new(true, &[account1()]),
            &GoogleServiceAuthError::auth_error_none(),
        );
        assert_eq!(1, tester.cookie_jar_histogram_count());
        tester.expect_relation_report(
            ReportingType::OnChange,
            AccountRelation::SingleSignedInMatchNoSignedOut,
        );
    }

    #[test]
    fn on_gaia_accounts_in_cookie_updated_signin_sign_out_of_content() {
        let f = Fixture::new();
        f.identity.set_primary_account("1@mail.com");

        let tester = HistogramTester::new();
        f.investigator.on_accounts_in_cookie_updated(
            &AccountsInCookieJarInfo::new(true, &[account1()]),
            &GoogleServiceAuthError::auth_error_none(),
        );
        tester.expect_relation_report(
            ReportingType::OnChange,
            AccountRelation::SingleSignedInMatchNoSignedOut,
        );

        // Simulate a sign out of the content area.
        let tester2 = HistogramTester::new();
        f.investigator.on_accounts_in_cookie_updated(
            &AccountsInCookieJarInfo::new(true, &[signed_out_account1()]),
            &GoogleServiceAuthError::auth_error_none(),
        );
        tester2.expect_shared_report(
            ReportingType::OnChange,
            None,
            (0, 1, 1),
            Some(AccountRelation::NoSignedInSingleSignedOutMatch),
        );
    }

    #[test]
    fn initialize_signed_in() {
        let f = Fixture::new();
        f.identity.set_primary_account("1@mail.com");
        assert!(!f.investigator.previously_authenticated.get());
        f.investigator.initialize();
        assert!(f.investigator.previously_authenticated.get());
    }

    #[test]
    fn try_periodic_report_stale() {
        let f = Fixture::new();
        f.investigator.initialize();

        let tester = HistogramTester::new();
        f.investigator.try_periodic_report();
        assert!(f.investigator.periodic_pending.get());
        assert_eq!(0, tester.cookie_jar_histogram_count());

        f.identity.set_cookie_accounts(&[account("f@bar.com")]);
        assert!(!f.investigator.periodic_pending.get());
        tester.expect_shared_report(ReportingType::Periodic, None, (1, 0, 1), None);
        // There is no primary account, so there is no breakdown by type.
        assert_eq!(
            0,
            tester
                .new_samples("Signin.CookieJar.SignedInCountWithPrimary.NoSyncConsumer")
                .len()
                + tester
                    .new_samples("Signin.CookieJar.SignedInCountWithPrimary.SyncConsumer")
                    .len()
        );
    }

    #[test]
    fn try_periodic_report_with_primary() {
        let f = Fixture::new();
        f.investigator.initialize();
        f.identity.set_cookie_accounts(&[account("f@bar.com")]);
        f.identity
            .make_primary_account_available("f@bar.com", ConsentLevel::Signin);

        let tester = HistogramTester::new();
        f.investigator.try_periodic_report();
        assert!(!f.investigator.periodic_pending.get());
        tester.expect_unique_sample(
            "Signin.CookieJar.SignedInCountWithPrimary.NoSyncConsumer",
            1,
        );
        tester.expect_total_count("Signin.CookieJar.SignedInCountWithPrimary.SyncConsumer", 0);
    }

    #[test]
    fn try_periodic_report_with_primary_sync() {
        let f = Fixture::new();
        f.investigator.initialize();
        f.identity.set_cookie_accounts(&[account("f@bar.com")]);
        f.identity
            .make_primary_account_available("f@bar.com", ConsentLevel::Sync);

        let tester = HistogramTester::new();
        f.investigator.try_periodic_report();
        assert!(!f.investigator.periodic_pending.get());
        tester.expect_unique_sample("Signin.CookieJar.SignedInCountWithPrimary.SyncConsumer", 1);
        tester.expect_total_count(
            "Signin.CookieJar.SignedInCountWithPrimary.NoSyncConsumer",
            0,
        );
    }

    #[test]
    fn try_periodic_report_with_unconsented_primary() {
        let f = Fixture::new();
        f.investigator.initialize();
        f.identity.set_cookie_accounts(&[account("f@bar.com")]);
        f.identity
            .make_primary_account_available("f@bar.com", ConsentLevel::Signin);

        let tester = HistogramTester::new();
        f.investigator.try_periodic_report();
        assert!(!f.investigator.periodic_pending.get());
        tester.expect_unique_sample(
            "Signin.CookieJar.SignedInCountWithPrimary.NoSyncConsumer",
            1,
        );
        tester.expect_total_count("Signin.CookieJar.SignedInCountWithPrimary.SyncConsumer", 0);
    }

    #[test]
    fn try_periodic_report_with_enterprise_primary() {
        let f = Fixture::new();
        f.investigator.initialize();
        f.identity.set_cookie_accounts(&[account("f@bar.com")]);
        f.identity
            .make_primary_account_available("f@bar.com", ConsentLevel::Signin);
        let capabilities = FakeCapabilities {
            is_subject_to_enterprise_features: Tribool::True,
        };
        f.identity
            .update_account_info(f.identity.info_with_capabilities(
                "f@bar.com",
                Some("bar.com"),
                &capabilities,
            ));

        let tester = HistogramTester::new();
        f.investigator.try_periodic_report();
        assert!(!f.investigator.periodic_pending.get());
        tester.expect_unique_sample(
            "Signin.CookieJar.SignedInCountWithPrimary.NoSyncEnterprise",
            1,
        );
        tester.expect_total_count(
            "Signin.CookieJar.SignedInCountWithPrimary.SyncEnterprise",
            0,
        );
    }

    #[test]
    fn try_periodic_report_empty() {
        let f = Fixture::new();
        f.identity.set_freshness_of_accounts_in_gaia_cookie(true);

        let tester = HistogramTester::new();
        f.investigator.try_periodic_report();
        assert!(!f.investigator.periodic_pending.get());
        tester.expect_shared_report(ReportingType::Periodic, None, (0, 0, 0), None);
    }
}
