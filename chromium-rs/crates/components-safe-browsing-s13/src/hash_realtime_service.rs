// Copyright 2023 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/safe_browsing/core/browser/hashprefix_realtime/hash_realtime_service.{h,cc}`.
//!
//! The service implements the backoff logic, the cache logic and the lookup
//! request for hash-prefix real-time lookups. The request is sent over
//! Oblivious HTTP through the network context that the caller supplies.
//!
//! Differences from the C++:
//! - There is no sequence checker. The service lives on one thread, and its
//!   callbacks are `Rc`-based closures that run on the task queue of
//!   [`HashRealTimeDeps::task_queue`].
//! - `base::WeakPtr` is a `Weak` reference to the shared state. The C++
//!   `Shutdown()` invalidates the weak pointers; here the callbacks check the
//!   shutdown flag first and do nothing when it is set.
//! - The process-wide singletons of the C++ (feature list, URL functions,
//!   primitives, suffix list, API key) are fields of [`HashRealTimeDeps`].
//! - The network context is a trait, [`ObliviousHttpNetworkContext`]. A
//!   request sent to it completes on the task queue, as a mojo message does.
//! - The OHTTP key service is a trait, [`OhttpKeyServiceApi`], implemented
//!   for the concrete [`OhttpKeyService`].
//! - The `ObliviousHttpClient` receivers are owned by the service, as in the
//!   C++. A client that is dropped before its completion calls back with
//!   `net::ERR_FAILED` and `ohttp_client_destructed_early == true`.
//! - The OHTTP key config and the key sent to the WebUI are `Vec<u8>`, not
//!   text. The mojom request type keeps `key_config` as a `String`, so the
//!   request is passed as [`OhttpRequest`] instead.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta, TimeTicks};
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::oblivious_http_request::{
    ObliviousHttpClient, ObliviousHttpCompletionResult,
};
use chromium_mojom::url::mojom::url::Url as MojomUrl;
use chromium_proto::components::safe_browsing::core::common::proto::safebrowsingv5::{
    FullHash, FullHash_FullHashDetail, SearchHashesRequest, SearchHashesResponse,
};
use components_feature_engagement_s1::keyed_service::KeyedService;
use components_prefs_s2::threat_enums::SbThreatType;
use components_safe_browsing_s12::ohttp_key_service::OhttpKeyService;
use components_safe_browsing_s2::features::HASH_PREFIX_REAL_TIME_LOOKUPS_RELAY_URL;
use components_safe_browsing_s2::utils::record_http_response_or_error_code;
use components_safe_browsing_s3::hash_realtime_utils;
use components_safe_browsing_s4::sb_protocol_manager_util::{
    get_sb_v5_url_prefix, SbProtocolManagerUtil,
};
use components_safe_browsing_s5::v5_search_hashes_cache::V5SearchHashesCache;
use components_safe_browsing_s5::v5_search_hashes_util::{
    self as v5_util, determine_most_severe_threat, get_resource_url, search_cache, ParseFailure,
};
use components_variations_s2::backoff_operator::BackoffOperator;
use crypto_s1::primitives::Primitives;
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_HTTP_RESPONSE_CODE_FAILURE, OK};
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, StringLiteralToHash,
};
use url_parse_s1::Url as UrlFunctionsValue;
use url_s2::gurl::GURL;

/// `kNumFailuresToEnforceBackoff`.
const NUM_FAILURES_TO_ENFORCE_BACKOFF: usize = 3;
/// `kMinBackOffResetDurationInSeconds`: 5 minutes.
const MIN_BACKOFF_RESET_DURATION_IN_SECONDS: usize = 5 * 60;
/// `kMaxBackOffResetDurationInSeconds`: 30 minutes.
const MAX_BACKOFF_RESET_DURATION_IN_SECONDS: usize = 30 * 60;
/// `kLookupTimeoutDurationInSeconds`.
const LOOKUP_TIMEOUT_DURATION_IN_SECONDS: i64 = 3;

const HTTP_OK: i32 = 200;
const HTTP_METHOD_GET: &str = "GET";

/// `HPRTLookupResponseCallback`: `(is_lookup_successful, sb_threat_type)`.
pub type HprtLookupResponseCallback = Box<dyn FnOnce(bool, Option<SbThreatType>)>;

/// The callback of [`OhttpKeyServiceApi::get_ohttp_key`]: the key, if any.
pub type GetOhttpKeyCallback = Box<dyn FnOnce(Option<Vec<u8>>)>;

/// The part of [`OhttpKeyService`] that the lookup needs. The C++ class
/// `OhttpKeyService` is overridden in tests, so it is a trait here.
pub trait OhttpKeyServiceApi {
    /// `GetOhttpKey`: calls `callback` with the key, or with `None`.
    fn get_ohttp_key(&self, callback: GetOhttpKeyCallback);
    /// `NotifyLookupResponse`.
    fn notify_lookup_response(&self, key: &[u8], response_code: i32);
}

impl OhttpKeyServiceApi for OhttpKeyService {
    fn get_ohttp_key(&self, callback: GetOhttpKeyCallback) {
        OhttpKeyService::get_ohttp_key(self, callback);
    }

    fn notify_lookup_response(&self, key: &[u8], response_code: i32) {
        OhttpKeyService::notify_lookup_response(self, key, response_code);
    }
}

/// The request that the service sends over Oblivious HTTP. See the module
/// comment for why `key_config` is bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct OhttpRequest {
    /// The relay that forwards the request.
    pub relay_url: MojomUrl,
    /// The traffic annotation of the request.
    pub traffic_annotation: MutableNetworkTrafficAnnotationTag,
    /// The request timeout.
    pub timeout_duration: Option<TimeDelta>,
    /// The OHTTP key config.
    pub key_config: Vec<u8>,
    /// The URL of the inner request.
    pub resource_url: MojomUrl,
    /// The HTTP method of the inner request.
    pub method: String,
}

/// The network context that sends the Oblivious HTTP requests. The C++
/// `network::mojom::NetworkContext::GetViaObliviousHttp`.
///
/// `client` is the remote end of the `ObliviousHttpClient` pipe. It is a
/// `Weak` reference, so a client that the service has dropped receives no
/// completion, as a mojo message to a closed pipe does.
pub trait ObliviousHttpNetworkContext {
    /// Sends `request`. The completion, if any, is delivered to `client`.
    fn get_via_oblivious_http(&self, request: OhttpRequest, client: Weak<dyn ObliviousHttpClient>);
}

/// The WebUI delegate: surfaces the lookups on `chrome://safe-browsing`. The
/// C++ nested class `HashRealTimeService::WebUIDelegate`. All methods run on
/// the UI thread.
pub trait WebUiDelegate {
    /// Adds the ping. Returns a token for [`Self::add_to_hprt_lookup_responses`],
    /// or `None` if the response should not be logged.
    fn add_to_hprt_lookup_pings(
        &self,
        inner_request: &mut SearchHashesRequest,
        relay_url_spec: String,
        ohttp_key: Vec<u8>,
    ) -> Option<i32>;

    /// Adds the response for the ping with `token`.
    fn add_to_hprt_lookup_responses(&self, token: i32, response: &mut SearchHashesResponse);
}

/// The values of the `SafeBrowsing.HPRT.OperationOutcome` histogram. The
/// values are persisted to logs. Do not renumber them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum OperationOutcome {
    /// The lookup was successful.
    Success = 0,
    /// Parsing the response to a string failed.
    ParseError = 1,
    /// There was no cache duration in the parsed response.
    NoCacheDurationError = 2,
    /// At least one full hash in the parsed response had the wrong length.
    IncorrectFullHashLengthError = 3,
    /// There was a retriable error.
    RetriableError = 4,
    /// There was an error in the network stack.
    NetworkError = 5,
    /// There was an error in the HTTP response code.
    HttpError = 6,
    /// A branch that the code does not expect to reach was taken.
    NotReached = 7,
    /// The result was found in the local cache.
    ResultInLocalCache = 8,
    /// The service is in backoff mode and therefore cannot perform the request.
    ServiceInBackoffMode = 9,
    /// Fetching the OHTTP key needed for the HPRT network request was
    /// unsuccessful.
    OhttpKeyFetchFailed = 10,
    /// [Deprecated] There is no OHTTP key service.
    DeprecatedNoOhttpKeyService = 11,
}

impl OperationOutcome {
    /// `kMaxValue`.
    pub const MAX_VALUE: OperationOutcome = OperationOutcome::DeprecatedNoOhttpKeyService;

    /// The value that is recorded in the histogram.
    pub fn as_histogram_value(self) -> i64 {
        i64::from(self as i32)
    }
}

/// `SBThreatInfo`: the threat type and the number of full hash matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SbThreatInfo {
    /// The most severe threat type.
    pub threat_type: SbThreatType,
    /// The number of full hash details that are relevant and match the URL.
    pub num_full_hash_matches: i32,
}

/// The objects that the service uses but does not own. They are the C++
/// process-wide objects and singletons.
pub struct HashRealTimeDeps {
    /// The feature list, for the relay URL and the URL checks.
    pub features: FeatureList,
    /// The histogram sink.
    pub histograms: Histograms,
    /// The primitives for the hashes of the URL.
    pub primitives: Rc<dyn Primitives>,
    /// The public suffix list for the hashes of the URL.
    pub suffix_set: Rc<dyn SuffixSet>,
    /// The URL functions, for parsing the relay and resource URLs.
    pub url_functions: UrlFunctionsValue<'static>,
    /// The queue that runs the callbacks, the backoff timer and the posts.
    pub task_queue: TaskQueue,
    /// The API key appended to the request URL. Empty if there is none.
    pub api_key: String,
}

/// The state that the callbacks update. The C++ members of the service.
struct Inner {
    /// Cache entries; `None` after `Shutdown()`, as in the C++.
    cache: Option<Rc<RefCell<V5SearchHashesCache>>>,
    /// The key service; `None` after `Shutdown()`.
    ohttp_key_service: Option<Rc<dyn OhttpKeyServiceApi>>,
    /// The clients of the requests that have not yet completed.
    ohttp_client_receivers: Vec<Rc<ObliviousHttpClientImpl>>,
    /// Helper object that manages backoff state.
    backoff_operator: BackoffOperator,
    /// Details about the operation outcome when the service entered backoff.
    outcome_details_when_entered_backoff: Option<BackoffDetails>,
    /// Set by `Shutdown()`. `StartLookup()` returns early when it is set.
    is_shutdown: bool,
}

/// `BackoffDetails`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BackoffDetails {
    operation_outcome: OperationOutcome,
    net_error: i32,
    response_code: i32,
}

/// The state that is set once and read by everything.
struct Shared {
    deps: HashRealTimeDeps,
    /// `get_network_context_`.
    get_network_context: Rc<dyn Fn() -> Rc<dyn ObliviousHttpNetworkContext>>,
    /// `webui_delegate_`, may be absent.
    webui_delegate: Option<Rc<dyn WebUiDelegate>>,
    /// `profile_mode_suffix_`. Never empty.
    profile_mode_suffix: String,
}

/// The weak reference that the callbacks hold. The C++ `base::WeakPtr`.
#[derive(Clone)]
pub struct HashRealTimeWeakPtr {
    inner: Weak<RefCell<Inner>>,
    shared: Weak<Shared>,
}

impl HashRealTimeWeakPtr {
    /// Returns the service, or `None` if it was destroyed.
    ///
    /// After `Shutdown()` this returns `None`, as the C++ invalidates the weak
    /// pointers in `Shutdown()`.
    pub fn upgrade(&self) -> Option<HashRealTimeService> {
        let inner = self.inner.upgrade()?;
        if inner.borrow().is_shutdown {
            return None;
        }
        Some(HashRealTimeService {
            inner,
            shared: self.shared.upgrade()?,
        })
    }
}

/// The hash-prefix real-time lookup service. `HashRealTimeService` in the C++.
pub struct HashRealTimeService {
    inner: Rc<RefCell<Inner>>,
    shared: Rc<Shared>,
}

/// `HashRealTimeService::CanCheckUrl`.
pub fn can_check_url(
    url_functions: &UrlFunctionsValue<'static>,
    histograms: &Histograms,
    url: &GURL,
) -> bool {
    if V5SearchHashesCache::has_artificial_cached_url() {
        return true;
    }
    hash_realtime_utils::can_check_url(url_functions, histograms, url)
}

/// `HashRealTimeService::GetTrafficAnnotationTagForOhttp`.
fn traffic_annotation_tag_for_ohttp() -> MutableNetworkTrafficAnnotationTag {
    let tag = define_network_traffic_annotation(
        StringLiteralToHash::new("safe_browsing_hashprefix_realtime_lookup_ohttp"),
        OHTTP_TRAFFIC_ANNOTATION_TEXT,
    );
    MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: tag.unique_id_hash_code as u32,
    }
}

/// The current time of the queue, which is the clock of the service.
fn now_ticks(queue: &TaskQueue) -> TimeTicks {
    queue.now_ticks()
}

/// `now - earlier`.
fn elapsed(now: TimeTicks, earlier: TimeTicks) -> TimeDelta {
    now.since_origin() - earlier.since_origin()
}

/// The text of the traffic annotation of the OHTTP request.
const OHTTP_TRAFFIC_ANNOTATION_TEXT: &str = r#"
  semantics {
    sender: "Safe Browsing"
    description:
      "When Safe Browsing can't detect that a URL is safe based on its "
      "local database, it sends partial hashes of the URL to Google to check "
      "whether to show a warning to the user. These partial hashes do not "
      "expose the URL to Google. The partial hashes are sent to a proxy via "
      "Oblivious HTTP first and then relayed to Google. The source of the "
      "requests (e.g. IP address) is anonymized to Google."
    trigger:
      "When a main frame URL fails to match the local hash-prefix "
      "database of known safe URLs and a valid result from a prior "
      "lookup is not already cached, this will be sent."
    data:
        "The 32-bit hash prefixes of the URL that did not match the local "
        " safelist. The URL itself is not sent."
    destination: PROXIED_GOOGLE_OWNED_SERVICE
    internal {
      contacts {
        email: "thefrog@chromium.org"
      }
      contacts {
        email: "chrome-counter-abuse-alerts@google.com"
      }
    }
    user_data {
      type: NONE
    }
    last_reviewed: "2023-04-20"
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
      SafeBrowsingEnabled {
        policy_options {mode: MANDATORY}
        SafeBrowsingEnabled: false
      }
    }
    chrome_policy {
      SafeBrowsingProxiedRealTimeChecksAllowed {
        policy_options {mode: MANDATORY}
        SafeBrowsingProxiedRealTimeChecksAllowed: false
      }
    }
    deprecated_policies: "SafeBrowsingEnabled"
  })"#;

/// `ObliviousHttpClient` of the C++ anonymous namespace. It forwards the
/// completion to `callback`. If it is dropped before a completion, it calls
/// `callback` with an empty body, `net::ERR_FAILED` and `destructed_early`.
struct ObliviousHttpClientImpl {
    state: RefCell<ClientState>,
    histograms: Histograms,
}

/// The completion callback: `(response_body, net_error, response_code,
/// ohttp_client_destructed_early)`.
type OnCompletedCallback = Box<dyn FnOnce(Option<Vec<u8>>, i32, i32, bool)>;

struct ClientState {
    called: bool,
    callback: Option<OnCompletedCallback>,
}

impl ObliviousHttpClientImpl {
    fn new(histograms: Histograms, callback: OnCompletedCallback) -> Self {
        Self {
            state: RefCell::new(ClientState {
                called: false,
                callback: Some(callback),
            }),
            histograms,
        }
    }

    /// True once `on_completed` has been called.
    fn is_completed(&self) -> bool {
        self.state.borrow().called
    }
}

impl ObliviousHttpClient for ObliviousHttpClientImpl {
    fn on_completed(&self, status: ObliviousHttpCompletionResult) {
        // The C++ calls `mojo::ReportBadMessage` for a second call, which
        // closes the pipe. Then the destructor runs with `called_` set, so no
        // callback runs. Here the second call is ignored in the same way.
        let (callback, response_body, net_error, response_code, suffix) = {
            let mut state = self.state.borrow_mut();
            if state.called {
                return;
            }
            state.called = true;
            let callback = state.callback.take();
            match status {
                ObliviousHttpCompletionResult::NetError(net_error) => {
                    (callback, None, net_error, 0, "NetErrorResult")
                }
                ObliviousHttpCompletionResult::OuterResponseErrorCode(code) => (
                    callback,
                    None,
                    ERR_HTTP_RESPONSE_CODE_FAILURE,
                    code,
                    "OuterResponseResult",
                ),
                ObliviousHttpCompletionResult::InnerResponse(response) => {
                    if response.response_code != HTTP_OK {
                        (
                            callback,
                            None,
                            ERR_HTTP_RESPONSE_CODE_FAILURE,
                            response.response_code,
                            "InnerResponseResult",
                        )
                    } else {
                        (
                            callback,
                            Some(response.response_body),
                            OK,
                            HTTP_OK,
                            "InnerResponseResult",
                        )
                    }
                }
            }
        };
        record_http_response_or_error_code(
            &self.histograms,
            &format!("SafeBrowsing.HPRT.Network.{suffix}"),
            net_error,
            response_code,
        );
        if let Some(callback) = callback {
            callback(response_body, net_error, response_code, false);
        }
    }
}

impl Drop for ObliviousHttpClientImpl {
    fn drop(&mut self) {
        let state = self.state.get_mut();
        if state.called {
            return;
        }
        if let Some(callback) = state.callback.take() {
            callback(None, ERR_FAILED, 0, true);
        }
    }
}

/// The completer: calls the response callback once, on the task queue of the
/// lookup initiator. The C++ `LookupCompleter`.
struct LookupCompleter {
    is_call_complete: bool,
    response_callback: Option<HprtLookupResponseCallback>,
    response_callback_task_runner: TaskQueue,
    histograms: Histograms,
    profile_mode_suffix: String,
}

impl LookupCompleter {
    fn new(
        response_callback: HprtLookupResponseCallback,
        response_callback_task_runner: TaskQueue,
        histograms: Histograms,
        profile_mode_suffix: String,
    ) -> Self {
        Self {
            is_call_complete: false,
            response_callback: Some(response_callback),
            response_callback_task_runner,
            histograms,
            profile_mode_suffix,
        }
    }

    /// `CompleteLookup`. Panics if it is called twice, as the C++ CHECK does.
    fn complete_lookup(
        &mut self,
        is_lookup_successful: bool,
        sb_threat_type: Option<SbThreatType>,
        operation_outcome: OperationOutcome,
    ) {
        assert!(!self.is_call_complete, "CompleteLookup called twice");
        self.is_call_complete = true;
        self.histograms.record(
            "SafeBrowsing.HPRT.OperationOutcome",
            operation_outcome.as_histogram_value(),
        );
        self.histograms.record(
            &format!(
                "SafeBrowsing.HPRT.OperationOutcome.{}",
                self.profile_mode_suffix
            ),
            operation_outcome.as_histogram_value(),
        );
        if let Some(callback) = self.response_callback.take() {
            self.response_callback_task_runner.post(move || {
                callback(is_lookup_successful, sb_threat_type);
            });
        }
    }
}

impl HashRealTimeService {
    /// Constructs a service. `profile_mode_suffix` is a suffix indicating the
    /// profile mode (e.g. "Regular", "Incognito" or "Guest") for some logs,
    /// and must not be empty.
    ///
    /// # Panics
    ///
    /// Panics if `profile_mode_suffix` is empty, as the C++ CHECK does.
    pub fn new(
        deps: HashRealTimeDeps,
        get_network_context: Rc<dyn Fn() -> Rc<dyn ObliviousHttpNetworkContext>>,
        cache: Option<Rc<RefCell<V5SearchHashesCache>>>,
        ohttp_key_service: Option<Rc<dyn OhttpKeyServiceApi>>,
        webui_delegate: Option<Rc<dyn WebUiDelegate>>,
        profile_mode_suffix: &str,
    ) -> Self {
        assert!(!profile_mode_suffix.is_empty());
        let backoff_operator = BackoffOperator::new(
            deps.task_queue.clone(),
            NUM_FAILURES_TO_ENFORCE_BACKOFF,
            MIN_BACKOFF_RESET_DURATION_IN_SECONDS,
            MAX_BACKOFF_RESET_DURATION_IN_SECONDS,
        );
        Self {
            inner: Rc::new(RefCell::new(Inner {
                cache,
                ohttp_key_service,
                ohttp_client_receivers: Vec::new(),
                backoff_operator,
                outcome_details_when_entered_backoff: None,
                is_shutdown: false,
            })),
            shared: Rc::new(Shared {
                deps,
                get_network_context,
                webui_delegate,
                profile_mode_suffix: profile_mode_suffix.to_string(),
            }),
        }
    }

    /// `GetWeakPtr`.
    pub fn get_weak_ptr(&self) -> HashRealTimeWeakPtr {
        HashRealTimeWeakPtr {
            inner: Rc::downgrade(&self.inner),
            shared: Rc::downgrade(&self.shared),
        }
    }

    /// `StartLookup`: starts the lookup for `url`, and calls
    /// `response_callback` on `callback_task_runner` when the response is
    /// received.
    pub fn start_lookup(
        &self,
        url: &GURL,
        response_callback: HprtLookupResponseCallback,
        callback_task_runner: TaskQueue,
    ) {
        let completer = LookupCompleter::new(
            response_callback,
            callback_task_runner,
            self.shared.deps.histograms.clone(),
            self.shared.profile_mode_suffix.clone(),
        );
        self.start_lookup_internal(url, completer);
    }

    /// `Shutdown`: stops the lookups, and clears the cache and the key
    /// service, which the service does not own.
    pub fn shutdown(&self) {
        let mut inner = self.inner.borrow_mut();
        inner.is_shutdown = true;
        inner.cache = None;
        inner.ohttp_key_service = None;
    }

    /// Drops the clients of the requests that have not completed, so that
    /// each calls back with `ohttp_client_destructed_early`. The C++
    /// `ohttp_client_receivers_.Clear()`, used by the tests.
    #[cfg(test)]
    fn clear_ohttp_client_receivers_for_testing(&self) {
        let receivers = std::mem::take(&mut self.inner.borrow_mut().ohttp_client_receivers);
        drop(receivers);
    }

    /// `StartLookupInternal`.
    fn start_lookup_internal(&self, url: &GURL, completer: LookupCompleter) {
        let mut completer = Box::new(completer);
        debug_assert!(url.is_valid());

        // If `Shutdown` has been called, return early.
        if self.inner.borrow().is_shutdown {
            return;
        }

        let deps = &self.shared.deps;
        // Search local cache.
        let mut hash_prefixes_to_request: Vec<Vec<u8>> = Vec::new();
        let mut cached_full_hashes: Vec<FullHash> = Vec::new();
        let cache = self.inner.borrow().cache.clone();
        let hash_prefixes_set = get_hash_prefixes_set(&self.shared, url);
        let started = now_ticks(&deps.task_queue);
        {
            let cache_guard = cache.as_ref().map(|cache| cache.borrow());
            search_cache(
                cache_guard.as_deref(),
                &hash_prefixes_set,
                &mut hash_prefixes_to_request,
                &mut cached_full_hashes,
            );
        }
        deps.histograms.record(
            "SafeBrowsing.HPRT.GetCache.Time",
            elapsed(now_ticks(&deps.task_queue), started).in_millis(),
        );
        deps.histograms.record(
            "SafeBrowsing.HPRT.CacheHitAllPrefixes",
            i64::from(hash_prefixes_to_request.is_empty()),
        );
        // If all the prefixes are in the cache, no need to send a request.
        if hash_prefixes_to_request.is_empty() {
            let sb_threat_info = determine_sb_threat_info(&self.shared, url, &cached_full_hashes);
            log_threat_info_size(&deps.histograms, sb_threat_info.num_full_hash_matches);
            completer.complete_lookup(
                true,
                Some(sb_threat_info.threat_type),
                OperationOutcome::ResultInLocalCache,
            );
            return;
        }

        // If the service is in backoff mode, don't send a request.
        let in_backoff = self.inner.borrow().backoff_operator.is_in_backoff_mode();
        deps.histograms
            .record("SafeBrowsing.HPRT.BackoffState", i64::from(in_backoff));
        if in_backoff {
            let details = self.inner.borrow().outcome_details_when_entered_backoff;
            let Some(details) = details else {
                // The C++ CHECKs that the details are set in backoff mode.
                panic!("backoff mode without the details of the entry");
            };
            deps.histograms.record(
                "SafeBrowsing.HPRT.BackoffEnabled.OperationOutcome.WhenEnteredBackoff",
                details.operation_outcome.as_histogram_value(),
            );
            record_http_response_or_error_code(
                &deps.histograms,
                "SafeBrowsing.HPRT.BackoffEnabled.Network.Result.WhenEnteredBackoff",
                details.net_error,
                details.response_code,
            );
            completer.complete_lookup(false, None, OperationOutcome::ServiceInBackoffMode);
            return;
        }

        // Prepare request.
        let request = SearchHashesRequest {
            hash_prefixes: hash_prefixes_to_request.clone(),
            unknown_fields: Vec::new(),
        };
        deps.histograms.record(
            "SafeBrowsing.HPRT.Request.CountOfPrefixes",
            hash_prefixes_to_request.len() as i64,
        );

        // Send OHTTP request.
        let Some(key_service) = self.inner.borrow().ohttp_key_service.clone() else {
            // Only reached after `Shutdown`, which returned above.
            return;
        };
        let weak = self.get_weak_ptr();
        let url = url.clone();
        let request_start_time = now_ticks(&deps.task_queue);
        key_service.get_ohttp_key(Box::new(move |key| {
            if let Some(service) = weak.upgrade() {
                service.on_get_ohttp_key(
                    request,
                    &url,
                    hash_prefixes_to_request,
                    cached_full_hashes,
                    request_start_time,
                    *completer,
                    key,
                );
            }
        }));
    }

    /// `OnGetOhttpKey`.
    #[allow(clippy::too_many_arguments)]
    fn on_get_ohttp_key(
        &self,
        mut request: SearchHashesRequest,
        url: &GURL,
        hash_prefixes_in_request: Vec<Vec<u8>>,
        result_full_hashes: Vec<FullHash>,
        request_start_time: TimeTicks,
        mut lookup_completer: LookupCompleter,
        key: Option<Vec<u8>>,
    ) {
        let deps = &self.shared.deps;
        deps.histograms
            .record("SafeBrowsing.HPRT.HasOhttpKey", i64::from(key.is_some()));
        let Some(key) = key else {
            lookup_completer.complete_lookup(false, None, OperationOutcome::OhttpKeyFetchFailed);
            return;
        };

        // Construct OHTTP request.
        let relay_url_spec = HASH_PREFIX_REAL_TIME_LOOKUPS_RELAY_URL.get_string(&deps.features);
        let relay_url = GURL::from_bytes(&deps.url_functions, relay_url_spec.as_bytes());
        let resource_url_spec = get_resource_url(&request, &get_sb_v5_url_prefix(), &deps.api_key);
        let resource_url = GURL::from_bytes(&deps.url_functions, resource_url_spec.as_bytes());
        let ohttp_request = OhttpRequest {
            relay_url: MojomUrl {
                url: spec_string(&relay_url),
            },
            traffic_annotation: traffic_annotation_tag_for_ohttp(),
            timeout_duration: Some(TimeDelta::from_secs(LOOKUP_TIMEOUT_DURATION_IN_SECONDS)),
            key_config: key.clone(),
            resource_url: MojomUrl {
                url: spec_string(&resource_url),
            },
            method: HTTP_METHOD_GET.to_string(),
        };

        // The C++ binds `base::TimeTicks::Now()` when the completion callback
        // is created, which is before the request is sent. That is the start
        // of the hash request.
        let hash_request_start_time = now_ticks(&deps.task_queue);
        // The token is set after the request is sent, as the C++ does, and
        // it is read when the completion arrives.
        let webui_delegate_token = Rc::new(Cell::new(None::<i32>));
        let client = Rc::new(ObliviousHttpClientImpl::new(deps.histograms.clone(), {
            let weak = self.get_weak_ptr();
            let url = url.clone();
            let token = Rc::clone(&webui_delegate_token);
            let ohttp_key = key.clone();
            Box::new(move |response_body, net_error, response_code, early| {
                if let Some(service) = weak.upgrade() {
                    service.on_ohttp_complete(
                        &url,
                        hash_prefixes_in_request,
                        result_full_hashes,
                        request_start_time,
                        hash_request_start_time,
                        lookup_completer,
                        ohttp_key,
                        token.get(),
                        response_body,
                        net_error,
                        response_code,
                        early,
                    );
                }
            })
        }));
        let network_context = (self.shared.get_network_context)();
        let client_dyn: Rc<dyn ObliviousHttpClient> = client.clone();
        network_context.get_via_oblivious_http(ohttp_request, Rc::downgrade(&client_dyn));
        // The following WebUI call logs this HPRT lookup request on any open
        // `chrome://safe-browsing` pages.
        if let Some(delegate) = &self.shared.webui_delegate {
            webui_delegate_token.set(delegate.add_to_hprt_lookup_pings(
                &mut request,
                relay_url_spec.to_string(),
                key,
            ));
        }
        // The `ohttp_client_receivers_` set keeps the client alive until its
        // completion. Completed clients are removed here, as their pipe closes.
        let completed = {
            let mut inner = self.inner.borrow_mut();
            let (done, pending): (Vec<_>, Vec<_>) =
                std::mem::take(&mut inner.ohttp_client_receivers)
                    .into_iter()
                    .partition(|c| c.is_completed());
            inner.ohttp_client_receivers = pending;
            inner.ohttp_client_receivers.push(client);
            done
        };
        drop(completed);
    }

    /// `OnOhttpComplete`.
    #[allow(clippy::too_many_arguments)]
    fn on_ohttp_complete(
        &self,
        url: &GURL,
        hash_prefixes_in_request: Vec<Vec<u8>>,
        result_full_hashes: Vec<FullHash>,
        key_request_start_time: TimeTicks,
        hash_request_start_time: TimeTicks,
        lookup_completer: LookupCompleter,
        ohttp_key: Vec<u8>,
        webui_delegate_token: Option<i32>,
        response_body: Option<Vec<u8>>,
        net_error: i32,
        response_code: i32,
        ohttp_client_destructed_early: bool,
    ) {
        let key_service = self.inner.borrow().ohttp_key_service.clone();
        if let Some(key_service) = key_service {
            key_service.notify_lookup_response(&ohttp_key, response_code);
        }
        let response_body = response_body.unwrap_or_default();
        self.on_url_loader_complete(
            url,
            hash_prefixes_in_request,
            result_full_hashes,
            key_request_start_time,
            hash_request_start_time,
            lookup_completer,
            response_body,
            net_error,
            response_code,
            webui_delegate_token,
            ohttp_client_destructed_early,
        );
    }

    /// `OnURLLoaderComplete`.
    #[allow(clippy::too_many_arguments)]
    fn on_url_loader_complete(
        &self,
        url: &GURL,
        hash_prefixes_in_request: Vec<Vec<u8>>,
        mut result_full_hashes: Vec<FullHash>,
        key_request_start_time: TimeTicks,
        hash_request_start_time: TimeTicks,
        mut lookup_completer: LookupCompleter,
        response_body: Vec<u8>,
        net_error: i32,
        response_code: i32,
        webui_delegate_token: Option<i32>,
        ohttp_client_destructed_early: bool,
    ) {
        let deps = &self.shared.deps;
        let now = now_ticks(&deps.task_queue);
        let full_request_duration = elapsed(now, key_request_start_time);
        deps.histograms.record(
            "SafeBrowsing.HPRT.Network.Time",
            full_request_duration.in_millis(),
        );
        let hash_request_duration = elapsed(now, hash_request_start_time);
        deps.histograms.record(
            "SafeBrowsing.HPRT.Network.Time.Hash",
            hash_request_duration.in_millis(),
        );
        if net_error == OK && response_code == HTTP_OK && !response_body.is_empty() {
            deps.histograms.record(
                "SafeBrowsing.HPRT.Network.Time.Success",
                full_request_duration.in_millis(),
            );
            deps.histograms.record(
                "SafeBrowsing.HPRT.Network.Time.Hash.Success",
                hash_request_duration.in_millis(),
            );
        } else {
            deps.histograms.record(
                "SafeBrowsing.HPRT.Network.Time.Failure",
                full_request_duration.in_millis(),
            );
            deps.histograms.record(
                "SafeBrowsing.HPRT.Network.Time.Hash.Failure",
                hash_request_duration.in_millis(),
            );
        }
        record_http_response_or_error_code(
            &deps.histograms,
            "SafeBrowsing.HPRT.Network.Result",
            net_error,
            response_code,
        );
        if net_error == ERR_FAILED {
            deps.histograms.record(
                "SafeBrowsing.HPRT.FailedNetResultIsFromEarlyOhttpClientDestruct",
                i64::from(ohttp_client_destructed_early),
            );
        }

        let response = self.parse_response_and_update_backoff(
            net_error,
            response_code,
            response_body,
            &hash_prefixes_in_request,
        );
        let mut sb_threat_type = None;
        let is_lookup_successful = response.is_ok();
        let mut response = response;
        if let Ok(response) = response.as_mut() {
            let cache = self.inner.borrow().cache.clone();
            if let Some(cache) = cache {
                cache.borrow_mut().cache_search_hashes_response(
                    &hash_prefixes_in_request,
                    &response.full_hashes,
                    response.cache_duration(),
                );
            }

            // Merge together the results from the cache and from the response.
            result_full_hashes.extend(response.full_hashes.iter().cloned());
            let sb_threat_info = determine_sb_threat_info(&self.shared, url, &result_full_hashes);
            sb_threat_type = Some(sb_threat_info.threat_type);
            log_threat_info_size(&deps.histograms, sb_threat_info.num_full_hash_matches);
        }

        let outcome = match &response {
            Ok(_) => OperationOutcome::Success,
            Err(outcome) => *outcome,
        };
        lookup_completer.complete_lookup(is_lookup_successful, sb_threat_type, outcome);
        if let (Some(delegate), Some(token), Ok(response)) = (
            self.shared.webui_delegate.as_ref(),
            webui_delegate_token,
            response.as_mut(),
        ) {
            // The following WebUI call logs this HPRT lookup response on any
            // open `chrome://safe-browsing` pages.
            delegate.add_to_hprt_lookup_responses(token, response);
        }
    }

    /// `ParseResponseAndUpdateBackoff`.
    fn parse_response_and_update_backoff(
        &self,
        net_error: i32,
        response_code: i32,
        response_body: Vec<u8>,
        requested_hash_prefixes: &[Vec<u8>],
    ) -> Result<SearchHashesResponse, OperationOutcome> {
        let response = self.parse_response(
            net_error,
            response_code,
            &response_body,
            requested_hash_prefixes,
        );
        let mut inner = self.inner.borrow_mut();
        match &response {
            Ok(_) => {
                inner.backoff_operator.report_success();
                inner.outcome_details_when_entered_backoff = None;
            }
            Err(outcome) if *outcome != OperationOutcome::RetriableError => {
                let newly_in_backoff_mode = inner.backoff_operator.report_error();
                if newly_in_backoff_mode {
                    let histograms = &self.shared.deps.histograms;
                    record_http_response_or_error_code(
                        histograms,
                        "SafeBrowsing.HPRT.Network.Result.WhenEnteringBackoff",
                        net_error,
                        response_code,
                    );
                    histograms.record(
                        "SafeBrowsing.HPRT.OperationOutcome.WhenEnteringBackoff",
                        outcome.as_histogram_value(),
                    );
                    inner.outcome_details_when_entered_backoff = Some(BackoffDetails {
                        operation_outcome: *outcome,
                        net_error,
                        response_code,
                    });
                }
            }
            Err(_) => {}
        }
        response
    }

    /// `ParseResponse`. Maps each failure of the parser to its outcome.
    fn parse_response(
        &self,
        net_error: i32,
        response_code: i32,
        response_body: &[u8],
        requested_hash_prefixes: &[Vec<u8>],
    ) -> Result<SearchHashesResponse, OperationOutcome> {
        let parse_info = v5_util::parse_response(
            net_error,
            response_code,
            response_body,
            requested_hash_prefixes,
        );
        let parse_info = match parse_info {
            Ok(info) => info,
            Err(failure) => {
                return Err(match failure {
                    ParseFailure::NetworkError => OperationOutcome::NetworkError,
                    ParseFailure::HttpError => OperationOutcome::HttpError,
                    ParseFailure::RetriableError => OperationOutcome::RetriableError,
                    ParseFailure::ParseError => OperationOutcome::ParseError,
                    ParseFailure::NoCacheDurationError => OperationOutcome::NoCacheDurationError,
                    ParseFailure::IncorrectFullHashLengthError => {
                        OperationOutcome::IncorrectFullHashLengthError
                    }
                });
            }
        };
        self.shared.deps.histograms.record(
            "SafeBrowsing.HPRT.FoundUnmatchedFullHashes",
            i64::from(parse_info.found_unmatched_full_hashes),
        );
        Ok(parse_info.response)
    }
}

impl KeyedService for HashRealTimeService {
    /// `Shutdown`, as the KeyedService hook.
    fn shutdown(&mut self) {
        HashRealTimeService::shutdown(self);
    }
}

/// `GetHashPrefixesSet`: the hash prefixes of the lookup expressions of `url`.
fn get_hash_prefixes_set(shared: &Shared, url: &GURL) -> BTreeSet<Vec<u8>> {
    let mut full_hashes = Vec::new();
    SbProtocolManagerUtil::url_to_full_hashes(
        &shared.deps.features,
        shared.deps.primitives.as_ref(),
        url,
        &mut full_hashes,
        shared.deps.suffix_set.as_ref(),
    );
    full_hashes
        .iter()
        .map(|full_hash| SbProtocolManagerUtil::get_hash_prefix(full_hash))
        .collect()
}

/// `DetermineSBThreatInfo`: the most severe threat among the results that
/// match the full hashes of `url`.
fn determine_sb_threat_info(
    shared: &Shared,
    url: &GURL,
    result_full_hashes: &[FullHash],
) -> SbThreatInfo {
    let mut url_full_hashes_vector = Vec::new();
    SbProtocolManagerUtil::url_to_full_hashes(
        &shared.deps.features,
        shared.deps.primitives.as_ref(),
        url,
        &mut url_full_hashes_vector,
        shared.deps.suffix_set.as_ref(),
    );
    let url_full_hashes: BTreeSet<Vec<u8>> = url_full_hashes_vector.into_iter().collect();

    let mut filtered_details: Vec<&FullHash_FullHashDetail> = Vec::new();
    for matched in result_full_hashes {
        if !url_full_hashes.contains(&matched.full_hash) {
            // Filter out result full hashes that don't match the full hashes of
            // our URL.
            continue;
        }
        for detail in &matched.full_hash_details {
            if hash_realtime_utils::is_hash_detail_relevant(detail) {
                // Filter out result full hash details that are not relevant for
                // HPRT lookups.
                filtered_details.push(detail);
            }
        }
    }

    let result = determine_most_severe_threat(&filtered_details);
    SbThreatInfo {
        threat_type: result.threat_type,
        num_full_hash_matches: filtered_details.len() as i32,
    }
}

/// `LogThreatInfoSize`.
fn log_threat_info_size(histograms: &Histograms, num_full_hash_matches: i32) {
    histograms.record(
        "SafeBrowsing.HPRT.ThreatInfoSize",
        i64::from(num_full_hash_matches),
    );
}

/// The spec of a URL as a string. Canonical specs are ASCII.
fn spec_string(url: &GURL) -> String {
    String::from_utf8_lossy(url.spec()).into_owned()
}

#[cfg(test)]
mod tests;
