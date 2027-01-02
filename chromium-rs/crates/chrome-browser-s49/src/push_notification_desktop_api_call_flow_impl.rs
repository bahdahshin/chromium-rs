// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/browser/push_notification/server_client/push_notification_desktop_api_call_flow_impl.{h,cc}`.
//!
//! The C++ class derives from `OAuth2ApiCallFlow`, which is the delegate of the
//! flow in this port. The state that the C++ class keeps in its members is
//! shared between the public object and its delegate through an `Rc`.
//!
//! The loader of the flow is supplied by the caller as an
//! [`OAuth2SimpleUrlLoaderFactory`]: the C++ constructor takes no arguments, and
//! the network object is not part of this file.

use std::cell::RefCell;
use std::rc::Rc;

use chrome_browser_s26::push_notification_desktop_api_call_flow::{
    ErrorCallback, PushNotificationApiCallFlowError, PushNotificationDesktopApiCallFlow,
    QueryParameters, ResultCallback,
};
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
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use url_parse_s1::Url;
use url_s2::gurl::GURL;

/// `kGet`.
const GET: &str = "GET";
/// `kPatch`.
const PATCH: &str = "PATCH";
/// `kPost`.
const POST: &str = "POST";
/// `kProtobufContentType`.
const PROTOBUF_CONTENT_TYPE: &str = "application/x-protobuf";
/// `kQueryParameterAlternateOutputKey`.
const QUERY_PARAMETER_ALTERNATE_OUTPUT_KEY: &str = "alt";
/// `kQueryParameterAlternateOutputProto`.
const QUERY_PARAMETER_ALTERNATE_OUTPUT_PROTO: &str = "proto";

/// The state of one call, which the C++ class keeps in its members.
struct FlowState {
    /// `request_url_`.
    request_url: GURL,
    /// `request_http_method_`.
    request_http_method: String,
    /// `serialized_request_`. `None` for GET requests.
    serialized_request: Option<Vec<u8>>,
    /// `request_as_query_parameters_`. `None` unless the method is GET.
    request_as_query_parameters: Option<QueryParameters>,
    /// `result_callback_`.
    result_callback: Option<ResultCallback>,
    /// `error_callback_`.
    error_callback: Option<ErrorCallback>,
    /// `partial_network_annotation_`.
    partial_network_annotation: Option<PartialNetworkTrafficAnnotationTag>,
}

/// The `ResponseHeadersDeps` of the response code of a response head.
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

/// The delegate of the flow: the methods of `PushNotificationDesktopApiCallFlowImpl`
/// that `OAuth2ApiCallFlow` calls.
struct ApiCallDelegate {
    state: Rc<RefCell<FlowState>>,
}

/// The error of an HTTP response code, as the provided method
/// `get_error_for_http_response_code` of [`PushNotificationDesktopApiCallFlow`].
fn error_for_http_response_code(response_code: i32) -> PushNotificationApiCallFlowError {
    if response_code == 400 {
        return PushNotificationApiCallFlowError::BadRequest;
    }
    if response_code == 403 {
        return PushNotificationApiCallFlowError::AuthenticationError;
    }
    if response_code == 404 {
        return PushNotificationApiCallFlowError::EndpointNotFound;
    }
    if (500..600).contains(&response_code) {
        return PushNotificationApiCallFlowError::InternalServerError;
    }
    PushNotificationApiCallFlowError::Unknown
}

impl OAuth2ApiCallDelegate for ApiCallDelegate {
    /// `CreateApiCallUrl()`: adds `alt=proto`, then the query parameters of a GET
    /// request. The result is kept as the request URL.
    fn create_api_call_url(&self) -> GURL {
        let deps = Url::default();
        let mut state = self.state.borrow_mut();
        let mut url = append_query_parameter(
            &deps,
            &state.request_url,
            QUERY_PARAMETER_ALTERNATE_OUTPUT_KEY,
            QUERY_PARAMETER_ALTERNATE_OUTPUT_PROTO,
        );
        if let Some(parameters) = state.request_as_query_parameters.clone() {
            for (key, value) in &parameters {
                url = append_query_parameter(&deps, &url, key, value);
            }
        }
        state.request_url = url.clone();
        url
    }

    /// `CreateApiCallBody()`: the serialized request, or nothing for GET.
    fn create_api_call_body(&self) -> Vec<u8> {
        self.state
            .borrow()
            .serialized_request
            .clone()
            .unwrap_or_default()
    }

    /// `CreateApiCallBodyContentType()`.
    fn create_api_call_body_content_type(&self) -> String {
        if self.state.borrow().serialized_request.is_some() {
            PROTOBUF_CONTENT_TYPE.to_owned()
        } else {
            String::new()
        }
    }

    /// `GetRequestTypeForBody()`: the method of the call, whatever the body is.
    ///
    /// # Panics
    ///
    /// Panics if the method is not set, as the C++ `CHECK` does.
    fn get_request_type_for_body(&self, _body: &[u8]) -> String {
        let method = self.state.borrow().request_http_method.clone();
        assert!(!method.is_empty(), "the request method is not set");
        method
    }

    /// `ProcessApiCallSuccess()`.
    ///
    /// The bytes of the serialized response are passed to the result callback
    /// unchanged.
    ///
    /// # Panics
    ///
    /// Panics if the callback that the body needs is not set, as the C++ `CHECK`s
    /// do.
    fn process_api_call_success(&mut self, _head: Option<&URLResponseHead>, body: Option<Vec<u8>>) {
        let Some(body) = body else {
            let callback = self.state.borrow_mut().error_callback.take();
            let callback = callback.expect_check("error_callback_");
            callback(PushNotificationApiCallFlowError::ResponseMalformed);
            return;
        };
        let callback = self.state.borrow_mut().result_callback.take();
        let callback = callback.expect_check("result_callback_");
        callback(&body);
    }

    /// `ProcessApiCallFailure()`.
    fn process_api_call_failure(
        &mut self,
        net_error: Error,
        head: Option<&URLResponseHead>,
        _body: Option<Vec<u8>>,
    ) {
        let error = if net_error == OK {
            let response_code = head
                .and_then(|head| head.headers.as_ref())
                .map(|raw| {
                    HttpResponseHeaders::new(&ResponseCodeDeps, &raw.headers).response_code()
                })
                .unwrap_or(-1);
            error_for_http_response_code(response_code)
        } else {
            PushNotificationApiCallFlowError::Offline
        };
        let callback = self.state.borrow_mut().error_callback.take();
        if let Some(callback) = callback {
            callback(error);
        }
    }

    /// `GetNetworkTrafficAnnotationTag()`.
    ///
    /// # Panics
    ///
    /// Panics if the annotation is not set, as the C++ `CHECK` does.
    fn get_network_traffic_annotation_tag(&self) -> PartialNetworkTrafficAnnotationTag {
        self.state
            .borrow()
            .partial_network_annotation
            .expect_check("partial_network_annotation_")
    }
}

/// The `CHECK` of a value that an `Option` field must hold.
trait ExpectCheck<T> {
    fn expect_check(self, name: &str) -> T;
}

impl<T> ExpectCheck<T> for Option<T> {
    fn expect_check(self, name: &str) -> T {
        match self {
            Some(value) => value,
            None => panic!("CHECK failed: {name} is set"),
        }
    }
}

/// `PushNotificationDesktopApiCallFlowImpl`: calls the push notification API
/// with an OAuth2 access token.
pub struct PushNotificationDesktopApiCallFlowImpl {
    state: Rc<RefCell<FlowState>>,
    flow: OAuth2ApiCallFlow<ApiCallDelegate>,
}

impl PushNotificationDesktopApiCallFlowImpl {
    /// `PushNotificationDesktopApiCallFlowImpl()`. The flow makes its loaders
    /// with `loader_factory`.
    pub fn new(loader_factory: Rc<dyn OAuth2SimpleUrlLoaderFactory>) -> Self {
        let state = Rc::new(RefCell::new(FlowState {
            request_url: GURL::default(),
            request_http_method: String::new(),
            serialized_request: None,
            request_as_query_parameters: None,
            result_callback: None,
            error_callback: None,
            partial_network_annotation: None,
        }));
        let delegate = ApiCallDelegate {
            state: Rc::clone(&state),
        };
        Self {
            state,
            flow: OAuth2ApiCallFlow::new(delegate, loader_factory),
        }
    }

    /// Stores the fields of one call, then starts it.
    fn start(
        &mut self,
        request_url: &GURL,
        method: &str,
        update: impl FnOnce(&mut FlowState),
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        access_token: &str,
        callbacks: (ResultCallback, ErrorCallback),
    ) {
        let (result_callback, error_callback) = callbacks;
        {
            let mut state = self.state.borrow_mut();
            state.request_url = request_url.clone();
            state.request_http_method = method.to_owned();
            update(&mut state);
            state.result_callback = Some(result_callback);
            state.error_callback = Some(error_callback);
        }
        let factory: Rc<dyn URLLoaderFactory> = url_loader_factory;
        self.flow.start(Some(factory), access_token);
    }
}

impl PushNotificationDesktopApiCallFlow for PushNotificationDesktopApiCallFlowImpl {
    fn start_post_request(
        &mut self,
        request_url: &GURL,
        serialized_request: &str,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        access_token: &str,
        result_callback: ResultCallback,
        error_callback: ErrorCallback,
    ) {
        let body = serialized_request.as_bytes().to_vec();
        self.start(
            request_url,
            POST,
            |state| state.serialized_request = Some(body),
            url_loader_factory,
            access_token,
            (result_callback, error_callback),
        );
    }

    fn start_patch_request(
        &mut self,
        request_url: &GURL,
        serialized_request: &str,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        access_token: &str,
        result_callback: ResultCallback,
        error_callback: ErrorCallback,
    ) {
        let body = serialized_request.as_bytes().to_vec();
        self.start(
            request_url,
            PATCH,
            |state| state.serialized_request = Some(body),
            url_loader_factory,
            access_token,
            (result_callback, error_callback),
        );
    }

    fn start_get_request(
        &mut self,
        request_url: &GURL,
        request_as_query_parameters: &QueryParameters,
        url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
        access_token: &str,
        result_callback: ResultCallback,
        error_callback: ErrorCallback,
    ) {
        let parameters = request_as_query_parameters.clone();
        self.start(
            request_url,
            GET,
            |state| state.request_as_query_parameters = Some(parameters),
            url_loader_factory,
            access_token,
            (result_callback, error_callback),
        );
    }

    fn set_partial_network_traffic_annotation(
        &mut self,
        partial_traffic_annotation: &PartialNetworkTrafficAnnotationTag,
    ) {
        self.state.borrow_mut().partial_network_annotation = Some(*partial_traffic_annotation);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::cell::Cell;

    use net_http_s1::http_request_headers::HttpRequestHeaders;

    use net_base_s2::net_error_list::ERR_FAILED;
    use net_http_s1::http_request_headers::CONTENT_TYPE;
    use net_log_s1::network_traffic_annotation::{
        define_partial_network_traffic_annotation, StringLiteralToHash,
    };
    use url_parse_s1::gurl;

    use chromium_mojom::bindings;
    use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHttpResponseHeaders;
    use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
    use chromium_mojom::services::network::public::mojom::url_loader::{
        URLLoader, URLLoaderClient,
    };
    use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
    use media_capabilities_s1::oauth2_api_call_flow::OAuth2SimpleUrlLoader;
    use services_network_s1::shared_url_loader_factory::PendingSharedURLLoaderFactory;
    use services_network_s6::resource_request::ResourceRequest;

    const SERIALIZED_REQUEST_PROTO: &str = "serialized_request_proto";
    const SERIALIZED_RESPONSE_PROTO: &str = "result_proto";
    const REQUEST_URL: &str = "https://googleapis.com/push_notification/test";
    const ACCESS_TOKEN: &str = "access_token";

    /// `GetTestRequestProtoAsQueryParameters()`.
    fn test_request_proto_as_query_parameters() -> QueryParameters {
        vec![
            ("field1".to_owned(), "value1a".to_owned()),
            ("field1".to_owned(), "value1b".to_owned()),
            ("field2".to_owned(), "value2".to_owned()),
        ]
    }

    /// `UrlWithQueryParameters()`: the URL with `alt=proto`, then the query
    /// parameters of a GET request.
    fn url_with_query_parameters(url: &str, parameters: Option<&QueryParameters>) -> GURL {
        let deps = Url::default();
        let mut url_with_qp = gurl(url);
        url_with_qp = append_query_parameter(&deps, &url_with_qp, "alt", "proto");
        if let Some(parameters) = parameters {
            for (key, value) in parameters {
                url_with_qp = append_query_parameter(&deps, &url_with_qp, key, value);
            }
        }
        url_with_qp
    }

    /// The annotation of the flow, `PARTIAL_TRAFFIC_ANNOTATION_FOR_TESTS`.
    fn partial_traffic_annotation_for_tests() -> PartialNetworkTrafficAnnotationTag {
        define_partial_network_traffic_annotation(
            StringLiteralToHash::new("test_partial"),
            StringLiteralToHash::new("test"),
            "Partial traffic annotation for unit, browser and other tests",
        )
    }

    /// The request of the fake network, as `TestURLLoaderFactory` records it.
    #[derive(Default)]
    struct RecordedRequest {
        url: GURL,
        method: Vec<u8>,
        headers: HttpRequestHeaders,
        upload: Option<Vec<u8>>,
    }

    /// The callback that receives the body of a response.
    type BodyCallback = Box<dyn FnOnce(Option<Vec<u8>>)>;

    /// A loader of the fake network. It completes when the test responds.
    struct FakeLoader {
        recorded: Rc<RefCell<RecordedRequest>>,
        body_callback: RefCell<Option<BodyCallback>>,
        net_error: Cell<Error>,
        head: RefCell<Option<URLResponseHead>>,
    }

    impl OAuth2SimpleUrlLoader for FakeLoader {
        fn set_retry_options(&self, _max_retries: i32, _retry_mode: i32) {}

        fn set_allow_http_error_results(&self, _allow_http_error_results: bool) {}

        fn attach_string_for_upload(&self, upload_data: Vec<u8>, content_type: &str) {
            let mut recorded = self.recorded.borrow_mut();
            recorded
                .headers
                .set_header(CONTENT_TYPE, content_type.as_bytes());
            recorded.upload = Some(upload_data);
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

    /// The network of the test: one loader for each request the flow makes.
    #[derive(Default)]
    struct FakeNetwork {
        loaders: RefCell<Vec<Rc<FakeLoader>>>,
    }

    impl OAuth2SimpleUrlLoaderFactory for FakeNetwork {
        fn create_loader(
            &self,
            request: Box<ResourceRequest>,
            _annotation_tag: MutableNetworkTrafficAnnotationTag,
        ) -> Rc<dyn OAuth2SimpleUrlLoader> {
            let recorded = RecordedRequest {
                url: request.url.clone(),
                method: request.method.clone(),
                headers: request.headers.clone(),
                upload: None,
            };
            let loader = Rc::new(FakeLoader {
                recorded: Rc::new(RefCell::new(recorded)),
                body_callback: RefCell::new(None),
                net_error: Cell::new(OK),
                head: RefCell::new(None),
            });
            self.loaders.borrow_mut().push(Rc::clone(&loader));
            loader
        }
    }

    impl FakeNetwork {
        /// The loaders whose requests have no response yet, the first one first.
        fn pending(&self) -> Vec<Rc<FakeLoader>> {
            self.loaders
                .borrow()
                .iter()
                .filter(|loader| loader.body_callback.borrow().is_some())
                .cloned()
                .collect()
        }

        /// Answers the first pending request whose URL starts with `url`, as
        /// `SimulateResponseForPendingRequest` with `kUrlMatchPrefix` does. The
        /// response has `error` as its network error; with `OK`, it has the
        /// response code and the body. Returns false if no request matches.
        fn simulate_response(
            &self,
            url: &str,
            error: Error,
            response: Option<(i32, &str)>,
        ) -> bool {
            let pending = self.pending();
            let Some(loader) = pending.into_iter().find(|loader| {
                loader
                    .recorded
                    .borrow()
                    .url
                    .spec()
                    .starts_with(url.as_bytes())
            }) else {
                return false;
            };
            loader.net_error.set(error);
            let body = match response {
                Some((code, text)) if error == OK => {
                    *loader.head.borrow_mut() = Some(response_head(code));
                    Some(text.as_bytes().to_vec())
                }
                _ => None,
            };
            let callback = loader.body_callback.borrow_mut().take();
            if let Some(callback) = callback {
                callback(body);
            }
            true
        }
    }

    /// `network::CreateURLResponseHead()` for a response code.
    fn response_head(response_code: i32) -> URLResponseHead {
        let raw = format!("HTTP/1.1 {response_code} Status\0\0");
        URLResponseHead {
            headers: Some(MojomHttpResponseHeaders {
                headers: raw.into_bytes(),
            }),
            ..URLResponseHead::default()
        }
    }

    /// The shared factory that the calls take. The fake network makes its own
    /// loaders, so the factory itself is never used to load.
    struct TestSharedFactory;

    impl URLLoaderFactory for TestSharedFactory {
        fn create_loader_and_start(
            &self,
            _loader: bindings::PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            _request: URLRequest,
            _client: bindings::PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
            panic!("the fake network does not load through the shared factory");
        }

        fn clone(&self, _factory: bindings::PendingReceiver<dyn URLLoaderFactory>) {}
    }

    impl PendingSharedURLLoaderFactory for TestSharedFactory {
        fn create_factory(self: Box<Self>) -> Rc<dyn SharedURLLoaderFactory> {
            Rc::new(TestSharedFactory)
        }
    }

    impl SharedURLLoaderFactory for TestSharedFactory {
        fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
            Box::new(TestSharedFactory)
        }
    }

    /// The fixture, `PushNotificationDesktopApiCallFlowImplTest`.
    struct Fixture {
        network: Rc<FakeNetwork>,
        flow: PushNotificationDesktopApiCallFlowImpl,
        /// `result_`: the response, if the result callback ran.
        result: Rc<RefCell<Option<Vec<u8>>>>,
        /// `network_error_`: the error, if the error callback ran.
        network_error: Rc<RefCell<Option<PushNotificationApiCallFlowError>>>,
    }

    impl Fixture {
        fn new() -> Self {
            let network = Rc::new(FakeNetwork::default());
            let mut flow = PushNotificationDesktopApiCallFlowImpl::new(
                Rc::clone(&network) as Rc<dyn OAuth2SimpleUrlLoaderFactory>
            );
            flow.set_partial_network_traffic_annotation(&partial_traffic_annotation_for_tests());
            Self {
                network,
                flow,
                result: Rc::new(RefCell::new(None)),
                network_error: Rc::new(RefCell::new(None)),
            }
        }

        /// The result callback of the test, `OnResult`.
        fn result_callback(&self) -> ResultCallback {
            let result = Rc::clone(&self.result);
            let network_error = Rc::clone(&self.network_error);
            Box::new(move |bytes: &[u8]| {
                assert!(result.borrow().is_none() && network_error.borrow().is_none());
                *result.borrow_mut() = Some(bytes.to_vec());
            })
        }

        /// The error callback of the test, `OnError`.
        fn error_callback(&self) -> ErrorCallback {
            let result = Rc::clone(&self.result);
            let network_error = Rc::clone(&self.network_error);
            Box::new(move |error: PushNotificationApiCallFlowError| {
                assert!(result.borrow().is_none() && network_error.borrow().is_none());
                *network_error.borrow_mut() = Some(error);
            })
        }

        fn shared_factory(&self) -> Rc<dyn SharedURLLoaderFactory> {
            Rc::new(TestSharedFactory)
        }

        fn start_post_request_with_serialized_request(&mut self, serialized_request: &str) {
            let factory = self.shared_factory();
            self.flow.start_post_request(
                &gurl(REQUEST_URL),
                serialized_request,
                factory,
                ACCESS_TOKEN,
                self.result_callback(),
                self.error_callback(),
            );
            // A pending fetch for the API request should be created.
            self.check_request(
                POST,
                &url_with_query_parameters(REQUEST_URL, None),
                Some(serialized_request),
            );
        }

        fn start_post_request(&mut self) {
            self.start_post_request_with_serialized_request(SERIALIZED_REQUEST_PROTO);
        }

        fn start_patch_request_with_serialized_request(&mut self, serialized_request: &str) {
            let factory = self.shared_factory();
            self.flow.start_patch_request(
                &gurl(REQUEST_URL),
                serialized_request,
                factory,
                ACCESS_TOKEN,
                self.result_callback(),
                self.error_callback(),
            );
            self.check_request(
                PATCH,
                &url_with_query_parameters(REQUEST_URL, None),
                Some(serialized_request),
            );
        }

        fn start_patch_request(&mut self) {
            self.start_patch_request_with_serialized_request(SERIALIZED_REQUEST_PROTO);
        }

        fn start_get_request_with_query_parameters(&mut self, parameters: &QueryParameters) {
            let factory = self.shared_factory();
            self.flow.start_get_request(
                &gurl(REQUEST_URL),
                parameters,
                factory,
                ACCESS_TOKEN,
                self.result_callback(),
                self.error_callback(),
            );
            self.check_request(
                GET,
                &url_with_query_parameters(REQUEST_URL, Some(parameters)),
                None,
            );
        }

        fn start_get_request(&mut self) {
            self.start_get_request_with_query_parameters(&test_request_proto_as_query_parameters());
        }

        /// The checks of the pending request, `CheckPushNotificationHttp*Request`.
        /// `body` is `None` for a GET request, which has no body and no
        /// Content-Type header.
        fn check_request(&self, method: &str, url: &GURL, body: Option<&str>) {
            let pending = self.network.pending();
            assert_eq!(1, pending.len());
            let Some(first) = pending.first() else {
                panic!("the request is pending");
            };
            let request = first.recorded.borrow();
            assert_eq!(url.spec(), request.url.spec());
            assert_eq!(method.as_bytes(), request.method.as_slice());
            match body {
                Some(body) => {
                    assert_eq!(
                        body.as_bytes(),
                        request.upload.clone().unwrap_or_default().as_slice()
                    );
                    assert_eq!(
                        Some(PROTOBUF_CONTENT_TYPE.as_bytes().to_vec()),
                        request.headers.get_header(CONTENT_TYPE)
                    );
                }
                None => {
                    // Expect no body.
                    assert!(request.upload.clone().unwrap_or_default().is_empty());
                    assert!(!request.headers.has_header(CONTENT_TYPE));
                }
            }
        }

        /// Responds to the current request, as `CompleteCurrent*Request` does.
        /// With `error` other than `OK`, there is no response code and no body.
        fn complete_current_request(&self, error: Error, response: Option<(i32, &str)>) {
            assert!(self.network.simulate_response(REQUEST_URL, error, response));
            assert!(self.result.borrow().is_some() || self.network_error.borrow().is_some());
        }
    }

    #[test]
    fn post_request_success() {
        let mut fixture = Fixture::new();
        fixture.start_post_request();
        fixture.complete_current_request(OK, Some((200, SERIALIZED_RESPONSE_PROTO)));
        assert_eq!(
            Some(SERIALIZED_RESPONSE_PROTO.as_bytes().to_vec()),
            *fixture.result.borrow()
        );
        assert!(fixture.network_error.borrow().is_none());
    }

    #[test]
    fn patch_request_success() {
        let mut fixture = Fixture::new();
        fixture.start_patch_request();
        fixture.complete_current_request(OK, Some((200, SERIALIZED_RESPONSE_PROTO)));
        assert_eq!(
            Some(SERIALIZED_RESPONSE_PROTO.as_bytes().to_vec()),
            *fixture.result.borrow()
        );
        assert!(fixture.network_error.borrow().is_none());
    }

    #[test]
    fn get_request_success() {
        let mut fixture = Fixture::new();
        fixture.start_get_request();
        fixture.complete_current_request(OK, Some((200, SERIALIZED_RESPONSE_PROTO)));
        assert_eq!(
            Some(SERIALIZED_RESPONSE_PROTO.as_bytes().to_vec()),
            *fixture.result.borrow()
        );
        assert!(fixture.network_error.borrow().is_none());
    }

    #[test]
    fn post_request_failure() {
        let mut fixture = Fixture::new();
        fixture.start_post_request();
        fixture.complete_current_request(ERR_FAILED, None);
        assert!(fixture.result.borrow().is_none());
        assert_eq!(
            Some(PushNotificationApiCallFlowError::Offline),
            *fixture.network_error.borrow()
        );
    }

    #[test]
    fn patch_request_failure() {
        let mut fixture = Fixture::new();
        fixture.start_patch_request();
        fixture.complete_current_request(ERR_FAILED, None);
        assert!(fixture.result.borrow().is_none());
        assert_eq!(
            Some(PushNotificationApiCallFlowError::Offline),
            *fixture.network_error.borrow()
        );
    }

    #[test]
    fn get_request_failure() {
        let mut fixture = Fixture::new();
        fixture.start_get_request();
        // The C++ test completes a GET request through the POST helper, which
        // matches the same URL prefix.
        fixture.complete_current_request(ERR_FAILED, None);
        assert!(fixture.result.borrow().is_none());
        assert_eq!(
            Some(PushNotificationApiCallFlowError::Offline),
            *fixture.network_error.borrow()
        );
    }

    #[test]
    fn request_status_500() {
        let mut fixture = Fixture::new();
        fixture.start_post_request();
        fixture.complete_current_request(OK, Some((500, "Chime Meltdown.")));
        assert!(fixture.result.borrow().is_none());
        assert_eq!(
            Some(PushNotificationApiCallFlowError::InternalServerError),
            *fixture.network_error.borrow()
        );
    }

    #[test]
    fn patch_request_status_500() {
        let mut fixture = Fixture::new();
        fixture.start_patch_request();
        fixture.complete_current_request(OK, Some((500, "Chime Meltdown.")));
        assert!(fixture.result.borrow().is_none());
        assert_eq!(
            Some(PushNotificationApiCallFlowError::InternalServerError),
            *fixture.network_error.borrow()
        );
    }

    #[test]
    fn get_request_status_500() {
        let mut fixture = Fixture::new();
        fixture.start_get_request();
        fixture.complete_current_request(OK, Some((500, "Chime Meltdown.")));
        assert!(fixture.result.borrow().is_none());
        assert_eq!(
            Some(PushNotificationApiCallFlowError::InternalServerError),
            *fixture.network_error.borrow()
        );
    }

    /// The empty string is a valid protocol buffer message serialization.
    #[test]
    fn post_request_with_no_body() {
        let mut fixture = Fixture::new();
        fixture.start_post_request_with_serialized_request("");
        fixture.complete_current_request(OK, Some((200, SERIALIZED_RESPONSE_PROTO)));
        assert_eq!(
            Some(SERIALIZED_RESPONSE_PROTO.as_bytes().to_vec()),
            *fixture.result.borrow()
        );
        assert!(fixture.network_error.borrow().is_none());
    }

    /// The empty string is a valid protocol buffer message serialization.
    #[test]
    fn patch_request_with_no_body() {
        let mut fixture = Fixture::new();
        fixture.start_patch_request_with_serialized_request("");
        fixture.complete_current_request(OK, Some((200, SERIALIZED_RESPONSE_PROTO)));
        assert_eq!(
            Some(SERIALIZED_RESPONSE_PROTO.as_bytes().to_vec()),
            *fixture.result.borrow()
        );
        assert!(fixture.network_error.borrow().is_none());
    }

    #[test]
    fn get_request_with_no_query_parameters() {
        let mut fixture = Fixture::new();
        fixture.start_get_request_with_query_parameters(&Vec::new());
        fixture.complete_current_request(OK, Some((200, SERIALIZED_RESPONSE_PROTO)));
        assert_eq!(
            Some(SERIALIZED_RESPONSE_PROTO.as_bytes().to_vec()),
            *fixture.result.borrow()
        );
        assert!(fixture.network_error.borrow().is_none());
    }

    /// The empty string is a valid protocol buffer message serialization.
    #[test]
    fn post_response_with_no_body() {
        let mut fixture = Fixture::new();
        fixture.start_post_request();
        fixture.complete_current_request(OK, Some((200, "")));
        assert_eq!(Some(Vec::new()), *fixture.result.borrow());
        assert!(fixture.network_error.borrow().is_none());
    }

    /// The empty string is a valid protocol buffer message serialization.
    #[test]
    fn patch_response_with_no_body() {
        let mut fixture = Fixture::new();
        fixture.start_patch_request();
        fixture.complete_current_request(OK, Some((200, "")));
        assert_eq!(Some(Vec::new()), *fixture.result.borrow());
        assert!(fixture.network_error.borrow().is_none());
    }

    /// The empty string is a valid protocol buffer message serialization.
    #[test]
    fn get_response_with_no_body() {
        let mut fixture = Fixture::new();
        fixture.start_get_request();
        fixture.complete_current_request(OK, Some((200, "")));
        assert_eq!(Some(Vec::new()), *fixture.result.borrow());
        assert!(fixture.network_error.borrow().is_none());
    }

    /// The body of a response is passed on as it is, also if it is not UTF-8.
    #[test]
    fn response_body_that_is_not_utf8_is_passed_on() {
        let mut fixture = Fixture::new();
        fixture.start_post_request();
        let loader = fixture.network.pending().remove(0);
        *loader.head.borrow_mut() = Some(response_head(200));
        let callback = loader.body_callback.borrow_mut().take();
        if let Some(callback) = callback {
            callback(Some(vec![0x08, 0xff, 0x00, 0xc3]));
        }
        assert_eq!(Some(vec![0x08, 0xff, 0x00, 0xc3]), *fixture.result.borrow());
        assert!(fixture.network_error.borrow().is_none());
    }
}
