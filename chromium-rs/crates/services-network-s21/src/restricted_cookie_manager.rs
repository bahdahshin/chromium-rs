// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/restricted_cookie_manager.{h,cc}`: the cookie
//! access that a renderer or a network request has, limited to one origin and
//! one site context.
//!
//! The class works on the cookie store through the traits of this crate and
//! of `net-disk-cache-s2` and `net-disk-cache-s3`. It is not bound to a mojo
//! pipe here: [`install_receiver`] binds a pending receiver, and the caller keeps
//! the receiver and closes it on a bad message. A bad message (the C++
//! `ReportBadMessage`) is recorded in the list that
//! [`RestrictedCookieManagerInner::take_bad_messages`] returns; the caller then
//! closes the pipe.
//!
//! The class is single-threaded, like the C++ one. Its callbacks hold a `Weak`
//! reference to the state, so a callback that runs after the class is dropped
//! does nothing.
//!
//! ## Differences from the C++
//!
//! - Timers are not run by this class. The 100 ms batching of cookie-access
//!   notifications and the expiry of the shared version are recorded as
//!   pending work. [`RestrictedCookieManagerInner::flush_cookie_access_notifications`]
//!   sends the queued notifications, and
//!   [`RestrictedCookieManagerInner::run_shared_memory_invalidation_timer`] runs
//!   the expiry; the caller runs them after the delay. The destructor sends
//!   what is still queued, as the C++ one does.
//! - The shared version is a [`crate::shared_memory_version::SharedMemoryVersionController`].
//!   [`RestrictedCookieManagerInner::get_and_prepare_shared_memory_region`] and
//!   [`RestrictedCookieManagerInner::get_cookies_string_with_region`] give the
//!   region as a value. The mojo callback of `get_cookies_string` gets the
//!   region as a handle number of the region table of
//!   [`crate::shared_memory_version`].
//! - UMA metrics are recorded through the `should_record` predicate of the
//!   environment. The default predicate draws at `HISTOGRAM_SAMPLE_PROBABILITY`
//!   (see `should_record_subsampled_metric`). A sample has no bucket layout
//!   here.
//! - `LOG(ERROR)` in the domain checks is not written.
//! - IDNA is not available: the environment of the cookie code has no ICU, so
//!   a host that is not ASCII is not converted.

use std::cell::RefCell;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Deref;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Time, TimeDelta};
use chromium_mojom::bindings::{PendingReceiver, Receiver};
use net_base_s1::schemeful_site::SchemefulSite;
use net_base_s4::isolation_info::IsolationInfo;
use net_cookies_s1::canonical_cookie::{
    CanonicalCookie, CookieAccessResultList, CookieWithAccessResult,
};
use net_cookies_s1::cookie_base::CookieBaseOps;
use net_cookies_s1::cookie_util::CookieEnv;
use net_cookies_s1::ref_unique_cookie_key::RefUniqueCookieKey;
use net_cookies_s2::cookie_access_params::CookieAccessParams;
use net_cookies_s2::cookie_access_result::CookieAccessResult;
use net_cookies_s2::cookie_constants::{
    CookieSourceScheme, CookieSourceType, HISTOGRAM_SAMPLE_PROBABILITY,
};
use net_cookies_s2::cookie_inclusion_status::{CookieInclusionStatus, ExclusionReason};
use net_cookies_s2::cookie_options::CookieOptions;
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_disk_cache_s2::cookie_partition_key_collection::CookiePartitionKeyCollection;
use net_disk_cache_s2::cookie_store::CookieStore;
use net_disk_cache_s3::cookies::cookie_change_dispatcher::{
    CookieChangeDispatcher, CookieChangeInfo, CookieChangeSubscription,
};
use net_url_request_s3::cookie_setting_override::{CookieSettingOverride, CookieSettingOverrides};
use services_network_s10::cookie_manager_mojom_traits::cookie_change_info_to_mojom;
use services_network_s8::components::content_settings::core::common::cookie_settings_base::CookieSettingsBase;
use services_network_s8::cookie_settings::CookieSettings;
use third_party_api::icu::Idna;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

use crate::shared_memory_version::{ReadOnlyVersionRegion, SharedMemoryVersionController};
use chromium_mojom::services::network::public::mojom::cookie_access_observer::{
    CookieAccessDetails, CookieAccessDetails_Type, CookieAccessObserver,
};
use chromium_mojom::services::network::public::mojom::cookie_manager::{
    CookieChangeListener, CookieOrLine, CookieOrLineWithAccessResult,
};
use chromium_mojom::services::network::public::mojom::restricted_cookie_manager::{
    CookieManagerGetOptions, CookieMatchType, RestrictedCookieManagerRole,
};
use chromium_mojom::services::network::public::mojom::restricted_cookie_manager::{
    RestrictedCanonicalCookieParams, RestrictedCookiePartition,
};
use chromium_mojom::services::network::public::mojom::storage_access_api::StorageAccessApiStatus;
use net_cookies_s1::canonical_cookie::CanonicalCookieFromStorageCallSite;
use services_network_s10::cookie_manager_mojom_traits::canonical_cookie_to_mojom;
use services_network_s10::cookie_manager_mojom_traits::schemeful_site_to_mojom;
use services_network_s10::cookie_manager_mojom_traits::{
    cookie_access_result_to_mojom, cookie_priority_from_mojom, cookie_same_site_from_mojom,
};
use services_network_s15::cookie_manager_shared_mojom_traits::site_for_cookies_to_mojom as site_for_cookies_to_mojom_opt;

/// `kHoursInOneWeek`.
pub const HOURS_IN_ONE_WEEK: i64 = 24 * 7;
/// `kHoursInOneYear`.
pub const HOURS_IN_ONE_YEAR: i64 = 24 * 365;
/// `kCookiesAccessedTimeout` in milliseconds: how long the notifications are
/// batched.
pub const COOKIES_ACCESSED_TIMEOUT_MS: u64 = 100;
/// `kMaxCookieCacheCount`: the cache size when `kIncreaseCookieAccessCacheSize`
/// is off.
pub const MAX_COOKIE_CACHE_COUNT: usize = 32;

/// `max_cookie_cache_count_`: `kCookieAccessCacheSize` when
/// `kIncreaseCookieAccessCacheSize` is on, else [`MAX_COOKIE_CACHE_COUNT`]. The
/// parameter is an `int` in C++, converted to `size_t`.
fn max_cookie_cache_count_for(features: &FeatureList) -> usize {
    if features.is_enabled(&services_network_s6::features::INCREASE_COOKIE_ACCESS_CACHE_SIZE) {
        let size = services_network_s6::features::COOKIE_ACCESS_CACHE_SIZE.get(features);
        size as isize as usize
    } else {
        MAX_COOKIE_CACHE_COUNT
    }
}

/// `kAllowedDevToolsCookieSettingOverrides`: the only override that devtools
/// may add.
fn allowed_devtools_cookie_setting_overrides() -> CookieSettingOverrides {
    BTreeSet::from([CookieSettingOverride::ForceDisableThirdPartyCookies])
}

/// The cookie store that the class uses. The C++ `CookieStore::GetChangeDispatcher()`
/// returns the dispatcher; the trait of `net-disk-cache-s2` has no methods for
/// it, so the class asks for the dispatcher here.
pub trait RcmCookieStore: CookieStore {
    /// `GetChangeDispatcher()`.
    fn change_dispatcher(&mut self) -> &mut dyn CookieChangeDispatcher;
}

/// `RestrictedCookieManager::UmaMetricsUpdater`.
pub trait UmaMetricsUpdater {
    /// Called on the same sequence the RestrictedCookieManager was created on.
    fn on_get_cookies_string(&self);
}

/// `network::CookieAccesses`: the accesses that were already reported for one
/// URL and site, at most one entry per cookie.
pub type CookieAccesses = Vec<CookieWithAccessResult>;

/// `network::CookieAccessesByURLAndSite`, keyed by the URL and the site.
pub type CookieAccessesByUrlAndSite = BTreeMap<(String, String), CookieAccesses>;

/// `network::CookieWithAccessResultComparer` for two entries. The C++ compares
/// the cookies with `operator<`, which orders them by `RefUniqueKey()`. This
/// function has no environment, so it compares the name, the domain and the
/// path only. The set of accesses does not use it:
/// [`cookie_with_access_result_cmp_key`] orders the entries by the full key,
/// as the C++ does.
pub fn cookie_with_access_result_less(
    a: &CookieWithAccessResult,
    b: &CookieWithAccessResult,
) -> bool {
    (a.cookie.name(), a.cookie.domain(), a.cookie.path())
        < (b.cookie.name(), b.cookie.domain(), b.cookie.path())
}

/// `CookieWithAccessResultComparer::operator()(const CookieWithAccessResult&,
/// const RefUniqueCookieKey&)` and its mirror image: orders an entry against
/// a key by `RefUniqueKey()`. The key order is the one of the C++
/// `RefUniqueCookieKey::operator<=>`, which the net-cookies crate defines.
pub fn cookie_with_access_result_cmp_key(
    entry: &CookieWithAccessResult,
    key: &RefUniqueCookieKey<'_>,
    env: &CookieEnv<'_, Url<'static>>,
) -> Ordering {
    entry.cookie.ref_unique_key(env).cmp(key)
}

/// `CookieWithAccessResultComparer::operator()(const RefUniqueCookieKey&,
/// const CookieWithAccessResult&)`: the key-first overload of
/// [`cookie_with_access_result_cmp_key`].
pub fn cookie_key_cmp_with_access_result(
    key: &RefUniqueCookieKey<'_>,
    entry: &CookieWithAccessResult,
    env: &CookieEnv<'_, Url<'static>>,
) -> Ordering {
    cookie_with_access_result_cmp_key(entry, key, env).reverse()
}

/// `MakeOptionsForSet` (when `for_set`) and `MakeOptionsForGet`.
fn make_options(
    role: RestrictedCookieManagerRole,
    env: &CookieEnv<'_, Url<'static>>,
    url: &GURL,
    site_for_cookies: &SiteForCookies,
    top_frame_origin: &Origin,
    cookie_settings: &CookieSettings,
    for_set: bool,
) -> CookieOptions {
    let mut options = CookieOptions::default();
    let force_ignore_site_for_cookies = cookie_settings.should_ignore_same_site_restrictions(
        url,
        site_for_cookies,
        top_frame_origin,
    );
    if role == RestrictedCookieManagerRole::SCRIPT {
        options.exclude_httponly = true;
        options.same_site_cookie_context = if for_set {
            net_cookies_s1::cookie_util::compute_same_site_context_for_script_set(
                env,
                url,
                site_for_cookies,
                force_ignore_site_for_cookies,
            )
        } else {
            net_cookies_s1::cookie_util::compute_same_site_context_for_script_get(
                env,
                url,
                site_for_cookies,
                None,
                force_ignore_site_for_cookies,
            )
        };
    } else {
        options.exclude_httponly = false;
        options.same_site_cookie_context =
            net_cookies_s1::cookie_util::compute_same_site_context_for_subresource(
                env,
                url,
                site_for_cookies,
                force_ignore_site_for_cookies,
            );
    }
    options
}

/// `IsCookieDomainValid`.
fn is_cookie_domain_valid(
    url: &GURL,
    cookie: Option<&CanonicalCookie>,
    status: &CookieInclusionStatus,
) -> bool {
    // Don't allow setting cookies on other domains. See crbug.com/996786.
    if let Some(cookie) = cookie {
        if !cookie.is_domain_match(&host_of(url)) {
            return false;
        }
    }
    !status.has_exclusion_reason(ExclusionReason::DomainMismatch)
}

/// The host of `url` as text, from `GURL::GetHost()`.
fn host_of(url: &GURL) -> String {
    String::from_utf8_lossy(&url.get_host()).into_owned()
}

/// `isolation_info_.top_frame_origin().value_or(url::Origin())`: the opaque
/// origin when there is none.
fn bound_top_frame_origin(isolation_info: &IsolationInfo) -> Origin {
    isolation_info
        .top_frame_origin()
        .cloned()
        .unwrap_or_default()
}

/// The current time, `base::Time::Now()`, with microsecond precision.
fn system_now() -> Time {
    let micros = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_micros())
        .unwrap_or(0);
    Time::UNIX_EPOCH + TimeDelta::from_micros(i64::try_from(micros).unwrap_or(i64::MAX))
}

/// `base::ElapsedTimer::Elapsed()` in microseconds, for the duration samples.
fn elapsed_micros(started: std::time::Instant) -> i64 {
    i64::try_from(started.elapsed().as_micros()).unwrap_or(i64::MAX)
}

/// `base::ShouldRecordSubsampledMetric(probability)`: a random draw below
/// `probability`. The draw comes from the std hash seed, which is random for
/// each process, so no `chromium_base` random source is needed.
fn should_record_subsampled_metric(probability: f64) -> bool {
    use std::hash::{BuildHasher, Hasher};
    let bits = std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish();
    // The top 53 bits make a uniform value in [0, 1).
    let unit = (bits >> 11) as f64 / (1u64 << 53) as f64;
    unit < probability
}

/// The sampling of the UMA metrics that use `kHistogramSampleProbability`.
fn sample_at_histogram_rate() -> bool {
    should_record_subsampled_metric(HISTOGRAM_SAMPLE_PROBABILITY)
}

/// The `url::mojom::origin::Origin` of an origin. The nonce of an opaque
/// origin is not carried, so it is `None`.
fn origin_to_mojom(origin: &Origin) -> chromium_mojom::url::mojom::origin::Origin {
    chromium_mojom::url::mojom::origin::Origin {
        scheme: String::from_utf8_lossy(origin.scheme()).into_owned(),
        host: String::from_utf8_lossy(origin.host()).into_owned(),
        port: origin.port(),
        nonce_if_opaque: None,
    }
}

/// `SiteForCookies` for the observer. A site that does not convert is sent as
/// the default (null) value.
fn site_for_cookies_to_mojom(
    site: &SiteForCookies,
) -> chromium_mojom::services::network::public::mojom::site_for_cookies::SiteForCookies {
    site_for_cookies_to_mojom_opt(site, schemeful_site_to_mojom).unwrap_or_default()
}

/// `CookieSettingOverrides` for the observer: one bit per override, at the
/// position of its value.
fn cookie_setting_overrides_to_mojom(
    overrides: &CookieSettingOverrides,
) -> chromium_mojom::services::network::public::mojom::cookie_setting_overrides::CookieSettingOverrides{
    let overrides_bitmask = overrides
        .iter()
        .fold(0u64, |mask, &override_| mask | (1u64 << (override_ as u32)));
    chromium_mojom::services::network::public::mojom::cookie_setting_overrides::CookieSettingOverrides {
        overrides_bitmask,
    }
}

/// One entry of a notification: the cookie and its access result. A cookie
/// that does not convert to the mojom type is not sent.
fn cookie_or_line_with_access_result(
    cookie: &CanonicalCookie,
    access_result: &CookieAccessResult,
) -> Option<CookieOrLineWithAccessResult> {
    Some(CookieOrLineWithAccessResult {
        cookie_or_line: CookieOrLine::Cookie(canonical_cookie_to_mojom(cookie)?),
        access_result: cookie_access_result_to_mojom(access_result),
    })
}

/// A message that the C++ class sends to `ReportBadMessage`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BadMessage {
    /// The text that the C++ passes to `ReportBadMessage`.
    pub reason: String,
}

/// The state of one `AddChangeListener` call: the C++ `Listener` class.
pub struct Listener {
    id: u64,
    /// The subscription on the cookie store. The C++ `std::unique_ptr`.
    _subscription: Box<dyn CookieChangeSubscription>,
    url: GURL,
    site_for_cookies: SiteForCookies,
    top_frame_origin: Origin,
    storage_access_api_status: StorageAccessApiStatus,
    options: CookieOptions,
    mojo_listener: Rc<dyn CookieChangeListener>,
}

impl Listener {
    /// The id that [`RestrictedCookieManagerInner::remove_change_listener`]
    /// takes.
    pub fn id(&self) -> u64 {
        self.id
    }

    /// The URL whose cookies the listener observes.
    pub fn url(&self) -> &GURL {
        &self.url
    }

    /// The site context in which the listener is used.
    pub fn site_for_cookies(&self) -> &SiteForCookies {
        &self.site_for_cookies
    }

    /// The top frame origin in which the listener is used.
    pub fn top_frame_origin(&self) -> &Origin {
        &self.top_frame_origin
    }

    /// The storage access status that the listener was added with.
    pub fn storage_access_api_status(&self) -> StorageAccessApiStatus {
        self.storage_access_api_status
    }

    /// The options of `CanonicalCookie::IncludeForRequestURL` for the listener.
    pub fn options(&self) -> CookieOptions {
        self.options
    }

    /// The mojo remote of the listener, `Listener::mojo_listener()`.
    pub fn mojo_listener(&self) -> &Rc<dyn CookieChangeListener> {
        &self.mojo_listener
    }
}

/// The state that one `RestrictedCookieManager` changes after its creation.
pub struct State {
    origin: Origin,
    isolation_info: IsolationInfo,
    cookie_partition_key: Option<CookiePartitionKey>,
    cookie_partition_key_collection: CookiePartitionKeyCollection,
    cookie_observer: Option<Box<dyn CookieAccessObserver>>,
    cookie_store_subscription: Option<Box<dyn CookieChangeSubscription>>,
    change_subscribed_url: Option<GURL>,
    listeners: Vec<Listener>,
    next_listener_id: u64,
    recent_cookie_accesses: CookieAccessesByUrlAndSite,
    cookie_access_details: Vec<CookieAccessDetails>,
    cookies_access_pending: bool,
    shared_memory_version: SharedMemoryVersionController,
    shared_invalidation_deadline: Option<Time>,
    bad_messages: Vec<BadMessage>,
}

impl State {
    /// `GetCookieAccessesForURLAndSite`: the accesses of one URL and site. The
    /// entry is created when it is missing.
    fn cookie_accesses_for_url_and_site(
        &mut self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
    ) -> &mut CookieAccesses {
        self.recent_cookie_accesses
            .entry((
                String::from_utf8_lossy(url.spec()).into_owned(),
                site_for_cookies.to_debug_string(),
            ))
            .or_default()
    }
}

/// The fixed environment of the cookie code: the URL functions, IDNA, and the
/// histograms that the code records into.
struct Env {
    deps: Url<'static>,
    idna: NoIdna,
    histograms: Histograms,
    should_record: fn() -> bool,
}

/// The IDNA of the environment. `url::IDNToASCII` needs the UTS 46 mapping
/// tables of ICU, and ICU is not in the source tree (there is no
/// `third_party/icu`). Punycode alone is not the conversion: the mapping step
/// (case folding, normalization, the validity table) changes the input first.
/// So this reports every host as not convertible: a host that the trait is
/// asked to convert is rejected.
struct NoIdna;

impl Idna for NoIdna {
    fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
        None
    }
}

/// `HistogramScriptCookieExpiration`: records the hours until the expiry of a
/// persistent cookie that a script set. The C++ bucket layout is not kept:
/// the sample goes to the histogram of the name, as the other samples do.
fn histogram_script_cookie_expiration(
    histograms: &Histograms,
    cookie: &CanonicalCookie,
    now: Time,
) {
    // Session cookies have no expiration date.
    if !cookie.is_persistent() {
        return;
    }
    let hours = (cookie.expiry_date() - now).in_hours();
    if hours > HOURS_IN_ONE_WEEK {
        histograms.record("Cookie.ScriptExpirationInHoursGTOneWeek.Subsampled", hours);
    } else {
        histograms.record("Cookie.ScriptExpirationInHoursLTEOneWeek.Subsampled", hours);
    }
}

/// The shared part of the class. The callbacks hold a `Weak` to it.
pub struct RestrictedCookieManagerInner {
    self_ref: Weak<RestrictedCookieManagerInner>,
    role: RestrictedCookieManagerRole,
    cookie_store: Rc<RefCell<dyn RcmCookieStore>>,
    cookie_settings: Rc<CookieSettings>,
    /// `cookie_setting_overrides_`, without `kStorageAccessGrantEligible`.
    cookie_setting_overrides: CookieSettingOverrides,
    devtools_cookie_setting_overrides: CookieSettingOverrides,
    prefer_bound_cookie_context: bool,
    is_storage_access_potentially_allowed: bool,
    metrics_updater: Option<Rc<dyn UmaMetricsUpdater>>,
    max_cookie_cache_count: usize,
    env: Env,
    state: RefCell<State>,
}

/// `network::RestrictedCookieManager`.
///
/// The instance must be used on the sequence that hosts the cookie store. The
/// methods are on [`RestrictedCookieManagerInner`], reached through `Deref`.
pub struct RestrictedCookieManager {
    inner: Rc<RestrictedCookieManagerInner>,
}

impl Deref for RestrictedCookieManager {
    type Target = RestrictedCookieManagerInner;

    fn deref(&self) -> &RestrictedCookieManagerInner {
        &self.inner
    }
}

impl Drop for RestrictedCookieManagerInner {
    /// `~RestrictedCookieManager`: sends the accesses that were not reported
    /// yet, and then drops the listeners.
    fn drop(&mut self) {
        if self.state.borrow().cookies_access_pending {
            self.call_cookies_accessed();
        }
        // The listeners go with the state, and so do their subscriptions. They
        // are dropped after the borrow ends, since dropping one can run code.
        let listeners = std::mem::take(&mut self.state.borrow_mut().listeners);
        drop(listeners);
    }
}

impl RestrictedCookieManager {
    /// The constructor. `cookie_setting_overrides` loses
    /// `kStorageAccessGrantEligible`, which is supplied per call.
    ///
    /// # Panics
    ///
    /// If `devtools_cookie_setting_overrides` has an override other than
    /// `kForceDisableThirdPartyCookies`, or if the role is SCRIPT and `origin`
    /// is not the same origin as the frame origin of `isolation_info`. These
    /// are the C++ `CHECK`s.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        role: RestrictedCookieManagerRole,
        cookie_store: Rc<RefCell<dyn RcmCookieStore>>,
        cookie_settings: Rc<CookieSettings>,
        origin: Origin,
        isolation_info: IsolationInfo,
        cookie_setting_overrides: CookieSettingOverrides,
        devtools_cookie_setting_overrides: CookieSettingOverrides,
        prefer_bound_cookie_context: bool,
        is_storage_access_potentially_allowed: bool,
        cookie_observer: Option<Box<dyn CookieAccessObserver>>,
        metrics_updater: Option<Rc<dyn UmaMetricsUpdater>>,
    ) -> Self {
        assert!(allowed_devtools_cookie_setting_overrides()
            .is_superset(&devtools_cookie_setting_overrides));
        if role == RestrictedCookieManagerRole::SCRIPT {
            let frame_origin = isolation_info.frame_origin().cloned();
            assert!(frame_origin.is_some_and(|frame| origin.is_same_origin_with(&frame)));
        }
        let cookie_setting_overrides: CookieSettingOverrides = cookie_setting_overrides
            .difference(&BTreeSet::from([
                CookieSettingOverride::StorageAccessGrantEligible,
            ]))
            .cloned()
            .collect();
        let env = Env {
            deps: Url::default(),
            idna: NoIdna,
            histograms: Histograms::default(),
            should_record: sample_at_histogram_rate,
        };
        let max_cookie_cache_count = max_cookie_cache_count_for(cookie_settings.features());
        let cookie_partition_key = CookiePartitionKey::from_network_isolation_key(
            &env.deps,
            cookie_settings.suffixes(),
            isolation_info.network_isolation_key(),
            isolation_info.site_for_cookies(),
            &SchemefulSite::from_origin(&env.deps, cookie_settings.suffixes(), &origin),
            isolation_info.is_main_frame_request(),
        );
        let cookie_partition_key_collection =
            CookiePartitionKeyCollection::from_optional_key(cookie_partition_key.clone());
        let inner = Rc::new_cyclic(|self_ref| RestrictedCookieManagerInner {
            self_ref: self_ref.clone(),
            role,
            cookie_store,
            cookie_settings,
            cookie_setting_overrides,
            devtools_cookie_setting_overrides,
            prefer_bound_cookie_context,
            is_storage_access_potentially_allowed,
            metrics_updater,
            max_cookie_cache_count,
            env,
            state: RefCell::new(State {
                origin,
                isolation_info,
                cookie_partition_key,
                cookie_partition_key_collection,
                cookie_observer,
                cookie_store_subscription: None,
                change_subscribed_url: None,
                listeners: Vec::new(),
                next_listener_id: 0,
                recent_cookie_accesses: BTreeMap::new(),
                cookie_access_details: Vec::new(),
                cookies_access_pending: false,
                shared_memory_version: SharedMemoryVersionController::new(),
                shared_invalidation_deadline: None,
                bad_messages: Vec::new(),
            }),
        });
        Self { inner }
    }
}

#[cfg(test)]
impl RestrictedCookieManagerInner {
    /// Takes the access cache of `from`, as a manager that keeps its state
    /// across a change of the cookie settings does in the C++ tests, where the
    /// settings object is changed in place.
    pub(crate) fn take_access_cache_from(&self, from: &RestrictedCookieManagerInner) {
        let cache = std::mem::take(&mut from.state.borrow_mut().recent_cookie_accesses);
        self.state.borrow_mut().recent_cookie_accesses = cache;
    }
}

impl RestrictedCookieManagerInner {
    /// `OverrideOriginForTesting`.
    pub fn override_origin_for_testing(&self, new_origin: Origin) {
        self.state.borrow_mut().origin = new_origin;
    }

    /// `OverrideIsolationInfoForTesting`.
    pub fn override_isolation_info_for_testing(&self, new_isolation_info: IsolationInfo) {
        let mut state = self.state.borrow_mut();
        let key = CookiePartitionKey::from_network_isolation_key(
            &self.env.deps,
            self.cookie_settings.suffixes(),
            new_isolation_info.network_isolation_key(),
            new_isolation_info.site_for_cookies(),
            &SchemefulSite::from_origin(
                &self.env.deps,
                self.cookie_settings.suffixes(),
                &state.origin,
            ),
            new_isolation_info.is_main_frame_request(),
        );
        state.cookie_partition_key_collection =
            CookiePartitionKeyCollection::from_optional_key(key.clone());
        state.cookie_partition_key = key;
        state.isolation_info = new_isolation_info;
    }

    /// `BoundSiteForCookies()`: the site of the isolation info of this instance.
    pub fn bound_site_for_cookies(&self) -> SiteForCookies {
        self.state
            .borrow()
            .isolation_info
            .site_for_cookies()
            .clone()
    }

    /// `BoundTopFrameOrigin()`: the top frame origin of the isolation info, or
    /// the opaque origin when there is none.
    pub fn bound_top_frame_origin(&self) -> Origin {
        bound_top_frame_origin(&self.state.borrow().isolation_info)
    }

    /// `cookie_settings()`.
    pub fn cookie_settings(&self) -> &CookieSettings {
        &self.cookie_settings
    }

    /// The origin of the instance.
    pub fn origin(&self) -> Origin {
        self.state.borrow().origin.clone()
    }

    /// The bad messages that were reported since the last call. The caller
    /// closes its pipe when this is not empty.
    pub fn take_bad_messages(&self) -> Vec<BadMessage> {
        std::mem::take(&mut self.state.borrow_mut().bad_messages)
    }

    /// `OnCookieSettingsChanged`: the cookie values that the renderer sees can
    /// change, so the shared version is incremented.
    pub fn on_cookie_settings_changed(&self) {
        self.increment_shared_version();
    }

    /// `IncrementSharedVersion`.
    pub fn increment_shared_version(&self) {
        self.state.borrow().shared_memory_version.increment();
    }

    /// The current shared version.
    pub fn shared_version(&self) -> u64 {
        self.state
            .borrow()
            .shared_memory_version
            .get_shared_version()
    }

    /// `IsPartitionedCookiesEnabled`.
    pub fn is_partitioned_cookies_enabled(&self) -> bool {
        self.state.borrow().cookie_partition_key.is_some()
    }

    /// `GetCookieSettingOverrides`.
    pub fn get_cookie_setting_overrides(
        &self,
        storage_access_api_status: StorageAccessApiStatus,
        _is_ad_tagged: bool,
        apply_devtools_overrides: bool,
        force_disable_third_party_cookies: bool,
    ) -> CookieSettingOverrides {
        let mut overrides = self.cookie_setting_overrides.clone();
        if self.is_storage_access_potentially_allowed
            || !self
                .cookie_settings
                .features()
                .is_enabled(&services_network_s6::features::ENFORCE_STORAGE_ACCESS_API_RESTRICTIONS)
        {
            match storage_access_api_status {
                StorageAccessApiStatus::kNone => {}
                StorageAccessApiStatus::kAccessViaAPI => {
                    overrides.insert(CookieSettingOverride::StorageAccessGrantEligible);
                }
            }
        } else {
            overrides.remove(&CookieSettingOverride::StorageAccessGrantEligible);
        }
        if force_disable_third_party_cookies {
            overrides.insert(CookieSettingOverride::ForceDisableThirdPartyCookies);
        }
        if apply_devtools_overrides {
            overrides.extend(self.devtools_cookie_setting_overrides.iter().cloned());
        }
        overrides
    }

    /// `EffectiveSiteForCookies`: the bound value wins when
    /// `prefer_bound_cookie_context` is set.
    fn effective_site_for_cookies(
        &self,
        isolation_info: &IsolationInfo,
        renderer: &SiteForCookies,
    ) -> SiteForCookies {
        if self.prefer_bound_cookie_context {
            isolation_info.site_for_cookies().clone()
        } else {
            renderer.clone()
        }
    }

    /// `EffectiveTopFrameOrigin`.
    fn effective_top_frame_origin(
        &self,
        isolation_info: &IsolationInfo,
        renderer: &Origin,
    ) -> Origin {
        if self.prefer_bound_cookie_context {
            bound_top_frame_origin(isolation_info)
        } else {
            renderer.clone()
        }
    }

    /// `ValidateAccessToCookiesAt`. Returns false when the access is denied.
    /// A denial is also recorded as a bad message, which the C++ sends to
    /// `ReportBadMessage`.
    fn validate_access_to_cookies_at(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: &Origin,
        storage_access_api_status: StorageAccessApiStatus,
    ) -> bool {
        self.validate_access_to_cookies_at_with_metrics(
            url,
            site_for_cookies,
            top_frame_origin,
            storage_access_api_status,
            true,
        )
    }

    /// `ValidateAccessToCookiesAt` with `record_metrics`. When it is false, the
    /// SiteForCookies and top frame origin samples are not recorded.
    fn validate_access_to_cookies_at_with_metrics(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: &Origin,
        storage_access_api_status: StorageAccessApiStatus,
        record_metrics: bool,
    ) -> bool {
        let mut state = self.state.borrow_mut();
        if state.origin.opaque() {
            state.bad_messages.push(BadMessage {
                reason: "Access is denied in this context".to_string(),
            });
            return false;
        }
        // The C++ logs when the renderer and the bound context differ. That
        // difference is not an error for the access decision.
        if !self.prefer_bound_cookie_context {
            let site_for_cookies_ok = state
                .isolation_info
                .site_for_cookies()
                .is_equivalent(site_for_cookies);
            let top_frame_origin_ok =
                *top_frame_origin == bound_top_frame_origin(&state.isolation_info);
            if record_metrics && (self.env.should_record)() {
                self.env.histograms.record(
                    "Net.RestrictedCookieManager.SiteForCookiesOK.Subsampled",
                    i64::from(site_for_cookies_ok),
                );
                self.env.histograms.record(
                    "Net.RestrictedCookieManager.TopFrameOriginOK.Subsampled",
                    i64::from(top_frame_origin_ok),
                );
            }
        }
        if !self.is_storage_access_potentially_allowed
            && storage_access_api_status != StorageAccessApiStatus::kNone
            && self
                .cookie_settings
                .features()
                .is_enabled(&services_network_s6::features::ENFORCE_STORAGE_ACCESS_API_RESTRICTIONS)
        {
            state.bad_messages.push(BadMessage {
                reason: "RestrictedCookieManager: storage_access_api_status must be kNone when storage access is not allowed".to_string(),
            });
            return false;
        }
        let url_origin = Origin::create(&self.env.deps, url);
        if !state.origin.is_same_origin_with(&url_origin) {
            state.bad_messages.push(BadMessage {
                reason: "Incorrect url origin".to_string(),
            });
            return false;
        }
        true
    }

    /// `SkipAccessNotificationForCookieItem`. Returns true when the access was
    /// already reported and nothing has changed since.
    fn skip_access_notification_for_cookie_item(
        max_cookie_cache_count: usize,
        cookie_accesses: &mut CookieAccesses,
        cookie_item: &CookieWithAccessResult,
        env: &CookieEnv<'_, Url<'static>>,
    ) -> bool {
        // The set is kept in the order of `RefUniqueKey()`, so the cookie is
        // found by a binary search, as `std::set::find` does.
        let key = cookie_item.cookie.ref_unique_key(env);
        let found = cookie_accesses
            .binary_search_by(|entry| cookie_with_access_result_cmp_key(entry, &key, env));
        let index = match found {
            Ok(index) => index,
            Err(insert_at) => {
                // Don't store more than a max number of cookies.
                let insert_at = if cookie_accesses.len() == max_cookie_cache_count {
                    cookie_accesses.clear();
                    0
                } else {
                    insert_at
                };
                cookie_accesses.insert(insert_at, cookie_item.clone());
                return false;
            }
        };
        let slot = &mut cookie_accesses[index];
        if slot.cookie.is_probably_equivalent_to(&cookie_item.cookie)
            && slot.access_result == cookie_item.access_result
        {
            return true;
        }
        // The cookie's access result or data has changed.
        *slot = cookie_item.clone();
        false
    }

    /// `OnCookiesAccessed`: queues the details. The notifications are sent by
    /// [`Self::flush_cookie_access_notifications`].
    fn on_cookies_accessed(&self, details: CookieAccessDetails) {
        let mut state = self.state.borrow_mut();
        state.cookie_access_details.push(details);
        state.cookies_access_pending = true;
    }

    /// `CallCookiesAccessed`: sends the queued details to the observer.
    fn call_cookies_accessed(&self) {
        let details = {
            let mut state = self.state.borrow_mut();
            state.cookies_access_pending = false;
            std::mem::take(&mut state.cookie_access_details)
        };
        if details.is_empty() {
            return;
        }
        // The observer is taken out of the state, so that it can call back
        // into the class.
        let observer = self.state.borrow_mut().cookie_observer.take();
        if let Some(observer) = observer {
            observer.on_cookies_accessed(details);
            self.state.borrow_mut().cookie_observer = Some(observer);
        }
    }

    /// The timer of `OnCookiesAccessed`: sends the queued notifications now.
    /// The caller runs this [`COOKIES_ACCESSED_TIMEOUT_MS`] milliseconds after
    /// the first notification is queued.
    pub fn flush_cookie_access_notifications(&self) {
        if self.state.borrow().cookies_access_pending {
            self.call_cookies_accessed();
        }
    }

    /// `UpdateSharedMemoryVersionInvalidationTimer`: schedules the increment of
    /// the shared version for the earliest expiry of the persistent cookies in
    /// `cookies`, unless an earlier one is already scheduled.
    pub fn update_shared_memory_version_invalidation_timer(
        &self,
        cookies: &[CookieWithAccessResult],
    ) {
        let minimal_expiry = cookies
            .iter()
            .filter(|cookie| cookie.cookie.is_persistent())
            .map(|cookie| cookie.cookie.expiry_date())
            .reduce(|a, b| if b < a { b } else { a });
        let Some(minimal_expiry) = minimal_expiry else {
            return;
        };
        let mut state = self.state.borrow_mut();
        let earlier_pending = state
            .shared_invalidation_deadline
            .is_some_and(|deadline| deadline <= minimal_expiry);
        if !earlier_pending {
            state.shared_invalidation_deadline = Some(minimal_expiry);
        }
    }

    /// The timer of `UpdateSharedMemoryVersionInvalidationTimer`: when the
    /// deadline has passed at `now`, runs `OnCookieSettingsChanged`.
    pub fn run_shared_memory_invalidation_timer(&self, now: Time) {
        let due = {
            let mut state = self.state.borrow_mut();
            match state.shared_invalidation_deadline {
                Some(deadline) if deadline <= now => {
                    state.shared_invalidation_deadline = None;
                    true
                }
                _ => false,
            }
        };
        if due {
            self.on_cookie_settings_changed();
        }
    }
}

/// The `url::mojom::Url` of a GURL.
fn gurl_to_mojom(url: &GURL) -> chromium_mojom::url::mojom::url::Url {
    chromium_mojom::url::mojom::url::Url {
        url: String::from_utf8_lossy(url.spec()).into_owned(),
    }
}

/// The environment of the cookie code, with the features and the suffix list
/// of the cookie settings.
fn cookie_env<'a>(env: &'a Env, settings: &'a CookieSettings) -> CookieEnv<'a, Url<'static>> {
    CookieEnv {
        deps: &env.deps,
        idna: &env.idna,
        suffixes: settings.suffixes(),
        features: settings.features(),
        now: system_now(),
        histograms: &env.histograms,
        should_record_subsampled: &env.should_record,
    }
}

impl RestrictedCookieManagerInner {
    /// The cookie environment of this instance.
    fn cookie_env(&self) -> CookieEnv<'_, Url<'static>> {
        cookie_env(&self.env, &self.cookie_settings)
    }

    /// `GetAllForUrl`. The callback receives the cookies that are included.
    #[allow(clippy::too_many_arguments)]
    pub fn get_all_for_url(
        &self,
        url: &GURL,
        renderer_site_for_cookies: &SiteForCookies,
        renderer_top_frame_origin: &Origin,
        storage_access_api_status: StorageAccessApiStatus,
        options: CookieManagerGetOptions,
        is_ad_tagged: bool,
        apply_devtools_overrides: bool,
        force_disable_third_party_cookies: bool,
        callback: Box<dyn FnOnce(Vec<CookieWithAccessResult>)>,
    ) {
        if !self.validate_access_to_cookies_at(
            url,
            renderer_site_for_cookies,
            renderer_top_frame_origin,
            storage_access_api_status,
        ) {
            callback(Vec::new());
            return;
        }
        let isolation_info = self.state.borrow().isolation_info.clone();
        let site_for_cookies =
            self.effective_site_for_cookies(&isolation_info, renderer_site_for_cookies);
        let top_frame_origin =
            self.effective_top_frame_origin(&isolation_info, renderer_top_frame_origin);
        // Excluded cookies are returned so that their accesses can be reported.
        let mut net_options = make_options(
            self.role,
            &self.cookie_env(),
            url,
            &site_for_cookies,
            &top_frame_origin,
            &self.cookie_settings,
            false,
        );
        net_options.return_excluded_cookies = true;
        let overrides = self.get_cookie_setting_overrides(
            storage_access_api_status,
            is_ad_tagged,
            apply_devtools_overrides,
            force_disable_third_party_cookies,
        );
        let key_collection = self.state.borrow().cookie_partition_key_collection.clone();
        let weak = self.self_ref.clone();
        let url_for_callback = url.clone();
        let isolated_top_frame_origin = bound_top_frame_origin(&isolation_info);
        self.cookie_store
            .borrow_mut()
            .get_cookie_list_with_options_async(
                url,
                &net_options,
                &key_collection,
                Box::new(
                    move |cookie_list: &CookieAccessResultList,
                          excluded: &CookieAccessResultList| {
                        // The C++ weak pointer: nothing runs once the class is gone.
                        let Some(inner) = weak.upgrade() else {
                            return;
                        };
                        inner.cookie_list_to_get_all_for_url_callback(
                            &url_for_callback,
                            &site_for_cookies,
                            &top_frame_origin,
                            &isolated_top_frame_origin,
                            is_ad_tagged,
                            &overrides,
                            &options,
                            callback,
                            cookie_list,
                            excluded,
                        );
                    },
                ),
            );
    }

    /// `CookieListToGetAllForUrlCallback`.
    #[allow(clippy::too_many_arguments)]
    fn cookie_list_to_get_all_for_url_callback(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: &Origin,
        isolated_top_frame_origin: &Origin,
        is_ad_tagged: bool,
        cookie_setting_overrides: &CookieSettingOverrides,
        options: &CookieManagerGetOptions,
        callback: Box<dyn FnOnce(Vec<CookieWithAccessResult>)>,
        cookie_list: &CookieAccessResultList,
        excluded_list: &CookieAccessResultList,
    ) {
        let mut maybe_included_cookies = cookie_list.clone();
        let mut excluded_cookies = excluded_list.clone();
        self.cookie_settings.annotate_and_move_user_blocked_cookies(
            url,
            site_for_cookies,
            Some(top_frame_origin),
            cookie_setting_overrides,
            &mut maybe_included_cookies,
            &mut excluded_cookies,
        );

        let mut result: Vec<CookieWithAccessResult> = Vec::new();
        for cookie_item in maybe_included_cookies {
            let cookie_name = cookie_item.cookie.name();
            let matches = match options.match_type {
                CookieMatchType::EQUALS => cookie_name == options.name,
                CookieMatchType::STARTS_WITH => cookie_name.starts_with(options.name.as_str()),
            };
            if matches && cookie_item.access_result.status.is_include() {
                result.push(cookie_item);
            }
        }
        if !result.is_empty() && self.is_partitioned_cookies_enabled() && (self.env.should_record)()
        {
            let partitioned = result
                .iter()
                .filter(|item| item.cookie.is_partitioned())
                .count();
            self.env.histograms.record(
                "Net.RestrictedCookieManager.PartitionedCookiesInScript.Subsampled",
                i64::try_from(partitioned).unwrap_or(i64::MAX),
            );
        }

        self.update_shared_memory_version_invalidation_timer(&result);
        // The user callback runs before the accesses are queued, as in the
        // C++. It may call into this instance, so no borrow is held here.
        callback(result.clone());

        // If the number of cookies exceed the cache size, we won't be able to
        // dedup much, so just skip it, as it's an expensive operation.
        let can_dedup = excluded_cookies.len() + result.len() <= self.max_cookie_cache_count;
        let mut on_cookies_accessed_result: Vec<CookieOrLineWithAccessResult> = Vec::new();
        let env = self.cookie_env();
        {
            let mut state = self.state.borrow_mut();
            let cookie_accesses = state.cookie_accesses_for_url_and_site(url, site_for_cookies);
            if !can_dedup {
                // We cannot trust the cache to be up-to-date after this.
                cookie_accesses.clear();
            }
            // Accesses of cookies with warning reasons are reported, as they are
            // not yet limited to the included ones.
            for excluded in &excluded_cookies {
                let status = &excluded.access_result.status;
                if !status.should_warn()
                    && !status.excluded_by_user_preferences_or_tpcd()
                    && !status.has_exclusion_reason(ExclusionReason::InvalidHost)
                {
                    continue;
                }
                // Skip sending a notification about this cookie access?
                if can_dedup
                    && Self::skip_access_notification_for_cookie_item(
                        self.max_cookie_cache_count,
                        cookie_accesses,
                        excluded,
                        &env,
                    )
                {
                    continue;
                }
                on_cookies_accessed_result.extend(cookie_or_line_with_access_result(
                    &excluded.cookie,
                    &excluded.access_result,
                ));
            }
            for cookie in &result {
                // Skip sending a notification about this cookie access?
                if can_dedup
                    && Self::skip_access_notification_for_cookie_item(
                        self.max_cookie_cache_count,
                        cookie_accesses,
                        cookie,
                        &env,
                    )
                {
                    continue;
                }
                on_cookies_accessed_result.extend(cookie_or_line_with_access_result(
                    &cookie.cookie,
                    &cookie.access_result,
                ));
            }
        }
        let observer_exists = self.state.borrow().cookie_observer.is_some();
        if observer_exists && !on_cookies_accessed_result.is_empty() {
            let isolated = isolated_top_frame_origin.clone();
            self.on_cookies_accessed(CookieAccessDetails {
                r#type: CookieAccessDetails_Type::kRead,
                url: gurl_to_mojom(url),
                frame_origin: None,
                top_frame_origin: origin_to_mojom(&isolated),
                site_for_cookies: site_for_cookies_to_mojom(site_for_cookies),
                cookie_list: on_cookies_accessed_result,
                devtools_request_id: None,
                is_ad_tagged,
                cookie_setting_overrides: cookie_setting_overrides_to_mojom(
                    cookie_setting_overrides,
                ),
            });
        }
    }
}

impl RestrictedCookieManagerInner {
    /// `SetCanonicalCookie` (the mojo method): builds the cookie from the
    /// parameters, checks the domain, and then sets it.
    #[allow(clippy::too_many_arguments)]
    pub fn set_canonical_cookie(
        &self,
        cookie_params: &RestrictedCanonicalCookieParams,
        url: &GURL,
        renderer_site_for_cookies: &SiteForCookies,
        renderer_top_frame_origin: &Origin,
        storage_access_api_status: StorageAccessApiStatus,
        is_ad_tagged: bool,
        apply_devtools_overrides: bool,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        if !self.validate_access_to_cookies_at(
            url,
            renderer_site_for_cookies,
            renderer_top_frame_origin,
            storage_access_api_status,
        ) {
            callback(false);
            return;
        }
        let isolation_info = self.state.borrow().isolation_info.clone();
        let site_for_cookies =
            self.effective_site_for_cookies(&isolation_info, renderer_site_for_cookies);
        let top_frame_origin =
            self.effective_top_frame_origin(&isolation_info, renderer_top_frame_origin);
        let partition_key = self.state.borrow().cookie_partition_key.clone();
        let cookie_partition_key = if cookie_params.partitioned
            == RestrictedCookiePartition::PARTITIONED
            || CookiePartitionKey::has_nonce(partition_key.as_ref())
        {
            partition_key
        } else {
            None
        };
        let mut status = CookieInclusionStatus::default();
        let cookie = CanonicalCookie::create_sanitized_cookie(
            &self.cookie_env(),
            url,
            &cookie_params.name,
            &cookie_params.value,
            &cookie_params.domain,
            &cookie_params.path,
            cookie_params.creation,
            cookie_params.expires,
            cookie_params.last_access,
            cookie_params.secure,
            cookie_params.http_only,
            cookie_same_site_from_mojom(cookie_params.same_site),
            cookie_priority_from_mojom(cookie_params.priority),
            cookie_partition_key,
            Some(&mut status),
        );
        if !is_cookie_domain_valid(url, cookie.as_ref(), &status) {
            self.state.borrow_mut().bad_messages.push(BadMessage {
                reason: "Setting cookies on other domains is disallowed.".to_string(),
            });
            callback(false);
            return;
        }
        let Some(cookie) = cookie else {
            callback(false);
            return;
        };
        self.set_canonical_cookie_checked(
            &cookie,
            url,
            &site_for_cookies,
            &top_frame_origin,
            storage_access_api_status,
            status,
            is_ad_tagged,
            apply_devtools_overrides,
            callback,
        );
    }

    /// The overload of `SetCanonicalCookie` that takes a parsed cookie.
    /// The C++ `CHECK`s become panics.
    #[allow(clippy::too_many_arguments)]
    fn set_canonical_cookie_checked(
        &self,
        cookie: &CanonicalCookie,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: &Origin,
        storage_access_api_status: StorageAccessApiStatus,
        mut status: CookieInclusionStatus,
        is_ad_tagged: bool,
        apply_devtools_overrides: bool,
        callback: Box<dyn FnOnce(bool)>,
    ) {
        assert!(self.validate_access_to_cookies_at_quiet(
            url,
            site_for_cookies,
            top_frame_origin,
            storage_access_api_status,
        ));
        assert!(is_cookie_domain_valid(url, Some(cookie), &status));
        assert!(status.is_include());
        let partition_key = self.state.borrow().cookie_partition_key.clone();
        assert!(
            (!cookie.is_partitioned() && !CookiePartitionKey::has_nonce(partition_key.as_ref()))
                || cookie.partition_key() == partition_key.as_ref()
        );

        let collect_metrics = (self.env.should_record)();
        let cookie_setting_overrides = self.get_cookie_setting_overrides(
            storage_access_api_status,
            is_ad_tagged,
            apply_devtools_overrides,
            false,
        );
        // Check cookie accessibility with cookie_settings.
        let blocked = !self.cookie_settings.is_cookie_accessible(
            cookie,
            url,
            site_for_cookies,
            Some(top_frame_origin),
            &cookie_setting_overrides,
            Some(&mut status),
        );
        if blocked && status.is_include() {
            // Cookie allowed by the cookie settings checks could be blocked
            // explicitly, so the exclusion reason is added here.
            status.add_exclusion_reason(ExclusionReason::UserPreferences);
        }
        // Don't allow URLs with leading dots like https://.some-weird-domain.com
        if !net_cookies_s1::cookie_util::domain_is_host_only(&host_of(url)) {
            status.add_exclusion_reason(ExclusionReason::InvalidDomain);
        }

        // The top frame origin of the bound isolation info is used for the
        // notifications, as in the C++.
        let isolated_top_frame_origin = {
            let state = self.state.borrow();
            bound_top_frame_origin(&state.isolation_info)
        };
        if !status.is_include() {
            if self.state.borrow().cookie_observer.is_some() {
                self.notify_change(
                    url,
                    &isolated_top_frame_origin,
                    site_for_cookies,
                    vec![(cookie.clone(), CookieAccessResult::from(status.clone()))],
                    is_ad_tagged,
                    &cookie_setting_overrides,
                );
            }
            callback(false);
            return;
        }

        // Update the creation and last access times.
        let now = system_now();
        let origin = self.state.borrow().origin.clone();
        let origin_url = origin.get_url(&self.env.deps);
        let source_scheme = if GURL::scheme_is_cryptographic_str(origin.scheme()) {
            CookieSourceScheme::Secure
        } else {
            CookieSourceScheme::NonSecure
        };
        if self.is_partitioned_cookies_enabled() && collect_metrics {
            self.env.histograms.record(
                "Net.RestrictedCookieManager.SetPartitionedCookie.Subsampled",
                i64::from(cookie.is_partitioned()),
            );
        }
        let Some(sanitized_cookie) = CanonicalCookie::from_storage(
            &self.cookie_env(),
            cookie.name().to_string(),
            cookie.value().to_string(),
            cookie.domain().to_string(),
            cookie.path().to_string(),
            now,
            cookie.expiry_date(),
            now,
            now,
            cookie.secure_attribute(),
            cookie.is_http_only(),
            cookie.same_site(),
            cookie.priority(),
            cookie.partition_key().cloned(),
            source_scheme,
            i32::from(origin.port()),
            cookie.source_type(),
            CanonicalCookieFromStorageCallSite::RestrictedCookieManager,
        ) else {
            callback(false);
            return;
        };
        // from_storage uses a less strict version of IsCanonical(); the
        // stricter check is made here as well.
        if !sanitized_cookie.is_canonical(&self.cookie_env()).is_ok() {
            callback(false);
            return;
        }
        let cookie_copy = sanitized_cookie.clone();
        let options = make_options(
            self.role,
            &self.cookie_env(),
            url,
            site_for_cookies,
            top_frame_origin,
            &self.cookie_settings,
            true,
        );
        let weak = self.self_ref.clone();
        let url_for_callback = url.clone();
        let site_for_callback = site_for_cookies.clone();
        let cookie_setting_overrides_for_callback = cookie_setting_overrides.clone();
        self.cookie_store.borrow_mut().set_canonical_cookie_async(
            Box::new(sanitized_cookie),
            &origin_url,
            &options,
            Box::new(move |access_result: CookieAccessResult| {
                let Some(inner) = weak.upgrade() else {
                    return;
                };
                inner.set_canonical_cookie_result(
                    &url_for_callback,
                    &isolated_top_frame_origin,
                    &cookie_setting_overrides_for_callback,
                    &site_for_callback,
                    &cookie_copy,
                    is_ad_tagged,
                    callback,
                    access_result,
                );
            }),
            Some(CookieAccessResult::from(status)),
        );
    }

    /// `SetCanonicalCookieResult`: reports the result to the observer, and then
    /// runs the user callback.
    #[allow(clippy::too_many_arguments)]
    fn set_canonical_cookie_result(
        &self,
        url: &GURL,
        isolated_top_frame_origin: &Origin,
        cookie_setting_overrides: &CookieSettingOverrides,
        site_for_cookies: &SiteForCookies,
        cookie: &CanonicalCookie,
        is_ad_tagged: bool,
        user_callback: Box<dyn FnOnce(bool)>,
        access_result: CookieAccessResult,
    ) {
        let reportable = access_result.status.is_include()
            || access_result.status.should_warn()
            || access_result
                .status
                .has_exclusion_reason(ExclusionReason::InvalidHost);
        if reportable && self.state.borrow().cookie_observer.is_some() {
            self.notify_change(
                url,
                isolated_top_frame_origin,
                site_for_cookies,
                vec![(cookie.clone(), access_result.clone())],
                is_ad_tagged,
                cookie_setting_overrides,
            );
        }
        user_callback(access_result.status.is_include());
    }

    /// Queues one `kChange` notification with the given cookies.
    #[allow(clippy::too_many_arguments)]
    fn notify_change(
        &self,
        url: &GURL,
        isolated_top_frame_origin: &Origin,
        site_for_cookies: &SiteForCookies,
        cookies: Vec<(CanonicalCookie, CookieAccessResult)>,
        is_ad_tagged: bool,
        cookie_setting_overrides: &CookieSettingOverrides,
    ) {
        let cookie_list = cookies
            .into_iter()
            .filter_map(|(cookie, access_result)| {
                cookie_or_line_with_access_result(&cookie, &access_result)
            })
            .collect();
        self.on_cookies_accessed(CookieAccessDetails {
            r#type: CookieAccessDetails_Type::kChange,
            url: gurl_to_mojom(url),
            frame_origin: None,
            top_frame_origin: origin_to_mojom(isolated_top_frame_origin),
            site_for_cookies: site_for_cookies_to_mojom(site_for_cookies),
            cookie_list,
            devtools_request_id: None,
            is_ad_tagged,
            cookie_setting_overrides: cookie_setting_overrides_to_mojom(cookie_setting_overrides),
        });
    }

    /// `ValidateAccessToCookiesAt` with `record_metrics` false: the checks of
    /// the CHECKs in `SetCanonicalCookie` do not record a bad message.
    fn validate_access_to_cookies_at_quiet(
        &self,
        url: &GURL,
        site_for_cookies: &SiteForCookies,
        top_frame_origin: &Origin,
        storage_access_api_status: StorageAccessApiStatus,
    ) -> bool {
        let bad_before = self.state.borrow().bad_messages.len();
        let ok = self.validate_access_to_cookies_at_with_metrics(
            url,
            site_for_cookies,
            top_frame_origin,
            storage_access_api_status,
            false,
        );
        self.state.borrow_mut().bad_messages.truncate(bad_before);
        ok
    }
}

impl RestrictedCookieManagerInner {
    /// `SetCookieFromString`.
    #[allow(clippy::too_many_arguments)]
    pub fn set_cookie_from_string(
        &self,
        url: &GURL,
        renderer_site_for_cookies: &SiteForCookies,
        renderer_top_frame_origin: &Origin,
        storage_access_api_status: StorageAccessApiStatus,
        is_ad_tagged: bool,
        apply_devtools_overrides: bool,
        cookie: &str,
    ) {
        let started = std::time::Instant::now();
        if !self.validate_access_to_cookies_at(
            url,
            renderer_site_for_cookies,
            renderer_top_frame_origin,
            storage_access_api_status,
        ) {
            return;
        }
        let isolation_info = self.state.borrow().isolation_info.clone();
        let site_for_cookies =
            self.effective_site_for_cookies(&isolation_info, renderer_site_for_cookies);
        let top_frame_origin =
            self.effective_top_frame_origin(&isolation_info, renderer_top_frame_origin);

        // The cookie is about to be set. Proactively increment the version so
        // it's instantly reflected, and report that a write is being processed.
        self.increment_shared_version();
        self.state.borrow().shared_memory_version.commit_write();

        let mut status = CookieInclusionStatus::default();
        let partition_key = self.state.borrow().cookie_partition_key.clone();
        let parsed_cookie = CanonicalCookie::create(
            &self.cookie_env(),
            url,
            cookie,
            system_now(),
            None,
            partition_key,
            CookieSourceType::Script,
            Some(&mut status),
        );
        let Some(parsed_cookie) = parsed_cookie else {
            if self.state.borrow().cookie_observer.is_some() {
                let overrides = self.get_cookie_setting_overrides(
                    storage_access_api_status,
                    is_ad_tagged,
                    apply_devtools_overrides,
                    false,
                );
                let isolated_top_frame_origin = {
                    let state = self.state.borrow();
                    bound_top_frame_origin(&state.isolation_info)
                };
                self.on_cookies_accessed(CookieAccessDetails {
                    r#type: CookieAccessDetails_Type::kChange,
                    url: gurl_to_mojom(url),
                    frame_origin: None,
                    top_frame_origin: origin_to_mojom(&isolated_top_frame_origin),
                    site_for_cookies: site_for_cookies_to_mojom(&site_for_cookies),
                    cookie_list: vec![CookieOrLineWithAccessResult {
                        cookie_or_line: CookieOrLine::CookieString(cookie.to_string()),
                        access_result: cookie_access_result_to_mojom(&CookieAccessResult::from(
                            status,
                        )),
                    }],
                    devtools_request_id: None,
                    is_ad_tagged,
                    cookie_setting_overrides: cookie_setting_overrides_to_mojom(&overrides),
                });
            }
            return;
        };
        if !is_cookie_domain_valid(url, Some(&parsed_cookie), &status) {
            // The caller does not validate the cookie's domain before it calls
            // this function, so a mismatch is not a bad message.
            return;
        }
        if (self.env.should_record)() {
            histogram_script_cookie_expiration(&self.env.histograms, &parsed_cookie, system_now());
        }

        // Further checks, and the logging done by SetCanonicalCookie().
        self.set_canonical_cookie_checked(
            &parsed_cookie,
            url,
            &site_for_cookies,
            &top_frame_origin,
            storage_access_api_status,
            status,
            is_ad_tagged,
            apply_devtools_overrides,
            Box::new(|_: bool| {}),
        );
        if (self.env.should_record)() {
            self.env.histograms.record(
                "Net.RestrictedCookieManager.SetCookieFromString.Duration.Subsampled",
                elapsed_micros(started),
            );
        }
    }

    /// `GetCookiesString`. The callback gets the version that was current when
    /// the call began, the region as a mojo handle when `get_version_shared_memory`
    /// is set, and the cookie line. The handle is the number of the region in
    /// the handle table of [`crate::shared_memory_version`].
    #[allow(clippy::too_many_arguments)]
    pub fn get_cookies_string(
        &self,
        url: &GURL,
        renderer_site_for_cookies: &SiteForCookies,
        renderer_top_frame_origin: &Origin,
        storage_access_api_status: StorageAccessApiStatus,
        get_version_shared_memory: bool,
        is_ad_tagged: bool,
        apply_devtools_overrides: bool,
        force_disable_third_party_cookies: bool,
        callback: Box<dyn FnOnce(u64, Option<chromium_mojom::mojo::public::mojom::base::shared_memory::ReadOnlySharedMemoryRegion>, String)>,
    ) {
        self.get_cookies_string_with_region(
            url,
            renderer_site_for_cookies,
            renderer_top_frame_origin,
            storage_access_api_status,
            get_version_shared_memory,
            is_ad_tagged,
            apply_devtools_overrides,
            force_disable_third_party_cookies,
            Box::new(move |version, region, cookie_line| {
                let region = region.map(|region| {
                    chromium_mojom::mojo::public::mojom::base::shared_memory::ReadOnlySharedMemoryRegion {
                        buffer: crate::shared_memory_version::region_into_handle(region),
                    }
                });
                callback(version, region, cookie_line);
            }),
        );
    }

    /// `GetCookiesString` with the version region as a value: the callback
    /// gets the version, the region ([`ReadOnlyVersionRegion`]) when
    /// `get_version_shared_memory` is set, and the cookie line. On a rejected
    /// access the callback gets `INVALID_COOKIE_VERSION`, no region and an empty
    /// line.
    #[allow(clippy::too_many_arguments)]
    pub fn get_cookies_string_with_region(
        &self,
        url: &GURL,
        renderer_site_for_cookies: &SiteForCookies,
        renderer_top_frame_origin: &Origin,
        storage_access_api_status: StorageAccessApiStatus,
        get_version_shared_memory: bool,
        is_ad_tagged: bool,
        apply_devtools_overrides: bool,
        force_disable_third_party_cookies: bool,
        callback: Box<dyn FnOnce(u64, Option<ReadOnlyVersionRegion>, String)>,
    ) {
        let started = std::time::Instant::now();
        if !self.validate_access_to_cookies_at(
            url,
            renderer_site_for_cookies,
            renderer_top_frame_origin,
            storage_access_api_status,
        ) {
            callback(INVALID_COOKIE_VERSION, None, String::new());
            return;
        }
        if let Some(metrics_updater) = &self.metrics_updater {
            metrics_updater.on_get_cookies_string();
        }
        let region =
            get_version_shared_memory.then(|| self.get_and_prepare_shared_memory_region(url));
        // The version is bound now: a change that happens during the call
        // makes the next request stale, which is the intended best-effort
        // behaviour.
        let version = self.shared_version();
        let match_options = CookieManagerGetOptions {
            name: String::new(),
            match_type: CookieMatchType::STARTS_WITH,
        };
        self.get_all_for_url(
            url,
            renderer_site_for_cookies,
            renderer_top_frame_origin,
            storage_access_api_status,
            match_options,
            is_ad_tagged,
            apply_devtools_overrides,
            force_disable_third_party_cookies,
            Box::new(move |cookies: Vec<CookieWithAccessResult>| {
                callback(
                    version,
                    region,
                    CanonicalCookie::build_cookie_line_for_access_results(&cookies),
                );
            }),
        );
        if (self.env.should_record)() {
            self.env.histograms.record(
                "Net.RestrictedCookieManager.GetCookiesString.Duration.Subsampled",
                elapsed_micros(started),
            );
        }
    }

    /// `GetAndPrepareSharedMemoryRegion`: the region of the shared version,
    /// and the subscription that keeps the version current for the cookies of
    /// `url`. The subscription is replaced when the URL changes.
    pub fn get_and_prepare_shared_memory_region(&self, url: &GURL) -> ReadOnlyVersionRegion {
        let region = self
            .state
            .borrow()
            .shared_memory_version
            .get_shared_memory_region();
        self.subscribe_version_to_changes(url);
        region
    }

    /// The part of `GetAndPrepareSharedMemoryRegion` that subscribes the
    /// version to the changes of the cookies of `url`.
    fn subscribe_version_to_changes(&self, url: &GURL) {
        let (subscribed, partition_key) = {
            let state = self.state.borrow();
            let subscribed = state.cookie_store_subscription.is_some()
                && state.change_subscribed_url.as_ref() == Some(url);
            (subscribed, state.cookie_partition_key.clone())
        };
        if subscribed {
            return;
        }
        let weak = self.self_ref.clone();
        let callback: net_disk_cache_s3::cookies::cookie_change_dispatcher::CookieChangeCallback =
            Rc::new(move |_change: &CookieChangeInfo| {
                if let Some(inner) = weak.upgrade() {
                    inner.increment_shared_version();
                }
            });
        let subscription = self
            .cookie_store
            .borrow_mut()
            .change_dispatcher()
            .add_callback_for_url(url, partition_key.as_ref(), callback);
        // The replaced subscription is dropped after the borrow ends, since
        // dropping a subscription can run code.
        let previous = {
            let mut state = self.state.borrow_mut();
            state.change_subscribed_url = Some(url.clone());
            state.cookie_store_subscription.replace(subscription)
        };
        drop(previous);
    }

    /// `AddChangeListener`. Returns the id of the listener that was added, for
    /// [`Self::remove_change_listener`]. The C++ disconnect handler is the
    /// caller's: it calls `remove_change_listener` when the pipe closes.
    #[allow(clippy::too_many_arguments)]
    pub fn add_change_listener(
        &self,
        url: &GURL,
        renderer_site_for_cookies: &SiteForCookies,
        renderer_top_frame_origin: &Origin,
        storage_access_api_status: StorageAccessApiStatus,
        mojo_listener: Rc<dyn CookieChangeListener>,
        callback: Box<dyn FnOnce()>,
    ) -> Option<u64> {
        // Speculative fix for crbug.com/488084020; no point in looking for
        // cookies in such a context anyway.
        if url.is_empty() {
            callback();
            return None;
        }
        if !self.validate_access_to_cookies_at(
            url,
            renderer_site_for_cookies,
            renderer_top_frame_origin,
            storage_access_api_status,
        ) {
            callback();
            return None;
        }
        let isolation_info = self.state.borrow().isolation_info.clone();
        let site_for_cookies =
            self.effective_site_for_cookies(&isolation_info, renderer_site_for_cookies);
        let top_frame_origin =
            self.effective_top_frame_origin(&isolation_info, renderer_top_frame_origin);
        let net_options = make_options(
            self.role,
            &self.cookie_env(),
            url,
            &site_for_cookies,
            &top_frame_origin,
            &self.cookie_settings,
            false,
        );
        let partition_key = self.state.borrow().cookie_partition_key.clone();
        // The C++ asks the delegate of the store whether the URL is trustworthy
        // at each change. The answer depends only on the URL, so it is asked
        // once, here.
        let delegate_treats_url_as_trustworthy = self
            .cookie_store
            .borrow()
            .cookie_access_delegate()
            .is_some_and(|delegate| delegate.should_treat_url_as_trustworthy(url));

        let id = {
            let mut state = self.state.borrow_mut();
            let id = state.next_listener_id;
            state.next_listener_id += 1;
            id
        };
        let weak = self.self_ref.clone();
        let listener_url = url.clone();
        let listener_site = site_for_cookies.clone();
        let listener_top = top_frame_origin.clone();
        let subscription_callback: net_disk_cache_s3::cookies::cookie_change_dispatcher::CookieChangeCallback =
            Rc::new(move |change: &CookieChangeInfo| {
                if let Some(inner) = weak.upgrade() {
                    inner.on_listener_cookie_change(
                        id,
                        change,
                        delegate_treats_url_as_trustworthy,
                    );
                }
            });
        let subscription = self
            .cookie_store
            .borrow_mut()
            .change_dispatcher()
            .add_callback_for_url(url, partition_key.as_ref(), subscription_callback);
        let listener = Listener {
            id,
            _subscription: subscription,
            url: listener_url,
            site_for_cookies: listener_site,
            top_frame_origin: listener_top,
            storage_access_api_status,
            options: net_options,
            mojo_listener,
        };
        // The list takes over the listener.
        self.state.borrow_mut().listeners.push(listener);
        callback();
        Some(id)
    }

    /// `CookiesEnabledFor`: the answer that the C++ callback gets. The access
    /// is validated first, as in the C++; a denial is recorded as a bad
    /// message and gives `false`.
    pub fn cookies_enabled_for(
        &self,
        url: &GURL,
        renderer_site_for_cookies: &SiteForCookies,
        renderer_top_frame_origin: &Origin,
        storage_access_api_status: StorageAccessApiStatus,
        apply_devtools_overrides: bool,
    ) -> bool {
        if !self.validate_access_to_cookies_at(
            url,
            renderer_site_for_cookies,
            renderer_top_frame_origin,
            storage_access_api_status,
        ) {
            return false;
        }
        let (site_for_cookies, top_frame_origin, partition_key) = {
            let state = self.state.borrow();
            (
                self.effective_site_for_cookies(&state.isolation_info, renderer_site_for_cookies),
                self.effective_top_frame_origin(&state.isolation_info, renderer_top_frame_origin),
                state.cookie_partition_key.clone(),
            )
        };
        let overrides = self.get_cookie_setting_overrides(
            storage_access_api_status,
            /*is_ad_tagged=*/ false,
            apply_devtools_overrides,
            /*force_disable_third_party_cookies=*/ false,
        );
        self.cookie_settings.is_full_cookie_access_allowed(
            url,
            &site_for_cookies,
            Some(&top_frame_origin),
            &overrides,
            partition_key.as_ref(),
            None,
        )
    }

    /// `Listener::OnCookieChange`: forwards the change to the mojo listener
    /// when the listener may see the cookie, and the cookie settings allow
    /// it. The C++ checks are `CanonicalCookie::IncludeForRequestURL` and
    /// `CookieSettings::IsCookieAccessible`.
    ///
    /// A change that the mojom encoding rejects is not forwarded.
    fn on_listener_cookie_change(
        &self,
        id: u64,
        change: &CookieChangeInfo,
        delegate_treats_url_as_trustworthy: bool,
    ) {
        // Copy what the checks need, so that no borrow of the state is held
        // while the mojo listener runs.
        let (url, options, site_for_cookies, top_frame_origin, storage_access_api_status, listener) = {
            let state = self.state.borrow();
            let Some(listener) = state.listeners.iter().find(|listener| listener.id == id) else {
                return;
            };
            (
                listener.url.clone(),
                listener.options,
                listener.site_for_cookies.clone(),
                listener.top_frame_origin.clone(),
                listener.storage_access_api_status,
                Rc::clone(&listener.mojo_listener),
            )
        };
        let params = CookieAccessParams {
            access_semantics: change.access_result.access_semantics,
            scope_semantics: change.access_result.scope_semantics,
            delegate_treats_url_as_trustworthy,
        };
        // The dispatcher does not check the options of the listener.
        let env = self.cookie_env();
        if !change
            .cookie
            .include_for_request_url(&env, &url, &options, &params)
            .status
            .is_include()
        {
            return;
        }
        // A cookie that the user blocks is not reported, so that the site
        // cannot see its deletion later.
        let overrides =
            self.get_cookie_setting_overrides(storage_access_api_status, false, false, false);
        if !self.cookie_settings.is_cookie_accessible(
            &change.cookie,
            &url,
            &site_for_cookies,
            Some(&top_frame_origin),
            &overrides,
            None,
        ) {
            return;
        }
        if let Some(wire) = cookie_change_info_to_mojom(change) {
            listener.on_cookie_change(wire);
        }
    }

    /// `RemoveChangeListener`: drops the listener. Its subscription is dropped
    /// with it, after the state is no longer borrowed.
    pub fn remove_change_listener(&self, id: u64) {
        let removed = {
            let mut state = self.state.borrow_mut();
            let position = state
                .listeners
                .iter()
                .position(|listener| listener.id == id);
            position.map(|index| state.listeners.remove(index))
        };
        drop(removed);
    }

    /// The listeners that are still registered, by id.
    pub fn listener_ids(&self) -> Vec<u64> {
        self.state
            .borrow()
            .listeners
            .iter()
            .map(|listener| listener.id)
            .collect()
    }
}

/// `RestrictedCookieManager::InstallReceiver`: binds `pending_receiver` to
/// `target` and runs `on_disconnect` when the remote side goes away. The
/// returned receiver is kept by the caller, as the C++ `receiver_` member is.
///
/// The C++ binds the receiver to the high priority task runner when
/// `kBindRestrictedCookieManagerToHighPriorityTaskRunner` is enabled. The
/// bindings of `chromium-mojom` take no task runner, and the feature is not
/// ported, so the receiver is bound the same way in both cases.
pub fn install_receiver<T: ?Sized + 'static>(
    pending_receiver: PendingReceiver<T>,
    target: Rc<T>,
    on_disconnect: impl FnOnce() + 'static,
) -> Receiver<T> {
    let receiver = pending_receiver.bind(target);
    receiver.set_disconnect_handler(on_disconnect);
    receiver
}

/// `kInvalidCookieVersion`.
pub const INVALID_COOKIE_VERSION: u64 = 0;

#[cfg(test)]
mod install_receiver_tests {
    use super::*;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::pipe;
    use std::cell::Cell;

    trait Ping {
        fn ping(&self) -> u32;
    }

    struct Pinger;

    impl Ping for Pinger {
        fn ping(&self) -> u32 {
            7
        }
    }

    #[test]
    fn install_receiver_delivers_calls_to_the_target() {
        let queue = TaskQueue::default();
        let (remote, pending) = pipe::<dyn Ping>(&queue);
        let _receiver = install_receiver(pending, Rc::new(Pinger), || {});
        let remote = remote.bind();
        let seen = Rc::new(Cell::new(0_u32));
        let seen_in_call = Rc::clone(&seen);
        remote.call(move |target| seen_in_call.set(target.ping()));
        queue.run_until_idle();
        assert_eq!(seen.get(), 7);
    }

    #[test]
    fn install_receiver_runs_the_disconnect_handler_when_the_remote_goes() {
        let queue = TaskQueue::default();
        let (remote, pending) = pipe::<dyn Ping>(&queue);
        let disconnected = Rc::new(Cell::new(false));
        let flag = Rc::clone(&disconnected);
        let _receiver = install_receiver(pending, Rc::new(Pinger), move || flag.set(true));
        assert!(!disconnected.get());
        let remote = remote.bind();
        drop(remote);
        queue.run_until_idle();
        assert!(disconnected.get());
    }
}

#[cfg(test)]
mod cookie_access_order_tests {
    use super::*;
    use chromium_base::feature::FeatureList;
    use chromium_base::metrics::Histograms;
    use net_base_s1::registry_controlled_domain::RuleList;
    use net_cookies_s2::cookie_access_result::CookieAccessResult;
    use net_cookies_s2::cookie_constants::{CookiePriority, CookieSameSite, CookieSourceType};
    use url_parse_s1::Url;

    /// The state that a `CookieEnv` borrows, as in the fixtures of the cookie
    /// tests.
    struct Fixture {
        features: FeatureList,
        histograms: Histograms,
        deps: Url<'static>,
        idna: NoIdna,
        suffixes: RuleList,
        should_record: Box<dyn Fn() -> bool>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                features: FeatureList::default(),
                histograms: Histograms::default(),
                deps: Url::default(),
                idna: NoIdna,
                suffixes: RuleList::new(&["com", "net", "org"], &[]),
                should_record: Box::new(|| true),
            }
        }

        fn env(&self) -> CookieEnv<'_, Url<'static>> {
            CookieEnv {
                deps: &self.deps,
                idna: &self.idna,
                suffixes: &self.suffixes,
                features: &self.features,
                now: Time::default(),
                histograms: &self.histograms,
                should_record_subsampled: &*self.should_record,
            }
        }
    }

    fn entry(name: &str, domain: &str, path: &str) -> CookieWithAccessResult {
        let cookie = CanonicalCookie::create_unsafe_cookie_for_testing(
            name,
            "v",
            domain,
            path,
            Time::default(),
            Time::default(),
            Time::default(),
            Time::default(),
            false,
            false,
            CookieSameSite::NoRestriction,
            CookiePriority::Low,
            CookieSourceType::Other,
            None,
            CookieSourceScheme::Unset,
            443,
        );
        CookieWithAccessResult {
            cookie,
            access_result: CookieAccessResult::default(),
        }
    }

    #[test]
    fn set_stays_in_ref_unique_key_order_and_finds_each_cookie() {
        let fixture = Fixture::new();
        let env = fixture.env();
        let mut accesses: CookieAccesses = Vec::new();
        // Inserted out of order. The keys differ in the name, then the domain.
        let inputs = [
            entry("c", "a.example", "/"),
            entry("a", "b.example", "/"),
            entry("a", "a.example", "/x"),
            entry("b", "a.example", "/"),
        ];
        for cookie in &inputs {
            let skipped = RestrictedCookieManagerInner::skip_access_notification_for_cookie_item(
                MAX_COOKIE_CACHE_COUNT,
                &mut accesses,
                cookie,
                &env,
            );
            assert!(!skipped, "a new cookie is never skipped");
        }
        assert_eq!(accesses.len(), 4);

        // The order is the order of the keys, as the C++ set keeps it.
        for pair in accesses.windows(2) {
            let left = pair[0].cookie.ref_unique_key(&env);
            let right = pair[1].cookie.ref_unique_key(&env);
            assert!(left < right, "the entries are not in key order");
        }

        // The comparer orders an entry against a key the same way.
        let probe = entry("a", "a.example", "/");
        let probe_key = probe.cookie.ref_unique_key(&env);
        let position = accesses
            .binary_search_by(|found| cookie_with_access_result_cmp_key(found, &probe_key, &env));
        assert!(position.is_err(), "the probe is not in the set");
        for found in &accesses {
            let forward = cookie_with_access_result_cmp_key(found, &probe_key, &env);
            let backward = cookie_key_cmp_with_access_result(&probe_key, found, &env);
            assert_eq!(forward, backward.reverse());
        }

        // Each cookie already in the set is found again, so it is skipped
        // when nothing has changed.
        for cookie in &inputs {
            let skipped = RestrictedCookieManagerInner::skip_access_notification_for_cookie_item(
                MAX_COOKIE_CACHE_COUNT,
                &mut accesses,
                cookie,
                &env,
            );
            assert!(skipped, "an unchanged repeat is skipped");
        }
        assert_eq!(accesses.len(), 4);
    }

    #[test]
    fn set_is_cleared_when_it_is_full() {
        let fixture = Fixture::new();
        let env = fixture.env();
        let mut accesses: CookieAccesses = Vec::new();
        for index in 0..MAX_COOKIE_CACHE_COUNT {
            let name = format!("n{index:02}");
            let cookie = entry(&name, "a.example", "/");
            RestrictedCookieManagerInner::skip_access_notification_for_cookie_item(
                MAX_COOKIE_CACHE_COUNT,
                &mut accesses,
                &cookie,
                &env,
            );
        }
        assert_eq!(accesses.len(), MAX_COOKIE_CACHE_COUNT);

        // One more cookie: the set is cleared first, then the new cookie is
        // stored alone.
        let extra = entry("zz", "a.example", "/");
        let skipped = RestrictedCookieManagerInner::skip_access_notification_for_cookie_item(
            MAX_COOKIE_CACHE_COUNT,
            &mut accesses,
            &extra,
            &env,
        );
        assert!(!skipped);
        assert_eq!(accesses.len(), 1);
    }
}
