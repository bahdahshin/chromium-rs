// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/restricted_cookie_manager_unittest.cc`, in part.
//!
//! The C++ tests run against `net::CookieMonster`, which no crate has. The
//! [`FakeCookieStore`] below stands in for it: it stores canonical cookies
//! and checks them with the rules of `CookieBaseOps` (the set and the
//! inclusion checks of `net-cookies-s1`). It does not implement change
//! notifications, deletion by predicate or the access semantics of a
//! delegate. The tests that need those are not ported yet.
//!
//! Each test runs for the four parameter sets of the C++ `INSTANTIATE`:
//! role SCRIPT or NETWORK, with and without the devtools override that
//! disables third-party cookies.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::services::network::public::mojom::restricted_cookie_manager::{
    CookieManagerGetOptions, CookieMatchType, RestrictedCookieManagerRole,
};
use chromium_mojom::services::network::public::mojom::storage_access_api::StorageAccessApiStatus;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s4::isolation_info::IsolationInfo;
use net_cookies_s1::canonical_cookie::{CanonicalCookie, CookieList, CookieWithAccessResult};
use net_cookies_s1::cookie_base::CookieBaseOps;
use net_cookies_s1::cookie_util::{self, CookieEnv};
use net_cookies_s2::cookie_access_params::CookieAccessParams;
use net_cookies_s2::cookie_access_result::CookieAccessResult;
use net_cookies_s2::cookie_constants::CookieAccessSemantics;
use net_cookies_s2::cookie_constants::{
    CookiePriority, CookieSameSite, CookieScopeSemantics, CookieSourceScheme, CookieSourceType,
};
use net_cookies_s2::cookie_options::{
    ContextMetadata, ContextType, CookieOptions, SameSiteCookieContext,
};
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_disk_cache_s2::cookie_deletion_info::{CookieDeletionInfo, TimeRange};
use net_disk_cache_s2::cookie_partition_key_collection::CookiePartitionKeyCollection;
use net_disk_cache_s2::cookie_store::CookieChangeDispatcher as StoreDispatcher;
use net_disk_cache_s2::cookie_store::{
    CookieStore, CookieStoreBase, DeleteCallback, DeletePredicate, GetAllCookiesCallback,
    GetCookieListCallback, SetCookieableSchemesCallback, SetCookiesCallback,
};
use net_disk_cache_s3::cookies::cookie_change_dispatcher::{
    CookieChangeDispatcher, CookieChangeInfo, CookieChangeSubscription,
};
use net_url_request_s3::cookie_setting_override::{CookieSettingOverride, CookieSettingOverrides};
use services_network_s8::cookie_settings::CookieSettings;
use third_party_api::icu::Idna;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::restricted_cookie_manager::{BadMessage, RcmCookieStore, RestrictedCookieManager};

/// The cookie store of the fixture, standing in for `net::CookieMonster`.
struct FakeCookieStore {
    base: CookieStoreBase,
    settings: Rc<CookieSettings>,
    cookies: Vec<CanonicalCookie>,
    cookieable_schemes: Vec<String>,
    dispatcher: NoChangeDispatcher,
}

/// A dispatcher without observers. The fake does not report changes, so a
/// subscription is only a token that holds nothing.
struct NoChangeDispatcher;

/// The subscription that [`NoChangeDispatcher`] hands out.
struct NoSubscription;

impl CookieChangeSubscription for NoSubscription {}

impl StoreDispatcher for NoChangeDispatcher {}

impl CookieChangeDispatcher for NoChangeDispatcher {
    fn add_callback_for_cookie(
        &mut self,
        _url: &GURL,
        _name: &str,
        _cookie_partition_key: Option<&CookiePartitionKey>,
        _callback: Rc<dyn Fn(&CookieChangeInfo)>,
    ) -> Box<dyn CookieChangeSubscription> {
        Box::new(NoSubscription)
    }

    fn add_callback_for_url(
        &mut self,
        _url: &GURL,
        _cookie_partition_key: Option<&CookiePartitionKey>,
        _callback: Rc<dyn Fn(&CookieChangeInfo)>,
    ) -> Box<dyn CookieChangeSubscription> {
        Box::new(NoSubscription)
    }

    fn add_callback_for_all_changes(
        &mut self,
        _callback: Rc<dyn Fn(&CookieChangeInfo)>,
    ) -> Box<dyn CookieChangeSubscription> {
        Box::new(NoSubscription)
    }
}

/// IDNA without ICU: no host that is not ASCII can be converted.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// The environment of the cookie checks: the URL functions, no IDNA, the
/// suffix list and the features of `settings`, and no histograms.
fn env_for<'a>(
    settings: &'a CookieSettings,
    deps: &'a Url<'static>,
    idna: &'a NoIdna,
    histograms: &'a Histograms,
    should_record: &'a dyn Fn() -> bool,
) -> CookieEnv<'a, Url<'static>> {
    CookieEnv {
        deps,
        idna,
        suffixes: settings.suffixes(),
        features: settings.features(),
        now: system_now(),
        histograms,
        should_record_subsampled: should_record,
    }
}

/// `base::Time::Now()` with microseconds, as the manager reads it.
fn system_now() -> Time {
    let micros = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_micros())
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(i64::try_from(micros).unwrap_or(i64::MAX))
}

fn never_record() -> bool {
    false
}

/// `CookieParams` of the fake: the store does not track the semantics.
fn unknown_params() -> CookieAccessParams {
    CookieAccessParams {
        access_semantics: CookieAccessSemantics::Unknown,
        scope_semantics: CookieScopeSemantics::Unknown,
        delegate_treats_url_as_trustworthy: false,
    }
}

impl FakeCookieStore {
    fn new(settings: Rc<CookieSettings>) -> Self {
        Self {
            base: CookieStoreBase::default(),
            settings,
            cookies: Vec::new(),
            cookieable_schemes: vec!["http".to_string(), "https".to_string()],
            dispatcher: NoChangeDispatcher,
        }
    }
}

impl CookieStore for FakeCookieStore {
    fn base(&self) -> &CookieStoreBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut CookieStoreBase {
        &mut self.base
    }

    fn set_canonical_cookie_async(
        &mut self,
        cookie: Box<CanonicalCookie>,
        source_url: &GURL,
        options: &CookieOptions,
        callback: SetCookiesCallback,
        cookie_access_result: Option<CookieAccessResult>,
    ) {
        let settings = self.settings.clone();
        let deps = Url::default();
        let idna = NoIdna;
        let histograms = Histograms::default();
        let should_record = never_record;
        let env = env_for(&settings, &deps, &idna, &histograms, &should_record);
        let schemes = self.cookieable_schemes.clone();
        let result = cookie.is_set_permitted_in_context(
            &env,
            source_url,
            options,
            &unknown_params(),
            &schemes,
            cookie_access_result,
        );
        if result.status.is_include() {
            self.cookies
                .retain(|existing| !existing.unique_eq(&env, &cookie));
            self.cookies.push(*cookie);
        }
        callback(result);
    }

    fn set_unsafe_canonical_cookie_for_test_async(
        &mut self,
        cookie: Box<CanonicalCookie>,
        callback: SetCookiesCallback,
    ) {
        self.cookies.push(*cookie);
        callback(CookieAccessResult::default());
    }

    fn get_cookie_list_with_options_async(
        &mut self,
        url: &GURL,
        options: &CookieOptions,
        _cookie_partition_key_collection: &CookiePartitionKeyCollection,
        callback: GetCookieListCallback,
    ) {
        let settings = self.settings.clone();
        let deps = Url::default();
        let idna = NoIdna;
        let histograms = Histograms::default();
        let should_record = never_record;
        let env = env_for(&settings, &deps, &idna, &histograms, &should_record);
        let mut included: Vec<CookieWithAccessResult> = Vec::new();
        let mut excluded: Vec<CookieWithAccessResult> = Vec::new();
        for cookie in &self.cookies {
            let access = cookie.include_for_request_url(&env, url, options, &unknown_params());
            let entry = CookieWithAccessResult {
                cookie: cookie.clone(),
                access_result: access.clone(),
            };
            if access.status.is_include() {
                included.push(entry);
            } else {
                excluded.push(entry);
            }
        }
        // The C++ order: the longest path first, then the earliest creation.
        let order = |a: &CookieWithAccessResult, b: &CookieWithAccessResult| {
            b.cookie
                .path()
                .len()
                .cmp(&a.cookie.path().len())
                .then(a.cookie.creation_date().cmp(&b.cookie.creation_date()))
        };
        included.sort_by(order);
        excluded.sort_by(order);
        callback(&included, &excluded);
    }

    fn get_all_cookies_async(&mut self, callback: GetAllCookiesCallback) {
        let list: CookieList = self.cookies.clone();
        callback(&list);
    }

    fn delete_canonical_cookie_async(
        &mut self,
        cookie: &CanonicalCookie,
        callback: DeleteCallback,
    ) {
        let settings = self.settings.clone();
        let deps = Url::default();
        let idna = NoIdna;
        let histograms = Histograms::default();
        let should_record = never_record;
        let env = env_for(&settings, &deps, &idna, &histograms, &should_record);
        let before = self.cookies.len();
        self.cookies
            .retain(|existing| !existing.unique_eq(&env, cookie));
        callback((before - self.cookies.len()) as u32);
    }

    fn delete_all_created_in_time_range_async(
        &mut self,
        creation_range: &TimeRange,
        callback: DeleteCallback,
    ) {
        let before = self.cookies.len();
        self.cookies
            .retain(|cookie| !creation_range.contains(cookie.creation_date()));
        callback((before - self.cookies.len()) as u32);
    }

    fn delete_all_matching_info_async(
        &mut self,
        _delete_info: CookieDeletionInfo,
        callback: DeleteCallback,
    ) {
        // Not used by the ported tests yet, so nothing is deleted.
        callback(0);
    }

    fn delete_session_cookies_async(&mut self, callback: DeleteCallback) {
        let before = self.cookies.len();
        self.cookies.retain(|cookie| cookie.is_persistent());
        callback((before - self.cookies.len()) as u32);
    }

    fn delete_matching_cookies_async(
        &mut self,
        predicate: DeletePredicate,
        callback: DeleteCallback,
    ) {
        let before = self.cookies.len();
        self.cookies.retain(|cookie| !predicate(cookie));
        callback((before - self.cookies.len()) as u32);
    }

    fn flush_store(&mut self, callback: Box<dyn FnOnce()>) {
        callback();
    }

    fn get_change_dispatcher(&mut self) -> &mut dyn StoreDispatcher {
        &mut self.dispatcher
    }

    fn set_cookieable_schemes(
        &mut self,
        schemes: Vec<String>,
        callback: SetCookieableSchemesCallback,
    ) {
        self.cookieable_schemes = schemes;
        callback(true);
    }
}

impl RcmCookieStore for FakeCookieStore {
    fn change_dispatcher(&mut self) -> &mut dyn CookieChangeDispatcher {
        &mut self.dispatcher
    }
}

/// The URL of the cookies of the tests (`kDefaultUrl`).
fn default_url() -> GURL {
    gurl("https://example.com/")
}

/// `kDefaultUrlWithPath`.
fn default_url_with_path() -> GURL {
    gurl("https://example.com/test/")
}

/// `kOtherUrlWithPath`.
fn other_url_with_path() -> GURL {
    gurl("https://notexample.com/test/")
}

/// `kDefaultOrigin`.
fn default_origin() -> Origin {
    Origin::create(&Url::default(), &default_url())
}

/// `kDefaultSiteForCookies`.
fn default_site_for_cookies(settings: &CookieSettings) -> SiteForCookies {
    SiteForCookies::from_url(&Url::default(), settings.suffixes(), &default_url())
}

/// `kDefaultIsolationInfo`.
fn default_isolation_info(settings: &CookieSettings) -> IsolationInfo {
    IsolationInfo::create_for_internal_request(
        &Url::default(),
        settings.suffixes(),
        &default_origin(),
    )
}

/// `GetAllCookiesOptions()`: every cookie, by the name prefix "".
fn get_all_cookies_options() -> CookieManagerGetOptions {
    CookieManagerGetOptions {
        name: String::new(),
        match_type: CookieMatchType::STARTS_WITH,
    }
}

/// The four parameter sets of the C++ `INSTANTIATE_TEST_SUITE_P`.
fn parameter_sets() -> Vec<(RestrictedCookieManagerRole, CookieSettingOverrides)> {
    let none = CookieSettingOverrides::default();
    let disabled =
        CookieSettingOverrides::from([CookieSettingOverride::ForceDisableThirdPartyCookies]);
    vec![
        (RestrictedCookieManagerRole::SCRIPT, none.clone()),
        (RestrictedCookieManagerRole::SCRIPT, disabled.clone()),
        (RestrictedCookieManagerRole::NETWORK, none),
        (RestrictedCookieManagerRole::NETWORK, disabled),
    ]
}

/// The fixture of `RestrictedCookieManagerTest`: the store, the settings and
/// the manager that is bound to the default origin and isolation info.
struct Fixture {
    settings: Rc<CookieSettings>,
    store: Rc<RefCell<FakeCookieStore>>,
    role: RestrictedCookieManagerRole,
    service: RestrictedCookieManager,
}

impl Fixture {
    fn new(role: RestrictedCookieManagerRole, devtools_overrides: CookieSettingOverrides) -> Self {
        let settings = Rc::new(CookieSettings::with_features(
            FeatureList::default(),
            Rc::new(RuleList::default()),
        ));
        let store = Rc::new(RefCell::new(FakeCookieStore::new(settings.clone())));
        let service = Self::make_service(
            role,
            &store,
            &settings,
            &default_isolation_info(&settings),
            devtools_overrides,
            false,
            true,
        );
        Self {
            settings,
            store,
            role,
            service,
        }
    }

    fn make_service(
        role: RestrictedCookieManagerRole,
        store: &Rc<RefCell<FakeCookieStore>>,
        settings: &Rc<CookieSettings>,
        isolation_info: &IsolationInfo,
        devtools_overrides: CookieSettingOverrides,
        prefer_bound_cookie_context: bool,
        is_storage_access_potentially_allowed: bool,
    ) -> RestrictedCookieManager {
        let store_dyn: Rc<RefCell<dyn RcmCookieStore>> = store.clone();
        RestrictedCookieManager::new(
            role,
            store_dyn,
            settings.clone(),
            default_origin(),
            isolation_info.clone(),
            CookieSettingOverrides::default(),
            devtools_overrides,
            prefer_bound_cookie_context,
            is_storage_access_potentially_allowed,
            None,
            None,
        )
    }

    /// `SetCanonicalCookie` of the fixture: stores `cookie` in the store with
    /// the source scheme, and returns whether the store included it.
    fn set_canonical_cookie(
        &self,
        cookie: &CanonicalCookie,
        source_scheme: &str,
        can_modify_httponly: bool,
    ) -> bool {
        let mut options = CookieOptions::default();
        if can_modify_httponly {
            options.exclude_httponly = false;
        }
        options.same_site_cookie_context = cookie_options_cross_site();
        let source = cookie_util::simulated_cookie_source(cookie, source_scheme);
        let outcome = Rc::new(RefCell::new(None));
        let sink = outcome.clone();
        self.store.borrow_mut().set_canonical_cookie_async(
            Box::new(cookie.clone()),
            &source,
            &options,
            Box::new(move |result| {
                *sink.borrow_mut() = Some(result.status.is_include());
            }),
            None,
        );
        let included = outcome.borrow().unwrap_or(false);
        included
    }

    /// `SetSessionCookie`: a secure, non-httponly cookie with SameSite=None.
    fn set_session_cookie(&self, name: &str, value: &str, domain: &str, path: &str) {
        assert!(self.set_session_cookie_with_secure(name, value, domain, path, true));
    }

    fn set_session_cookie_with_secure(
        &self,
        name: &str,
        value: &str,
        domain: &str,
        path: &str,
        secure: bool,
    ) -> bool {
        let cookie = create_unsafe_cookie(name, value, domain, path, secure, false);
        self.set_canonical_cookie(&cookie, "https", true)
    }

    /// `SetHttpOnlySessionCookie`.
    fn set_http_only_session_cookie(&self, name: &str, value: &str, domain: &str, path: &str) {
        let cookie = create_unsafe_cookie(name, value, domain, path, true, true);
        assert!(self.set_canonical_cookie(&cookie, "https", true));
    }

    /// `GetAllForUrl` of `RestrictedCookieManagerSync`: the cookies, without
    /// their access results.
    fn get_all_for_url(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: &Origin,
        options: CookieManagerGetOptions,
    ) -> Vec<CanonicalCookie> {
        let outcome: Rc<RefCell<Option<Vec<CookieWithAccessResult>>>> = Rc::new(RefCell::new(None));
        let sink = outcome.clone();
        self.service.get_all_for_url(
            url,
            site_for_cookies,
            top_frame_origin,
            StorageAccessApiStatus::kNone,
            options,
            // The C++ sync helper passes its defaults: neither the devtools
            // overrides nor a forced third-party setting apply to the call.
            false,
            false,
            false,
            Box::new(move |cookies| {
                *sink.borrow_mut() = Some(cookies);
            }),
        );
        let list = outcome.borrow_mut().take().unwrap_or_default();
        cookie_util::strip_access_results(&list)
    }

    /// `GetAllForUrl` with the default URL, site and origin.
    fn get_all_for_default_url(&self, options: CookieManagerGetOptions) -> Vec<CanonicalCookie> {
        self.get_all_for_url(
            &default_url_with_path(),
            &default_site_for_cookies(&self.settings),
            &default_origin(),
            options,
        )
    }

    /// The bad messages that the manager reported so far.
    fn bad_messages(&self) -> Vec<BadMessage> {
        self.service.take_bad_messages()
    }
}

/// `CookieOptions::SameSiteCookieContext(CROSS_SITE, CROSS_SITE)`, the default
/// of the C++ fixture for stored cookies.
fn cookie_options_cross_site() -> SameSiteCookieContext {
    SameSiteCookieContext::new(
        ContextType::CrossSite,
        ContextType::CrossSite,
        ContextMetadata::default(),
        ContextMetadata::default(),
    )
}

/// `CanonicalCookie::CreateUnsafeCookieForTesting` with the arguments of the
/// fixture's `SetSessionCookie`.
fn create_unsafe_cookie(
    name: &str,
    value: &str,
    domain: &str,
    path: &str,
    secure: bool,
    httponly: bool,
) -> CanonicalCookie {
    CanonicalCookie::create_unsafe_cookie_for_testing(
        name,
        value,
        domain,
        path,
        Time::default(),
        Time::default(),
        Time::default(),
        Time::default(),
        secure,
        httponly,
        CookieSameSite::NoRestriction,
        CookiePriority::Medium,
        CookieSourceType::Other,
        None::<CookiePartitionKey>,
        CookieSourceScheme::Secure,
        443,
    )
}

/// `MatchesCookieNameValue`: the name and the value of a cookie.
fn name_value(cookie: &CanonicalCookie) -> (String, String) {
    (cookie.name().to_string(), cookie.value().to_string())
}

fn names_and_values(cookies: &[CanonicalCookie]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = cookies.iter().map(name_value).collect();
    out.sort();
    out
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = list
        .iter()
        .map(|(n, v)| (n.to_string(), v.to_string()))
        .collect();
    out.sort();
    out
}

/// `EXPECT_EQ` over the cookies of a `GetAllForUrl` call, as
/// `UnorderedElementsAre` compares them.
fn assert_cookies(cookies: &[CanonicalCookie], expected: &[(&str, &str)]) {
    assert_eq!(names_and_values(cookies), pairs(expected));
}

fn name_options(name: &str, match_type: CookieMatchType) -> CookieManagerGetOptions {
    CookieManagerGetOptions {
        name: name.to_string(),
        match_type,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::restricted_cookie_manager::CookieMatchType::{
        EQUALS as Equals, STARTS_WITH as StartsWith,
    };

    /// Runs `body` for each parameter set of the C++ test instantiation.
    fn for_each_parameter_set(body: impl Fn(&Fixture)) {
        for (role, overrides) in parameter_sets() {
            let fixture = Fixture::new(role, overrides);
            body(&fixture);
        }
    }

    #[test]
    fn get_all_for_url_empty_filter() {
        // GetAllForUrlEmptyFilter: an empty EQUALS name matches nothing.
        for_each_parameter_set(|f| {
            f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
            let cookies = f.get_all_for_default_url(name_options("", Equals));
            assert!(cookies.is_empty());
        });
    }

    #[test]
    fn get_all_for_url_equals_match() {
        // GetAllForUrlEqualsMatch.
        for_each_parameter_set(|f| {
            f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
            f.set_session_cookie("cookie-name-2", "cookie-value-2", "example.com", "/");
            let cookies = f.get_all_for_default_url(name_options("cookie-name", Equals));
            assert_cookies(&cookies, &[("cookie-name", "cookie-value")]);
        });
    }

    #[test]
    fn get_all_for_url_starts_with_match() {
        // GetAllForUrlStartsWithMatch.
        for_each_parameter_set(|f| {
            f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
            f.set_session_cookie("cookie-name-2", "cookie-value-2", "example.com", "/");
            f.set_session_cookie("cookie-name-2b", "cookie-value-2b", "example.com", "/");
            f.set_session_cookie("cookie-name-3b", "cookie-value-3b", "example.com", "/");
            let cookies = f.get_all_for_default_url(name_options("cookie-name-2", StartsWith));
            assert_cookies(
                &cookies,
                &[
                    ("cookie-name-2", "cookie-value-2"),
                    ("cookie-name-2b", "cookie-value-2b"),
                ],
            );
        });
    }

    #[test]
    fn get_all_for_url_http_only() {
        // GetAllForUrlHttpOnly: a script does not see httponly cookies.
        for_each_parameter_set(|f| {
            f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
            f.set_http_only_session_cookie(
                "cookie-name-http",
                "cookie-value-2",
                "example.com",
                "/",
            );
            let cookies = f.get_all_for_default_url(name_options("cookie-name", StartsWith));
            if f.role == RestrictedCookieManagerRole::SCRIPT {
                assert_cookies(&cookies, &[("cookie-name", "cookie-value")]);
            } else {
                assert_cookies(
                    &cookies,
                    &[
                        ("cookie-name", "cookie-value"),
                        ("cookie-name-http", "cookie-value-2"),
                    ],
                );
            }
        });
    }

    #[test]
    fn get_all_for_url_from_wrong_origin() {
        // GetAllForUrlFromWrongOrigin: a URL of another origin is a bad message.
        for_each_parameter_set(|f| {
            f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
            f.set_session_cookie(
                "other-cookie-name",
                "other-cookie-value",
                "notexample.com",
                "/",
            );
            let cookies = f.get_all_for_url(
                &other_url_with_path(),
                &default_site_for_cookies(&f.settings),
                &default_origin(),
                get_all_cookies_options(),
            );
            assert!(cookies.is_empty());
            let bad = f.bad_messages();
            assert_eq!(bad.len(), 1);
            assert_eq!(bad[0].reason, "Incorrect url origin");
        });
    }

    #[test]
    fn get_all_for_url_from_opaque_origin() {
        // GetAllForUrlFromOpaqueOrigin.
        for_each_parameter_set(|f| {
            f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
            f.service.override_origin_for_testing(Origin::default());
            let cookies = f.get_all_for_default_url(get_all_cookies_options());
            assert!(cookies.is_empty());
            let bad = f.bad_messages();
            assert_eq!(bad.len(), 1);
            assert_eq!(bad[0].reason, "Access is denied in this context");
        });
    }
    #[test]
    fn get_all_for_url_from_mismatching_isolation_info_frame_origin() {
        // GetAllForUrlFromMismatchingIsolationInfoFrameOrigin: the origin of the
        // manager is another one than the frame origin of its isolation info.
        for_each_parameter_set(|f| {
            let other_origin = Origin::create(&Url::default(), &gurl("https://notexample.com/"));
            f.service.override_origin_for_testing(other_origin);
            f.service
                .override_isolation_info_for_testing(default_isolation_info(&f.settings));
            f.set_session_cookie("new-name", "new-value", "notexample.com", "/");

            // A call from the origin of the isolation info's frame is a bad message.
            let cookies = f.get_all_for_url(
                &default_url(),
                &default_site_for_cookies(&f.settings),
                &default_origin(),
                name_options("new-name", Equals),
            );
            assert!(cookies.is_empty());
            let bad = f.bad_messages();
            assert_eq!(bad.len(), 1);
            assert_eq!(bad[0].reason, "Incorrect url origin");

            // The origin the manager is bound to works.
            let cookies = f.get_all_for_url(
                &gurl("https://notexample.com/"),
                &default_site_for_cookies(&f.settings),
                &default_origin(),
                name_options("new-name", Equals),
            );
            assert_cookies(&cookies, &[("new-name", "new-value")]);
        });
    }
}
