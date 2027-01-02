// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/stream_transport/internal/upstream_message_client/upstream_message_client.{h,cc}`.
//!
//! The client sends upstream actuator messages to the server as authenticated
//! HTTPS POST requests. Each request waits for an access token of the primary
//! account, sends the body, and reports the HTTP status code, or -1, to its
//! callback. A 401 response removes the token from the cache and retries once
//! with a fresh token, if the primary account is still the same.
//!
//! Each pending request is owned by the client until its callback runs. The
//! token fetcher and the URL loader reach the client through a `Weak`
//! reference, so a request that is still in flight when the client is dropped
//! or cancelled never runs its callback, as in C++.
//!
//! Differences from the C++: the task queue, the histograms, the clock, the
//! feature values, the browser version, the request id generator and the
//! endpoint trust check are passed in, in place of the process globals.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use chromium_base::feature::FeatureList;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeDelta};
use chromium_mojom::services::network::public::mojom::fetch_api::{CredentialsMode, RedirectMode};
use components_page_content_annotations_s1::stream_transport_common::PayloadType;
use components_page_content_annotations_s1::stream_transport_features::{
    BROWSER_ACTUATOR_UPSTREAM_TIMEOUT, MAX_PENDING_UPSTREAM_REQUESTS,
};
use components_page_content_annotations_s1::stream_transport_metrics_utils::UpstreamRequestLog;
use components_signin_s1::access_token_info::AccessTokenInfo;
use components_signin_s1::consent_level::ConsentLevel;
use components_signin_s1::oauth_consumer_id::OAuthConsumerId;
use components_signin_s5::access_token_fetcher::TokenCallback;
use components_signin_s6::primary_account_access_token_fetcher::{
    Mode as AccessTokenFetchMode, PrimaryAccountAccessTokenFetcher,
};
use google_apis_gaia_s1::core_account_id::CoreAccountId;
use google_apis_gaia_s1::google_service_auth_error::{GoogleServiceAuthError, State};
use net_base_s2::net_error_list::OK as NET_OK;
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;
use services_network_s6::resource_request::ResourceRequest;
use url_s2::gurl::GURL;

use crate::browser_actuator_messages::{
    ActuatorUpstreamMessage, ActuatorUpstreamTypedPayload, AnyProto, BrowserActuatorCapabilities,
    MessageLite, SendSessionMessageRequest, ACTUATOR_UPSTREAM_PAYLOAD_TYPE_ACTUATION,
    ACTUATOR_UPSTREAM_PAYLOAD_TYPE_CONTROL_COMMAND,
    ACTUATOR_UPSTREAM_PAYLOAD_TYPE_EXPERIMENTAL_TRIGGERING, ACTUATOR_UPSTREAM_PAYLOAD_TYPE_PROBE,
    ACTUATOR_UPSTREAM_PAYLOAD_TYPE_TASK_INGRESS,
};
use crate::identity::IdentityManagerForStream;
use crate::url_loader::{UploadRequest, UploadResult, UpstreamUrlLoaderFactory};

/// `UpstreamMessageClient::SendCompleteCallback`: called once, with the HTTP
/// status code (e.g. 200, 204, 409), or -1 if the request was rejected before
/// it was sent or no HTTP response was received.
pub type SendCompleteCallback = Box<dyn FnOnce(i32)>;

/// The `version_info` values that the envelope carries in its capabilities.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrowserVersion {
    /// `version_info::GetMajorVersionNumberAsInt()`.
    pub major_version_number: i64,
    /// `version_info::GetVersionNumber()`.
    pub version_number: String,
}

/// Everything that the client takes from the process, passed in by the caller.
pub struct UpstreamMessageClientDeps<I: IdentityManagerForStream> {
    /// The URL loader factory. Without one, every request is rejected.
    pub url_loader_factory: Option<Rc<dyn UpstreamUrlLoaderFactory>>,
    /// The identity manager of the profile.
    pub identity_manager: Rc<I>,
    /// Where the messages are posted to.
    pub endpoint: GURL,
    /// The traffic annotation of the requests.
    pub traffic_annotation: NetworkTrafficAnnotationTag,
    /// Posts the callbacks of rejected requests, as the current sequenced task
    /// runner does in C++.
    pub task_queue: Rc<TaskQueue>,
    /// The histograms that the request logs record on.
    pub histograms: Histograms,
    /// The clock of the latency histograms and of the token fetcher.
    pub clock: Rc<dyn Clock>,
    /// The features. Their parameters are read for each request.
    pub features: FeatureList,
    /// The Chrome version that the capabilities carry.
    pub version: BrowserVersion,
    /// Makes the request ids, in place of `base::Uuid::GenerateRandomV4()`.
    /// Each call returns a new id, in lowercase.
    pub request_id_generator: Box<dyn FnMut() -> String>,
    /// Whether the endpoint is trustworthy, as `net::IsUrlPotentiallyTrustworthy()`.
    pub endpoint_is_trustworthy: Box<dyn Fn(&GURL) -> bool>,
}

/// The state of one request between its start and its callback.
struct PendingRequest<I: IdentityManagerForStream> {
    serialized_request: Vec<u8>,
    metrics_log: Option<UpstreamRequestLog>,
    callback: Option<SendCompleteCallback>,
    access_token_account_id: CoreAccountId,
    access_token: String,
    retried_auth_failure: bool,
    token_fetcher: Option<PrimaryAccountAccessTokenFetcher<I>>,
}

/// The metrics of a request that is sent for the first time.
struct RequestMetrics {
    log: UpstreamRequestLog,
    payload_size_bytes: usize,
}

struct Inner<I: IdentityManagerForStream> {
    url_loader_factory: Option<Rc<dyn UpstreamUrlLoaderFactory>>,
    identity_manager: Rc<I>,
    endpoint: GURL,
    traffic_annotation: NetworkTrafficAnnotationTag,
    task_queue: Rc<TaskQueue>,
    histograms: Histograms,
    clock: Rc<dyn Clock>,
    features: FeatureList,
    version: BrowserVersion,
    request_id_generator: Box<dyn FnMut() -> String>,
    endpoint_is_trustworthy: Box<dyn Fn(&GURL) -> bool>,
    pending_requests: BTreeMap<u64, PendingRequest<I>>,
    next_request_key: u64,
}

/// `UpstreamMessageClient`. Not `Send`: it belongs to one thread, as its
/// sequence checker requires in C++.
pub struct UpstreamMessageClient<I: IdentityManagerForStream> {
    state: Rc<RefCell<Inner<I>>>,
}

impl<I: IdentityManagerForStream> UpstreamMessageClient<I> {
    /// The constructor. The identity manager is required in C++ (`CHECK`),
    /// and the type of `deps` makes it present here.
    pub fn new(deps: UpstreamMessageClientDeps<I>) -> Self {
        Self {
            state: Rc::new(RefCell::new(Inner {
                url_loader_factory: deps.url_loader_factory,
                identity_manager: deps.identity_manager,
                endpoint: deps.endpoint,
                traffic_annotation: deps.traffic_annotation,
                task_queue: deps.task_queue,
                histograms: deps.histograms,
                clock: deps.clock,
                features: deps.features,
                version: deps.version,
                request_id_generator: deps.request_id_generator,
                endpoint_is_trustworthy: deps.endpoint_is_trustworthy,
                pending_requests: BTreeMap::new(),
                next_request_key: 0,
            })),
        }
    }

    /// `SendUpstreamMessage()`. Assembles the envelope for `message`, starts
    /// the request, and returns the envelope, even if the request is rejected.
    ///
    /// # Panics
    ///
    /// Panics for [`PayloadType::Unspecified`], as the C++ `CHECK` does.
    pub fn send_upstream_message(
        &self,
        session_id: &str,
        client_sequence_number: i64,
        responding_to_sequence_number: Option<i64>,
        payload_type: PayloadType,
        message: &dyn MessageLite,
        callback: SendCompleteCallback,
    ) -> ActuatorUpstreamMessage {
        let proto_payload_type = to_proto_payload_type(payload_type);

        let capabilities = {
            let inner = self.state.borrow();
            BrowserActuatorCapabilities {
                chrome_major_version_number: inner.version.major_version_number,
                supported_features: Vec::new(),
                chrome_version: inner.version.version_number.clone(),
            }
        };
        let upstream_message = ActuatorUpstreamMessage {
            session_id: session_id.to_owned(),
            client_sequence_number,
            responding_to_sequence_number,
            capabilities: Some(capabilities),
            typed_payloads: vec![ActuatorUpstreamTypedPayload {
                proto_payload: Some(AnyProto {
                    type_url: format!("type.googleapis.com/{}", message.type_name()),
                    value: message.serialize_as_string(),
                }),
                payload_type: proto_payload_type,
            }],
            resend_attempt: 0,
        };

        let (histograms, clock) = {
            let inner = self.state.borrow();
            (inner.histograms.clone(), Rc::clone(&inner.clock))
        };
        let metrics = RequestMetrics {
            log: UpstreamRequestLog::new(histograms, clock, payload_type),
            payload_size_bytes: message.byte_size_long(),
        };
        enqueue_request(&self.state, &upstream_message, Some(metrics), callback);
        upstream_message
    }

    /// `ResendUpstreamMessage()`. Sends a prebuilt envelope with a new request
    /// id. The envelope keeps its capabilities and its resend attempt.
    pub fn resend_upstream_message(
        &self,
        envelope: &ActuatorUpstreamMessage,
        callback: SendCompleteCallback,
    ) {
        enqueue_request(&self.state, envelope, None, callback);
    }

    /// `CancelPendingRequests()`. Drops the pending requests without running
    /// their callbacks.
    pub fn cancel_pending_requests(&self) {
        let pending = {
            let mut inner = self.state.borrow_mut();
            std::mem::take(&mut inner.pending_requests)
        };
        // The fetchers and the loaders are dropped outside the borrow.
        drop(pending);
    }

    /// `GetPendingRequestsCountForTesting()`.
    pub fn pending_requests_count_for_testing(&self) -> usize {
        self.state.borrow().pending_requests.len()
    }
}

/// `ToProtoPayloadType()`.
///
/// # Panics
///
/// Panics for [`PayloadType::Unspecified`].
fn to_proto_payload_type(payload_type: PayloadType) -> i32 {
    match payload_type {
        PayloadType::Unspecified => panic!("UpstreamMessageClient: unspecified payload type"),
        PayloadType::Control => ACTUATOR_UPSTREAM_PAYLOAD_TYPE_CONTROL_COMMAND,
        PayloadType::ExperimentalTriggering => {
            ACTUATOR_UPSTREAM_PAYLOAD_TYPE_EXPERIMENTAL_TRIGGERING
        }
        PayloadType::Actuation => ACTUATOR_UPSTREAM_PAYLOAD_TYPE_ACTUATION,
        PayloadType::TaskIngress => ACTUATOR_UPSTREAM_PAYLOAD_TYPE_TASK_INGRESS,
        PayloadType::Probe => ACTUATOR_UPSTREAM_PAYLOAD_TYPE_PROBE,
    }
}

/// `EnqueueRequest()`. A request that is rejected is answered with -1 in a
/// posted task. An accepted one is stored, and its token is requested.
fn enqueue_request<I: IdentityManagerForStream>(
    state: &Rc<RefCell<Inner<I>>>,
    upstream_message: &ActuatorUpstreamMessage,
    metrics: Option<RequestMetrics>,
    callback: SendCompleteCallback,
) {
    let mut guard = state.borrow_mut();
    let inner = &mut *guard;
    let max_pending_requests =
        usize::try_from(MAX_PENDING_UPSTREAM_REQUESTS.get(&inner.features).max(1))
            .unwrap_or(usize::MAX);
    let rejected = inner.url_loader_factory.is_none()
        || !inner.endpoint.is_valid()
        || !(inner.endpoint_is_trustworthy)(&inner.endpoint)
        || inner.pending_requests.len() >= max_pending_requests
        || !inner
            .identity_manager
            .has_primary_account(ConsentLevel::Signin);
    if rejected {
        let task_queue = Rc::clone(&inner.task_queue);
        drop(guard);
        task_queue.post(move || callback(-1));
        return;
    }

    let request = SendSessionMessageRequest {
        request_id: (inner.request_id_generator)(),
        actuator_upstream_message: Some(upstream_message.clone()),
    };
    let serialized_request = request.serialize();
    let metrics_log = metrics.map(|metrics| {
        metrics.log.record_payload_size(metrics.payload_size_bytes);
        metrics.log
    });

    let key = inner.next_request_key;
    inner.next_request_key += 1;
    inner.pending_requests.insert(
        key,
        PendingRequest {
            serialized_request,
            metrics_log,
            callback: Some(callback),
            access_token_account_id: CoreAccountId::default(),
            access_token: String::new(),
            retried_auth_failure: false,
            token_fetcher: None,
        },
    );
    drop(guard);
    start_access_token_fetch(state, key);
}

/// `StartAccessTokenFetch()`: asks for a token of the primary account, once it
/// is available.
fn start_access_token_fetch<I: IdentityManagerForStream>(state: &Rc<RefCell<Inner<I>>>, key: u64) {
    let (identity_manager, clock) = {
        let mut guard = state.borrow_mut();
        let inner = &mut *guard;
        let account_id = inner
            .identity_manager
            .get_primary_account_id(ConsentLevel::Signin);
        let Some(pending) = inner.pending_requests.get_mut(&key) else {
            return;
        };
        pending.access_token_account_id = account_id;
        (Rc::clone(&inner.identity_manager), Rc::clone(&inner.clock))
    };

    let weak: Weak<RefCell<Inner<I>>> = Rc::downgrade(state);
    let callback: TokenCallback = Box::new(move |error, access_token_info| {
        if let Some(state) = weak.upgrade() {
            on_access_token_fetched(&state, key, error, access_token_info);
        }
    });
    let fetcher = PrimaryAccountAccessTokenFetcher::new_with_callback(
        OAuthConsumerId::BrowserActuator,
        identity_manager,
        callback,
        AccessTokenFetchMode::WaitUntilAvailable,
        ConsentLevel::Signin,
        clock,
    );

    let leftover = {
        let mut guard = state.borrow_mut();
        match guard.pending_requests.get_mut(&key) {
            Some(pending) => {
                pending.token_fetcher = Some(fetcher);
                None
            }
            None => Some(fetcher),
        }
    };
    drop(leftover);
}

/// `OnAccessTokenFetched()`: sends the request with the token, or completes it
/// with -1 when there is no usable token.
fn on_access_token_fetched<I: IdentityManagerForStream>(
    state: &Rc<RefCell<Inner<I>>>,
    key: u64,
    error: GoogleServiceAuthError,
    access_token_info: AccessTokenInfo,
) {
    let (old_fetcher, send) = {
        let mut guard = state.borrow_mut();
        let inner = &mut *guard;
        let Some(pending) = inner.pending_requests.get_mut(&key) else {
            return;
        };
        let old_fetcher = pending.token_fetcher.take();
        let account_is_current = inner
            .identity_manager
            .get_primary_account_id(ConsentLevel::Signin)
            == pending.access_token_account_id;
        if error.state() != State::None
            || pending.access_token_account_id.empty()
            || !account_is_current
        {
            (old_fetcher, None)
        } else {
            pending.access_token = access_token_info.token;
            let upload = build_upload(
                &inner.endpoint,
                inner.traffic_annotation,
                &inner.features,
                pending,
            );
            (
                old_fetcher,
                Some((inner.url_loader_factory.clone(), upload)),
            )
        }
    };
    // The fetcher is dropped while its callback runs, as in C++.
    drop(old_fetcher);

    match send {
        Some((Some(factory), upload)) => {
            let weak: Weak<RefCell<Inner<I>>> = Rc::downgrade(state);
            let on_complete = Box::new(move |result: UploadResult| {
                if let Some(state) = weak.upgrade() {
                    on_simple_loader_complete(&state, key, result);
                }
            });
            factory.download_headers_only(upload, on_complete);
        }
        Some((None, _)) | None => complete_request(state, key, None),
    }
}

/// Builds the upload of a request with the token in `pending`. The body is
/// moved out of the request on a retry, as in C++.
fn build_upload<I: IdentityManagerForStream>(
    endpoint: &GURL,
    traffic_annotation: NetworkTrafficAnnotationTag,
    features: &FeatureList,
    pending: &mut PendingRequest<I>,
) -> UploadRequest {
    let mut request = ResourceRequest {
        url: endpoint.clone(),
        method: b"POST".to_vec(),
        credentials_mode: CredentialsMode::kOmit,
        redirect_mode: RedirectMode::kError,
        ..ResourceRequest::default()
    };
    let authorization = format!("Bearer {}", pending.access_token);
    request
        .headers
        .set_header(b"Authorization", authorization.as_bytes());

    let upload_body = if pending.retried_auth_failure {
        std::mem::take(&mut pending.serialized_request)
    } else {
        pending.serialized_request.clone()
    };
    let timeout = std::cmp::max(
        TimeDelta::from_secs(1),
        BROWSER_ACTUATOR_UPSTREAM_TIMEOUT.get(features),
    );
    UploadRequest {
        request,
        traffic_annotation,
        upload_body,
        upload_content_type: "application/x-protobuf",
        max_5xx_retries: 3,
        timeout,
        allow_http_error_results: true,
    }
}

/// `OnSimpleLoaderComplete()`: a 401 response evicts the token, and retries
/// once if the primary account did not change since the request started.
fn on_simple_loader_complete<I: IdentityManagerForStream>(
    state: &Rc<RefCell<Inner<I>>>,
    key: u64,
    result: UploadResult,
) {
    let http_status_code = match result.headers {
        Some(headers) if result.net_error == NET_OK => Some(headers.response_code()),
        _ => None,
    };

    if http_status_code == Some(HttpStatusCode::HTTP_UNAUTHORIZED.0) {
        // Take the issuing account and the token out of the request first, and
        // evict the token outside the borrow.
        let (identity_manager, issuing_account_id, evicted_token) = {
            let mut guard = state.borrow_mut();
            let inner = &mut *guard;
            let Some(pending) = inner.pending_requests.get_mut(&key) else {
                return;
            };
            let issuing_account_id = std::mem::take(&mut pending.access_token_account_id);
            let evicted_token = if pending.access_token.is_empty() {
                None
            } else {
                Some(std::mem::take(&mut pending.access_token))
            };
            (
                Rc::clone(&inner.identity_manager),
                issuing_account_id,
                evicted_token,
            )
        };
        if let Some(token) = evicted_token {
            identity_manager.remove_access_token_from_cache(
                &issuing_account_id,
                OAuthConsumerId::BrowserActuator,
                &token,
            );
        }

        let retry = {
            let mut guard = state.borrow_mut();
            let inner = &mut *guard;
            match inner.pending_requests.get_mut(&key) {
                None => return,
                Some(pending) => {
                    let same_account = !issuing_account_id.empty()
                        && inner
                            .identity_manager
                            .get_primary_account_id(ConsentLevel::Signin)
                            == issuing_account_id;
                    if !pending.retried_auth_failure && same_account {
                        pending.retried_auth_failure = true;
                        true
                    } else {
                        false
                    }
                }
            }
        };
        if retry {
            start_access_token_fetch(state, key);
            return;
        }
    }

    complete_request(state, key, http_status_code);
}

/// `CompleteRequest()`: records the response, removes the request, and runs
/// its callback with the status, or -1.
///
/// # Panics
///
/// Panics if the request is not pending, as the C++ `CHECK` does.
fn complete_request<I: IdentityManagerForStream>(
    state: &Rc<RefCell<Inner<I>>>,
    key: u64,
    http_status_code: Option<i32>,
) {
    let response_code = http_status_code.unwrap_or(-1);
    let mut pending = {
        let mut guard = state.borrow_mut();
        match guard.pending_requests.remove(&key) {
            Some(pending) => pending,
            None => panic!("UpstreamMessageClient: the request is not pending"),
        }
    };
    if let Some(metrics_log) = pending.metrics_log.take() {
        metrics_log.record_response(http_status_code);
    }
    let callback = pending.callback.take();
    // The fetcher and the request state are dropped before the callback runs.
    drop(pending);
    if let Some(callback) = callback {
        callback(response_code);
    }
}
