// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/lens/lens_identity_delegation_helper.{h,cc}`.
//!
//! Fetches the headers that first-party identity delegation needs. The
//! cookie manager and the identity manager are traits ([`CookieManager`] and
//! [`IdentityManager`]) with exactly the calls that the C++ makes. The
//! histograms go to [`Histograms`], and the clock to [`Clock`].
//!
//! Headers are byte strings, as `std::string` in C++: a header is a
//! `Vec<u8>`, and the list of headers is a `Vec<Vec<u8>>`.

use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use components_signin_s1::accounts_in_cookie_jar_info::AccountsInCookieJarInfo;
use components_signin_s1::consent_level::ConsentLevel;
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::gaia_auth_util::ListedAccount;
use net_cookies_s1::canonical_cookie::CanonicalCookie;
use net_cookies_s2::cookie_access_result::CookieAccessResult;
use net_cookies_s2::cookie_options::CookieOptions;
use net_disk_cache_s2::cookie_partition_key_collection::CookiePartitionKeyCollection;
use url_parse_s1::{gurl, Url, GURL};
use url_s3::origin::Origin;

/// The header names and values of one response, as C++ `std::vector<std::string>`.
pub type Headers = Vec<Vec<u8>>;

/// `base::RepeatingCallback<std::optional<std::string>(email, sapisid_cookie,
/// origin, timestamp)>`. The origin is bytes, as in C++.
pub type GenerateSapisidHashCallback =
    Rc<dyn Fn(&str, &str, &[u8], chromium_base::time::Time) -> Option<String>>;

/// One cookie of a `net::CookieAccessResultList`: the cookie and its access
/// result.
#[derive(Clone, Debug)]
pub struct CookieWithAccessResult {
    pub cookie: CanonicalCookie,
    pub access_result: CookieAccessResult,
}

/// `net::CookieAccessResultList`.
pub type CookieAccessResultList = Vec<CookieWithAccessResult>;

/// `network::mojom::CookieManager`, with the one call this file makes. The
/// callback gets the cookies and the excluded cookies, as in C++, and may run
/// later than the call.
pub trait CookieManager {
    fn get_cookie_list(
        &self,
        url: &GURL,
        options: CookieOptions,
        cookie_partition_key_collection: CookiePartitionKeyCollection,
        callback: Box<dyn FnOnce(CookieAccessResultList, CookieAccessResultList)>,
    );
}

/// The calls that this file makes on `signin::IdentityManager`.
pub trait IdentityManager {
    /// `HasPrimaryAccount(consent)`.
    fn has_primary_account(&self, consent: ConsentLevel) -> bool;
    /// `GetPrimaryAccountInfo(consent)`. `None` stands for an empty
    /// `CoreAccountInfo`: the C++ checks `IsEmpty()` and then uses `account_id`.
    fn get_primary_account_id(&self, consent: ConsentLevel) -> Option<CoreAccountId>;
    /// `GetAccountsInCookieJar()`.
    fn get_accounts_in_cookie_jar(&self) -> AccountsInCookieJarInfo;
    /// `HasAccountWithRefreshTokenInPersistentErrorState(account_id)`.
    fn has_account_with_refresh_token_in_persistent_error_state(
        &self,
        account_id: &CoreAccountId,
    ) -> bool;
}

/// `lens::LensIdentityDelegationFetchStatus`. Its values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LensIdentityDelegationFetchStatus {
    Success = 0,
    SignedOut = 1,
    AccountError = 2,
    NoSapisidCookie = 3,
    HashFailed = 4,
    NoCookieManager = 5,
}

impl LensIdentityDelegationFetchStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::NoCookieManager;
}

/// `lens::LensIdentityDelegationAccountErrorReason`. Its values are persisted
/// to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LensIdentityDelegationAccountErrorReason {
    AuthUserIndexOutOfRange = 0,
    CookieAccountSignedOut = 1,
    InvalidSession = 2,
    PersistentAuthError = 3,
}

impl LensIdentityDelegationAccountErrorReason {
    /// `kMaxValue`.
    pub const MAX_VALUE: Self = Self::PersistentAuthError;
}

const FETCH_HEADERS_STATUS: &str = "Lens.IdentityDelegation.FetchHeadersStatus";
const TIME_TO_FETCH_HEADERS: &str = "Lens.IdentityDelegation.TimeToFetchHeaders";
const TIME_TO_FETCH_COOKIES: &str = "Lens.IdentityDelegation.TimeToFetchCookies";
const ACCOUNT_ERROR_REASON: &str = "Lens.IdentityDelegation.AccountErrorReason";
const COOKIE_JAR_ACCOUNT_COUNT: &str = "Lens.IdentityDelegation.CookieJarAccountCount";
const COOKIE_JAR_ACCOUNTS_FRESH: &str = "Lens.IdentityDelegation.CookieJarAccountsFresh";

/// `base::UmaHistogramTimes`: the duration in milliseconds.
fn record_time(metrics: &Histograms, name: &str, duration: TimeDelta) {
    metrics.record(name, duration.in_millis());
}

/// `RecordFetchHeadersMetrics()`.
fn record_fetch_headers_metrics(
    metrics: &Histograms,
    status: LensIdentityDelegationFetchStatus,
    duration: TimeDelta,
    has_primary_account: Option<bool>,
) {
    let status_value = status as i64;
    metrics.record(FETCH_HEADERS_STATUS, status_value);
    // Split by whether the profile is signed into Chrome. Not recorded when
    // there is no IdentityManager to query.
    if let Some(signed_in) = has_primary_account {
        let suffix = if signed_in {
            "ChromeSignedIn"
        } else {
            "ChromeSignedOut"
        };
        metrics.record(&format!("{FETCH_HEADERS_STATUS}.{suffix}"), status_value);
    }
    record_time(metrics, TIME_TO_FETCH_HEADERS, duration);
    let status_str = match status {
        LensIdentityDelegationFetchStatus::Success => "Success",
        LensIdentityDelegationFetchStatus::SignedOut => "SignedOut",
        LensIdentityDelegationFetchStatus::AccountError => "AccountError",
        LensIdentityDelegationFetchStatus::NoSapisidCookie => "NoSapisidCookie",
        LensIdentityDelegationFetchStatus::HashFailed => "HashFailed",
        LensIdentityDelegationFetchStatus::NoCookieManager => "NoCookieManager",
    };
    record_time(
        metrics,
        &format!("{TIME_TO_FETCH_HEADERS}.{status_str}"),
        duration,
    );
}

/// `RecordAccountErrorReason()`.
fn record_account_error_reason(
    metrics: &Histograms,
    reason: LensIdentityDelegationAccountErrorReason,
    cookie_jar_accounts_fresh: bool,
) {
    metrics.record(ACCOUNT_ERROR_REASON, reason as i64);
    // Split by cookie jar freshness, since reasons like
    // kAuthUserIndexOutOfRange may be caused by stale ListAccounts data.
    let freshness = if cookie_jar_accounts_fresh {
        "CookieJarFresh"
    } else {
        "CookieJarStale"
    };
    metrics.record(
        &format!("{ACCOUNT_ERROR_REASON}.{freshness}"),
        reason as i64,
    );
}

/// `GetCookieJarAccountErrorReason()`: the reason that `account` cannot be used
/// for identity delegation, or `None` if it is usable.
fn get_cookie_jar_account_error_reason(
    identity_manager: &dyn IdentityManager,
    account: &ListedAccount,
) -> Option<LensIdentityDelegationAccountErrorReason> {
    if account.signed_out {
        return Some(LensIdentityDelegationAccountErrorReason::CookieAccountSignedOut);
    }
    if !account.valid {
        return Some(LensIdentityDelegationAccountErrorReason::InvalidSession);
    }
    if identity_manager.has_account_with_refresh_token_in_persistent_error_state(&account.id) {
        return Some(LensIdentityDelegationAccountErrorReason::PersistentAuthError);
    }
    None
}

/// `GetCookie()`: the first cookie of `cookie_list` with the name `name`.
fn get_cookie(cookie_list: &CookieAccessResultList, name: &str) -> Option<CanonicalCookie> {
    cookie_list
        .iter()
        .find(|cookie_with_access_result| cookie_with_access_result.cookie.name() == name)
        .map(|cookie_with_access_result| cookie_with_access_result.cookie.clone())
}

/// Runs `callback` with the headers of the signed-out case: `Origin` only, when
/// `canonical_origin` is not empty. Records the status first, as the C++
/// lambda `return_signed_out_headers` does.
#[allow(clippy::too_many_arguments)]
fn return_signed_out_headers(
    metrics: &Histograms,
    clock: &dyn Clock,
    canonical_origin: &[u8],
    fetch_start_time: TimeTicks,
    has_primary_account: Option<bool>,
    status: LensIdentityDelegationFetchStatus,
    callback: Box<dyn FnOnce(Headers)>,
) {
    record_fetch_headers_metrics(
        metrics,
        status,
        clock.now_ticks() - fetch_start_time,
        has_primary_account,
    );
    let mut headers = Headers::new();
    if !canonical_origin.is_empty() {
        headers.push(b"Origin".to_vec());
        headers.push(canonical_origin.to_vec());
    }
    callback(headers);
}

/// Inputs of `OnCookiesFetched()` that the bound callback keeps.
struct CookiesFetchedContext {
    email: String,
    origin: Vec<u8>,
    account_index: usize,
    has_primary_account: Option<bool>,
    fetch_start_time: TimeTicks,
    cookie_fetch_start_time: TimeTicks,
    generate_sapisid_hash_callback: GenerateSapisidHashCallback,
    callback: Box<dyn FnOnce(Headers)>,
    metrics: Histograms,
    clock: Rc<dyn Clock>,
}

/// `OnCookiesFetched()`: the callback of `CookieManager::GetCookieList`.
fn on_cookies_fetched(context: CookiesFetchedContext, cookie_list: &CookieAccessResultList) {
    let CookiesFetchedContext {
        email,
        origin,
        account_index,
        has_primary_account,
        fetch_start_time,
        cookie_fetch_start_time,
        generate_sapisid_hash_callback,
        callback,
        metrics,
        clock,
    } = context;
    record_time(
        &metrics,
        TIME_TO_FETCH_COOKIES,
        clock.now_ticks() - cookie_fetch_start_time,
    );

    let fetch_duration = clock.now_ticks() - fetch_start_time;

    let sapisid_cookie = get_cookie(cookie_list, "SAPISID");

    let mut headers = Headers::new();
    if !origin.is_empty() {
        headers.push(b"Origin".to_vec());
        headers.push(origin.clone());
    }

    let Some(sapisid_cookie) = sapisid_cookie else {
        // No SAPISID cookie: only the Origin header (signed-out behavior).
        record_fetch_headers_metrics(
            &metrics,
            LensIdentityDelegationFetchStatus::NoSapisidCookie,
            fetch_duration,
            has_primary_account,
        );
        callback(headers);
        return;
    };

    let now = clock.now();
    let auth_header = generate_sapisid_hash_callback(&email, sapisid_cookie.value(), &origin, now);

    if let Some(auth_header) = auth_header {
        headers.push(b"Authorization".to_vec());
        headers.push(auth_header.into_bytes());
        headers.push(b"X-Goog-AuthUser".to_vec());
        headers.push(account_index.to_string().into_bytes());
        record_fetch_headers_metrics(
            &metrics,
            LensIdentityDelegationFetchStatus::Success,
            fetch_duration,
            has_primary_account,
        );
    } else {
        record_fetch_headers_metrics(
            &metrics,
            LensIdentityDelegationFetchStatus::HashFailed,
            fetch_duration,
            has_primary_account,
        );
    }

    callback(headers);
}

/// `lens::FetchIdentityDelegationHeaders()`.
///
/// Validates account health, queries cookies for SAPISID, and builds the
/// `Authorization` and `X-Goog-AuthUser` headers. `origin` is canonicalized
/// with `url::Origin`. A `None` cookie manager or identity manager gives the
/// signed-out result, which is the `Origin` header only.
///
/// If `authuser_index` is given, the account at that index of the cookie jar is
/// used, and the reason for an account error is recorded. Otherwise the
/// primary signed-in account is used, if it is valid and has no persistent
/// error.
///
/// The callback runs when the headers are known. In the C++, the cookie list
/// arrives through a mojo callback, so it may run after this call returns.
#[allow(clippy::too_many_arguments)]
pub fn fetch_identity_delegation_headers(
    cookie_manager: Option<&dyn CookieManager>,
    identity_manager: Option<&dyn IdentityManager>,
    origin: &str,
    generate_sapisid_hash_callback: GenerateSapisidHashCallback,
    authuser_index: Option<usize>,
    callback: Box<dyn FnOnce(Headers)>,
    metrics: &Histograms,
    clock: Rc<dyn Clock>,
) {
    let fetch_start_time = clock.now_ticks();
    let canonical_origin: Vec<u8> = if origin.is_empty() {
        Vec::new()
    } else {
        Origin::create(&Url::default(), &gurl(origin)).serialize()
    };

    // Whether the profile is signed into Chrome. Unknown if there is no
    // IdentityManager.
    let has_primary_account =
        identity_manager.map(|manager| manager.has_primary_account(ConsentLevel::Signin));

    let Some(cookie_manager) = cookie_manager else {
        return_signed_out_headers(
            metrics,
            clock.as_ref(),
            &canonical_origin,
            fetch_start_time,
            has_primary_account,
            LensIdentityDelegationFetchStatus::NoCookieManager,
            callback,
        );
        return;
    };

    let Some(identity_manager) = identity_manager else {
        return_signed_out_headers(
            metrics,
            clock.as_ref(),
            &canonical_origin,
            fetch_start_time,
            has_primary_account,
            LensIdentityDelegationFetchStatus::SignedOut,
            callback,
        );
        return;
    };

    let cookie_jar_info = identity_manager.get_accounts_in_cookie_jar();

    let all_accounts = cookie_jar_info.get_all_accounts();
    let cookie_jar_accounts_fresh = cookie_jar_info.are_accounts_fresh();
    metrics.record(COOKIE_JAR_ACCOUNT_COUNT, all_accounts.len() as i64);
    metrics.record(COOKIE_JAR_ACCOUNTS_FRESH, cookie_jar_accounts_fresh as i64);

    // Find a valid signed-in account.
    if cookie_jar_info.get_valid_signed_in_accounts().is_empty() {
        return_signed_out_headers(
            metrics,
            clock.as_ref(),
            &canonical_origin,
            fetch_start_time,
            has_primary_account,
            LensIdentityDelegationFetchStatus::SignedOut,
            callback,
        );
        return;
    }

    let mut true_authuser_index = 0;
    let mut found_account = false;
    if let Some(index) = authuser_index {
        // Account error reasons are only recorded on this path, which is the
        // one used by all production callers.
        let account_error_reason = match all_accounts.get(index) {
            Some(account) => get_cookie_jar_account_error_reason(identity_manager, account),
            None => Some(LensIdentityDelegationAccountErrorReason::AuthUserIndexOutOfRange),
        };
        if let Some(reason) = account_error_reason {
            record_account_error_reason(metrics, reason, cookie_jar_accounts_fresh);
        } else {
            true_authuser_index = index;
            found_account = true;
        }
    } else if let Some(primary_account_id) =
        identity_manager.get_primary_account_id(ConsentLevel::Signin)
    {
        if !identity_manager
            .has_account_with_refresh_token_in_persistent_error_state(&primary_account_id)
        {
            for (i, account) in all_accounts.iter().enumerate() {
                if account.id == primary_account_id && account.valid && !account.signed_out {
                    true_authuser_index = i;
                    found_account = true;
                    break;
                }
            }
        }
    }

    let selected_account = match all_accounts.get(true_authuser_index) {
        Some(account) if found_account => account,
        _ => {
            return_signed_out_headers(
                metrics,
                clock.as_ref(),
                &canonical_origin,
                fetch_start_time,
                has_primary_account,
                LensIdentityDelegationFetchStatus::AccountError,
                callback,
            );
            return;
        }
    };

    // Fetch cookies for google.com to get SAPISID.
    let google_url = gurl("https://google.com");
    let cookie_fetch_start_time = clock.now_ticks();
    // The SAPISIDHASH must use the email of the selected account: the
    // X-Goog-AuthUser header tells the backend which identity's email verifies
    // the signature against the SAPISID cookie.
    let context = CookiesFetchedContext {
        email: selected_account.raw_email.clone(),
        origin: canonical_origin,
        account_index: true_authuser_index,
        has_primary_account,
        fetch_start_time,
        cookie_fetch_start_time,
        generate_sapisid_hash_callback,
        callback,
        metrics: metrics.clone(),
        clock: Rc::clone(&clock),
    };
    cookie_manager.get_cookie_list(
        &google_url,
        CookieOptions::make_all_inclusive(),
        CookiePartitionKeyCollection::from_optional_key(None),
        Box::new(move |cookie_list, _excluded_cookies| {
            on_cookies_fetched(context, &cookie_list);
        }),
    );
}
