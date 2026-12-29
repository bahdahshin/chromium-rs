// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/session_api/join_session_request_unittest.cc`.
//!
//! The C++ tests send the request to an embedded test server. Here the URL
//! loader factory is a fake: it records each request it receives, and it
//! answers through the client pipe with the status and body of the test's
//! responder. The loader of `services-network-s7` runs on the same task queue
//! as the test, so `run_until_idle` delivers the answer, as the C++ test waits
//! for the future.

#![allow(clippy::expect_used)]

use super::*;
use chromeos_ash_s1::boca_constants::MAIN_STUDENT_GROUP_NAME;
use chromium_base::task::TaskQueue;
use chromium_base::time::TimeTicks;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver};
use chromium_mojom::services::network::public::mojom::http_request_headers::{
    HttpRequestHeaderKeyValuePair, HttpRequestHeaders,
};
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{URLLoader, URLLoaderClient};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::{
    DataElement, DataElementBytes, URLRequest, URLRequestBody,
};
use chromium_proto::chromeos::ash::components::boca::proto::bundle::UrlType;
use google_apis_common_s1::base_requests::AuthenticatedRequestInterface;
use services_network_s1::data_element::DataElement as NetworkDataElement;
use services_network_s4::url_loader_completion_status::from_error_code;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::environment::SimpleUrlLoaderEnvironment;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};
use std::cell::RefCell;
use std::rc::Rc;

/// The base URL of the test server of the C++ test.
const TEST_SERVER_URL: &str = "http://127.0.0.1/";
const USER_AGENT: &str = "test-user-agent";
/// The access token of `DummyAuthService`.
const ACCESS_TOKEN: &str = "dummy";
const DEVICE_ID: &str = "deviceId";
const JOIN_CODE: &str = "code";
/// `net::HTTP_OK`.
const HTTP_OK: u16 = 200;
/// `net::HTTP_INTERNAL_SERVER_ERROR`.
const HTTP_INTERNAL_SERVER_ERROR: u16 = 500;
/// `net::OK`.
const NET_OK: i32 = 0;

const SUCCESSFUL_BODY: &str = r#"
          {
            "sessionId": "111",
            "duration": {
              "seconds": 120
            },
            "studentStatuses": {},
            "roster": {
              "studentGroups": []
            },
            "sessionState": "ACTIVE",
            "studentGroupConfigs": {
              "main": {
                "captionsConfig": {},
                "onTaskConfig": {
                  "activeBundle": {
                    "contentConfigs": []
                  }
                }
              }
            },
            "teacher": {
              "gaiaId": "1"
            }
          }
    "#;

/// `MockRequestHandler::CreateResponseWithUrlType`: a session with one content
/// config of the URL type `url_type`.
fn url_type_body(url_type: &str) -> String {
    replace_string_placeholders(
        r#"
          {
            "sessionId": "111",
            "duration": {
              "seconds": 120
            },
            "sessionState": "ACTIVE",
            "studentGroupConfigs": {
              "main": {
                "onTaskConfig": {
                  "activeBundle": {
                    "contentConfigs": [
                      {
                        "title": "gemini",
                        "url": "https://gemini.google.com",
                        "urlType": "$1"
                      }
                    ]
                  }
                }
              }
            },
            "teacher": {
              "gaiaId": "1"
            }
          }
        "#,
        &[url_type],
    )
}

/// A request as the fake server received it.
#[derive(Clone, Debug)]
struct RecordedRequest {
    method: String,
    url: String,
    headers: Vec<HttpRequestHeaderKeyValuePair>,
    body: Option<Vec<u8>>,
}

/// Gives the status and the body of the answer to a request.
type Responder = Rc<dyn Fn(&RecordedRequest) -> (u16, Vec<u8>)>;

/// The URL loader factory of the test. It records the requests and answers
/// each one through its client.
struct FakeServer {
    responder: Responder,
    requests: RefCell<Vec<RecordedRequest>>,
    /// The loaders of the requests, which must stay bound until the test ends.
    loaders: RefCell<Vec<Receiver<dyn URLLoader>>>,
}

impl FakeServer {
    fn new(responder: Responder) -> Self {
        Self {
            responder,
            requests: RefCell::new(Vec::new()),
            loaders: RefCell::new(Vec::new()),
        }
    }
}

impl URLLoaderFactory for FakeServer {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        let body = match request
            .request_body
            .as_ref()
            .and_then(|body| body.elements.first())
        {
            Some(DataElement::Bytes(bytes)) => Some(bytes.data.clone()),
            _ => None,
        };
        let recorded = RecordedRequest {
            method: request.method.clone(),
            url: request.url.url.clone(),
            headers: request.headers.headers.clone(),
            body,
        };
        let (status, response_body) = (self.responder)(&recorded);
        self.requests.borrow_mut().push(recorded);
        self.loaders
            .borrow_mut()
            .push(loader.bind(Rc::new(FakeLoader)));

        let client = client.bind();
        let head = URLResponseHead {
            headers: Some(MojomResponseHeaders {
                headers: format!("HTTP/1.1 {status} Test\0\0").into_bytes(),
            }),
            ..URLResponseHead::default()
        };
        let (producer, consumer) = bindings::data_pipe(response_body.len().max(1));
        let written = producer.write(&response_body);
        debug_assert_eq!(written.ok(), Some(response_body.len()));
        drop(producer);
        let mut completion = from_error_code(NET_OK, TimeTicks::default());
        completion.decoded_body_length.size = response_body.len() as u64;
        client.call(move |c| c.on_receive_response(head, Some(consumer), None));
        client.call(move |c| c.on_complete(completion));
    }

    fn clone(&self, factory: PendingReceiver<dyn URLLoaderFactory>) {
        // The test uses one factory, so a clone's receiver is dropped.
        drop(factory);
    }
}

/// The loader of a request. The fake answers through the client, not through
/// the loader, so the loader has no calls to make.
struct FakeLoader;

impl URLLoader for FakeLoader {
    fn follow_redirect(
        &self,
        _headers_update_params: chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams,
        _new_url: Option<chromium_mojom::url::mojom::url::Url>,
    ) {
    }

    fn set_priority(
        &self,
        _priority: chromium_mojom::services::network::public::mojom::request_priority::RequestPriority,
        _intra_priority_value: i32,
    ) {
    }
}

/// The request sender of the test: the task queue of the test, and the fake
/// server as its URL loader factory.
struct FakeSender {
    queue: TaskQueue,
    factory: Rc<dyn URLLoaderFactory>,
}

impl RequestSender for FakeSender {
    fn get_traffic_annotation_tag(&self) -> MutableNetworkTrafficAnnotationTag {
        MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: 0,
        }
    }

    fn url_loader_factory(&self) -> Option<Rc<dyn URLLoaderFactory>> {
        Some(self.factory.clone())
    }

    fn task_runner(&self) -> TaskQueue {
        self.queue.clone()
    }

    fn blocking_task_runner(&self) -> TaskQueue {
        self.queue.clone()
    }

    fn request_finished(&self, _request: &UrlFetchRequestBase) {}
}

/// The watcher of the test: it wakes its reader on the queue.
struct FakeWatcher {
    queue: TaskQueue,
    on_ready: Rc<dyn Fn()>,
}

impl SimpleWatcher for FakeWatcher {
    fn arm_or_notify(&self) {
        let on_ready = self.on_ready.clone();
        self.queue.post(move || on_ready());
    }
}

/// The environment that `SimpleURLLoader` uses in the test.
struct FakeEnvironment {
    queue: TaskQueue,
}

impl SimpleWatcherFactory for FakeEnvironment {
    fn watch_consumer(
        &self,
        _pipe: &bindings::DataPipeConsumer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(FakeWatcher {
            queue: self.queue.clone(),
            on_ready,
        })
    }

    fn watch_producer(
        &self,
        _pipe: &bindings::DataPipeProducer,
        on_ready: Rc<dyn Fn()>,
    ) -> Box<dyn SimpleWatcher> {
        Box::new(FakeWatcher {
            queue: self.queue.clone(),
            on_ready,
        })
    }
}

impl SimpleUrlLoaderEnvironment for FakeEnvironment {
    fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
        Rc::new(FakeEnvironment {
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
        let mut headers = HttpRequestHeaders::default();
        let mut it = net_http_s1::http_request_headers::Iterator::new(&request.headers);
        while it.get_next() {
            headers.headers.push(HttpRequestHeaderKeyValuePair {
                key: String::from_utf8(it.name().to_vec()).ok()?,
                value: it.value().to_vec(),
            });
        }
        mojom.headers = headers;
        mojom.request_body = request.request_body.as_ref().map(|body| URLRequestBody {
            elements: body
                .elements()
                .iter()
                .filter_map(|element| match element {
                    NetworkDataElement::Bytes(bytes) => {
                        Some(DataElement::Bytes(DataElementBytes {
                            data: bytes.bytes().to_vec(),
                        }))
                    }
                    _ => None,
                })
                .collect(),
            ..URLRequestBody::default()
        });
        Some(mojom)
    }
}

/// Sets the environment of the loaders of this thread, which runs on `queue`.
fn install_environment(queue: &TaskQueue) {
    SimpleURLLoader::set_environment(Rc::new(FakeEnvironment {
        queue: queue.clone(),
    }));
}

/// The student of the tests: `set_gaia_id("1")` and the other fields of the
/// C++ fixture.
fn student() -> UserIdentity {
    UserIdentity {
        gaia_id: "1".to_owned(),
        full_name: "Student one".to_owned(),
        email: "user@gmail.com".to_owned(),
        photo_url: "http://photo".to_owned(),
        ..UserIdentity::default()
    }
}

type Outcome = Rc<RefCell<Option<Result<Box<Session>, ApiErrorCode>>>>;

fn recording_callback(outcome: &Outcome) -> JoinSessionCallback {
    let outcome = Rc::clone(outcome);
    Box::new(move |result| *outcome.borrow_mut() = Some(result))
}

/// One join request run to the end of the queue.
struct JoinRun {
    /// Kept alive until the test ends, as the sender keeps the C++ request.
    _request: JoinSessionRequest,
    server: Rc<FakeServer>,
    outcome: Outcome,
}

/// `JoinSessionRequest` as the C++ test builds it: the request is started with
/// the dummy token and the test user agent, and the queue runs until idle.
fn run_join(responder: Responder) -> JoinRun {
    let queue = TaskQueue::default();
    install_environment(&queue);
    let server = Rc::new(FakeServer::new(responder));
    let factory: Rc<dyn URLLoaderFactory> = server.clone();
    let sender: Rc<dyn RequestSender> = Rc::new(FakeSender {
        queue: queue.clone(),
        factory,
    });
    let outcome: Outcome = Rc::new(RefCell::new(None));
    let request = JoinSessionRequest::new(
        sender,
        "https://test".to_owned(),
        student(),
        DEVICE_ID.to_owned(),
        JOIN_CODE.to_owned(),
        recording_callback(&outcome),
        FeatureList::default(),
    );
    request.override_url_for_testing(TEST_SERVER_URL.to_owned());
    request.start(
        ACCESS_TOKEN,
        USER_AGENT,
        Rc::new(|_: &dyn AuthenticatedRequestInterface| {}),
    );
    queue.run_until_idle();
    JoinRun {
        _request: request,
        server,
        outcome,
    }
}

/// The checks of the C++ tests on the one request that the server received.
fn assert_join_request_received(server: &FakeServer, expected_body: &str) {
    let requests = server.requests.borrow();
    assert_eq!(requests.len(), 1, "the server gets one request");
    let request = &requests[0];
    assert_eq!("POST", request.method);

    let url = url_parse_s1::gurl(&request.url);
    assert_eq!(b"/v1/students/1/session:join".as_slice(), url.path());

    let content_type = request
        .headers
        .iter()
        .find(|header| header.key == "Content-Type")
        .map(|header| header.value.clone());
    assert_eq!(Some(b"application/json".to_vec()), content_type);

    assert_eq!(Some(expected_body.as_bytes()), request.body.as_deref());
}

const EXPECTED_JOIN_BODY: &str = "{\"deviceInfo\":{\"deviceId\":\"deviceId\"},\"sessionJoinCode\":\"code\",\"student\":{\"email\":\"user@gmail.com\",\"fullName\":\"Student one\",\"gaiaId\":\"1\",\"photoUrl\":\"http://photo\"}}";

#[test]
fn join_session_with_and_succeed() {
    let run = run_join(Rc::new(|_: &RecordedRequest| {
        (HTTP_OK, SUCCESSFUL_BODY.as_bytes().to_vec())
    }));

    assert_join_request_received(&run.server, EXPECTED_JOIN_BODY);
    let result = run.outcome.borrow_mut().take();
    let result = result.expect("the callback ran");
    assert!(result.is_ok(), "the join succeeds");
}

#[test]
fn join_session_and_fail() {
    let run = run_join(Rc::new(|_: &RecordedRequest| {
        (HTTP_INTERNAL_SERVER_ERROR, Vec::new())
    }));

    assert_join_request_received(&run.server, EXPECTED_JOIN_BODY);
    let result = run.outcome.borrow_mut().take();
    let result = result.expect("the callback ran");
    assert_eq!(
        Err(ApiErrorCode::HTTP_INTERNAL_SERVER_ERROR),
        result.map(|_| ())
    );
}

/// `JoinSessionUrlTypeTest.JoinSessionAndVerifyUrlType`, one case per
/// instantiation of the C++ `INSTANTIATE_TEST_SUITE_P`.
fn join_session_and_verify_url_type(url_type_str: &str, expected_url_type: UrlType) {
    let body = url_type_body(url_type_str);
    let run = run_join(Rc::new(move |_: &RecordedRequest| {
        (HTTP_OK, body.clone().into_bytes())
    }));

    let result = run.outcome.borrow_mut().take();
    let result = result.expect("the callback ran");
    let session = result.expect("the join succeeds");
    let group = session
        .student_group_configs
        .get(MAIN_STUDENT_GROUP_NAME)
        .expect("the session has the main student group");
    let content_configs = &group
        .on_task_config
        .as_ref()
        .and_then(|config| config.active_bundle.as_ref())
        .expect("the main group has an active bundle")
        .content_configs;
    assert_eq!(1, content_configs.len());

    assert_eq!("gemini", content_configs[0].title);
    assert_eq!("https://gemini.google.com", content_configs[0].url());
    assert_eq!(expected_url_type, content_configs[0].url_type);
}

#[test]
fn join_session_and_verify_url_type_gemini_regular() {
    join_session_and_verify_url_type("URL_TYPE_GEMINI_REGULAR", UrlType::URL_TYPE_GEMINI_REGULAR);
}

#[test]
fn join_session_and_verify_url_type_gemini_guided_learning() {
    join_session_and_verify_url_type(
        "URL_TYPE_GEMINI_GUIDED_LEARNING",
        UrlType::URL_TYPE_GEMINI_GUIDED_LEARNING,
    );
}

#[test]
fn join_session_and_verify_url_type_url_type_unspecified() {
    join_session_and_verify_url_type("URL_TYPE_UNSPECIFIED", UrlType::URL_TYPE_UNSPECIFIED);
}

#[test]
fn join_session_and_verify_url_type_url_type_invalid() {
    join_session_and_verify_url_type("INVALID_TYPE", UrlType::URL_TYPE_UNSPECIFIED);
}
