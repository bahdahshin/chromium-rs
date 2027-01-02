// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/services/device_sync/cryptauth_api_call_flow.{h,cc}`.
//!
//! `CryptAuthApiCallFlow` calls one CryptAuth API, with a serialized proto as
//! the body of a POST, or with the proto as query parameters of a GET. It is an
//! [`OAuth2ApiCallFlow`] in the C++ code, and here the flow is a field. Its
//! delegate, [`CryptAuthApiCallDelegate`], holds the state that the C++ class
//! holds, and it answers the calls of the flow.

use std::cell::RefCell;
use std::rc::Rc;

use chromeos_ash_s39::network_request_error::NetworkRequestError;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use media_capabilities_s1::oauth2_api_call_flow::{
    OAuth2ApiCallDelegate, OAuth2ApiCallFlow, OAuth2SimpleUrlLoaderFactory,
};
use net_base_s1::url_util::append_query_parameter;
use net_base_s2::net_error_list::{Error, OK};
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::PartialNetworkTrafficAnnotationTag;
use url_s2::gurl::GURL;

/// `kPost`.
const POST: &str = "POST";
/// `kGet`.
const GET: &str = "GET";
/// `kProtobufContentType`.
const PROTOBUF_CONTENT_TYPE: &str = "application/x-protobuf";
/// `kQueryParameterAlternateOutputKey`.
const QUERY_PARAMETER_ALTERNATE_OUTPUT_KEY: &str = "alt";
/// `kQueryParameterAlternateOutputProto`.
const QUERY_PARAMETER_ALTERNATE_OUTPUT_PROTO: &str = "proto";

/// `CryptAuthApiCallFlow::ResultCallback`: receives the serialized response
/// proto.
pub type ResultCallback = Box<dyn FnOnce(Vec<u8>)>;

/// `CryptAuthApiCallFlow::ErrorCallback`.
pub type ErrorCallback = Box<dyn FnOnce(NetworkRequestError)>;

/// `GetErrorForHttpResponseCode`.
fn get_error_for_http_response_code(response_code: i32) -> NetworkRequestError {
    if response_code == 400 {
        return NetworkRequestError::BadRequest;
    }
    if response_code == 403 {
        return NetworkRequestError::AuthenticationError;
    }
    if response_code == 404 {
        return NetworkRequestError::EndpointNotFound;
    }
    if (500..600).contains(&response_code) {
        return NetworkRequestError::InternalServerError;
    }
    NetworkRequestError::Unknown
}

/// The dependencies of the header parser that the response code needs.
struct ResponseCodeDeps;

impl ResponseHeadersDeps for ResponseCodeDeps {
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

/// `head->headers->response_code()`, or -1 when there is no head or no
/// headers.
fn response_code_of(head: Option<&URLResponseHead>) -> i32 {
    match head.and_then(|head| head.headers.as_ref()) {
        Some(raw_headers) => response_code(raw_headers),
        None => -1,
    }
}

/// The response code that the header parser gives for the serialized headers.
fn response_code(raw_headers: &MojomHttpResponseHeaders) -> i32 {
    HttpResponseHeaders::new(&ResponseCodeDeps, &raw_headers.headers).response_code()
}

/// The delegate of the flow. It is the C++ class, with its fields.
///
/// The fields are cells, since the class sets them before the flow starts,
/// and the flow holds a shared reference to the delegate while it runs.
pub struct CryptAuthApiCallDelegate {
    /// The URL endpoint of the API request. The C++ code appends the query
    /// parameters to it when the call is made.
    request_url: RefCell<GURL>,
    /// The serialized request proto that is sent in a POST. `None` if the
    /// request type is not POST.
    serialized_request: RefCell<Option<Vec<u8>>>,
    /// The request proto as key-value pairs that are sent as query parameters
    /// in a GET. A key can have several values. `None` if the request type is
    /// not GET.
    request_as_query_parameters: RefCell<Option<Vec<(String, String)>>>,
    /// Called with the serialized response proto when the flow succeeds.
    result_callback: RefCell<Option<ResultCallback>>,
    /// Called with the error when the flow fails.
    error_callback: RefCell<Option<ErrorCallback>>,
    /// Set by `SetPartialNetworkTrafficAnnotation`.
    partial_network_annotation: RefCell<Option<PartialNetworkTrafficAnnotationTag>>,
}

impl CryptAuthApiCallDelegate {
    fn new() -> Self {
        Self {
            request_url: RefCell::new(GURL::default()),
            serialized_request: RefCell::new(None),
            request_as_query_parameters: RefCell::new(None),
            result_callback: RefCell::new(None),
            error_callback: RefCell::new(None),
            partial_network_annotation: RefCell::new(None),
        }
    }

    /// Calls the error callback, once.
    fn run_error_callback(&self, error: NetworkRequestError) {
        let callback = self.error_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(error);
        }
    }
}

impl OAuth2ApiCallDelegate for CryptAuthApiCallDelegate {
    /// `CreateApiCallUrl()`. Appends the query parameters to the URL, and keeps
    /// them, as the C++ code does: a later call appends them again.
    fn create_api_call_url(&self) -> GURL {
        // Specifies that the server's response body should be formatted as a
        // serialized proto.
        let mut url = self.request_url.borrow().clone();
        url = append_query_parameter(
            &url_parse_s1::Url::default(),
            &url,
            QUERY_PARAMETER_ALTERNATE_OUTPUT_KEY,
            QUERY_PARAMETER_ALTERNATE_OUTPUT_PROTO,
        );
        // GET requests encode the request proto as query parameters.
        let parameters = self.request_as_query_parameters.borrow().clone();
        if let Some(parameters) = parameters {
            for (key, value) in &parameters {
                url = append_query_parameter(&url_parse_s1::Url::default(), &url, key, value);
            }
        }
        *self.request_url.borrow_mut() = url.clone();
        url
    }

    /// `CreateApiCallBody()`.
    fn create_api_call_body(&self) -> Vec<u8> {
        self.serialized_request.borrow().clone().unwrap_or_default()
    }

    /// `CreateApiCallBodyContentType()`: the protobuf type for a POST, and no
    /// type for a GET.
    fn create_api_call_body_content_type(&self) -> String {
        if self.serialized_request.borrow().is_some() {
            PROTOBUF_CONTENT_TYPE.to_string()
        } else {
            String::new()
        }
    }

    /// `GetRequestTypeForBody()`. The type follows the request that was
    /// started; the body is not looked at.
    fn get_request_type_for_body(&self, _body: &[u8]) -> String {
        if self.serialized_request.borrow().is_some() {
            debug_assert!(self.request_as_query_parameters.borrow().is_none());
            return POST.to_string();
        }
        debug_assert!(self.request_as_query_parameters.borrow().is_some());
        GET.to_string()
    }

    /// `ProcessApiCallSuccess()`.
    fn process_api_call_success(&mut self, _head: Option<&URLResponseHead>, body: Option<Vec<u8>>) {
        let Some(body) = body else {
            self.run_error_callback(NetworkRequestError::ResponseMalformed);
            return;
        };
        let callback = self.result_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(body);
        }
    }

    /// `ProcessApiCallFailure()`: the error is the network error, or, when
    /// there is none, the error of the HTTP response code.
    fn process_api_call_failure(
        &mut self,
        net_error: Error,
        head: Option<&URLResponseHead>,
        _body: Option<Vec<u8>>,
    ) {
        let error = if net_error == OK {
            get_error_for_http_response_code(response_code_of(head))
        } else {
            NetworkRequestError::Offline
        };
        self.run_error_callback(error);
    }

    /// `GetNetworkTrafficAnnotationTag()`. The tag must be set, which the C++
    /// code checks with a DCHECK. When it is not set, a default tag is returned.
    fn get_network_traffic_annotation_tag(&self) -> PartialNetworkTrafficAnnotationTag {
        let tag = *self.partial_network_annotation.borrow();
        debug_assert!(tag.is_some());
        tag.unwrap_or_else(|| {
            net_log_s1::network_traffic_annotation::MutablePartialNetworkTrafficAnnotationTag::default()
                .to_partial_tag()
        })
    }
}

/// `CryptAuthApiCallFlow`: calls a CryptAuth API with an access token.
pub struct CryptAuthApiCallFlow {
    flow: OAuth2ApiCallFlow<CryptAuthApiCallDelegate>,
}

impl CryptAuthApiCallFlow {
    /// `CryptAuthApiCallFlow()`. The flow makes its loaders with
    /// `loader_factory`.
    pub fn new(loader_factory: Rc<dyn OAuth2SimpleUrlLoaderFactory>) -> Self {
        Self {
            flow: OAuth2ApiCallFlow::new(CryptAuthApiCallDelegate::new(), loader_factory),
        }
    }

    /// `StartPostRequest`: starts the API POST request call.
    ///
    /// `serialized_request` is the serialized proto that is sent. The callbacks
    /// are called when the flow completes: `result_callback` with the
    /// serialized response proto, or `error_callback` with the error.
    pub fn start_post_request(
        &mut self,
        request_url: GURL,
        serialized_request: &[u8],
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        access_token: &str,
        result_callback: ResultCallback,
        error_callback: ErrorCallback,
    ) {
        {
            let delegate = self.flow.delegate();
            *delegate.request_url.borrow_mut() = request_url;
            *delegate.serialized_request.borrow_mut() = Some(serialized_request.to_vec());
            *delegate.result_callback.borrow_mut() = Some(result_callback);
            *delegate.error_callback.borrow_mut() = Some(error_callback);
        }
        self.flow.start(url_loader_factory, access_token);
    }

    /// `StartGetRequest`: starts the API GET request call.
    ///
    /// `request_as_query_parameters` is the request proto as key-value pairs.
    /// A key can have several values. The callbacks are called as in
    /// [`Self::start_post_request`].
    pub fn start_get_request(
        &mut self,
        request_url: GURL,
        request_as_query_parameters: Vec<(String, String)>,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        access_token: &str,
        result_callback: ResultCallback,
        error_callback: ErrorCallback,
    ) {
        {
            let delegate = self.flow.delegate();
            *delegate.request_url.borrow_mut() = request_url;
            *delegate.request_as_query_parameters.borrow_mut() = Some(request_as_query_parameters);
            *delegate.result_callback.borrow_mut() = Some(result_callback);
            *delegate.error_callback.borrow_mut() = Some(error_callback);
        }
        self.flow.start(url_loader_factory, access_token);
    }

    /// `SetPartialNetworkTrafficAnnotation`.
    pub fn set_partial_network_traffic_annotation(
        &mut self,
        partial_traffic_annotation: PartialNetworkTrafficAnnotationTag,
    ) {
        *self.flow.delegate().partial_network_annotation.borrow_mut() =
            Some(partial_traffic_annotation);
    }
}
