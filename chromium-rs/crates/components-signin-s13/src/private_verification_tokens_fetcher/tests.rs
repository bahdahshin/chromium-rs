// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `private_verification_tokens_fetcher.cc`, with the same inputs and
//! expected values as `private_verification_tokens_fetcher_unittest.cc`.
//!
//! The C++ `TestURLLoaderFactory` is a fake factory here. It calls the
//! interceptor of the test with the request, as the C++ one does, and answers
//! with the reply that the interceptor returns. Without an interceptor the
//! request stays pending, as in C++.

use super::*;

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::RunLoop;
use chromium_base::time::TimeDelta;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Remote};
use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::http_request_headers::{
    HttpRequestHeaderKeyValuePair, HttpRequestHeaders as MojomHttpRequestHeaders,
};
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::{
    DataElement as MojomDataElement, DataElementBytes, URLRequestBody,
};
use chromium_mojom::services::network::public::mojom::url_request::{DataElement, URLRequest};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use components_skills_s1::private_verification_tokens_parameters::get_parameters_for_version;
use net_base_s2::net_error_list::{
    ERR_FAILED, ERR_INSUFFICIENT_RESOURCES, ERR_OUT_OF_MEMORY, ERR_TIMED_OUT,
};
use net_http_s1::http_request_headers::Iterator as HeaderIterator;
use net_http_s1::http_request_headers::{ACCEPT, CONTENT_TYPE};
use services_network_s1::data_element::DataElement as LocalDataElement;
use services_network_s1::resource_request_body::ResourceRequestBody;
use services_network_s1::shared_url_loader_factory::PendingSharedURLLoaderFactory;
use services_network_s7::simple_url_loader::{SimpleURLLoader, SimpleUrlLoaderEnvironment};
use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};
use url_parse_s1::gurl;

/// How often the test watcher looks at the pipes again, in mock time.
const WATCH_INTERVAL: TimeDelta = TimeDelta::from_millis(1);

/// The watchers of the tests. A pipe has no readiness signal here, so the
/// watcher calls `on_ready` after `WATCH_INTERVAL` of mock time. The loader
/// reads what is there, and arms the watcher again if it needs more.
struct PollingWatchers {
    queue: TaskQueue,
}

struct PollingWatcher {
    queue: TaskQueue,
    on_ready: Rc<dyn Fn()>,
}

impl SimpleWatcher for PollingWatcher {
    fn arm_or_notify(&self) {
        let on_ready = self.on_ready.clone();
        self.queue.post_delayed(WATCH_INTERVAL, move || on_ready());
    }
}

impl SimpleWatcherFactory for PollingWatchers {
    fn watch_consumer(
        &self,
        _pipe: &bindings::DataPipeConsumer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(PollingWatcher {
            queue: self.queue.clone(),
            on_ready,
        })
    }

    fn watch_producer(
        &self,
        _pipe: &bindings::DataPipeProducer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(PollingWatcher {
            queue: self.queue.clone(),
            on_ready,
        })
    }
}

/// The environment of the loader: it turns a `ResourceRequest` into the mojom
/// request. The tests send only byte uploads.
struct TestEnvironment {
    queue: TaskQueue,
}

impl SimpleUrlLoaderEnvironment for TestEnvironment {
    fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
        Rc::new(PollingWatchers {
            queue: self.queue.clone(),
        })
    }

    fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
        let mut mojom = URLRequest {
            method: String::from_utf8(request.method.clone()).ok()?,
            url: chromium_mojom::url::mojom::url::Url {
                url: String::from_utf8(request.url.spec().to_vec()).ok()?,
            },
            ..URLRequest::default()
        };
        let mut headers = MojomHttpRequestHeaders::default();
        let mut iterator = HeaderIterator::new(&request.headers);
        while iterator.get_next() {
            headers.headers.push(HttpRequestHeaderKeyValuePair {
                key: String::from_utf8(iterator.name().to_vec()).ok()?,
                value: iterator.value().to_vec(),
            });
        }
        mojom.headers = headers;
        mojom.enable_upload_progress = request.enable_upload_progress;
        mojom.credentials_mode = request.credentials_mode;
        if let Some(body) = request.request_body.as_deref() {
            mojom.request_body = Some(mojom_request_body(body)?);
        }
        Some(mojom)
    }
}

/// The mojom form of a body of byte elements.
fn mojom_request_body(body: &ResourceRequestBody) -> Option<URLRequestBody> {
    let mut elements = Vec::with_capacity(body.elements().len());
    for element in body.elements() {
        match element {
            LocalDataElement::Bytes(bytes) => {
                elements.push(MojomDataElement::Bytes(DataElementBytes {
                    data: bytes.bytes().to_vec(),
                }))
            }
            _ => return None,
        }
    }
    Some(URLRequestBody {
        elements,
        identifier: u64::try_from(body.identifier()).ok()?,
        contains_sensitive_info: body.contains_sensitive_info(),
        allow_http1_for_streaming_upload: body.allow_http1_for_streaming_upload(),
    })
}

const EXPECTED_ACCEPT_HEADER_VALUE: &[u8] = b"application/private-token-response";
const EXPECTED_CONTENT_TYPE_HEADER_VALUE: &[u8] = b"application/private-token-request";
const ISSUER_HOST_HEADER: &[u8] = b"X-Goog-PVT-Issuer-Host";
const ISSUER_PATH_HEADER: &[u8] = b"X-Goog-PVT-Issuer-Path";
const FETCH_TIMEOUT: TimeDelta = TimeDelta::from_minutes(1);
const ISSUER_SERVER_URL: &str = "http://main.example:8080/issuepvt";
const PROXY_SERVER_URL: &str = "https://pvtproxy.googleapis.com/v1:proxyRequest";

/// The reply of the fake server: the body, and the error of the completion.
#[derive(Clone, Debug)]
struct Reply {
    body: Vec<u8>,
    error: i32,
}

impl Reply {
    fn ok(body: &[u8]) -> Self {
        Self {
            body: body.to_vec(),
            error: net_base_s2::net_error_list::OK,
        }
    }
    fn failed(body: &[u8], error: i32) -> Self {
        Self {
            body: body.to_vec(),
            error,
        }
    }
}

type Interceptor = Box<dyn Fn(&URLRequest, u32) -> Reply>;

/// The state that the fake factory and the test share.
struct Shared {
    queue: TaskQueue,
    interceptor: RefCell<Option<Interceptor>>,
    /// The hash codes of the requests that are still pending, as the C++
    /// `pending_requests()` lists them.
    pending_hash_codes: RefCell<Vec<u32>>,
    /// The ends that the fake keeps open: the loader and client sides of each
    /// request, and the receivers of the clones.
    open_pipes: RefCell<Vec<Box<dyn std::any::Any>>>,
}

/// The fake `network::TestURLLoaderFactory`.
struct FakeFactory {
    shared: Rc<Shared>,
}

/// The loader side of a fake request. The tests never redirect, so the fake
/// loader takes no calls.
struct FakeLoader;

impl URLLoader for FakeLoader {
    fn follow_redirect(
        &self,
        _headers_update_params: HttpRequestHeadersUpdateParams,
        _new_url: Option<chromium_mojom::url::mojom::url::Url>,
    ) {
        unreachable!("the tests never follow a redirect");
    }

    fn set_priority(&self, _priority: RequestPriority, _intra_priority_value: i32) {}
}

impl URLLoaderFactory for FakeFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        let client = client.bind();
        let receiver = loader.bind(Rc::new(FakeLoader));
        let hash = traffic_annotation.unique_id_hash_code;
        if self.shared.interceptor.borrow().is_none() {
            // Without an interceptor the request stays pending.
            self.shared.pending_hash_codes.borrow_mut().push(hash);
            self.shared
                .open_pipes
                .borrow_mut()
                .push(Box::new((receiver, client)));
            return;
        }
        self.shared.open_pipes.borrow_mut().push(Box::new(receiver));
        // The interceptor runs as a task, as a network response does. The
        // loader has started its timeout timer by then, as in C++.
        let shared = self.shared.clone();
        self.shared.queue.post(move || {
            let reply = match shared.interceptor.borrow().as_ref() {
                Some(interceptor) => interceptor(&request, hash),
                None => unreachable!("the interceptor was set when the request started"),
            };
            respond(&client, &reply);
            // Keep the client open until the messages are delivered.
            shared.open_pipes.borrow_mut().push(Box::new(client));
        });
    }

    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        let receiver = factory.bind(Rc::new(FakeFactory {
            shared: self.shared.clone(),
        }));
        self.shared.open_pipes.borrow_mut().push(Box::new(receiver));
    }
}

/// Sends the head, the body, and the completion status of `reply` to `client`.
fn respond(client: &Remote<dyn URLLoaderClient>, reply: &Reply) {
    let (producer, consumer) = bindings::data_pipe(reply.body.len().max(1));
    if !reply.body.is_empty() {
        let written = producer.write(&reply.body);
        assert_eq!(written.ok(), Some(reply.body.len()));
    }
    drop(producer);
    let head = URLResponseHead {
        headers: Some(HttpResponseHeaders {
            headers: b"HTTP/1.1 200 OK\0\0".to_vec(),
        }),
        ..URLResponseHead::default()
    };
    // The body that the pipe holds is the decoded body, as `AddResponse` sets it.
    let status = URLLoaderCompletionStatus {
        error_code: reply.error,
        decoded_body_length: ByteSize {
            size: reply.body.len() as u64,
        },
        ..URLLoaderCompletionStatus::default()
    };
    client.call(move |c| c.on_receive_response(head, Some(consumer), None));
    client.call(move |c| c.on_complete(status));
}

/// `PendingSharedURLLoaderFactory` of the fake factory.
struct FakePending {
    shared: Rc<Shared>,
}

impl PendingSharedURLLoaderFactory for FakePending {
    fn create_factory(self: Box<Self>) -> Rc<dyn SharedURLLoaderFactory> {
        Rc::new(FakeFactory {
            shared: self.shared,
        })
    }
}

impl SharedURLLoaderFactory for FakeFactory {
    fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
        Box::new(FakePending {
            shared: self.shared.clone(),
        })
    }
}

/// The value of `key` in the request headers, as the mojom headers hold it.
fn header_value(request: &URLRequest, key: &[u8]) -> Option<Vec<u8>> {
    request
        .headers
        .headers
        .iter()
        .find(|pair| pair.key.as_bytes().eq_ignore_ascii_case(key))
        .map(|pair| pair.value.clone())
}

/// The upload body of `request`, with all of its byte elements joined.
fn upload_data(request: &URLRequest) -> Vec<u8> {
    let Some(body) = request.request_body.as_ref() else {
        return Vec::new();
    };
    body.elements
        .iter()
        .flat_map(|element| match element {
            DataElement::Bytes(bytes) => bytes.data.clone(),
            _ => Vec::new(),
        })
        .collect()
}

/// The fixture of `PrivateVerificationTokensFetcherTest`.
struct Fixture {
    queue: TaskQueue,
    shared: Rc<Shared>,
    issuer_request_url: GURL,
    fetcher: Option<Box<PrivateVerificationTokensFetcher>>,
}

/// The result of one call to `try_get_tokens`, as `TestFuture` gives it.
type Outcome = Rc<RefCell<Option<Result<Vec<u8>, TryGetTokensResult>>>>;

impl Fixture {
    fn new() -> Self {
        let queue = TaskQueue::default();
        let shared = Rc::new(Shared {
            queue: queue.clone(),
            interceptor: RefCell::new(None),
            pending_hash_codes: RefCell::new(Vec::new()),
            open_pipes: RefCell::new(Vec::new()),
        });
        SimpleURLLoader::set_environment(Rc::new(TestEnvironment {
            queue: queue.clone(),
        }));
        let issuer_request_url = gurl(ISSUER_SERVER_URL);
        let fetcher = PrivateVerificationTokensFetcher::create(
            issuer_request_url.clone(),
            Some(pending(&shared)),
            max_response_body_size(),
            queue.clone(),
        );
        assert!(fetcher.is_some());
        Self {
            queue,
            shared,
            issuer_request_url,
            fetcher,
        }
    }

    fn set_interceptor(&self, interceptor: impl Fn(&URLRequest, u32) -> Reply + 'static) {
        *self.shared.interceptor.borrow_mut() = Some(Box::new(interceptor));
    }

    fn fetcher(&self) -> &PrivateVerificationTokensFetcher {
        self.fetcher.as_deref().expect("the fixture has a fetcher")
    }

    /// Calls `try_get_tokens` and runs the queue until the callback is called,
    /// as `future.Wait()` does.
    fn try_get(&self, fetcher: &PrivateVerificationTokensFetcher, body: &[u8]) -> Outcome {
        let outcome: Outcome = Rc::new(RefCell::new(None));
        let run_loop = RunLoop::default();
        let quit = run_loop.quit_closure();
        let slot = outcome.clone();
        fetcher.try_get_tokens(
            body,
            Box::new(move |result| {
                *slot.borrow_mut() = Some(result);
                quit();
            }),
        );
        assert!(run_loop.run(&self.queue), "the callback must be called");
        outcome
    }

    fn pending_hash_codes(&self) -> Vec<u32> {
        self.shared.pending_hash_codes.borrow().clone()
    }
}

fn pending(shared: &Rc<Shared>) -> Box<dyn PendingSharedURLLoaderFactory> {
    Box::new(FakePending {
        shared: shared.clone(),
    })
}

/// `MaxResponseBodySize()`: the limit of version 1 of the parameters.
fn max_response_body_size() -> usize {
    let params = get_parameters_for_version(1).expect("version 1 has parameters");
    params.max_response_body_size as usize
}

/// The value of the body of a successful outcome.
fn body_of(outcome: &Outcome) -> Vec<u8> {
    match outcome.borrow().as_ref() {
        Some(Ok(body)) => body.clone(),
        other => panic!("expected a body, got {other:?}"),
    }
}

/// The error of a failed outcome.
fn error_of(outcome: &Outcome) -> TryGetTokensResult {
    match outcome.borrow().as_ref() {
        Some(Err(error)) => *error,
        other => panic!("expected an error, got {other:?}"),
    }
}

/// Checks the request of the issuer, as the interceptor of the C++ tests does,
/// and gives the reply.
fn check_issuer_request(request: &URLRequest, expected_body: &[u8]) {
    assert_eq!(request.url.url, ISSUER_SERVER_URL);
    assert_eq!(request.method, "POST");
    assert_eq!(
        request.credentials_mode,
        chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode::kInclude
    );
    assert_eq!(
        header_value(request, ACCEPT),
        Some(EXPECTED_ACCEPT_HEADER_VALUE.to_vec())
    );
    assert_eq!(
        header_value(request, CONTENT_TYPE),
        Some(EXPECTED_CONTENT_TYPE_HEADER_VALUE.to_vec())
    );
    assert!(header_value(request, ISSUER_HOST_HEADER).is_none());
    assert!(header_value(request, ISSUER_PATH_HEADER).is_none());
    assert!(request.request_body.is_some());
    assert_eq!(upload_data(request), expected_body);
}

#[test]
fn try_get_tokens_success() {
    let fixture = Fixture::new();
    let request_body = b"token-request-bytes";
    let response_body = b"token-response-bytes";
    fixture.set_interceptor(move |request, _| {
        check_issuer_request(request, request_body);
        Reply::ok(response_body)
    });
    let outcome = fixture.try_get(fixture.fetcher(), request_body);
    assert_eq!(body_of(&outcome), response_body);
}

#[test]
fn empty_response() {
    let fixture = Fixture::new();
    let request_body = b"token-request-bytes";
    fixture.set_interceptor(move |request, _| {
        check_issuer_request(request, request_body);
        Reply::ok(b"")
    });
    let outcome = fixture.try_get(fixture.fetcher(), request_body);
    assert_eq!(body_of(&outcome), b"");
}

#[test]
fn large_response_within_limit() {
    let fixture = Fixture::new();
    let request_body = b"token-request-bytes";
    let response_body = vec![b'a'; max_response_body_size()];
    let expected = response_body.clone();
    fixture.set_interceptor(move |request, _| {
        check_issuer_request(request, request_body);
        Reply::ok(&response_body)
    });
    let outcome = fixture.try_get(fixture.fetcher(), request_body);
    assert_eq!(body_of(&outcome), expected);
}

#[test]
fn large_response_over_limit() {
    let fixture = Fixture::new();
    let request_body = b"token-request-bytes";
    let response_body = vec![b'a'; max_response_body_size() + 1];
    fixture.set_interceptor(move |request, _| {
        check_issuer_request(request, request_body);
        Reply::ok(&response_body)
    });
    let outcome = fixture.try_get(fixture.fetcher(), request_body);
    let error = error_of(&outcome);
    assert_eq!(error.error, TryGetTokensError::NetNotOk);
    assert_eq!(error.network_error_code, ERR_INSUFFICIENT_RESOURCES);
}

#[test]
fn out_of_memory() {
    let fixture = Fixture::new();
    fixture.set_interceptor(|_, _| Reply::failed(b"", ERR_OUT_OF_MEMORY));
    let outcome = fixture.try_get(fixture.fetcher(), b"");
    let error = error_of(&outcome);
    assert_eq!(error.error, TryGetTokensError::NetNotOk);
    assert_eq!(error.network_error_code, ERR_OUT_OF_MEMORY);
}

#[test]
fn delayed_request_within_limit() {
    let fixture = Fixture::new();
    let request_body = b"some-request";
    let response_body = b"some-response";
    let queue = fixture.queue.clone();
    fixture.set_interceptor(move |request, _| {
        check_issuer_request(request, request_body);
        queue.fast_forward_by(FETCH_TIMEOUT - TimeDelta::from_secs(1));
        Reply::ok(response_body)
    });
    let outcome = fixture.try_get(fixture.fetcher(), request_body);
    assert_eq!(body_of(&outcome), response_body);
}

#[test]
fn request_timeout() {
    let fixture = Fixture::new();
    let request_body = b"some-request";
    let response_body = b"some-response";
    let queue = fixture.queue.clone();
    fixture.set_interceptor(move |request, _| {
        check_issuer_request(request, request_body);
        queue.fast_forward_by(FETCH_TIMEOUT);
        Reply::ok(response_body)
    });
    let outcome = fixture.try_get(fixture.fetcher(), request_body);
    let error = error_of(&outcome);
    assert_eq!(error.error, TryGetTokensError::NetNotOk);
    assert_eq!(error.network_error_code, ERR_TIMED_OUT);
}

#[test]
fn traffic_annotation() {
    let fixture = Fixture::new();
    // No interceptor: the request stays pending until the timeout.
    let outcome = fixture.try_get(fixture.fetcher(), b"dummy_body");
    assert!(outcome.borrow().is_some());
    let pending = fixture.pending_hash_codes();
    assert_eq!(pending.len(), 1);
    let expected = net_log_s1::network_traffic_annotation::define_network_traffic_annotation(
        net_log_s1::network_traffic_annotation::StringLiteralToHash::new(
            "private_verification_tokens_service_get_tokens",
        ),
        "",
    );
    assert_eq!(pending[0] as i32, expected.unique_id_hash_code);
}

#[test]
fn null_url_loader_factory() {
    assert!(PrivateVerificationTokensFetcher::create(
        gurl("http://example.com"),
        None,
        0,
        TaskQueue::default(),
    )
    .is_none());
}

#[test]
fn invalid_url() {
    let queue = TaskQueue::default();
    let shared = Rc::new(Shared {
        queue: queue.clone(),
        interceptor: RefCell::new(None),
        pending_hash_codes: RefCell::new(Vec::new()),
        open_pipes: RefCell::new(Vec::new()),
    });
    assert!(PrivateVerificationTokensFetcher::create(
        GURL::default(),
        Some(pending(&shared)),
        0,
        queue
    )
    .is_none());
}

#[test]
fn try_get_tokens_via_proxy_success() {
    let fixture = Fixture::new();
    let proxy_url = gurl(PROXY_SERVER_URL);
    let proxy_fetcher = PrivateVerificationTokensFetcher::create_for_proxy(
        fixture.issuer_request_url.clone(),
        proxy_url.clone(),
        Some(pending(&fixture.shared)),
        max_response_body_size(),
        fixture.queue.clone(),
    )
    .expect("the proxy fetcher is created");
    let request_body = b"token-request-bytes";
    let response_body = b"token-response-bytes";
    let expected_proxy = proxy_url.spec().to_vec();
    fixture.set_interceptor(move |request, _| {
        assert_eq!(request.url.url.as_bytes(), expected_proxy.as_slice());
        assert_eq!(request.method, "POST");
        assert_eq!(
            request.credentials_mode,
            chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode::kOmit
        );
        assert_eq!(
            header_value(request, ACCEPT),
            Some(EXPECTED_ACCEPT_HEADER_VALUE.to_vec())
        );
        assert_eq!(
            header_value(request, CONTENT_TYPE),
            Some(EXPECTED_CONTENT_TYPE_HEADER_VALUE.to_vec())
        );
        assert_eq!(
            header_value(request, ISSUER_HOST_HEADER),
            Some(b"main.example".to_vec())
        );
        assert_eq!(
            header_value(request, ISSUER_PATH_HEADER),
            Some(b"/issuepvt".to_vec())
        );
        assert!(request.request_body.is_some());
        assert_eq!(upload_data(request), b"token-request-bytes");
        Reply::ok(b"token-response-bytes")
    });
    let outcome = fixture.try_get(&proxy_fetcher, request_body);
    assert_eq!(body_of(&outcome), response_body);
}

#[test]
fn proxy_traffic_annotation() {
    let fixture = Fixture::new();
    let proxy_fetcher = PrivateVerificationTokensFetcher::create_for_proxy(
        fixture.issuer_request_url.clone(),
        gurl(PROXY_SERVER_URL),
        Some(pending(&fixture.shared)),
        max_response_body_size(),
        fixture.queue.clone(),
    )
    .expect("the proxy fetcher is created");
    let _outcome = fixture.try_get(&proxy_fetcher, b"dummy_body");
    let pending = fixture.pending_hash_codes();
    assert_eq!(pending.len(), 1);
    let expected = net_log_s1::network_traffic_annotation::define_network_traffic_annotation(
        net_log_s1::network_traffic_annotation::StringLiteralToHash::new(
            "private_verification_tokens_service_get_proxied_tokens",
        ),
        "",
    );
    assert_eq!(pending[0] as i32, expected.unique_id_hash_code);
}

#[test]
fn try_get_tokens_via_proxy_network_error() {
    let fixture = Fixture::new();
    let proxy_url = gurl(PROXY_SERVER_URL);
    let proxy_fetcher = PrivateVerificationTokensFetcher::create_for_proxy(
        fixture.issuer_request_url.clone(),
        proxy_url.clone(),
        Some(pending(&fixture.shared)),
        max_response_body_size(),
        fixture.queue.clone(),
    )
    .expect("the proxy fetcher is created");
    let request_body = b"token-request-bytes";
    let expected_proxy = proxy_url.spec().to_vec();
    fixture.set_interceptor(move |request, _| {
        assert_eq!(request.url.url.as_bytes(), expected_proxy.as_slice());
        assert_eq!(
            request.credentials_mode,
            chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode::kOmit
        );
        assert!(request.request_body.is_some());
        assert_eq!(upload_data(request), b"token-request-bytes");
        Reply::failed(b"", ERR_FAILED)
    });
    let outcome = fixture.try_get(&proxy_fetcher, request_body);
    let error = error_of(&outcome);
    assert_eq!(error.error, TryGetTokensError::NetNotOk);
    assert_eq!(error.network_error_code, ERR_FAILED);
}

#[test]
fn invalid_proxy_url() {
    let queue = TaskQueue::default();
    let shared = Rc::new(Shared {
        queue: queue.clone(),
        interceptor: RefCell::new(None),
        pending_hash_codes: RefCell::new(Vec::new()),
        open_pipes: RefCell::new(Vec::new()),
    });
    assert!(PrivateVerificationTokensFetcher::create_for_proxy(
        gurl(ISSUER_SERVER_URL),
        GURL::default(),
        Some(pending(&shared)),
        0,
        queue.clone(),
    )
    .is_none());
    assert!(PrivateVerificationTokensFetcher::create_for_proxy(
        gurl(ISSUER_SERVER_URL),
        gurl("invalid-url"),
        Some(pending(&shared)),
        0,
        queue,
    )
    .is_none());
}

#[test]
fn proxy_with_malformed_issuer_request_url() {
    let queue = TaskQueue::default();
    let shared = Rc::new(Shared {
        queue: queue.clone(),
        interceptor: RefCell::new(None),
        pending_hash_codes: RefCell::new(Vec::new()),
        open_pipes: RefCell::new(Vec::new()),
    });
    let proxy_url = gurl(PROXY_SERVER_URL);
    // A query string is rejected in proxy mode.
    assert!(PrivateVerificationTokensFetcher::create_for_proxy(
        gurl("https://issuer.example/issuepvt?foo=bar"),
        proxy_url.clone(),
        Some(pending(&shared)),
        0,
        queue.clone(),
    )
    .is_none());
    // A ref is rejected in proxy mode.
    assert!(PrivateVerificationTokensFetcher::create_for_proxy(
        gurl("https://issuer.example/issuepvt#fragment"),
        proxy_url.clone(),
        Some(pending(&shared)),
        0,
        queue.clone(),
    )
    .is_none());
    // A URL without a host or a path is rejected in proxy mode.
    assert!(PrivateVerificationTokensFetcher::create_for_proxy(
        gurl("data:text/plain;base64,SGVsbG8="),
        proxy_url.clone(),
        Some(pending(&shared)),
        0,
        queue.clone(),
    )
    .is_none());
    assert!(PrivateVerificationTokensFetcher::create_for_proxy(
        gurl("about:blank"),
        proxy_url,
        Some(pending(&shared)),
        0,
        queue,
    )
    .is_none());
}
