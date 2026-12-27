// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/url_request/url_request.h` and `url_request.cc`.
//!
//! The request is always held as `Rc<RefCell<URLRequest>>`, because the job
//! keeps a `Weak` to it, as the C++ job keeps a raw pointer. Callers must not
//! hold a `borrow_mut` of the request while a method of the job or of the
//! delegate runs.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::time::{Time, TimeTicks};
use chromium_mojom::services::network::public::mojom::cookie_setting_overrides::CookieSettingOverrides;
use chromium_mojom::services::network::public::mojom::site_for_cookies::SiteForCookies;
use net_base_s2::load_flags::{LOAD_IGNORE_LIMITS, LOAD_NORMAL};
use net_base_s2::load_timing_info::LoadTimingInfo;
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::request_priority::{RequestPriority, MAXIMUM_PRIORITY, MINIMUM_PRIORITY};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::idempotency::Idempotency;
use net_base_s3::load_states::{LoadState, LoadStateWithParam};
use net_base_s4::auth::AuthChallengeInfo;
use net_base_s4::isolation_info::IsolationInfo;
use net_cookies_s1::canonical_cookie::{CookieAccessResultList, CookieAndLineAccessResultList};
use net_cookies_s1::cookie_util::StorageAccessStatus;
use net_cookies_s2::cookie_partition_key::CookiePartitionKey;
use net_device_bound_sessions_s1::refresh_result::RefreshResult;
use net_device_bound_sessions_s1::session_key::SessionKey;
use net_device_bound_sessions_s1::session_service::OnAccessCallback;
use net_device_bound_sessions_s1::session_usage::SessionUsage;
use net_extras_s1::device_bound_session_mode::DeviceBoundSessionMode;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_extras_s1::redirect_info::RedirectInfo;
use net_extras_s1::referrer_policy::ReferrerPolicy;
use net_extras_s1::storage_access_status_cache::StorageAccessStatusCache;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::source_stream_type::{SourceStreamType, SourceStreamTypeSet};
use net_http_s4::http_response_info::HttpResponseInfo;
use net_log_s1::net_log::NetLog;
use net_log_s1::net_log_source::NetLogSource;
use net_log_s1::net_log_source_type::NetLogSourceType;
use net_url_request_s3::url_request_job::URLRequestJob;
use url_s2::gurl::GURL;
use url_s3::origin::Origin;

/// `URLRequest::kMaxRedirects`. The Fetch spec says a redirect count of
/// twenty is a network error.
pub const K_MAX_REDIRECTS: i32 = 20;

/// `URLRequest::Delegate`. The methods receive the request as a shared handle,
/// so that they can call back into it after the request's borrow is released.
pub trait Delegate {
    /// `OnConnected`. Returns `OK` by default. The C++ default ignores the
    /// callback, which the caller drops here.
    fn on_connected(
        &mut self,
        _request: &Rc<RefCell<URLRequest>>,
        _info: &net_http_s8::transport_info::TransportInfo,
        _callback: CompletionOnceCallback,
    ) -> i32 {
        net_base_s2::net_error_list::OK
    }

    /// `OnReceivedRedirect`. Does nothing by default: the redirect is followed
    /// and `defer_redirect` stays false.
    fn on_received_redirect(
        &mut self,
        _request: &Rc<RefCell<URLRequest>>,
        _redirect_info: &RedirectInfo,
        _defer_redirect: &mut bool,
    ) {
    }

    /// `OnReadCompleted`. Required, as in C++.
    fn on_read_completed(&mut self, request: &Rc<RefCell<URLRequest>>, bytes_read: i32);
}

/// `base::TimeTicks` values that `ConvertRealLoadTimesToBlockingTimes` moves.
/// The C++ function edits a `LoadTimingInfo` in place.
pub fn convert_real_load_times_to_blocking_times(load_timing_info: &mut LoadTimingInfo) {
    debug_assert!(!load_timing_info.request_start.is_null());
    let mut block_on_connect: TimeTicks = load_timing_info.request_start;
    if !load_timing_info.proxy_resolve_start.is_null() {
        debug_assert!(!load_timing_info.proxy_resolve_end.is_null());
        if load_timing_info.proxy_resolve_start < load_timing_info.request_start {
            load_timing_info.proxy_resolve_start = load_timing_info.request_start;
        }
        if load_timing_info.proxy_resolve_end < load_timing_info.request_start {
            load_timing_info.proxy_resolve_end = load_timing_info.request_start;
        }
        block_on_connect = load_timing_info.proxy_resolve_end;
    }
    if !load_timing_info.receive_headers_start.is_null()
        && load_timing_info.receive_headers_start < block_on_connect
    {
        load_timing_info.receive_headers_start = block_on_connect;
    }
    if !load_timing_info
        .receive_non_informational_headers_start
        .is_null()
        && load_timing_info.receive_non_informational_headers_start < block_on_connect
    {
        load_timing_info.receive_non_informational_headers_start = block_on_connect;
    }
    let connect_timing = &mut load_timing_info.connect_timing;
    if !connect_timing.domain_lookup_start.is_null() {
        debug_assert!(!connect_timing.domain_lookup_end.is_null());
        if connect_timing.domain_lookup_start < block_on_connect {
            connect_timing.domain_lookup_start = block_on_connect;
        }
        if connect_timing.domain_lookup_end < block_on_connect {
            connect_timing.domain_lookup_end = block_on_connect;
        }
    }
    if !connect_timing.connect_start.is_null() {
        debug_assert!(!connect_timing.connect_end.is_null());
        if connect_timing.connect_start < block_on_connect {
            connect_timing.connect_start = block_on_connect;
        }
        if connect_timing.connect_end < block_on_connect {
            connect_timing.connect_end = block_on_connect;
        }
    }
    if !connect_timing.ssl_start.is_null() {
        debug_assert!(!connect_timing.ssl_end.is_null());
        if connect_timing.ssl_start < block_on_connect {
            connect_timing.ssl_start = block_on_connect;
        }
        if connect_timing.ssl_end < block_on_connect {
            connect_timing.ssl_end = block_on_connect;
        }
    }
}

/// `CreateNetLogWithSource`: uses the given source, or a new one of type
/// `URL_REQUEST`.
pub fn create_net_log_with_source(
    net_log: Option<&NetLog>,
    net_log_source: Option<NetLogSource>,
) -> NetLogWithSource<'_> {
    match net_log_source {
        Some(source) => NetLogWithSource::make_from_source(net_log, &source),
        None => NetLogWithSource::make(net_log, NetLogSourceType::UrlRequest),
    }
}

/// `net::URLRequest`: the asynchronous load of a data stream from a URL.
///
/// The request owns its job. The job is created by `StartJob`, which is not
/// ported yet (see the crate documentation).
/// The arguments of `URLRequest`'s constructor, as one value.
pub struct URLRequestParams {
    /// `url`: the first URL of the chain.
    pub url: GURL,
    /// `priority`.
    pub priority: RequestPriority,
    /// `delegate`. Not stored yet: the delegate is needed by the lifecycle,
    /// which is not ported.
    pub delegate: Option<Weak<RefCell<dyn Delegate>>>,
    /// `traffic_annotation`.
    pub traffic_annotation: net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag,
    /// `is_for_websockets`.
    pub is_for_websockets: bool,
    /// `target_network`.
    pub target_network: net_base_s3::network_handle::NetworkHandle,
    /// `net_log_source`, when the caller gives one.
    pub net_log_source: Option<NetLogSource>,
    /// The net log, if any.
    pub net_log: Option<Arc<NetLog>>,
    /// `creation_time_`.
    pub creation_time: TimeTicks,
}

pub struct URLRequest {
    /// `net_log_`.
    net_log_handle: Option<Arc<NetLog>>,
    net_log_source: Option<NetLogSource>,
    /// `job_`: the job that does the work, owned by the request.
    job: Option<URLRequestJob>,
    /// `url_chain_`. Never empty.
    url_chain: Vec<GURL>,
    /// `site_for_cookies_`.
    site_for_cookies: SiteForCookies,
    /// `isolation_info_`.
    isolation_info: IsolationInfo,
    /// `cookie_partition_key_`, recalculated when the isolation info changes.
    cookie_partition_key: Option<CookiePartitionKey>,
    /// `ignore_unsafe_method_for_same_site_lax_`.
    ignore_unsafe_method_for_same_site_lax: bool,
    /// `force_main_frame_for_same_site_cookies_`.
    force_main_frame_for_same_site_cookies: bool,
    /// `is_shared_resource_`.
    is_shared_resource: bool,
    /// `initiator_`. `None` for a browser-initiated top-level navigation.
    initiator: Option<Origin>,
    /// `method_`. Case-sensitive, "GET" by default.
    method: String,
    /// `referrer_`, as bytes: the C++ string may hold any bytes.
    referrer: Vec<u8>,
    /// `referrer_policy_`.
    referrer_policy: ReferrerPolicy,
    /// `first_party_url_policy_`.
    first_party_url_policy: net_extras_s1::redirect_info::FirstPartyURLPolicy,
    /// `extra_request_headers_`.
    extra_request_headers: HttpRequestHeaders,
    /// `partial_load_flags_`.
    partial_load_flags: i32,
    /// `per_hop_load_flags_`.
    per_hop_load_flags: i32,
    /// `allow_credentials_`.
    allow_credentials: bool,
    /// `status_`: `OK` or a net error. `ERR_ABORTED` is kept too.
    status: i32,
    /// `is_created_from_network_anonymization_key_`.
    is_created_from_network_anonymization_key: bool,
    /// `response_info_`.
    response_info: HttpResponseInfo,
    /// `is_pending_`.
    is_pending: bool,
    /// `is_redirecting_`.
    is_redirecting: bool,
    /// `priority_`.
    priority: RequestPriority,
    /// `priority_incremental_`.
    priority_incremental: bool,
    /// `received_response_content_length_`.
    received_response_content_length: i64,
    /// `creation_time_`.
    creation_time: TimeTicks,
    /// `proxy_chain_`.
    proxy_chain: ProxyChain,
    /// `traffic_annotation_`, as the tag's string value.
    traffic_annotation: net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag,
    /// `is_for_websockets_`.
    is_for_websockets: bool,
    /// `target_network_`.
    target_network: net_base_s3::network_handle::NetworkHandle,
    /// `upgrade_if_insecure_`.
    upgrade_if_insecure: bool,
    /// `ad_tagged_`.
    ad_tagged: bool,
    /// `reporting_upload_depth_`.
    reporting_upload_depth: i32,
    /// `client_side_content_decoding_enabled_`.
    client_side_content_decoding_enabled: bool,
    /// `send_client_certs_`.
    send_client_certs: bool,
    /// `treat_all_redirects_as_safe_`.
    treat_all_redirects_as_safe: bool,
    /// `calling_delegate_`.
    calling_delegate: bool,
    /// `blocked_by_`.
    blocked_by: String,
    /// `use_blocked_by_as_load_param_`.
    use_blocked_by_as_load_param: bool,
    /// `secure_dns_policy_`.
    secure_dns_policy: net_ssl_s1::secure_dns_policy::SecureDnsPolicy,
    /// `socket_tag_`.
    socket_tag: net_socket_s1::socket_tag::SocketTag,
    /// `accepted_stream_types_`. `None` when the request does not set them.
    accepted_stream_types: Option<SourceStreamTypeSet>,
    /// `cookie_setting_overrides_`.
    cookie_setting_overrides: CookieSettingOverrides,
    /// `maybe_sent_cookies_`.
    maybe_sent_cookies: CookieAccessResultList,
    /// `maybe_stored_cookies_`.
    maybe_stored_cookies: CookieAndLineAccessResultList,
    /// `idempotency_`.
    idempotency: Idempotency,
    /// `storage_access_status_`.
    storage_access_status: StorageAccessStatusCache<StorageAccessStatus>,
    /// `device_bound_session_access_callback_`. `None` is the null callback.
    device_bound_session_access_callback: Option<OnAccessCallback>,
    /// `device_bound_session_mode_`.
    device_bound_session_mode: DeviceBoundSessionMode,
    /// `device_bound_session_usage_`. The sorted map is the `flat_map`.
    device_bound_session_usage: BTreeMap<SessionKey, SessionUsage>,
    /// `device_bound_session_deferrals_`.
    device_bound_session_deferrals: BTreeMap<SessionKey, RefreshResult>,
}

impl URLRequest {
    /// `URLRequest(pass_key, url, priority, delegate, context, ...)`. In C++
    /// only the context makes requests, through `CreateRequest`. The `url` is
    /// the first entry of the URL chain. The caller gives the creation time,
    /// which C++ takes from `TimeTicks::Now()`.
    pub fn new(params: URLRequestParams) -> Rc<RefCell<URLRequest>> {
        let URLRequestParams {
            url,
            priority,
            delegate: _,
            traffic_annotation,
            is_for_websockets,
            target_network,
            net_log_source,
            net_log,
            creation_time,
        } = params;
        Rc::new(RefCell::new(URLRequest {
            net_log_handle: net_log,
            net_log_source,
            job: None,
            url_chain: vec![url],
            site_for_cookies: SiteForCookies::default(),
            isolation_info: IsolationInfo::new_empty(),
            cookie_partition_key: None,
            ignore_unsafe_method_for_same_site_lax: false,
            force_main_frame_for_same_site_cookies: false,
            is_shared_resource: false,
            initiator: None,
            method: "GET".to_string(),
            referrer: Vec::new(),
            referrer_policy: ReferrerPolicy::ClearOnTransitionFromSecureToInsecure,
            first_party_url_policy:
                net_extras_s1::redirect_info::FirstPartyURLPolicy::NeverChangeUrl,
            extra_request_headers: HttpRequestHeaders::new(),
            partial_load_flags: LOAD_NORMAL,
            per_hop_load_flags: LOAD_NORMAL,
            allow_credentials: true,
            status: net_base_s2::net_error_list::OK,
            is_created_from_network_anonymization_key: false,
            response_info: HttpResponseInfo::default(),
            is_pending: false,
            is_redirecting: false,
            priority,
            priority_incremental: false,
            received_response_content_length: 0,
            creation_time,
            proxy_chain: ProxyChain::default(),
            traffic_annotation,
            is_for_websockets,
            target_network,
            upgrade_if_insecure: false,
            ad_tagged: false,
            reporting_upload_depth: 0,
            client_side_content_decoding_enabled: false,
            send_client_certs: true,
            treat_all_redirects_as_safe: false,
            calling_delegate: false,
            blocked_by: String::new(),
            use_blocked_by_as_load_param: false,
            secure_dns_policy: net_ssl_s1::secure_dns_policy::SecureDnsPolicy::Allow,
            socket_tag: Default::default(),
            accepted_stream_types: None,
            cookie_setting_overrides: CookieSettingOverrides::default(),
            maybe_sent_cookies: Vec::new(),
            maybe_stored_cookies: Vec::new(),
            idempotency: Idempotency::Default,
            storage_access_status: StorageAccessStatusCache::default(),
            device_bound_session_access_callback: None,
            device_bound_session_mode: DeviceBoundSessionMode::Allowed,
            device_bound_session_usage: BTreeMap::new(),
            device_bound_session_deferrals: BTreeMap::new(),
        }))
    }

    /// `original_url()`: the first URL of the chain.
    pub fn original_url(&self) -> &GURL {
        &self.url_chain[0]
    }

    /// `url_chain()`.
    pub fn url_chain(&self) -> &[GURL] {
        &self.url_chain
    }

    /// `url()`: the last URL of the chain.
    pub fn url(&self) -> &GURL {
        self.url_chain.last().unwrap_or(&self.url_chain[0])
    }

    /// `site_for_cookies()`.
    pub fn site_for_cookies(&self) -> &SiteForCookies {
        &self.site_for_cookies
    }

    /// `set_site_for_cookies()`. Only before `Start()`.
    pub fn set_site_for_cookies(&mut self, site_for_cookies: SiteForCookies) {
        debug_assert!(!self.is_pending);
        self.site_for_cookies = site_for_cookies;
    }

    /// `isolation_info()`.
    pub fn isolation_info(&self) -> &IsolationInfo {
        &self.isolation_info
    }

    /// `cookie_partition_key()`.
    pub fn cookie_partition_key(&self) -> Option<&CookiePartitionKey> {
        self.cookie_partition_key.as_ref()
    }

    /// `ignore_unsafe_method_for_same_site_lax()`.
    pub fn ignore_unsafe_method_for_same_site_lax(&self) -> bool {
        self.ignore_unsafe_method_for_same_site_lax
    }

    /// `set_ignore_unsafe_method_for_same_site_lax()`.
    pub fn set_ignore_unsafe_method_for_same_site_lax(&mut self, allow: bool) {
        self.ignore_unsafe_method_for_same_site_lax = allow;
    }

    /// `force_main_frame_for_same_site_cookies()`.
    pub fn force_main_frame_for_same_site_cookies(&self) -> bool {
        self.force_main_frame_for_same_site_cookies
    }

    /// `set_force_main_frame_for_same_site_cookies()`.
    pub fn set_force_main_frame_for_same_site_cookies(&mut self, value: bool) {
        self.force_main_frame_for_same_site_cookies = value;
    }

    /// `is_shared_resource()`.
    pub fn is_shared_resource(&self) -> bool {
        self.is_shared_resource
    }

    /// `set_is_shared_resource()`.
    pub fn set_is_shared_resource(&mut self, value: bool) {
        self.is_shared_resource = value;
    }

    /// `initiator()`.
    pub fn initiator(&self) -> Option<&Origin> {
        self.initiator.as_ref()
    }

    /// `set_initiator()`. Only before `Start()`.
    pub fn set_initiator(&mut self, initiator: Option<Origin>) {
        debug_assert!(!self.is_pending);
        self.initiator = initiator;
    }

    /// `method()`.
    pub fn method(&self) -> &str {
        &self.method
    }

    /// `set_method()`. Only before `Start()`.
    pub fn set_method(&mut self, method: &str) {
        debug_assert!(!self.is_pending);
        self.method = method.to_string();
    }

    /// `referrer()`, as bytes.
    pub fn referrer(&self) -> &[u8] {
        &self.referrer
    }

    /// `referrer_policy()`.
    pub fn referrer_policy(&self) -> ReferrerPolicy {
        self.referrer_policy
    }

    /// `set_referrer_policy()`. Only before `Start()`.
    pub fn set_referrer_policy(&mut self, referrer_policy: ReferrerPolicy) {
        debug_assert!(!self.is_pending);
        self.referrer_policy = referrer_policy;
    }

    /// `set_disallow_credentials()`.
    pub fn set_disallow_credentials(&mut self) {
        debug_assert!(!self.is_pending);
        self.allow_credentials = false;
    }

    /// `allow_credentials()`.
    pub fn allow_credentials(&self) -> bool {
        self.allow_credentials
    }

    /// `first_party_url_policy()`.
    pub fn first_party_url_policy(&self) -> net_extras_s1::redirect_info::FirstPartyURLPolicy {
        self.first_party_url_policy
    }

    /// `set_first_party_url_policy()`. Only before `Start()`.
    pub fn set_first_party_url_policy(
        &mut self,
        first_party_url_policy: net_extras_s1::redirect_info::FirstPartyURLPolicy,
    ) {
        debug_assert!(!self.is_pending);
        self.first_party_url_policy = first_party_url_policy;
    }

    /// `extra_request_headers()`.
    pub fn extra_request_headers(&self) -> &HttpRequestHeaders {
        &self.extra_request_headers
    }

    /// `SetExtraRequestHeaderByName`.
    pub fn set_extra_request_header_by_name(&mut self, name: &[u8], value: &[u8], overwrite: bool) {
        debug_assert!(!self.is_pending || self.is_redirecting);
        if overwrite {
            self.extra_request_headers.set_header(name, value);
        } else {
            self.extra_request_headers
                .set_header_if_missing(name, value);
        }
    }

    /// `RemoveRequestHeaderByName`.
    pub fn remove_request_header_by_name(&mut self, name: &[u8]) {
        debug_assert!(!self.is_pending || self.is_redirecting);
        self.extra_request_headers.remove_header(name);
    }

    /// `SetExtraRequestHeaders`.
    pub fn set_extra_request_headers(&mut self, headers: HttpRequestHeaders) {
        debug_assert!(!self.is_pending);
        self.extra_request_headers = headers;
    }

    /// `load_flags()`: the partial flags or'ed with the per-hop flags.
    pub fn load_flags(&self) -> i32 {
        self.partial_load_flags | self.per_hop_load_flags
    }

    /// `set_per_hop_load_flags()`.
    pub fn set_per_hop_load_flags(&mut self, flags: i32) {
        self.per_hop_load_flags = flags;
    }

    /// `creation_time()`.
    pub fn creation_time(&self) -> TimeTicks {
        self.creation_time
    }

    /// `request_time()`.
    pub fn request_time(&self) -> Time {
        self.response_info.request_time
    }

    /// `response_time()`.
    pub fn response_time(&self) -> Time {
        self.response_info.response_time
    }

    /// `original_response_time()`.
    pub fn original_response_time(&self) -> Time {
        self.response_info.original_response_time
    }

    /// `was_cached()`.
    pub fn was_cached(&self) -> bool {
        self.response_info.was_cached
    }

    /// `was_fetched_via_spdy()`.
    pub fn was_fetched_via_spdy(&self) -> bool {
        self.response_info.was_fetched_via_spdy
    }

    /// `ssl_info()`.
    pub fn ssl_info(&self) -> &net_ssl_s1::ssl_info::SSLInfo {
        &self.response_info.ssl_info
    }

    /// `response_info()`.
    pub fn response_info(&self) -> &HttpResponseInfo {
        &self.response_info
    }

    /// `response_headers()`: the response headers, if the response started.
    pub fn response_headers(&self) -> Option<&HttpResponseHeaders> {
        self.response_info.headers.as_deref()
    }

    /// `auth_challenge_info()`.
    pub fn auth_challenge_info(&self) -> Option<&AuthChallengeInfo> {
        self.response_info.auth_challenge.as_ref()
    }

    /// `is_created_from_network_anonymization_key()`.
    pub fn is_created_from_network_anonymization_key(&self) -> bool {
        self.is_created_from_network_anonymization_key
    }

    /// `secure_dns_policy()`.
    pub fn secure_dns_policy(&self) -> net_ssl_s1::secure_dns_policy::SecureDnsPolicy {
        self.secure_dns_policy
    }

    /// `is_pending()`.
    pub fn is_pending(&self) -> bool {
        self.is_pending
    }

    /// `is_redirecting()`.
    pub fn is_redirecting(&self) -> bool {
        self.is_redirecting
    }

    /// `net_log()`.
    pub fn net_log(&self) -> NetLogWithSource<'_> {
        match self.net_log_source {
            Some(source) => {
                NetLogWithSource::make_from_source(self.net_log_handle.as_deref(), &source)
            }
            None => {
                NetLogWithSource::make(self.net_log_handle.as_deref(), NetLogSourceType::UrlRequest)
            }
        }
    }

    /// `priority()`.
    pub fn priority(&self) -> RequestPriority {
        self.priority
    }

    /// `priority_incremental()`.
    pub fn priority_incremental(&self) -> bool {
        self.priority_incremental
    }

    /// `set_received_response_content_length()`.
    pub fn set_received_response_content_length(&mut self, received_content_length: i64) {
        self.received_response_content_length = received_content_length;
    }

    /// `received_response_content_length()`.
    pub fn received_response_content_length(&self) -> i64 {
        self.received_response_content_length
    }

    /// `proxy_chain()`.
    pub fn proxy_chain(&self) -> &ProxyChain {
        &self.proxy_chain
    }

    /// `traffic_annotation()`.
    pub fn traffic_annotation(
        &self,
    ) -> &net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag {
        &self.traffic_annotation
    }

    /// `is_for_websockets()`.
    pub fn is_for_websockets(&self) -> bool {
        self.is_for_websockets
    }

    /// `target_network()`.
    pub fn target_network(&self) -> net_base_s3::network_handle::NetworkHandle {
        self.target_network
    }

    /// `set_upgrade_if_insecure()`.
    pub fn set_upgrade_if_insecure(&mut self, upgrade_if_insecure: bool) {
        self.upgrade_if_insecure = upgrade_if_insecure;
    }

    /// `upgrade_if_insecure()`.
    pub fn upgrade_if_insecure(&self) -> bool {
        self.upgrade_if_insecure
    }

    /// `reporting_upload_depth()`. The C++ field exists only with
    /// `ENABLE_REPORTING`, which is on for Linux.
    pub fn reporting_upload_depth(&self) -> i32 {
        self.reporting_upload_depth
    }

    /// `set_reporting_upload_depth()`.
    pub fn set_reporting_upload_depth(&mut self, reporting_upload_depth: i32) {
        debug_assert!(!self.is_pending);
        self.reporting_upload_depth = reporting_upload_depth;
    }

    /// `set_ad_tagged()`.
    pub fn set_ad_tagged(&mut self, ad_tagged: bool) {
        self.ad_tagged = ad_tagged;
    }

    /// `ad_tagged()`.
    pub fn ad_tagged(&self) -> bool {
        self.ad_tagged
    }

    /// `set_client_side_content_decoding_enabled()`.
    pub fn set_client_side_content_decoding_enabled(&mut self, enabled: bool) {
        self.client_side_content_decoding_enabled = enabled;
    }

    /// `client_side_content_decoding_enabled()`.
    pub fn client_side_content_decoding_enabled(&self) -> bool {
        self.client_side_content_decoding_enabled
    }

    /// `set_send_client_certs()`.
    pub fn set_send_client_certs(&mut self, send_client_certs: bool) {
        self.send_client_certs = send_client_certs;
    }

    /// `send_client_certs()`.
    pub fn send_client_certs(&self) -> bool {
        self.send_client_certs
    }

    /// `set_treat_all_redirects_as_safe()`.
    pub fn set_treat_all_redirects_as_safe(&mut self, treat_as_safe: bool) {
        self.treat_all_redirects_as_safe = treat_as_safe;
    }

    /// `treat_all_redirects_as_safe()`.
    pub fn treat_all_redirects_as_safe(&self) -> bool {
        self.treat_all_redirects_as_safe
    }

    /// `socket_tag()`.
    pub fn socket_tag(&self) -> &net_socket_s1::socket_tag::SocketTag {
        &self.socket_tag
    }

    /// `failed()`: the status is an error other than `ERR_IO_PENDING`.
    pub fn failed(&self) -> bool {
        self.status != net_base_s2::net_error_list::OK
            && self.status != net_base_s2::net_error_list::ERR_IO_PENDING
    }

    /// `status()`.
    pub fn status(&self) -> i32 {
        self.status
    }

    /// `set_status()`.
    pub fn set_status(&mut self, status: i32) {
        self.status = status;
    }

    /// `set_is_pending()`.
    pub fn set_is_pending(&mut self, value: bool) {
        self.is_pending = value;
    }

    /// `GetLoadState()`. A request that waits for the delegate or for a
    /// block reports `WaitingForDelegate`; otherwise the job's state, or `Idle`.
    pub fn get_load_state(&self) -> LoadStateWithParam {
        if self.calling_delegate || !self.blocked_by.is_empty() {
            let param: Vec<u16> = if self.use_blocked_by_as_load_param {
                self.blocked_by.encode_utf16().collect()
            } else {
                Vec::new()
            };
            return LoadStateWithParam {
                state: LoadState::WaitingForDelegate,
                param,
            };
        }
        let state = match &self.job {
            Some(job) => job.hooks().borrow().get_load_state(),
            None => LoadState::Idle,
        };
        LoadStateWithParam {
            state,
            param: Vec::new(),
        }
    }

    /// `GetTotalReceivedBytes()`.
    pub fn get_total_received_bytes(&self) -> i64 {
        match &self.job {
            Some(job) => job.hooks().borrow().get_total_received_bytes(),
            None => 0,
        }
    }

    /// `GetTotalSentBytes()`.
    pub fn get_total_sent_bytes(&self) -> i64 {
        match &self.job {
            Some(job) => job.hooks().borrow().get_total_sent_bytes(),
            None => 0,
        }
    }

    /// `GetRawBodyBytes()`. The received body bytes, or else the bytes read
    /// before the filters.
    pub fn get_raw_body_bytes(&self) -> i64 {
        match &self.job {
            None => 0,
            Some(job) => {
                let received = job.hooks().borrow().get_received_body_bytes();
                if received != 0 {
                    received
                } else {
                    job.prefilter_bytes_read()
                }
            }
        }
    }

    /// `SetPriority()`: the job is told of the new priority, only when the
    /// priority changes.
    pub fn set_priority(&mut self, priority: RequestPriority) {
        debug_assert!(priority >= MINIMUM_PRIORITY);
        debug_assert!(priority <= MAXIMUM_PRIORITY);
        debug_assert!(
            (self.load_flags() & LOAD_IGNORE_LIMITS) == 0 || priority == MAXIMUM_PRIORITY
        );
        if self.priority == priority {
            return;
        }
        self.priority = priority;
        if let Some(job) = &self.job {
            job.hooks().borrow_mut().set_priority(priority);
        }
    }

    /// `SetPriorityIncremental()`.
    pub fn set_priority_incremental(&mut self, priority_incremental: bool) {
        self.priority_incremental = priority_incremental;
    }

    /// `accepted_stream_types()`.
    pub fn accepted_stream_types(&self) -> Option<SourceStreamTypeSet> {
        self.accepted_stream_types
    }

    /// `set_accepted_stream_types()`. The set must not hold `None` or `Unknown`.
    pub fn set_accepted_stream_types(&mut self, types: Option<SourceStreamTypeSet>) {
        if let Some(types) = &types {
            debug_assert!(!types.has(SourceStreamType::None));
            debug_assert!(!types.has(SourceStreamType::Unknown));
        }
        self.accepted_stream_types = types;
    }

    /// `cookie_setting_overrides()`.
    pub fn cookie_setting_overrides(&self) -> &CookieSettingOverrides {
        &self.cookie_setting_overrides
    }

    /// `cookie_setting_overrides()` for writing: C++ returns a mutable
    /// reference from the same name.
    pub fn cookie_setting_overrides_mut(&mut self) -> &mut CookieSettingOverrides {
        &mut self.cookie_setting_overrides
    }

    /// `maybe_sent_cookies()`.
    pub fn maybe_sent_cookies(&self) -> &CookieAccessResultList {
        &self.maybe_sent_cookies
    }

    /// `maybe_stored_cookies()`.
    pub fn maybe_stored_cookies(&self) -> &CookieAndLineAccessResultList {
        &self.maybe_stored_cookies
    }

    /// `set_maybe_sent_cookies()`.
    pub fn set_maybe_sent_cookies(&mut self, cookies: CookieAccessResultList) {
        self.maybe_sent_cookies = cookies;
    }

    /// `set_maybe_stored_cookies()`.
    pub fn set_maybe_stored_cookies(&mut self, cookies: CookieAndLineAccessResultList) {
        self.maybe_stored_cookies = cookies;
    }

    /// `SetIdempotency()`.
    pub fn set_idempotency(&mut self, idempotency: Idempotency) {
        self.idempotency = idempotency;
    }

    /// `GetIdempotency()`.
    pub fn get_idempotency(&self) -> Idempotency {
        self.idempotency
    }

    /// `set_storage_access_status()`.
    pub fn set_storage_access_status(
        &mut self,
        status: StorageAccessStatusCache<StorageAccessStatus>,
    ) {
        self.storage_access_status = status;
    }

    /// `reset_storage_access_status()`.
    pub fn reset_storage_access_status(&mut self) {
        self.storage_access_status.reset();
    }

    /// `storage_access_status()`.
    pub fn storage_access_status(&self) -> StorageAccessStatusCache<StorageAccessStatus> {
        self.storage_access_status.clone()
    }

    /// `SetDeviceBoundSessionAccessCallback()`. `None` is the null callback.
    pub fn set_device_bound_session_access_callback(&mut self, callback: Option<OnAccessCallback>) {
        self.device_bound_session_access_callback = callback;
    }

    /// `device_bound_session_access_callback()`: a copy of the callback.
    pub fn device_bound_session_access_callback(&self) -> Option<OnAccessCallback> {
        self.device_bound_session_access_callback.clone()
    }

    /// `device_bound_session_mode()`.
    pub fn device_bound_session_mode(&self) -> DeviceBoundSessionMode {
        self.device_bound_session_mode
    }

    /// `set_device_bound_session_mode()`.
    pub fn set_device_bound_session_mode(&mut self, mode: DeviceBoundSessionMode) {
        self.device_bound_session_mode = mode;
    }

    /// `device_bound_session_usage()`.
    // A key holds a URL, whose cache does not change the order.
    #[allow(clippy::mutable_key_type)]
    pub fn device_bound_session_usage(&self) -> &BTreeMap<SessionKey, SessionUsage> {
        &self.device_bound_session_usage
    }

    /// `set_device_bound_session_usage()`: sets the usage of one key, as
    /// `flat_map::operator[]` does.
    pub fn set_device_bound_session_usage(&mut self, key: &SessionKey, usage: SessionUsage) {
        self.device_bound_session_usage.insert(key.clone(), usage);
    }

    /// `device_bound_session_deferrals()`.
    // A key holds a URL, whose cache does not change the order.
    #[allow(clippy::mutable_key_type)]
    pub fn device_bound_session_deferrals(&self) -> &BTreeMap<SessionKey, RefreshResult> {
        &self.device_bound_session_deferrals
    }

    /// `AddDeviceBoundSessionDeferral()`: sets the result of one key, as
    /// `flat_map::operator[]` does.
    pub fn add_device_bound_session_deferral(
        &mut self,
        deferral: &SessionKey,
        result: RefreshResult,
    ) {
        self.device_bound_session_deferrals
            .insert(deferral.clone(), result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::TimeTicks;
    use net_base_s2::load_flags::LOAD_IGNORE_LIMITS;
    use net_base_s3::network_handle::INVALID_NETWORK_HANDLE;
    use net_log_s1::network_traffic_annotation::{
        define_network_traffic_annotation, StringLiteralToHash,
    };

    fn new_request(priority: RequestPriority) -> Rc<RefCell<URLRequest>> {
        URLRequest::new(URLRequestParams {
            url: GURL::default(),
            priority,
            delegate: None,
            traffic_annotation: define_network_traffic_annotation(
                StringLiteralToHash::new("url_request_test"),
                "Test annotation for the URLRequest tests.",
            ),
            is_for_websockets: false,
            target_network: INVALID_NETWORK_HANDLE,
            net_log_source: None,
            net_log: None,
            creation_time: TimeTicks::default(),
        })
    }

    #[test]
    fn reporting_upload_depth_defaults_to_zero_and_is_set() {
        let request = new_request(RequestPriority::Medium);
        assert_eq!(request.borrow().reporting_upload_depth(), 0);
        request.borrow_mut().set_reporting_upload_depth(2);
        assert_eq!(request.borrow().reporting_upload_depth(), 2);
    }

    #[test]
    fn set_priority_changes_the_priority_when_it_differs() {
        let request = new_request(RequestPriority::Medium);
        request.borrow_mut().set_priority(RequestPriority::Highest);
        assert_eq!(request.borrow().priority(), RequestPriority::Highest);
        // Setting the same priority again leaves it as it is.
        request.borrow_mut().set_priority(RequestPriority::Highest);
        assert_eq!(request.borrow().priority(), RequestPriority::Highest);
    }

    #[test]
    fn data_fields_have_the_defaults_of_the_c_plus_plus_members() {
        let request = new_request(RequestPriority::Medium);
        let request = request.borrow();
        assert_eq!(request.get_idempotency(), Idempotency::Default);
        assert_eq!(
            request.device_bound_session_mode(),
            DeviceBoundSessionMode::Allowed
        );
        assert!(request.maybe_sent_cookies().is_empty());
        assert!(request.maybe_stored_cookies().is_empty());
        assert!(request.device_bound_session_usage().is_empty());
        assert!(request.device_bound_session_deferrals().is_empty());
        assert!(request.device_bound_session_access_callback().is_none());
        assert!(!request.storage_access_status().is_set());
    }

    #[test]
    fn idempotency_and_device_bound_session_mode_are_set() {
        let request = new_request(RequestPriority::Medium);
        request
            .borrow_mut()
            .set_idempotency(Idempotency::Idempotent);
        assert_eq!(request.borrow().get_idempotency(), Idempotency::Idempotent);
        request
            .borrow_mut()
            .set_device_bound_session_mode(DeviceBoundSessionMode::Disabled);
        assert_eq!(
            request.borrow().device_bound_session_mode(),
            DeviceBoundSessionMode::Disabled
        );
    }

    #[test]
    fn device_bound_session_maps_keep_one_entry_per_key() {
        let request = new_request(RequestPriority::Medium);
        let key = SessionKey {
            id: net_device_bound_sessions_s1::session_key::Id("session".to_string()),
            ..Default::default()
        };
        let mut request = request.borrow_mut();
        request.set_device_bound_session_usage(&key, SessionUsage::NoSiteMatchNotInScope);
        request.set_device_bound_session_usage(&key, SessionUsage::SiteMatchNotInScope);
        assert_eq!(request.device_bound_session_usage().len(), 1);
        assert_eq!(
            request.device_bound_session_usage().get(&key),
            Some(&SessionUsage::SiteMatchNotInScope)
        );
        request.add_device_bound_session_deferral(&key, RefreshResult::ServerError);
        request.add_device_bound_session_deferral(&key, RefreshResult::Refreshed);
        assert_eq!(request.device_bound_session_deferrals().len(), 1);
        assert_eq!(
            request.device_bound_session_deferrals().get(&key),
            Some(&RefreshResult::Refreshed)
        );
    }

    #[test]
    fn set_priority_to_maximum_with_load_ignore_limits_is_accepted() {
        let request = new_request(RequestPriority::Highest);
        request
            .borrow_mut()
            .set_per_hop_load_flags(LOAD_IGNORE_LIMITS);
        request.borrow_mut().set_priority(RequestPriority::Highest);
        assert_eq!(request.borrow().priority(), RequestPriority::Highest);
    }
}
