// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `lens_identity_delegation_helper`, ported from
//! `components/lens/lens_identity_delegation_helper_unittest.cc`.
//!
//! The fixture replaces `IdentityTestEnvironment` and `FakeCookieManager`. The
//! fake identity manager keeps the primary account, the accounts of the cookie
//! jar, their freshness, and the accounts with a persistent auth error. The
//! fake cookie manager keeps the cookies that are set, and returns them from
//! `GetCookieList`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::indexing_slicing)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{TestClock, Time};
use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s1::consent_level::ConsentLevel;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_auth_util::ListedAccount;
use google_apis_gaia_s1::gaia_id::GaiaId;
use net_cookies_s1::canonical_cookie::CanonicalCookie;
use net_cookies_s2::cookie_access_result::CookieAccessResult;
use net_cookies_s2::cookie_constants::{
    CookiePriority, CookieSameSite, CookieSourceScheme, CookieSourceType,
};
use net_cookies_s2::cookie_options::CookieOptions;
use net_disk_cache_s2::cookie_partition_key_collection::CookiePartitionKeyCollection;
use url_parse_s1::GURL;

use crate::lens_identity_delegation_helper::{
    fetch_identity_delegation_headers, CookieAccessResultList, CookieManager,
    CookieWithAccessResult, GenerateSapisidHashCallback, Headers, IdentityManager,
    LensIdentityDelegationAccountErrorReason as Reason,
    LensIdentityDelegationFetchStatus as Status,
};
use crate::lens_request_construction::strip_authorization_header;

const FETCH_HEADERS_STATUS: &str = "Lens.IdentityDelegation.FetchHeadersStatus";
const CHROME_SIGNED_IN_STATUS: &str = "Lens.IdentityDelegation.FetchHeadersStatus.ChromeSignedIn";
const CHROME_SIGNED_OUT_STATUS: &str = "Lens.IdentityDelegation.FetchHeadersStatus.ChromeSignedOut";
const ACCOUNT_ERROR_REASON: &str = "Lens.IdentityDelegation.AccountErrorReason";
const ACCOUNT_ERROR_REASON_FRESH: &str =
    "Lens.IdentityDelegation.AccountErrorReason.CookieJarFresh";
const ACCOUNT_ERROR_REASON_STALE: &str =
    "Lens.IdentityDelegation.AccountErrorReason.CookieJarStale";
const COOKIE_JAR_ACCOUNT_COUNT: &str = "Lens.IdentityDelegation.CookieJarAccountCount";
const COOKIE_JAR_ACCOUNTS_FRESH: &str = "Lens.IdentityDelegation.CookieJarAccountsFresh";
const TIME_TO_FETCH_HEADERS: &str = "Lens.IdentityDelegation.TimeToFetchHeaders";
const TIME_TO_FETCH_COOKIES: &str = "Lens.IdentityDelegation.TimeToFetchCookies";

const ORIGIN: &str = "https://www.google.com";
const FAKE_HASH_HEADER: &str = "SAPISIDHASH 12345_fakehash";

/// `GetFakeGenerator()`: always returns the same hash.
fn fake_generator() -> GenerateSapisidHashCallback {
    Rc::new(|_email, _sapisid, _origin, _time| Some(FAKE_HASH_HEADER.to_owned()))
}

/// A generator that fails: `HashFailed`.
fn failing_generator() -> GenerateSapisidHashCallback {
    Rc::new(|_email, _sapisid, _origin, _time| None)
}

fn hv(items: &[&str]) -> Headers {
    items.iter().map(|item| item.as_bytes().to_vec()).collect()
}

/// `ElementsAre("Origin", origin)`.
fn origin_only(origin: &str) -> Headers {
    hv(&["Origin", origin])
}

#[derive(Default)]
struct FakeCookieManager {
    cookies: RefCell<Vec<CanonicalCookie>>,
}

impl CookieManager for FakeCookieManager {
    fn get_cookie_list(
        &self,
        _url: &GURL,
        _options: CookieOptions,
        _cookie_partition_key_collection: CookiePartitionKeyCollection,
        callback: Box<dyn FnOnce(CookieAccessResultList, CookieAccessResultList)>,
    ) {
        let result: CookieAccessResultList = self
            .cookies
            .borrow()
            .iter()
            .map(|cookie| CookieWithAccessResult {
                cookie: cookie.clone(),
                access_result: CookieAccessResult::default(),
            })
            .collect();
        callback(result, Vec::new());
    }
}

struct FakeIdentityManager {
    primary_account: RefCell<Option<CoreAccountId>>,
    cookie_jar_accounts: RefCell<Vec<ListedAccount>>,
    accounts_fresh: Cell<bool>,
    persistent_errors: RefCell<Vec<CoreAccountId>>,
}

impl IdentityManager for FakeIdentityManager {
    fn has_primary_account(&self, _consent: ConsentLevel) -> bool {
        self.primary_account.borrow().is_some()
    }
    fn get_primary_account_id(&self, _consent: ConsentLevel) -> Option<CoreAccountId> {
        self.primary_account.borrow().clone()
    }
    fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo {
        AccountsInCookieJarInfo::new(
            self.accounts_fresh.get(),
            &self.cookie_jar_accounts.borrow(),
        )
    }
    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool {
        self.persistent_errors.borrow().contains(account_id)
    }
}

fn gaia(value: &str) -> GaiaId {
    GaiaId::new(value.to_owned())
}

/// A cookie jar account, as `gaia::ListedAccount` would be listed.
fn listed(email: &str, gaia_id: &str, valid: bool, signed_out: bool) -> ListedAccount {
    ListedAccount {
        id: CoreAccountId::from_gaia_id(&gaia(gaia_id)),
        email: email.to_owned(),
        gaia_id: gaia(gaia_id),
        raw_email: email.to_owned(),
        valid,
        signed_out,
        ..ListedAccount::default()
    }
}

struct Env {
    cookie_manager: FakeCookieManager,
    identity_manager: FakeIdentityManager,
    metrics: Histograms,
    clock: Rc<TestClock>,
}

impl Env {
    fn new() -> Self {
        Env {
            cookie_manager: FakeCookieManager::default(),
            identity_manager: FakeIdentityManager {
                primary_account: RefCell::new(None),
                cookie_jar_accounts: RefCell::new(Vec::new()),
                // IdentityTestEnvironment marks the accounts of the cookie jar fresh.
                accounts_fresh: Cell::new(true),
                persistent_errors: RefCell::new(Vec::new()),
            },
            metrics: Histograms::default(),
            clock: Rc::new(TestClock::default()),
        }
    }

    /// `MakePrimaryAccountAvailable()` with consent `kSignin`. Returns the
    /// email and the Gaia ID of the account.
    fn make_primary_account_available(&self, email: &str, gaia_id: &str) -> (String, GaiaId) {
        *self.identity_manager.primary_account.borrow_mut() =
            Some(CoreAccountId::from_gaia_id(&gaia(gaia_id)));
        (email.to_owned(), gaia(gaia_id))
    }

    /// `SetCookieAccounts()`: the cookie jar lists these accounts, all valid and
    /// not signed out unless `signed_out` says so.
    fn set_cookie_accounts(&self, accounts: &[(&str, &str, bool)]) {
        let listed_accounts = accounts
            .iter()
            .map(|(email, gaia_id, signed_out)| listed(email, gaia_id, true, *signed_out))
            .collect();
        *self.identity_manager.cookie_jar_accounts.borrow_mut() = listed_accounts;
    }

    /// `SetCookieAccountsWithParams()`: the cookie jar lists these accounts as
    /// they are, also those with an invalid session.
    fn set_cookie_accounts_with_params(&self, accounts: Vec<ListedAccount>) {
        *self.identity_manager.cookie_jar_accounts.borrow_mut() = accounts;
    }

    /// `UpdatePersistentErrorOfRefreshTokenForAccount()`.
    fn update_persistent_error_of_refresh_token(&self, gaia_id: &str) {
        self.identity_manager
            .persistent_errors
            .borrow_mut()
            .push(CoreAccountId::from_gaia_id(&gaia(gaia_id)));
    }

    /// `SetFreshnessOfAccountsInGaiaCookie()`.
    fn set_freshness_of_accounts_in_gaia_cookie(&self, fresh: bool) {
        self.identity_manager.accounts_fresh.set(fresh);
    }

    /// `SetSapisidCookie()`.
    fn set_sapisid_cookie(&self, value: &str) {
        let cookie = CanonicalCookie::create_unsafe_cookie_for_testing(
            "SAPISID",
            value,
            ".google.com",
            "/",
            Time::default(),
            Time::default(),
            Time::default(),
            Time::default(),
            true,
            false,
            CookieSameSite::NoRestriction,
            CookiePriority::Medium,
            CookieSourceType::HTTP,
            None,
            CookieSourceScheme::Unset,
            -1,
        );
        self.cookie_manager.cookies.borrow_mut().push(cookie);
    }

    /// Runs `FetchIdentityDelegationHeaders()` and returns the headers that the
    /// callback got.
    fn fetch_with(
        &self,
        cookie_manager: Option<&dyn CookieManager>,
        identity_manager: Option<&dyn IdentityManager>,
        origin: &str,
        generator: GenerateSapisidHashCallback,
        authuser_index: Option<usize>,
    ) -> Headers {
        let slot: Rc<RefCell<Option<Headers>>> = Rc::new(RefCell::new(None));
        let sink = Rc::clone(&slot);
        fetch_identity_delegation_headers(
            cookie_manager,
            identity_manager,
            origin,
            generator,
            authuser_index,
            Box::new(move |headers| *sink.borrow_mut() = Some(headers)),
            &self.metrics,
            self.clock.clone(),
        );
        let headers = slot.borrow_mut().take();
        headers.expect("the callback ran")
    }

    /// Fetch with the cookie manager and the identity manager of the fixture.
    fn fetch(
        &self,
        origin: &str,
        generator: GenerateSapisidHashCallback,
        authuser_index: Option<usize>,
    ) -> Headers {
        self.fetch_with(
            Some(&self.cookie_manager),
            Some(&self.identity_manager),
            origin,
            generator,
            authuser_index,
        )
    }
}

fn unique_sample(metrics: &Histograms, name: &str, sample: Status) {
    assert_eq!(metrics.samples(name), vec![sample as i64], "{name}");
}

fn unique_sample_value(metrics: &Histograms, name: &str, sample: i64) {
    assert_eq!(metrics.samples(name), vec![sample], "{name}");
}

fn unique_reason(metrics: &Histograms, name: &str, reason: Reason) {
    assert_eq!(metrics.samples(name), vec![reason as i64], "{name}");
}

fn total_count(metrics: &Histograms, name: &str, count: usize) {
    assert_eq!(metrics.total(name), count, "{name}");
}

fn bucket_count(metrics: &Histograms, name: &str, sample: Status, count: usize) {
    assert_eq!(metrics.count(name, sample as i64), count, "{name}");
}

#[test]
fn fetch_identity_delegation_headers_signed_out() {
    let env = Env::new();
    let headers = env.fetch(ORIGIN, fake_generator(), None);

    // Signed out: should only return Origin header.
    assert_eq!(headers, origin_only(ORIGIN));
    unique_sample(&env.metrics, FETCH_HEADERS_STATUS, Status::SignedOut);
    total_count(&env.metrics, TIME_TO_FETCH_HEADERS, 1);
    total_count(
        &env.metrics,
        &format!("{TIME_TO_FETCH_HEADERS}.SignedOut"),
        1,
    );
    total_count(&env.metrics, TIME_TO_FETCH_COOKIES, 0);
}

#[test]
fn fetch_identity_delegation_headers_null_cookie_manager_or_identity_manager() {
    let env = Env::new();
    let headers1 = env.fetch_with(
        None,
        Some(&env.identity_manager),
        ORIGIN,
        fake_generator(),
        None,
    );
    assert_eq!(headers1, origin_only(ORIGIN));

    let headers2 = env.fetch_with(
        Some(&env.cookie_manager),
        None,
        ORIGIN,
        fake_generator(),
        None,
    );
    assert_eq!(headers2, origin_only(ORIGIN));

    bucket_count(
        &env.metrics,
        FETCH_HEADERS_STATUS,
        Status::NoCookieManager,
        1,
    );
    bucket_count(&env.metrics, FETCH_HEADERS_STATUS, Status::SignedOut, 1);
    total_count(&env.metrics, TIME_TO_FETCH_HEADERS, 2);
    total_count(
        &env.metrics,
        &format!("{TIME_TO_FETCH_HEADERS}.NoCookieManager"),
        1,
    );
    total_count(
        &env.metrics,
        &format!("{TIME_TO_FETCH_HEADERS}.SignedOut"),
        1,
    );

    // The sign-in split is recorded only when an IdentityManager exists.
    unique_sample(
        &env.metrics,
        CHROME_SIGNED_OUT_STATUS,
        Status::NoCookieManager,
    );
    total_count(&env.metrics, CHROME_SIGNED_IN_STATUS, 0);
}

#[test]
fn fetch_identity_delegation_headers_origin_canonicalization() {
    let env = Env::new();
    // Pass an origin with trailing slash and path.
    let headers = env.fetch(
        "https://www.google.com/search?q=test/",
        fake_generator(),
        None,
    );
    // Origin should be normalized and canonicalized without trailing slash or
    // path.
    assert_eq!(headers, origin_only(ORIGIN));
}

#[test]
fn fetch_identity_delegation_headers_signed_in_no_cookie() {
    let env = Env::new();
    let (email, gaia_id) = env.make_primary_account_available("user@gmail.com", "gaia_primary");
    // Force update cookie jar accounts in IdentityManager.
    env.set_cookie_accounts(&[(email.as_str(), gaia_id.as_str(), false)]);

    let headers = env.fetch(ORIGIN, fake_generator(), None);
    // Signed in but no cookie: should only return Origin header.
    assert_eq!(headers, origin_only(ORIGIN));
    unique_sample(&env.metrics, FETCH_HEADERS_STATUS, Status::NoSapisidCookie);
    total_count(&env.metrics, TIME_TO_FETCH_HEADERS, 1);
    total_count(
        &env.metrics,
        &format!("{TIME_TO_FETCH_HEADERS}.NoSapisidCookie"),
        1,
    );
    total_count(&env.metrics, TIME_TO_FETCH_COOKIES, 1);
    unique_sample(
        &env.metrics,
        CHROME_SIGNED_IN_STATUS,
        Status::NoSapisidCookie,
    );
    total_count(&env.metrics, CHROME_SIGNED_OUT_STATUS, 0);
}

#[test]
fn fetch_identity_delegation_headers_signed_in_with_cookie() {
    let env = Env::new();
    let (email, gaia_id) = env.make_primary_account_available("user@gmail.com", "gaia_primary");
    env.set_cookie_accounts(&[(email.as_str(), gaia_id.as_str(), false)]);
    env.set_sapisid_cookie("sapisid_value");

    let headers = env.fetch(ORIGIN, fake_generator(), None);
    assert_eq!(headers.len(), 6);
    assert_eq!(headers[0], b"Origin");
    assert_eq!(headers[1], ORIGIN.as_bytes());
    assert_eq!(headers[2], b"Authorization");
    assert_eq!(headers[3], FAKE_HASH_HEADER.as_bytes());
    assert_eq!(headers[4], b"X-Goog-AuthUser");
    assert_eq!(headers[5], b"0"); // Index 0 in cookie jar

    unique_sample(&env.metrics, FETCH_HEADERS_STATUS, Status::Success);
    total_count(&env.metrics, TIME_TO_FETCH_HEADERS, 1);
    total_count(&env.metrics, &format!("{TIME_TO_FETCH_HEADERS}.Success"), 1);
    total_count(&env.metrics, TIME_TO_FETCH_COOKIES, 1);
}

#[test]
fn fetch_identity_delegation_headers_multiple_accounts_primary_matches() {
    let env = Env::new();
    // Primary is user2.
    env.make_primary_account_available("user2@gmail.com", "gaia_id_2");
    // Cookie jar has user1 (index 0) and user2 (index 1).
    env.set_cookie_accounts(&[
        ("user1@gmail.com", "gaia_id_1", false),
        ("user2@gmail.com", "gaia_id_2", false),
    ]);
    env.set_sapisid_cookie("sapisid_value");

    let headers = env.fetch(ORIGIN, fake_generator(), None);
    assert_eq!(headers.len(), 6);
    assert_eq!(headers[4], b"X-Goog-AuthUser");
    assert_eq!(headers[5], b"1"); // user2 is at index 1
}

#[test]
fn fetch_identity_delegation_headers_multiple_accounts_no_primary_match() {
    let env = Env::new();
    // No primary account (web-only sign-in).
    // Cookie jar has user1 (index 0) and user2 (index 1).
    env.set_cookie_accounts(&[
        ("user1@gmail.com", "gaia_id_1", false),
        ("user2@gmail.com", "gaia_id_2", false),
    ]);
    env.set_sapisid_cookie("sapisid_value");

    let headers = env.fetch(ORIGIN, fake_generator(), None);
    // Should fall back to signed-out behavior (Origin header only).
    assert_eq!(headers, origin_only(ORIGIN));
    unique_sample(&env.metrics, FETCH_HEADERS_STATUS, Status::AccountError);
    total_count(&env.metrics, TIME_TO_FETCH_HEADERS, 1);
    total_count(
        &env.metrics,
        &format!("{TIME_TO_FETCH_HEADERS}.AccountError"),
        1,
    );
    // No Chrome primary account is not a cookie jar problem; no reason recorded.
    total_count(&env.metrics, ACCOUNT_ERROR_REASON, 0);
    unique_sample(&env.metrics, CHROME_SIGNED_OUT_STATUS, Status::AccountError);
    unique_sample_value(&env.metrics, COOKIE_JAR_ACCOUNT_COUNT, 2);
}

#[test]
fn fetch_identity_delegation_headers_primary_account_persistent_error() {
    let env = Env::new();
    let (email, gaia_id) = env.make_primary_account_available("user@gmail.com", "gaia_primary");
    env.set_cookie_accounts(&[(email.as_str(), gaia_id.as_str(), false)]);
    env.set_sapisid_cookie("sapisid_value");
    env.update_persistent_error_of_refresh_token("gaia_primary");

    let headers = env.fetch(ORIGIN, fake_generator(), None);
    // Persistent error on primary account: should fall back to signed-out
    // behavior.
    assert_eq!(headers, origin_only(ORIGIN));
    unique_sample(&env.metrics, FETCH_HEADERS_STATUS, Status::AccountError);
    total_count(&env.metrics, TIME_TO_FETCH_HEADERS, 1);
    total_count(
        &env.metrics,
        &format!("{TIME_TO_FETCH_HEADERS}.AccountError"),
        1,
    );
    // Reasons are only recorded when an authuser index is supplied.
    total_count(&env.metrics, ACCOUNT_ERROR_REASON, 0);
    unique_sample(&env.metrics, CHROME_SIGNED_IN_STATUS, Status::AccountError);
}

#[test]
fn fetch_identity_delegation_headers_specific_index_persistent_error() {
    let env = Env::new();
    let (email, gaia_id) = env.make_primary_account_available("user@gmail.com", "gaia_primary");
    env.set_cookie_accounts(&[(email.as_str(), gaia_id.as_str(), false)]);
    env.set_sapisid_cookie("sapisid_value");
    env.update_persistent_error_of_refresh_token("gaia_primary");

    let headers = env.fetch(ORIGIN, fake_generator(), Some(0));
    // Persistent error on candidate account: should fall back to signed-out
    // behavior.
    assert_eq!(headers, origin_only(ORIGIN));
    unique_sample(&env.metrics, FETCH_HEADERS_STATUS, Status::AccountError);
    total_count(&env.metrics, TIME_TO_FETCH_HEADERS, 1);
    total_count(
        &env.metrics,
        &format!("{TIME_TO_FETCH_HEADERS}.AccountError"),
        1,
    );
    unique_reason(
        &env.metrics,
        ACCOUNT_ERROR_REASON,
        Reason::PersistentAuthError,
    );
    unique_reason(
        &env.metrics,
        ACCOUNT_ERROR_REASON_FRESH,
        Reason::PersistentAuthError,
    );
}

#[test]
fn fetch_identity_delegation_headers_specific_index_signed_out_cookie_account() {
    let env = Env::new();
    // Entire cookie jar only has signed-out accounts (zero valid signed-in
    // accounts).
    env.set_cookie_accounts(&[("user1@gmail.com", "gaia_id_1", true)]);
    env.set_sapisid_cookie("sapisid_value");

    let headers = env.fetch(ORIGIN, fake_generator(), Some(0));
    // Signed out account in cookie jar: should fall back to signed-out behavior.
    assert_eq!(headers, origin_only(ORIGIN));
    unique_sample(&env.metrics, FETCH_HEADERS_STATUS, Status::SignedOut);
    total_count(&env.metrics, TIME_TO_FETCH_HEADERS, 1);
    total_count(
        &env.metrics,
        &format!("{TIME_TO_FETCH_HEADERS}.SignedOut"),
        1,
    );
    // No valid signed-in accounts resolves to kSignedOut, not kAccountError.
    total_count(&env.metrics, ACCOUNT_ERROR_REASON, 0);
}

#[test]
fn fetch_identity_delegation_headers_multiple_accounts_specific_index_signed_out() {
    let env = Env::new();
    // Cookie jar has user1 (signed-in at index 0) and user2 (signed-out at index
    // 1).
    env.set_cookie_accounts(&[
        ("user1@gmail.com", "gaia_id_1", false),
        ("user2@gmail.com", "gaia_id_2", true),
    ]);
    env.set_sapisid_cookie("sapisid_value");

    let headers = env.fetch(ORIGIN, fake_generator(), Some(1));
    // Requesting index 1 which is signed out: should fall back to signed-out
    // behavior with kAccountError.
    assert_eq!(headers, origin_only(ORIGIN));
    unique_sample(&env.metrics, FETCH_HEADERS_STATUS, Status::AccountError);
    total_count(&env.metrics, TIME_TO_FETCH_HEADERS, 1);
    total_count(
        &env.metrics,
        &format!("{TIME_TO_FETCH_HEADERS}.AccountError"),
        1,
    );
    unique_reason(
        &env.metrics,
        ACCOUNT_ERROR_REASON,
        Reason::CookieAccountSignedOut,
    );
}

#[test]
fn fetch_identity_delegation_headers_multiple_accounts_specific_index() {
    let env = Env::new();
    env.set_cookie_accounts(&[
        ("user1@gmail.com", "gaia_id_1", false),
        ("user2@gmail.com", "gaia_id_2", false),
    ]);
    env.set_sapisid_cookie("sapisid_value");

    let headers = env.fetch(ORIGIN, fake_generator(), Some(1));
    assert_eq!(headers.len(), 6);
    assert_eq!(headers[4], b"X-Goog-AuthUser");
    assert_eq!(headers[5], b"1");
    unique_sample(&env.metrics, FETCH_HEADERS_STATUS, Status::Success);
    total_count(&env.metrics, TIME_TO_FETCH_HEADERS, 1);
    total_count(&env.metrics, &format!("{TIME_TO_FETCH_HEADERS}.Success"), 1);
    total_count(&env.metrics, TIME_TO_FETCH_COOKIES, 1);
}

#[test]
fn fetch_identity_delegation_headers_hash_failed() {
    let env = Env::new();
    let (email, gaia_id) = env.make_primary_account_available("user@gmail.com", "gaia_primary");
    env.set_cookie_accounts(&[(email.as_str(), gaia_id.as_str(), false)]);
    env.set_sapisid_cookie("sapisid_value");

    let headers = env.fetch(ORIGIN, failing_generator(), None);
    // Failed hash generation: returns origin header and records kHashFailed.
    assert_eq!(headers, origin_only(ORIGIN));
    unique_sample(&env.metrics, FETCH_HEADERS_STATUS, Status::HashFailed);
    total_count(&env.metrics, TIME_TO_FETCH_HEADERS, 1);
    total_count(
        &env.metrics,
        &format!("{TIME_TO_FETCH_HEADERS}.HashFailed"),
        1,
    );
    total_count(&env.metrics, TIME_TO_FETCH_COOKIES, 1);
    unique_sample(&env.metrics, CHROME_SIGNED_IN_STATUS, Status::HashFailed);
}

#[test]
fn fetch_identity_delegation_headers_web_only_sign_in_index0_success() {
    let env = Env::new();
    // No Chrome primary account, but signed in to Google on the web.
    env.set_cookie_accounts(&[("user1@gmail.com", "gaia_id_1", false)]);
    env.set_sapisid_cookie("sapisid_value");

    let headers = env.fetch(ORIGIN, fake_generator(), Some(0));
    assert_eq!(headers.len(), 6);
    assert_eq!(headers[2], b"Authorization");
    assert_eq!(headers[5], b"0");
    unique_sample(&env.metrics, FETCH_HEADERS_STATUS, Status::Success);
    unique_sample(&env.metrics, CHROME_SIGNED_OUT_STATUS, Status::Success);
    total_count(&env.metrics, CHROME_SIGNED_IN_STATUS, 0);
    total_count(&env.metrics, ACCOUNT_ERROR_REASON, 0);
    unique_sample_value(&env.metrics, COOKIE_JAR_ACCOUNT_COUNT, 1);
    unique_sample_value(&env.metrics, COOKIE_JAR_ACCOUNTS_FRESH, 1);
}

#[test]
fn fetch_identity_delegation_headers_chrome_signed_in_records_signed_in_split() {
    let env = Env::new();
    let (email, gaia_id) = env.make_primary_account_available("user@gmail.com", "gaia_primary");
    env.set_cookie_accounts(&[(email.as_str(), gaia_id.as_str(), false)]);
    env.set_sapisid_cookie("sapisid_value");

    let headers = env.fetch(ORIGIN, fake_generator(), Some(0));
    assert_eq!(headers.len(), 6);
    unique_sample(&env.metrics, CHROME_SIGNED_IN_STATUS, Status::Success);
    total_count(&env.metrics, CHROME_SIGNED_OUT_STATUS, 0);
}

#[test]
fn fetch_identity_delegation_headers_no_identity_manager_no_sign_in_split() {
    let env = Env::new();
    let headers = env.fetch_with(
        Some(&env.cookie_manager),
        None,
        ORIGIN,
        fake_generator(),
        Some(0),
    );
    assert_eq!(headers, origin_only(ORIGIN));
    unique_sample(&env.metrics, FETCH_HEADERS_STATUS, Status::SignedOut);
    total_count(&env.metrics, CHROME_SIGNED_IN_STATUS, 0);
    total_count(&env.metrics, CHROME_SIGNED_OUT_STATUS, 0);
    total_count(&env.metrics, COOKIE_JAR_ACCOUNT_COUNT, 0);
}

#[test]
fn fetch_identity_delegation_headers_account_error_reason_invalid_session() {
    let env = Env::new();
    // Account 0 has an invalid session; account 1 is valid.
    env.set_cookie_accounts_with_params(vec![
        listed("user1@gmail.com", "gaia_id_1", false, false),
        listed("user2@gmail.com", "gaia_id_2", true, false),
    ]);
    env.set_sapisid_cookie("sapisid_value");

    let headers = env.fetch(ORIGIN, fake_generator(), Some(0));
    assert_eq!(headers, origin_only(ORIGIN));
    unique_sample(&env.metrics, FETCH_HEADERS_STATUS, Status::AccountError);
    unique_reason(&env.metrics, ACCOUNT_ERROR_REASON, Reason::InvalidSession);
    unique_sample_value(&env.metrics, COOKIE_JAR_ACCOUNT_COUNT, 2);
}

#[test]
fn fetch_identity_delegation_headers_account_error_reason_index_out_of_range() {
    let env = Env::new();
    env.set_cookie_accounts(&[("user1@gmail.com", "gaia_id_1", false)]);
    env.set_sapisid_cookie("sapisid_value");

    let headers = env.fetch(ORIGIN, fake_generator(), Some(2));
    assert_eq!(headers, origin_only(ORIGIN));
    unique_reason(
        &env.metrics,
        ACCOUNT_ERROR_REASON,
        Reason::AuthUserIndexOutOfRange,
    );
}

#[test]
fn fetch_identity_delegation_headers_account_error_reason_stale_cookie_jar_split() {
    let env = Env::new();
    env.set_cookie_accounts(&[("user1@gmail.com", "gaia_id_1", false)]);
    env.set_freshness_of_accounts_in_gaia_cookie(false);
    env.set_sapisid_cookie("sapisid_value");

    let headers = env.fetch(ORIGIN, fake_generator(), Some(2));
    assert_eq!(headers, origin_only(ORIGIN));
    unique_reason(
        &env.metrics,
        ACCOUNT_ERROR_REASON_STALE,
        Reason::AuthUserIndexOutOfRange,
    );
    total_count(&env.metrics, ACCOUNT_ERROR_REASON_FRESH, 0);
    unique_sample_value(&env.metrics, COOKIE_JAR_ACCOUNTS_FRESH, 0);
}

#[test]
fn strip_authorization_header_removes_pairs() {
    let mut headers = hv(&[
        "Origin",
        "https://www.google.com",
        "Authorization",
        FAKE_HASH_HEADER,
        "X-Goog-AuthUser",
        "0",
    ]);
    assert!(strip_authorization_header(&mut headers));
    assert_eq!(
        headers,
        hv(&["Origin", "https://www.google.com", "X-Goog-AuthUser", "0"])
    );

    // Stripping again when Authorization is already absent returns false.
    assert!(!strip_authorization_header(&mut headers));
    assert_eq!(
        headers,
        hv(&["Origin", "https://www.google.com", "X-Goog-AuthUser", "0"])
    );

    // Case-insensitive matching on key only (does not match values).
    let mut lowercase_headers = hv(&[
        "Custom-Header",
        "Authorization",
        "authorization",
        FAKE_HASH_HEADER,
    ]);
    assert!(strip_authorization_header(&mut lowercase_headers));
    assert_eq!(lowercase_headers, hv(&["Custom-Header", "Authorization"]));
}
