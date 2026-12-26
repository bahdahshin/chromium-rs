// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/optimization_guide/core/hints/hints_fetcher.h` and
//! `hints_fetcher.cc`.
//!
//! The C++ sends the request with `network::SimpleURLLoader`, which lives in the
//! network service and has no Rust port here. The request goes through the
//! [`HintsFetchTransport`] trait instead. A transport starts the request and
//! calls back once with the body and the status. Dropping the returned
//! [`InFlightHintsFetch`] cancels the request, as destroying the C++ loader does.
//! The completion must not run inside `start`, since the fetcher stores the
//! in-flight handle only after `start` returns.
//!
//! The C++ `HintsFetcher` is owned by its caller, and its callbacks hold
//! `base::Unretained(this)`. Here the state is in an `Rc<RefCell<_>>` and the
//! completion holds a `Weak` to it, so a completion that arrives after the
//! fetcher is dropped does nothing.
//!
//! The C++ `HintsFetcher::Fetch...` also takes the access token, and the API key
//! comes from `features::GetOptimizationGuideServiceAPIKey()`. Here the API key
//! is passed in [`HintsFetcherConfig`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::command_line::CommandLine;
use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use chromium_base::value::{Dict, Value};
use chromium_mojom::components::optimization_guide::core::optimization_guide_common::LogSource;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_proto::components::optimization_guide::proto::common_types::{
    Duration as ProtoDuration, RequestContext,
};
use chromium_proto::components::optimization_guide::proto::hints::{
    GetHintsRequest, GetHintsResponse, HostInfo, KeyRepresentation, RequestContextMetadata, UrlInfo,
};
use chromium_proto::wire::Message;
use components_omnibox_s1::store_update_data::MAX_STORE_DURATION;
use components_optimization_guide_s1::hints_prefs::HINTS_FETCHER_HOSTS_SUCCESSFULLY_FETCHED;
use components_optimization_guide_s1::optimization_guide_logger::OptimizationGuideLogger;
use components_optimization_guide_s6::optimization_guide_features::{
    should_persist_hints_to_disk, OptimizationTypeSet,
};
use components_optimization_guide_s6::optimization_guide_util::{
    get_client_origin_info, populate_api_key_request_header, populate_authorization_request_header,
    AddApiKeyToRequest,
};
use components_prefs_s2::pref_service::PrefService;
use components_prefs_s2::scoped_user_pref_update::ScopedDictPrefUpdate;
use net_base_s1::url_util::{
    append_or_replace_query_parameter, canonicalize_host, host_string_is_localhost,
    is_canonicalized_host_compliant,
};
use services_network_s6::resource_request::ResourceRequest;
use third_party_api::icu::Idna;
use url_parse_s1::Url;
use url_s1::url_canon::CanonHostInfo;
use url_s2::gurl::GURL;

use crate::hints_fetcher_factory::SharedDependencies;
use crate::hints_processing_util::{hash_host_for_dictionary, is_valid_url_for_url_keyed_hint};

/// `kOptimizationGuideServiceGetHintsURLSwitch`.
pub const OPTIMIZATION_GUIDE_SERVICE_GET_HINTS_URL_SWITCH: &str =
    "optimization-guide-service-get-hints-url";
/// `kOptimizationGuideLanguageOverrideSwitch`.
pub const OPTIMIZATION_GUIDE_LANGUAGE_OVERRIDE_SWITCH: &str =
    "optimization-guide-language-override";
/// `kOptimizationGuideLanguageOverrideHeaderKey`.
pub const OPTIMIZATION_GUIDE_LANGUAGE_OVERRIDE_HEADER_KEY: &[u8] =
    b"x-optimization-guide-language-override";
/// The header that carries the API key, `X-Goog-Api-Key` in `google_apis`.
const API_KEY_HEADER_NAME: &[u8] = b"X-Goog-Api-Key";

/// `HintsFetchedCallback`: receives the response, or `None` when the fetch did
/// not complete.
pub type HintsFetchedCallback = Box<dyn FnOnce(Option<GetHintsResponse>)>;

/// `HintsFetcherRequestStatus`. The values are recorded in histograms, so they
/// must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum HintsFetcherRequestStatus {
    Success = 1,
    ResponseError = 2,
    FetcherBusy = 4,
    NoHostsOrUrlsToFetchHints = 5,
    NoSupportedOptimizationTypesToFetchHints = 6,
    RequestCanceled = 7,
}

/// `HintsFetcher::kFetchRefreshDuration`.
pub const FETCH_REFRESH_DURATION: TimeDelta = TimeDelta::from_hours(1);
/// `HintsFetcher::kMaxHosts`.
pub const MAX_HOSTS: usize = 30;
/// `HintsFetcher::kMaxUrls`.
pub const MAX_URLS: usize = 30;
/// `HintsFetcher::kMaxCoveredHosts`.
pub const MAX_COVERED_HOSTS: usize = 200;

/// What a transport reports when a request completes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HintsFetchResult {
    /// The response body, or `None` when the request failed.
    pub body: Option<Vec<u8>>,
    /// The HTTP response code, or -1 when there are no response headers.
    pub response_code: i32,
    /// The network error, which is `net::OK` (0) on success.
    pub net_error: i32,
}

/// A request that is in flight. Dropping it cancels the request.
pub trait InFlightHintsFetch {}

/// Sends the POST of a get-hints request. This stands in for
/// `network::SimpleURLLoader` and `variations::CreateSimpleURLLoaderWithVariationsHeader`.
pub trait HintsFetchTransport {
    /// Starts sending `request` with `body` as the payload of `content_type`.
    /// `on_complete` is called once, later and not from within this call, with
    /// the result, unless the returned handle is dropped first.
    fn start(
        &self,
        request: ResourceRequest,
        body: Vec<u8>,
        content_type: &str,
        on_complete: Box<dyn FnOnce(HintsFetchResult)>,
    ) -> Box<dyn InFlightHintsFetch>;
}

/// Sets the API key header, as `google_apis::AddAPIKeyToRequest` does.
struct ApiKeyHeader;

impl AddApiKeyToRequest for ApiKeyHeader {
    fn add_api_key_to_request(&self, request: &mut ResourceRequest, api_key: &str) {
        request
            .headers
            .set_header(API_KEY_HEADER_NAME, api_key.as_bytes());
    }
}

/// The arguments of [`HintsFetcher::new`], which the C++ constructor takes.
pub struct HintsFetcherConfig {
    /// `url_loader_factory`, as the transport that sends the requests.
    pub transport: Rc<dyn HintsFetchTransport>,
    /// `optimization_guide_service_url`.
    pub optimization_guide_service_url: GURL,
    /// `pref_service`.
    pub pref_service: Rc<PrefService>,
    /// `optimization_guide_logger`, which may be absent.
    pub optimization_guide_logger: Option<Rc<OptimizationGuideLogger>>,
    /// The other dependencies.
    pub shared: SharedDependencies,
}

/// The state of a [`HintsFetcher`], which completions reach through a `Weak`.
struct State {
    /// `hints_fetched_callback_`.
    hints_fetched_callback: Option<HintsFetchedCallback>,
    /// `optimization_guide_service_url_`, without the `key` query parameter.
    optimization_guide_service_url: GURL,
    /// `optimization_guide_service_api_key_`.
    optimization_guide_service_api_key: String,
    /// `active_url_loader_`. Set while a request is in flight.
    active_url_loader: Option<Box<dyn InFlightHintsFetch>>,
    /// `request_context_`.
    request_context: RequestContext,
    /// `pref_service_`.
    pref_service: Rc<PrefService>,
    /// `hosts_fetched_`: the hosts that the request in flight covers.
    hosts_fetched: Vec<String>,
    /// `time_clock_`.
    time_clock: Rc<dyn Clock>,
    /// `url_loader_factory_`, as the transport.
    transport: Rc<dyn HintsFetchTransport>,
    /// `hints_fetch_start_time_`.
    hints_fetch_start_time: TimeTicks,
    /// `optimization_guide_logger_`.
    optimization_guide_logger: Option<Rc<OptimizationGuideLogger>>,
    /// The dependencies that the C++ gets from its globals.
    shared: SharedDependencies,
}

/// `HintsFetcher`.
pub struct HintsFetcher {
    state: Rc<RefCell<State>>,
}

/// The part of the fetcher that runs when a request completes. It is not a
/// [`HintsFetcher`]: dropping a `HintsFetcher` cancels the request in flight,
/// and a completion must not do that when a callback has just started a new one.
struct Completion {
    state: Rc<RefCell<State>>,
}

/// `HintsFetcher::GetStringNameForRequestContext`. The C++ `NOTREACHED` cases,
/// `CONTEXT_UNSPECIFIED` and `CONTEXT_BATCH_UPDATE_MODELS`, give an empty name.
pub fn get_string_name_for_request_context(request_context: RequestContext) -> &'static str {
    match request_context {
        RequestContext::CONTEXT_PAGE_NAVIGATION => "PageNavigation",
        RequestContext::CONTEXT_BATCH_UPDATE_GOOGLE_SRP => "BatchUpdateGoogleSRP",
        RequestContext::CONTEXT_BATCH_UPDATE_ACTIVE_TABS => "BatchUpdateActiveTabs",
        RequestContext::CONTEXT_BOOKMARKS => "Bookmarks",
        RequestContext::CONTEXT_JOURNEYS => "Journeys",
        RequestContext::CONTEXT_NEW_TAB_PAGE => "NewTabPage",
        RequestContext::CONTEXT_PAGE_INSIGHTS_HUB => "PageInsightsHub",
        RequestContext::CONTEXT_NON_PERSONALIZED_PAGE_INSIGHTS_HUB => {
            "NonPersonalizedPageInsightsHub"
        }
        RequestContext::CONTEXT_SHOPPING => "Shopping",
        RequestContext::CONTEXT_SHOP_CARD => "ShopCard",
        RequestContext::CONTEXT_GLIC_ZERO_STATE_SUGGESTIONS => "GlicZeroStateSuggestions",
        RequestContext::CONTEXT_FILTER_EXECUTION => "FilterExecution",
        RequestContext::CONTEXT_CONTEXT_HUB => "ContextHub",
        _ => "",
    }
}

/// `HintsFetcher::RecordRequestStatusHistogram`.
fn record_request_status_histogram(
    histograms: &Histograms,
    request_context: RequestContext,
    status: HintsFetcherRequestStatus,
) {
    let name = format!(
        "OptimizationGuide.HintsFetcher.GetHintsRequest.RequestStatus.{}",
        get_string_name_for_request_context(request_context)
    );
    histograms.record(&name, status as i64);
}

/// `AppendOverrideHeadersIfNeeded`.
fn append_override_headers_if_needed(command_line: &CommandLine, request: &mut ResourceRequest) {
    if !command_line.has_switch(OPTIMIZATION_GUIDE_LANGUAGE_OVERRIDE_SWITCH) {
        return;
    }
    let value = command_line.switch_value(OPTIMIZATION_GUIDE_LANGUAGE_OVERRIDE_SWITCH);
    request.headers.set_header_if_missing(
        OPTIMIZATION_GUIDE_LANGUAGE_OVERRIDE_HEADER_KEY,
        value.as_bytes(),
    );
}

/// `HintsFetcher::ClearHostsSuccessfullyFetched`.
pub fn clear_hosts_successfully_fetched(pref_service: &PrefService) {
    pref_service.set_dict(HINTS_FETCHER_HOSTS_SUCCESSFULLY_FETCHED, Dict::new());
}

/// `HintsFetcher::ClearSingleFetchedHost`.
pub fn clear_single_fetched_host(pref_service: &PrefService, host: &str) {
    let key = hash_host_for_dictionary(host);
    ScopedDictPrefUpdate::new(pref_service, HINTS_FETCHER_HOSTS_SUCCESSFULLY_FETCHED).get(|dict| {
        dict.remove(&key);
    });
}

/// `HintsFetcher::AddFetchedHostForTesting`.
pub fn add_fetched_host_for_testing(pref_service: &PrefService, host: &str, time: Time) {
    let key = hash_host_for_dictionary(host);
    let value = time.since_origin().in_secs_f64();
    ScopedDictPrefUpdate::new(pref_service, HINTS_FETCHER_HOSTS_SUCCESSFULLY_FETCHED).get(|dict| {
        dict.insert(key, Value::Double(value));
    });
}

/// `HintsFetcher::WasHostCoveredByFetch(pref_service, host, clock)`. Always
/// false unless hints persist to disk.
pub fn was_host_covered_by_fetch(
    pref_service: &PrefService,
    feature_list: &FeatureList,
    host: &str,
    clock: &dyn Clock,
) -> bool {
    if !should_persist_hints_to_disk(feature_list) {
        return false;
    }
    let hosts_fetched = pref_service.get_dict(HINTS_FETCHER_HOSTS_SUCCESSFULLY_FETCHED);
    let Some(seconds) = hosts_fetched
        .get(&hash_host_for_dictionary(host))
        .and_then(Value::as_double)
    else {
        return false;
    };
    let host_valid_time = Time::from_origin(TimeDelta::from_secs_f64(seconds));
    host_valid_time > clock.now()
}

/// `HintsFetcher::UpdateHostsSuccessfullyFetched`. Removes the expired entries,
/// keeps at most [`MAX_COVERED_HOSTS`], and then records `hosts_fetched` as
/// valid for `valid_duration` from `now`.
fn update_hosts_successfully_fetched(
    pref_service: &PrefService,
    feature_list: &FeatureList,
    now: Time,
    hosts_fetched: &[String],
    valid_duration: TimeDelta,
) {
    if !should_persist_hints_to_disk(feature_list) {
        return;
    }
    ScopedDictPrefUpdate::new(pref_service, HINTS_FETCHER_HOSTS_SUCCESSFULLY_FETCHED).get(|dict| {
        let expired: Vec<String> = dict
            .iter()
            .filter(|(_, value)| match value.as_double() {
                None => true,
                Some(seconds) => Time::from_origin(TimeDelta::from_secs_f64(seconds)) < now,
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in &expired {
            dict.remove(key);
        }

        if hosts_fetched.is_empty() {
            return;
        }

        if dict.len() + hosts_fetched.len() > MAX_COVERED_HOSTS {
            let num_to_remove = dict.len() + hosts_fetched.len() - MAX_COVERED_HOSTS;
            let to_remove: Vec<String> = dict.keys().take(num_to_remove).cloned().collect();
            for key in &to_remove {
                dict.remove(key);
            }
        }

        let host_invalid_time = now + valid_duration;
        let seconds = host_invalid_time.since_origin().in_secs_f64();
        for host in hosts_fetched {
            dict.insert(hash_host_for_dictionary(host), Value::Double(seconds));
        }
    });
}

impl HintsFetcher {
    /// `HintsFetcher(url_loader_factory, optimization_guide_service_url,
    /// pref_service, optimization_guide_logger)`. The C++ `CHECK`s that the URL
    /// is HTTPS or that the get-hints URL switch is set. A config that fails
    /// that check gives `None`.
    pub fn new(config: HintsFetcherConfig) -> Option<Self> {
        let optimization_guide_service_url = append_or_replace_query_parameter(
            &Url::default(),
            &config.optimization_guide_service_url,
            "key",
            None,
        );
        let is_https = optimization_guide_service_url.spec().starts_with(b"https:");
        if !is_https
            && !config
                .shared
                .command_line
                .has_switch(OPTIMIZATION_GUIDE_SERVICE_GET_HINTS_URL_SWITCH)
        {
            return None;
        }
        let optimization_guide_service_api_key = config.shared.api_key.clone();
        let time_clock = config.shared.clock.clone();
        Some(Self {
            state: Rc::new(RefCell::new(State {
                hints_fetched_callback: None,
                optimization_guide_service_url,
                optimization_guide_service_api_key,
                active_url_loader: None,
                request_context: RequestContext::CONTEXT_UNSPECIFIED,
                pref_service: config.pref_service,
                hosts_fetched: Vec::new(),
                time_clock,
                transport: config.transport,
                hints_fetch_start_time: TimeTicks::default(),
                optimization_guide_logger: config.optimization_guide_logger,
                shared: config.shared,
            })),
        })
    }

    /// `SetTimeClockForTesting(time_clock)`.
    pub fn set_time_clock_for_testing(&self, time_clock: Rc<dyn Clock>) {
        self.state.borrow_mut().time_clock = time_clock;
    }

    /// `FetchOptimizationGuideServiceHints(...)`. Returns whether a request was
    /// started. In every other case `hints_fetched_callback` runs with `None`.
    #[allow(clippy::too_many_arguments)]
    pub fn fetch_optimization_guide_service_hints(
        &self,
        hosts: &[String],
        urls: &[GURL],
        optimization_types: OptimizationTypeSet,
        request_context: RequestContext,
        locale: &str,
        access_token: &str,
        skip_cache: bool,
        hints_fetched_callback: HintsFetchedCallback,
        request_context_metadata: Option<RequestContextMetadata>,
    ) -> bool {
        self.state.borrow_mut().request_context = request_context;

        let busy = self.state.borrow().active_url_loader.is_some();
        if busy {
            let st = self.state.borrow();
            optimization_guide_log_hints(
                &st,
                "No hints fetched: HintsFetcher busy in another fetch",
            );
            record_request_status_histogram(
                &st.shared.histograms,
                request_context,
                HintsFetcherRequestStatus::FetcherBusy,
            );
            drop(st);
            hints_fetched_callback(None);
            return false;
        }

        let filtered_hosts = self.get_size_limited_hosts_due_for_hints_refresh(hosts, skip_cache);
        let valid_urls = self.get_size_limited_urls_for_fetching(urls);
        if filtered_hosts.is_empty() && valid_urls.is_empty() {
            let st = self.state.borrow();
            optimization_guide_log_hints(&st, "No hints fetched: No hosts/URLs");
            record_request_status_histogram(
                &st.shared.histograms,
                request_context,
                HintsFetcherRequestStatus::NoHostsOrUrlsToFetchHints,
            );
            drop(st);
            hints_fetched_callback(None);
            return false;
        }

        if optimization_types.is_empty() {
            let st = self.state.borrow();
            optimization_guide_log_hints(&st, "No hints fetched: No supported optimization types");
            record_request_status_histogram(
                &st.shared.histograms,
                request_context,
                HintsFetcherRequestStatus::NoSupportedOptimizationTypesToFetchHints,
            );
            drop(st);
            hints_fetched_callback(None);
            return false;
        }

        let start_time = self.state.borrow().time_clock.now_ticks();
        self.state.borrow_mut().hints_fetch_start_time = start_time;

        let origin_info = get_client_origin_info(self.state.borrow().shared.is_chromeos);
        let get_hints_request = GetHintsRequest {
            supported_key_representations: vec![
                KeyRepresentation::HOST,
                KeyRepresentation::FULL_URL,
            ],
            supported_optimizations: optimization_types.into_iter().collect(),
            context: Some(request_context),
            locale: Some(locale.to_owned()),
            context_metadata: request_context_metadata,
            origin_info: Some(origin_info),
            urls: valid_urls
                .iter()
                .map(|url| UrlInfo {
                    url: Some(String::from_utf8_lossy(url.spec()).into_owned()),
                    ..Default::default()
                })
                .collect(),
            hosts: filtered_hosts
                .iter()
                .map(|host| HostInfo {
                    host: Some(host.clone()),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let serialized_request = get_hints_request.encode();

        let mut resource_request = ResourceRequest::default();
        {
            let st = self.state.borrow();
            resource_request.url = st.optimization_guide_service_url.clone();
        }
        resource_request.method = b"POST".to_vec();
        resource_request.credentials_mode = CredentialsMode::kOmit;
        let (api_key, command_line) = {
            let st = self.state.borrow();
            (
                st.optimization_guide_service_api_key.clone(),
                st.shared.command_line.clone(),
            )
        };
        if access_token.is_empty() {
            // The C++ asserts that the key is not empty. An empty key is left
            // out here, so the request goes without the header.
            if !api_key.is_empty() {
                populate_api_key_request_header(&mut resource_request, &api_key, &ApiKeyHeader);
            }
        } else {
            populate_authorization_request_header(&mut resource_request, access_token);
        }
        append_override_headers_if_needed(&command_line, &mut resource_request);

        {
            let st = self.state.borrow();
            let name_suffix = get_string_name_for_request_context(request_context);
            st.shared.histograms.record(
                &format!("OptimizationGuide.HintsFetcher.GetHintsRequest.HostCount.{name_suffix}"),
                filtered_hosts.len() as i64,
            );
            st.shared.histograms.record(
                &format!("OptimizationGuide.HintsFetcher.GetHintsRequest.UrlCount.{name_suffix}"),
                valid_urls.len() as i64,
            );
        }

        let weak: Weak<RefCell<State>> = Rc::downgrade(&self.state);
        let on_complete = Box::new(move |result: HintsFetchResult| {
            if let Some(state) = weak.upgrade() {
                on_url_load_complete(&state, skip_cache, result);
            }
        });
        let transport = self.state.borrow().transport.clone();
        let handle = transport.start(
            resource_request,
            serialized_request,
            "application/x-protobuf",
            on_complete,
        );

        let mut st = self.state.borrow_mut();
        st.active_url_loader = Some(handle);
        st.hints_fetched_callback = Some(hints_fetched_callback);
        st.hosts_fetched = filtered_hosts;
        true
    }
}

impl Completion {
    /// `HandleResponse`. Runs the callback with the response, or with `None`.
    fn handle_response(&self, data: &[u8], net_status: i32, response_code: i32, skip_cache: bool) {
        let parsed = GetHintsResponse::decode(data).ok();
        let request_context;
        let histograms;
        {
            let st = self.state.borrow();
            request_context = st.request_context;
            histograms = st.shared.histograms.clone();
        }
        if response_code >= 0 {
            histograms.record(
                "OptimizationGuide.HintsFetcher.GetHintsRequest.Status",
                i64::from(response_code),
            );
        }
        histograms.record(
            "OptimizationGuide.HintsFetcher.GetHintsRequest.NetErrorCode",
            -i64::from(net_status),
        );

        let callback = self.state.borrow_mut().hints_fetched_callback.take();
        match parsed {
            Some(response) if net_status == 0 && response_code == 200 => {
                histograms.record(
                    "OptimizationGuide.HintsFetcher.GetHintsRequest.HintCount",
                    response.hints.len() as i64,
                );
                let latency = {
                    let st = self.state.borrow();
                    st.time_clock.now_ticks() - st.hints_fetch_start_time
                };
                histograms.record(
                    &format!(
                        "OptimizationGuide.HintsFetcher.GetHintsRequest.FetchLatency.{}",
                        get_string_name_for_request_context(request_context)
                    ),
                    latency.in_millis(),
                );

                if skip_cache {
                    record_request_status_histogram(
                        &histograms,
                        request_context,
                        HintsFetcherRequestStatus::Success,
                    );
                    if let Some(callback) = callback {
                        callback(Some(response));
                    }
                    return;
                }

                let valid_duration = if response.has_max_cache_duration() {
                    let seconds = response
                        .max_cache_duration
                        .as_ref()
                        .and_then(|d: &ProtoDuration| d.seconds)
                        .unwrap_or(0);
                    TimeDelta::from_secs(seconds)
                } else {
                    MAX_STORE_DURATION
                };
                self.update_hosts_successfully_fetched(valid_duration);
                record_request_status_histogram(
                    &histograms,
                    request_context,
                    HintsFetcherRequestStatus::Success,
                );
                if let Some(callback) = callback {
                    callback(Some(response));
                }
            }
            _ => {
                self.state.borrow_mut().hosts_fetched.clear();
                record_request_status_histogram(
                    &histograms,
                    request_context,
                    HintsFetcherRequestStatus::ResponseError,
                );
                if let Some(callback) = callback {
                    callback(None);
                }
            }
        }
    }

    /// `UpdateHostsSuccessfullyFetched(valid_duration)`.
    fn update_hosts_successfully_fetched(&self, valid_duration: TimeDelta) {
        let (pref_service, feature_list, now, hosts) = {
            let mut st = self.state.borrow_mut();
            let now = st.time_clock.now();
            let hosts = std::mem::take(&mut st.hosts_fetched);
            (
                st.pref_service.clone(),
                st.shared.feature_list.clone(),
                now,
                hosts,
            )
        };
        update_hosts_successfully_fetched(
            &pref_service,
            &feature_list,
            now,
            &hosts,
            valid_duration,
        );
    }
}

impl HintsFetcher {
    /// `GetSizeLimitedURLsForFetching(urls)`.
    fn get_size_limited_urls_for_fetching(&self, urls: &[GURL]) -> Vec<GURL> {
        let st = self.state.borrow();
        let mut valid_urls = Vec::new();
        for url in urls {
            if valid_urls.len() >= MAX_URLS {
                let name = get_string_name_for_request_context(st.request_context);
                optimization_guide_log_hints(
                    &st,
                    &format!(
                        "Skipped adding URL due to limit, context:{name} URL:{}",
                        String::from_utf8_lossy(url.possibly_invalid_spec())
                    ),
                );
                break;
            }
            if is_valid_url_for_url_keyed_hint(url) {
                valid_urls.push(url.clone());
            } else {
                let name = get_string_name_for_request_context(st.request_context);
                optimization_guide_log_hints(
                    &st,
                    &format!(
                        "Skipped adding invalid URL, context:{name} URL:{}",
                        String::from_utf8_lossy(url.possibly_invalid_spec())
                    ),
                );
            }
        }
        valid_urls
    }

    /// `GetSizeLimitedHostsDueForHintsRefresh(hosts, skip_cache)`.
    fn get_size_limited_hosts_due_for_hints_refresh(
        &self,
        hosts: &[String],
        skip_cache: bool,
    ) -> Vec<String> {
        let st = self.state.borrow();
        let hosts_fetched = st
            .pref_service
            .get_dict(HINTS_FETCHER_HOSTS_SUCCESSFULLY_FETCHED);
        let persist = should_persist_hints_to_disk(&st.shared.feature_list);
        let now = st.time_clock.now();
        let idna: &dyn Idna = st.shared.idna.as_ref();

        let mut target_hosts = Vec::with_capacity(hosts.len());
        for host in hosts {
            if target_hosts.len() >= MAX_HOSTS {
                break;
            }
            if host_string_is_localhost(host) {
                continue;
            }
            let mut host_info = CanonHostInfo::default();
            let canonicalized_host = canonicalize_host(idna, host, &mut host_info);
            if host_info.is_ip_address() || !is_canonicalized_host_compliant(&canonicalized_host) {
                optimization_guide_log_hints(&st, &format!("Skipped adding invalid host:{host}"));
                continue;
            }
            if skip_cache {
                target_hosts.push(host.clone());
                continue;
            }

            let mut host_hints_due_for_refresh = true;
            if let Some(seconds) = hosts_fetched
                .get(&hash_host_for_dictionary(host))
                .and_then(Value::as_double)
            {
                if persist {
                    let host_valid_time = Time::from_origin(TimeDelta::from_secs_f64(seconds));
                    host_hints_due_for_refresh = host_valid_time - FETCH_REFRESH_DURATION <= now;
                }
            }

            if host_hints_due_for_refresh {
                target_hosts.push(host.clone());
            } else {
                optimization_guide_log_hints(
                    &st,
                    &format!("Skipped refreshing hints for host:{host}"),
                );
            }
        }
        target_hosts
    }
}

/// `OnURLLoadComplete`: releases the in-flight request and handles the result.
fn on_url_load_complete(state: &Rc<RefCell<State>>, skip_cache: bool, result: HintsFetchResult) {
    let response_code = result.response_code;
    let net_error = result.net_error;
    let body = result.body.unwrap_or_default();
    let completion = Completion {
        state: state.clone(),
    };
    // The C++ resets the loader before it handles the response. The handle is
    // taken out of the state and dropped before the callback runs.
    let released = state.borrow_mut().active_url_loader.take();
    drop(released);
    completion.handle_response(&body, net_error, response_code, skip_cache);
}

/// `OPTIMIZATION_GUIDE_LOG(LogSource::HINTS, logger, message)`.
fn optimization_guide_log_hints(st: &State, message: &str) {
    if let Some(logger) = st.optimization_guide_logger.as_ref() {
        if logger.should_enable_debug_logs() {
            let now = st.time_clock.now();
            logger.on_log_message_added(
                now,
                LogSource::HINTS,
                file!(),
                line!() as i32,
                message.as_bytes(),
            );
        }
    }
}

impl Drop for HintsFetcher {
    /// `~HintsFetcher()`: a fetch in flight is canceled, its callback runs with
    /// `None`, and the cancellation is recorded.
    fn drop(&mut self) {
        let (in_flight, callback, histograms, request_context) = {
            let mut st = self.state.borrow_mut();
            let in_flight = st.active_url_loader.take();
            let callback = st.hints_fetched_callback.take();
            (
                in_flight,
                callback,
                st.shared.histograms.clone(),
                st.request_context,
            )
        };
        if let Some(handle) = in_flight {
            if let Some(callback) = callback {
                callback(None);
            }
            drop(handle);
            record_request_status_histogram(
                &histograms,
                request_context,
                HintsFetcherRequestStatus::RequestCanceled,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    //! The cases of `hints_fetcher_unittest.cc`. Each C++ `TEST_P` runs with
    //! `persist_hints_to_disk` both on and off, as the C++ instantiation does.
    //!
    //! The C++ fixture has a `TaskEnvironment` with a mock clock, and the tests
    //! that move it use a `SimpleTestClock` for the fetcher. Here one
    //! [`TestClock`] serves both. The tests only use times relative to each
    //! other, so this does not change what they check.
    //!
    //! The C++ `HistogramTester` looks only at samples recorded during the test.
    //! The histograms here are cumulative, so a later check looks at counts of a
    //! sample rather than at a unique sample.

    use super::*;
    use crate::test_pref_store::{make_service, register, MemoryPrefStore};
    use chromium_base::command_line::CommandLine;
    use chromium_base::time::TestClock;
    use chromium_proto::components::optimization_guide::proto::common_types::Duration as ProtoDuration;
    use chromium_proto::components::optimization_guide::proto::hints::OptimizationType;
    use chromium_proto::wire::Message;
    use components_omnibox_s1::store_update_data::MAX_STORE_DURATION;
    use components_optimization_guide_s6::optimization_guide_features::OPTIMIZATION_HINTS;
    use net_http_s1::http_request_headers::HttpRequestHeaders;
    use services_network_s6::resource_request::ResourceRequest as Request;
    use std::cell::{Cell, RefCell};

    const SERVICE_URL: &str = "https://hintsserver.com/";
    const STATUS_HISTOGRAM: &str =
        "OptimizationGuide.HintsFetcher.GetHintsRequest.RequestStatus.BatchUpdateActiveTabs";
    const LATENCY_HISTOGRAM: &str =
        "OptimizationGuide.HintsFetcher.GetHintsRequest.FetchLatency.BatchUpdateActiveTabs";
    const HOST_COUNT_HISTOGRAM: &str =
        "OptimizationGuide.HintsFetcher.GetHintsRequest.HostCount.BatchUpdateActiveTabs";
    const URL_COUNT_HISTOGRAM: &str =
        "OptimizationGuide.HintsFetcher.GetHintsRequest.UrlCount.BatchUpdateActiveTabs";

    /// The `kOptimizationGuideLanguageOverrideSwitch`, as the C++ test appends it.
    const LANGUAGE_OVERRIDE_SWITCH: &str = OPTIMIZATION_GUIDE_LANGUAGE_OVERRIDE_SWITCH;

    /// `TestURLLoaderFactory`: keeps the requests that were started, until a
    /// test completes them.
    #[derive(Default)]
    struct FakeNetwork {
        pending: RefCell<Vec<PendingRequest>>,
        next_id: Cell<u64>,
    }

    struct PendingRequest {
        id: u64,
        url: GURL,
        method: Vec<u8>,
        body: Vec<u8>,
        headers: HttpRequestHeaders,
        on_complete: Box<dyn FnOnce(HintsFetchResult)>,
    }

    struct FakeTransport {
        network: Rc<FakeNetwork>,
    }

    struct FakeInFlight {
        id: u64,
        network: Rc<FakeNetwork>,
    }

    impl InFlightHintsFetch for FakeInFlight {}

    impl Drop for FakeInFlight {
        fn drop(&mut self) {
            self.network
                .pending
                .borrow_mut()
                .retain(|p| p.id != self.id);
        }
    }

    impl HintsFetchTransport for FakeTransport {
        fn start(
            &self,
            request: Request,
            body: Vec<u8>,
            _content_type: &str,
            on_complete: Box<dyn FnOnce(HintsFetchResult)>,
        ) -> Box<dyn InFlightHintsFetch> {
            let id = self.network.next_id.get();
            self.network.next_id.set(id + 1);
            self.network.pending.borrow_mut().push(PendingRequest {
                id,
                url: request.url,
                method: request.method,
                body,
                headers: request.headers,
                on_complete,
            });
            Box::new(FakeInFlight {
                id,
                network: self.network.clone(),
            })
        }
    }

    /// `ukm`-free stand-in for IDNA: no host is non-ASCII in these tests.
    struct NoIdna;

    impl Idna for NoIdna {
        fn to_ascii(&self, _host: &[u16]) -> Option<Vec<u16>> {
            None
        }
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| s.to_string()).collect()
    }

    fn feature_list(persist: bool) -> Rc<FeatureList> {
        let mut list = FeatureList::default();
        list.set_enabled(&OPTIMIZATION_HINTS, true);
        list.set_param(
            &OPTIMIZATION_HINTS,
            "persist_hints_to_disk",
            if persist { "true" } else { "false" },
        );
        Rc::new(list)
    }

    fn unique_sample(histograms: &Histograms, name: &str, sample: i64, count: usize) {
        assert_eq!(
            histograms.samples(name),
            vec![sample; count],
            "histogram {name}"
        );
    }

    fn total_count(histograms: &Histograms, name: &str, count: usize) {
        assert_eq!(histograms.total(name), count, "histogram {name}");
    }

    struct Fixture {
        clock: Rc<TestClock>,
        network: Rc<FakeNetwork>,
        histograms: Histograms,
        feature_list: Rc<FeatureList>,
        pref: Rc<PrefService>,
        _store: Rc<MemoryPrefStore>,
        fetcher: Option<HintsFetcher>,
        hints_fetched: Rc<Cell<bool>>,
        last_request_body: Vec<u8>,
        last_request_headers: HttpRequestHeaders,
    }

    impl Fixture {
        fn new(persist: bool, command_line: CommandLine) -> Self {
            let (pref, store) = make_service(|registry| {
                // The fetcher reads and writes this preference only.
                register(
                    registry,
                    HINTS_FETCHER_HOSTS_SUCCESSFULLY_FETCHED,
                    Value::Dict(Dict::new()),
                );
            });
            let clock = Rc::new(TestClock::default());
            let network = Rc::new(FakeNetwork::default());
            let histograms = Histograms::default();
            let feature_list = feature_list(persist);
            let shared = SharedDependencies {
                api_key: String::new(),
                command_line,
                is_chromeos: false,
                clock: clock.clone(),
                histograms: histograms.clone(),
                feature_list: feature_list.clone(),
                idna: Rc::new(NoIdna),
            };
            let fetcher = HintsFetcher::new(HintsFetcherConfig {
                transport: Rc::new(FakeTransport {
                    network: network.clone(),
                }),
                optimization_guide_service_url: url_parse_s1::gurl(SERVICE_URL),
                pref_service: pref.clone(),
                optimization_guide_logger: None,
                shared,
            })
            .expect("the test URL is HTTPS");
            Self {
                clock,
                network,
                histograms,
                feature_list,
                pref,
                _store: store,
                fetcher: Some(fetcher),
                hints_fetched: Rc::new(Cell::new(false)),
                last_request_body: Vec::new(),
                last_request_headers: HttpRequestHeaders::default(),
            }
        }

        fn fetcher(&self) -> &HintsFetcher {
            self.fetcher.as_ref().expect("the fetcher was reset")
        }

        fn reset_fetcher(&mut self) {
            self.fetcher = None;
        }

        fn fetch_with_types(
            &self,
            hosts: &[String],
            urls: &[GURL],
            skip_cache: bool,
            types: &[i32],
        ) -> bool {
            let flag = self.hints_fetched.clone();
            let callback: HintsFetchedCallback = Box::new(move |response| {
                if response.is_some() {
                    flag.set(true);
                }
            });
            let optimization_types: OptimizationTypeSet =
                types.iter().map(|&t| OptimizationType(t)).collect();
            self.fetcher().fetch_optimization_guide_service_hints(
                hosts,
                urls,
                optimization_types,
                RequestContext::CONTEXT_BATCH_UPDATE_ACTIVE_TABS,
                "en-US",
                "",
                skip_cache,
                callback,
                None,
            )
        }

        /// `FetchHints(hosts, urls, skip_cache)` with the NOSCRIPT type.
        fn fetch(&self, hosts: &[String], urls: &[GURL], skip_cache: bool) -> bool {
            // NOSCRIPT is 1 in `optimization_guide::proto::OptimizationType`.
            self.fetch_with_types(hosts, urls, skip_cache, &[1])
        }

        fn fetch_hosts(&self, hosts: &[&str]) -> bool {
            self.fetch(&strings(hosts), &[], false)
        }

        /// `SimulateResponse`: completes the first pending request whose URL has
        /// the service URL as a prefix. Returns whether there was one.
        fn simulate_response(&self, content: &str, code: i32) -> bool {
            self.simulate_response_bytes(content.as_bytes(), code)
        }

        /// `SimulateResponse` with a binary body.
        fn simulate_response_bytes(&self, content: &[u8], code: i32) -> bool {
            let found = {
                let mut pending = self.network.pending.borrow_mut();
                let index = pending
                    .iter()
                    .position(|p| p.url.spec().starts_with(SERVICE_URL.as_bytes()));
                index.map(|i| pending.remove(i))
            };
            match found {
                Some(request) => {
                    (request.on_complete)(HintsFetchResult {
                        body: Some(content.to_vec()),
                        response_code: code,
                        net_error: 0,
                    });
                    true
                }
                None => false,
            }
        }

        /// `VerifyHasPendingFetchRequests`: a POST is pending, and its body and
        /// headers are kept for the checks that follow.
        fn verify_has_pending_fetch_requests(&mut self) {
            let pending = self.network.pending.borrow();
            assert!(!pending.is_empty());
            for request in pending.iter() {
                assert_eq!(request.method, b"POST".to_vec());
                self.last_request_body = request.body.clone();
                self.last_request_headers = request.headers.clone();
            }
        }

        fn covered_hosts_dict(&self) -> Dict {
            self.pref.get_dict(HINTS_FETCHER_HOSTS_SUCCESSFULLY_FETCHED)
        }

        fn was_host_covered_by_fetch(&self, host: &str) -> bool {
            was_host_covered_by_fetch(&self.pref, &self.feature_list, host, self.clock.as_ref())
        }

        fn seed_covered_hosts(&self, hosts: &[&str], host_invalid_time: Time) {
            for host in hosts {
                add_fetched_host_for_testing(&self.pref, host, host_invalid_time);
            }
        }
    }

    fn hashed_value(dict: &Dict, host: &str) -> Option<f64> {
        dict.get(&hash_host_for_dictionary(host))
            .and_then(Value::as_double)
    }

    fn clean_command_line() -> CommandLine {
        CommandLine::from_argv(["chrome"])
    }

    fn check_fetch_logs_histogram_upon_exiting(persist: bool) {
        let mut f = Fixture::new(persist, clean_command_line());
        assert!(f.fetch_hosts(&["foo.com"]));
        f.verify_has_pending_fetch_requests();
        f.reset_fetcher();
        unique_sample(
            &f.histograms,
            STATUS_HISTOGRAM,
            HintsFetcherRequestStatus::RequestCanceled as i64,
            1,
        );
    }

    #[test]
    fn fetch_optimization_guide_service_hints_logs_histogram_upon_exiting() {
        for persist in [true, false] {
            check_fetch_logs_histogram_upon_exiting(persist);
        }
    }

    fn check_fetch_optimization_guide_service_hints(persist: bool) {
        let mut f = Fixture::new(persist, clean_command_line());
        assert!(f.fetch_hosts(&["foo.com"]));
        f.verify_has_pending_fetch_requests();
        assert!(f.simulate_response("", 200));
        assert!(f.hints_fetched.get());
        total_count(&f.histograms, LATENCY_HISTOGRAM, 1);
        unique_sample(
            &f.histograms,
            STATUS_HISTOGRAM,
            HintsFetcherRequestStatus::Success as i64,
            1,
        );
    }

    #[test]
    fn fetch_optimization_guide_service_hints() {
        for persist in [true, false] {
            check_fetch_optimization_guide_service_hints(persist);
        }
    }

    fn check_fetch_in_progress(persist: bool) {
        let f = Fixture::new(persist, clean_command_line());
        assert!(f.fetch_hosts(&["foo.com"]));
        assert!(!f.fetch_hosts(&["bar.com"]));
        unique_sample(
            &f.histograms,
            STATUS_HISTOGRAM,
            HintsFetcherRequestStatus::FetcherBusy as i64,
            1,
        );
        assert!(f.simulate_response("", 200));
        assert!(f.fetch_hosts(&["bar.com"]));
        assert_eq!(
            f.histograms
                .count(STATUS_HISTOGRAM, HintsFetcherRequestStatus::Success as i64),
            1
        );
    }

    #[test]
    fn fetch_in_progress() {
        for persist in [true, false] {
            check_fetch_in_progress(persist);
        }
    }

    fn check_fetch_in_progress_hosts_hints_refreshed(persist: bool) {
        if !persist {
            return;
        }
        let f = Fixture::new(persist, clean_command_line());
        assert!(f.fetch_hosts(&["foo.com"]));
        assert!(!f.fetch_hosts(&["foo.com"]));
        assert!(f.simulate_response("", 200));
        assert!(!f.fetch_hosts(&["foo.com"]));
        assert!(f.fetch_hosts(&["bar.com"]));
        assert!(f.simulate_response("", 200));
        assert!(!f.fetch_hosts(&["foo.com"]));
        assert!(!f.fetch_hosts(&["bar.com"]));
        f.clock
            .advance(MAX_STORE_DURATION - FETCH_REFRESH_DURATION - TimeDelta::from_hours(1));
        assert!(!f.fetch_hosts(&["foo.com"]));
        assert!(!f.fetch_hosts(&["bar.com"]));
        f.clock.advance(TimeDelta::from_minutes(61));
        assert!(f.fetch_hosts(&["foo.com"]));
        assert!(!f.fetch_hosts(&["bar.com"]));
        assert!(f.simulate_response("", 200));
        assert!(!f.fetch_hosts(&["foo.com"]));
        assert!(f.fetch_hosts(&["bar.com"]));
        assert!(f.simulate_response("", 200));
        assert!(!f.fetch_hosts(&["foo.com"]));
        assert!(!f.fetch_hosts(&["bar.com"]));
        assert!(f.fetch_hosts(&["baz.com"]));
        let response = GetHintsResponse {
            max_cache_duration: Some(ProtoDuration {
                seconds: Some(60 * 60 * 24 * 20),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(f.simulate_response_bytes(&response.encode(), 200));
        f.clock.advance(MAX_STORE_DURATION);
        assert!(!f.fetch_hosts(&["baz.com"]));
    }

    #[test]
    fn fetch_in_progress_hosts_hints_refreshed() {
        for persist in [true, false] {
            check_fetch_in_progress_hosts_hints_refreshed(persist);
        }
    }

    fn check_fetch_ignores_cache(persist: bool) {
        if !persist {
            return;
        }
        let f = Fixture::new(persist, clean_command_line());
        assert!(f.fetch_hosts(&["foo.com"]));
        assert!(f.simulate_response("", 200));
        assert!(!f.fetch_hosts(&["foo.com"]));
        assert!(f.fetch(&strings(&["foo.com"]), &[], true));
    }

    #[test]
    fn fetch_ignores_cache() {
        for persist in [true, false] {
            check_fetch_ignores_cache(persist);
        }
    }

    fn check_fetch_returned_404(persist: bool) {
        let f = Fixture::new(persist, clean_command_line());
        assert!(f.fetch_hosts(&["foo.com"]));
        assert!(f.simulate_response("", 404));
        assert!(!f.hints_fetched.get());
        total_count(&f.histograms, LATENCY_HISTOGRAM, 0);
        unique_sample(
            &f.histograms,
            STATUS_HISTOGRAM,
            HintsFetcherRequestStatus::ResponseError as i64,
            1,
        );
    }

    #[test]
    fn fetch_returned_404() {
        for persist in [true, false] {
            check_fetch_returned_404(persist);
        }
    }

    fn check_fetch_return_bad_response(persist: bool) {
        let mut f = Fixture::new(persist, clean_command_line());
        assert!(f.fetch_hosts(&["foo.com"]));
        f.verify_has_pending_fetch_requests();
        assert!(f.simulate_response("not proto", 200));
        assert!(!f.hints_fetched.get());
        total_count(&f.histograms, LATENCY_HISTOGRAM, 0);
        unique_sample(
            &f.histograms,
            STATUS_HISTOGRAM,
            HintsFetcherRequestStatus::ResponseError as i64,
            1,
        );
    }

    #[test]
    fn fetch_return_bad_response() {
        for persist in [true, false] {
            check_fetch_return_bad_response(persist);
        }
    }

    fn check_hints_fetch_successful_hosts_recorded(persist: bool) {
        let hosts = ["host1.com", "host2.com"];
        let mut f = Fixture::new(persist, clean_command_line());
        assert!(f.fetch_hosts(&hosts));
        f.verify_has_pending_fetch_requests();
        assert!(f.simulate_response("", 200));
        assert!(f.hints_fetched.get());
        if !persist {
            return;
        }
        let dict = f.covered_hosts_dict();
        for host in hosts {
            let seconds = hashed_value(&dict, host).expect("the host was recorded");
            let expiry = Time::from_origin(TimeDelta::from_secs_f64(seconds));
            let diff = (expiry - f.clock.now()).in_minutes();
            assert!((diff - MAX_STORE_DURATION.in_minutes()).abs() <= 10);
        }
    }

    #[test]
    fn hints_fetch_successful_hosts_recorded() {
        for persist in [true, false] {
            check_hints_fetch_successful_hosts_recorded(persist);
        }
    }

    fn check_hints_fetch_fails_host_not_recorded(persist: bool) {
        let hosts = ["host1.com", "host2.com"];
        let mut f = Fixture::new(persist, clean_command_line());
        assert!(f.fetch_hosts(&hosts));
        f.verify_has_pending_fetch_requests();
        assert!(f.simulate_response("", 404));
        assert!(!f.hints_fetched.get());
        if !persist {
            return;
        }
        let dict = f.covered_hosts_dict();
        for host in hosts {
            assert_eq!(hashed_value(&dict, host), None);
        }
    }

    #[test]
    fn hints_fetch_fails_host_not_recorded() {
        for persist in [true, false] {
            check_hints_fetch_fails_host_not_recorded(persist);
        }
    }

    fn check_hints_fetch_clear_hosts_successfully_fetched(persist: bool) {
        let hosts = ["host1.com", "host2.com"];
        let mut f = Fixture::new(persist, clean_command_line());
        assert!(f.fetch_hosts(&hosts));
        f.verify_has_pending_fetch_requests();
        assert!(f.simulate_response("", 200));
        assert!(f.hints_fetched.get());
        if !persist {
            return;
        }
        let dict = f.covered_hosts_dict();
        for host in hosts {
            assert!(hashed_value(&dict, host).is_some());
        }
        clear_hosts_successfully_fetched(&f.pref);
        let dict = f.covered_hosts_dict();
        for host in hosts {
            assert_eq!(hashed_value(&dict, host), None);
        }
    }

    #[test]
    fn hints_fetch_clear_hosts_successfully_fetched() {
        for persist in [true, false] {
            check_hints_fetch_clear_hosts_successfully_fetched(persist);
        }
    }

    fn check_hints_fetch_clear_single_fetched_host(persist: bool) {
        let hosts = ["host1.com", "host2.com"];
        let mut f = Fixture::new(persist, clean_command_line());
        assert!(f.fetch_hosts(&hosts));
        f.verify_has_pending_fetch_requests();
        assert!(f.simulate_response("", 200));
        assert!(f.hints_fetched.get());
        if !persist {
            return;
        }
        let dict = f.covered_hosts_dict();
        for host in hosts {
            assert!(hashed_value(&dict, host).is_some());
        }
        clear_single_fetched_host(&f.pref, "host1.com");
        let dict = f.covered_hosts_dict();
        assert_eq!(hashed_value(&dict, "host1.com"), None);
        assert!(hashed_value(&dict, "host2.com").is_some());
    }

    #[test]
    fn hints_fetch_clear_single_fetched_host() {
        for persist in [true, false] {
            check_hints_fetch_clear_single_fetched_host(persist);
        }
    }

    fn check_hints_fetcher_hosts_covered(persist: bool) {
        if !persist {
            return;
        }
        let f = Fixture::new(persist, clean_command_line());
        let hosts = ["host1.com", "host2.com"];
        let invalid_time = f.clock.now() + TimeDelta::from_hours(1);
        f.seed_covered_hosts(&hosts, invalid_time);
        assert!(f.was_host_covered_by_fetch(hosts[0]));
        assert!(f.was_host_covered_by_fetch(hosts[1]));
    }

    #[test]
    fn hints_fetcher_hosts_covered() {
        for persist in [true, false] {
            check_hints_fetcher_hosts_covered(persist);
        }
    }

    fn check_hints_fetcher_covered_host_expired(persist: bool) {
        let mut f = Fixture::new(persist, clean_command_line());
        let hosts = ["host1.com", "host2.com"];
        let invalid_time = f.clock.now() - TimeDelta::from_hours(1);
        f.seed_covered_hosts(&hosts, invalid_time);
        let hosts_valid = ["host3.com", "hosts4.com"];
        assert!(f.fetch_hosts(&hosts_valid));
        f.verify_has_pending_fetch_requests();
        assert!(f.simulate_response("", 200));
        assert!(f.hints_fetched.get());
        if !persist {
            return;
        }
        assert!(!f.was_host_covered_by_fetch(hosts[0]));
        assert!(!f.was_host_covered_by_fetch(hosts[1]));
        assert_eq!(f.covered_hosts_dict().len(), 2);
        assert!(f.was_host_covered_by_fetch(hosts_valid[0]));
        assert!(f.was_host_covered_by_fetch(hosts_valid[1]));
    }

    #[test]
    fn hints_fetcher_covered_host_expired() {
        for persist in [true, false] {
            check_hints_fetcher_covered_host_expired(persist);
        }
    }

    fn check_hints_fetcher_host_not_covered(persist: bool) {
        let f = Fixture::new(persist, clean_command_line());
        let hosts = ["host1.com", "host2.com"];
        let invalid_time = f.clock.now() + TimeDelta::from_hours(1);
        f.seed_covered_hosts(&hosts, invalid_time);
        assert_eq!(f.covered_hosts_dict().len(), 2);
        if !persist {
            return;
        }
        assert!(f.was_host_covered_by_fetch(hosts[0]));
        assert!(f.was_host_covered_by_fetch(hosts[1]));
        assert!(!f.was_host_covered_by_fetch("newhost.com"));
    }

    #[test]
    fn hints_fetcher_host_not_covered() {
        for persist in [true, false] {
            check_hints_fetcher_host_not_covered(persist);
        }
    }

    fn check_hints_fetcher_remove_expired_on_successfully_fetched(persist: bool) {
        if !persist {
            return;
        }
        let mut f = Fixture::new(persist, clean_command_line());
        let hosts_expired = ["host1.com", "host2.com"];
        let invalid_time = f.clock.now() - TimeDelta::from_hours(1);
        f.seed_covered_hosts(&hosts_expired, invalid_time);
        let hosts_valid = ["host3.com", "host4.com"];
        assert!(f.fetch_hosts(&hosts_valid));
        f.verify_has_pending_fetch_requests();
        assert!(f.simulate_response("", 200));
        assert!(f.hints_fetched.get());
        assert_eq!(f.covered_hosts_dict().len(), 2);
        assert!(!f.was_host_covered_by_fetch(hosts_expired[0]));
        assert!(!f.was_host_covered_by_fetch(hosts_expired[1]));
        assert!(f.was_host_covered_by_fetch(hosts_valid[0]));
        assert!(f.was_host_covered_by_fetch(hosts_valid[1]));
    }

    #[test]
    fn hints_fetcher_remove_expired_on_successfully_fetched() {
        for persist in [true, false] {
            check_hints_fetcher_remove_expired_on_successfully_fetched(persist);
        }
    }

    fn check_hints_fetcher_successfully_fetched_hosts_full(persist: bool) {
        if !persist {
            return;
        }
        let mut f = Fixture::new(persist, clean_command_line());
        let max_hosts = MAX_COVERED_HOSTS;
        let hosts: Vec<String> = (0..max_hosts - 1).map(|i| format!("host{i}.com")).collect();
        let expiry = f.clock.now() + TimeDelta::from_hours(1);
        for host in &hosts {
            add_fetched_host_for_testing(&f.pref, host, expiry);
        }
        let extra = strings(&["extra1.com", "extra2.com"]);
        assert!(f.fetch(&extra, &[], false));
        f.verify_has_pending_fetch_requests();
        assert!(f.simulate_response("", 200));
        assert!(f.hints_fetched.get());
        assert_eq!(f.covered_hosts_dict().len(), 200);
        assert!(f.was_host_covered_by_fetch(&extra[0]));
        assert!(f.was_host_covered_by_fetch(&extra[1]));
    }

    #[test]
    fn hints_fetcher_successfully_fetched_hosts_full() {
        for persist in [true, false] {
            check_hints_fetcher_successfully_fetched_hosts_full(persist);
        }
    }

    fn check_max_hosts_for_optimization_guide_service_hints_fetch(persist: bool) {
        let mut f = Fixture::new(persist, clean_command_line());
        let mut all_hosts = strings(&["localhost", "8.8.8.8", "probably%20not%20Canonical"]);
        let max_hosts_in_fetch_request = MAX_HOSTS;
        for i in 0..max_hosts_in_fetch_request {
            all_hosts.push(format!("host{i}.com"));
        }
        all_hosts.push("extra1.com".to_string());
        all_hosts.push("extra2.com".to_string());
        assert!(f.fetch(&all_hosts, &[], false));
        f.verify_has_pending_fetch_requests();
        assert!(f.simulate_response("", 200));
        assert!(f.hints_fetched.get());
        if !persist {
            return;
        }
        assert_eq!(f.covered_hosts_dict().len(), max_hosts_in_fetch_request);
        assert_eq!(all_hosts.len(), max_hosts_in_fetch_request + 5);
        for i in 0..max_hosts_in_fetch_request {
            assert!(f.was_host_covered_by_fetch(&format!("host{i}.com")));
        }
        unique_sample(
            &f.histograms,
            HOST_COUNT_HISTOGRAM,
            max_hosts_in_fetch_request as i64,
            1,
        );
    }

    #[test]
    fn max_hosts_for_optimization_guide_service_hints_fetch() {
        for persist in [true, false] {
            check_max_hosts_for_optimization_guide_service_hints_fetch(persist);
        }
    }

    fn check_max_urls_for_optimization_guide_service_hints_fetch(persist: bool) {
        let mut f = Fixture::new(persist, clean_command_line());
        let mut all_urls = vec![
            url_parse_s1::gurl("localhost"),
            url_parse_s1::gurl("8.8.8.8"),
        ];
        let max_urls_in_fetch_request = MAX_URLS;
        for i in 0..max_urls_in_fetch_request {
            all_urls.push(url_parse_s1::gurl(&format!("https://url{i}.com/")));
        }
        all_urls.push(url_parse_s1::gurl("https://notfetched.com/"));
        all_urls.push(url_parse_s1::gurl("https://notfetched-2.com/"));
        assert!(f.fetch(&[], &all_urls, false));
        f.verify_has_pending_fetch_requests();
        assert!(f.simulate_response("", 200));
        assert!(f.hints_fetched.get());
        unique_sample(
            &f.histograms,
            URL_COUNT_HISTOGRAM,
            max_urls_in_fetch_request as i64,
            1,
        );
        let last_request = GetHintsRequest::decode(&f.last_request_body)
            .expect("the request body is a GetHintsRequest");
        assert_eq!(last_request.urls.len(), max_urls_in_fetch_request);
        for (i, url) in last_request.urls.iter().enumerate() {
            assert_eq!(
                url.url.as_deref(),
                Some(format!("https://url{i}.com/").as_str())
            );
        }
    }

    #[test]
    fn max_urls_for_optimization_guide_service_hints_fetch() {
        for persist in [true, false] {
            check_max_urls_for_optimization_guide_service_hints_fetch(persist);
        }
    }

    fn check_only_urls_to_fetch(persist: bool) {
        let mut f = Fixture::new(persist, clean_command_line());
        assert!(f.fetch(&[], &[url_parse_s1::gurl("https://baz.com/r/werd")], false));
        f.verify_has_pending_fetch_requests();
        assert!(f.simulate_response("", 200));
        assert!(f.hints_fetched.get());
        total_count(&f.histograms, LATENCY_HISTOGRAM, 1);
        unique_sample(
            &f.histograms,
            STATUS_HISTOGRAM,
            HintsFetcherRequestStatus::Success as i64,
            1,
        );
    }

    #[test]
    fn only_urls_to_fetch() {
        for persist in [true, false] {
            check_only_urls_to_fetch(persist);
        }
    }

    fn check_no_hosts_or_urls_to_fetch(persist: bool) {
        let f = Fixture::new(persist, clean_command_line());
        assert!(!f.fetch(&[], &[], false));
        assert!(!f.hints_fetched.get());
        unique_sample(
            &f.histograms,
            STATUS_HISTOGRAM,
            HintsFetcherRequestStatus::NoHostsOrUrlsToFetchHints as i64,
            1,
        );
    }

    #[test]
    fn no_hosts_or_urls_to_fetch() {
        for persist in [true, false] {
            check_no_hosts_or_urls_to_fetch(persist);
        }
    }

    fn check_hints_language_override_header(persist: bool) {
        let mut command_line = clean_command_line();
        command_line.append_switch(LANGUAGE_OVERRIDE_SWITCH, "en-CA");
        let mut f = Fixture::new(persist, command_line);
        assert!(f.fetch_hosts(&["foo.com"]));
        f.verify_has_pending_fetch_requests();
        f.reset_fetcher();
        assert_eq!(
            f.last_request_headers
                .get_header(OPTIMIZATION_GUIDE_LANGUAGE_OVERRIDE_HEADER_KEY),
            Some(b"en-CA".to_vec())
        );
    }

    #[test]
    fn hints_language_override_header() {
        for persist in [true, false] {
            check_hints_language_override_header(persist);
        }
    }

    fn check_hints_language_override_disabled_by_default(persist: bool) {
        let mut f = Fixture::new(persist, clean_command_line());
        assert!(f.fetch_hosts(&["foo.com"]));
        f.verify_has_pending_fetch_requests();
        f.reset_fetcher();
        assert!(!f
            .last_request_headers
            .has_header(OPTIMIZATION_GUIDE_LANGUAGE_OVERRIDE_HEADER_KEY));
    }

    #[test]
    fn hints_language_override_disabled_by_default() {
        for persist in [true, false] {
            check_hints_language_override_disabled_by_default(persist);
        }
    }

    fn one_type() -> OptimizationTypeSet {
        [OptimizationType(1)].into_iter().collect()
    }

    /// A callback that starts a new fetch keeps that fetch. Completing the first
    /// request must not cancel the second one, as dropping a fetcher does (the
    /// C++ completion only resets `active_url_loader_`).
    fn check_fetch_started_from_callback_is_kept(persist: bool) {
        let mut f = Fixture::new(persist, clean_command_line());
        let fetcher = Rc::new(f.fetcher.take().expect("the fetcher was set"));
        let weak = Rc::downgrade(&fetcher);
        let second_started = Rc::new(Cell::new(false));
        let second_done: Rc<Cell<Option<bool>>> = Rc::new(Cell::new(None));

        let started = second_started.clone();
        let done = second_done.clone();
        let first_callback: HintsFetchedCallback = Box::new(move |_| {
            if let Some(fetcher) = weak.upgrade() {
                let done = done.clone();
                let ok = fetcher.fetch_optimization_guide_service_hints(
                    &strings(&["bar.com"]),
                    &[],
                    one_type(),
                    RequestContext::CONTEXT_BATCH_UPDATE_ACTIVE_TABS,
                    "en-US",
                    "",
                    false,
                    Box::new(move |response| done.set(Some(response.is_some()))),
                    None,
                );
                started.set(ok);
            }
        });
        assert!(fetcher.fetch_optimization_guide_service_hints(
            &strings(&["foo.com"]),
            &[],
            one_type(),
            RequestContext::CONTEXT_BATCH_UPDATE_ACTIVE_TABS,
            "en-US",
            "",
            false,
            first_callback,
            None,
        ));

        assert!(f.simulate_response("", 200));
        assert!(second_started.get());
        assert_eq!(f.network.pending.borrow().len(), 1);
        assert_eq!(second_done.get(), None);
        drop(fetcher);
        assert_eq!(second_done.get(), Some(false));
    }

    #[test]
    fn fetch_started_from_callback_is_kept() {
        for persist in [true, false] {
            check_fetch_started_from_callback_is_kept(persist);
        }
    }
}
