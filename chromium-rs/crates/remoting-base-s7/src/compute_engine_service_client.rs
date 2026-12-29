// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `remoting/base/compute_engine_service_client.h` and
//! `remoting/base/compute_engine_service_client.cc`.
//!
//! [`ComputeEngineServiceClient`] reads the instance identity token, the access
//! token and the scopes of the default service account from the metadata
//! server of a Compute Engine VM. One request runs at a time.
//!
//! Differences from the C++:
//!
//! - The `SharedURLLoaderFactory` and the `TaskQueue` of the loader are passed
//!   to [`ComputeEngineServiceClient::new`]. The C++ takes the current sequence.
//! - The C++ `WeakPtr` of the callback is a token here. [`ComputeEngineServiceClient::cancel_pending_requests`]
//!   drops the token, so a callback of a cancelled request does not run.
//! - The body of a response is text in [`HttpStatus`], which is a `&str`. A
//!   body that is not UTF-8 gives an `INTERNAL` status, instead of the bytes
//!   that the C++ passes on. The metadata server answers with text.
//! - The `net::DefineNetworkTrafficAnnotation` calls keep their unique ids,
//!   which give the hash of each annotation. The semantics text is not kept.
//! - The metadata host is read from `GCE_METADATA_HOST` with
//!   [`std::env::var_os`], as `base::Environment::GetVar` does. A host name that
//!   is not UTF-8 is converted lossily, since the URL is text.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeDelta;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_base_s2::net_error_list::{ERR_HTTP_RESPONSE_CODE_FAILURE, OK as NET_OK};
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
};
use remoting_base_s1::http_status::{Code, HttpStatus};
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::gurl;

/// The host of the metadata server when `GCE_METADATA_HOST` is not set.
const DEFAULT_METADATA_SERVER_HOST: &str = "metadata.google.internal";
/// The environment variable that overrides the host of the metadata server.
const GCE_METADATA_HOST_VAR_NAME: &str = "GCE_METADATA_HOST";
/// The most that a response can have, in bytes.
const MAX_RESPONSE_SIZE: usize = 4096;
/// The number of retries of a request on a 5xx response or a network change.
const MAX_RETRIES: i32 = 3;
/// How long a request may take.
const REQUEST_TIMEOUT: TimeDelta = TimeDelta::from_secs(60);

/// The annotation of the identity token request.
fn instance_identity_traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_compute_engine_instance_identity_token"),
        "",
    )
}

/// The annotation of the access token request.
fn access_token_traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_compute_engine_instance_access_token"),
        "",
    )
}

/// The annotation of the scopes request.
fn access_token_scopes_traffic_annotation() -> NetworkTrafficAnnotationTag {
    define_network_traffic_annotation(
        StringLiteralToHash::new("remoting_compute_engine_instance_access_token_scopes"),
        "",
    )
}

/// The response callback. `ComputeEngineServiceClient::ResponseCallback`.
pub type ResponseCallback = Box<dyn FnOnce(HttpStatus)>;

/// The state of the client, shared with the callbacks of its requests.
struct State {
    url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    queue: TaskQueue,
    /// The loader of the request in progress. `url_loader_` in C++.
    url_loader: Option<Rc<SimpleURLLoader>>,
    /// The token of the request in progress. Dropping it invalidates the
    /// callbacks of that request, as `InvalidateWeakPtrs` does.
    request_token: Option<Rc<()>>,
}

/// Reads metadata from the Compute Engine metadata server.
/// `remoting::ComputeEngineServiceClient`.
pub struct ComputeEngineServiceClient {
    state: Rc<RefCell<State>>,
    metadata_server_base_url: String,
}

/// The response code of a response head, as `HttpResponseHeaders::response_code`
/// reads it. The helpers that need a clock, a content type or a histogram are
/// empty here, since the response code does not need them.
struct RawHeaderDeps;

impl ResponseHeadersDeps for RawHeaderDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
        None
    }

    fn time_from_string(&self, _text: &[u8]) -> Option<chromium_base::time::Time> {
        None
    }

    fn parse_content_type(
        &self,
        _value: &[u8],
        _mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        _had_charset: &mut bool,
    ) {
    }

    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }

    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

impl ComputeEngineServiceClient {
    /// Creates the client. Reads `GCE_METADATA_HOST` once, and uses the default
    /// host if it is not set or empty. `queue` is the sequence of the loader.
    pub fn new(url_loader_factory: Rc<dyn SharedURLLoaderFactory>, queue: TaskQueue) -> Self {
        let host = match std::env::var_os(GCE_METADATA_HOST_VAR_NAME) {
            Some(value) if !value.is_empty() => value.to_string_lossy().into_owned(),
            _ => DEFAULT_METADATA_SERVER_HOST.to_string(),
        };
        Self {
            state: Rc::new(RefCell::new(State {
                url_loader_factory,
                queue,
                url_loader: None,
                request_token: None,
            })),
            metadata_server_base_url: format!(
                "http://{host}/computeMetadata/v1/instance/service-accounts/default"
            ),
        }
    }

    /// Gets the identity token for `audience`.
    pub fn get_instance_identity_token(&self, audience: &str, callback: ResponseCallback) {
        let url = format!(
            "{}/identity?audience={}&format=full",
            self.metadata_server_base_url, audience
        );
        execute_request(
            &self.state,
            &url,
            instance_identity_traffic_annotation(),
            callback,
        );
    }

    /// Gets an access token of the default service account.
    pub fn get_service_account_access_token(&self, callback: ResponseCallback) {
        let url = format!("{}/token", self.metadata_server_base_url);
        execute_request(
            &self.state,
            &url,
            access_token_traffic_annotation(),
            callback,
        );
    }

    /// Gets the scopes of the access tokens of the default service account.
    pub fn get_service_account_scopes(&self, callback: ResponseCallback) {
        let url = format!("{}/scopes", self.metadata_server_base_url);
        execute_request(
            &self.state,
            &url,
            access_token_scopes_traffic_annotation(),
            callback,
        );
    }

    /// Cancels the request in progress. Its callback does not run.
    pub fn cancel_pending_requests(&self) {
        let mut state = self.state.borrow_mut();
        state.request_token = None;
        state.url_loader = None;
    }
}

/// `ExecuteRequest`. Starts a GET request to `url` with the `Metadata-Flavor`
/// header. Only one request may be in progress.
fn execute_request(
    state: &Rc<RefCell<State>>,
    url: &str,
    network_annotation: NetworkTrafficAnnotationTag,
    callback: ResponseCallback,
) {
    let (loader, factory, token) = {
        let mut st = state.borrow_mut();
        assert!(
            st.url_loader.is_none(),
            "ExecuteRequest called while a request is in progress"
        );
        let mut resource_request = ResourceRequest {
            url: gurl(url),
            load_flags: LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE,
            credentials_mode: CredentialsMode::kOmit,
            method: b"GET".to_vec(),
            ..ResourceRequest::default()
        };
        resource_request
            .headers
            .set_header(b"Metadata-Flavor", b"Google");
        let loader = Rc::new(SimpleURLLoader::create(
            st.queue.clone(),
            Box::new(resource_request),
            MutableNetworkTrafficAnnotationTag {
                unique_id_hash_code: network_annotation.unique_id_hash_code as u32,
            },
        ));
        loader.set_timeout_duration(REQUEST_TIMEOUT);
        loader.set_allow_http_error_results(false);
        loader.set_retry_options(
            MAX_RETRIES,
            SimpleURLLoader::RETRY_ON_5XX | SimpleURLLoader::RETRY_ON_NETWORK_CHANGE,
        );
        let token = Rc::new(());
        let weak_token = Rc::downgrade(&token);
        st.url_loader = Some(loader.clone());
        st.request_token = Some(token);
        let factory: Rc<dyn URLLoaderFactory> = st.url_loader_factory.clone();
        (loader, factory, weak_token)
    };
    // The download starts outside the borrow, since its callback may run at
    // once and it borrows the state.
    let weak_state: Weak<RefCell<State>> = Rc::downgrade(state);
    loader.download_to_string(
        Some(factory),
        Box::new(move |response_body: Option<Vec<u8>>| {
            // The callback is dropped with its request, as a WeakPtr is.
            if token.upgrade().is_none() {
                return;
            }
            if let Some(state) = weak_state.upgrade() {
                on_request_complete(&state, callback, response_body);
            }
        }),
        MAX_RESPONSE_SIZE,
    );
}

/// `OnRequestComplete`. Reads the result of the loader, releases the loader and
/// then runs the callback.
fn on_request_complete(
    state: &Rc<RefCell<State>>,
    callback: ResponseCallback,
    response_body: Option<Vec<u8>>,
) {
    let loader = state.borrow().url_loader.clone();
    let Some(loader) = loader else {
        return;
    };
    let http_status = http_status_of(&loader, response_body);
    state.borrow_mut().url_loader = None;
    drop(loader);
    callback(http_status);
}

/// The status of a finished loader. A network error is the status, unless it is
/// only an HTTP error, in which case the response code is the status.
fn http_status_of(loader: &SimpleURLLoader, response_body: Option<Vec<u8>>) -> HttpStatus {
    let net_error = loader.net_error();
    if net_error != NET_OK && net_error != ERR_HTTP_RESPONSE_CODE_FAILURE {
        return HttpStatus::from_net_error(net_error);
    }
    let response_code = loader.with_response_info(response_code_of_head);
    match response_code {
        Some(response_code) if response_code > 0 => {
            let body = match String::from_utf8(response_body.unwrap_or_default()) {
                Ok(body) => body,
                Err(_) => {
                    return HttpStatus::new(
                        Code::INTERNAL,
                        "Response body is not UTF-8.".to_string(),
                    );
                }
            };
            HttpStatus::from_http_status_code_with_body(HttpStatusCode(response_code), &body)
        }
        _ => HttpStatus::new(
            Code::INTERNAL,
            "Failed to get HTTP status from the response header.".to_string(),
        ),
    }
}

/// The response code of a response head, or `None` if it has no headers.
fn response_code_of_head(head: Option<&URLResponseHead>) -> Option<i32> {
    let headers = head?.headers.as_ref()?;
    Some(HttpResponseHeaders::new(&RawHeaderDeps, &headers.headers).response_code())
}
