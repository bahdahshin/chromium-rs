// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `cryptauth_api_call_flow_unittest.cc`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use chromeos_ash_s39::network_request_error::NetworkRequestError;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use media_capabilities_s1::oauth2_api_call_flow::{
    OAuth2SimpleUrlLoader, OAuth2SimpleUrlLoaderFactory,
};
use net_base_s1::url_util::append_query_parameter;
use net_base_s2::net_error_list::{Error, ERR_FAILED, OK};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_log_s1::network_traffic_annotation::{
    define_partial_network_traffic_annotation, StringLiteralToHash,
};
use services_network_s6::resource_request::ResourceRequest;
use url_s2::gurl::GURL;

use crate::cryptauth_api_call_flow::CryptAuthApiCallFlow;

const SERIALIZED_REQUEST_PROTO: &[u8] = b"serialized_request_proto";
const SERIALIZED_RESPONSE_PROTO: &[u8] = b"result_proto";
const REQUEST_URL: &str = "https://googleapis.com/cryptauth/test";
const ACCESS_TOKEN: &str = "access_token";
const QUERY_PARAMETER_ALTERNATE_OUTPUT_KEY: &str = "alt";
const QUERY_PARAMETER_ALTERNATE_OUTPUT_PROTO: &str = "proto";

/// `GetTestRequestProtoAsQueryParameters()`.
fn test_request_proto_as_query_parameters() -> Vec<(String, String)> {
    vec![
        ("field1".to_string(), "value1a".to_string()),
        ("field1".to_string(), "value1b".to_string()),
        ("field2".to_string(), "value2".to_string()),
    ]
}

/// `UrlWithQueryParameters`: the URL with `alt=proto` and the query parameters.
fn url_with_query_parameters(url: &str, parameters: Option<&[(String, String)]>) -> GURL {
    let deps = url_parse_s1::Url::default();
    let mut url_with_qp = url_parse_s1::gurl(url);
    url_with_qp = append_query_parameter(
        &deps,
        &url_with_qp,
        QUERY_PARAMETER_ALTERNATE_OUTPUT_KEY,
        QUERY_PARAMETER_ALTERNATE_OUTPUT_PROTO,
    );
    if let Some(parameters) = parameters {
        for (key, value) in parameters {
            url_with_qp = append_query_parameter(&deps, &url_with_qp, key, value);
        }
    }
    url_with_qp
}

/// `network::CreateURLResponseHead(response_code)`: a head with the status
/// line of the code.
fn response_head(response_code: i32) -> URLResponseHead {
    let raw = format!("HTTP/1.1 {response_code} Status\0\0");
    URLResponseHead {
        headers: Some(MojomHttpResponseHeaders {
            headers: raw.into_bytes(),
        }),
        ..URLResponseHead::default()
    }
}

/// The part of the loader of the test that the requests are checked with.
#[derive(Default)]
struct RecordedRequest {
    url: GURL,
    method: Vec<u8>,
    headers: HttpRequestHeaders,
    body: Vec<u8>,
}

/// A loader that waits for its completion. It stands in for the
/// `network::TestURLLoaderFactory` of the C++ test.
/// The callback that receives the body of a response.
type BodyCallback = Box<dyn FnOnce(Option<Vec<u8>>)>;

struct FakeLoader {
    recorded: RefCell<RecordedRequest>,
    body_callback: RefCell<Option<BodyCallback>>,
    net_error: Cell<Error>,
    head: RefCell<Option<URLResponseHead>>,
}

impl OAuth2SimpleUrlLoader for FakeLoader {
    fn set_retry_options(&self, _max_retries: i32, _retry_mode: i32) {}

    fn set_allow_http_error_results(&self, _allow_http_error_results: bool) {}

    fn attach_string_for_upload(&self, upload_data: Vec<u8>, content_type: &str) {
        let mut recorded = self.recorded.borrow_mut();
        recorded.body = upload_data;
        recorded
            .headers
            .set_header(b"Content-Type", content_type.as_bytes());
    }

    fn download_to_string_of_unbounded_size(
        &self,
        _url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        body_callback: Box<dyn FnOnce(Option<Vec<u8>>)>,
    ) {
        *self.body_callback.borrow_mut() = Some(body_callback);
    }

    fn net_error(&self) -> Error {
        self.net_error.get()
    }

    fn with_response_info(&self, f: &mut dyn FnMut(Option<&URLResponseHead>)) {
        f(self.head.borrow().as_ref());
    }
}

/// The loader factory of the test. It keeps the requests that are not answered,
/// the first one first.
#[derive(Default)]
struct FakeNetwork {
    pending: RefCell<Vec<Rc<FakeLoader>>>,
}

impl OAuth2SimpleUrlLoaderFactory for FakeNetwork {
    fn create_loader(
        &self,
        request: Box<ResourceRequest>,
        _annotation_tag: chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag,
    ) -> Rc<dyn OAuth2SimpleUrlLoader> {
        let recorded = RecordedRequest {
            url: request.url.clone(),
            method: request.method.clone(),
            headers: request.headers.clone(),
            body: Vec::new(),
        };
        let loader = Rc::new(FakeLoader {
            recorded: RefCell::new(recorded),
            body_callback: RefCell::new(None),
            net_error: Cell::new(OK),
            head: RefCell::new(None),
        });
        self.pending.borrow_mut().push(Rc::clone(&loader));
        loader
    }
}

/// `DeviceSyncCryptAuthApiCallFlowTest`.
struct Fixture {
    network: Rc<FakeNetwork>,
    flow: CryptAuthApiCallFlow,
    result: Rc<RefCell<Option<Vec<u8>>>>,
    network_error: Rc<RefCell<Option<NetworkRequestError>>>,
}

impl Fixture {
    fn new() -> Self {
        let network = Rc::new(FakeNetwork::default());
        let mut flow =
            CryptAuthApiCallFlow::new(Rc::clone(&network) as Rc<dyn OAuth2SimpleUrlLoaderFactory>);
        // `PARTIAL_TRAFFIC_ANNOTATION_FOR_TESTS`.
        flow.set_partial_network_traffic_annotation(define_partial_network_traffic_annotation(
            StringLiteralToHash::new("test_partial"),
            StringLiteralToHash::new("test"),
            "Partial traffic annotation for unit, browser and other tests",
        ));
        Self {
            network,
            flow,
            result: Rc::new(RefCell::new(None)),
            network_error: Rc::new(RefCell::new(None)),
        }
    }

    fn result_callback(&self) -> Box<dyn FnOnce(Vec<u8>)> {
        let result = Rc::clone(&self.result);
        let network_error = Rc::clone(&self.network_error);
        Box::new(move |serialized_response: Vec<u8>| {
            assert!(result.borrow().is_none() && network_error.borrow().is_none());
            *result.borrow_mut() = Some(serialized_response);
        })
    }

    fn error_callback(&self) -> Box<dyn FnOnce(NetworkRequestError)> {
        let result = Rc::clone(&self.result);
        let network_error = Rc::clone(&self.network_error);
        Box::new(move |error: NetworkRequestError| {
            assert!(result.borrow().is_none() && network_error.borrow().is_none());
            *network_error.borrow_mut() = Some(error);
        })
    }

    fn start_post_request_api_call_flow(&mut self) {
        self.start_post_request_api_call_flow_with_serialized_request(SERIALIZED_REQUEST_PROTO);
    }

    fn start_post_request_api_call_flow_with_serialized_request(
        &mut self,
        serialized_request: &[u8],
    ) {
        let result_callback = self.result_callback();
        let error_callback = self.error_callback();
        self.flow.start_post_request(
            url_parse_s1::gurl(REQUEST_URL),
            serialized_request,
            None,
            ACCESS_TOKEN,
            result_callback,
            error_callback,
        );
        // A pending fetch for the API request should be created.
        self.check_crypt_auth_http_post_request(serialized_request);
    }

    fn start_get_request_api_call_flow(&mut self) {
        self.start_get_request_api_call_flow_with_request_as_query_parameters(
            test_request_proto_as_query_parameters(),
        );
    }

    fn start_get_request_api_call_flow_with_request_as_query_parameters(
        &mut self,
        request_as_query_parameters: Vec<(String, String)>,
    ) {
        let result_callback = self.result_callback();
        let error_callback = self.error_callback();
        self.flow.start_get_request(
            url_parse_s1::gurl(REQUEST_URL),
            request_as_query_parameters.clone(),
            None,
            ACCESS_TOKEN,
            result_callback,
            error_callback,
        );
        // A pending fetch for the API request should be created.
        self.check_crypt_auth_http_get_request(&request_as_query_parameters);
    }

    fn single_pending_request(&self) -> Rc<FakeLoader> {
        let pending = self.network.pending.borrow();
        assert_eq!(1, pending.len());
        Rc::clone(&pending[0])
    }

    fn check_crypt_auth_http_post_request(&self, serialized_request: &[u8]) {
        let loader = self.single_pending_request();
        let recorded = loader.recorded.borrow();
        assert_eq!(
            url_with_query_parameters(REQUEST_URL, None).spec(),
            recorded.url.spec()
        );
        assert_eq!(b"POST".as_slice(), recorded.method.as_slice());
        assert_eq!(serialized_request, recorded.body.as_slice());
        assert_eq!(
            Some(b"application/x-protobuf".to_vec()),
            recorded.headers.get_header(b"Content-Type")
        );
    }

    fn check_crypt_auth_http_get_request(&self, request_as_query_parameters: &[(String, String)]) {
        let loader = self.single_pending_request();
        let recorded = loader.recorded.borrow();
        assert_eq!(
            url_with_query_parameters(REQUEST_URL, Some(request_as_query_parameters)).spec(),
            recorded.url.spec()
        );
        assert_eq!(b"GET".as_slice(), recorded.method.as_slice());
        // Expect no body.
        assert!(recorded.body.is_empty());
        assert!(!recorded.headers.has_header(b"Content-Type"));
    }

    /// Responds to the current request. If `error` is not OK, the response code
    /// and the body are not given.
    fn complete_current_request(
        &self,
        error: Error,
        response_code: Option<i32>,
        response_string: Option<&str>,
    ) {
        let loader = {
            let mut pending = self.network.pending.borrow_mut();
            assert!(!pending.is_empty());
            pending.remove(0)
        };
        let body = if error == OK {
            let head = response_head(response_code.expect("a response code"));
            *loader.head.borrow_mut() = Some(head);
            Some(response_string.unwrap_or_default().as_bytes().to_vec())
        } else {
            None
        };
        loader.net_error.set(error);
        let callback = loader.body_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(body);
        }
        assert!(self.result.borrow().is_some() || self.network_error.borrow().is_some());
    }
}

#[test]
fn post_request_success() {
    let mut fixture = Fixture::new();
    fixture.start_post_request_api_call_flow();
    fixture.complete_current_request(OK, Some(200), Some("result_proto"));
    assert_eq!(
        Some(SERIALIZED_RESPONSE_PROTO.to_vec()),
        *fixture.result.borrow()
    );
    assert!(fixture.network_error.borrow().is_none());
}

#[test]
fn get_request_success() {
    let mut fixture = Fixture::new();
    fixture.start_get_request_api_call_flow();
    fixture.complete_current_request(OK, Some(200), Some("result_proto"));
    assert_eq!(
        Some(SERIALIZED_RESPONSE_PROTO.to_vec()),
        *fixture.result.borrow()
    );
    assert!(fixture.network_error.borrow().is_none());
}

#[test]
fn post_request_failure() {
    let mut fixture = Fixture::new();
    fixture.start_post_request_api_call_flow();
    fixture.complete_current_request(ERR_FAILED, None, None);
    assert!(fixture.result.borrow().is_none());
    assert_eq!(
        Some(NetworkRequestError::Offline),
        *fixture.network_error.borrow()
    );
}

#[test]
fn get_request_failure() {
    let mut fixture = Fixture::new();
    fixture.start_get_request_api_call_flow();
    fixture.complete_current_request(ERR_FAILED, None, None);
    assert!(fixture.result.borrow().is_none());
    assert_eq!(
        Some(NetworkRequestError::Offline),
        *fixture.network_error.borrow()
    );
}

#[test]
fn request_status_500() {
    let mut fixture = Fixture::new();
    fixture.start_post_request_api_call_flow();
    fixture.complete_current_request(OK, Some(500), Some("CryptAuth Meltdown."));
    assert!(fixture.result.borrow().is_none());
    assert_eq!(
        Some(NetworkRequestError::InternalServerError),
        *fixture.network_error.borrow()
    );
}

#[test]
fn get_request_status_500() {
    let mut fixture = Fixture::new();
    fixture.start_get_request_api_call_flow();
    fixture.complete_current_request(OK, Some(500), Some("CryptAuth Meltdown."));
    assert!(fixture.result.borrow().is_none());
    assert_eq!(
        Some(NetworkRequestError::InternalServerError),
        *fixture.network_error.borrow()
    );
}

#[test]
fn post_request_with_no_body() {
    let mut fixture = Fixture::new();
    fixture.start_post_request_api_call_flow_with_serialized_request(b"");
    fixture.complete_current_request(OK, Some(200), Some("result_proto"));
    assert_eq!(
        Some(SERIALIZED_RESPONSE_PROTO.to_vec()),
        *fixture.result.borrow()
    );
    assert!(fixture.network_error.borrow().is_none());
}

#[test]
fn get_request_with_no_query_parameters() {
    let mut fixture = Fixture::new();
    fixture.start_get_request_api_call_flow_with_request_as_query_parameters(Vec::new());
    fixture.complete_current_request(OK, Some(200), Some("result_proto"));
    assert_eq!(
        Some(SERIALIZED_RESPONSE_PROTO.to_vec()),
        *fixture.result.borrow()
    );
    assert!(fixture.network_error.borrow().is_none());
}

#[test]
fn post_response_with_no_body() {
    let mut fixture = Fixture::new();
    fixture.start_post_request_api_call_flow();
    fixture.complete_current_request(OK, Some(200), Some(""));
    assert_eq!(Some(Vec::new()), *fixture.result.borrow());
    assert!(fixture.network_error.borrow().is_none());
}

#[test]
fn get_response_with_no_body() {
    let mut fixture = Fixture::new();
    fixture.start_get_request_api_call_flow();
    fixture.complete_current_request(OK, Some(200), Some(""));
    assert_eq!(Some(Vec::new()), *fixture.result.borrow());
    assert!(fixture.network_error.borrow().is_none());
}
