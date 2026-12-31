// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/restricted_cookie_manager_unittest.cc`, in part.
//!
//! The C++ tests run against `net::CookieMonster`, which no crate has. The
//! [`FakeCookieStore`] below stands in for it: it stores canonical cookies,
//! checks them with the rules of `CookieBaseOps`, and reports changes through
//! the dispatcher of `net-cert-s6`, which is the C++ `CookieMonsterChangeDispatcher`.
//!
//! Each test runs for the four parameter sets of the C++ `INSTANTIATE`:
//! role SCRIPT or NETWORK, with and without the devtools override that
//! disables third-party cookies.
//!
//! The cookie settings of the C++ fixture are changed by the tests. The
//! manager takes them as an `Rc`, so the fixture records each change as a
//! closure and builds the settings again, and then the manager and the store
//! again. The cookies stay in the store, and the overrides of the manager are
//! replayed on the new manager.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use chromium_base::value::Value;
use chromium_mojom::bindings::PendingReceiver;
use chromium_mojom::components::content_settings::core::common::content_settings_enums::ProviderType;
use chromium_mojom::components::content_settings::core::common::content_settings_types::ContentSettingsType;
use chromium_mojom::services::network::public::mojom::cookie_access_observer::{
    CookieAccessDetails, CookieAccessDetails_Type, CookieAccessObserver,
};
use chromium_mojom::services::network::public::mojom::cookie_manager::{
    CookieChangeInfo as CookieChangeInfoMojom, CookieChangeListener, CookieOrLine,
    CookiePriority as CookiePriority_mojom, CookieSameSite as CookieSameSite_mojom,
};
use chromium_mojom::services::network::public::mojom::restricted_cookie_manager::{
    CookieManagerGetOptions, CookieMatchType, RestrictedCanonicalCookieParams,
    RestrictedCookieManagerRole, RestrictedCookiePartition,
};
use chromium_mojom::services::network::public::mojom::storage_access_api::StorageAccessApiStatus;
use components_bookmarks_s1::content_settings_metadata::RuleMetaData;
use components_content_settings_s1::content_settings::{
    ContentSetting, ContentSettingPatternSource,
};
use components_content_settings_s1::content_settings_pattern::ContentSettingsPattern;
use net_base_s1::registry_controlled_domain::{
    get_domain_and_registry_for_host, get_domain_and_registry_for_url, PrivateRegistryFilter,
    RuleList, SuffixSet,
};
use net_base_s2::network_isolation_partition::NetworkIsolationPartition;
use net_base_s4::isolation_info::{IsolationInfo, RequestType};
use net_cert_s6::cookie_monster_change_dispatcher::{
    CookieMonsterChangeDispatcher, DispatchContext,
};
use net_cookies_s1::canonical_cookie::{CanonicalCookie, CookieList, CookieWithAccessResult};
use net_cookies_s1::cookie_base::CookieBaseOps;
use net_cookies_s1::cookie_util::{self, CookieEnv};
use net_cookies_s2::cookie_access_params::CookieAccessParams;
use net_cookies_s2::cookie_access_result::CookieAccessResult;
use net_cookies_s2::cookie_constants::CookieAccessSemantics;
use net_cookies_s2::cookie_constants::{
    CookieEffectiveSameSite, CookiePriority, CookieSameSite, CookieScopeSemantics,
    CookieSourceScheme, CookieSourceType,
};
use net_cookies_s2::cookie_inclusion_status::{ExclusionReason, WarningReason};
use net_cookies_s2::cookie_options::{
    ContextMetadata, ContextType, CookieOptions, SameSiteCookieContext,
};
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_disk_cache_s2::cookie_access_delegate::CookieAccessDelegate;
use net_disk_cache_s2::cookie_deletion_info::{CookieDeletionInfo, TimeRange};
use net_disk_cache_s2::cookie_partition_key_collection::CookiePartitionKeyCollection;
use net_disk_cache_s2::cookie_store::CookieChangeDispatcher as StoreDispatcher;
use net_disk_cache_s2::cookie_store::{
    CookieStore, CookieStoreBase, DeleteCallback, DeletePredicate, GetAllCookiesCallback,
    GetCookieListCallback, SetCookieableSchemesCallback, SetCookiesCallback,
};
use net_disk_cache_s3::cookies::cookie_change_dispatcher::{
    CookieChangeCause, CookieChangeDispatcher, CookieChangeInfo, CookieChangeSubscription,
};
use net_url_request_s3::cookie_setting_override::{CookieSettingOverride, CookieSettingOverrides};
use services_network_s8::cookie_settings::CookieSettings;
use std::collections::HashMap;
use third_party_api::icu::Idna;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::restricted_cookie_manager::{RcmCookieStore, RestrictedCookieManager};

/// The settings that the fixture shares with its cookie store. The store and
/// the manager each hold the settings that are current, and the fixture
/// replaces them when a test changes the settings.
type SharedSettings = Rc<RefCell<Rc<CookieSettings>>>;

/// A change to the cookie settings, applied to a new settings object.
type SettingsOp = Rc<dyn Fn(&mut CookieSettings)>;

/// A change to the manager, replayed when the manager is built again.
#[derive(Clone)]
enum ServiceOp {
    Origin(Origin),
    Isolation(IsolationInfo),
    /// A change listener that the test added; it keeps its received changes.
    Listener {
        url: GURL,
        site_for_cookies: SiteForCookies,
        top_frame_origin: Origin,
        storage_access_api_status: StorageAccessApiStatus,
        listener: Rc<RecordingListener>,
    },
}

/// The listener of the C++ `TestCookieChangeListener`: it stores the changes
/// that the manager sends to it.
#[derive(Default)]
pub(crate) struct RecordingListener {
    pub(crate) changes: RefCell<Vec<CookieChangeInfoMojom>>,
}

impl CookieChangeListener for RecordingListener {
    fn on_cookie_change(&self, change: CookieChangeInfoMojom) {
        self.changes.borrow_mut().push(change);
    }
}

/// The cookie store of the fixture, standing in for `net::CookieMonster`.
pub(crate) struct FakeCookieStore {
    base: CookieStoreBase,
    settings: SharedSettings,
    cookies: Vec<CanonicalCookie>,
    cookieable_schemes: Vec<String>,
    dispatcher: StoreChangeDispatcher,
}

/// The change dispatcher of the store: the C++ `CookieMonsterChangeDispatcher`
/// behind the two traits that the store and the manager use.
struct StoreChangeDispatcher {
    inner: CookieMonsterChangeDispatcher,
}

impl StoreDispatcher for StoreChangeDispatcher {}

impl CookieChangeDispatcher for StoreChangeDispatcher {
    fn add_callback_for_cookie(
        &mut self,
        url: &GURL,
        name: &str,
        cookie_partition_key: Option<&CookiePartitionKey>,
        callback: Rc<dyn Fn(&CookieChangeInfo)>,
    ) -> Box<dyn CookieChangeSubscription> {
        self.inner
            .add_callback_for_cookie(url, name, cookie_partition_key, callback)
    }

    fn add_callback_for_url(
        &mut self,
        url: &GURL,
        cookie_partition_key: Option<&CookiePartitionKey>,
        callback: Rc<dyn Fn(&CookieChangeInfo)>,
    ) -> Box<dyn CookieChangeSubscription> {
        self.inner
            .add_callback_for_url(url, cookie_partition_key, callback)
    }

    fn add_callback_for_all_changes(
        &mut self,
        callback: Rc<dyn Fn(&CookieChangeInfo)>,
    ) -> Box<dyn CookieChangeSubscription> {
        self.inner.add_callback_for_all_changes(callback)
    }
}

/// The services of the dispatcher that the C++ cookie monster gives it: the
/// domain keys and the inclusion check of a changed cookie.
struct DispatchCtx {
    settings: SharedSettings,
}

impl DispatchContext for DispatchCtx {
    fn domain_key_for_domain(&self, domain: &str) -> String {
        let settings = self.settings.borrow().clone();
        get_domain_and_registry_for_host(
            &NoIdna,
            settings.suffixes(),
            domain,
            PrivateRegistryFilter::IncludePrivateRegistries,
        )
    }

    fn domain_key_for_url(&self, url: &GURL) -> String {
        let settings = self.settings.borrow().clone();
        get_domain_and_registry_for_url(
            &Url::default(),
            settings.suffixes(),
            url,
            PrivateRegistryFilter::IncludePrivateRegistries,
        )
    }

    fn cookie_access_delegate(
        &self,
    ) -> Option<&dyn net_disk_cache_s2::cookie_access_delegate::CookieAccessDelegate> {
        None
    }

    fn includes_for_request_url(
        &self,
        change: &CookieChangeInfo,
        url: &GURL,
        delegate_treats_url_as_trustworthy: bool,
    ) -> bool {
        let settings = self.settings.borrow().clone();
        let deps = Url::default();
        let histograms = Histograms::default();
        let never = never_record;
        let env = CookieEnv {
            deps: &deps,
            idna: &NoIdna,
            suffixes: settings.suffixes(),
            features: settings.features(),
            now: system_now(),
            histograms: &histograms,
            should_record_subsampled: &never,
        };
        let params = CookieAccessParams {
            access_semantics: change.access_result.access_semantics,
            scope_semantics: change.access_result.scope_semantics,
            delegate_treats_url_as_trustworthy,
        };
        change
            .cookie
            .include_for_request_url(&env, url, &CookieOptions::make_all_inclusive(), &params)
            .status
            .is_include()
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
/// The access params of the C++ `TestCookieAccessDelegate`: the semantics of a
/// domain are the expectation set for it, and unknown otherwise. With no
/// expectations, this is the same as having no delegate.
#[derive(Default)]
pub(crate) struct TestAccessDelegate {
    semantics: HashMap<String, CookieAccessSemantics>,
}

impl TestAccessDelegate {
    /// `SetExpectationForCookieDomain`.
    pub(crate) fn expect_domain(mut self, domain: &str, semantics: CookieAccessSemantics) -> Self {
        self.semantics.insert(domain.to_string(), semantics);
        self
    }
}

impl CookieAccessDelegate for TestAccessDelegate {
    fn get_access_semantics(&self, cookie: &CanonicalCookie) -> CookieAccessSemantics {
        self.semantics
            .get(cookie.domain())
            .copied()
            .unwrap_or(CookieAccessSemantics::Unknown)
    }

    fn get_scope_semantics(&self, _domain: &str) -> CookieScopeSemantics {
        CookieScopeSemantics::Unknown
    }

    fn should_ignore_same_site_restrictions(
        &self,
        _url: &GURL,
        _site_for_cookies: &SiteForCookies,
        _top_frame_origin: &Origin,
    ) -> bool {
        false
    }
}

fn unknown_params() -> CookieAccessParams {
    CookieAccessParams {
        access_semantics: CookieAccessSemantics::Unknown,
        scope_semantics: CookieScopeSemantics::Unknown,
        delegate_treats_url_as_trustworthy: false,
    }
}

impl FakeCookieStore {
    fn new(settings: SharedSettings) -> Self {
        let dispatch_ctx: Rc<dyn DispatchContext> = Rc::new(DispatchCtx {
            settings: settings.clone(),
        });
        Self {
            base: CookieStoreBase::default(),
            settings,
            cookies: Vec::new(),
            cookieable_schemes: vec!["http".to_string(), "https".to_string()],
            dispatcher: StoreChangeDispatcher {
                inner: CookieMonsterChangeDispatcher::new(dispatch_ctx),
            },
        }
    }

    fn current_settings(&self) -> Rc<CookieSettings> {
        self.settings.borrow().clone()
    }

    /// The access params of `cookie` at `url`: from the delegate of the store,
    /// as the C++ CookieMonster asks it, or unknown without a delegate.
    fn params_for(&self, cookie: &CanonicalCookie, url: &GURL) -> CookieAccessParams {
        match CookieStore::cookie_access_delegate(self) {
            None => unknown_params(),
            Some(delegate) => CookieAccessParams {
                access_semantics: delegate.get_access_semantics(cookie),
                scope_semantics: delegate.get_scope_semantics(cookie.domain()),
                delegate_treats_url_as_trustworthy: delegate.should_treat_url_as_trustworthy(url),
            },
        }
    }

    /// Reports `change` to the subscriptions of the store.
    fn notify(&self, change: CookieChangeInfo) {
        self.dispatcher.inner.dispatch_change(&change, true);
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
        let settings = self.current_settings();
        let deps = Url::default();
        let idna = NoIdna;
        let histograms = Histograms::default();
        let should_record = never_record;
        let env = env_for(&settings, &deps, &idna, &histograms, &should_record);
        let schemes = self.cookieable_schemes.clone();
        let params = self.params_for(&cookie, source_url);
        let result = cookie.is_set_permitted_in_context(
            &env,
            source_url,
            options,
            &params,
            &schemes,
            cookie_access_result,
        );
        if result.status.is_include() {
            let replaced = self
                .cookies
                .iter()
                .position(|existing| existing.unique_eq(&env, &cookie));
            // A value change replaces the old cookie, reported as an overwrite
            // deletion followed by the insertion of the new cookie.
            let (cause, overwritten) = match replaced.map(|index| self.cookies[index].clone()) {
                None => (CookieChangeCause::Inserted, None),
                Some(old) if old.value() == cookie.value() => {
                    (CookieChangeCause::InsertedNoValueChangeOverwrite, None)
                }
                Some(old) => (CookieChangeCause::Inserted, Some(old)),
            };
            self.cookies
                .retain(|existing| !existing.unique_eq(&env, &cookie));
            if let Some(old) = overwritten {
                self.notify(CookieChangeInfo::new(
                    old,
                    deletion_result(),
                    CookieChangeCause::Overwrite,
                ));
            }
            // The store stamps the time of the write, so that a rewritten cookie
            // differs from the cached copy of its predecessor. The fixture's
            // zero times would otherwise make the rewrite look unchanged.
            let mut cookie = *cookie;
            cookie.set_last_access_date(system_now());
            self.cookies.push(cookie.clone());
            self.notify(CookieChangeInfo::new(cookie, result.clone(), cause));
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
        cookie_partition_key_collection: &CookiePartitionKeyCollection,
        callback: GetCookieListCallback,
    ) {
        let settings = self.current_settings();
        let deps = Url::default();
        let idna = NoIdna;
        let histograms = Histograms::default();
        let should_record = never_record;
        let env = env_for(&settings, &deps, &idna, &histograms, &should_record);
        let mut included: Vec<CookieWithAccessResult> = Vec::new();
        let mut excluded: Vec<CookieWithAccessResult> = Vec::new();
        let include_unpartitioned = include_unpartitioned_cookies(cookie_partition_key_collection);
        for cookie in &self.cookies {
            // A partitioned cookie is only visible in the partitions it is
            // asked for, as the CookieMonster filters them.
            if let Some(key) = cookie.partition_key() {
                if !cookie_partition_key_collection.contains(key) {
                    continue;
                }
            }
            let params = self.params_for(cookie, url);
            let mut access = cookie.include_for_request_url(&env, url, options, &params);
            // An unpartitioned cookie is excluded in a context that forbids
            // unpartitioned access (a nonced partition), as the CookieMonster does.
            if !include_unpartitioned && !cookie.is_partitioned() {
                access
                    .status
                    .add_exclusion_reason(ExclusionReason::AnonymousContext);
            }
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
        let settings = self.current_settings();
        let deps = Url::default();
        let idna = NoIdna;
        let histograms = Histograms::default();
        let should_record = never_record;
        let env = env_for(&settings, &deps, &idna, &histograms, &should_record);
        let before = self.cookies.len();
        let removed: Vec<CanonicalCookie> = self
            .cookies
            .iter()
            .filter(|existing| existing.unique_eq(&env, cookie))
            .cloned()
            .collect();
        self.cookies
            .retain(|existing| !existing.unique_eq(&env, cookie));
        self.notify_deleted(removed);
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
        delete_info: CookieDeletionInfo,
        callback: DeleteCallback,
    ) {
        // `MatchCookieDeletionInfo`: the access semantics of each cookie come
        // from the delegate, and the trust of `delete_info.url` is asked of it.
        let delegate_treats_url_as_trustworthy =
            match (&delete_info.url, self.cookie_access_delegate()) {
                (Some(url), Some(delegate)) => delegate.should_treat_url_as_trustworthy(url),
                _ => false,
            };
        let settings = self.current_settings();
        let deps = Url::default();
        let idna = NoIdna;
        let histograms = Histograms::default();
        let should_record = never_record;
        let env = env_for(&settings, &deps, &idna, &histograms, &should_record);
        let matched = |cookie: &CanonicalCookie| {
            let params = match CookieStore::cookie_access_delegate(self) {
                None => unknown_params(),
                Some(delegate) => CookieAccessParams {
                    access_semantics: delegate.get_access_semantics(cookie),
                    scope_semantics: delegate.get_scope_semantics(cookie.domain()),
                    delegate_treats_url_as_trustworthy,
                },
            };
            delete_info.matches(&env, cookie, &params)
        };
        let removed: Vec<CanonicalCookie> = self
            .cookies
            .iter()
            .filter(|cookie| matched(cookie))
            .cloned()
            .collect();
        let kept: Vec<CanonicalCookie> = self
            .cookies
            .iter()
            .filter(|cookie| !matched(cookie))
            .cloned()
            .collect();
        self.cookies = kept;
        let count = removed.len();
        self.notify_deleted(removed);
        callback(count as u32);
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
        let removed: Vec<CanonicalCookie> = self
            .cookies
            .iter()
            .filter(|cookie| predicate(cookie))
            .cloned()
            .collect();
        self.cookies.retain(|cookie| !predicate(cookie));
        self.notify_deleted(removed);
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

/// `IncludeUnpartitionedCookies`: unpartitioned cookies are included unless
/// every key of a non-empty collection forbids unpartitioned access.
fn include_unpartitioned_cookies(list: &CookiePartitionKeyCollection) -> bool {
    if list.is_empty() || list.contains_all_keys() {
        return true;
    }
    !list
        .partition_keys()
        .iter()
        .all(|key| key.forbids_unpartitioned_cookie_access())
}

/// The access result of a deleted cookie: included, with an undefined
/// effective SameSite, as the dispatcher requires for deletions.
fn deletion_result() -> CookieAccessResult {
    CookieAccessResult {
        effective_same_site: CookieEffectiveSameSite::Undefined,
        ..CookieAccessResult::default()
    }
}

impl FakeCookieStore {
    /// Reports the removal of `removed` as explicit deletions.
    fn notify_deleted(&self, removed: Vec<CanonicalCookie>) {
        for cookie in removed {
            self.notify(CookieChangeInfo::new(
                cookie,
                deletion_result(),
                CookieChangeCause::Explicit,
            ));
        }
    }
}

impl RcmCookieStore for FakeCookieStore {
    fn change_dispatcher(&mut self) -> &mut dyn CookieChangeDispatcher {
        &mut self.dispatcher
    }
}

/// One access that the manager reported to its observer.
#[derive(Clone)]
pub(crate) struct RecordedOp {
    pub(crate) r#type: CookieAccessDetails_Type,
    pub(crate) url: String,
    pub(crate) site_for_cookies:
        chromium_mojom::services::network::public::mojom::site_for_cookies::SiteForCookies,
    pub(crate) cookie_line: String,
    /// The exclusion reasons of the access, one bit per reason.
    pub(crate) exclusions: u64,
    /// The warning reasons of the access, one bit per reason.
    pub(crate) warnings: u64,
    pub(crate) is_ad_tagged: bool,
}

impl RecordedOp {
    /// Whether the access included the cookie.
    pub(crate) fn is_include(&self) -> bool {
        self.exclusions == 0
    }
}

/// The bitmask of exclusion reasons, as the mojom status holds it.
pub(crate) fn exclusion_bits(reasons: &[ExclusionReason]) -> u64 {
    reasons
        .iter()
        .fold(0, |bits, reason| bits | (1 << (*reason as u32)))
}

/// The bitmask of warning reasons, as the mojom status holds it.
pub(crate) fn warning_bits(reasons: &[WarningReason]) -> u64 {
    reasons
        .iter()
        .fold(0, |bits, reason| bits | (1 << (*reason as u32)))
}

/// The line of a `CookieOrLine` cookie, as `CanonicalCookie::BuildCookieLine`
/// writes it: "name=value", or the value alone when the name is empty.
fn mojom_cookie_line(
    cookie: &chromium_mojom::services::network::public::mojom::cookie_manager::CanonicalCookie,
) -> String {
    if cookie.name.is_empty() {
        cookie.value.clone()
    } else {
        format!("{}={}", cookie.name, cookie.value)
    }
}

/// The observer that the manager reports accesses to. The C++ test keeps the
/// accesses in `RecordingCookieObserver`; here they go to a shared list.
struct RecordingObserver {
    ops: Rc<RefCell<Vec<RecordedOp>>>,
}

/// The exclusion bits of a mojom status.
fn exclusion_bits_of_status(
    reasons: &chromium_mojom::services::network::public::mojom::cookie_manager::ExclusionReasons,
) -> u64 {
    reasons.exclusions_bitmask
}

fn cookie_or_line_string(cookie_or_line: &CookieOrLine) -> String {
    match cookie_or_line {
        CookieOrLine::Cookie(cookie) => mojom_cookie_line(cookie),
        CookieOrLine::CookieString(text) => text.clone(),
    }
}

impl CookieAccessObserver for RecordingObserver {
    fn on_cookies_accessed(&self, details: Vec<CookieAccessDetails>) {
        let mut ops = self.ops.borrow_mut();
        for detail in details {
            for item in detail.cookie_list {
                ops.push(RecordedOp {
                    r#type: detail.r#type,
                    url: detail.url.url.clone(),
                    site_for_cookies: detail.site_for_cookies.clone(),
                    cookie_line: cookie_or_line_string(&item.cookie_or_line),
                    exclusions: exclusion_bits_of_status(
                        &item.access_result.status.exclusion_reasons,
                    ),
                    warnings: item.access_result.status.warning_reasons.warnings_bitmask,
                    is_ad_tagged: detail.is_ad_tagged,
                });
            }
        }
    }

    fn clone(&self, _listener: PendingReceiver<dyn CookieAccessObserver>) {}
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

/// The `ContentSettingPatternSource` of the C++ tests: `STORAGE_ACCESS` is
/// allowed for the top-level `kDefaultUrl` and the embedded `kOtherUrl`.
fn allow_storage_access(settings: &mut CookieSettings) {
    let rule = ContentSettingPatternSource::new(
        &ContentSettingsPattern::from_url(&default_url()),
        &ContentSettingsPattern::from_url(&other_url()),
        Value::from(ContentSetting::Allow as i32),
        ProviderType::kNone,
        false,
        RuleMetaData::default(),
    );
    settings.set_content_settings(ContentSettingsType::STORAGE_ACCESS, &vec![rule]);
}

/// `kOtherUrl`.
fn other_url() -> GURL {
    gurl("https://notexample.com/")
}

/// The fixture of `RestrictedCookieManagerTest`: the store, the settings and
/// the manager that is bound to the default origin and isolation info.
pub(crate) struct Fixture {
    pub(crate) role: RestrictedCookieManagerRole,
    devtools: CookieSettingOverrides,
    features: FeatureList,
    settings_ops: Vec<SettingsOp>,
    service_ops: Vec<ServiceOp>,
    shared_settings: SharedSettings,
    pub(crate) settings: Rc<CookieSettings>,
    pub(crate) store: Rc<RefCell<FakeCookieStore>>,
    pub(crate) recorded: Rc<RefCell<Vec<RecordedOp>>>,
    pub(crate) service: RestrictedCookieManager,
    received_bad: Cell<bool>,
    expected_bad: RefCell<Option<String>>,
}

impl Fixture {
    pub(crate) fn new(
        role: RestrictedCookieManagerRole,
        devtools_overrides: CookieSettingOverrides,
    ) -> Self {
        Self::with_features(role, devtools_overrides, FeatureList::default())
    }

    /// The fixture with the feature flags `features` in its settings.
    pub(crate) fn with_features(
        role: RestrictedCookieManagerRole,
        devtools_overrides: CookieSettingOverrides,
        features: FeatureList,
    ) -> Self {
        let settings = build_settings(&features, &[]);
        let shared_settings: SharedSettings = Rc::new(RefCell::new(settings.clone()));
        let store = Rc::new(RefCell::new(FakeCookieStore::new(shared_settings.clone())));
        let recorded = Rc::new(RefCell::new(Vec::new()));
        let service = make_service(
            role,
            &store,
            &settings,
            &default_isolation_info(&settings),
            devtools_overrides.clone(),
            false,
            true,
            &recorded,
        );
        Self {
            role,
            devtools: devtools_overrides,
            features,
            settings_ops: Vec::new(),
            service_ops: Vec::new(),
            shared_settings,
            settings,
            store,
            recorded,
            service,
            received_bad: Cell::new(false),
            expected_bad: RefCell::new(None),
        }
    }

    /// Changes the cookie settings, as the C++ `cookie_settings_` is changed in
    /// the tests. The store and the manager then use the new settings; the
    /// cookies and the overrides of the manager stay.
    pub(crate) fn change_settings(&mut self, op: impl Fn(&mut CookieSettings) + 'static) {
        self.settings_ops.push(Rc::new(op));
        self.settings = build_settings(&self.features, &self.settings_ops);
        *self.shared_settings.borrow_mut() = self.settings.clone();
        let previous = std::mem::replace(
            &mut self.service,
            make_service(
                self.role,
                &self.store,
                &self.settings,
                &default_isolation_info(&self.settings),
                self.devtools.clone(),
                false,
                true,
                &self.recorded,
            ),
        );
        // The C++ manager keeps its access cache when the settings change.
        self.service.take_access_cache_from(&previous);
        for op in self.service_ops.clone() {
            match op {
                ServiceOp::Origin(origin) => self.service.override_origin_for_testing(origin),
                ServiceOp::Isolation(info) => {
                    self.service.override_isolation_info_for_testing(info)
                }
                ServiceOp::Listener {
                    url,
                    site_for_cookies,
                    top_frame_origin,
                    storage_access_api_status,
                    listener,
                } => {
                    self.service.add_change_listener(
                        &url,
                        &site_for_cookies,
                        &top_frame_origin,
                        storage_access_api_status,
                        listener,
                        Box::new(|| {}),
                    );
                }
            }
        }
    }

    /// `OverrideOriginForTesting`, kept across [`Fixture::change_settings`].
    pub(crate) fn override_origin(&mut self, origin: Origin) {
        self.service_ops.push(ServiceOp::Origin(origin.clone()));
        self.service.override_origin_for_testing(origin);
    }

    /// `OverrideIsolationInfoForTesting`, kept across [`Fixture::change_settings`].
    pub(crate) fn override_isolation(&mut self, info: IsolationInfo) {
        self.service_ops.push(ServiceOp::Isolation(info.clone()));
        self.service.override_isolation_info_for_testing(info);
    }

    /// `CreateCookieChangeListener`: registers a listener on the fixture's
    /// manager. It is registered again when the settings change.
    pub(crate) fn add_listener(
        &mut self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: &Origin,
        storage_access_api_status: StorageAccessApiStatus,
    ) -> Rc<RecordingListener> {
        let listener = Rc::new(RecordingListener::default());
        self.service_ops.push(ServiceOp::Listener {
            url: url.clone(),
            site_for_cookies: site_for_cookies.clone(),
            top_frame_origin: top_frame_origin.clone(),
            storage_access_api_status,
            listener: listener.clone(),
        });
        self.service.add_change_listener(
            url,
            site_for_cookies,
            top_frame_origin,
            storage_access_api_status,
            listener.clone(),
            Box::new(|| {}),
        );
        listener
    }

    /// `SetSessionCookie` through the store: a cookie with SameSite=None.
    pub(crate) fn set_session_cookie(&self, name: &str, value: &str, domain: &str, path: &str) {
        assert!(self.set_session_cookie_with_secure(name, value, domain, path, true));
    }

    pub(crate) fn set_session_cookie_with_secure(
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
    pub(crate) fn set_http_only_session_cookie(
        &self,
        name: &str,
        value: &str,
        domain: &str,
        path: &str,
    ) {
        let cookie = create_unsafe_cookie(name, value, domain, path, true, true);
        assert!(self.set_canonical_cookie(&cookie, "https", true));
    }

    /// `SetCookieAccessDelegate`: the store asks `expectations` for the access
    /// semantics of the cookies from now on.
    pub(crate) fn set_access_delegate(&self, expectations: TestAccessDelegate) {
        self.store
            .borrow_mut()
            .set_cookie_access_delegate(Box::new(expectations));
    }

    /// `SetCanonicalCookieAsync` with all-inclusive options, for the cookie
    /// line `line` at `url`, as the C++ tests set cookies directly into the
    /// CookieMonster. Returns whether the store included the cookie.
    pub(crate) fn set_cookie_line_all_inclusive(&self, url: &GURL, line: &str) -> bool {
        let settings = self.settings.clone();
        let deps = Url::default();
        let idna = NoIdna;
        let histograms = Histograms::default();
        let should_record = never_record;
        let env = env_for(&settings, &deps, &idna, &histograms, &should_record);
        let cookie = CanonicalCookie::create_for_testing(
            &env,
            url,
            line,
            system_now(),
            CookieSourceType::Other,
            None,
            None,
            None,
        )
        .expect("the cookie line is valid");
        let outcome = Rc::new(RefCell::new(None));
        let sink = outcome.clone();
        self.store.borrow_mut().set_canonical_cookie_async(
            Box::new(cookie),
            url,
            &CookieOptions::make_all_inclusive(),
            Box::new(move |result| {
                *sink.borrow_mut() = Some(result.status.is_include());
            }),
            None,
        );
        let included = outcome.borrow().unwrap_or(false);
        included
    }

    /// `SetCanonicalCookie` of the fixture: stores `cookie` in the store with
    /// the source scheme, and returns whether the store included it.
    pub(crate) fn set_canonical_cookie(
        &self,
        cookie: &CanonicalCookie,
        source_scheme: &str,
        can_modify_httponly: bool,
    ) -> bool {
        self.set_canonical_cookie_in_context(
            cookie,
            source_scheme,
            can_modify_httponly,
            cookie_options_cross_site(),
        )
    }

    /// `SetCanonicalCookie` with the same-site context of the caller.
    pub(crate) fn set_canonical_cookie_in_context(
        &self,
        cookie: &CanonicalCookie,
        source_scheme: &str,
        can_modify_httponly: bool,
        same_site_context: SameSiteCookieContext,
    ) -> bool {
        let mut options = CookieOptions::default();
        if can_modify_httponly {
            options.exclude_httponly = false;
        }
        options.same_site_cookie_context = same_site_context;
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

    /// `GetAllForUrl` of `RestrictedCookieManagerSync`: the cookies, without
    /// their access results.
    pub(crate) fn get_all_for_url(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: &Origin,
        options: CookieManagerGetOptions,
    ) -> Vec<CanonicalCookie> {
        self.get_all_for_url_full(
            &self.service,
            url,
            site_for_cookies,
            top_frame_origin,
            StorageAccessApiStatus::kNone,
            options,
            false,
            false,
            false,
        )
    }

    /// `GetAllForUrl` of the fixture's manager with every argument given.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn get_all_for_url_full(
        &self,
        service: &RestrictedCookieManager,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: &Origin,
        storage_access_api_status: StorageAccessApiStatus,
        options: CookieManagerGetOptions,
        is_ad_tagged: bool,
        apply_devtools_overrides: bool,
        force_disable_third_party_cookies: bool,
    ) -> Vec<CanonicalCookie> {
        let outcome: Rc<RefCell<Option<Vec<CookieWithAccessResult>>>> = Rc::new(RefCell::new(None));
        let sink = outcome.clone();
        service.get_all_for_url(
            url,
            site_for_cookies,
            top_frame_origin,
            storage_access_api_status,
            options,
            is_ad_tagged,
            apply_devtools_overrides,
            force_disable_third_party_cookies,
            Box::new(move |cookies| {
                *sink.borrow_mut() = Some(cookies);
            }),
        );
        let list = outcome.borrow_mut().take().unwrap_or_default();
        self.drain_bad(service);
        cookie_util::strip_access_results(&list)
    }

    /// `GetAllForUrl` with the default URL, site and origin.
    pub(crate) fn get_all_for_default_url(
        &self,
        options: CookieManagerGetOptions,
    ) -> Vec<CanonicalCookie> {
        self.get_all_for_url(
            &default_url_with_path(),
            &default_site_for_cookies(&self.settings),
            &default_origin(),
            options,
        )
    }

    /// `ExpectBadMessage`: the next bad message must have this reason.
    pub(crate) fn expect_bad_message(&self, reason: &str) {
        *self.expected_bad.borrow_mut() = Some(reason.to_string());
    }

    /// Takes the bad messages of `service`, and checks each one against the
    /// reason that was expected: the C++ `OnBadMessage`.
    pub(crate) fn drain_bad(&self, service: &RestrictedCookieManager) {
        for message in service.take_bad_messages() {
            let expected = self.expected_bad.borrow().clone();
            assert_eq!(
                expected.as_deref(),
                Some(message.reason.as_str()),
                "Unexpected bad message: {}",
                message.reason
            );
            self.received_bad.set(true);
        }
    }

    /// `received_bad_message()` of the fixture. Drains the bad messages of the
    /// fixture's manager first.
    pub(crate) fn received_bad_message(&self) -> bool {
        self.drain_bad(&self.service);
        self.received_bad.get()
    }

    /// The accesses that the observer received, after the notifications of
    /// `service` are sent (the C++ `RecordedActivity` and `WaitForCallback`).
    pub(crate) fn recorded_activity(&self, service: &RestrictedCookieManager) -> Vec<RecordedOp> {
        service.flush_cookie_access_notifications();
        self.recorded.borrow().clone()
    }

    /// `CreateService`: a manager for the fixture's role, origin, settings and
    /// devtools overrides, with its own isolation info.
    pub(crate) fn create_service(
        &self,
        isolation_info: &IsolationInfo,
        prefer_bound_cookie_context: bool,
        is_storage_access_potentially_allowed: bool,
    ) -> RestrictedCookieManager {
        make_service(
            self.role,
            &self.store,
            &self.settings,
            isolation_info,
            self.devtools.clone(),
            prefer_bound_cookie_context,
            is_storage_access_potentially_allowed,
            &self.recorded,
        )
    }

    /// Clears the sticky `received_bad_message()` flag (the C++ test sets
    /// `received_bad_message_ = false` between its cases).
    pub(crate) fn reset_received_bad(&self) {
        self.received_bad.set(false);
    }

    /// `received_bad_message()` after the bad messages of `service` are seen.
    pub(crate) fn received_bad_from(&self, service: &RestrictedCookieManager) -> bool {
        self.drain_bad(service);
        self.received_bad.get()
    }

    /// `WaitForCallback()` of the fixture's manager: sends the queued access
    /// notifications.
    pub(crate) fn wait_for_callback(&self) {
        self.service.flush_cookie_access_notifications();
    }

    /// Clears the recorded accesses (the C++ `RecordedActivity().clear()`).
    pub(crate) fn clear_recorded(&self) {
        self.recorded.borrow_mut().clear();
    }
}

/// The storage access rule of the C++ tests: `kDefaultUrl` may use the
/// storage access of `kOtherUrl`, and third-party cookies are blocked.
pub(crate) fn block_third_party_with_storage_access(s: &mut CookieSettings) {
    s.set_block_third_party_cookies(true);
    allow_storage_access(s);
}

/// `SiteForCookies::FromUrl(url)` with the suffixes of `settings`.
pub(crate) fn site_of(settings: &CookieSettings, url: &GURL) -> SiteForCookies {
    SiteForCookies::from_url(&Url::default(), settings.suffixes(), url)
}

/// The public suffix list of the C++ test environment, for the rules the tests
/// use: `uk` and `co.uk` are public suffixes, and `appspot.com` is a private one.
pub(crate) fn test_suffix_list() -> Rc<dyn SuffixSet> {
    Rc::new(RuleList::new(
        &["com", "org", "test", "net", "uk", "co.uk"],
        &["appspot.com"],
    ))
}

/// The settings of a fixture: the defaults, with the changes in `ops` applied.
fn build_settings(features: &FeatureList, ops: &[SettingsOp]) -> Rc<CookieSettings> {
    let mut settings = CookieSettings::with_features(features.clone(), test_suffix_list());
    for op in ops {
        op(&mut settings);
    }
    Rc::new(settings)
}

/// A manager for the fixture's role, origin and cookies.
#[allow(clippy::too_many_arguments)]
pub(crate) fn make_service(
    role: RestrictedCookieManagerRole,
    store: &Rc<RefCell<FakeCookieStore>>,
    settings: &Rc<CookieSettings>,
    isolation_info: &IsolationInfo,
    devtools_overrides: CookieSettingOverrides,
    prefer_bound_cookie_context: bool,
    is_storage_access_potentially_allowed: bool,
    recorded: &Rc<RefCell<Vec<RecordedOp>>>,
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
        Some(Box::new(RecordingObserver {
            ops: recorded.clone(),
        })),
        None,
    )
}

/// `kOtherOrigin`.
fn other_origin() -> Origin {
    Origin::create(&Url::default(), &other_url())
}

/// `IsolationInfo::Create(kOther, top_frame_origin, frame_origin, site)`.
fn isolation_info_of(
    top_frame_origin: Origin,
    frame_origin: Origin,
    site: SiteForCookies,
) -> IsolationInfo {
    IsolationInfo::create(
        &Url::default(),
        &*test_suffix_list(),
        RequestType::Other,
        top_frame_origin,
        frame_origin,
        site,
        None,
        NetworkIsolationPartition::General,
        None,
    )
}

/// `kOtherIsolationInfo`: the default origin as top and frame, with a blank
/// `SiteForCookies`.
fn other_isolation_info() -> IsolationInfo {
    isolation_info_of(
        default_origin(),
        default_origin(),
        SiteForCookies::default(),
    )
}

/// `kThirdPartyIsolationInfo`: `kOtherOrigin` as top and `kDefaultOrigin` as
/// the embedded origin.
fn third_party_isolation_info() -> IsolationInfo {
    isolation_info_of(other_origin(), default_origin(), SiteForCookies::default())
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
pub(crate) fn create_unsafe_cookie(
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

/// The reply of `GetCookiesString`.
pub(crate) struct CookiesString {
    pub(crate) version: u64,
    pub(crate) region: Option<crate::shared_memory_version::ReadOnlyVersionRegion>,
    pub(crate) cookies: String,
}

/// `GetCookiesString` with the arguments of the C++ tests, for `service`.
pub(crate) fn get_cookies_string(
    service: &RestrictedCookieManager,
    url: &GURL,
    site_for_cookies: &SiteForCookies,
    top_frame_origin: &Origin,
    storage_access_api_status: StorageAccessApiStatus,
    get_version_shared_memory: bool,
) -> CookiesString {
    let outcome: Rc<RefCell<Option<CookiesString>>> = Rc::new(RefCell::new(None));
    let sink = outcome.clone();
    service.get_cookies_string_with_region(
        url,
        site_for_cookies,
        top_frame_origin,
        storage_access_api_status,
        get_version_shared_memory,
        false,
        false,
        false,
        Box::new(move |version, region, cookies| {
            *sink.borrow_mut() = Some(CookiesString {
                version,
                region,
                cookies,
            });
        }),
    );
    let reply = outcome.borrow_mut().take();
    reply.unwrap_or(CookiesString {
        version: 0,
        region: None,
        cookies: String::new(),
    })
}

/// `SetCanonicalCookie` of `service` with the mojom parameters `params`: the
/// reply of the callback.
#[allow(clippy::too_many_arguments)]
pub(crate) fn set_canonical_via_service(
    service: &RestrictedCookieManager,
    params: &RestrictedCanonicalCookieParams,
    url: &GURL,
    site_for_cookies: &SiteForCookies,
    top_frame_origin: &Origin,
    storage_access_api_status: StorageAccessApiStatus,
) -> bool {
    let outcome = Rc::new(Cell::new(false));
    let sink = outcome.clone();
    service.set_canonical_cookie(
        params,
        url,
        site_for_cookies,
        top_frame_origin,
        storage_access_api_status,
        false,
        false,
        Box::new(move |ok| sink.set(ok)),
    );
    outcome.get()
}

/// The mojom parameters of `RestrictedCanonicalCookieParams("name", "value",
/// domain, "/", ...)` of the C++ tests: the times are null.
pub(crate) fn canonical_params(
    name: &str,
    value: &str,
    domain: &str,
    secure: bool,
    http_only: bool,
) -> RestrictedCanonicalCookieParams {
    RestrictedCanonicalCookieParams {
        name: name.to_string(),
        value: value.to_string(),
        domain: domain.to_string(),
        path: "/".to_string(),
        creation: Time::default(),
        expires: Time::default(),
        last_access: Time::default(),
        secure,
        http_only,
        same_site: CookieSameSite_mojom::NO_RESTRICTION,
        priority: CookiePriority_mojom::MEDIUM,
        partitioned: RestrictedCookiePartition::UNPARTITIONED,
    }
}

/// `SetCookieFromString` of `service`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn set_cookie_from_string_via(
    service: &RestrictedCookieManager,
    url: &GURL,
    site_for_cookies: &SiteForCookies,
    top_frame_origin: &Origin,
    storage_access_api_status: StorageAccessApiStatus,
    is_ad_tagged: bool,
    apply_devtools_overrides: bool,
    cookie: &str,
) {
    service.set_cookie_from_string(
        url,
        site_for_cookies,
        top_frame_origin,
        storage_access_api_status,
        is_ad_tagged,
        apply_devtools_overrides,
        cookie,
    );
}

/// Runs `body` for each parameter set of the C++ test instantiation.
pub(crate) fn for_each_parameter_set(body: impl Fn(&mut Fixture)) {
    for (role, overrides) in parameter_sets() {
        let mut fixture = Fixture::new(role, overrides);
        body(&mut fixture);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::services::network::public::mojom::restricted_cookie_manager::CookieMatchType::{
        EQUALS as Equals, STARTS_WITH as StartsWith,
    };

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
            f.expect_bad_message("Incorrect url origin");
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
            assert!(f.received_bad_message());
        });
    }

    #[test]
    fn get_all_for_url_from_opaque_origin() {
        // GetAllForUrlFromOpaqueOrigin.
        for_each_parameter_set(|f| {
            f.expect_bad_message("Access is denied in this context");
            f.set_session_cookie("cookie-name", "cookie-value", "example.com", "/");
            f.service.override_origin_for_testing(Origin::default());
            let cookies = f.get_all_for_default_url(get_all_cookies_options());
            assert!(cookies.is_empty());
            assert!(f.received_bad_message());
        });
    }
    #[test]
    fn get_all_for_url_from_mismatching_isolation_info_frame_origin() {
        // GetAllForUrlFromMismatchingIsolationInfoFrameOrigin: the origin of the
        // manager is another one than the frame origin of its isolation info.
        for_each_parameter_set(|f| {
            f.expect_bad_message("Incorrect url origin");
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
            assert!(f.received_bad_message());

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

#[cfg(test)]
mod part_access;
#[cfg(test)]
mod part_install;
#[cfg(test)]
mod part_listen;
#[cfg(test)]
mod part_partition;
#[cfg(test)]
mod part_policy;
#[cfg(test)]
mod part_prefer;
#[cfg(test)]
mod part_set;
