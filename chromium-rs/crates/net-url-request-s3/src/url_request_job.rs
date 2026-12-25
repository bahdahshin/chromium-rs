// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/url_request/url_request_job.h` and `url_request_job.cc`.
//!
//! A `URLRequestJob` reads the response for one `URLRequest`. The C++ class
//! has virtual methods, which subclasses override. In this port they are the
//! `URLRequestJobHooks` trait, with the C++ defaults as trait defaults. The
//! base job keeps the state, and the logic that does not change.
//!
//! The request is not ported here. `URLRequest` is the trait `URLRequest`
//! below, with the calls that the job makes. The job holds a `Weak` to it, as
//! the C++ job holds a `raw_ptr`. A caller must not hold a borrow of the request
//! while it calls into the job. The job borrows the request mutably while it
//! notifies it, so an implementation of the trait must not call back into the
//! job, or into its own `RefCell`, from inside a notification. It has to do that
//! after the notification returns, for example in a posted task.
//!
//! The bytes of a raw read reach the source stream chain through a shared
//! `RawReadCore`, so the chain does not need the job itself. A pending read of
//! the chain must complete inside `read_raw_data_complete`, which is where the
//! job looks for the result. A stream that completes at another time, without a
//! raw read, would not notify the request.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::time::Time;
use chromium_mojom::services::network::public::mojom::site_for_cookies::SiteForCookies;
use net_base_s1::net_error_details::NetErrorDetails;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::load_timing_info::LoadTimingInfo;
use net_base_s2::net_error_list::{
    Error, ERR_ABORTED, ERR_CONTENT_DECODING_INIT_FAILED, ERR_INVALID_REDIRECT, ERR_IO_PENDING,
    ERR_TOO_MANY_REDIRECTS, ERR_UNEXPECTED, ERR_UNSAFE_REDIRECT, OK,
};
use net_base_s2::proxy_chain::ProxyChain;
use net_base_s2::request_priority::RequestPriority;
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s3::load_states::LoadState;
use net_base_s4::auth::{AuthChallengeInfo, AuthCredentials};
use net_base_s4::io_buffer::IOBuffer;
use net_base_s4::load_timing_internal_info::LoadTimingInternalInfo;
use net_base_s4::upload_data_stream::{UploadDataStream, UploadDataStreamInternal};
use net_cookies_s1::canonical_cookie::CanonicalCookie;
use net_cookies_s2::cookie_inclusion_status::CookieInclusionStatus;
use net_cookies_s2::cookie_options::CookieOptions;
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_extras_s1::redirect_info::{
    compute_redirect_info, FirstPartyURLPolicy, RedirectInfo, RedirectInfoDeps, RedirectRequest,
};
use net_extras_s1::referrer_policy::ReferrerPolicy;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersCallback};
use net_http_s1::source_stream_type::SourceStreamType;
use net_http_s4::external::SequencedTaskRunner;
use net_http_s4::http_raw_request_headers::RequestHeadersCallback;
use net_http_s4::http_request_info::SharedDictionaryGetter;
use net_http_s4::http_response_info::HttpResponseInfo;
use net_http_s8::transport_info::TransportInfo;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_socket_s1::connection_attempts::ConnectionAttempts;
use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;
use net_ssl_s1::ssl_info::SSLInfo;
use net_ssl_s1::x509_certificate::X509Certificate;
use url_parse_s1::Url;
use url_s2::gurl::GURL;
use url_s2::url_util::UrlFunctions;
use url_s3::origin::{is_same_origin_with, Origin};

use crate::redirect_util::get_referrer_policy_header;
use crate::source_stream::{default_description, SourceStream};
use crate::ssl_private_key::SSLPrivateKey;

/// The NetLog event for a filter chain, `URL_REQUEST_FILTERS_SET`.
const URL_REQUEST_FILTERS_SET: NetLogEventType = NetLogEventType::UrlRequestFiltersSet;
/// `URL_REQUEST_JOB_BYTES_READ`.
const URL_REQUEST_JOB_BYTES_READ: NetLogEventType = NetLogEventType::UrlRequestJobBytesRead;
/// `URL_REQUEST_JOB_FILTERED_BYTES_READ`.
const URL_REQUEST_JOB_FILTERED_BYTES_READ: NetLogEventType =
    NetLogEventType::UrlRequestJobFilteredBytesRead;
/// `FAILED`.
const FAILED: NetLogEventType = NetLogEventType::Failed;

/// `URLRequest`: the calls that `URLRequestJob` makes on its request. The
/// request itself is not ported here. Its port implements this trait.
pub trait URLRequest {
    /// `url()`.
    fn url(&self) -> &GURL;
    /// `method()`.
    fn method(&self) -> &str;
    /// `site_for_cookies()`.
    fn site_for_cookies(&self) -> &SiteForCookies;
    /// `first_party_url_policy()`.
    fn first_party_url_policy(&self) -> FirstPartyURLPolicy;
    /// `referrer_policy()`.
    fn referrer_policy(&self) -> ReferrerPolicy;
    /// `referrer()`, as bytes.
    fn referrer(&self) -> &[u8];
    /// `initiator()`.
    fn initiator(&self) -> Option<&Origin>;
    /// `upgrade_if_insecure()`.
    fn upgrade_if_insecure(&self) -> bool;
    /// `priority()`.
    fn priority(&self) -> RequestPriority;
    /// `response_headers()`: null for jobs that have no headers.
    fn response_headers(&self) -> Option<&HttpResponseHeaders>;
    /// `redirect_limit_`: how many redirects can still be followed.
    fn redirect_limit(&self) -> i32;
    /// `status()`.
    fn status(&self) -> Error;
    /// `set_status()`.
    fn set_status(&mut self, status: Error);
    /// `failed()`: the status is an error other than `ERR_IO_PENDING`.
    fn failed(&self) -> bool;
    /// `set_is_pending()`.
    fn set_is_pending(&mut self, is_pending: bool);
    /// `response_info_`, which the job fills in.
    fn response_info(&mut self) -> &mut HttpResponseInfo;
    /// Sets `proxy_chain_`.
    fn set_proxy_chain(&mut self, proxy_chain: ProxyChain);
    /// `net_log()`.
    fn net_log(&self) -> NetLogWithSource<'_>;
    /// `base::Time::Now()`.
    fn now(&self) -> Time;
    /// `context()->network_quality_estimator()` is not null.
    fn has_network_quality_estimator(&self) -> bool;
    /// `NetworkQualityEstimator::NotifyHeadersReceived`, with this request.
    fn notify_headers_received(&mut self);
    /// `NetworkQualityEstimator::NotifyBytesRead`, with this request.
    fn notify_bytes_read(&mut self);
    /// `HttpTransactionFactoryOverride::DisablesNetworkQualityEstimation`.
    fn disables_network_quality_estimation(&self) -> bool;
    /// `NotifyCertificateRequested`.
    fn notify_certificate_requested(&mut self, cert_request_info: &SSLCertRequestInfo);
    /// `NotifyPlatformLocalNetworkAccessPermissionRequired`.
    fn notify_platform_local_network_access_permission_required(&mut self);
    /// `NotifySSLCertificateError`.
    fn notify_ssl_certificate_error(&mut self, net_error: Error, ssl_info: &SSLInfo, fatal: bool);

    /// `URLRequest::NotifyConnected(info, callback)`. The request passes the
    /// callback to its network delegate, and returns the result.
    fn notify_connected(&mut self, info: &TransportInfo, callback: CompletionOnceCallback) -> i32;
    /// `CanSetCookie`.
    fn can_set_cookie(
        &self,
        cookie: &CanonicalCookie,
        options: &mut CookieOptions,
        inclusion_status: &mut CookieInclusionStatus,
    ) -> bool;
    /// `OnHeadersComplete()`.
    fn on_headers_complete(&mut self);
    /// `NotifyAuthRequired`.
    fn notify_auth_required(&mut self, auth_info: AuthChallengeInfo);
    /// `RetryWithStorageAccess()`.
    fn retry_with_storage_access(&mut self);
    /// `ReceivedRedirect`.
    fn received_redirect(&mut self, redirect_info: RedirectInfo);
    /// `NotifyResponseStarted`.
    fn notify_response_started(&mut self, net_error: Error);
    /// `NotifyReadCompleted`.
    fn notify_read_completed(&mut self, bytes_read: i32);
    /// `OnCallToDelegate`.
    fn on_call_to_delegate(&mut self, event_type: NetLogEventType);
    /// `OnCallToDelegateComplete`.
    fn on_call_to_delegate_complete(&mut self);
}

/// The virtual methods of `URLRequestJob`, which a subclass overrides. The
/// defaults are the C++ defaults. Methods that have no default are the pure
/// virtual ones.
pub trait URLRequestJobHooks {
    /// `Start()`, which is pure virtual.
    fn start(&mut self);

    /// `SetUpload`: sets the upload data. The C++ default does nothing. The
    /// upload stream type is generic over its internal trait, so this method is
    /// not callable through the trait object. A caller with the concrete job
    /// type calls it.
    fn set_upload<I: UploadDataStreamInternal>(
        &mut self,
        _upload_data_stream: &mut UploadDataStream<'_, I>,
    ) where
        Self: Sized,
    {
    }

    /// `SetExtraRequestHeaders`.
    fn set_extra_request_headers(&mut self, _headers: &HttpRequestHeaders) {}

    /// `SetPriority`.
    fn set_priority(&mut self, _priority: RequestPriority) {}

    /// `ReadRawData`. It reads at most `buf_size` bytes into `buf`. It returns
    /// the count (0 at EOF), or `ERR_IO_PENDING` and later calls
    /// `read_raw_data_complete`, or a negative error.
    fn read_raw_data(&mut self, _buf: Rc<dyn IOBuffer>, _buf_size: i32) -> i32 {
        0
    }

    /// `DoneReading`: a filter reached the end of its stream.
    fn done_reading(&mut self) {}

    /// `DoneReadingRedirectResponse`: the body of a redirect is not read.
    fn done_reading_redirect_response(&mut self) {}

    /// `DoneReadingRetryResponse`: the body is not read, and headers are not
    /// cached, because the request is retried.
    fn done_reading_retry_response(&mut self) {}

    /// `SetUpSourceStream`. The C++ default returns a stream that reads raw
    /// data from this job. This hook returns `None` to use that default. It
    /// returns `Some(None)` where the C++ subclass returns `nullptr` (an error),
    /// and `Some(Some(stream))` for another chain.
    fn set_up_source_stream(&mut self) -> Option<Option<Box<dyn SourceStream>>> {
        None
    }

    /// `GetResponseInfo`: fills in `info` with the job's response information.
    fn get_response_info(&mut self, _info: &mut HttpResponseInfo) {}

    /// `IsRedirectResponse`. The default reads the headers of the request. It
    /// returns the location, the status code, and whether the scheme was
    /// upgraded to HTTPS.
    fn is_redirect_response(&self, request: &dyn URLRequest) -> Option<(GURL, i32, bool)> {
        default_is_redirect_response(request)
    }

    /// `CopyFragmentOnRedirect`.
    fn copy_fragment_on_redirect(&self, _location: &GURL) -> bool {
        true
    }

    /// `IsSafeRedirect`.
    fn is_safe_redirect(&self, _location: &GURL) -> bool {
        true
    }

    /// `NeedsAuth`.
    fn needs_auth(&self) -> bool {
        false
    }

    /// `GetAuthChallengeInfo`. The C++ default is `NOTREACHED`, because
    /// `NeedsAuth` is false by default. This port returns `None` then.
    fn get_auth_challenge_info(&mut self) -> Option<AuthChallengeInfo> {
        None
    }

    /// `SetAuth`. The C++ default is `NOTREACHED`, and does nothing here.
    fn set_auth(&mut self, _credentials: &AuthCredentials) {}

    /// `CancelAuth`. The C++ default is `NOTREACHED`, and does nothing here.
    fn cancel_auth(&mut self) {}

    /// `ContinueWithCertificate`. The C++ default is `NOTREACHED`, and does
    /// nothing here.
    fn continue_with_certificate(
        &mut self,
        _client_cert: Option<Arc<dyn X509Certificate>>,
        _client_private_key: Option<Arc<dyn SSLPrivateKey>>,
    ) {
    }

    /// `SetPlatformLocalNetworkAccessGranted`. The C++ default is `NOTREACHED`.
    fn set_platform_local_network_access_granted(&mut self) {}

    /// `CancelPlatformLocalNetworkAccessRequest`. The C++ default is
    /// `NOTREACHED`.
    fn cancel_platform_local_network_access_request(&mut self) {}

    /// `ContinueDespiteLastError`. The C++ default is `NOTREACHED`.
    fn continue_despite_last_error(&mut self) {}

    /// `GetResponseCode`. The default is the status of the response headers,
    /// or -1 when there are none.
    fn get_response_code(&self, request: &dyn URLRequest) -> i32 {
        match request.response_headers() {
            None => -1,
            Some(headers) => headers.response_code(),
        }
    }

    /// `GetMimeType`. It returns false by default.
    fn get_mime_type(&self, _mime_type: &mut Vec<u8>) -> bool {
        false
    }

    /// `GetCharset`. It returns false by default.
    fn get_charset(&self, _charset: &mut Vec<u8>) -> bool {
        false
    }

    /// `GetClientSideContentDecodingTypes`.
    fn get_client_side_content_decoding_types(&self, _types: &mut Vec<SourceStreamType>) {}

    /// `GetLoadState`: idle by default.
    fn get_load_state(&self) -> LoadState {
        LoadState::Idle
    }

    /// `GetTotalReceivedBytes`: 0 by default.
    fn get_total_received_bytes(&self) -> i64 {
        0
    }

    /// `GetTotalSentBytes`: 0 by default.
    fn get_total_sent_bytes(&self) -> i64 {
        0
    }

    /// `GetReceivedBodyBytes`: 0 by default.
    fn get_received_body_bytes(&self) -> i64 {
        0
    }

    /// `GetLoadTimingInfo`. Only some request types fill it in.
    fn get_load_timing_info(&self, _load_timing_info: &mut LoadTimingInfo) {}

    /// `PopulateLoadTimingInternalInfo`. Only some request types fill it in.
    fn populate_load_timing_internal_info(&self, _info: &mut LoadTimingInternalInfo) {}

    /// `GetTransactionRemoteEndpoint`. It returns false by default.
    fn get_transaction_remote_endpoint(&self, _endpoint: &mut IPEndPoint) -> bool {
        false
    }

    /// `PopulateNetErrorDetails`. It does nothing by default.
    fn populate_net_error_details(&self, _details: &mut NetErrorDetails) {}

    /// `GetResponseRemoteEndpoint`: the default endpoint.
    fn get_response_remote_endpoint(&self) -> IPEndPoint {
        IPEndPoint::default()
    }

    /// `NotifyURLRequestDestroyed`.
    fn notify_url_request_destroyed(&mut self) {}

    /// `GetConnectionAttempts`: none by default.
    fn get_connection_attempts(&self) -> ConnectionAttempts {
        Vec::new()
    }

    /// `CloseConnectionOnDestruction`.
    fn close_connection_on_destruction(&mut self) {}

    /// `NeedsRetryWithStorageAccess`: false by default.
    fn needs_retry_with_storage_access(&self) -> bool {
        false
    }

    /// `SetRequestHeadersCallback`.
    fn set_request_headers_callback(&mut self, _callback: RequestHeadersCallback) {}

    /// `SetResponseHeadersCallback`.
    fn set_response_headers_callback(&mut self, _callback: ResponseHeadersCallback) {}

    /// `SetEarlyResponseHeadersCallback`.
    fn set_early_response_headers_callback(&mut self, _callback: ResponseHeadersCallback) {}

    /// `SetIsSharedDictionaryReadAllowedCallback`.
    fn set_is_shared_dictionary_read_allowed_callback(
        &mut self,
        _callback: Box<dyn FnMut() -> bool>,
    ) {
    }

    /// `SetSharedDictionaryGetter`.
    fn set_shared_dictionary_getter(&mut self, _getter: SharedDictionaryGetter) {}
}

/// The default `IsRedirectResponse`. The headers of the request say whether it
/// is a redirect, and where to. The location is resolved against the URL of the
/// request, and upgraded to HTTPS when `upgrade_if_insecure` is set.
pub fn default_is_redirect_response(request: &dyn URLRequest) -> Option<(GURL, i32, bool)> {
    // For non-HTTP jobs the headers are null.
    let headers = request.response_headers()?;
    let mut value: Vec<u8> = Vec::new();
    if !headers.is_redirect(Some(&mut value)) {
        return None;
    }
    let deps = Url::default();
    let mut insecure_scheme_was_upgraded = false;
    let mut location = request.url().resolve(&deps, value.as_slice());
    // A redirect to HTTP of a request with 'upgrade-insecure-requests' is
    // upgraded to HTTPS.
    if request.upgrade_if_insecure() && location.scheme_is(b"http") {
        insecure_scheme_was_upgraded = true;
        let mut replacements = url_s1::url_canon::Replacements::<u8>::default();
        replacements.set_scheme_str(b"https");
        location = location.replace_components(&deps, &replacements);
    }
    Some((
        location,
        headers.response_code(),
        insecure_scheme_was_upgraded,
    ))
}

/// State that the base job shares with the source stream chain. The raw read
/// path needs it, and it needs no reference to the job.
struct RawReadCore {
    request: Weak<RefCell<dyn URLRequest>>,
    hooks: Rc<RefCell<dyn URLRequestJobHooks>>,
    /// `raw_read_buffer_`: the buffer of the raw read in progress.
    raw_read_buffer: Option<Rc<dyn IOBuffer>>,
    /// `read_raw_callback_`: set while `ReadRawData` is pending.
    read_raw_callback: Option<CompletionOnceCallback>,
    /// `prefilter_bytes_read_`: the raw bytes read from the network.
    prefilter_bytes_read: i64,
    /// Whether the first stream of the chain has type `kNone`, which means
    /// there is no filter.
    filter_is_none: bool,
}

/// The source stream at the bottom of the chain. It reads raw data from the
/// job (`URLRequestJob::URLRequestJobSourceStream`).
struct RawReadSourceStream {
    core: Rc<RefCell<RawReadCore>>,
}

impl SourceStream for RawReadSourceStream {
    fn stream_type(&self) -> SourceStreamType {
        SourceStreamType::None
    }

    fn read(
        &mut self,
        dest_buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        read_raw_data_helper(&self.core, dest_buffer, buffer_size, callback)
    }

    fn description(&self) -> String {
        default_description()
    }

    fn may_have_more_bytes(&self) -> bool {
        true
    }
}

/// `URLRequestJob::ReadRawDataHelper`. It calls `ReadRawData`. If the read is
/// synchronous, it gathers the read stats. If it is pending, it keeps
/// `callback` for `read_raw_data_complete`.
fn read_raw_data_helper(
    core: &Rc<RefCell<RawReadCore>>,
    buf: Rc<dyn IOBuffer>,
    buf_size: i32,
    callback: CompletionOnceCallback,
) -> i32 {
    // Keep the buffer, so the read stats can see it.
    let hooks = {
        let mut state = core.borrow_mut();
        state.raw_read_buffer = Some(Rc::clone(&buf));
        Rc::clone(&state.hooks)
    };
    let result = hooks.borrow_mut().read_raw_data(buf, buf_size);
    if result != ERR_IO_PENDING {
        // A synchronous read, success or failure, is accounted for now.
        gather_raw_read_stats(core, result);
    } else {
        core.borrow_mut().read_raw_callback = Some(callback);
    }
    result
}

/// `URLRequestJob::GatherRawReadStats`. It logs the bytes read, and counts
/// them.
fn gather_raw_read_stats(core: &Rc<RefCell<RawReadCore>>, bytes_read: i32) {
    let (request, buffer, filter_is_none) = {
        let state = core.borrow();
        (
            state.request.upgrade(),
            state.raw_read_buffer.clone(),
            state.filter_is_none,
        )
    };
    if let Some(request) = request {
        if bytes_read > 0 {
            // If there is a filter, the bytes are logged after the filter. The
            // shared dictionary reads are logged by their own transaction.
            let did_use_shared_dictionary = request
                .borrow_mut()
                .response_info()
                .did_use_shared_dictionary;
            let capturing = request.borrow().net_log().is_capturing();
            if !filter_is_none && !did_use_shared_dictionary && capturing {
                if let Some(buffer) = &buffer {
                    let count = usize::try_from(bytes_read).unwrap_or(0);
                    request
                        .borrow()
                        .net_log()
                        .add_byte_transfer_event(URL_REQUEST_JOB_BYTES_READ, buffer.first(count));
                }
            }
            record_bytes_read(core, &request, bytes_read);
        }
    }
    core.borrow_mut().raw_read_buffer = None;
}

/// `URLRequestJob::RecordBytesRead`: adds the bytes to the prefilter count, and
/// notifies the network quality estimator.
fn record_bytes_read(
    core: &Rc<RefCell<RawReadCore>>,
    request: &Rc<RefCell<dyn URLRequest>>,
    bytes_read: i32,
) {
    let byte_count = i64::from(bytes_read);
    let prefilter = {
        let mut state = core.borrow_mut();
        state.prefilter_bytes_read += byte_count;
        state.prefilter_bytes_read
    };
    // The first raw read of the body signals that the headers were received.
    // Requests under simulated network conditions are excluded.
    let has_estimator = request.borrow().has_network_quality_estimator();
    let disabled = request.borrow().disables_network_quality_estimation();
    if has_estimator && !disabled {
        if prefilter == byte_count {
            request.borrow_mut().notify_headers_received();
        } else {
            request.borrow_mut().notify_bytes_read();
        }
    }
}

/// `URLRequestJob::ConvertResultToError`. A result that is 0 or more is OK,
/// with that count. A negative result is the error, with a count of 0.
pub fn convert_result_to_error(result: i32) -> (Error, i32) {
    if result >= 0 {
        (OK, result)
    } else {
        (result, 0)
    }
}

/// `URLRequestJob::ComputeReferrerForPolicy`: the referrer to send to
/// `destination`, for `policy`. `same_origin_out_for_metrics` gets whether the
/// referrer and the destination are the same origin, if it is given.
pub fn compute_referrer_for_policy<U: UrlFunctions>(
    deps: &U,
    policy: ReferrerPolicy,
    original_referrer: &GURL,
    destination: &GURL,
    same_origin_out_for_metrics: Option<&mut bool>,
) -> GURL {
    // Here and below, the numbered lines are from the "Determine request's
    // referrer" algorithm of the Referrer Policy spec.
    //
    // 4. Strip the referrer source for use as a referrer.
    let stripped_referrer = original_referrer.get_as_referrer(deps);

    // 5. The origin-only form is computed when it is needed.
    let mut should_strip_to_origin = false;

    // 6. A serialized referrer longer than 4096 is replaced by its origin.
    if stripped_referrer.spec().len() > 4096 {
        should_strip_to_origin = true;
    }

    let same_origin = is_same_origin_with(deps, original_referrer, destination);
    if let Some(out) = same_origin_out_for_metrics {
        *out = same_origin;
    }

    let secure_referrer_but_insecure_destination =
        original_referrer.scheme_is_cryptographic() && !destination.scheme_is_cryptographic();

    match policy {
        ReferrerPolicy::ClearOnTransitionFromSecureToInsecure => {
            if secure_referrer_but_insecure_destination {
                return GURL::default();
            }
            maybe_strip_to_origin(deps, stripped_referrer, should_strip_to_origin)
        }
        ReferrerPolicy::ReduceGranularityOnTransitionCrossOrigin => {
            if secure_referrer_but_insecure_destination {
                return GURL::default();
            }
            if !same_origin {
                should_strip_to_origin = true;
            }
            maybe_strip_to_origin(deps, stripped_referrer, should_strip_to_origin)
        }
        ReferrerPolicy::OriginOnlyOnTransitionCrossOrigin => {
            if !same_origin {
                should_strip_to_origin = true;
            }
            maybe_strip_to_origin(deps, stripped_referrer, should_strip_to_origin)
        }
        ReferrerPolicy::NeverClear => {
            maybe_strip_to_origin(deps, stripped_referrer, should_strip_to_origin)
        }
        ReferrerPolicy::Origin => {
            should_strip_to_origin = true;
            maybe_strip_to_origin(deps, stripped_referrer, should_strip_to_origin)
        }
        ReferrerPolicy::ClearOnTransitionCrossOrigin => {
            if !same_origin {
                return GURL::default();
            }
            maybe_strip_to_origin(deps, stripped_referrer, should_strip_to_origin)
        }
        ReferrerPolicy::OriginClearOnTransitionFromSecureToInsecure => {
            if secure_referrer_but_insecure_destination {
                return GURL::default();
            }
            should_strip_to_origin = true;
            maybe_strip_to_origin(deps, stripped_referrer, should_strip_to_origin)
        }
        ReferrerPolicy::NoReferrer => GURL::default(),
    }
}

/// `MaybeStripToOrigin`. If `should_strip_to_origin` is set, this returns the
/// origin of `url`, as a URL. The URL has already been stripped for use as a
/// referrer.
fn maybe_strip_to_origin<U: UrlFunctions>(
    deps: &U,
    url: GURL,
    should_strip_to_origin: bool,
) -> GURL {
    if !should_strip_to_origin {
        return url;
    }
    url.deprecated_get_origin_as_url(deps)
}

/// `TaskRunner(request_->priority())` of the C++ class: the task runner for a
/// request of the given priority. The caller decides which runner, including
/// the `kNetTaskSchedulerURLRequestJob` feature check.
pub type TaskRunnerForPriority = Rc<dyn Fn(RequestPriority) -> Rc<dyn SequencedTaskRunner>>;

/// `URLRequestJob::NotifyDone` body. It reports an error to the request, if
/// the request failed: a read completed with -1 after the response started, or
/// the response started with the error. The posted task of `OnDone` calls it
/// (`URLRequestJob::NotifyDone`).
fn notify_done_on_request(
    request: &Weak<RefCell<dyn URLRequest>>,
    has_handled_response: &Cell<bool>,
) {
    let Some(request) = request.upgrade() else {
        return;
    };
    if request.borrow().failed() {
        // The error is reported differently, depending on whether
        // OnResponseStarted was called.
        if has_handled_response.get() {
            // An error is a read that completed with -1.
            request.borrow_mut().notify_read_completed(-1);
        } else {
            has_handled_response.set(true);
            // The status already has the error, so its value is not used.
            let status = request.borrow().status();
            request.borrow_mut().notify_response_started(status);
        }
    }
}

/// `net::URLRequestJob`: the state of a job, with the logic that does not
/// change between subclasses.
pub struct URLRequestJob {
    /// The request that owns this job, as the C++ `request_` raw pointer.
    request: Weak<RefCell<dyn URLRequest>>,
    /// The virtual methods, implemented by the subclass.
    hooks: Rc<RefCell<dyn URLRequestJobHooks>>,
    /// State shared with the bottom of the source stream chain.
    core: Rc<RefCell<RawReadCore>>,
    /// `done_`: the job has called `NotifyDone`.
    done: bool,
    /// `postfilter_bytes_read_`: the bytes after the filters.
    postfilter_bytes_read: i64,
    /// `source_stream_`: the first stream of the chain.
    source_stream: Option<Box<dyn SourceStream>>,
    /// `pending_read_buffer_`: the buffer of the `Read` in progress.
    pending_read_buffer: Option<Rc<dyn IOBuffer>>,
    /// `has_handled_response_`. Shared with the posted `NotifyDone` task.
    has_handled_response: Rc<Cell<bool>>,
    /// `expected_content_size_`. -1 when unknown.
    expected_content_size: i64,
    /// The result of the callback given to the chain by `Read`. The callback
    /// stores (generation, result) here, and the job acts on it after the chain
    /// returns. The generation is the one of the `Read` that made the callback.
    read_result: Rc<RefCell<Option<(u64, i32)>>>,
    /// Counts the times that the weak pointers were invalidated, as the C++
    /// `weak_factory_` does. Callbacks from an older generation do nothing.
    weak_generation: Rc<Cell<u64>>,
    /// `TaskRunner(request_->priority())`: the task runner for a request of a
    /// given priority. The caller chooses it, including the feature check.
    task_runner_for_priority: TaskRunnerForPriority,
}

impl Drop for URLRequestJob {
    /// The weak pointer factory of the C++ class is destroyed with the job, so
    /// a posted `NotifyDone` that is still queued does nothing.
    fn drop(&mut self) {
        self.invalidate_weak_ptrs();
    }
}

impl URLRequestJob {
    /// `URLRequestJob(URLRequest* request)`. The C++ class has no other state
    /// to set up here.
    pub fn new(
        request: Weak<RefCell<dyn URLRequest>>,
        hooks: Rc<RefCell<dyn URLRequestJobHooks>>,
        task_runner_for_priority: TaskRunnerForPriority,
    ) -> Self {
        let core = Rc::new(RefCell::new(RawReadCore {
            request: request.clone(),
            hooks: Rc::clone(&hooks),
            raw_read_buffer: None,
            read_raw_callback: None,
            prefilter_bytes_read: 0,
            filter_is_none: false,
        }));
        URLRequestJob {
            request,
            hooks,
            core,
            done: false,
            postfilter_bytes_read: 0,
            source_stream: None,
            pending_read_buffer: None,
            has_handled_response: Rc::new(Cell::new(false)),
            expected_content_size: -1,
            read_result: Rc::new(RefCell::new(None)),
            weak_generation: Rc::new(Cell::new(0)),
            task_runner_for_priority,
        }
    }

    /// `request()`: the request, if it still exists.
    pub fn request(&self) -> Option<Rc<RefCell<dyn URLRequest>>> {
        self.request.upgrade()
    }

    /// The virtual methods of this job, to call from the subclass or from the
    /// request.
    pub fn hooks(&self) -> Rc<RefCell<dyn URLRequestJobHooks>> {
        Rc::clone(&self.hooks)
    }

    /// `Kill()`. It invalidates the weak pointers, so that the pending callbacks
    /// do nothing. Then it notifies the request that the job was canceled.
    pub fn kill(&mut self) {
        self.invalidate_weak_ptrs();
        self.notify_canceled();
    }

    /// `Read(IOBuffer* buf, int buf_size)`: reads post-filtered data. It returns
    /// the count, 0 at EOF, `ERR_IO_PENDING`, or an error.
    pub fn read(&mut self, buf: Rc<dyn IOBuffer>, buf_size: i32) -> i32 {
        let Some(request) = self.request.upgrade() else {
            return ERR_ABORTED;
        };
        self.pending_read_buffer = Some(Rc::clone(&buf));
        let generation = self.weak_generation.get();
        let slot = Rc::clone(&self.read_result);
        let callback: CompletionOnceCallback = Box::new(move |result| {
            *slot.borrow_mut() = Some((generation, result));
        });
        let Some(mut stream) = self.source_stream.take() else {
            // The C++ code dereferences a null stream here, and crashes.
            self.pending_read_buffer = None;
            return ERR_UNEXPECTED;
        };
        let result = stream.read(buf, buf_size, callback);
        self.source_stream = Some(stream);
        if result == ERR_IO_PENDING {
            return ERR_IO_PENDING;
        }
        self.source_stream_read_complete(&request, true, result);
        result
    }

    /// `is_done()`: the job has called `NotifyDone`.
    pub fn is_done(&self) -> bool {
        self.done
    }

    /// `expected_content_size()`.
    pub fn expected_content_size(&self) -> i64 {
        self.expected_content_size
    }

    /// `set_expected_content_size()`.
    pub fn set_expected_content_size(&mut self, size: i64) {
        self.expected_content_size = size;
    }

    /// `has_response_started()`: the response was processed.
    pub fn has_response_started(&self) -> bool {
        self.has_handled_response.get()
    }

    /// `prefilter_bytes_read()`: the raw bytes read, before the filters.
    pub fn prefilter_bytes_read(&self) -> i64 {
        self.core.borrow().prefilter_bytes_read
    }

    /// `postfilter_bytes_read()`: the bytes read after the filters.
    pub fn postfilter_bytes_read(&self) -> i64 {
        self.postfilter_bytes_read
    }

    /// `ComputeReferrerForPolicy`. See the free function of the same name.
    pub fn compute_referrer_for_policy<U: UrlFunctions>(
        deps: &U,
        policy: ReferrerPolicy,
        original_referrer: &GURL,
        destination: &GURL,
        same_origin_out_for_metrics: Option<&mut bool>,
    ) -> GURL {
        compute_referrer_for_policy(
            deps,
            policy,
            original_referrer,
            destination,
            same_origin_out_for_metrics,
        )
    }

    /// `NotifyCertificateRequested`.
    pub fn notify_certificate_requested(&self, cert_request_info: &SSLCertRequestInfo) {
        if let Some(request) = self.request.upgrade() {
            request
                .borrow_mut()
                .notify_certificate_requested(cert_request_info);
        }
    }

    /// `NotifyPlatformLocalNetworkAccessPermissionRequired`.
    pub fn notify_platform_local_network_access_permission_required(&self) {
        if let Some(request) = self.request.upgrade() {
            request
                .borrow_mut()
                .notify_platform_local_network_access_permission_required();
        }
    }

    /// `NotifySSLCertificateError`.
    pub fn notify_ssl_certificate_error(&self, net_error: Error, ssl_info: &SSLInfo, fatal: bool) {
        if let Some(request) = self.request.upgrade() {
            request
                .borrow_mut()
                .notify_ssl_certificate_error(net_error, ssl_info, fatal);
        }
    }

    /// `CanSetCookie`.
    pub fn can_set_cookie(
        &self,
        cookie: &CanonicalCookie,
        options: &mut CookieOptions,
        inclusion_status: &mut CookieInclusionStatus,
    ) -> bool {
        match self.request.upgrade() {
            Some(request) => request
                .borrow()
                .can_set_cookie(cookie, options, inclusion_status),
            None => false,
        }
    }

    /// `SetProxyChain`: sets the proxy chain of the request.
    pub fn set_proxy_chain(&self, proxy_chain: ProxyChain) {
        if let Some(request) = self.request.upgrade() {
            request.borrow_mut().set_proxy_chain(proxy_chain);
        }
    }

    /// `OnCallToDelegate`.
    pub fn on_call_to_delegate(&self, event_type: NetLogEventType) {
        if let Some(request) = self.request.upgrade() {
            request.borrow_mut().on_call_to_delegate(event_type);
        }
    }

    /// `OnCallToDelegateComplete`.
    pub fn on_call_to_delegate_complete(&self) {
        if let Some(request) = self.request.upgrade() {
            request.borrow_mut().on_call_to_delegate_complete();
        }
    }

    /// `NotifyHeadersComplete`: the headers were received. It fills in the
    /// response information, and then follows an auth challenge, a storage
    /// access retry, a redirect, or finishes with the final headers.
    ///
    /// `deps` supplies the URL functions and the referrer of a redirect.
    ///
    /// # Panics
    ///
    /// Panics if the response is a redirect and also needs auth, as the C++
    /// `CHECK` does.
    pub fn notify_headers_complete<D: RedirectInfoDeps>(&mut self, deps: &D) {
        let Some(request) = self.request.upgrade() else {
            return;
        };
        if self.has_handled_response.get() {
            return;
        }
        let hooks = Rc::clone(&self.hooks);

        // The times default to now. The subclass may replace them.
        let now = request.borrow().now();
        {
            let mut req = request.borrow_mut();
            let info = req.response_info();
            info.response_time = now;
            info.original_response_time = now;
        }
        {
            let mut req = request.borrow_mut();
            hooks.borrow_mut().get_response_info(req.response_info());
        }
        request.borrow_mut().on_headers_complete();

        if hooks.borrow().needs_auth() {
            let redirect = hooks.borrow().is_redirect_response(&*request.borrow());
            assert!(redirect.is_none(), "a redirect does not need auth");
            let auth_info = hooks.borrow_mut().get_auth_challenge_info();
            // The server may send a 401 without a challenge. Then there is none.
            if let Some(auth_info) = auth_info {
                request.borrow_mut().notify_auth_required(auth_info);
                // Wait for SetAuth or CancelAuth.
                return;
            }
        }

        let needs_retry = hooks.borrow().needs_retry_with_storage_access();
        if needs_retry {
            hooks.borrow_mut().done_reading_retry_response();
            request.borrow_mut().retry_with_storage_access();
            return;
        }

        let redirect = hooks.borrow().is_redirect_response(&*request.borrow());
        if let Some((new_location, http_status_code, insecure_scheme_was_upgraded)) = redirect {
            // The C++ code CHECKs here that auth is not needed. The assertion
            // above already covers it.

            // The body of a redirect is not read. The transaction must not
            // treat that as an error.
            hooks.borrow_mut().done_reading_redirect_response();

            // An invalid redirect target fails early. The delegate can then
            // assume that the next OnResponseStarted is for the new URL.
            let check = self.can_follow_redirect(&request, &new_location);
            if check != OK {
                self.on_done(check, true);
                return;
            }

            let referrer_policy_header = {
                let req = request.borrow();
                get_referrer_policy_header(req.response_headers())
            };
            let copy_fragment = hooks.borrow().copy_fragment_on_redirect(&new_location);
            let redirect_info = {
                let req = request.borrow();
                let redirect_request = RedirectRequest {
                    original_method: req.method(),
                    original_url: req.url(),
                    original_site_for_cookies: req.site_for_cookies(),
                    original_first_party_url_policy: req.first_party_url_policy(),
                    original_referrer_policy: req.referrer_policy(),
                    original_referrer: req.referrer(),
                    original_initiator: req.initiator(),
                    http_status_code,
                    new_location: &new_location,
                    referrer_policy_header: referrer_policy_header.as_deref(),
                    insecure_scheme_was_upgraded,
                    copy_fragment,
                    is_signed_exchange_fallback_redirect: false,
                };
                compute_redirect_info(deps, &redirect_request)
            };
            request.borrow_mut().received_redirect(redirect_info);
            // This job may be destroyed here.
            return;
        }

        self.notify_final_headers_received();
    }

    /// `NotifyFinalHeadersReceived`: the final headers are known. It sets up the
    /// filter chain, and tells the request that the response started.
    pub fn notify_final_headers_received(&mut self) {
        let Some(request) = self.request.upgrade() else {
            return;
        };
        if self.has_handled_response.get() {
            return;
        }

        // The status is set to OK here, because CancelAuth posts this method
        // directly, which bypasses the update in NotifyHeadersComplete.
        if request.borrow().status() == ERR_IO_PENDING {
            request.borrow_mut().set_status(OK);
        }
        self.has_handled_response.set(true);

        if request.borrow().status() == OK {
            // The C++ code DCHECKs that there is no stream yet.
            let hooks = Rc::clone(&self.hooks);
            let setup = hooks.borrow_mut().set_up_source_stream();
            let stream: Option<Box<dyn SourceStream>> = match setup {
                None => Some(Box::new(RawReadSourceStream {
                    core: Rc::clone(&self.core),
                })),
                Some(stream) => stream,
            };
            let Some(stream) = stream else {
                request
                    .borrow_mut()
                    .notify_response_started(ERR_CONTENT_DECODING_INIT_FAILED);
                // This job may be destroyed here.
                return;
            };
            let filter_is_none = stream.stream_type() == SourceStreamType::None;
            self.core.borrow_mut().filter_is_none = filter_is_none;
            if filter_is_none {
                // Without a filter, and with headers, the expected size comes
                // from Content-Length, unless the subclass set it. There is no
                // Content-Length, the size stays -1.
                let has_headers = request.borrow().response_headers().is_some();
                if self.expected_content_size == -1 && has_headers {
                    let content_length = request
                        .borrow()
                        .response_headers()
                        .and_then(HttpResponseHeaders::get_content_length);
                    self.expected_content_size = content_length
                        .and_then(|length| i64::try_from(length).ok())
                        .unwrap_or(-1);
                }
            } else {
                let description = stream.description();
                request.borrow().net_log().add_event_with_string_params(
                    URL_REQUEST_FILTERS_SET,
                    "filters",
                    &description,
                );
            }
            self.source_stream = Some(stream);
        }

        request.borrow_mut().notify_response_started(OK);
        // This job may be destroyed here.
    }

    /// `ReadRawDataComplete`: a pending `ReadRawData` completed with `result`,
    /// a count of bytes, or an error.
    pub fn read_raw_data_complete(&mut self, result: i32) {
        let Some(request) = self.request.upgrade() else {
            return;
        };
        // The headers are complete before the reads complete.
        gather_raw_read_stats(&self.core, result);

        // Notify the source stream.
        let callback = self.core.borrow_mut().read_raw_callback.take();
        if let Some(callback) = callback {
            callback(result);
        }
        // The callback of the chain may have completed the read of this job.
        // The job acts on that now, after the chain has returned.
        let completed = self.read_result.borrow_mut().take();
        if let Some((generation, value)) = completed {
            if generation == self.weak_generation.get() {
                self.source_stream_read_complete(&request, false, value);
            }
        }
        // This job may be destroyed here.
    }

    /// `NotifyStartError`: starting the job failed with `net_error`. It must not
    /// be called from `Start`.
    pub fn notify_start_error(&mut self, net_error: Error) {
        let Some(request) = self.request.upgrade() else {
            return;
        };
        // The C++ code DCHECKs that the response was not handled yet.
        self.has_handled_response.set(true);
        // The response info may hold information even on an error.
        let hooks = Rc::clone(&self.hooks);
        {
            let mut req = request.borrow_mut();
            hooks.borrow_mut().get_response_info(req.response_info());
        }
        request.borrow_mut().notify_response_started(net_error);
        // This job may have been deleted here.
    }

    /// `NotifyCanceled`: the cancel completes with `ERR_ABORTED`, unless the
    /// job is done.
    fn notify_canceled(&mut self) {
        if !self.done {
            self.on_done(ERR_ABORTED, true);
        }
    }

    /// `OnDone`: marks the job as done, with `net_error`. If `notify_done`, the
    /// `NotifyDone` is posted to the task runner.
    fn on_done(&mut self, net_error: Error, notify_done: bool) {
        // The C++ code DCHECKs that the job is done once.
        if self.done {
            return;
        }
        self.done = true;

        let Some(request) = self.request.upgrade() else {
            return;
        };
        request.borrow_mut().set_is_pending(false);

        // Once there is an error, the status is not set back to success.
        if !request.borrow().failed() {
            if net_error != OK && net_error != ERR_ABORTED {
                request
                    .borrow()
                    .net_log()
                    .add_event_with_net_error_code(FAILED, net_error);
            }
            request.borrow_mut().set_status(net_error);
        }

        if notify_done {
            // The notification is posted, so that it does not re-enter the
            // request's delegate when the job finishes synchronously. The
            // posted task holds the generation of the weak pointers, so a
            // `Kill` before it runs cancels it, as the C++ weak pointer does.
            let priority = request.borrow().priority();
            let runner = (self.task_runner_for_priority)(priority);
            let generation = self.weak_generation.get();
            let live = Rc::clone(&self.weak_generation);
            let weak_request = self.request.clone();
            let has_handled = Rc::clone(&self.has_handled_response);
            runner.post_task(Box::new(move || {
                if live.get() == generation {
                    notify_done_on_request(&weak_request, &has_handled);
                }
            }));
        }
    }

    /// `NotifyConnected(info, callback)`: passes the transport information to
    /// the request, which returns the result of the delegate.
    pub fn notify_connected(&self, info: &TransportInfo, callback: CompletionOnceCallback) -> i32 {
        match self.request.upgrade() {
            Some(request) => request.borrow_mut().notify_connected(info, callback),
            None => ERR_ABORTED,
        }
    }

    /// `SourceStreamReadComplete(bool synchronous, int result)`. It runs when a
    /// read through the chain completes. A synchronous read is completed by the
    /// caller of `Read`. An asynchronous one notifies the request.
    fn source_stream_read_complete(
        &mut self,
        request: &Rc<RefCell<dyn URLRequest>>,
        synchronous: bool,
        result: i32,
    ) {
        if result > 0 {
            let capturing = request.borrow().net_log().is_capturing();
            if capturing {
                if let Some(buffer) = &self.pending_read_buffer {
                    let count = usize::try_from(result).unwrap_or(0);
                    request.borrow().net_log().add_byte_transfer_event(
                        URL_REQUEST_JOB_FILTERED_BYTES_READ,
                        buffer.first(count),
                    );
                }
            }
        }
        self.pending_read_buffer = None;

        if result < 0 {
            self.on_done(result, !synchronous);
            return;
        }
        if result > 0 {
            self.postfilter_bytes_read += i64::from(result);
        } else {
            // EOF. The C++ code DCHECKs that the result is 0.
            let hooks = Rc::clone(&self.hooks);
            hooks.borrow_mut().done_reading();
            // In the synchronous case the caller notifies the request. In the
            // asynchronous case the notification below does it.
            self.on_done(OK, false);
        }

        if !synchronous {
            request.borrow_mut().notify_read_completed(result);
        }
    }

    /// `CanFollowRedirect`: OK if `new_url` is a valid redirect target, else an
    /// error.
    fn can_follow_redirect(&self, request: &Rc<RefCell<dyn URLRequest>>, new_url: &GURL) -> Error {
        if request.borrow().redirect_limit() <= 0 {
            return ERR_TOO_MANY_REDIRECTS;
        }
        if !new_url.is_valid() {
            return ERR_INVALID_REDIRECT;
        }
        if !self.hooks.borrow().is_safe_redirect(new_url) {
            return ERR_UNSAFE_REDIRECT;
        }
        OK
    }

    /// `InvalidateWeakPtrs`: the callbacks that were made before this call do
    /// nothing.
    fn invalidate_weak_ptrs(&mut self) {
        self.weak_generation.set(self.weak_generation.get() + 1);
    }
}

#[cfg(test)]
#[path = "url_request_job_tests.rs"]
mod job_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use url_parse_s1::gurl;

    /// `URLRequestJob::ComputeReferrerForPolicy` with the default URL functions.
    fn referrer(policy: ReferrerPolicy, original: &GURL, destination: &GURL) -> GURL {
        compute_referrer_for_policy(&Url::default(), policy, original, destination, None)
    }

    #[test]
    fn compute_referrer_sets_same_origin_for_metrics_on_same_origin() {
        let mut same_origin = false;
        compute_referrer_for_policy(
            &Url::default(),
            ReferrerPolicy::ClearOnTransitionFromSecureToInsecure,
            &gurl("http://google.com"),
            &gurl("http://google.com"),
            Some(&mut same_origin),
        );
        assert!(same_origin);
    }

    #[test]
    fn compute_referrer_sets_same_origin_for_metrics_on_cross_origin() {
        let mut same_origin = true;
        compute_referrer_for_policy(
            &Url::default(),
            ReferrerPolicy::ClearOnTransitionFromSecureToInsecure,
            &gurl("http://google.com"),
            &gurl("http://boggle.com"),
            Some(&mut same_origin),
        );
        assert!(!same_origin);
    }

    #[test]
    fn compute_referrer_accepts_null_output_for_metrics() {
        // Shouldn't segfault: the C++ test passes nullptr.
        compute_referrer_for_policy(
            &Url::default(),
            ReferrerPolicy::ClearOnTransitionFromSecureToInsecure,
            &GURL::default(),
            &GURL::default(),
            None,
        );
    }

    #[test]
    fn compute_referrer_filesystem_destination() {
        assert_eq!(
            referrer(
                ReferrerPolicy::NeverClear,
                &gurl("https://referrer.example"),
                &gurl("filesystem:https://destination.example"),
            ),
            gurl("https://referrer.example")
        );
    }

    #[test]
    fn compute_referrer_truncates_long_referrer() {
        let mut original_spec = String::from("https://referrer.example/");
        original_spec.extend(std::iter::repeat_n('a', 4097 - original_spec.len()));
        let original = gurl(&original_spec);
        assert_eq!(
            referrer(
                ReferrerPolicy::NeverClear,
                &original,
                &gurl("https://google.com")
            ),
            gurl("https://referrer.example/")
        );
    }

    #[test]
    fn compute_referrer_does_not_truncate_short_referrer() {
        let mut original_spec = String::from("https://referrer.example/");
        original_spec.extend(std::iter::repeat_n('a', 4096 - original_spec.len()));
        let original = gurl(&original_spec);
        assert_eq!(
            referrer(
                ReferrerPolicy::NeverClear,
                &original,
                &gurl("https://google.com")
            ),
            original
        );
    }

    #[test]
    fn compute_referrer_does_not_truncate_even_shorter_referrer() {
        let mut original_spec = String::from("https://referrer.example/");
        original_spec.extend(std::iter::repeat_n('a', 4095 - original_spec.len()));
        let original = gurl(&original_spec);
        assert_eq!(
            referrer(
                ReferrerPolicy::NeverClear,
                &original,
                &gurl("https://google.com")
            ),
            original
        );
    }

    #[test]
    fn compute_referrer_does_not_truncate_referrer_with_long_ref() {
        // The length check comes after the ref is stripped, so a short URL with
        // a very long ref is not stripped to an origin.
        let long_ref = format!("https://referrer.example/path#{}", "a".repeat(5000));
        assert_eq!(
            referrer(
                ReferrerPolicy::NeverClear,
                &gurl(&long_ref),
                &gurl("https://google.com")
            ),
            gurl("https://referrer.example/path")
        );
    }

    #[test]
    fn compute_referrer_invalid_scheme_referrer() {
        let original = gurl("about:blank");
        assert!(!url_s2::url_util::is_referrer_scheme(Some(
            original.scheme()
        )));
        assert_eq!(
            referrer(
                ReferrerPolicy::NeverClear,
                &original,
                &gurl("https://google.com")
            ),
            GURL::default()
        );
        assert_eq!(
            referrer(
                ReferrerPolicy::Origin,
                &original,
                &gurl("https://google.com")
            ),
            GURL::default()
        );
    }
}
