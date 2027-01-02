// Copyright 2012 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `google_apis/gaia/oauth2_api_call_flow.h` and `.cc`.
//!
//! [`OAuth2ApiCallFlow`] calls one API with an access token, and reports the
//! result to its delegate. The virtual methods of the C++ class are the methods
//! of [`OAuth2ApiCallDelegate`]; the delegate is the object that the C++
//! subclass is.
//!
//! The request goes through a [`OAuth2SimpleUrlLoader`], the calls of
//! `network::SimpleURLLoader` that the flow makes. The loader of
//! `services-network-s7` implements it, and the loader is made by an
//! [`OAuth2SimpleUrlLoaderFactory`]. Tests use a fake loader.
//!
//! The C++ `scoped_refptr<SharedURLLoaderFactory>` is an `Rc<dyn
//! URLLoaderFactory>` here, since a shared factory is a URL loader factory.

use std::cell::{Cell, Ref, RefCell};
use std::rc::{Rc, Weak};

use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag as MojomMutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use google_apis_common_s1::credentials_mode::get_omit_credentials_mode_for_gaia_requests;
use net_base_s2::net_error_list::{Error, OK};
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_log_s1::network_traffic_annotation::{
    complete_network_traffic_annotation, PartialNetworkTrafficAnnotationTag, StringLiteralToHash,
};
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_s2::gurl::GURL;

/// `SimpleURLLoader::RETRY_ON_NETWORK_CHANGE`.
const RETRY_ON_NETWORK_CHANGE: i32 = SimpleURLLoader::RETRY_ON_NETWORK_CHANGE;

/// The annotation id of the flow, as `complete_network_traffic_annotation` takes.
const ANNOTATION_ID: &str = "oauth2_api_call_flow";

/// The policy of the annotation. The C++ passes it as the text of the proto.
const ANNOTATION_PROTO: &str = "\n          policy {\n            cookies_allowed: NO\n          }";

/// The content type of the body, unless the delegate sets another one.
const DEFAULT_BODY_CONTENT_TYPE: &str = "application/x-www-form-urlencoded";

/// The calls of `network::SimpleURLLoader` that the flow makes. The loader of
/// `services-network-s7` implements it.
pub trait OAuth2SimpleUrlLoader {
    /// `SetRetryOptions`.
    fn set_retry_options(&self, max_retries: i32, retry_mode: i32);

    /// `SetAllowHttpErrorResults`.
    fn set_allow_http_error_results(&self, allow_http_error_results: bool);

    /// `AttachStringForUpload`. The body is bytes, and `content_type` replaces
    /// the Content-Type header.
    fn attach_string_for_upload(&self, upload_data: Vec<u8>, content_type: &str);

    /// `DownloadToStringOfUnboundedSizeUntilCrashAndDie`. `body_callback`
    /// receives the body, or `None` if there is none.
    fn download_to_string_of_unbounded_size(
        &self,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        body_callback: Box<dyn FnOnce(Option<Vec<u8>>)>,
    );

    /// `NetError()`. Only once the loader has reported completion.
    fn net_error(&self) -> Error;

    /// `ResponseInfo()`: runs `f` with the response head, or with `None` if
    /// there is none.
    fn with_response_info(&self, f: &mut dyn FnMut(Option<&URLResponseHead>));
}

/// `network::SimpleURLLoader::Create`: makes the loader of a request.
pub trait OAuth2SimpleUrlLoaderFactory {
    fn create_loader(
        &self,
        request: Box<ResourceRequest>,
        annotation_tag: MojomMutableNetworkTrafficAnnotationTag,
    ) -> Rc<dyn OAuth2SimpleUrlLoader>;
}

impl OAuth2SimpleUrlLoader for SimpleURLLoader {
    fn set_retry_options(&self, max_retries: i32, retry_mode: i32) {
        SimpleURLLoader::set_retry_options(self, max_retries, retry_mode);
    }

    fn set_allow_http_error_results(&self, allow_http_error_results: bool) {
        SimpleURLLoader::set_allow_http_error_results(self, allow_http_error_results);
    }

    fn attach_string_for_upload(&self, upload_data: Vec<u8>, content_type: &str) {
        SimpleURLLoader::attach_string_for_upload(self, upload_data, Some(content_type.as_bytes()));
    }

    fn download_to_string_of_unbounded_size(
        &self,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        body_callback: Box<dyn FnOnce(Option<Vec<u8>>)>,
    ) {
        SimpleURLLoader::download_to_string_of_unbounded_size(
            self,
            url_loader_factory,
            body_callback,
        );
    }

    fn net_error(&self) -> Error {
        SimpleURLLoader::net_error(self)
    }

    fn with_response_info(&self, f: &mut dyn FnMut(Option<&URLResponseHead>)) {
        SimpleURLLoader::with_response_info(self, f);
    }
}

/// The deps of the header parser, for reading the response code. The code does
/// not depend on any of them.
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

/// The virtual methods of `OAuth2ApiCallFlow`. The methods that the C++ class
/// defines have a default body here, and the pure virtual ones do not.
pub trait OAuth2ApiCallDelegate {
    /// `CreateApiCallUrl()`.
    fn create_api_call_url(&self) -> GURL;

    /// `CreateApiCallHeaders()`: the headers of the request. The
    /// Authorization header is added after them.
    fn create_api_call_headers(&self) -> HttpRequestHeaders {
        HttpRequestHeaders::new()
    }

    /// `CreateAuthorizationHeaderValue()`. If the returned string is not empty,
    /// it is the value of the "Authorization" header.
    fn create_authorization_header_value(&self, access_token: &str) -> String {
        format!("Bearer {access_token}")
    }

    /// `CreateApiCallBody()`: the body of the request. Its bytes are sent as
    /// they are.
    fn create_api_call_body(&self) -> Vec<u8>;

    /// `CreateApiCallBodyContentType()`.
    fn create_api_call_body_content_type(&self) -> String {
        DEFAULT_BODY_CONTENT_TYPE.to_owned()
    }

    /// `GetRequestTypeForBody()`: the request type for `body`, such as GET or
    /// POST.
    fn get_request_type_for_body(&self, body: &[u8]) -> String {
        if body.is_empty() {
            "GET".to_owned()
        } else {
            "POST".to_owned()
        }
    }

    /// `IsExpectedSuccessCode()`. Overridden when the expected success code is
    /// not 200 or 204.
    fn is_expected_success_code(&self, code: i32) -> bool {
        code == HttpStatusCode::HTTP_OK.0 || code == HttpStatusCode::HTTP_NO_CONTENT.0
    }

    /// `GetCredentialsMode()`.
    fn get_credentials_mode(&self) -> CredentialsMode {
        get_omit_credentials_mode_for_gaia_requests()
    }

    /// `ProcessApiCallSuccess()`: called when there is no network error and the
    /// success code is expected. `body` may be `None`.
    fn process_api_call_success(&mut self, head: Option<&URLResponseHead>, body: Option<Vec<u8>>);

    /// `ProcessApiCallFailure()`: called when there is a network error or the
    /// success code is not expected. `head` or `body` might be `None`.
    fn process_api_call_failure(
        &mut self,
        net_error: Error,
        head: Option<&URLResponseHead>,
        body: Option<Vec<u8>>,
    );

    /// `GetNetworkTrafficAnnotationTag()`.
    fn get_network_traffic_annotation_tag(&self) -> PartialNetworkTrafficAnnotationTag;
}

/// The states of the flow, as `OAuth2ApiCallFlow::State`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Initial,
    ApiCallStarted,
    ApiCallDone,
    Failed,
}

/// The state that the loader's callback reaches, through a `Weak` reference.
///
/// The flow's state, its loader and its delegate are in separate cells, so no
/// borrow of the flow is held while a delegate method runs.
struct Inner<D> {
    state: Cell<State>,
    url_loader: RefCell<Option<Rc<dyn OAuth2SimpleUrlLoader>>>,
    loader_factory: Rc<dyn OAuth2SimpleUrlLoaderFactory>,
    delegate: RefCell<D>,
}

/// `OAuth2ApiCallFlow`: calls an API with an access token, and reports the
/// outcome to the delegate.
pub struct OAuth2ApiCallFlow<D: OAuth2ApiCallDelegate> {
    inner: Rc<Inner<D>>,
}

impl<D: OAuth2ApiCallDelegate + 'static> OAuth2ApiCallFlow<D> {
    /// `OAuth2ApiCallFlow()`. The flow makes its loaders with `loader_factory`.
    pub fn new(delegate: D, loader_factory: Rc<dyn OAuth2SimpleUrlLoaderFactory>) -> Self {
        Self {
            inner: Rc::new(Inner {
                state: Cell::new(State::Initial),
                url_loader: RefCell::new(None),
                loader_factory,
                delegate: RefCell::new(delegate),
            }),
        }
    }

    /// The delegate, which is the object that the C++ subclass is.
    pub fn delegate(&self) -> Ref<'_, D> {
        self.inner.delegate.borrow()
    }

    /// `Start()`: starts the call. It can be started once.
    ///
    /// # Panics
    ///
    /// Panics if the flow was started before, as the C++ `CHECK` does.
    pub fn start(
        &mut self,
        url_loader_factory: Option<Rc<dyn URLLoaderFactory>>,
        access_token: &str,
    ) {
        assert!(
            self.inner.state.get() == State::Initial,
            "the flow was started before"
        );
        self.inner.state.set(State::ApiCallStarted);
        let loader = create_url_loader(
            &*self.inner.delegate.borrow(),
            self.inner.loader_factory.as_ref(),
            access_token,
        );
        *self.inner.url_loader.borrow_mut() = Some(Rc::clone(&loader));

        let weak: Weak<Inner<D>> = Rc::downgrade(&self.inner);
        loader.download_to_string_of_unbounded_size(
            url_loader_factory,
            Box::new(move |body: Option<Vec<u8>>| {
                if let Some(inner) = weak.upgrade() {
                    on_url_load_complete(&inner, body);
                }
            }),
        );
    }
}

/// `CreateURLLoader()`: the loader of the request of the API call.
fn create_url_loader<D: OAuth2ApiCallDelegate>(
    delegate: &D,
    loader_factory: &dyn OAuth2SimpleUrlLoaderFactory,
    access_token: &str,
) -> Rc<dyn OAuth2SimpleUrlLoader> {
    let body = delegate.create_api_call_body();
    let request_type = delegate.get_request_type_for_body(&body);
    let traffic_annotation = complete_network_traffic_annotation(
        StringLiteralToHash::new(ANNOTATION_ID),
        &delegate.get_network_traffic_annotation_tag(),
        ANNOTATION_PROTO,
    );

    // The delegate is asked in the order of the C++ `CreateURLLoader()`.
    let url = delegate.create_api_call_url();
    let credentials_mode = delegate.get_credentials_mode();
    let mut headers = delegate.create_api_call_headers();
    let authorization = delegate.create_authorization_header_value(access_token);
    if !authorization.is_empty() {
        headers.set_header(b"Authorization", authorization.as_bytes());
    }
    let request = ResourceRequest {
        url,
        method: request_type.clone().into_bytes(),
        credentials_mode,
        headers,
        ..ResourceRequest::default()
    };

    // The mojom tag holds the hash as an unsigned value, as the C++ conversion of
    // the int32 hash does.
    let loader = loader_factory.create_loader(
        Box::new(request),
        MojomMutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: traffic_annotation.unique_id_hash_code as u32,
        },
    );

    // Fetchers are sometimes cancelled because a network change was detected,
    // especially at startup and after sign-in on ChromeOS. Retrying once should
    // be enough in those cases; let the fetcher retry up to 3 times just in case.
    // http://crbug.com/163710
    loader.set_retry_options(3, RETRY_ON_NETWORK_CHANGE);
    loader.set_allow_http_error_results(true);

    // Even if the the body is empty, we still set the Content-Type because an
    // empty string may be a meaningful value. For example, a Protocol Buffer
    // message with only default values will be serialized as an empty string.
    if request_type != "GET" {
        loader.attach_string_for_upload(body, &delegate.create_api_call_body_content_type());
    }
    loader
}

/// `OnURLLoadComplete()`: the loader has received the body.
fn on_url_load_complete<D: OAuth2ApiCallDelegate>(inner: &Inner<D>, body: Option<Vec<u8>>) {
    assert!(
        inner.state.get() == State::ApiCallStarted,
        "the loader completed a flow that is not started"
    );
    end_api_call(inner, body);
}

/// `EndApiCall()`: reports the outcome of the call to the delegate. As the C++
/// moves `url_loader_` into `source`, the loader is taken out of the flow first,
/// and it is released when this function returns.
fn end_api_call<D: OAuth2ApiCallDelegate>(inner: &Inner<D>, body: Option<Vec<u8>>) {
    let source = inner.url_loader.borrow_mut().take();
    let Some(source) = source else {
        return;
    };

    let mut status_code = 0;
    source.with_response_info(&mut |head| {
        if let Some(raw_headers) = head.and_then(|head| head.headers.as_ref()) {
            status_code = response_code(raw_headers);
        }
    });
    let net_error = source.net_error();
    let mut body = body;
    let expected = inner
        .delegate
        .borrow()
        .is_expected_success_code(status_code);
    if net_error != OK || !expected {
        inner.state.set(State::Failed);
        source.with_response_info(&mut |head| {
            inner
                .delegate
                .borrow_mut()
                .process_api_call_failure(net_error, head, body.take());
        });
    } else {
        inner.state.set(State::ApiCallDone);
        source.with_response_info(&mut |head| {
            inner
                .delegate
                .borrow_mut()
                .process_api_call_success(head, body.take());
        });
    }
}

/// The response code of the serialized headers, which is zero when they are not
/// valid.
fn response_code(raw_headers: &MojomHttpResponseHeaders) -> i32 {
    HttpResponseHeaders::new(&ResponseCodeDeps, &raw_headers.headers).response_code()
}

#[cfg(test)]
mod tests {
    use super::*;

    use net_base_s2::net_error_list::ERR_FAILED;
    use net_log_s1::network_traffic_annotation::define_partial_network_traffic_annotation;
    use url_parse_s1::gurl;

    const ACCESS_TOKEN: &str = "access_token";

    fn create_body() -> Vec<u8> {
        b"some body".to_vec()
    }

    fn create_api_url() -> GURL {
        gurl("https://www.googleapis.com/someapi")
    }

    /// The counts of the calls of the mock, as the EXPECT_CALL of the C++ test
    /// counts them.
    #[derive(Default)]
    struct Calls {
        create_api_call_body: Cell<u32>,
        create_api_call_url: Cell<u32>,
        create_api_call_headers: Cell<u32>,
        create_authorization_header_value: Cell<u32>,
        process_api_call_success: Cell<u32>,
        process_api_call_failure: Cell<u32>,
    }

    /// `MockApiCallFlow`: the delegate of the test.
    struct MockApiCallFlow {
        calls: Rc<Calls>,
        /// The value of `CreateAuthorizationHeaderValue`, if the test sets one.
        authorization_header_override: Option<String>,
        /// The headers that `CreateApiCallHeaders` returns.
        headers: HttpRequestHeaders,
    }

    impl OAuth2ApiCallDelegate for MockApiCallFlow {
        fn create_api_call_url(&self) -> GURL {
            self.calls
                .create_api_call_url
                .set(self.calls.create_api_call_url.get() + 1);
            create_api_url()
        }

        fn create_api_call_headers(&self) -> HttpRequestHeaders {
            self.calls
                .create_api_call_headers
                .set(self.calls.create_api_call_headers.get() + 1);
            self.headers.clone()
        }

        fn create_authorization_header_value(&self, access_token: &str) -> String {
            self.calls
                .create_authorization_header_value
                .set(self.calls.create_authorization_header_value.get() + 1);
            match &self.authorization_header_override {
                Some(value) => value.clone(),
                None => format!("Bearer {access_token}"),
            }
        }

        fn create_api_call_body(&self) -> Vec<u8> {
            self.calls
                .create_api_call_body
                .set(self.calls.create_api_call_body.get() + 1);
            create_body()
        }

        fn process_api_call_success(
            &mut self,
            _head: Option<&URLResponseHead>,
            _body: Option<Vec<u8>>,
        ) {
            self.calls
                .process_api_call_success
                .set(self.calls.process_api_call_success.get() + 1);
        }

        fn process_api_call_failure(
            &mut self,
            _net_error: Error,
            _head: Option<&URLResponseHead>,
            _body: Option<Vec<u8>>,
        ) {
            self.calls
                .process_api_call_failure
                .set(self.calls.process_api_call_failure.get() + 1);
        }

        fn get_network_traffic_annotation_tag(&self) -> PartialNetworkTrafficAnnotationTag {
            define_partial_network_traffic_annotation(
                StringLiteralToHash::new("oauth2_api_call_flow_test"),
                StringLiteralToHash::new(ANNOTATION_ID),
                "",
            )
        }
    }

    /// A request that the fake network has received.
    #[derive(Default)]
    struct RecordedRequest {
        url: GURL,
        method: Vec<u8>,
        headers: HttpRequestHeaders,
        content_type: Option<String>,
        upload: Option<Vec<u8>>,
        retry_options: Option<(i32, i32)>,
        allow_http_error_results: bool,
    }

    /// The callback that receives the body of a response.
    type BodyCallback = Box<dyn FnOnce(Option<Vec<u8>>)>;

    /// The loader of the fake network. It keeps its request, and completes when
    /// the test responds, as `TestURLLoaderFactory` does with `AddResponse`.
    struct FakeLoader {
        recorded: Rc<RefCell<RecordedRequest>>,
        body_callback: RefCell<Option<BodyCallback>>,
        net_error: Cell<Error>,
        head: RefCell<Option<URLResponseHead>>,
    }

    impl OAuth2SimpleUrlLoader for FakeLoader {
        fn set_retry_options(&self, max_retries: i32, retry_mode: i32) {
            self.recorded.borrow_mut().retry_options = Some((max_retries, retry_mode));
        }

        fn set_allow_http_error_results(&self, allow_http_error_results: bool) {
            self.recorded.borrow_mut().allow_http_error_results = allow_http_error_results;
        }

        fn attach_string_for_upload(&self, upload_data: Vec<u8>, content_type: &str) {
            let mut recorded = self.recorded.borrow_mut();
            recorded.upload = Some(upload_data);
            recorded.content_type = Some(content_type.to_owned());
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

    /// The network of the test: a loader for each request the flow makes.
    #[derive(Default)]
    struct FakeNetwork {
        loaders: RefCell<Vec<Rc<FakeLoader>>>,
    }

    impl OAuth2SimpleUrlLoaderFactory for FakeNetwork {
        fn create_loader(
            &self,
            request: Box<ResourceRequest>,
            _annotation_tag: MojomMutableNetworkTrafficAnnotationTag,
        ) -> Rc<dyn OAuth2SimpleUrlLoader> {
            let recorded = RecordedRequest {
                url: request.url.clone(),
                method: request.method.clone(),
                headers: request.headers.clone(),
                ..RecordedRequest::default()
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
        /// The requests that the flow has made and that were not answered, with
        /// the first one first.
        fn pending_requests(&self) -> Vec<Rc<RefCell<RecordedRequest>>> {
            self.loaders
                .borrow()
                .iter()
                .filter(|loader| loader.body_callback.borrow().is_some())
                .map(|loader| Rc::clone(&loader.recorded))
                .collect()
        }

        /// Answers the first pending request, as `AddResponse` followed by running
        /// the loop does. `succeeds` is false for a network error.
        fn respond(&self, succeeds: bool, response_code: HttpStatusCode, body: &str) {
            let loader = self
                .pending_requests()
                .into_iter()
                .next()
                .and_then(|recorded| {
                    self.loaders
                        .borrow()
                        .iter()
                        .find(|loader| Rc::ptr_eq(&loader.recorded, &recorded))
                        .cloned()
                });
            let Some(loader) = loader else {
                panic!("no request is pending");
            };
            loader.net_error.set(if succeeds { OK } else { ERR_FAILED });
            *loader.head.borrow_mut() = Some(response_head(response_code));
            let callback = loader.body_callback.borrow_mut().take();
            let Some(callback) = callback else {
                panic!("the request is not pending");
            };
            callback(Some(body.as_bytes().to_vec()));
        }
    }

    /// `network::CreateURLResponseHead(response_code)`: a head with the status
    /// line of the code.
    fn response_head(response_code: HttpStatusCode) -> URLResponseHead {
        let raw = format!("HTTP/1.1 {} Status\0\0", response_code.0);
        URLResponseHead {
            headers: Some(MojomHttpResponseHeaders {
                headers: raw.into_bytes(),
            }),
            ..URLResponseHead::default()
        }
    }

    /// The test fixture, `OAuth2ApiCallFlowTest`.
    struct Fixture {
        network: Rc<FakeNetwork>,
        calls: Rc<Calls>,
        flow: OAuth2ApiCallFlow<MockApiCallFlow>,
    }

    impl Fixture {
        fn new() -> Self {
            let network = Rc::new(FakeNetwork::default());
            let calls = Rc::new(Calls::default());
            let flow = OAuth2ApiCallFlow::new(
                MockApiCallFlow {
                    calls: Rc::clone(&calls),
                    authorization_header_override: None,
                    headers: HttpRequestHeaders::new(),
                },
                Rc::clone(&network) as Rc<dyn OAuth2SimpleUrlLoaderFactory>,
            );
            Self {
                network,
                calls,
                flow,
            }
        }

        /// `SetupApiCall`: the expected calls of the delegate, and the response of
        /// the network. The expected calls are counted when the test checks them.
        fn set_authorization_header_override(&mut self, value: Option<&str>) {
            self.flow
                .inner
                .delegate
                .borrow_mut()
                .authorization_header_override = value.map(str::to_owned);
        }

        fn set_headers(&mut self, headers: HttpRequestHeaders) {
            self.flow.inner.delegate.borrow_mut().headers = headers;
        }

        /// The calls made before the request was sent: each is made once.
        fn verify_setup_calls(&self) {
            assert_eq!(self.calls.create_api_call_body.get(), 1);
            assert_eq!(self.calls.create_api_call_url.get(), 1);
            assert_eq!(self.calls.create_api_call_headers.get(), 1);
            assert_eq!(self.calls.create_authorization_header_value.get(), 1);
        }
    }

    #[test]
    fn api_call_succeeds_http_ok() {
        let mut fixture = Fixture::new();
        fixture.flow.start(None, ACCESS_TOKEN);
        fixture.network.respond(true, HttpStatusCode::HTTP_OK, "");
        assert_eq!(fixture.calls.process_api_call_success.get(), 1);
        assert_eq!(fixture.calls.process_api_call_failure.get(), 0);
        fixture.verify_setup_calls();
    }

    #[test]
    fn api_call_succeeds_http_no_content() {
        let mut fixture = Fixture::new();
        fixture.flow.start(None, ACCESS_TOKEN);
        fixture
            .network
            .respond(true, HttpStatusCode::HTTP_NO_CONTENT, "");
        assert_eq!(fixture.calls.process_api_call_success.get(), 1);
        assert_eq!(fixture.calls.process_api_call_failure.get(), 0);
        fixture.verify_setup_calls();
    }

    #[test]
    fn api_call_failure() {
        let mut fixture = Fixture::new();
        fixture.flow.start(None, ACCESS_TOKEN);
        fixture
            .network
            .respond(true, HttpStatusCode::HTTP_UNAUTHORIZED, "");
        assert_eq!(fixture.calls.process_api_call_success.get(), 0);
        assert_eq!(fixture.calls.process_api_call_failure.get(), 1);
        fixture.verify_setup_calls();
    }

    #[test]
    fn expected_http_headers() {
        let mut fixture = Fixture::new();
        fixture.flow.start(None, ACCESS_TOKEN);
        let pending = fixture.network.pending_requests();
        assert_eq!(pending.len(), 1);
        let request = pending[0].borrow();
        assert_eq!(request.url, create_api_url());
        assert_eq!(
            request.headers.get_header(b"Authorization"),
            Some(b"Bearer access_token".to_vec())
        );
        assert_eq!(request.upload.as_deref(), Some(create_body().as_slice()));
        assert_eq!(request.method, b"POST".to_vec());
        assert_eq!(
            request.content_type.as_deref(),
            Some("application/x-www-form-urlencoded")
        );
        assert_eq!(request.retry_options, Some((3, RETRY_ON_NETWORK_CHANGE)));
        assert!(request.allow_http_error_results);
        fixture.verify_setup_calls();
    }

    #[test]
    fn expected_multiple_http_headers() {
        let mut fixture = Fixture::new();
        let mut headers = HttpRequestHeaders::new();
        headers.set_header(b"Test-Header-Field", b"test content");
        fixture.set_headers(headers);
        fixture.flow.start(None, ACCESS_TOKEN);
        let pending = fixture.network.pending_requests();
        assert_eq!(pending.len(), 1);
        let request = pending[0].borrow();
        assert_eq!(request.url, create_api_url());
        assert_eq!(
            request.headers.get_header(b"Authorization"),
            Some(b"Bearer access_token".to_vec())
        );
        assert_eq!(
            request.headers.get_header(b"Test-Header-Field"),
            Some(b"test content".to_vec())
        );
        assert_eq!(request.upload.as_deref(), Some(create_body().as_slice()));
        fixture.verify_setup_calls();
    }

    #[test]
    fn empty_authorization_header() {
        let mut fixture = Fixture::new();
        fixture.set_authorization_header_override(Some(""));
        fixture.flow.start(None, ACCESS_TOKEN);
        let pending = fixture.network.pending_requests();
        assert_eq!(pending.len(), 1);
        let request = pending[0].borrow();
        assert_eq!(request.url, create_api_url());
        assert!(!request.headers.has_header(b"Authorization"));
        assert_eq!(request.upload.as_deref(), Some(create_body().as_slice()));
        fixture.verify_setup_calls();
    }

    #[test]
    fn custom_authorization_header() {
        let mut fixture = Fixture::new();
        fixture.set_authorization_header_override(Some("CustomHeader arbitrary_value"));
        fixture.flow.start(None, ACCESS_TOKEN);
        let pending = fixture.network.pending_requests();
        assert_eq!(pending.len(), 1);
        let request = pending[0].borrow();
        assert_eq!(request.url, create_api_url());
        assert_eq!(
            request.headers.get_header(b"Authorization"),
            Some(b"CustomHeader arbitrary_value".to_vec())
        );
        assert_eq!(request.upload.as_deref(), Some(create_body().as_slice()));
        fixture.verify_setup_calls();
    }
}
