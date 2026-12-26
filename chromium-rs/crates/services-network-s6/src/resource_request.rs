// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/public/cpp/resource_request.{h,cc}`.
//!
//! The C++ copy constructor and copy assignment of `ResourceRequest` and of its
//! `TrustedParams` clone the mojo observers they hold, which needs a task queue
//! for the new pipes. So a copy is made with `copy_with`, which takes the queue,
//! and `ResourceRequest` does not implement `Clone`.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::token::UnguessableToken;
use chromium_mojom::bindings::{self, DataPipeProducer, PendingReceiver, PendingRemote};
use chromium_mojom::services::network::public::mojom::accept_ch_frame_observer::AcceptCHFrameObserver;
use chromium_mojom::services::network::public::mojom::client_security_state::ClientSecurityState;
use chromium_mojom::services::network::public::mojom::cookie_access_observer::CookieAccessObserver;
use chromium_mojom::services::network::public::mojom::cors::CorsPreflightPolicy;
use chromium_mojom::services::network::public::mojom::device_bound_sessions::DeviceBoundSessionAccessObserver;
use chromium_mojom::services::network::public::mojom::devtools_observer::DevToolsObserver;
use chromium_mojom::services::network::public::mojom::fetch_api::{
    CredentialsMode, RedirectMode, RequestDestination, RequestMode,
};
use chromium_mojom::services::network::public::mojom::ip_address_space::IPAddressSpace;
use chromium_mojom::services::network::public::mojom::permissions_policy::permissions_policy::PermissionsPolicy;
use chromium_mojom::services::network::public::mojom::referrer_policy::ReferrerPolicy as MojomReferrerPolicy;
use chromium_mojom::services::network::public::mojom::shared_dictionary_access_observer::SharedDictionaryAccessObserver;
use chromium_mojom::services::network::public::mojom::trust_token_access_observer::TrustTokenAccessObserver;
use chromium_mojom::services::network::public::mojom::url_loader_network_service_observer::URLLoaderNetworkServiceObserver;
use chromium_mojom::services::network::public::mojom::web_bundle_handle::WebBundleHandle;
use chromium_mojom::services::network::public::mojom::web_client_hints_types::WebClientHintsType;
use components_crash_s1::crash_key::{CrashKeyString, ScopedCrashKeyString};
use net_base_s1::registry_controlled_domain::SuffixSet;
use net_base_s2::load_flags::{
    LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE, LOAD_DO_NOT_SAVE_COOKIES,
    LOAD_DO_NOT_USE_EMBEDDED_IDENTITY, LOAD_IGNORE_LIMITS, LOAD_ONLY_FROM_CACHE, LOAD_PREFETCH,
    LOAD_RESTRICTED_PREFETCH_FOR_MAIN_FRAME, LOAD_SKIP_CACHE_VALIDATION,
    LOAD_SUPPORT_ASYNC_REVALIDATION, LOAD_VALIDATE_CACHE,
};
use net_base_s2::request_priority::{RequestPriority, DEFAULT_PRIORITY_INCREMENTAL};
use net_base_s4::isolation_info::IsolationInfo;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_extras_s1::redirect_info::RedirectInfo;
use net_extras_s1::referrer_policy::ReferrerPolicy;
use net_http_s1::http_request_headers::{HttpRequestHeaders, GET_METHOD};
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::source_stream_type::SourceStreamType;
use net_log_s1::net_log_source::NetLogSource;
use net_log_s1::status::StorageAccessApiStatus;
use net_socket_s1::socket_tag::SocketTag;
use services_network_s1::resource_request_body::ResourceRequestBody;
use services_network_s5::public::cpp::fetch_retry_options::FetchRetryOptions;
use services_network_s5::public::cpp::optional_trust_token_params::OptionalTrustTokenParams;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::Origin;

/// `network::SharedDataPipeProducerHandle`: a data pipe producer that can be
/// shared, so that it survives copies of a `ResourceRequest`. Shared with `Rc`.
pub struct SharedDataPipeProducerHandle {
    pub pipe: DataPipeProducer,
}

impl SharedDataPipeProducerHandle {
    pub fn new(pipe: DataPipeProducer) -> Self {
        Self { pipe }
    }
}

/// `ResourceRequest::TrustedParams::EnabledClientHints`.
#[derive(Clone, Debug, Default)]
pub struct EnabledClientHints {
    pub origin: Origin,
    pub is_outermost_main_frame: bool,
    /// The client hints that are enabled for the origin, and currently allowed
    /// to be attached to the request.
    pub hints: Vec<WebClientHintsType>,
    /// The client hints that are persisted for the origin, but are not allowed
    /// now (for example by Permissions Policy). The network service uses this
    /// to skip an IPC to the browser process for an `ACCEPT_CH` frame.
    pub not_allowed_hints: Vec<WebClientHintsType>,
}

impl PartialEq for EnabledClientHints {
    /// The C++ `operator==`. It does not compare `not_allowed_hints`.
    fn eq(&self, other: &Self) -> bool {
        self.origin == other.origin
            && self.is_outermost_main_frame == other.is_outermost_main_frame
            && self.hints == other.hints
    }
}

/// Clones a mojo observer, as the C++ `Clone(PendingRemote*)` helpers do. The
/// remote is unbound and bound again, and the copy gets a new pipe. `clone`
/// makes the call on the observer that gives it the new receiver. A null
/// observer gives a null copy, and is left as it is.
fn clone_observer<T: ?Sized + 'static>(
    queue: &TaskQueue,
    observer: &mut Option<PendingRemote<T>>,
    clone: fn(&T, PendingReceiver<T>),
) -> Option<PendingRemote<T>> {
    let pending = observer.take()?;
    let remote = pending.bind();
    let (new_remote, new_receiver) = bindings::pipe::<T>(queue);
    remote.call(move |target| clone(target, new_receiver));
    *observer = Some(remote.unbind());
    Some(new_remote)
}

/// Whether two optional mojo pending remotes are both absent or both present.
/// Only presence is compared, as the C++ does for `response_body_stream`.
/// `OptionalNetLogInfoEqualsForTesting`: both are absent, or both are present
/// and equal.
fn optional_net_log_info_equals_for_testing(
    lhs: &Option<NetLogSource>,
    rhs: &Option<NetLogSource>,
) -> bool {
    lhs == rhs
}

fn same_presence<T>(a: &Option<T>, b: &Option<T>) -> bool {
    a.is_some() == b.is_some()
}

/// `ResourceRequest::TrustedParams`: the fields that only the browser process
/// may set.
pub struct TrustedParams {
    pub isolation_info: IsolationInfo,
    pub disable_secure_dns: bool,
    pub has_user_activation: bool,
    pub allow_cookies_from_browser: bool,
    pub include_request_cookies_with_response: bool,
    pub enabled_client_hints: Option<EnabledClientHints>,
    pub cookie_observer: Option<PendingRemote<dyn CookieAccessObserver>>,
    pub trust_token_observer: Option<PendingRemote<dyn TrustTokenAccessObserver>>,
    pub url_loader_network_observer: Option<PendingRemote<dyn URLLoaderNetworkServiceObserver>>,
    pub devtools_observer: Option<PendingRemote<dyn DevToolsObserver>>,
    pub device_bound_session_observer: Option<PendingRemote<dyn DeviceBoundSessionAccessObserver>>,
    pub client_security_state: Option<ClientSecurityState>,
    pub accept_ch_frame_observer: Option<PendingRemote<dyn AcceptCHFrameObserver>>,
    pub shared_dictionary_observer: Option<PendingRemote<dyn SharedDictionaryAccessObserver>>,
    /// The pipe must have at least `kMaxBytesToSniff` bytes of capacity when ORB
    /// sniffing is active.
    pub response_body_stream: Option<Rc<SharedDataPipeProducerHandle>>,
    pub expected_response_headers_for_synthetic_response: Option<Rc<HttpResponseHeaders>>,
    /// Whether the requesting context could be allowed to receive access to
    /// unpartitioned storage.
    pub is_storage_access_potentially_allowed: bool,
}

impl Default for TrustedParams {
    /// `TrustedParams()`: the C++ default constructor.
    fn default() -> Self {
        Self::new()
    }
}

impl TrustedParams {
    /// `TrustedParams()`: nothing is set, and storage access is potentially
    /// allowed.
    pub fn new() -> Self {
        Self {
            isolation_info: IsolationInfo::new_empty(),
            disable_secure_dns: false,
            has_user_activation: false,
            allow_cookies_from_browser: false,
            include_request_cookies_with_response: false,
            enabled_client_hints: None,
            cookie_observer: None,
            trust_token_observer: None,
            url_loader_network_observer: None,
            devtools_observer: None,
            device_bound_session_observer: None,
            client_security_state: None,
            accept_ch_frame_observer: None,
            shared_dictionary_observer: None,
            response_body_stream: None,
            expected_response_headers_for_synthetic_response: None,
            is_storage_access_potentially_allowed: true,
        }
    }

    /// The copy constructor: a new value with the same fields. The observers
    /// of `self` are cloned, and the originals stay in `self`.
    pub fn copy_with(&mut self, queue: &TaskQueue) -> Self {
        let mut copy = Self::new();
        copy.assign_from(self, queue);
        copy
    }

    /// `operator=(const TrustedParams&)`: copies every field of `other` into
    /// `self`, and clones its observers.
    pub fn assign_from(&mut self, other: &mut Self, queue: &TaskQueue) {
        self.isolation_info = other.isolation_info.clone();
        self.disable_secure_dns = other.disable_secure_dns;
        self.has_user_activation = other.has_user_activation;
        self.allow_cookies_from_browser = other.allow_cookies_from_browser;
        self.include_request_cookies_with_response = other.include_request_cookies_with_response;
        self.enabled_client_hints = other.enabled_client_hints.clone();
        self.cookie_observer = clone_observer(queue, &mut other.cookie_observer, |t, r| t.clone(r));
        self.trust_token_observer =
            clone_observer(queue, &mut other.trust_token_observer, |t, r| t.clone(r));
        self.url_loader_network_observer =
            clone_observer(queue, &mut other.url_loader_network_observer, |t, r| {
                t.clone(r)
            });
        self.devtools_observer =
            clone_observer(queue, &mut other.devtools_observer, |t, r| t.clone(r));
        self.device_bound_session_observer =
            clone_observer(queue, &mut other.device_bound_session_observer, |t, r| {
                t.clone(r)
            });
        self.client_security_state = other.client_security_state.clone();
        self.accept_ch_frame_observer =
            clone_observer(queue, &mut other.accept_ch_frame_observer, |t, r| {
                t.clone(r)
            });
        self.shared_dictionary_observer =
            clone_observer(queue, &mut other.shared_dictionary_observer, |t, r| {
                t.clone(r)
            });
        self.response_body_stream = other.response_body_stream.clone();
        self.expected_response_headers_for_synthetic_response = other
            .expected_response_headers_for_synthetic_response
            .clone();
        self.is_storage_access_potentially_allowed = other.is_storage_access_potentially_allowed;
    }

    /// `EqualsForTesting`. The observers are not compared. `response_body_stream`
    /// is compared by presence only, since the pipe is moved when the request is
    /// serialized.
    pub fn equals_for_testing(&self, other: &Self) -> bool {
        self.isolation_info
            .is_equal_for_testing(&other.isolation_info)
            && self.disable_secure_dns == other.disable_secure_dns
            && self.has_user_activation == other.has_user_activation
            && self.allow_cookies_from_browser == other.allow_cookies_from_browser
            && self.include_request_cookies_with_response
                == other.include_request_cookies_with_response
            && self.enabled_client_hints == other.enabled_client_hints
            && self.client_security_state == other.client_security_state
            && same_presence(&self.response_body_stream, &other.response_body_stream)
            && rc_ptr_eq_option(
                &self.expected_response_headers_for_synthetic_response,
                &other.expected_response_headers_for_synthetic_response,
            )
            && self.is_storage_access_potentially_allowed
                == other.is_storage_access_potentially_allowed
    }
}

/// Pointer equality of optional `Rc`s, as `scoped_refptr` compares.
fn rc_ptr_eq_option<T: ?Sized>(a: &Option<Rc<T>>, b: &Option<Rc<T>>) -> bool {
    match (a, b) {
        (None, None) => true,
        (Some(a), Some(b)) => Rc::ptr_eq(a, b),
        _ => false,
    }
}

/// `ResourceRequest::WebBundleTokenParams`.
///
/// The C++ token is an `UnguessableToken` that may be null. Here a null token
/// is `None`, since `UnguessableToken` has no null value.
pub struct WebBundleTokenParams {
    pub bundle_url: GURL,
    pub token: Option<UnguessableToken>,
    pub handle: Option<PendingRemote<dyn WebBundleHandle>>,
    pub render_process_id: i32,
}

impl Default for WebBundleTokenParams {
    /// The C++ default constructor: no URL, no token and no handle, and
    /// `render_process_id` of -1.
    fn default() -> Self {
        Self {
            bundle_url: GURL::default(),
            token: None,
            handle: None,
            render_process_id: -1,
        }
    }
}

impl WebBundleTokenParams {
    /// `WebBundleTokenParams(bundle_url, token, handle)`. `render_process_id`
    /// is -1, as in C++.
    pub fn new_with_handle(
        bundle_url: GURL,
        token: Option<UnguessableToken>,
        handle: PendingRemote<dyn WebBundleHandle>,
    ) -> Self {
        Self {
            bundle_url,
            token,
            handle: Some(handle),
            render_process_id: -1,
        }
    }

    /// `WebBundleTokenParams(bundle_url, token, render_process_id)`.
    pub fn new_with_render_process_id(
        bundle_url: GURL,
        token: Option<UnguessableToken>,
        render_process_id: i32,
    ) -> Self {
        Self {
            bundle_url,
            token,
            handle: None,
            render_process_id,
        }
    }

    /// `EqualsForTesting`. The handles are compared by presence only, as the
    /// mojo pipes cannot be compared.
    pub fn equals_for_testing(&self, other: &Self) -> bool {
        self.bundle_url == other.bundle_url
            && self.token == other.token
            && same_presence(&self.handle, &other.handle)
            && self.render_process_id == other.render_process_id
    }

    /// `CloneHandle()`: a new remote to the same handle. The handle of `self`
    /// is kept.
    pub fn clone_handle(
        &mut self,
        queue: &TaskQueue,
    ) -> Option<PendingRemote<dyn WebBundleHandle>> {
        clone_observer(queue, &mut self.handle, |t, r| t.clone(r))
    }

    /// The copy constructor: copies the fields, and clones the handle.
    pub fn copy_with(&mut self, queue: &TaskQueue) -> Self {
        Self {
            bundle_url: self.bundle_url.clone(),
            token: self.token,
            handle: self.clone_handle(queue),
            render_process_id: self.render_process_id,
        }
    }
}

/// `ResourceRequest`: a request that the network service loads. The field
/// names are those of `network.mojom.URLRequest`.
pub struct ResourceRequest {
    pub method: Vec<u8>,
    pub url: GURL,
    pub site_for_cookies: SiteForCookies,
    pub update_first_party_url_on_redirect: bool,
    /// SECURITY NOTE: `request_initiator` is security sensitive. See the doc
    /// comment of `request_initiator` in `url_request.mojom`.
    pub request_initiator: Option<Origin>,
    /// Only for Chrome Platform Apps, which are gone.
    pub isolated_world_origin: Option<Origin>,
    /// The URLs seen during navigation redirects. Only set for
    /// `RedirectMode::kNavigate`.
    pub navigation_redirect_chain: Vec<GURL>,
    pub referrer: GURL,
    pub referrer_policy: ReferrerPolicy,
    pub headers: HttpRequestHeaders,
    pub cors_exempt_headers: HttpRequestHeaders,
    /// The browser's own User-Agent, including DevTools and embedder overrides.
    pub content_user_agent: Option<Vec<u8>>,
    pub load_flags: i32,
    /// `kMainFrame` is used only for outermost main frames. Fenced frames are
    /// subframes for `ResourceType`.
    pub resource_type: i32,
    pub priority: RequestPriority,
    pub priority_incremental: bool,
    pub cors_preflight_policy: CorsPreflightPolicy,
    pub originated_from_service_worker: bool,
    pub skip_service_worker: bool,
    /// `kNoCors` is the legacy default. New requests should use `kCors`.
    pub mode: RequestMode,
    pub required_ip_address_space: IPAddressSpace,
    pub credentials_mode: CredentialsMode,
    pub redirect_mode: RedirectMode,
    /// Exposed as `Request.integrity` in Service Workers.
    pub fetch_integrity: Vec<u8>,
    /// Used to populate `Accept-Signatures`.
    pub expected_public_keys: Vec<Vec<u8>>,
    pub destination: RequestDestination,
    pub original_destination: RequestDestination,
    pub request_body: Option<Rc<ResourceRequestBody>>,
    pub keepalive: bool,
    pub has_user_gesture: bool,
    pub enable_load_timing: bool,
    pub enable_upload_progress: bool,
    pub do_not_prompt_for_login: bool,
    pub is_outermost_main_frame: bool,
    pub transition_type: i32,
    pub is_reload_navigation: bool,
    pub previews_state: i32,
    pub upgrade_if_insecure: bool,
    pub revalidation_etag: Option<Vec<u8>>,
    pub revalidation_last_modified: Option<Vec<u8>>,
    pub throttling_profile_id: Option<UnguessableToken>,
    pub fetch_window_id: Option<UnguessableToken>,
    pub devtools_request_id: Option<Vec<u8>>,
    pub devtools_stack_id: Option<Vec<u8>>,
    pub is_fetch_like_api: bool,
    pub is_fetch_later_api: bool,
    pub is_favicon: bool,
    pub recursive_prefetch_token: Option<UnguessableToken>,
    pub trusted_params: Option<TrustedParams>,
    pub trust_token_params: OptionalTrustTokenParams,
    pub web_bundle_token_params: Option<WebBundleTokenParams>,
    /// If set, the network service advertises only these stream types in
    /// `Accept-Encoding`, and decodes only these.
    pub devtools_accepted_stream_types: Option<Vec<SourceStreamType>>,
    pub net_log_create_info: Option<NetLogSource>,
    pub net_log_reference_info: Option<NetLogSource>,
    pub storage_access_api_status: StorageAccessApiStatus,
    pub shared_dictionary_writer_enabled: bool,
    pub keepalive_token: Option<UnguessableToken>,
    pub is_ad_tagged: bool,
    pub client_side_content_decoding_enabled: bool,
    pub prefetch_token: Option<UnguessableToken>,
    pub socket_tag: SocketTag,
    /// Whether the request may belong to a device bound session.
    pub allows_device_bound_sessions: bool,
    pub permissions_policy: Option<PermissionsPolicy>,
    pub fetch_retry_options: Option<FetchRetryOptions>,
}

impl Default for ResourceRequest {
    /// The C++ default member initializers.
    fn default() -> Self {
        Self {
            method: GET_METHOD.to_vec(),
            url: GURL::default(),
            site_for_cookies: SiteForCookies::default(),
            update_first_party_url_on_redirect: false,
            request_initiator: None,
            isolated_world_origin: None,
            navigation_redirect_chain: Vec::new(),
            referrer: GURL::default(),
            referrer_policy: ReferrerPolicy::NeverClear,
            headers: HttpRequestHeaders::new(),
            cors_exempt_headers: HttpRequestHeaders::new(),
            content_user_agent: None,
            load_flags: 0,
            resource_type: 0,
            priority: RequestPriority::Idle,
            priority_incremental: DEFAULT_PRIORITY_INCREMENTAL,
            cors_preflight_policy: CorsPreflightPolicy::kConsiderPreflight,
            originated_from_service_worker: false,
            skip_service_worker: false,
            mode: RequestMode::kNoCors,
            required_ip_address_space: IPAddressSpace::kUnknown,
            credentials_mode: CredentialsMode::kInclude,
            redirect_mode: RedirectMode::kFollow,
            fetch_integrity: Vec::new(),
            expected_public_keys: Vec::new(),
            destination: RequestDestination::kEmpty,
            original_destination: RequestDestination::kEmpty,
            request_body: None,
            keepalive: false,
            has_user_gesture: false,
            enable_load_timing: false,
            enable_upload_progress: false,
            do_not_prompt_for_login: false,
            is_outermost_main_frame: false,
            transition_type: 0,
            is_reload_navigation: false,
            previews_state: 0,
            upgrade_if_insecure: false,
            revalidation_etag: None,
            revalidation_last_modified: None,
            throttling_profile_id: None,
            fetch_window_id: None,
            devtools_request_id: None,
            devtools_stack_id: None,
            is_fetch_like_api: false,
            is_fetch_later_api: false,
            is_favicon: false,
            recursive_prefetch_token: None,
            trusted_params: None,
            trust_token_params: OptionalTrustTokenParams::default(),
            web_bundle_token_params: None,
            devtools_accepted_stream_types: None,
            net_log_create_info: None,
            net_log_reference_info: None,
            storage_access_api_status: StorageAccessApiStatus::None,
            shared_dictionary_writer_enabled: false,
            keepalive_token: None,
            is_ad_tagged: false,
            client_side_content_decoding_enabled: false,
            prefetch_token: None,
            socket_tag: SocketTag,
            allows_device_bound_sessions: true,
            permissions_policy: None,
            fetch_retry_options: None,
        }
    }
}

impl ResourceRequest {
    /// The copy constructor and copy assignment: a new request with the same
    /// fields. The `TrustedParams` and the web bundle handle clone their mojo
    /// observers, which needs `queue`. The fields of `self` stay as they are.
    pub fn copy_with(&mut self, queue: &TaskQueue) -> Self {
        let trusted_params = self
            .trusted_params
            .as_mut()
            .map(|trusted| trusted.copy_with(queue));
        let web_bundle_token_params = self
            .web_bundle_token_params
            .as_mut()
            .map(|params| params.copy_with(queue));
        Self {
            method: self.method.clone(),
            url: self.url.clone(),
            site_for_cookies: self.site_for_cookies.clone(),
            update_first_party_url_on_redirect: self.update_first_party_url_on_redirect,
            request_initiator: self.request_initiator.clone(),
            isolated_world_origin: self.isolated_world_origin.clone(),
            navigation_redirect_chain: self.navigation_redirect_chain.clone(),
            referrer: self.referrer.clone(),
            referrer_policy: self.referrer_policy,
            headers: self.headers.clone(),
            cors_exempt_headers: self.cors_exempt_headers.clone(),
            content_user_agent: self.content_user_agent.clone(),
            load_flags: self.load_flags,
            resource_type: self.resource_type,
            priority: self.priority,
            priority_incremental: self.priority_incremental,
            cors_preflight_policy: self.cors_preflight_policy,
            originated_from_service_worker: self.originated_from_service_worker,
            skip_service_worker: self.skip_service_worker,
            mode: self.mode,
            required_ip_address_space: self.required_ip_address_space,
            credentials_mode: self.credentials_mode,
            redirect_mode: self.redirect_mode,
            fetch_integrity: self.fetch_integrity.clone(),
            expected_public_keys: self.expected_public_keys.clone(),
            destination: self.destination,
            original_destination: self.original_destination,
            request_body: self.request_body.clone(),
            keepalive: self.keepalive,
            has_user_gesture: self.has_user_gesture,
            enable_load_timing: self.enable_load_timing,
            enable_upload_progress: self.enable_upload_progress,
            do_not_prompt_for_login: self.do_not_prompt_for_login,
            is_outermost_main_frame: self.is_outermost_main_frame,
            transition_type: self.transition_type,
            is_reload_navigation: self.is_reload_navigation,
            previews_state: self.previews_state,
            upgrade_if_insecure: self.upgrade_if_insecure,
            revalidation_etag: self.revalidation_etag.clone(),
            revalidation_last_modified: self.revalidation_last_modified.clone(),
            throttling_profile_id: self.throttling_profile_id,
            fetch_window_id: self.fetch_window_id,
            devtools_request_id: self.devtools_request_id.clone(),
            devtools_stack_id: self.devtools_stack_id.clone(),
            is_fetch_like_api: self.is_fetch_like_api,
            is_fetch_later_api: self.is_fetch_later_api,
            is_favicon: self.is_favicon,
            recursive_prefetch_token: self.recursive_prefetch_token,
            trusted_params,
            trust_token_params: self.trust_token_params.clone(),
            web_bundle_token_params,
            devtools_accepted_stream_types: self.devtools_accepted_stream_types.clone(),
            net_log_create_info: self.net_log_create_info,
            net_log_reference_info: self.net_log_reference_info,
            storage_access_api_status: self.storage_access_api_status,
            shared_dictionary_writer_enabled: self.shared_dictionary_writer_enabled,
            keepalive_token: self.keepalive_token,
            is_ad_tagged: self.is_ad_tagged,
            client_side_content_decoding_enabled: self.client_side_content_decoding_enabled,
            prefetch_token: self.prefetch_token,
            socket_tag: self.socket_tag,
            allows_device_bound_sessions: self.allows_device_bound_sessions,
            permissions_policy: self.permissions_policy.clone(),
            fetch_retry_options: self.fetch_retry_options.clone(),
        }
    }

    /// `EqualsForTesting`: compares the fields that a test can compare. The
    /// observers and the pipes are compared by presence only, as elsewhere.
    pub fn equals_for_testing(&self, request: &Self) -> bool {
        self.method == request.method
            && self.url == request.url
            && self
                .site_for_cookies
                .is_equivalent(&request.site_for_cookies)
            && self.update_first_party_url_on_redirect == request.update_first_party_url_on_redirect
            && self.request_initiator == request.request_initiator
            && self.isolated_world_origin == request.isolated_world_origin
            && self.referrer == request.referrer
            && self.referrer_policy == request.referrer_policy
            && self.headers.to_bytes() == request.headers.to_bytes()
            && self.cors_exempt_headers.to_bytes() == request.cors_exempt_headers.to_bytes()
            && self.content_user_agent == request.content_user_agent
            && self.load_flags == request.load_flags
            && self.resource_type == request.resource_type
            && self.priority == request.priority
            && self.priority_incremental == request.priority_incremental
            && self.devtools_stack_id == request.devtools_stack_id
            && self.cors_preflight_policy == request.cors_preflight_policy
            && self.originated_from_service_worker == request.originated_from_service_worker
            && self.skip_service_worker == request.skip_service_worker
            && self.mode == request.mode
            && self.required_ip_address_space == request.required_ip_address_space
            && self.credentials_mode == request.credentials_mode
            && self.redirect_mode == request.redirect_mode
            && self.fetch_integrity == request.fetch_integrity
            && self.expected_public_keys == request.expected_public_keys
            && self.destination == request.destination
            && rc_ptr_eq_option(&self.request_body, &request.request_body)
            && self.keepalive == request.keepalive
            && self.has_user_gesture == request.has_user_gesture
            && self.enable_load_timing == request.enable_load_timing
            && self.enable_upload_progress == request.enable_upload_progress
            && self.do_not_prompt_for_login == request.do_not_prompt_for_login
            && self.is_outermost_main_frame == request.is_outermost_main_frame
            && self.transition_type == request.transition_type
            && self.is_reload_navigation == request.is_reload_navigation
            && self.previews_state == request.previews_state
            && self.upgrade_if_insecure == request.upgrade_if_insecure
            && self.revalidation_etag == request.revalidation_etag
            && self.revalidation_last_modified == request.revalidation_last_modified
            && self.throttling_profile_id == request.throttling_profile_id
            && self.fetch_window_id == request.fetch_window_id
            && self.devtools_request_id == request.devtools_request_id
            && self.is_fetch_like_api == request.is_fetch_like_api
            && self.is_fetch_later_api == request.is_fetch_later_api
            && self.is_favicon == request.is_favicon
            && self.recursive_prefetch_token == request.recursive_prefetch_token
            && optional_trusted_params_equals_for_testing(
                &self.trusted_params,
                &request.trusted_params,
            )
            && self.devtools_accepted_stream_types == request.devtools_accepted_stream_types
            && self.trust_token_params == request.trust_token_params
            && optional_web_bundle_equals_for_testing(
                &self.web_bundle_token_params,
                &request.web_bundle_token_params,
            )
            && optional_net_log_info_equals_for_testing(
                &self.net_log_create_info,
                &request.net_log_create_info,
            )
            && optional_net_log_info_equals_for_testing(
                &self.net_log_reference_info,
                &request.net_log_reference_info,
            )
            && self.shared_dictionary_writer_enabled == request.shared_dictionary_writer_enabled
            && self.socket_tag == request.socket_tag
            && self.allows_device_bound_sessions == request.allows_device_bound_sessions
            && self.permissions_policy == request.permissions_policy
            && self.fetch_retry_options == request.fetch_retry_options
    }

    /// `SendsCookies`: whether the credentials mode includes cookies.
    pub fn sends_cookies(&self) -> bool {
        self.credentials_mode == CredentialsMode::kInclude
    }

    /// `SavesCookies`: whether responses may store cookies.
    pub fn saves_cookies(&self) -> bool {
        self.credentials_mode == CredentialsMode::kInclude
            && (self.load_flags & LOAD_DO_NOT_SAVE_COOKIES) == 0
    }

    /// `IsRevalidating`: true only when `revalidation_etag` or
    /// `revalidation_last_modified` is set. Raw conditional headers do not
    /// count.
    pub fn is_revalidating(&self) -> bool {
        self.revalidation_etag.is_some() || self.revalidation_last_modified.is_some()
    }

    /// `UpdateOnRedirect`: updates the request after a redirect.
    ///
    /// `new_site_for_cookies` is `redirect_info.new_site_for_cookies` as a
    /// `net::SiteForCookies`. `net-extras-s1` keeps that field as the mojom
    /// struct, and no crate converts it back, so the caller converts it.
    /// `graph` is the public suffix list that the isolation info needs when it
    /// is recomputed.
    pub fn update_on_redirect<D: UrlFunctions>(
        &mut self,
        deps: &D,
        graph: &dyn SuffixSet,
        redirect_info: &RedirectInfo,
        new_site_for_cookies: SiteForCookies,
    ) {
        self.url = redirect_info.new_url.clone();
        self.method = redirect_info.new_method.clone().into_bytes();
        self.referrer = GURL::from_bytes(deps, &redirect_info.new_referrer);
        self.referrer_policy = redirect_info.new_referrer_policy;
        self.site_for_cookies = new_site_for_cookies;

        if let Some(trusted_params) = self.trusted_params.as_mut() {
            let new_origin = Origin::create(deps, &self.url);
            trusted_params.isolation_info = trusted_params.isolation_info.create_for_redirect(
                deps,
                graph,
                &new_origin,
                self.update_first_party_url_on_redirect,
            );
        }
    }
}

/// `OptionalTrustedParamsEqualsForTesting`: both absent, or both present and
/// equal.
fn optional_trusted_params_equals_for_testing(
    lhs: &Option<TrustedParams>,
    rhs: &Option<TrustedParams>,
) -> bool {
    match (lhs, rhs) {
        (None, None) => true,
        (Some(lhs), Some(rhs)) => lhs.equals_for_testing(rhs),
        _ => false,
    }
}

/// `OptionalWebBundleTokenParamsEqualsForTesting`.
fn optional_web_bundle_equals_for_testing(
    lhs: &Option<WebBundleTokenParams>,
    rhs: &Option<WebBundleTokenParams>,
) -> bool {
    match (lhs, rhs) {
        (None, None) => true,
        (Some(lhs), Some(rhs)) => lhs.equals_for_testing(rhs),
        _ => false,
    }
}

/// `network::ReferrerPolicyForUrlRequest`. Does not accept `kDefault`.
///
/// # Panics
///
/// Panics on `kDefault`, which the C++ `NOTREACHED()`s.
pub fn referrer_policy_for_url_request(referrer_policy: MojomReferrerPolicy) -> ReferrerPolicy {
    match referrer_policy {
        MojomReferrerPolicy::kAlways => ReferrerPolicy::NeverClear,
        MojomReferrerPolicy::kNever => ReferrerPolicy::NoReferrer,
        MojomReferrerPolicy::kOrigin => ReferrerPolicy::Origin,
        MojomReferrerPolicy::kNoReferrerWhenDowngrade => {
            ReferrerPolicy::ClearOnTransitionFromSecureToInsecure
        }
        MojomReferrerPolicy::kOriginWhenCrossOrigin => {
            ReferrerPolicy::OriginOnlyOnTransitionCrossOrigin
        }
        MojomReferrerPolicy::kSameOrigin => ReferrerPolicy::ClearOnTransitionCrossOrigin,
        MojomReferrerPolicy::kStrictOrigin => {
            ReferrerPolicy::OriginClearOnTransitionFromSecureToInsecure
        }
        MojomReferrerPolicy::kDefault => {
            panic!("ReferrerPolicyForUrlRequest does not accept kDefault")
        }
        MojomReferrerPolicy::kStrictOriginWhenCrossOrigin => {
            ReferrerPolicy::ReduceGranularityOnTransitionCrossOrigin
        }
    }
}

/// `network::GetAllowedLoadFlagsForUntrustedRequests`: the `LOAD_*` flags that
/// requests from untrusted processes may set.
pub fn get_allowed_load_flags_for_untrusted_requests() -> i32 {
    LOAD_VALIDATE_CACHE
        | LOAD_BYPASS_CACHE
        | LOAD_SKIP_CACHE_VALIDATION
        | LOAD_ONLY_FROM_CACHE
        | LOAD_DISABLE_CACHE
        | LOAD_PREFETCH
        | LOAD_IGNORE_LIMITS
        | LOAD_DO_NOT_USE_EMBEDDED_IDENTITY
        | LOAD_SUPPORT_ASYNC_REVALIDATION
        | LOAD_RESTRICTED_PREFETCH_FOR_MAIN_FRAME
}

/// The crash key of the request URL.
static REQUEST_URL_CRASH_KEY: CrashKeyString<256> = CrashKeyString::new("request_url");
/// The crash key of the request initiator.
static REQUEST_INITIATOR_CRASH_KEY: CrashKeyString<64> = CrashKeyString::new("request_initiator");
/// The crash key of the request resource type.
static REQUEST_RESOURCE_TYPE_CRASH_KEY: CrashKeyString<32> =
    CrashKeyString::new("request_resource_type");

/// `debug::ScopedResourceRequestCrashKeys`: sets the crash keys to the URL,
/// initiator and resource type of a request, and clears them when dropped.
pub struct ScopedResourceRequestCrashKeys<'a> {
    _url: ScopedCrashKeyString<'a, CrashKeyString<256>>,
    _request_initiator: ScopedCrashKeyString<'a, CrashKeyString<64>>,
    _resource_type: ScopedCrashKeyString<'a, CrashKeyString<32>>,
}

impl<'a> ScopedResourceRequestCrashKeys<'a> {
    /// Sets the three crash keys for `request`. An absent initiator sets the
    /// key to `nullptr`, as `url::debug::ScopedOriginCrashKey` does.
    pub fn new(request: &ResourceRequest) -> Self {
        let initiator_text = match &request.request_initiator {
            Some(origin) => origin.get_debug_string(false),
            None => b"nullptr".to_vec(),
        };
        Self {
            _url: ScopedCrashKeyString::new(
                &REQUEST_URL_CRASH_KEY,
                request.url.possibly_invalid_spec(),
            ),
            _request_initiator: ScopedCrashKeyString::new(
                &REQUEST_INITIATOR_CRASH_KEY,
                &initiator_text,
            ),
            _resource_type: ScopedCrashKeyString::new(
                &REQUEST_RESOURCE_TYPE_CRASH_KEY,
                request.resource_type.to_string().as_bytes(),
            ),
        }
    }
}
