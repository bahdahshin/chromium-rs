// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `third_party/blink/public/platform/web_url_request.h` and of its
//! implementation `third_party/blink/renderer/platform/exported/web_url_request.cc`.
//!
//! `WebURLRequest` is a facade over `blink::ResourceRequest`, which no crate
//! has. [`ResourceRequest`] is the trait with the calls that the facade makes on
//! it, one method for each call. The Blink value types that the facade passes
//! through (`WebString`, `WebSecurityOrigin`, `WebHTTPBody`, the extra data and
//! the trust token parameters) are associated types of that trait. The logic
//! of the facade itself is ported here: the cache mode to load flag mapping,
//! the `referer` check, the priority conversion, and the copy and move rules.
//!
//! Difference from the C++: a `WebURLRequest` either owns its `ResourceRequest`
//! or borrows one for its lifetime `'a`. The C++ keeps a raw pointer in both
//! cases. The Rust borrow cannot outlive the request.

use std::rc::Rc;

use chromium_base::time::TimeDelta;
use chromium_base::token::UnguessableToken;
use chromium_mojom::services::network::public::mojom::cors::CorsPreflightPolicy;
use chromium_mojom::services::network::public::mojom::fetch_api::{
    CredentialsMode, RedirectMode, RequestDestination, RequestMode,
};
use chromium_mojom::services::network::public::mojom::referrer_policy::ReferrerPolicy;
use chromium_mojom::third_party::blink::public::mojom::fetch::fetch_api_request::{
    FetchCacheMode, RequestContextType,
};
use net_base_s2::load_flags::{
    LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE, LOAD_IGNORE_LIMITS, LOAD_NORMAL, LOAD_ONLY_FROM_CACHE,
    LOAD_PREFETCH, LOAD_RESTRICTED_PREFETCH_FOR_MAIN_FRAME, LOAD_SKIP_CACHE_VALIDATION,
    LOAD_SUPPORT_ASYNC_REVALIDATION, LOAD_VALIDATE_CACHE,
};
use net_base_s2::request_priority::RequestPriority;
use net_cookies_s2::site_for_cookies::SiteForCookies;
use url_s2::gurl::GURL;

/// `blink::WebString`: a text that can be null, in UTF-16 or Latin-1.
pub trait WebStringOps {
    /// `EqualIgnoringAsciiCase(string, other)`.
    fn equals_ignoring_ascii_case(&self, other: &str) -> bool;
}

/// `blink::WebSecurityOrigin`, which wraps `blink::SecurityOrigin`.
pub trait SecurityOriginOps: Sized {
    /// `SecurityOrigin::Create(url)`.
    fn create(url: &GURL) -> Self;
    /// `IsSameOriginWith(other)`.
    fn is_same_origin_with(&self, other: &Self) -> bool;
}

/// The part of `blink::WebURLRequestExtraData` that the facade reads.
pub trait WebUrlRequestExtraDataOps {
    /// `is_for_no_state_prefetch()`.
    fn is_for_no_state_prefetch(&self) -> bool;
}

/// `blink::WebHTTPHeaderVisitor`.
pub trait WebHttpHeaderVisitor<S> {
    /// `VisitHeader(key, value)`.
    fn visit_header(&mut self, key: &S, value: &S);
}

/// `blink::ResourceRequest::WebBundleTokenParams`: the fields that the facade
/// returns.
#[derive(Clone, Debug, PartialEq)]
pub struct WebBundleTokenParams {
    pub bundle_url: GURL,
    pub token: UnguessableToken,
}

/// `blink::ResourceRequest`: the calls that `WebURLRequest` makes on it.
///
/// `Default` is the default constructor, which makes the owned request.
pub trait ResourceRequest: Default {
    type WebString: WebStringOps + Clone;
    type SecurityOrigin: SecurityOriginOps + Clone;
    type HttpBody: Clone;
    type ExtraData: WebUrlRequestExtraDataOps + ?Sized;
    /// The network type that `network::OptionalTrustTokenParams` stands for.
    type OptionalTrustTokenParams;

    /// `IsNull()`.
    fn is_null(&self) -> bool;
    /// `CopyHeadFrom(other)`: copies everything except the body.
    fn copy_head_from(&mut self, other: &Self);
    fn url(&self) -> GURL;
    fn set_url(&mut self, url: GURL);
    fn site_for_cookies(&self) -> &SiteForCookies;
    fn set_site_for_cookies(&mut self, site_for_cookies: SiteForCookies);
    fn top_frame_origin(&self) -> Option<Self::SecurityOrigin>;
    fn set_top_frame_origin(&mut self, origin: Self::SecurityOrigin);
    fn requestor_origin(&self) -> Self::SecurityOrigin;
    fn set_requestor_origin(&mut self, origin: Self::SecurityOrigin);
    fn isolated_world_origin(&self) -> Self::SecurityOrigin;
    fn cache_mode(&self) -> FetchCacheMode;
    fn set_cache_mode(&mut self, cache_mode: FetchCacheMode);
    fn timeout_interval(&self) -> TimeDelta;
    fn http_method(&self) -> Self::WebString;
    fn set_http_method(&mut self, method: Self::WebString);
    fn http_content_type(&self) -> Self::WebString;
    fn is_form_submission(&self) -> bool;
    fn http_header_field(&self, name: &Self::WebString) -> Self::WebString;
    fn set_http_header_field(&mut self, name: &Self::WebString, value: &Self::WebString);
    fn add_http_header_field(&mut self, name: &Self::WebString, value: &Self::WebString);
    fn clear_http_header_field(&mut self, name: &Self::WebString);
    /// `HttpHeaderFields()`, in the order of the header map.
    fn http_header_fields(&self) -> Vec<(Self::WebString, Self::WebString)>;
    fn http_body(&self) -> Self::HttpBody;
    fn set_http_body(&mut self, body: Self::HttpBody);
    fn report_upload_progress(&self) -> bool;
    fn set_report_upload_progress(&mut self, report: bool);
    fn request_context(&self) -> RequestContextType;
    fn set_request_context(&mut self, context: RequestContextType);
    fn request_destination(&self) -> RequestDestination;
    fn set_request_destination(&mut self, destination: RequestDestination);
    fn set_referrer_string(&mut self, referrer: &Self::WebString);
    fn referrer_string(&self) -> Self::WebString;
    fn set_referrer_policy(&mut self, policy: ReferrerPolicy);
    fn referrer_policy(&self) -> ReferrerPolicy;
    fn has_user_gesture(&self) -> bool;
    fn set_has_user_gesture(&mut self, has_user_gesture: bool);
    fn has_text_fragment_token(&self) -> bool;
    fn use_stream_on_response(&self) -> bool;
    fn set_use_stream_on_response(&mut self, use_stream: bool);
    fn keepalive(&self) -> bool;
    fn set_keepalive(&mut self, keepalive: bool);
    fn skip_service_worker(&self) -> bool;
    fn set_skip_service_worker(&mut self, skip: bool);
    fn mode(&self) -> RequestMode;
    fn set_mode(&mut self, mode: RequestMode);
    fn is_favicon(&self) -> bool;
    fn set_favicon(&mut self, favicon: bool);
    fn credentials_mode(&self) -> CredentialsMode;
    fn set_credentials_mode(&mut self, mode: CredentialsMode);
    fn redirect_mode(&self) -> RedirectMode;
    fn set_redirect_mode(&mut self, mode: RedirectMode);
    fn url_request_extra_data(&self) -> &Option<Rc<Self::ExtraData>>;
    fn set_url_request_extra_data(&mut self, data: Option<Rc<Self::ExtraData>>);
    fn is_download_to_network_cache_only(&self) -> bool;
    fn set_download_to_network_cache_only(&mut self, only: bool);
    fn priority(&self) -> Priority;
    fn set_priority(&mut self, priority: Priority);
    fn cors_preflight_policy(&self) -> CorsPreflightPolicy;
    fn suggested_filename(&self) -> Option<Self::WebString>;
    fn is_ad_resource(&self) -> bool;
    fn set_upgrade_if_insecure(&mut self, upgrade: bool);
    fn upgrade_if_insecure(&self) -> bool;
    fn allows_stale_response(&self) -> bool;
    fn dev_tools_throttling_token(&self) -> &Option<UnguessableToken>;
    fn requested_with_header(&self) -> Self::WebString;
    fn set_requested_with_header(&mut self, value: &Self::WebString);
    /// `None` for the empty token of a default request.
    fn fetch_window_id(&self) -> &Option<UnguessableToken>;
    fn set_fetch_window_id(&mut self, id: UnguessableToken);
    fn dev_tools_id(&self) -> Option<Self::WebString>;
    fn is_from_origin_dirty_style_sheet(&self) -> bool;
    fn recursive_prefetch_token(&self) -> Option<UnguessableToken>;
    /// `ConvertTrustTokenParams(TrustTokenParams())`: the trust token
    /// parameters of the request, in the network type.
    fn convert_trust_token_params(&self) -> Self::OptionalTrustTokenParams;
    fn web_bundle_token_params(&self) -> Option<&WebBundleTokenParams>;
    /// `PrefetchMaybeForTopLevelNavigation()`.
    fn prefetch_maybe_for_top_level_navigation(&self) -> bool;
    /// `RequiresLoadIgnoreLimits()`.
    fn requires_load_ignore_limits(&self) -> bool;
}

/// `WebURLRequest::Priority`. The values are those of `WebURLRequestPriority`
/// in the histograms, and of `blink::ResourceLoadPriority`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum Priority {
    Unresolved = -1,
    #[default]
    VeryLow = 0,
    Low = 1,
    Medium = 2,
    High = 3,
    VeryHigh = 4,
}

impl Priority {
    /// `kLowest`, the same value as `kVeryLow`.
    pub const LOWEST: Priority = Priority::VeryLow;
    /// `kHighest`, the same value as `kVeryHigh`.
    pub const HIGHEST: Priority = Priority::VeryHigh;
}

/// `WebURLRequest::ConvertToNetPriority`.
///
/// # Panics
///
/// For [`Priority::Unresolved`]: the C++ reaches `NOTREACHED()`.
pub fn convert_to_net_priority(priority: Priority) -> RequestPriority {
    match priority {
        Priority::VeryHigh => RequestPriority::Highest,
        Priority::High => RequestPriority::Medium,
        Priority::Medium => RequestPriority::Low,
        Priority::Low => RequestPriority::Lowest,
        Priority::VeryLow => RequestPriority::Idle,
        Priority::Unresolved => unreachable!("NOTREACHED: an unresolved priority"),
    }
}

/// The owned or borrowed `ResourceRequest` of a [`WebUrlRequest`]. The C++
/// keeps `owned_resource_request_` and a raw pointer `resource_request_`.
enum RequestRef<'a, R> {
    Owned(Box<R>),
    Borrowed(&'a mut R),
}

/// `blink::WebURLRequest`.
pub struct WebUrlRequest<'a, R: ResourceRequest> {
    resource_request: RequestRef<'a, R>,
}

impl<R: ResourceRequest> Default for WebUrlRequest<'_, R> {
    /// `WebURLRequest()`: a request that owns an empty `ResourceRequest`.
    fn default() -> Self {
        Self {
            resource_request: RequestRef::Owned(Box::default()),
        }
    }
}

impl<'a, R: ResourceRequest> WebUrlRequest<'a, R> {
    /// `explicit WebURLRequest(const WebURL&)`: a default request with the URL.
    pub fn from_url(url: GURL) -> Self {
        let mut request = Self::default();
        request.set_url(url);
        request
    }

    /// `protected: explicit WebURLRequest(ResourceRequest&)`: a request that
    /// works on a `ResourceRequest` which the caller owns.
    pub fn from_borrowed(resource_request: &'a mut R) -> Self {
        Self {
            resource_request: RequestRef::Borrowed(resource_request),
        }
    }

    /// `WebURLRequest(WebURLRequest&& src)`, which is `*this = std::move(src)`.
    pub fn from_moved(src: WebUrlRequest<'a, R>) -> Self {
        let mut request = Self::default();
        request.move_assign(src);
        request
    }

    /// `operator=(WebURLRequest&&)`. A source that owns its request hands it
    /// over. A source that borrows one is copied, as in C++.
    pub fn move_assign(&mut self, src: WebUrlRequest<'a, R>) {
        match src.resource_request {
            RequestRef::Owned(owned) => {
                self.resource_request = RequestRef::Owned(owned);
            }
            RequestRef::Borrowed(borrowed) => {
                self.resource_request = RequestRef::Owned(Box::default());
                self.copy_from(&WebUrlRequest::from_borrowed(borrowed));
            }
        }
    }

    /// `CopyFrom(const WebURLRequest&)`. Only for a request that owns an empty
    /// `ResourceRequest`, as the C++ DCHECKs.
    pub fn copy_from(&mut self, other: &WebUrlRequest<'_, R>) {
        debug_assert!(matches!(self.resource_request, RequestRef::Owned(_)));
        debug_assert!(self.rr().is_null());
        let source = other.rr();
        let body = source.http_body();
        let target = self.rr_mut();
        target.copy_head_from(source);
        target.set_http_body(body);
    }

    fn rr(&self) -> &R {
        match &self.resource_request {
            RequestRef::Owned(owned) => owned,
            RequestRef::Borrowed(borrowed) => borrowed,
        }
    }

    fn rr_mut(&mut self) -> &mut R {
        match &mut self.resource_request {
            RequestRef::Owned(owned) => owned,
            RequestRef::Borrowed(borrowed) => borrowed,
        }
    }

    /// `ToResourceRequest()`.
    pub fn to_resource_request(&self) -> &R {
        self.rr()
    }

    /// `ToMutableResourceRequest()`.
    pub fn to_mutable_resource_request(&mut self) -> &mut R {
        self.rr_mut()
    }

    /// `IsNull()`.
    pub fn is_null(&self) -> bool {
        self.rr().is_null()
    }

    pub fn url(&self) -> GURL {
        self.rr().url()
    }

    pub fn set_url(&mut self, url: GURL) {
        self.rr_mut().set_url(url);
    }

    pub fn site_for_cookies(&self) -> &SiteForCookies {
        self.rr().site_for_cookies()
    }

    pub fn set_site_for_cookies(&mut self, site_for_cookies: SiteForCookies) {
        self.rr_mut().set_site_for_cookies(site_for_cookies);
    }

    pub fn top_frame_origin(&self) -> Option<R::SecurityOrigin> {
        self.rr().top_frame_origin()
    }

    pub fn set_top_frame_origin(&mut self, origin: R::SecurityOrigin) {
        self.rr_mut().set_top_frame_origin(origin);
    }

    pub fn requestor_origin(&self) -> R::SecurityOrigin {
        self.rr().requestor_origin()
    }

    pub fn set_requestor_origin(&mut self, origin: R::SecurityOrigin) {
        self.rr_mut().set_requestor_origin(origin);
    }

    pub fn isolated_world_origin(&self) -> R::SecurityOrigin {
        self.rr().isolated_world_origin()
    }

    pub fn get_cache_mode(&self) -> FetchCacheMode {
        self.rr().cache_mode()
    }

    pub fn set_cache_mode(&mut self, cache_mode: FetchCacheMode) {
        self.rr_mut().set_cache_mode(cache_mode);
    }

    pub fn timeout_interval(&self) -> TimeDelta {
        self.rr().timeout_interval()
    }

    pub fn http_method(&self) -> R::WebString {
        self.rr().http_method()
    }

    pub fn set_http_method(&mut self, method: R::WebString) {
        self.rr_mut().set_http_method(method);
    }

    pub fn http_content_type(&self) -> R::WebString {
        self.rr().http_content_type()
    }

    pub fn is_form_submission(&self) -> bool {
        self.rr().is_form_submission()
    }

    pub fn http_header_field(&self, name: &R::WebString) -> R::WebString {
        self.rr().http_header_field(name)
    }

    /// `SetHttpHeaderField`. The C++ CHECKs that the name is not `referer`: the
    /// referrer is set with [`WebUrlRequest::set_referrer_string`].
    ///
    /// # Panics
    ///
    /// When the name is `referer`, ignoring ASCII case.
    pub fn set_http_header_field(&mut self, name: &R::WebString, value: &R::WebString) {
        assert!(
            !name.equals_ignoring_ascii_case("referer"),
            "the referrer is set with set_referrer_string"
        );
        self.rr_mut().set_http_header_field(name, value);
    }

    pub fn add_http_header_field(&mut self, name: &R::WebString, value: &R::WebString) {
        self.rr_mut().add_http_header_field(name, value);
    }

    pub fn clear_http_header_field(&mut self, name: &R::WebString) {
        self.rr_mut().clear_http_header_field(name);
    }

    /// `VisitHttpHeaderFields(visitor)`, in the order of the header map.
    pub fn visit_http_header_fields(&self, visitor: &mut dyn WebHttpHeaderVisitor<R::WebString>) {
        for (key, value) in self.rr().http_header_fields() {
            visitor.visit_header(&key, &value);
        }
    }

    pub fn http_body(&self) -> R::HttpBody {
        self.rr().http_body()
    }

    pub fn set_http_body(&mut self, body: R::HttpBody) {
        self.rr_mut().set_http_body(body);
    }

    pub fn report_upload_progress(&self) -> bool {
        self.rr().report_upload_progress()
    }

    pub fn set_report_upload_progress(&mut self, report: bool) {
        self.rr_mut().set_report_upload_progress(report);
    }

    pub fn get_request_context(&self) -> RequestContextType {
        self.rr().request_context()
    }

    pub fn set_request_context(&mut self, context: RequestContextType) {
        self.rr_mut().set_request_context(context);
    }

    pub fn get_request_destination(&self) -> RequestDestination {
        self.rr().request_destination()
    }

    pub fn set_request_destination(&mut self, destination: RequestDestination) {
        self.rr_mut().set_request_destination(destination);
    }

    pub fn set_referrer_string(&mut self, referrer: &R::WebString) {
        self.rr_mut().set_referrer_string(referrer);
    }

    pub fn set_referrer_policy(&mut self, referrer_policy: ReferrerPolicy) {
        self.rr_mut().set_referrer_policy(referrer_policy);
    }

    pub fn referrer_string(&self) -> R::WebString {
        self.rr().referrer_string()
    }

    pub fn get_referrer_policy(&self) -> ReferrerPolicy {
        self.rr().referrer_policy()
    }

    pub fn has_user_gesture(&self) -> bool {
        self.rr().has_user_gesture()
    }

    pub fn has_text_fragment_token(&self) -> bool {
        self.rr().has_text_fragment_token()
    }

    pub fn set_has_user_gesture(&mut self, has_user_gesture: bool) {
        self.rr_mut().set_has_user_gesture(has_user_gesture);
    }

    pub fn use_stream_on_response(&self) -> bool {
        self.rr().use_stream_on_response()
    }

    pub fn set_use_stream_on_response(&mut self, use_stream_on_response: bool) {
        self.rr_mut()
            .set_use_stream_on_response(use_stream_on_response);
    }

    pub fn get_keepalive(&self) -> bool {
        self.rr().keepalive()
    }

    pub fn set_keepalive(&mut self, keepalive: bool) {
        self.rr_mut().set_keepalive(keepalive);
    }

    pub fn get_skip_service_worker(&self) -> bool {
        self.rr().skip_service_worker()
    }

    pub fn set_skip_service_worker(&mut self, skip_service_worker: bool) {
        self.rr_mut().set_skip_service_worker(skip_service_worker);
    }

    pub fn get_mode(&self) -> RequestMode {
        self.rr().mode()
    }

    pub fn set_mode(&mut self, mode: RequestMode) {
        self.rr_mut().set_mode(mode);
    }

    /// `GetFavicon()`: `IsFavicon()` of the request.
    pub fn get_favicon(&self) -> bool {
        self.rr().is_favicon()
    }

    /// `SetFavicon(bool)`. The C++ ignores the argument and always sets true:
    /// `resource_request_->SetFavicon(true)`. The port does the same.
    pub fn set_favicon(&mut self, _favicon: bool) {
        self.rr_mut().set_favicon(true);
    }

    pub fn get_credentials_mode(&self) -> CredentialsMode {
        self.rr().credentials_mode()
    }

    pub fn set_credentials_mode(&mut self, mode: CredentialsMode) {
        self.rr_mut().set_credentials_mode(mode);
    }

    pub fn get_redirect_mode(&self) -> RedirectMode {
        self.rr().redirect_mode()
    }

    pub fn set_redirect_mode(&mut self, redirect: RedirectMode) {
        self.rr_mut().set_redirect_mode(redirect);
    }

    pub fn get_url_request_extra_data(&self) -> &Option<Rc<R::ExtraData>> {
        self.rr().url_request_extra_data()
    }

    pub fn set_url_request_extra_data(&mut self, extra_data: Option<Rc<R::ExtraData>>) {
        self.rr_mut().set_url_request_extra_data(extra_data);
    }

    pub fn is_download_to_network_cache_only(&self) -> bool {
        self.rr().is_download_to_network_cache_only()
    }

    pub fn set_download_to_network_cache_only(&mut self, download_to_cache_only: bool) {
        self.rr_mut()
            .set_download_to_network_cache_only(download_to_cache_only);
    }

    pub fn get_priority(&self) -> Priority {
        self.rr().priority()
    }

    pub fn set_priority(&mut self, priority: Priority) {
        self.rr_mut().set_priority(priority);
    }

    pub fn get_cors_preflight_policy(&self) -> CorsPreflightPolicy {
        self.rr().cors_preflight_policy()
    }

    /// `GetSuggestedFilename()`: the download attribute of the anchor, if any.
    pub fn get_suggested_filename(&self) -> Option<R::WebString> {
        self.rr().suggested_filename()
    }

    pub fn is_ad_resource(&self) -> bool {
        self.rr().is_ad_resource()
    }

    pub fn set_upgrade_if_insecure(&mut self, upgrade_if_insecure: bool) {
        self.rr_mut().set_upgrade_if_insecure(upgrade_if_insecure);
    }

    pub fn upgrade_if_insecure(&self) -> bool {
        self.rr().upgrade_if_insecure()
    }

    /// `SupportsAsyncRevalidation()`: `AllowsStaleResponse()` of the request.
    pub fn supports_async_revalidation(&self) -> bool {
        self.rr().allows_stale_response()
    }

    pub fn get_dev_tools_throttling_token(&self) -> &Option<UnguessableToken> {
        self.rr().dev_tools_throttling_token()
    }

    pub fn get_requested_with_header(&self) -> R::WebString {
        self.rr().requested_with_header()
    }

    pub fn set_requested_with_header(&mut self, value: &R::WebString) {
        self.rr_mut().set_requested_with_header(value);
    }

    pub fn get_fetch_window_id(&self) -> &Option<UnguessableToken> {
        self.rr().fetch_window_id()
    }

    pub fn set_fetch_window_id(&mut self, id: UnguessableToken) {
        self.rr_mut().set_fetch_window_id(id);
    }

    pub fn get_dev_tools_id(&self) -> Option<R::WebString> {
        self.rr().dev_tools_id()
    }

    /// `GetLoadFlagsForWebUrlRequest()`: the `net::LOAD_*` flags of the cache
    /// mode, the request context, the extra data, the stale response support,
    /// the top level prefetch and the load limits.
    ///
    /// # Panics
    ///
    /// When the request is a top level prefetch whose context is not
    /// `PREFETCH`: the C++ CHECKs it.
    pub fn get_load_flags_for_web_url_request(&self) -> i32 {
        let request = self.rr();
        let mut load_flags = LOAD_NORMAL;

        match request.cache_mode() {
            FetchCacheMode::kNoStore => {
                load_flags |= LOAD_DISABLE_CACHE | LOAD_BYPASS_CACHE;
            }
            FetchCacheMode::kValidateCache => {
                load_flags |= LOAD_VALIDATE_CACHE;
            }
            FetchCacheMode::kBypassCache => {
                load_flags |= LOAD_BYPASS_CACHE;
            }
            FetchCacheMode::kForceCache => {
                load_flags |= LOAD_SKIP_CACHE_VALIDATION;
            }
            FetchCacheMode::kOnlyIfCached => {
                load_flags |= LOAD_ONLY_FROM_CACHE | LOAD_SKIP_CACHE_VALIDATION;
            }
            FetchCacheMode::kUnspecifiedOnlyIfCachedStrict => {
                load_flags |= LOAD_ONLY_FROM_CACHE;
            }
            FetchCacheMode::kDefault => {}
            FetchCacheMode::kUnspecifiedForceCacheMiss => {
                load_flags |= LOAD_ONLY_FROM_CACHE | LOAD_BYPASS_CACHE;
            }
        }

        if request.request_context() == RequestContextType::PREFETCH {
            load_flags |= LOAD_PREFETCH;
        }

        if let Some(extra_data) = request.url_request_extra_data() {
            if extra_data.is_for_no_state_prefetch() {
                load_flags |= LOAD_PREFETCH;
            }
        }
        if request.allows_stale_response() {
            load_flags |= LOAD_SUPPORT_ASYNC_REVALIDATION;
        }
        if request.prefetch_maybe_for_top_level_navigation() {
            assert!(
                request.request_context() == RequestContextType::PREFETCH,
                "a top level prefetch has the PREFETCH context"
            );
            let url_origin = R::SecurityOrigin::create(&request.url());
            if !request.requestor_origin().is_same_origin_with(&url_origin) {
                load_flags |= LOAD_RESTRICTED_PREFETCH_FOR_MAIN_FRAME;
            }
        }

        if request.requires_load_ignore_limits() {
            load_flags |= LOAD_IGNORE_LIMITS;
        }

        load_flags
    }

    pub fn is_from_origin_dirty_style_sheet(&self) -> bool {
        self.rr().is_from_origin_dirty_style_sheet()
    }

    pub fn recursive_prefetch_token(&self) -> Option<UnguessableToken> {
        self.rr().recursive_prefetch_token()
    }

    /// `TrustTokenParams()`: the request's trust token parameters, converted.
    pub fn trust_token_params(&self) -> R::OptionalTrustTokenParams {
        self.rr().convert_trust_token_params()
    }

    /// `WebBundleUrl()`: the URL of the web bundle, if the request has one.
    pub fn web_bundle_url(&self) -> Option<GURL> {
        self.rr()
            .web_bundle_token_params()
            .map(|params| params.bundle_url.clone())
    }

    /// `WebBundleToken()`: the token of the web bundle, if the request has one.
    pub fn web_bundle_token(&self) -> Option<UnguessableToken> {
        self.rr()
            .web_bundle_token_params()
            .map(|params| params.token)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A string with the text of a `blink::WebString`. `None` is a null string.
    #[derive(Clone, Debug, Default, PartialEq)]
    struct FakeString(Option<String>);

    impl WebStringOps for FakeString {
        fn equals_ignoring_ascii_case(&self, other: &str) -> bool {
            self.0
                .as_deref()
                .is_some_and(|text| text.eq_ignore_ascii_case(other))
        }
    }

    fn text(value: &str) -> FakeString {
        FakeString(Some(value.to_string()))
    }

    #[derive(Clone, Debug, PartialEq)]
    struct FakeOrigin(String);

    impl SecurityOriginOps for FakeOrigin {
        fn create(url: &GURL) -> Self {
            FakeOrigin(String::from_utf8_lossy(url.spec()).into_owned())
        }
        fn is_same_origin_with(&self, other: &Self) -> bool {
            self.0 == other.0
        }
    }

    #[derive(Debug, Default)]
    struct FakeExtraData {
        no_state_prefetch: bool,
    }

    impl WebUrlRequestExtraDataOps for FakeExtraData {
        fn is_for_no_state_prefetch(&self) -> bool {
            self.no_state_prefetch
        }
    }

    /// The fields that the fake stores. A getter and a setter of the same name
    /// read and write one field.
    #[derive(Default)]
    struct FakeRequest {
        url: GURL,
        requestor: String,
        site_for_cookies: SiteForCookies,
        headers: Vec<(FakeString, FakeString)>,
        body: Vec<u8>,
        cache_mode: FetchCacheMode,
        request_context: RequestContextType,
        priority: Option<Priority>,
        prefetch_top_level: bool,
        ignore_limits: bool,
        stale: bool,
        favicon: bool,
        extra_data: Option<Rc<FakeExtraData>>,
        dev_tools_throttling_token: Option<UnguessableToken>,
        fetch_window_id: Option<UnguessableToken>,
        has_user_gesture: bool,
        requested_with: FakeString,
        bundle: Option<WebBundleTokenParams>,
        copy_head_calls: RefCell<usize>,
    }

    impl ResourceRequest for FakeRequest {
        type WebString = FakeString;
        type SecurityOrigin = FakeOrigin;
        type HttpBody = Vec<u8>;
        type ExtraData = FakeExtraData;
        type OptionalTrustTokenParams = Option<u32>;

        fn is_null(&self) -> bool {
            self.url.is_empty()
        }
        fn copy_head_from(&mut self, other: &Self) {
            *self.copy_head_calls.borrow_mut() += 1;
            self.url = other.url.clone();
            self.headers = other.headers.clone();
            self.cache_mode = other.cache_mode;
            self.request_context = other.request_context;
        }
        fn url(&self) -> GURL {
            self.url.clone()
        }
        fn set_url(&mut self, url: GURL) {
            self.url = url;
        }
        fn site_for_cookies(&self) -> &SiteForCookies {
            &self.site_for_cookies
        }
        fn set_site_for_cookies(&mut self, site_for_cookies: SiteForCookies) {
            self.site_for_cookies = site_for_cookies;
        }
        fn top_frame_origin(&self) -> Option<FakeOrigin> {
            None
        }
        fn set_top_frame_origin(&mut self, _origin: FakeOrigin) {}
        fn requestor_origin(&self) -> FakeOrigin {
            FakeOrigin(self.requestor.clone())
        }
        fn set_requestor_origin(&mut self, origin: FakeOrigin) {
            self.requestor = origin.0;
        }
        fn isolated_world_origin(&self) -> FakeOrigin {
            FakeOrigin(String::new())
        }
        fn cache_mode(&self) -> FetchCacheMode {
            self.cache_mode
        }
        fn set_cache_mode(&mut self, cache_mode: FetchCacheMode) {
            self.cache_mode = cache_mode;
        }
        fn timeout_interval(&self) -> TimeDelta {
            TimeDelta::default()
        }
        fn http_method(&self) -> FakeString {
            text("GET")
        }
        fn set_http_method(&mut self, _method: FakeString) {}
        fn http_content_type(&self) -> FakeString {
            FakeString(None)
        }
        fn is_form_submission(&self) -> bool {
            false
        }
        fn http_header_field(&self, name: &FakeString) -> FakeString {
            self.headers
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        }
        fn set_http_header_field(&mut self, name: &FakeString, value: &FakeString) {
            self.clear_http_header_field(name);
            self.add_http_header_field(name, value);
        }
        fn add_http_header_field(&mut self, name: &FakeString, value: &FakeString) {
            self.headers.push((name.clone(), value.clone()));
        }
        fn clear_http_header_field(&mut self, name: &FakeString) {
            self.headers.retain(|(key, _)| key != name);
        }
        fn http_header_fields(&self) -> Vec<(FakeString, FakeString)> {
            self.headers.clone()
        }
        fn http_body(&self) -> Vec<u8> {
            self.body.clone()
        }
        fn set_http_body(&mut self, body: Vec<u8>) {
            self.body = body;
        }
        fn report_upload_progress(&self) -> bool {
            false
        }
        fn set_report_upload_progress(&mut self, _report: bool) {}
        fn request_context(&self) -> RequestContextType {
            self.request_context
        }
        fn set_request_context(&mut self, context: RequestContextType) {
            self.request_context = context;
        }
        fn request_destination(&self) -> RequestDestination {
            RequestDestination::default()
        }
        fn set_request_destination(&mut self, _destination: RequestDestination) {}
        fn set_referrer_string(&mut self, _referrer: &FakeString) {}
        fn referrer_string(&self) -> FakeString {
            FakeString(None)
        }
        fn set_referrer_policy(&mut self, _policy: ReferrerPolicy) {}
        fn referrer_policy(&self) -> ReferrerPolicy {
            ReferrerPolicy::default()
        }
        fn has_user_gesture(&self) -> bool {
            self.has_user_gesture
        }
        fn set_has_user_gesture(&mut self, has_user_gesture: bool) {
            self.has_user_gesture = has_user_gesture;
        }
        fn has_text_fragment_token(&self) -> bool {
            false
        }
        fn use_stream_on_response(&self) -> bool {
            false
        }
        fn set_use_stream_on_response(&mut self, _use_stream: bool) {}
        fn keepalive(&self) -> bool {
            false
        }
        fn set_keepalive(&mut self, _keepalive: bool) {}
        fn skip_service_worker(&self) -> bool {
            false
        }
        fn set_skip_service_worker(&mut self, _skip: bool) {}
        fn mode(&self) -> RequestMode {
            RequestMode::default()
        }
        fn set_mode(&mut self, _mode: RequestMode) {}
        fn is_favicon(&self) -> bool {
            self.favicon
        }
        fn set_favicon(&mut self, favicon: bool) {
            self.favicon = favicon;
        }
        fn credentials_mode(&self) -> CredentialsMode {
            CredentialsMode::default()
        }
        fn set_credentials_mode(&mut self, _mode: CredentialsMode) {}
        fn redirect_mode(&self) -> RedirectMode {
            RedirectMode::default()
        }
        fn set_redirect_mode(&mut self, _mode: RedirectMode) {}
        fn url_request_extra_data(&self) -> &Option<Rc<FakeExtraData>> {
            &self.extra_data
        }
        fn set_url_request_extra_data(&mut self, data: Option<Rc<FakeExtraData>>) {
            self.extra_data = data;
        }
        fn is_download_to_network_cache_only(&self) -> bool {
            false
        }
        fn set_download_to_network_cache_only(&mut self, _only: bool) {}
        fn priority(&self) -> Priority {
            self.priority.unwrap_or_default()
        }
        fn set_priority(&mut self, priority: Priority) {
            self.priority = Some(priority);
        }
        fn cors_preflight_policy(&self) -> CorsPreflightPolicy {
            CorsPreflightPolicy::default()
        }
        fn suggested_filename(&self) -> Option<FakeString> {
            None
        }
        fn is_ad_resource(&self) -> bool {
            false
        }
        fn set_upgrade_if_insecure(&mut self, _upgrade: bool) {}
        fn upgrade_if_insecure(&self) -> bool {
            false
        }
        fn allows_stale_response(&self) -> bool {
            self.stale
        }
        fn dev_tools_throttling_token(&self) -> &Option<UnguessableToken> {
            &self.dev_tools_throttling_token
        }
        fn requested_with_header(&self) -> FakeString {
            self.requested_with.clone()
        }
        fn set_requested_with_header(&mut self, value: &FakeString) {
            self.requested_with = value.clone();
        }
        fn fetch_window_id(&self) -> &Option<UnguessableToken> {
            &self.fetch_window_id
        }
        fn set_fetch_window_id(&mut self, id: UnguessableToken) {
            self.fetch_window_id = Some(id);
        }
        fn dev_tools_id(&self) -> Option<FakeString> {
            None
        }
        fn is_from_origin_dirty_style_sheet(&self) -> bool {
            false
        }
        fn recursive_prefetch_token(&self) -> Option<UnguessableToken> {
            None
        }
        fn convert_trust_token_params(&self) -> Option<u32> {
            None
        }
        fn web_bundle_token_params(&self) -> Option<&WebBundleTokenParams> {
            self.bundle.as_ref()
        }
        fn prefetch_maybe_for_top_level_navigation(&self) -> bool {
            self.prefetch_top_level
        }
        fn requires_load_ignore_limits(&self) -> bool {
            self.ignore_limits
        }
    }

    #[derive(Default)]
    struct Collector(Vec<(String, String)>);

    impl WebHttpHeaderVisitor<FakeString> for Collector {
        fn visit_header(&mut self, key: &FakeString, value: &FakeString) {
            self.0.push((
                key.0.clone().unwrap_or_default(),
                value.0.clone().unwrap_or_default(),
            ));
        }
    }

    fn url(spec: &str) -> GURL {
        url_parse_s1::gurl(spec)
    }

    #[test]
    fn net_priority_conversion_matches_the_cpp_table() {
        assert_eq!(
            convert_to_net_priority(Priority::VeryHigh),
            RequestPriority::Highest
        );
        assert_eq!(
            convert_to_net_priority(Priority::High),
            RequestPriority::Medium
        );
        assert_eq!(
            convert_to_net_priority(Priority::Medium),
            RequestPriority::Low
        );
        assert_eq!(
            convert_to_net_priority(Priority::Low),
            RequestPriority::Lowest
        );
        assert_eq!(
            convert_to_net_priority(Priority::VeryLow),
            RequestPriority::Idle
        );
        assert_eq!(Priority::LOWEST, Priority::VeryLow);
        assert_eq!(Priority::HIGHEST, Priority::VeryHigh);
    }

    #[test]
    fn a_default_request_is_null_and_owns_its_request() {
        let request = WebUrlRequest::<FakeRequest>::default();
        assert!(request.is_null());
        assert!(matches!(request.resource_request, RequestRef::Owned(_)));
    }

    #[test]
    fn the_url_constructor_sets_the_url() {
        let request = WebUrlRequest::<FakeRequest>::from_url(url("https://a.test/"));
        assert!(!request.is_null());
        assert_eq!(request.url().spec(), b"https://a.test/");
    }

    #[test]
    fn a_borrowed_request_works_on_the_callers_object() {
        let mut inner = FakeRequest::default();
        {
            let mut request = WebUrlRequest::from_borrowed(&mut inner);
            request.set_url(url("https://b.test/"));
            request.set_priority(Priority::High);
        }
        assert_eq!(inner.url.spec(), b"https://b.test/");
        assert_eq!(inner.priority, Some(Priority::High));
    }

    #[test]
    fn the_referer_header_cannot_be_set_directly() {
        let mut request = WebUrlRequest::<FakeRequest>::default();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            request.set_http_header_field(&text("Referer"), &text("x"));
        }));
        assert!(result.is_err());
        request.set_http_header_field(&text("Accept"), &text("*/*"));
        assert_eq!(request.http_header_field(&text("accept")), FakeString(None));
        assert_eq!(request.http_header_field(&text("Accept")), text("*/*"));
    }

    #[test]
    fn set_favicon_always_sets_true() {
        let mut request = WebUrlRequest::<FakeRequest>::default();
        request.set_favicon(false);
        assert!(request.get_favicon());
    }

    #[test]
    fn headers_are_visited_in_order() {
        let mut request = WebUrlRequest::<FakeRequest>::default();
        request.add_http_header_field(&text("A"), &text("1"));
        request.add_http_header_field(&text("B"), &text("2"));
        let mut collector = Collector::default();
        request.visit_http_header_fields(&mut collector);
        assert_eq!(
            collector.0,
            vec![
                ("A".to_string(), "1".to_string()),
                ("B".to_string(), "2".to_string())
            ]
        );
    }

    #[test]
    fn load_flags_follow_the_cache_mode() {
        let cases = [
            (FetchCacheMode::kDefault, LOAD_NORMAL),
            (
                FetchCacheMode::kNoStore,
                LOAD_DISABLE_CACHE | LOAD_BYPASS_CACHE,
            ),
            (FetchCacheMode::kValidateCache, LOAD_VALIDATE_CACHE),
            (FetchCacheMode::kBypassCache, LOAD_BYPASS_CACHE),
            (FetchCacheMode::kForceCache, LOAD_SKIP_CACHE_VALIDATION),
            (
                FetchCacheMode::kOnlyIfCached,
                LOAD_ONLY_FROM_CACHE | LOAD_SKIP_CACHE_VALIDATION,
            ),
            (
                FetchCacheMode::kUnspecifiedOnlyIfCachedStrict,
                LOAD_ONLY_FROM_CACHE,
            ),
            (
                FetchCacheMode::kUnspecifiedForceCacheMiss,
                LOAD_ONLY_FROM_CACHE | LOAD_BYPASS_CACHE,
            ),
        ];
        for (mode, flags) in cases {
            let mut request = WebUrlRequest::<FakeRequest>::default();
            request.set_cache_mode(mode);
            assert_eq!(
                request.get_load_flags_for_web_url_request(),
                flags,
                "{mode:?}"
            );
        }
    }

    #[test]
    fn load_flags_from_the_context_the_extra_data_and_the_limits() {
        let mut request = WebUrlRequest::<FakeRequest>::default();
        request.set_request_context(RequestContextType::PREFETCH);
        assert_eq!(request.get_load_flags_for_web_url_request(), LOAD_PREFETCH);

        let mut request = WebUrlRequest::<FakeRequest>::default();
        request.set_url_request_extra_data(Some(Rc::new(FakeExtraData {
            no_state_prefetch: true,
        })));
        assert_eq!(request.get_load_flags_for_web_url_request(), LOAD_PREFETCH);

        let mut request = WebUrlRequest::<FakeRequest>::default();
        request.rr_mut().stale = true;
        request.rr_mut().ignore_limits = true;
        assert_eq!(
            request.get_load_flags_for_web_url_request(),
            LOAD_SUPPORT_ASYNC_REVALIDATION | LOAD_IGNORE_LIMITS
        );
    }

    #[test]
    fn a_top_level_prefetch_from_another_origin_is_restricted() {
        let mut request = WebUrlRequest::<FakeRequest>::from_url(url("https://c.test/"));
        request.set_request_context(RequestContextType::PREFETCH);
        request.rr_mut().prefetch_top_level = true;
        request.set_requestor_origin(FakeOrigin("https://d.test/".to_string()));
        assert_eq!(
            request.get_load_flags_for_web_url_request(),
            LOAD_PREFETCH | LOAD_RESTRICTED_PREFETCH_FOR_MAIN_FRAME
        );

        let own_url = String::from_utf8_lossy(request.url().spec()).into_owned();
        request.set_requestor_origin(FakeOrigin(own_url));
        assert_eq!(request.get_load_flags_for_web_url_request(), LOAD_PREFETCH);
    }

    #[test]
    fn a_top_level_prefetch_needs_the_prefetch_context() {
        let mut request = WebUrlRequest::<FakeRequest>::default();
        request.rr_mut().prefetch_top_level = true;
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            request.get_load_flags_for_web_url_request()
        }));
        assert!(result.is_err());
    }

    #[test]
    fn copy_from_copies_the_head_and_the_body() {
        let mut source = WebUrlRequest::<FakeRequest>::from_url(url("https://e.test/"));
        source.set_http_body(vec![1, 2, 3]);
        let mut target = WebUrlRequest::<FakeRequest>::default();
        target.copy_from(&source);
        assert_eq!(target.url().spec(), b"https://e.test/");
        assert_eq!(target.http_body(), vec![1, 2, 3]);
    }

    #[test]
    fn moving_an_owned_request_keeps_its_contents() {
        let source = WebUrlRequest::<FakeRequest>::from_url(url("https://f.test/"));
        let moved = WebUrlRequest::from_moved(source);
        assert_eq!(moved.url().spec(), b"https://f.test/");
    }

    #[test]
    fn moving_a_borrowed_request_copies_it() {
        let mut inner = FakeRequest {
            url: url("https://g.test/"),
            ..Default::default()
        };
        let source = WebUrlRequest::from_borrowed(&mut inner);
        let mut target = WebUrlRequest::<FakeRequest>::default();
        target.move_assign(source);
        assert!(matches!(target.resource_request, RequestRef::Owned(_)));
        assert_eq!(target.url().spec(), b"https://g.test/");
        assert_eq!(*target.rr().copy_head_calls.borrow(), 1);
    }

    #[test]
    fn web_bundle_fields_come_from_the_token_parameters() {
        let mut request = WebUrlRequest::<FakeRequest>::default();
        assert_eq!(request.web_bundle_url(), None);
        assert_eq!(request.web_bundle_token(), None);
        let token = UnguessableToken::deserialize(1, 2).unwrap_or_else(|| unreachable!());
        request.rr_mut().bundle = Some(WebBundleTokenParams {
            bundle_url: url("https://h.test/bundle"),
            token,
        });
        assert_eq!(
            request.web_bundle_url().map(|u| u.spec().to_vec()),
            Some(b"https://h.test/bundle".to_vec())
        );
        assert_eq!(request.web_bundle_token(), Some(token));
    }
}
