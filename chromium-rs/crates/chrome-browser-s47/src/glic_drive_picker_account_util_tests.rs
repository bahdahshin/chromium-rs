// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `glic_drive_picker_account_util`:
//! `glic_drive_picker_account_util_unittest.cc`.
//!
//! The C++ fixture uses `signin::IdentityTestEnvironment`. Here the
//! [`FakeIdentityManager`] keeps the state that the fixture sets up (the primary
//! account, refresh tokens, persistent errors and the cookie jar), and delivers
//! the observer calls that the C++ identity manager would send after each change.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s2::signin_metrics::SourceForRefreshTokenOperation;
use components_signin_s5::account_info::CoreAccountInfo;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_auth_util::ListedAccount;
use google_apis_gaia_s1::gaia_id::GaiaId;
use google_apis_gaia_s1::google_service_auth_error::GoogleServiceAuthError;

use crate::glic_drive_picker_account_util::*;

use DrivePickerAccountError as Error;

/// An account of the fake: the fixture's `AccountInfo`.
#[derive(Clone, Debug)]
struct Account {
    id: CoreAccountId,
    gaia: GaiaId,
    email: String,
}

impl Account {
    fn info(&self) -> CoreAccountInfo {
        CoreAccountInfo {
            account_id: self.id.clone(),
            gaia: self.gaia.clone(),
            email: self.email.clone(),
            is_under_advanced_protection: false,
        }
    }
}

/// The Gaia ID that the fixture gives to an email address.
fn gaia_for(email: &str) -> GaiaId {
    GaiaId::new(format!("gaia-of-{email}"))
}

fn make_account(email: &str) -> Account {
    let gaia = gaia_for(email);
    Account {
        id: CoreAccountId::from_gaia_id(&gaia),
        gaia,
        email: email.to_string(),
    }
}

/// A cookie entry of the fixture: `{email, gaia_id, signed_out}`.
fn listed(email: &str, gaia: &GaiaId, signed_out: bool) -> ListedAccount {
    ListedAccount {
        id: CoreAccountId::from_gaia_id(gaia),
        email: email.to_string(),
        gaia_id: gaia.clone(),
        raw_email: email.to_string(),
        signed_out,
        verified: true,
        ..ListedAccount::default()
    }
}

#[derive(Default)]
struct FakeState {
    primary: Option<Account>,
    refresh_tokens: Vec<CoreAccountId>,
    persistent_errors: Vec<CoreAccountId>,
    cookie_jar: Option<AccountsInCookieJarInfo>,
    list_accounts_pending: bool,
    accounts: Vec<Account>,
}

/// The identity manager of the fixture. It sends the observer calls after the
/// state has changed, with no borrow held.
struct FakeIdentityManager {
    state: RefCell<FakeState>,
    observers: RefCell<Vec<Weak<dyn IdentityManagerObserver>>>,
}

impl FakeIdentityManager {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            state: RefCell::new(FakeState {
                cookie_jar: Some(AccountsInCookieJarInfo::new(false, &[])),
                ..FakeState::default()
            }),
            observers: RefCell::new(Vec::new()),
        })
    }

    /// Calls `notify` on every live observer. The list is taken first, so that an
    /// observer may add or remove observers.
    fn notify(&self, notify: impl Fn(&dyn IdentityManagerObserver)) {
        let live: Vec<Rc<dyn IdentityManagerObserver>> = {
            let mut observers = self.observers.borrow_mut();
            observers.retain(|observer| observer.strong_count() > 0);
            observers.iter().filter_map(Weak::upgrade).collect()
        };
        for observer in live {
            notify(observer.as_ref());
        }
    }

    fn cookie_jar(&self) -> AccountsInCookieJarInfo {
        self.state
            .borrow()
            .cookie_jar
            .clone()
            .unwrap_or_else(|| AccountsInCookieJarInfo::new(false, &[]))
    }

    fn set_cookie_jar(&self, jar: AccountsInCookieJarInfo) {
        self.state.borrow_mut().cookie_jar = Some(jar);
    }

    fn is_list_accounts_pending(&self) -> bool {
        self.state.borrow().list_accounts_pending
    }

    fn clear_responses(&self) {
        self.state.borrow_mut().list_accounts_pending = false;
    }

    /// `MakePrimaryAccountAvailable`: the account is signed in, with a refresh
    /// token, but it is not in the cookie jar yet.
    fn make_primary_account_available(&self, email: &str) -> Account {
        let account = make_account(email);
        {
            let mut state = self.state.borrow_mut();
            state.primary = Some(account.clone());
            state.refresh_tokens.push(account.id.clone());
            state.accounts.push(account.clone());
        }
        self.notify(|observer| observer.on_primary_account_changed());
        account
    }

    /// `MakeAccountAvailable`: an account with a refresh token that is not the
    /// primary account.
    fn make_account_available(&self, email: &str) -> Account {
        let account = make_account(email);
        {
            let mut state = self.state.borrow_mut();
            state.refresh_tokens.push(account.id.clone());
            state.accounts.push(account.clone());
        }
        account
    }

    /// `SetCookieAccounts`: the cookie jar lists `accounts`, and it is fresh.
    fn set_cookie_accounts(&self, accounts: &[(&str, &GaiaId, bool)]) {
        let listed_accounts: Vec<ListedAccount> = accounts
            .iter()
            .map(|(email, gaia, signed_out)| listed(email, gaia, *signed_out))
            .collect();
        self.set_cookie_jar(AccountsInCookieJarInfo::new(true, &listed_accounts));
        self.trigger_cookie_jar_update();
    }

    /// `SetCookieAccounts` with the entries of a `/ListAccounts` response.
    fn set_cookie_jar_from_list_accounts(&self, accounts: &[ListedAccount]) {
        self.set_cookie_jar(AccountsInCookieJarInfo::new(true, accounts));
        self.trigger_cookie_jar_update();
    }

    /// `SetFreshnessOfAccountsInGaiaCookie`.
    fn set_freshness_of_accounts_in_gaia_cookie(&self, fresh: bool) {
        let jar = self.cookie_jar();
        self.set_cookie_jar(AccountsInCookieJarInfo::new(fresh, jar.get_all_accounts()));
    }

    /// `TriggerCookieJarUpdate`: the observers receive the cookie jar.
    fn trigger_cookie_jar_update(&self) {
        let jar = self.cookie_jar();
        self.notify(|observer| {
            observer.on_accounts_in_cookie_updated(&jar, &GoogleServiceAuthError::auth_error_none())
        });
    }

    /// `UpdatePersistentErrorOfRefreshTokenForAccount`.
    fn update_persistent_error_of_refresh_token_for_account(
        &self,
        account: &Account,
        error: &GoogleServiceAuthError,
    ) {
        {
            let mut state = self.state.borrow_mut();
            state.persistent_errors.retain(|id| *id != account.id);
            if error.is_persistent_error() {
                state.persistent_errors.push(account.id.clone());
            }
        }
        let info = account.info();
        self.notify(|observer| {
            observer.on_error_state_of_refresh_token_updated_for_account(
                &info,
                error,
                SourceForRefreshTokenOperation::Unknown,
            )
        });
    }

    /// `RemoveRefreshTokenForAccount`.
    fn remove_refresh_token_for_account(&self, account_id: &CoreAccountId) {
        {
            let mut state = self.state.borrow_mut();
            state.refresh_tokens.retain(|id| id != account_id);
            state.persistent_errors.retain(|id| id != account_id);
        }
        self.notify(|observer| observer.on_refresh_token_removed_for_account(account_id));
    }

    /// `RemoveRefreshTokenForPrimaryAccount`.
    fn remove_refresh_token_for_primary_account(&self) {
        let id = self.state.borrow().primary.as_ref().map(|a| a.id.clone());
        if let Some(id) = id {
            self.remove_refresh_token_for_account(&id);
        }
    }

    /// `ClearPrimaryAccount`.
    fn clear_primary_account(&self) {
        self.state.borrow_mut().primary = None;
        self.notify(|observer| observer.on_primary_account_changed());
    }

    /// `SetCookieDeletedByUser`.
    fn delete_cookies_by_user_action(&self) {
        self.notify(|observer| observer.on_accounts_cookie_deleted_by_user_action());
    }

    /// `ShutdownIdentityManager`: the observers are told before the manager is gone.
    fn shutdown(&self) {
        self.notify(|observer| observer.on_identity_manager_shutdown());
    }
}

impl IdentityManager for FakeIdentityManager {
    fn get_primary_account_info(&self, consent: ConsentLevel) -> CoreAccountInfo {
        let _ = consent;
        match &self.state.borrow().primary {
            Some(account) => account.info(),
            None => CoreAccountInfo {
                account_id: CoreAccountId::default(),
                gaia: GaiaId::default(),
                email: String::new(),
                is_under_advanced_protection: false,
            },
        }
    }

    fn has_account_with_refresh_token(&self, account_id: &CoreAccountId) -> bool {
        self.state.borrow().refresh_tokens.contains(account_id)
    }

    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool {
        self.state.borrow().persistent_errors.contains(account_id)
    }

    fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo {
        let jar = self.cookie_jar();
        if !jar.are_accounts_fresh() {
            // The real call starts a `/ListAccounts` fetch when the jar is stale.
            self.state.borrow_mut().list_accounts_pending = true;
        }
        jar
    }

    fn add_observer(&self, observer: Weak<dyn IdentityManagerObserver>) {
        self.observers.borrow_mut().push(observer);
    }

    fn remove_observer(&self, observer: &Weak<dyn IdentityManagerObserver>) {
        self.observers
            .borrow_mut()
            .retain(|registered| !Weak::ptr_eq(registered, observer));
    }
}

/// The fixture: `GlicDrivePickerAccountUtilTest`.
struct Env {
    identity: Rc<FakeIdentityManager>,
}

impl Env {
    fn new() -> Self {
        Self {
            identity: FakeIdentityManager::new(),
        }
    }

    /// `identity_manager()`, for the checks.
    fn manager(&self) -> Option<&dyn IdentityManager> {
        Some(self.identity.as_ref())
    }

    /// `identity_manager()`, for a watcher.
    fn shared(&self) -> Option<Rc<dyn IdentityManager>> {
        Some(self.identity.clone())
    }

    /// `SignInWithCookie`: the primary account, with the cookie jar listing it.
    fn sign_in_with_cookie(&self, email: &str) -> Account {
        let info = self.identity.make_primary_account_available(email);
        self.identity
            .set_cookie_accounts(&[(email, &info.gaia, false)]);
        info
    }
}

/// The callback of a watcher, which records what it was told.
struct Reported {
    calls: Rc<Cell<u32>>,
    reason: Rc<RefCell<Option<Error>>>,
}

impl Reported {
    fn new() -> Self {
        Self {
            calls: Rc::new(Cell::new(0)),
            reason: Rc::new(RefCell::new(None)),
        }
    }

    fn callback(&self) -> Box<dyn FnOnce(Error)> {
        let calls = Rc::clone(&self.calls);
        let reason = Rc::clone(&self.reason);
        Box::new(move |error| {
            calls.set(calls.get() + 1);
            *reason.borrow_mut() = Some(error);
        })
    }

    fn fired(&self) -> bool {
        self.calls.get() > 0
    }

    fn get(&self) -> Option<Error> {
        *self.reason.borrow()
    }
}

/// `NullIdentityManager`
#[test]
fn null_identity_manager() {
    assert_eq!(
        check_drive_picker_account(None, &GaiaId::new("some-gaia".to_string())),
        Some(Error::ChromeSignInRequired)
    );
}

/// `NoPrimaryAccount`
#[test]
fn no_primary_account() {
    let env = Env::new();
    assert_eq!(
        check_drive_picker_account(env.manager(), &GaiaId::default()),
        Some(Error::ChromeSignInRequired)
    );
    assert_eq!(
        check_drive_picker_account(env.manager(), &GaiaId::new("some-gaia".to_string())),
        Some(Error::ChromeSignInRequired)
    );
}

/// `HealthyPrimaryAccount`
#[test]
fn healthy_primary_account() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    assert_eq!(check_drive_picker_account(env.manager(), &info.gaia), None);
}

/// `AccountMismatch`
#[test]
fn account_mismatch() {
    let env = Env::new();
    env.sign_in_with_cookie("user@gmail.com");
    assert_eq!(
        check_drive_picker_account(env.manager(), &GaiaId::new("other-gaia".to_string())),
        Some(Error::AccountMismatch)
    );
    assert_eq!(
        check_drive_picker_account(env.manager(), &GaiaId::default()),
        Some(Error::AccountMismatch)
    );
}

/// `MissingRefreshToken`
#[test]
fn missing_refresh_token() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    env.identity.remove_refresh_token_for_primary_account();
    assert_eq!(
        check_drive_picker_account(env.manager(), &info.gaia),
        Some(Error::ChromeSignInRequired)
    );
}

/// `RefreshTokenInPersistentError`
#[test]
fn refresh_token_in_persistent_error() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    env.identity.update_persistent_error_of_refresh_token_for_account(
        &info,
        &GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            google_apis_gaia_s1::google_service_auth_error::InvalidGaiaCredentialsReason::CredentialsRejectedByServer,
        ),
    );
    assert_eq!(
        check_drive_picker_account(env.manager(), &info.gaia),
        Some(Error::ChromeSignInRequired)
    );
}

/// `TransientRefreshTokenErrorIsIgnored`
#[test]
fn transient_refresh_token_error_is_ignored() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    let transient_error = GoogleServiceAuthError::from_service_unavailable("unavailable");
    assert!(transient_error.is_transient_error());
    env.identity
        .update_persistent_error_of_refresh_token_for_account(&info, &transient_error);
    assert_eq!(check_drive_picker_account(env.manager(), &info.gaia), None);
}

/// `PrimaryMissingFromFreshCookies`
#[test]
fn primary_missing_from_fresh_cookies() {
    let env = Env::new();
    let info = env
        .identity
        .make_primary_account_available("user@gmail.com");
    env.identity.set_cookie_accounts(&[]);
    assert_eq!(
        check_drive_picker_account(env.manager(), &info.gaia),
        Some(Error::WebSessionSignedOut)
    );
}

/// `PrimarySignedOutInCookies`
#[test]
fn primary_signed_out_in_cookies() {
    let env = Env::new();
    let info = env
        .identity
        .make_primary_account_available("user@gmail.com");
    env.identity
        .set_cookie_accounts(&[("user@gmail.com", &info.gaia, true)]);
    assert_eq!(
        check_drive_picker_account(env.manager(), &info.gaia),
        Some(Error::WebSessionSignedOut)
    );
}

/// `PrimaryInvalidInFreshCookies`
#[test]
fn primary_invalid_in_fresh_cookies() {
    let env = Env::new();
    let info = env
        .identity
        .make_primary_account_available("user@gmail.com");
    env.identity.set_freshness_of_accounts_in_gaia_cookie(false);
    // The `/ListAccounts` response lists the account with `valid = false`.
    env.identity
        .set_cookie_jar_from_list_accounts(&[ListedAccount {
            valid: false,
            signed_out: false,
            ..listed("user@gmail.com", &info.gaia, false)
        }]);

    let cookies = env.identity.cookie_jar();
    assert!(cookies.are_accounts_fresh());
    assert_eq!(
        cookies.get_potentially_invalid_signed_in_accounts().len(),
        1
    );
    assert!(cookies.get_valid_signed_in_accounts().is_empty());

    assert_eq!(
        check_drive_picker_account(env.manager(), &info.gaia),
        Some(Error::WebSessionSignedOut)
    );
}

/// `StaleCookiesAreIgnored`
#[test]
fn stale_cookies_are_ignored() {
    let env = Env::new();
    let info = env
        .identity
        .make_primary_account_available("user@gmail.com");
    env.identity.set_cookie_accounts(&[]);
    env.identity.set_freshness_of_accounts_in_gaia_cookie(false);
    assert_eq!(check_drive_picker_account(env.manager(), &info.gaia), None);
}

/// `WatcherReportsWebSignOut`
#[test]
fn watcher_reports_web_sign_out() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    let reported = Reported::new();
    let _watcher =
        DrivePickerAccountWatcher::new(env.shared(), info.gaia.clone(), reported.callback());
    // Signing out of the web (e.g. from accounts.google.com in a tab) leaves
    // the account in the cookie jar as signed out.
    env.identity
        .set_cookie_accounts(&[("user@gmail.com", &info.gaia, true)]);
    assert_eq!(reported.get(), Some(Error::WebSessionSignedOut));
}

/// `WatcherReportsTokenError`
#[test]
fn watcher_reports_token_error() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    let reported = Reported::new();
    let _watcher =
        DrivePickerAccountWatcher::new(env.shared(), info.gaia.clone(), reported.callback());
    env.identity.update_persistent_error_of_refresh_token_for_account(
        &info,
        &GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            google_apis_gaia_s1::google_service_auth_error::InvalidGaiaCredentialsReason::CredentialsRejectedByServer,
        ),
    );
    assert_eq!(reported.get(), Some(Error::ChromeSignInRequired));
}

/// `WatcherReportsRefreshTokenRemoved`
#[test]
fn watcher_reports_refresh_token_removed() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    let reported = Reported::new();
    let _watcher =
        DrivePickerAccountWatcher::new(env.shared(), info.gaia.clone(), reported.callback());
    env.identity.remove_refresh_token_for_primary_account();
    assert_eq!(reported.get(), Some(Error::ChromeSignInRequired));
}

/// `WatcherReportsCookieDeletedByUser`
#[test]
fn watcher_reports_cookie_deleted_by_user() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    let reported = Reported::new();
    let _watcher =
        DrivePickerAccountWatcher::new(env.shared(), info.gaia.clone(), reported.callback());
    env.identity.delete_cookies_by_user_action();
    assert_eq!(reported.get(), Some(Error::WebSessionSignedOut));
}

/// `WatcherIgnoresFailedCookieFetch`
#[test]
fn watcher_ignores_failed_cookie_fetch() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    let reported = Reported::new();
    let watcher =
        DrivePickerAccountWatcher::new(env.shared(), info.gaia.clone(), reported.callback());
    watcher.on_accounts_in_cookie_updated(
        &AccountsInCookieJarInfo::new(true, &[]),
        &GoogleServiceAuthError::from_service_unavailable("unavailable"),
    );
    assert!(!reported.fired());
}

/// `WatcherReportsPrimaryAccountSwitched`
#[test]
fn watcher_reports_primary_account_switched() {
    let env = Env::new();
    env.sign_in_with_cookie("other@gmail.com");
    let reported = Reported::new();
    let watcher = DrivePickerAccountWatcher::new(
        env.shared(),
        GaiaId::new("initial-gaia".to_string()),
        reported.callback(),
    );
    watcher.on_primary_account_changed();
    assert_eq!(reported.get(), Some(Error::AccountMismatch));
}

/// `WatcherReportsOnlyOnce`
#[test]
fn watcher_reports_only_once() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    let reported = Reported::new();
    let watcher =
        DrivePickerAccountWatcher::new(env.shared(), info.gaia.clone(), reported.callback());
    watcher.on_accounts_cookie_deleted_by_user_action();
    watcher.on_accounts_cookie_deleted_by_user_action();
    assert_eq!(reported.calls.get(), 1);
    assert_eq!(reported.get(), Some(Error::WebSessionSignedOut));
}

/// `WatcherHandlesIdentityManagerShutdown`
#[test]
fn watcher_handles_identity_manager_shutdown() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    let reported = Reported::new();
    let _watcher =
        DrivePickerAccountWatcher::new(env.shared(), info.gaia.clone(), reported.callback());
    env.identity.shutdown();
    env.identity.set_cookie_accounts(&[]);
    assert!(!reported.fired());
}

/// `WatcherReportsPrimaryAccountCleared`. The C++ test is not built for ChromeOS,
/// and this port is Linux.
#[test]
fn watcher_reports_primary_account_cleared() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    let reported = Reported::new();
    let _watcher =
        DrivePickerAccountWatcher::new(env.shared(), info.gaia.clone(), reported.callback());
    env.identity.clear_primary_account();
    assert_eq!(reported.get(), Some(Error::ChromeSignInRequired));
}

/// `WatcherIgnoresUnrelatedCookieChanges`
#[test]
fn watcher_ignores_unrelated_cookie_changes() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    let reported = Reported::new();
    let _watcher =
        DrivePickerAccountWatcher::new(env.shared(), info.gaia.clone(), reported.callback());
    // Adding a secondary web account keeps the primary signed in.
    env.identity.set_cookie_accounts(&[
        ("user@gmail.com", &info.gaia, false),
        (
            "other@gmail.com",
            &GaiaId::new("other-gaia".to_string()),
            false,
        ),
    ]);
    assert!(!reported.fired());
}

/// `WatcherIgnoresTransientPrimaryTokenError`
#[test]
fn watcher_ignores_transient_primary_token_error() {
    let env = Env::new();
    let info = env.sign_in_with_cookie("user@gmail.com");
    let reported = Reported::new();
    let watcher =
        DrivePickerAccountWatcher::new(env.shared(), info.gaia.clone(), reported.callback());
    let transient_error = GoogleServiceAuthError::from_service_unavailable("unavailable");
    assert!(transient_error.is_transient_error());
    env.identity
        .update_persistent_error_of_refresh_token_for_account(&info, &transient_error);
    watcher.on_error_state_of_refresh_token_updated_for_account(
        &info.info(),
        &transient_error,
        SourceForRefreshTokenOperation::Unknown,
    );
    assert!(!reported.fired());
}

/// `WatcherIgnoresSecondaryAccountRefreshTokenError`
#[test]
fn watcher_ignores_secondary_account_refresh_token_error() {
    let env = Env::new();
    let primary = env.sign_in_with_cookie("user@gmail.com");
    let secondary = env.identity.make_account_available("other@gmail.com");
    let reported = Reported::new();
    let _watcher =
        DrivePickerAccountWatcher::new(env.shared(), primary.gaia.clone(), reported.callback());
    env.identity.update_persistent_error_of_refresh_token_for_account(
        &secondary,
        &GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            google_apis_gaia_s1::google_service_auth_error::InvalidGaiaCredentialsReason::CredentialsRejectedByServer,
        ),
    );
    assert!(!reported.fired());
}

/// `WatcherIgnoresSecondaryAccountRefreshTokenRemoved`
#[test]
fn watcher_ignores_secondary_account_refresh_token_removed() {
    let env = Env::new();
    let primary = env.sign_in_with_cookie("user@gmail.com");
    let secondary = env.identity.make_account_available("other@gmail.com");
    let reported = Reported::new();
    let _watcher =
        DrivePickerAccountWatcher::new(env.shared(), primary.gaia.clone(), reported.callback());
    env.identity.remove_refresh_token_for_account(&secondary.id);
    assert!(!reported.fired());
}

/// `WatcherPrimaryAndTokenCallbacksDoNotFetchCookiesWhenStale`. The C++ test
/// turns off `kAvoidAutoTriggerListAccountsOnStale`. The fake never fetches the
/// cookie jar by itself, so there is no such switch here.
#[test]
fn watcher_primary_and_token_callbacks_do_not_fetch_cookies_when_stale() {
    let env = Env::new();
    let primary = env.sign_in_with_cookie("user@gmail.com");
    let secondary = env.identity.make_account_available("other@gmail.com");
    env.identity.set_freshness_of_accounts_in_gaia_cookie(false);
    env.identity.clear_responses();
    assert!(!env.identity.is_list_accounts_pending());

    let reported = Reported::new();
    let watcher =
        DrivePickerAccountWatcher::new(env.shared(), primary.gaia.clone(), reported.callback());

    watcher.on_primary_account_changed();
    env.identity.update_persistent_error_of_refresh_token_for_account(
        &secondary,
        &GoogleServiceAuthError::from_invalid_gaia_credentials_reason(
            google_apis_gaia_s1::google_service_auth_error::InvalidGaiaCredentialsReason::CredentialsRejectedByServer,
        ),
    );
    env.identity.remove_refresh_token_for_account(&secondary.id);

    assert!(!reported.fired());
    assert!(!env.identity.is_list_accounts_pending());

    // Sanity check: querying cookies directly while stale starts a fetch.
    let _ = env.identity.get_accounts_in_cookie_jar();
    assert!(env.identity.is_list_accounts_pending());
}
