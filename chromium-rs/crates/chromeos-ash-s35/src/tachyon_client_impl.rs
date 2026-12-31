// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/ash/components/boca/babelorca/tachyon_client_impl.h` and
//! `tachyon_client_impl.cc`.
//!
//! [`TachyonClientImpl`] sends a Tachyon request with a `SimpleURLLoader`, and
//! passes the result to the response handling of `tachyon_client`.

use std::rc::{Rc, Weak};

use chromeos_ash_s12::tachyon_response::TachyonResponse;
use chromeos_ash_s14::tachyon_client::{
    handle_response, maybe_record_uma, AuthFailureCallback, TachyonClient, UrlLoaderResponse,
};
use chromeos_ash_s2::request_data_wrapper::RequestDataWrapper;
use chromeos_ash_s2::tachyon_constants::OAUTH_HEADER_TEMPLATE;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_http_s1::http_request_headers::POST_METHOD;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_parse_s1::gurl;

/// `kMaxResponseBodySize`: the largest body that the client reads, 1 MiB.
const MAX_RESPONSE_BODY_SIZE: usize = 1024 * 1024;

/// `TachyonClientImpl`: sends the requests of Tachyon.
pub struct TachyonClientImpl {
    queue: TaskQueue,
    url_loader_factory: Rc<dyn URLLoaderFactory>,
    histograms: Histograms,
    /// Dropped with the client. The response callbacks hold a `Weak` to it, as
    /// the C++ `WeakPtrFactory` does.
    alive: Rc<()>,
}

impl TachyonClientImpl {
    /// The constructor of the C++ class. `queue` is the sequence of the loaders,
    /// and `histograms` receives the UMA values of the responses.
    pub fn new(
        queue: TaskQueue,
        url_loader_factory: Rc<dyn URLLoaderFactory>,
        histograms: Histograms,
    ) -> Self {
        Self {
            queue,
            url_loader_factory,
            histograms,
            alive: Rc::new(()),
        }
    }
}

impl TachyonClient for TachyonClientImpl {
    /// `StartRequest`: sends the request with the OAuth token in the
    /// `Authorization` header.
    fn start_request(
        &self,
        request_data: Box<RequestDataWrapper<TachyonResponse>>,
        oauth_token: String,
        auth_failure_cb: AuthFailureCallback,
    ) {
        let mut resource_request = Box::new(ResourceRequest::default());
        resource_request.url = gurl(&request_data.url);
        resource_request.load_flags = LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE;
        resource_request.credentials_mode =
            chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode::kOmit;
        resource_request.method = POST_METHOD.to_vec();
        // `oauth_token.c_str()` is read up to its first NUL byte when it is
        // formatted with `%s`.
        let token = oauth_token.split('\0').next().unwrap_or("");
        let header = OAUTH_HEADER_TEMPLATE.replacen("%s", token, 1);
        resource_request
            .headers
            .add_header_from_string(header.as_bytes());

        let annotation = MutableNetworkTrafficAnnotationTag {
            // The hash code is copied bit for bit, as the C++ conversion does.
            unique_id_hash_code: request_data.annotation_tag.unique_id_hash_code as u32,
        };
        let loader = Rc::new(SimpleURLLoader::create(
            self.queue.clone(),
            resource_request,
            annotation,
        ));
        loader.attach_string_for_upload(
            request_data.content_data.clone(),
            Some(request_data.content_type.as_bytes()),
        );
        if request_data.max_retries > 0 {
            let retry_mode = SimpleURLLoader::RETRY_ON_5XX
                | SimpleURLLoader::RETRY_ON_NETWORK_CHANGE
                | SimpleURLLoader::RETRY_ON_NAME_NOT_RESOLVED;
            loader.set_retry_options(request_data.max_retries, retry_mode);
        }

        let alive: Weak<()> = Rc::downgrade(&self.alive);
        let histograms = self.histograms.clone();
        let body_cb: Box<dyn FnOnce(Option<Vec<u8>>)> = {
            let loader = loader.clone();
            Box::new(move |response_body: Option<Vec<u8>>| {
                // The C++ weak pointer is invalid once the client is destroyed:
                // the response is dropped, with the loader and the request.
                if alive.upgrade().is_none() {
                    return;
                }
                on_response(
                    &histograms,
                    LoaderResponse(loader),
                    request_data,
                    auth_failure_cb,
                    response_body,
                );
            })
        };
        loader.download_to_string(
            Some(self.url_loader_factory.clone()),
            body_cb,
            MAX_RESPONSE_BODY_SIZE,
        );
    }
}

/// `TachyonClientImpl::OnResponse`: records the UMA value, then handles the
/// response.
fn on_response(
    histograms: &Histograms,
    url_loader: LoaderResponse,
    request_data: Box<RequestDataWrapper<TachyonResponse>>,
    auth_failure_cb: AuthFailureCallback,
    response_body: Option<Vec<u8>>,
) {
    maybe_record_uma(&url_loader, request_data.uma_name.as_deref(), histograms);
    handle_response(url_loader, request_data, auth_failure_cb, response_body);
}

/// The response of a loader as `HandleResponse` and `MaybeRecordUma` read it.
/// It owns the loader, as the C++ `unique_ptr` does.
struct LoaderResponse(Rc<SimpleURLLoader>);

impl UrlLoaderResponse for LoaderResponse {
    fn net_error(&self) -> i32 {
        self.0.net_error()
    }

    fn http_status_code(&self) -> Option<i32> {
        self.0.with_response_info(|head| {
            let raw = head?.headers.as_ref()?;
            Some(HttpResponseHeaders::new(&HeaderDeps, &raw.headers).response_code())
        })
    }
}

/// The parts of the response-header parser that the status line needs. The
/// dates and content types of the headers are not read here, so their
/// callbacks give no value.
struct HeaderDeps;

impl ResponseHeadersDeps for HeaderDeps {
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

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use chromeos_ash_s12::tachyon_response::{Status, TachyonResponse};
    use chromeos_ash_s14::tachyon_client::TachyonClient;
    use chromeos_ash_s2::request_data_wrapper::RequestDataWrapper;
    use chromium_base::metrics::Histograms;
    use chromium_base::task::TaskQueue;
    use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver, Remote};
    use chromium_mojom::mojo::public::mojom::base::byte_size::ByteSize;
    use chromium_mojom::services::network::public::mojom::http_request_headers::{
        HttpRequestHeaderKeyValuePair, HttpRequestHeaders, HttpRequestHeadersUpdateParams,
    };
    use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
    use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
    use chromium_mojom::services::network::public::mojom::request_priority::RequestPriority;
    use chromium_mojom::services::network::public::mojom::url_loader::{
        URLLoader, URLLoaderClient,
    };
    use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
    use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
    use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
    use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
    use chromium_mojom::url::mojom::url::Url;
    use net_base_s2::net_error_list::{ERR_NETWORK_CHANGED, OK};
    use net_log_s1::network_traffic_annotation::{
        define_network_traffic_annotation, NetworkTrafficAnnotationTag, StringLiteralToHash,
    };
    use services_network_s6::resource_request::ResourceRequest;
    use services_network_s7::simple_url_loader::{SimpleURLLoader, SimpleUrlLoaderEnvironment};
    use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};
    use url_parse_s1::gurl;

    use super::TachyonClientImpl;

    const OAUTH_TOKEN: &str = "oauth-token";
    const URL: &str = "https://test.com";
    const UMA_NAME: &str = "Test";
    const UMA_PATH: &str = "Ash.Boca.Babelorca.Test.HttpResponseCodeOrNetError";
    const REQUEST_BODY: &[u8] = b"request-body";
    /// The bytes of a `TestingMessage` with `int_field` 9999: field 1, varint.
    const RESPONSE_PROTO: &[u8] = &[0x08, 0x8F, 0x4E];
    /// The capacity of the body pipe. The whole body is written at once.
    const BODY_PIPE_CAPACITY: usize = 64 * 1024;

    /// Reads `int_field` (field 1, a varint) of a serialized `TestingMessage`.
    /// `None` when the bytes are not that message.
    fn decode_int_field_1(bytes: &[u8]) -> Option<u64> {
        let (&tag, rest) = bytes.split_first()?;
        if tag != 0x08 {
            return None;
        }
        let mut value: u64 = 0;
        for (index, &byte) in rest.iter().enumerate() {
            let shift = 7 * index as u32;
            if shift >= 64 {
                return None;
            }
            value |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return (index + 1 == rest.len()).then_some(value);
            }
        }
        None
    }

    /// `kTrafficAnnotationTag` of the C++ test.
    fn traffic_annotation() -> NetworkTrafficAnnotationTag {
        define_network_traffic_annotation(
            StringLiteralToHash::new("babelorca-testid"),
            r#"semantics { sender "client test"}"#,
        )
    }

    /// What the fake server answers for a URL. Each request gets the same
    /// answer, so that a retry of the loader gets the same result.
    #[derive(Clone, Debug)]
    enum Answer {
        /// A response with the HTTP `status` and `body`. It completes with OK.
        Response { status: u16, body: Vec<u8> },
        /// No response. The request completes with `net_error`.
        Failure { net_error: i32 },
    }

    /// Stands in for `network::TestURLLoaderFactory`. A request for a URL with
    /// no answer panics, so that an unexpected request fails the test.
    #[derive(Default)]
    struct FakeUrlLoaderFactory {
        answers: RefCell<BTreeMap<String, Answer>>,
        /// The URLs that were requested, in order.
        requested: RefCell<Vec<String>>,
        /// Keeps the loader pipes open until the factory is dropped.
        loaders: RefCell<Vec<Receiver<dyn URLLoader>>>,
    }

    /// The URLLoader of the fake. The client never sends it a message that
    /// the tests need, so the redirect is not supported.
    struct FakeUrlLoader;

    impl URLLoader for FakeUrlLoader {
        fn follow_redirect(&self, _: HttpRequestHeadersUpdateParams, _: Option<Url>) {
            panic!("unexpected follow_redirect");
        }
        fn set_priority(&self, _: RequestPriority, _: i32) {}
    }

    impl URLLoaderFactory for FakeUrlLoaderFactory {
        fn create_loader_and_start(
            &self,
            loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            request: URLRequest,
            client: PendingRemote<dyn URLLoaderClient>,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
            let url = request.url.url.clone();
            self.requested.borrow_mut().push(url.clone());
            let answer = self
                .answers
                .borrow()
                .get(&url)
                .cloned()
                .unwrap_or_else(|| panic!("no answer for {url}"));
            let receiver = loader.bind(Rc::new(FakeUrlLoader));
            self.loaders.borrow_mut().push(receiver);
            let client: Remote<dyn URLLoaderClient> = client.bind();
            match answer {
                Answer::Response { status, body } => {
                    let head = URLResponseHead {
                        headers: Some(HttpResponseHeaders {
                            headers: format!("HTTP/1.1 {status} Status\0\0").into_bytes(),
                        }),
                        ..URLResponseHead::default()
                    };
                    let body_len = body.len() as u64;
                    let (producer, consumer) = bindings::data_pipe(BODY_PIPE_CAPACITY);
                    if !body.is_empty() {
                        assert_eq!(producer.write(&body).ok(), Some(body.len()));
                    }
                    client.call(move |c| {
                        c.on_receive_response(head, Some(consumer), None);
                        // The loader checks the body it read against the length
                        // in the status.
                        c.on_complete(URLLoaderCompletionStatus {
                            error_code: OK,
                            encoded_body_length: ByteSize { size: body_len },
                            decoded_body_length: ByteSize { size: body_len },
                            ..URLLoaderCompletionStatus::default()
                        });
                        // The body is complete once its producer is closed.
                        drop(producer);
                    });
                }
                Answer::Failure { net_error } => {
                    client.call(move |c| {
                        c.on_complete(URLLoaderCompletionStatus {
                            error_code: net_error,
                            ..URLLoaderCompletionStatus::default()
                        });
                    });
                }
            }
        }

        fn clone(&self, _: PendingReceiver<dyn URLLoaderFactory>) {
            panic!("unexpected clone of the factory");
        }
    }

    /// Reports the watched pipes as ready again on the queue, as the test
    /// watchers of `SimpleURLLoader` do.
    struct TestWatcher {
        queue: TaskQueue,
        on_ready: Rc<dyn Fn()>,
    }

    impl SimpleWatcher for TestWatcher {
        fn arm_or_notify(&self) {
            let on_ready = self.on_ready.clone();
            self.queue.post(move || on_ready());
        }
    }

    struct TestWatchers {
        queue: TaskQueue,
    }

    impl SimpleWatcherFactory for TestWatchers {
        fn watch_consumer(
            &self,
            _pipe: &bindings::DataPipeConsumer,
            on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(TestWatcher {
                queue: self.queue.clone(),
                on_ready,
            })
        }

        fn watch_producer(
            &self,
            _pipe: &bindings::DataPipeProducer,
            on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(TestWatcher {
                queue: self.queue.clone(),
                on_ready,
            })
        }
    }

    /// The environment of `SimpleURLLoader` in the tests. The fake factory
    /// does not read the upload body, so the request has none in mojom form.
    struct TestEnvironment {
        queue: TaskQueue,
    }

    impl SimpleUrlLoaderEnvironment for TestEnvironment {
        fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
            Rc::new(TestWatchers {
                queue: self.queue.clone(),
            })
        }

        fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
            let mut headers = HttpRequestHeaders::default();
            let mut it = net_http_s1::http_request_headers::Iterator::new(&request.headers);
            while it.get_next() {
                headers.headers.push(HttpRequestHeaderKeyValuePair {
                    key: String::from_utf8(it.name().to_vec()).ok()?,
                    value: it.value().to_vec(),
                });
            }
            Some(URLRequest {
                method: String::from_utf8(request.method.clone()).ok()?,
                url: Url {
                    url: String::from_utf8(request.url.spec().to_vec()).ok()?,
                },
                headers,
                enable_upload_progress: request.enable_upload_progress,
                ..URLRequest::default()
            })
        }
    }

    /// `TachyonClientImplTest`.
    struct Fixture {
        queue: TaskQueue,
        factory: Rc<FakeUrlLoaderFactory>,
        histograms: Histograms,
        client: TachyonClientImpl,
        /// The response that the request got, once it has one.
        result: Rc<RefCell<Option<TachyonResponse>>>,
        /// The request that the auth failure callback got, once it has one.
        auth_failure: Rc<RefCell<Option<Box<RequestDataWrapper<TachyonResponse>>>>>,
    }

    impl Fixture {
        fn new(answer: Answer) -> Self {
            let queue = TaskQueue::default();
            SimpleURLLoader::set_environment(Rc::new(TestEnvironment {
                queue: queue.clone(),
            }));
            let factory = Rc::new(FakeUrlLoaderFactory::default());
            // The loader requests the canonical URL, as the C++ GURL does.
            let canonical = String::from_utf8_lossy(gurl(URL).spec()).into_owned();
            factory.answers.borrow_mut().insert(canonical, answer);
            let histograms = Histograms::default();
            let client = TachyonClientImpl::new(queue.clone(), factory.clone(), histograms.clone());
            Self {
                queue,
                factory,
                histograms,
                client,
                result: Rc::new(RefCell::new(None)),
                auth_failure: Rc::new(RefCell::new(None)),
            }
        }

        /// `request_data()`: a request with one retry, and the body
        /// `REQUEST_BODY`.
        fn request(&self) -> Box<RequestDataWrapper<TachyonResponse>> {
            let result = self.result.clone();
            let mut request = Box::new(RequestDataWrapper::new(
                traffic_annotation(),
                URL,
                1,
                Box::new(move |response: TachyonResponse| {
                    *result.borrow_mut() = Some(response);
                }),
            ));
            request.content_data = REQUEST_BODY.to_vec();
            request.uma_name = Some(UMA_NAME.to_string());
            request
        }

        /// `StartRequest` with the auth failure callback of the test, then the
        /// work of the queue.
        fn start(&self, request: Box<RequestDataWrapper<TachyonResponse>>) {
            let auth_failure = self.auth_failure.clone();
            self.client.start_request(
                request,
                OAUTH_TOKEN.to_string(),
                Box::new(move |data: Box<RequestDataWrapper<TachyonResponse>>| {
                    *auth_failure.borrow_mut() = Some(data);
                }),
            );
            self.queue.run_until_idle();
        }

        /// The number of samples of `sample` that the UMA recorded.
        fn uma_count(&self, sample: i64) -> usize {
            self.histograms.count(UMA_PATH, sample)
        }
    }

    #[test]
    fn successful_request() {
        let fx = Fixture::new(Answer::Response {
            status: 200,
            body: RESPONSE_PROTO.to_vec(),
        });
        let request = fx.request();
        fx.start(request);

        let result = fx.result.borrow().clone().expect("a response");
        assert!(result.ok());
        assert_eq!(result.status(), Status::Ok);
        assert_eq!(result.response_body(), RESPONSE_PROTO);
        // `ParseFromString` and `int_field() == 9999`: field 1 is a varint.
        assert_eq!(decode_int_field_1(result.response_body()), Some(9999));
        assert!(fx.auth_failure.borrow().is_none());
        assert_eq!(fx.uma_count(200), 1);
        // The request carries the canonical GURL of the URL.
        assert_eq!(
            fx.factory.requested.borrow().as_slice(),
            ["https://test.com/"]
        );
    }

    #[test]
    fn network_failure() {
        let fx = Fixture::new(Answer::Failure {
            net_error: ERR_NETWORK_CHANGED,
        });
        let request = fx.request();
        fx.start(request);

        let result = fx.result.borrow().clone().expect("a response");
        assert_eq!(result.status(), Status::NetworkError);
        assert!(fx.auth_failure.borrow().is_none());
        assert_eq!(fx.uma_count(i64::from(ERR_NETWORK_CHANGED)), 1);
    }

    #[test]
    fn http_error() {
        let fx = Fixture::new(Answer::Response {
            status: 412,
            body: b"error".to_vec(),
        });
        let request = fx.request();
        fx.start(request);

        let result = fx.result.borrow().clone().expect("a response");
        assert_eq!(result.status(), Status::HttpError);
        assert!(fx.auth_failure.borrow().is_none());
        assert_eq!(fx.uma_count(412), 1);
    }

    #[test]
    fn auth_error() {
        let fx = Fixture::new(Answer::Response {
            status: 401,
            body: b"error".to_vec(),
        });
        let request = fx.request();
        let annotation_hash = request.annotation_tag.unique_id_hash_code;
        let url = request.url.clone();
        let max_retries = request.max_retries;
        fx.start(request);

        let auth_request = fx
            .auth_failure
            .borrow_mut()
            .take()
            .expect("an auth failure");
        assert_eq!(
            auth_request.annotation_tag.unique_id_hash_code,
            annotation_hash
        );
        assert_eq!(auth_request.url, url);
        assert_eq!(auth_request.max_retries, max_retries);
        assert!(fx.result.borrow().is_none());
    }
}
