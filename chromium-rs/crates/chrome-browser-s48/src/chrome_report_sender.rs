// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `SendReport`, from `chrome/browser/net/chrome_report_sender.{h,cc}`.
//!
//! Like `net::ReportSender`, this sends a report with a POST request through
//! `network::SimpleURLLoader`. The report is not saved, and no credentials are
//! sent. The C++ `SimpleURLLoaderOwner` deletes itself when the response
//! arrives. Here the owner is an `Rc` that the loader's callbacks hold, and it
//! is released when the loader reports the result.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_mojom::services::network::public::mojom::fetch_api::CredentialsMode;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use net_base_s2::load_flags::{LOAD_BYPASS_CACHE, LOAD_DISABLE_CACHE};
use net_base_s2::net_error_list::{Error, OK};
use net_http_s1::http_request_headers::POST_METHOD;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use services_network_s1::shared_url_loader_factory::SharedURLLoaderFactory;
use services_network_s6::resource_request::ResourceRequest;
use services_network_s7::simple_url_loader::SimpleURLLoader;
use url_s2::gurl::GURL;

/// `kMaxSize`. The value does not matter: the loader is released when the
/// response arrives.
const K_MAX_SIZE: usize = 1024;

/// The `error_callback` of `SendReport`: receives the net error and the HTTP
/// response code (0 if there is no response head).
pub type ErrorCallback = Box<dyn FnOnce(i32, i32)>;

/// What to send: the target URL, the content type of the body, and the body.
/// The body is bytes, as the C++ `std::string` may hold any bytes.
pub struct Report {
    /// `report_uri`.
    pub report_uri: GURL,
    /// `content_type`.
    pub content_type: Vec<u8>,
    /// `report`.
    pub report: Vec<u8>,
}

/// `SimpleURLLoaderOwner`: owns the loader, and runs the callbacks once.
struct SimpleUrlLoaderOwner {
    /// `loader_`. Taken when the request is done.
    loader: RefCell<Option<SimpleURLLoader>>,
    success_callback: RefCell<Option<Box<dyn FnOnce()>>>,
    error_callback: RefCell<Option<ErrorCallback>>,
}

/// `SendReport`: sends `report` with a POST request to `report.report_uri`.
/// `success_callback` runs if the request succeeds. Otherwise `error_callback`
/// runs with the net error and the HTTP response code.
pub fn send_report(
    url_loader_factory: Rc<dyn SharedURLLoaderFactory>,
    queue: &TaskQueue,
    traffic_annotation: MutableNetworkTrafficAnnotationTag,
    report: Report,
    success_callback: Box<dyn FnOnce()>,
    error_callback: ErrorCallback,
) {
    let mut resource_request = Box::<ResourceRequest>::default();
    resource_request.url = report.report_uri;
    resource_request.method = POST_METHOD.to_vec();
    resource_request.load_flags = LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE;
    resource_request.credentials_mode = CredentialsMode::kOmit;
    let loader = SimpleURLLoader::create(queue.clone(), resource_request, traffic_annotation);
    loader.attach_string_for_upload(report.report, Some(&report.content_type));
    let owner = Rc::new(SimpleUrlLoaderOwner {
        loader: RefCell::new(None),
        success_callback: RefCell::new(Some(success_callback)),
        error_callback: RefCell::new(Some(error_callback)),
    });
    // We don't care to read the response, and since it can come from untrusted
    // endpoints it's better to not buffer. So we'll match net::ReportSender by
    // closing the loader as soon as we start getting the response.
    let on_started = Rc::clone(&owner);
    loader.set_on_response_started_callback(Box::new(move |_final_url, _response_head| {
        on_done(&on_started, OK);
    }));
    let on_complete = Rc::clone(&owner);
    let factory: Rc<dyn URLLoaderFactory> = url_loader_factory;
    loader.download_to_string(
        Some(factory),
        Box::new(move |_body| {
            let net_error = on_complete
                .loader
                .borrow()
                .as_ref()
                .map(SimpleURLLoader::net_error);
            if let Some(net_error) = net_error {
                on_done(&on_complete, net_error);
            }
        }),
        K_MAX_SIZE,
    );
    *owner.loader.borrow_mut() = Some(loader);
}

/// `OnDone`. Runs the success callback if `net_error` is OK, and otherwise the
/// error callback. The loader is released after the callbacks, as the C++
/// owner is deleted after them.
fn on_done(owner: &Rc<SimpleUrlLoaderOwner>, net_error: Error) {
    let loader = owner.loader.borrow_mut().take();
    let success = owner.success_callback.borrow_mut().take();
    let error = owner.error_callback.borrow_mut().take();
    if net_error == OK {
        if let Some(success) = success {
            success();
        }
    } else if let Some(error) = error {
        let (loader_net_error, response_code) = match loader.as_ref() {
            Some(loader) => (
                loader.net_error(),
                loader.with_response_info(|head| {
                    head.and_then(|head| head.headers.as_ref())
                        .map_or(0, |headers| {
                            HttpResponseHeaders::new(&RawHeaderDeps, &headers.headers)
                                .response_code()
                        })
                }),
            ),
            None => (net_error, 0),
        };
        error(loader_net_error, response_code);
    }
    drop(loader);
}

/// The header deps of `SendReport`: the response code is the only value read.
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

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_mojom::bindings::{DataPipeConsumer, DataPipeProducer};
    use chromium_mojom::bindings::{PendingReceiver, PendingRemote};
    use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeaders;
    use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders as MojomHttpResponseHeaders;
    use chromium_mojom::services::network::public::mojom::url_loader::URLLoader;
    use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
    use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory as MojomUrlLoaderFactory;
    use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
    use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
    use chromium_mojom::url::mojom::url::Url as MojomUrl;
    use net_base_s2::net_error_list::ERR_FAILED;
    use services_network_s1::shared_url_loader_factory::PendingSharedURLLoaderFactory;
    use services_network_s7::simple_url_loader::environment::SimpleUrlLoaderEnvironment;
    use services_network_s7::simple_watcher::{SimpleWatcher, SimpleWatcherFactory};
    use std::cell::Cell;

    /// The environment of the loader in the test. Bodies are not read here:
    /// the responses have no body, and the upload body is not checked.
    struct TestEnvironment;

    /// A watcher that never reports a pipe as ready.
    struct NoWatcher;

    impl SimpleWatcher for NoWatcher {
        fn arm_or_notify(&self) {}
    }

    struct NoWatchers;

    impl SimpleWatcherFactory for NoWatchers {
        fn watch_consumer(
            &self,
            _pipe: &DataPipeConsumer,
            _on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(NoWatcher)
        }

        fn watch_producer(
            &self,
            _pipe: &DataPipeProducer,
            _on_ready: Rc<dyn Fn()>,
        ) -> Box<dyn SimpleWatcher> {
            Box::new(NoWatcher)
        }
    }

    impl SimpleUrlLoaderEnvironment for TestEnvironment {
        fn watcher_factory(&self) -> Rc<dyn SimpleWatcherFactory> {
            Rc::new(NoWatchers)
        }

        fn to_mojom_url_request(&self, request: &ResourceRequest) -> Option<URLRequest> {
            Some(URLRequest {
                method: String::from_utf8(request.method.clone()).ok()?,
                url: MojomUrl {
                    url: String::from_utf8(request.url.spec().to_vec()).ok()?,
                },
                headers: HttpRequestHeaders::default(),
                load_flags: request.load_flags,
                credentials_mode: request.credentials_mode,
                ..URLRequest::default()
            })
        }
    }

    /// The network stack that `SendReport` talks to. It records each request.
    /// It answers with a 200 response, or with `error_code` and no response.
    #[derive(Default)]
    struct FakeSharedURLLoaderFactory {
        requests: RefCell<Vec<URLRequest>>,
        error_code: Cell<Option<i32>>,
    }

    impl MojomUrlLoaderFactory for FakeSharedURLLoaderFactory {
        fn create_loader_and_start(
            &self,
            _loader: PendingReceiver<dyn URLLoader>,
            _request_id: i32,
            _options: u32,
            request: URLRequest,
            client: PendingRemote<
                dyn chromium_mojom::services::network::public::mojom::url_loader::URLLoaderClient,
            >,
            _traffic_annotation: MutableNetworkTrafficAnnotationTag,
        ) {
            self.requests.borrow_mut().push(request);
            let client = client.bind();
            match self.error_code.get() {
                Some(error_code) => client.call(move |client| {
                    client.on_complete(URLLoaderCompletionStatus {
                        error_code,
                        ..URLLoaderCompletionStatus::default()
                    });
                }),
                None => {
                    let head = URLResponseHead {
                        headers: Some(MojomHttpResponseHeaders {
                            headers: b"HTTP/1.1 200 OK\0\0".to_vec(),
                        }),
                        ..URLResponseHead::default()
                    };
                    client.call(move |client| {
                        client.on_receive_response(head, None, None);
                        client.on_complete(URLLoaderCompletionStatus::default());
                    });
                }
            }
        }

        fn clone(&self, _factory: PendingReceiver<dyn MojomUrlLoaderFactory>) {
            unreachable!("SendReport does not clone the factory")
        }
    }

    impl SharedURLLoaderFactory for FakeSharedURLLoaderFactory {
        fn clone_pending(&self) -> Box<dyn PendingSharedURLLoaderFactory> {
            unreachable!("SendReport does not clone the factory")
        }
    }

    const TAG: MutableNetworkTrafficAnnotationTag = MutableNetworkTrafficAnnotationTag {
        unique_id_hash_code: 0,
    };

    fn report(uri: &str) -> Report {
        Report {
            report_uri: url_parse_s1::gurl(uri),
            content_type: b"application/octet-stream".to_vec(),
            report: b"report contents".to_vec(),
        }
    }

    /// Runs one report through `factory`, and returns how the callbacks ran:
    /// `None` if neither ran, otherwise the success flag and the error values.
    fn send(
        factory: &Rc<FakeSharedURLLoaderFactory>,
        report: Report,
    ) -> (bool, Option<(i32, i32)>) {
        let queue = TaskQueue::default();
        SimpleURLLoader::set_environment(Rc::new(TestEnvironment));
        let success = Rc::new(Cell::new(false));
        let error: Rc<RefCell<Option<(i32, i32)>>> = Rc::new(RefCell::new(None));
        let success_sink = Rc::clone(&success);
        let error_sink = Rc::clone(&error);
        let shared: Rc<dyn SharedURLLoaderFactory> = factory.clone();
        send_report(
            shared,
            &queue,
            TAG,
            report,
            Box::new(move || success_sink.set(true)),
            Box::new(move |net_error, response_code| {
                *error_sink.borrow_mut() = Some((net_error, response_code));
            }),
        );
        queue.run_until_idle();
        let error_value = *error.borrow();
        (success.get(), error_value)
    }

    #[test]
    fn does_not_save_or_send_cookies() {
        let factory = Rc::new(FakeSharedURLLoaderFactory::default());

        let (success, _) = send(&factory, report("https://example.com/"));

        assert!(success);
        let requests = factory.requests.borrow();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].credentials_mode, CredentialsMode::kOmit);
    }

    #[test]
    fn uploads_to_url() {
        let factory = Rc::new(FakeSharedURLLoaderFactory::default());

        send(&factory, report("https://example.com/"));

        let requests = factory.requests.borrow();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].url.url, "https://example.com/");
    }

    #[test]
    fn uses_post_method() {
        let factory = Rc::new(FakeSharedURLLoaderFactory::default());

        send(&factory, report("https://example.com/"));

        let requests = factory.requests.borrow();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].method, "POST");
    }

    #[test]
    fn skips_cache() {
        let factory = Rc::new(FakeSharedURLLoaderFactory::default());

        send(&factory, report("https://example.com/"));

        let requests = factory.requests.borrow();
        assert_eq!(requests.len(), 1);
        assert_eq!(
            requests[0].load_flags,
            LOAD_BYPASS_CACHE | LOAD_DISABLE_CACHE
        );
    }

    #[test]
    fn network_error_runs_error_callback_without_response_code() {
        let factory = Rc::new(FakeSharedURLLoaderFactory::default());
        factory.error_code.set(Some(ERR_FAILED));

        let (success, error) = send(&factory, report("https://example.com/"));

        assert!(!success);
        assert_eq!(error, Some((ERR_FAILED, 0)));
    }
}
