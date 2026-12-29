// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/hashprefix_realtime/ohttp_key_service.{h,cc}`.
//!
//! The service keeps the Oblivious HTTP key for hash-prefix real-time lookups.
//! It fetches the key from the Safe Browsing key hosting endpoint, caches it in
//! memory and in prefs, and answers the callers of [`OhttpKeyService::get_ohttp_key`].
//!
//! Differences from the C++ that come from the port:
//! - C++ reads the global `base::FeatureList` and `base::Time::Now()`. Here the
//!   feature list is shared through [`OhttpKeyServiceDeps::features`], and the
//!   clock is the [`TaskQueue`] that runs the service, which is also a
//!   [`Clock`].
//! - Timers (`OneShotTimer`, `DeadlineTimer`) are tasks posted on the queue,
//!   stopped by cancelling them.
//! - `quiche::ObliviousHttpKeyConfigs` is in no crate. It is the trait
//!   [`ObliviousHttpKeyConfigsParser`], which the caller supplies.
//! - `google_apis::GetAPIKey()` is a build-time value that no crate has. The
//!   caller supplies it as [`OhttpKeyServiceDeps::api_key`], read at each fetch.
//! - The key is binary, so it is a `Vec<u8>`, not a `String`.
//! - The random delay of a server-triggered fetch uses [`SystemRandom`].
//! - The C++ `base::Callback`s bound to a weak pointer are closures that hold a
//!   `Weak` and do nothing once the service is dropped.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::escape::escape_query_param_value;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::strings::{base64_decode, base64_encode, trim_ascii_whitespace};
use chromium_base::task::{TaskId, TaskQueue};
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::token::{Random, SystemRandom};
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_prefs_s2::pref_change_registrar::PrefChangeRegistrar;
use components_prefs_s2::pref_service::PrefService;
use components_safe_browsing_s2::features::{
    HASH_PREFIX_REAL_TIME_LOOKUPS_KEY_FETCH_CUSTOM_HEADER,
    HASH_PREFIX_REAL_TIME_LOOKUPS_KEY_FETCH_KEY_TYPE_HEADER,
    HASH_PREFIX_REAL_TIME_LOOKUPS_KEY_FETCH_URL,
};
use components_safe_browsing_s2::utils::record_http_response_or_error_code;
use components_safe_browsing_s3::hash_realtime_utils::{
    are_ohttp_key_fetches_enabled, get_hash_real_time_selection_configuring_prefs,
};
use components_safe_browsing_s3::safe_browsing_prefs::prefs as sb_prefs;
use components_variations_s2::backoff_operator::BackoffOperator;
use net_base_s2::net_error_list::OK;
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, StringLiteralToHash,
};
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

use crate::http_util::response_code_of;

/// `kMaxKeyResponseSize`: a larger response is not read, since it would be bogus.
const MAX_KEY_RESPONSE_SIZE: usize = 1_048_576;

/// `kKeyFetchApiTimeout`: after this, `GetOhttpKey` calls get `None`.
const KEY_FETCH_API_TIMEOUT: TimeDelta = TimeDelta::from_secs(3);

/// `kKeyFetchNetworkTimeout`: the URL loader times out a key fetch after this.
const KEY_FETCH_NETWORK_TIMEOUT: TimeDelta = TimeDelta::from_secs(30);

/// `kKeyExpirationDuration`: a key older than 3 days is expired.
const KEY_EXPIRATION_DURATION: TimeDelta = TimeDelta::from_days(3);

/// `kKeyCloseToExpirationThreshold`: the async fetch starts this close to expiry.
const KEY_CLOSE_TO_EXPIRATION_THRESHOLD: TimeDelta = TimeDelta::from_days(1);

/// `kAsyncFetchCheckInterval`.
const ASYNC_FETCH_CHECK_INTERVAL: TimeDelta = TimeDelta::from_hours(1);

/// `kAsyncFetchCheckMinInterval`.
const ASYNC_FETCH_CHECK_MIN_INTERVAL: TimeDelta = TimeDelta::from_minutes(1);

/// `kKeyRelatedHttpErrorCode`: the server cannot decrypt the request. See
/// <https://www.ietf.org/archive/id/draft-ietf-ohai-ohttp-02.html#name-server-responsibilities>.
const KEY_RELATED_HTTP_ERROR_CODE: i32 = HttpStatusCode::HTTP_UNPROCESSABLE_CONTENT.0;

/// `kServerTriggeredFetchMaxDelayTimeSec`: the server-triggered fetch waits a
/// random time up to this many seconds, so the server cannot correlate it.
const SERVER_TRIGGERED_FETCH_MAX_DELAY_SEC: i64 = 60;

/// `kNumFailuresToEnforceBackoff`.
const NUM_FAILURES_TO_ENFORCE_BACKOFF: usize = 3;
/// `kMinBackOffResetDurationInSeconds`: 5 minutes.
const MIN_BACKOFF_RESET_DURATION_IN_SECONDS: usize = 5 * 60;
/// `kMaxBackOffResetDurationInSeconds`: 1 day.
const MAX_BACKOFF_RESET_DURATION_IN_SECONDS: usize = 24 * 60 * 60;

/// The text of `kOhttpKeyTrafficAnnotation`.
const OHTTP_KEY_TRAFFIC_ANNOTATION_TEXT: &str = r#"
  semantics {
    sender: "Safe Browsing"
    description:
      "Get the Oblivious HTTP key for hash real time URL check."
    trigger:
      "Periodically fetching the key once every few hours or fetching the key "
      "during hash real time URL check if there is no key available."
    data:
        "A simple GET HTTP request. No user data is included."
    destination: GOOGLE_OWNED_SERVICE
    static_content: true
    internal {
      contacts {
        email: "xinghuilu@chromium.org"
      }
      contacts {
        email: "chrome-counter-abuse-alerts@google.com"
      }
    }
    user_data {
      type: NONE
    }
    last_reviewed: "2023-03-06"
  }
  policy {
    cookies_allowed: NO
    setting:
      "Users can disable Safe Browsing by checking 'No protection' in Chromium "
      "settings under Security > Safe Browsing. The feature is enabled by "
      "default."
    chrome_policy {
      SafeBrowsingProtectionLevel {
        policy_options {mode: MANDATORY}
        SafeBrowsingProtectionLevel: 0
      }
    }
    chrome_policy {
      SafeBrowsingProxiedRealTimeChecksAllowed {
        policy_options {mode: MANDATORY}
        SafeBrowsingProxiedRealTimeChecksAllowed: false
      }
    }
  }
  comments:
      "SafeBrowsingProtectionLevel value of 0 disables fetching this OHTTP "
      "key. A value of 1 or 2 enables the feature. The feature is enabled by "
      "default."
  "#;

/// Histogram names, as in the C++ file.
const HISTOGRAM_HAS_CACHED_KEY: &str = "SafeBrowsing.HPRT.OhttpKeyService.HasCachedKey";
const HISTOGRAM_FETCH_KEY_TRIGGER_REASON: &str =
    "SafeBrowsing.HPRT.OhttpKeyService.FetchKeyTriggerReason";
const HISTOGRAM_BACKOFF_STATE: &str = "SafeBrowsing.HPRT.OhttpKeyService.BackoffState";
const HISTOGRAM_NETWORK_TIME: &str = "SafeBrowsing.HPRT.OhttpKeyService.Network.Time2";
const HISTOGRAM_NETWORK_RESULT: &str = "SafeBrowsing.HPRT.OhttpKeyService.Network.Result";
const HISTOGRAM_RESPONSE_SIZE: &str = "SafeBrowsing.HPRT.OhttpKeyService.ResponseSize";
const HISTOGRAM_NUM_KEYS: &str = "SafeBrowsing.HPRT.OhttpKeyService.NumKeys";
const HISTOGRAM_OUTCOME: &str = "SafeBrowsing.HPRT.OhttpKeyService.Outcome";
const HISTOGRAM_FIRST_LOOKUP_RESPONSE_CODE: &str =
    "SafeBrowsing.HPRT.OhttpKeyService.FirstLookupResponseCodeFromCurrentKey";

/// The callback of [`OhttpKeyService::get_ohttp_key`]. It runs with the key, or
/// with `None` if the service cannot provide a valid key at the moment.
pub type Callback = Box<dyn FnOnce(Option<Vec<u8>>)>;

/// `OhttpKeyService::OhttpKeyAndExpiration`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OhttpKeyAndExpiration {
    /// The key config, in the encoding of the draft (a concatenated list).
    pub key: Vec<u8>,
    pub expiration: Time,
}

/// `OhttpKeyService::FetchTriggerReason`. The values are recorded in logs and
/// must not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum FetchTriggerReason {
    /// The key fetch is triggered during hash real-time lookup because there is
    /// no available cached key.
    DuringHashRealTimeLookup = 0,
    /// The key fetch is triggered asynchronously by the background scheduler.
    AsyncFetch = 1,
    /// The key fetch is triggered because the response from real-time lookup
    /// contains a key related error code.
    KeyRelatedHttpErrorCode = 2,
    /// OBSOLETE: the response from real-time lookup contains a key rotated
    /// header.
    ObsoleteKeyRotatedHeader = 3,
}

/// `OhttpKeyService::FetchOutcome`. The values are recorded in logs and must
/// not be renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i64)]
pub enum FetchOutcome {
    /// The key fetch was successful and the key parsed successfully.
    Success = 0,
    /// The key fetch failed due to a network error.
    NetworkError = 1,
    /// The key fetch succeeded at the network level, but was empty.
    EmptyResponse = 2,
    /// The key fetch succeeded at the network level, but failed to parse.
    InvalidResponse = 3,
    /// The key fetch succeeded at the network level, but there were no keys.
    NoKeys = 4,
}

/// The parser of `quiche::ObliviousHttpKeyConfigs`, which no crate has.
pub trait ObliviousHttpKeyConfigsParser {
    /// `ObliviousHttpKeyConfigs::ParseConcatenatedKeys(data)` followed by
    /// `NumKeys()`: the number of key configs in `data`, or `None` if `data` is
    /// not a valid list of key configs.
    fn parse_concatenated_keys(&self, data: &[u8]) -> Option<usize>;
}

/// What [`OhttpKeyService::new`] takes from the caller.
pub struct OhttpKeyServiceDeps {
    /// The sequence that the service runs on. It is also the clock.
    pub queue: TaskQueue,
    /// The factory for the key fetch. C++ `url_loader_factory`.
    pub url_loader_factory: Rc<dyn URLLoaderFactory>,
    /// The profile prefs. `None` makes the service do nothing, as in the C++
    /// unit tests that pass a null `pref_service`.
    pub pref_service: Option<Rc<PrefService>>,
    /// The local state prefs, which hold the variations country.
    pub local_state: Option<Rc<PrefService>>,
    /// The feature list that the service reads. Shared, so that a change of
    /// features is seen by the service, as the C++ global is.
    pub features: Rc<RefCell<FeatureList>>,
    /// `country_getter`: the country of the device, if known.
    pub country_getter: Box<dyn Fn() -> Option<String>>,
    /// `google_apis::GetAPIKey()`, read at each fetch.
    pub api_key: Box<dyn Fn() -> String>,
    /// The parser of the key configs.
    pub key_configs: Rc<dyn ObliviousHttpKeyConfigsParser>,
    /// The histograms that the service records into.
    pub histograms: Histograms,
}

/// `OhttpKeyService::PendingCallback`: a `GetOhttpKey` call that waits for a
/// response.
struct PendingCallback {
    callback: Callback,
    /// If set, the time at which the callback runs with `None` if no response
    /// has come yet.
    timeout_time: Option<TimeTicks>,
}

/// A timer of the queue: a posted task, kept so that it can be cancelled. Its
/// `Start` stops a timer that is still running, as `base::OneShotTimer` does.
#[derive(Default)]
struct Timer {
    id: Option<TaskId>,
}

impl Timer {
    /// `IsRunning()`: the task has been posted and has not run.
    fn is_running(&self, queue: &TaskQueue) -> bool {
        self.id.is_some_and(|id| queue.is_pending(id))
    }

    /// `Start(delay)`.
    fn start_after(&mut self, queue: &TaskQueue, delay: TimeDelta, task: impl FnOnce() + 'static) {
        self.stop(queue);
        self.id = Some(queue.post_delayed(delay, task));
    }

    /// `Start(deadline)` of a `base::DeadlineTimer`.
    fn start_at(&mut self, queue: &TaskQueue, deadline: TimeTicks, task: impl FnOnce() + 'static) {
        let delay = deadline - queue.now_ticks();
        self.start_after(queue, delay, task);
    }

    /// `Stop()`.
    fn stop(&mut self, queue: &TaskQueue) {
        if let Some(id) = self.id.take() {
            queue.cancel(id);
        }
    }
}

type Shared = Rc<RefCell<Inner>>;

/// The state of the service. It is shared with the tasks and callbacks, which
/// hold a `Weak`.
struct Inner {
    queue: TaskQueue,
    url_loader_factory: Rc<dyn URLLoaderFactory>,
    /// Set iff there is a network request in progress.
    url_loader: Option<Rc<SimpleURLLoader>>,
    /// The `GetOhttpKey` calls that have no response yet, in order.
    pending_callbacks: VecDeque<PendingCallback>,
    pending_callbacks_timer: Timer,
    /// The key cached in memory.
    ohttp_key: Option<OhttpKeyAndExpiration>,
    pref_service: Option<Rc<PrefService>>,
    /// Observes the profile prefs that configure whether the service is enabled.
    pref_change_registrar: PrefChangeRegistrar,
    /// Observes the local state prefs that configure whether the service is enabled.
    local_state_pref_change_registrar: PrefChangeRegistrar,
    features: Rc<RefCell<FeatureList>>,
    /// Whether the service is enabled, as `hash_realtime_utils` decides.
    enabled: bool,
    async_fetch_timer: Timer,
    /// Set when a server-triggered fetch is scheduled, and cleared when it starts.
    server_triggered_fetch_scheduled: bool,
    backoff_operator: BackoffOperator,
    country_getter: Box<dyn Fn() -> Option<String>>,
    /// Whether a lookup response has come with the current key. Used for metrics.
    has_received_lookup_response_from_current_key: bool,
    are_background_lookups_allowed: bool,
    api_key: Box<dyn Fn() -> String>,
    key_configs: Rc<dyn ObliviousHttpKeyConfigsParser>,
    histograms: Histograms,
}

/// `OhttpKeyService`: manages the public key for the Oblivious HTTP requests of
/// hash-prefix real-time lookups. It is a `KeyedService`.
pub struct OhttpKeyService {
    inner: Shared,
}

impl OhttpKeyService {
    /// `OhttpKeyService(url_loader_factory, pref_service, local_state,
    /// country_getter, are_background_lookups_allowed)`.
    pub fn new(deps: OhttpKeyServiceDeps, are_background_lookups_allowed: bool) -> Self {
        let OhttpKeyServiceDeps {
            queue,
            url_loader_factory,
            pref_service,
            local_state,
            features,
            country_getter,
            api_key,
            key_configs,
            histograms,
        } = deps;
        let backoff_operator = BackoffOperator::new(
            queue.clone(),
            NUM_FAILURES_TO_ENFORCE_BACKOFF,
            MIN_BACKOFF_RESET_DURATION_IN_SECONDS,
            MAX_BACKOFF_RESET_DURATION_IN_SECONDS,
        );
        let inner = Rc::new(RefCell::new(Inner {
            queue,
            url_loader_factory,
            url_loader: None,
            pending_callbacks: VecDeque::new(),
            pending_callbacks_timer: Timer::default(),
            ohttp_key: None,
            pref_service: pref_service.clone(),
            pref_change_registrar: PrefChangeRegistrar::default(),
            local_state_pref_change_registrar: PrefChangeRegistrar::default(),
            features,
            enabled: false,
            async_fetch_timer: Timer::default(),
            server_triggered_fetch_scheduled: false,
            backoff_operator,
            country_getter,
            has_received_lookup_response_from_current_key: true,
            are_background_lookups_allowed,
            api_key,
            key_configs,
            histograms,
        }));
        let service = Self { inner };
        // The C++ constructor returns early when there are no prefs.
        let Some(prefs) = pref_service else {
            return service;
        };
        populate_key_from_pref(&service.inner, &prefs);

        let configuring_prefs = get_hash_real_time_selection_configuring_prefs();
        let weak = Rc::downgrade(&service.inner);
        let on_configuring_prefs_changed: Rc<dyn Fn()> = Rc::new(move || {
            if let Some(inner) = weak.upgrade() {
                on_configuring_prefs_changed(&inner);
            }
        });
        {
            let inner = service.inner.borrow();
            inner.pref_change_registrar.init(&prefs);
            for pref in &configuring_prefs.profile_prefs {
                inner
                    .pref_change_registrar
                    .add_closure(pref, on_configuring_prefs_changed.clone());
            }
        }
        if let Some(local_state) = local_state {
            let inner = service.inner.borrow();
            inner.local_state_pref_change_registrar.init(&local_state);
            for pref in &configuring_prefs.local_state_prefs {
                inner
                    .local_state_pref_change_registrar
                    .add_closure(pref, on_configuring_prefs_changed.clone());
            }
        }
        let enabled = compute_enabled(&service.inner, &prefs);
        set_enabled(&service.inner, enabled);
        service
    }

    /// `GetOhttpKey(callback)`. Gets a key for encryption. It may start a key
    /// fetch, unless a valid key is cached or a fetch is in progress. `callback`
    /// runs with the key, or with `None` if the service cannot provide one.
    pub fn get_ohttp_key(&self, callback: Callback) {
        get_ohttp_key(&self.inner, callback);
    }

    /// `NotifyLookupResponse(key, response_code)`. Reports the response of a
    /// lookup that used `key`. A key-related error code starts a key fetch.
    pub fn notify_lookup_response(&self, key: &[u8], response_code: i32) {
        notify_lookup_response(&self.inner, key, response_code);
    }

    /// `set_ohttp_key_for_testing`.
    pub fn set_ohttp_key_for_testing(&self, ohttp_key: OhttpKeyAndExpiration) {
        self.inner.borrow_mut().ohttp_key = Some(ohttp_key);
    }

    /// `get_ohttp_key_for_testing`.
    pub fn get_ohttp_key_for_testing(&self) -> Option<OhttpKeyAndExpiration> {
        self.inner.borrow().ohttp_key.clone()
    }
}

impl KeyedService for OhttpKeyService {
    /// `Shutdown()`: cancels the request, runs the pending callbacks with `None`,
    /// and stops listening to the prefs.
    fn shutdown(&mut self) {
        let (loader, queue) = {
            let mut inner = self.inner.borrow_mut();
            let loader = inner.url_loader.take();
            let queue = inner.queue.clone();
            inner.pending_callbacks_timer.stop(&queue);
            (loader, queue)
        };
        drop(loader);
        notify_pending_callbacks(&self.inner, None);
        let mut inner = self.inner.borrow_mut();
        inner.pref_change_registrar.remove_all();
        inner.local_state_pref_change_registrar.remove_all();
        inner.async_fetch_timer.stop(&queue);
    }
}

/// `GetKeyFetchingUrl()`: the key fetch URL of the feature, with the API key
/// as a query parameter if there is one.
fn get_key_fetching_url(features: &FeatureList, api_key: &str) -> GURL {
    let url = gurl(&HASH_PREFIX_REAL_TIME_LOOKUPS_KEY_FETCH_URL.get_string(features));
    if api_key.is_empty() {
        return url;
    }
    let query = format!(
        "?key={}",
        escape_query_param_value(api_key.as_bytes(), true)
    );
    url.resolve(&Url::default(), query.as_bytes())
}

/// `RecordNetworkTime`: `UmaHistogramCustomTimes`, which records milliseconds.
fn record_network_time(histograms: &Histograms, name: &str, duration: TimeDelta) {
    histograms.record(name, duration.in_millis());
}

/// `OhttpKeyService::ShouldStartAsyncFetch()`: the key is missing, expired, or
/// will soon expire.
fn should_start_async_fetch(inner: &Inner) -> bool {
    let now = inner.queue.now();
    inner
        .ohttp_key
        .as_ref()
        .is_none_or(|key| key.expiration <= now + KEY_CLOSE_TO_EXPIRATION_THRESHOLD)
}

/// `OnConfiguringPrefsChanged()`.
fn on_configuring_prefs_changed(this: &Shared) {
    let enabled = {
        let inner = this.borrow();
        let Some(prefs) = inner.pref_service.clone() else {
            return;
        };
        drop(inner);
        compute_enabled(this, &prefs)
    };
    set_enabled(this, enabled);
}

/// `AreOhttpKeyFetchesEnabled(pref_service, country_getter(),
/// are_background_lookups_allowed)`.
fn compute_enabled(this: &Shared, prefs: &PrefService) -> bool {
    let (features, allowed, country) = {
        let inner = this.borrow();
        (
            inner.features.clone(),
            inner.are_background_lookups_allowed,
            (inner.country_getter)(),
        )
    };
    let features = features.borrow();
    are_ohttp_key_fetches_enabled(prefs, &features, country.as_deref(), allowed)
}

/// `SetEnabled(enable)`.
fn set_enabled(this: &Shared, enable: bool) {
    let (loader, queue) = {
        let mut inner = this.borrow_mut();
        if inner.enabled == enable {
            return;
        }
        inner.enabled = enable;
        if enable {
            let queue = inner.queue.clone();
            drop(inner);
            let weak = Rc::downgrade(this);
            queue.post(move || {
                if let Some(inner) = weak.upgrade() {
                    maybe_start_or_reschedule_async_fetch(&inner);
                }
            });
            return;
        }
        let loader = inner.url_loader.take();
        let queue = inner.queue.clone();
        inner.pending_callbacks_timer.stop(&queue);
        (loader, queue)
    };
    // The request is dropped outside the borrow, since that can run code.
    drop(loader);
    notify_pending_callbacks(this, None);
    this.borrow_mut().async_fetch_timer.stop(&queue);
}

/// `GetOhttpKey(callback)`.
fn get_ohttp_key(this: &Shared, callback: Callback) {
    let (enabled, cached) = {
        let inner = this.borrow();
        let now = inner.queue.now();
        let cached = inner
            .ohttp_key
            .as_ref()
            .filter(|key| key.expiration > now)
            .map(|key| key.key.clone());
        (inner.enabled, cached)
    };
    if !enabled {
        callback(None);
        return;
    }
    // If there is a valid key in memory, use it directly.
    let histograms = this.borrow().histograms.clone();
    histograms.record(HISTOGRAM_HAS_CACHED_KEY, i64::from(cached.is_some()));
    if let Some(key) = cached {
        callback(Some(key));
        return;
    }
    start_fetch(this, callback, FetchTriggerReason::DuringHashRealTimeLookup);
}

/// `NotifyLookupResponse(key, response_code)`.
fn notify_lookup_response(this: &Shared, key: &[u8], response_code: i32) {
    let queue = {
        let mut inner = this.borrow_mut();
        // Skip the server-triggered fetch if the service is disabled, the fetch
        // is already scheduled, the key is already cleared, or the key differs
        // from `key`, which means the lookup is stale.
        let is_current_key = inner.ohttp_key.as_ref().is_some_and(|k| k.key == key);
        if !inner.enabled || inner.server_triggered_fetch_scheduled || !is_current_key {
            return;
        }
        if !inner.has_received_lookup_response_from_current_key {
            inner.histograms.record(
                HISTOGRAM_FIRST_LOOKUP_RESPONSE_CODE,
                i64::from(response_code),
            );
            inner.has_received_lookup_response_from_current_key = true;
        }
        if response_code != KEY_RELATED_HTTP_ERROR_CODE {
            return;
        }
        // The failure is caused by an unrecognized key. This is a hard failure,
        // so the key is cleared immediately.
        inner.ohttp_key = None;
        inner.server_triggered_fetch_scheduled = true;
        inner.queue.clone()
    };
    // Introduce an artificial delay, so the server cannot correlate the key
    // fetch with the original lookup.
    let delay = SystemRandom.int_in(0, SERVER_TRIGGERED_FETCH_MAX_DELAY_SEC as i32);
    let previous_key = key.to_vec();
    let weak = Rc::downgrade(this);
    queue.post_delayed(TimeDelta::from_secs(i64::from(delay)), move || {
        if let Some(inner) = weak.upgrade() {
            maybe_start_server_triggered_fetch(
                &inner,
                previous_key,
                FetchTriggerReason::KeyRelatedHttpErrorCode,
            );
        }
    });
}

/// `StartFetch(callback, trigger_reason)`.
fn start_fetch(this: &Shared, callback: Callback, trigger_reason: FetchTriggerReason) {
    let histograms = this.borrow().histograms.clone();
    histograms.record(HISTOGRAM_FETCH_KEY_TRIGGER_REASON, trigger_reason as i64);
    let in_backoff = this.borrow().backoff_operator.is_in_backoff_mode();
    histograms.record(HISTOGRAM_BACKOFF_STATE, i64::from(in_backoff));
    if in_backoff {
        callback(None);
        return;
    }

    let (queue, deadline) = {
        let mut inner = this.borrow_mut();
        let timeout_time = (trigger_reason == FetchTriggerReason::DuringHashRealTimeLookup)
            .then(|| inner.queue.now_ticks() + KEY_FETCH_API_TIMEOUT);
        inner.pending_callbacks.push_back(PendingCallback {
            callback,
            timeout_time,
        });
        let queue = inner.queue.clone();
        let deadline = timeout_time.filter(|_| !inner.pending_callbacks_timer.is_running(&queue));
        (queue, deadline)
    };
    if let Some(deadline) = deadline {
        let weak = Rc::downgrade(this);
        this.borrow_mut()
            .pending_callbacks_timer
            .start_at(&queue, deadline, move || {
                if let Some(inner) = weak.upgrade() {
                    pending_callbacks_timer_fired(&inner);
                }
            });
    }

    // If there is a URL loader, a request is already in progress. The callback
    // runs when it completes.
    if this.borrow().url_loader.is_some() {
        return;
    }
    let (factory, request, annotation, queue) = {
        let inner = this.borrow();
        let api_key = (inner.api_key)();
        let features = inner.features.borrow();
        let mut request = ResourceRequest {
            url: get_key_fetching_url(&features, &api_key),
            credentials_mode: CredentialsMode::kOmit,
            ..ResourceRequest::default()
        };
        let key_type_header =
            HASH_PREFIX_REAL_TIME_LOOKUPS_KEY_FETCH_KEY_TYPE_HEADER.get_string(&features);
        if !key_type_header.is_empty() {
            request
                .headers
                .set_header(key_type_header.as_bytes(), b"true");
        }
        let custom_header =
            HASH_PREFIX_REAL_TIME_LOOKUPS_KEY_FETCH_CUSTOM_HEADER.get_string(&features);
        if !custom_header.is_empty() {
            // `SplitString` with `TRIM_WHITESPACE` and `SPLIT_WANT_ALL`.
            let parts: Vec<&str> = custom_header
                .split(':')
                .map(trim_ascii_whitespace)
                .collect();
            if let [name, value] = parts.as_slice() {
                request
                    .headers
                    .set_header(name.as_bytes(), value.as_bytes());
            }
        }
        request
            .headers
            .set_header(b"Accept", b"application/ohttp-keys");
        let tag = define_network_traffic_annotation(
            StringLiteralToHash::new("safe_browsing_ohttp_key_fetch"),
            OHTTP_KEY_TRAFFIC_ANNOTATION_TEXT,
        );
        let annotation = MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: tag.unique_id_hash_code as u32,
        };
        (
            inner.url_loader_factory.clone(),
            request,
            annotation,
            inner.queue.clone(),
        )
    };
    let loader = Rc::new(SimpleURLLoader::create(
        queue.clone(),
        Box::new(request),
        annotation,
    ));
    loader.set_timeout_duration(KEY_FETCH_NETWORK_TIMEOUT);
    let request_start_time = queue.now_ticks();
    this.borrow_mut().url_loader = Some(loader.clone());
    let weak = Rc::downgrade(this);
    loader.download_to_string(
        Some(factory),
        Box::new(move |response_body| {
            if let Some(inner) = weak.upgrade() {
                on_url_loader_complete(&inner, request_start_time, response_body);
            }
        }),
        MAX_KEY_RESPONSE_SIZE,
    );
}

/// `OnURLLoaderComplete(request_start_time, response_body)`.
fn on_url_loader_complete(
    this: &Shared,
    request_start_time: TimeTicks,
    response_body: Option<Vec<u8>>,
) {
    let (loader, queue, histograms, key_configs) = {
        let mut inner = this.borrow_mut();
        (
            inner.url_loader.take(),
            inner.queue.clone(),
            inner.histograms.clone(),
            inner.key_configs.clone(),
        )
    };
    // C++ DCHECKs that the loader is set. The loader is kept until this returns,
    // as the C++ `url_loader_.reset()` is done after the reads below.
    let Some(loader) = loader else {
        return;
    };
    let net_error = loader.net_error();
    let response_code = loader.with_response_info(|head| {
        if head.is_some_and(|head| head.headers.is_some()) {
            response_code_of(head)
        } else {
            0
        }
    });

    let request_duration = queue.now_ticks() - request_start_time;
    record_network_time(&histograms, HISTOGRAM_NETWORK_TIME, request_duration);
    record_http_response_or_error_code(
        &histograms,
        HISTOGRAM_NETWORK_RESULT,
        net_error,
        response_code,
    );

    let mut fetched_key: Option<Vec<u8>> = None;
    match response_body {
        Some(body) if net_error == OK && response_code == HttpStatusCode::HTTP_OK.0 => {
            histograms.record(HISTOGRAM_RESPONSE_SIZE, body.len() as i64);
            if body.is_empty() {
                record_outcome(&histograms, FetchOutcome::EmptyResponse);
                record_network_time(
                    &histograms,
                    "SafeBrowsing.HPRT.OhttpKeyService.Network.Time2.Empty",
                    request_duration,
                );
            } else {
                match key_configs.parse_concatenated_keys(&body) {
                    Some(num_keys) => {
                        histograms.record(HISTOGRAM_NUM_KEYS, num_keys as i64);
                        if num_keys > 0 {
                            record_outcome(&histograms, FetchOutcome::Success);
                            histograms.record(
                                "SafeBrowsing.HPRT.OhttpKeyService.ResponseSize.Valid",
                                body.len() as i64,
                            );
                            record_network_time(
                                &histograms,
                                "SafeBrowsing.HPRT.OhttpKeyService.Network.Time2.Success",
                                request_duration,
                            );
                            fetched_key = Some(body);
                        } else {
                            record_outcome(&histograms, FetchOutcome::NoKeys);
                            record_network_time(
                                &histograms,
                                "SafeBrowsing.HPRT.OhttpKeyService.Network.Time2.NoKeys",
                                request_duration,
                            );
                            histograms.record(
                                "SafeBrowsing.HPRT.OhttpKeyService.ResponseSize.NoKeys",
                                body.len() as i64,
                            );
                        }
                    }
                    None => {
                        record_outcome(&histograms, FetchOutcome::InvalidResponse);
                        record_network_time(
                            &histograms,
                            "SafeBrowsing.HPRT.OhttpKeyService.Network.Time2.Invalid",
                            request_duration,
                        );
                        histograms.record(
                            "SafeBrowsing.HPRT.OhttpKeyService.ResponseSize.Invalid",
                            body.len() as i64,
                        );
                    }
                }
            }
        }
        _ => {
            record_outcome(&histograms, FetchOutcome::NetworkError);
            record_network_time(
                &histograms,
                "SafeBrowsing.HPRT.OhttpKeyService.Network.Time2.Failure",
                request_duration,
            );
        }
    }

    let is_key_fetch_successful = fetched_key.is_some();
    if let Some(key) = fetched_key.as_ref() {
        {
            let mut inner = this.borrow_mut();
            let expiration = inner.queue.now() + KEY_EXPIRATION_DURATION;
            inner.ohttp_key = Some(OhttpKeyAndExpiration {
                key: key.clone(),
                expiration,
            });
        }
        store_key_to_pref(this);
        this.borrow_mut()
            .has_received_lookup_response_from_current_key = false;
    }
    {
        let mut inner = this.borrow_mut();
        if is_key_fetch_successful {
            inner.backoff_operator.report_success();
        } else {
            inner.backoff_operator.report_error();
        }
        let queue = inner.queue.clone();
        inner.pending_callbacks_timer.stop(&queue);
    }
    notify_pending_callbacks(this, fetched_key);
    drop(loader);
}

/// Records `FetchOutcome` as `UmaHistogramEnumeration` does.
fn record_outcome(histograms: &Histograms, outcome: FetchOutcome) {
    histograms.record(HISTOGRAM_OUTCOME, outcome as i64);
}

/// `MaybeStartOrRescheduleAsyncFetch()`.
fn maybe_start_or_reschedule_async_fetch(this: &Shared) {
    let (enabled, should_fetch, queue) = {
        let inner = this.borrow();
        (
            inner.enabled,
            should_start_async_fetch(&inner),
            inner.queue.clone(),
        )
    };
    if !enabled {
        return;
    }
    if should_fetch {
        let weak = Rc::downgrade(this);
        start_fetch(
            this,
            Box::new(move |key| {
                if let Some(inner) = weak.upgrade() {
                    on_async_fetch_completed(&inner, key);
                }
            }),
            FetchTriggerReason::AsyncFetch,
        );
    } else {
        let weak = Rc::downgrade(this);
        this.borrow_mut().async_fetch_timer.start_after(
            &queue,
            ASYNC_FETCH_CHECK_INTERVAL,
            move || {
                if let Some(inner) = weak.upgrade() {
                    maybe_start_or_reschedule_async_fetch(&inner);
                }
            },
        );
    }
}

/// `OnAsyncFetchCompleted(ohttp_key)`. The key is not used, since the cache has
/// been updated already.
fn on_async_fetch_completed(this: &Shared, key: Option<Vec<u8>>) {
    if !this.borrow().enabled {
        return;
    }
    let (next_fetch_time, queue) = {
        let inner = this.borrow();
        let next_fetch_time = if key.is_some() {
            ASYNC_FETCH_CHECK_INTERVAL
        } else if inner.backoff_operator.is_in_backoff_mode() {
            // If the fetch failed in backoff mode, retry after the backoff ends.
            inner.backoff_operator.get_backoff_remaining_duration()
        } else {
            // Otherwise retry with the minimum interval.
            ASYNC_FETCH_CHECK_MIN_INTERVAL
        };
        (next_fetch_time, inner.queue.clone())
    };
    let weak = Rc::downgrade(this);
    this.borrow_mut()
        .async_fetch_timer
        .start_after(&queue, next_fetch_time, move || {
            if let Some(inner) = weak.upgrade() {
                maybe_start_or_reschedule_async_fetch(&inner);
            }
        });
}

/// `MaybeStartServerTriggeredFetch(previous_key, trigger_reason)`.
fn maybe_start_server_triggered_fetch(
    this: &Shared,
    previous_key: Vec<u8>,
    trigger_reason: FetchTriggerReason,
) {
    {
        let mut inner = this.borrow_mut();
        inner.server_triggered_fetch_scheduled = false;
        // The key has been updated already, so no fetch is needed.
        if inner
            .ohttp_key
            .as_ref()
            .is_some_and(|key| key.key != previous_key)
        {
            return;
        }
    }
    start_fetch(this, Box::new(|_| {}), trigger_reason);
}

/// `PopulateKeyFromPref()`: populates the cached key from the prefs, if it is
/// unexpired and was fetched from the current URL.
fn populate_key_from_pref(this: &Shared, prefs: &PrefService) {
    let key = prefs.get_string(sb_prefs::SAFE_BROWSING_HASH_REAL_TIME_OHTTP_KEY);
    let expiration_time =
        prefs.get_time(sb_prefs::SAFE_BROWSING_HASH_REAL_TIME_OHTTP_EXPIRATION_TIME);
    let key_fetch_url =
        prefs.get_string(sb_prefs::SAFE_BROWSING_HASH_REAL_TIME_OHTTP_KEY_FETCH_URL);
    let inner = this.borrow();
    let now = inner.queue.now();
    let current_url =
        HASH_PREFIX_REAL_TIME_LOOKUPS_KEY_FETCH_URL.get_string(&inner.features.borrow());
    if !key.is_empty() && expiration_time > now && key_fetch_url == current_url {
        // A key that does not decode is kept as an empty key, as C++ does.
        let decoded_key = base64_decode(&key).unwrap_or_default();
        drop(inner);
        this.borrow_mut().ohttp_key = Some(OhttpKeyAndExpiration {
            key: decoded_key,
            expiration: expiration_time,
        });
    }
}

/// `StoreKeyToPref()`: writes the cached key to the prefs, unless it is missing
/// or expired.
fn store_key_to_pref(this: &Shared) {
    let (prefs, stored, current_url) = {
        let inner = this.borrow();
        let now = inner.queue.now();
        let stored = inner
            .ohttp_key
            .as_ref()
            .filter(|key| key.expiration > now)
            .map(|key| (base64_encode(&key.key), key.expiration));
        let current_url =
            HASH_PREFIX_REAL_TIME_LOOKUPS_KEY_FETCH_URL.get_string(&inner.features.borrow());
        (inner.pref_service.clone(), stored, current_url)
    };
    let (Some(prefs), Some((encoded_key, expiration))) = (prefs, stored) else {
        return;
    };
    prefs.set_string(
        sb_prefs::SAFE_BROWSING_HASH_REAL_TIME_OHTTP_KEY,
        &encoded_key,
    );
    prefs.set_time(
        sb_prefs::SAFE_BROWSING_HASH_REAL_TIME_OHTTP_EXPIRATION_TIME,
        expiration,
    );
    prefs.set_string(
        sb_prefs::SAFE_BROWSING_HASH_REAL_TIME_OHTTP_KEY_FETCH_URL,
        &current_url,
    );
}

/// `NotifyPendingCallbacks(ohttp_key)`: runs every pending callback, in order.
fn notify_pending_callbacks(this: &Shared, ohttp_key: Option<Vec<u8>>) {
    let callbacks: Vec<Callback> = this
        .borrow_mut()
        .pending_callbacks
        .drain(..)
        .map(|pending| pending.callback)
        .collect();
    for callback in callbacks {
        callback(ohttp_key.clone());
    }
}

/// `PendingCallbacksTimerFired()`: runs the pending callbacks whose timeout has
/// passed with `None`, and restarts the timer for the next timeout.
fn pending_callbacks_timer_fired(this: &Shared) {
    let mut timed_out = Vec::new();
    {
        let mut inner = this.borrow_mut();
        let now = inner.queue.now_ticks();
        let mut next_deadline = None;
        let mut index = 0;
        while index < inner.pending_callbacks.len() {
            let Some(timeout_time) = inner.pending_callbacks[index].timeout_time else {
                index += 1;
                continue;
            };
            if now >= timeout_time {
                if let Some(pending) = inner.pending_callbacks.remove(index) {
                    timed_out.push(pending.callback);
                }
                continue;
            }
            next_deadline = Some(timeout_time);
            break;
        }
        if let Some(deadline) = next_deadline {
            let queue = inner.queue.clone();
            let weak = Rc::downgrade(this);
            inner
                .pending_callbacks_timer
                .start_at(&queue, deadline, move || {
                    if let Some(inner) = weak.upgrade() {
                        pending_callbacks_timer_fired(&inner);
                    }
                });
        }
    }
    for callback in timed_out {
        callback(None);
    }
}

#[cfg(test)]
mod tests;
