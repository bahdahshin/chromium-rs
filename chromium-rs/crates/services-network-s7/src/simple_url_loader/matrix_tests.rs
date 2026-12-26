// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the `SimpleURLLoaderTest` cases of `simple_url_loader_unittest.cc`
//! that start a request. Each test runs for every combination that the C++
//! `INSTANTIATE_TEST_SUITE_P` gives it: the five download types, the three
//! read-and-discard settings, and (for `SimpleURLLoaderTest`) whether the
//! request is started by the test and adopted (`adopt`).
//!
//! The network side is [`super::scripted_server`], which answers with what the
//! C++ `EmbeddedTestServer` answers for the same URL.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeTicks;
use chromium_mojom::bindings;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLLoaderClientEndpoints,
};
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use net_base_s2::net_error_list::{
    ERR_CONTENT_DECODING_FAILED, ERR_CONTENT_LENGTH_MISMATCH, ERR_EMPTY_RESPONSE, ERR_FAILED,
    ERR_HTTP_RESPONSE_CODE_FAILURE, ERR_INSUFFICIENT_RESOURCES, OK,
};
use services_network_s4::url_loader_completion_status::from_error_code;
use services_network_s6::resource_request::ResourceRequest;

use super::scripted_server::{DownloadType, Helper, Reply, ScriptedFactory, ALL_DOWNLOAD_TYPES};
use super::tests::{status_code_of, TestEnvironment};
use super::{SimpleURLLoader, SimpleUrlLoaderEnvironment};

/// `ReadAndDiscardBodyType`: the feature is off, on and obeyed, or on and
/// ignored by the URLLoader. The fake answers the same way for the last two.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReadAndDiscard {
    Disabled,
    Enabled,
    EnabledButIgnored,
}

const ALL_READ_AND_DISCARD: [ReadAndDiscard; 3] = [
    ReadAndDiscard::Disabled,
    ReadAndDiscard::Enabled,
    ReadAndDiscard::EnabledButIgnored,
];

/// One parameter set of `SimpleURLLoaderTest`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Case {
    pub(super) download_type: DownloadType,
    pub(super) read_and_discard: ReadAndDiscard,
    pub(super) adopt: bool,
}

impl Case {
    pub(super) fn is_headers_only(&self) -> bool {
        self.download_type == DownloadType::HeadersOnly
    }
}

/// Runs `test` for each case of the C++ `SimpleURLLoaderTest` instantiation
/// (`adopt` is true and false), or of `SimpleURLLoaderNoAdoptInProgressLoadTest`
/// (`adopt` is false only).
pub(super) fn for_each_case(adopt_too: bool, test: impl Fn(Case)) {
    let adopt_values: &[bool] = if adopt_too { &[false, true] } else { &[false] };
    for &adopt in adopt_values {
        for download_type in ALL_DOWNLOAD_TYPES {
            for read_and_discard in ALL_READ_AND_DISCARD {
                test(Case {
                    download_type,
                    read_and_discard,
                    adopt,
                });
            }
        }
    }
}

/// The state of one test run: a queue, the environment, the scripted server
/// and a directory for the files.
pub(super) struct Fixture {
    pub(super) queue: TaskQueue,
    pub(super) factory: Rc<ScriptedFactory>,
    pub(super) dir: std::path::PathBuf,
    env: Rc<TestEnvironment>,
}

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

impl Fixture {
    /// Sets up the loader for `case`, with `script` as the server.
    pub(super) fn new(case: Case, script: impl Fn(&URLRequest) -> Reply + 'static) -> Self {
        let queue = TaskQueue::default();
        let env = Rc::new(TestEnvironment {
            queue: queue.clone(),
        });
        SimpleURLLoader::set_environment(env.clone());
        SimpleURLLoader::set_read_and_discard_body_enabled(
            case.read_and_discard != ReadAndDiscard::Disabled,
        );
        let n = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let dir =
            std::env::temp_dir().join(format!("simple-url-loader-test-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("test directory");
        Self {
            queue,
            factory: ScriptedFactory::new(script),
            dir,
            env,
        }
    }

    /// `CreateHelper` with the URL `url` and no extra request settings.
    /// For an adopting case the request is started here, and the loader adopts
    /// it, as `SimpleLoaderTestHelper` does with `CreateLoaderAndStart`.
    pub(super) fn helper(
        &self,
        case: Case,
        url: &str,
    ) -> (Rc<RefCell<Helper>>, Option<Rc<dyn URLLoaderFactory>>) {
        let request = ResourceRequest {
            url: url_parse_s1::gurl(url),
            method: b"GET".to_vec(),
            ..ResourceRequest::default()
        };
        self.helper_with_request(case, request)
    }

    /// `CreateHelper` for a request that the test has set up.
    pub(super) fn helper_with_request(
        &self,
        case: Case,
        request: ResourceRequest,
    ) -> (Rc<RefCell<Helper>>, Option<Rc<dyn URLLoaderFactory>>) {
        let original_url = request.url.clone();
        let factory: Rc<dyn URLLoaderFactory> = self.factory.clone();
        let loader = if case.adopt {
            let mojom = self
                .env
                .to_mojom_url_request(&request)
                .expect("request converts");
            let (loader_remote, loader_receiver) = bindings::pipe::<dyn URLLoader>(&self.queue);
            let (client_remote, client_receiver) =
                bindings::pipe::<dyn URLLoaderClient>(&self.queue);
            factory.create_loader_and_start(
                loader_receiver,
                0,
                0,
                mojom,
                client_remote,
                Default::default(),
            );
            SimpleURLLoader::create_adopting(
                self.queue.clone(),
                original_url,
                URLLoaderClientEndpoints {
                    url_loader: loader_remote,
                    url_loader_client: client_receiver,
                },
            )
        } else {
            SimpleURLLoader::create(self.queue.clone(), Box::new(request), Default::default())
        };
        let helper = Helper::new(case.download_type, loader, &self.dir);
        (helper, (!case.adopt).then_some(factory))
    }

    /// Starts the download for `helper`, then runs the queue until it is idle.
    pub(super) fn run(
        &self,
        helper: &Rc<RefCell<Helper>>,
        factory: Option<Rc<dyn URLLoaderFactory>>,
    ) {
        self.run_with_limit(helper, factory, None);
    }

    /// `StartSimpleLoaderAndWait` with a maximum body size.
    pub(super) fn run_with_limit(
        &self,
        helper: &Rc<RefCell<Helper>>,
        factory: Option<Rc<dyn URLLoaderFactory>>,
        max_body_size: Option<i64>,
    ) {
        Helper::start(helper, factory, max_body_size);
        self.queue.run_until_idle();
        assert!(helper.borrow().done(), "the download did not finish");
    }

    /// `StartSimpleLoader`: starts the download without running the queue.
    pub(super) fn start(
        &self,
        helper: &Rc<RefCell<Helper>>,
        factory: Option<Rc<dyn URLLoaderFactory>>,
    ) {
        Helper::start(helper, factory, None);
    }

    /// `Wait`: runs the queue until it is idle.
    pub(super) fn wait(&self) {
        self.queue.run_until_idle();
    }

    /// `GetResponseCode`: the status code of the response, or `None`.
    pub(super) fn response_code(helper: &Rc<RefCell<Helper>>) -> Option<i32> {
        let slot = helper.borrow().loader.clone();
        let guard = slot.borrow();
        let loader = guard.as_ref()?;
        loader.with_response_info(|info| {
            info.and_then(|head| head.headers.as_ref())
                .and_then(|h| status_code_of(&h.headers))
        })
    }

    /// The `net_error` of the loader.
    pub(super) fn net_error(helper: &Rc<RefCell<Helper>>) -> i32 {
        let slot = helper.borrow().loader.clone();
        let guard = slot.borrow();
        guard.as_ref().map(|l| l.net_error()).unwrap_or(OK)
    }

    /// The content size of the loader.
    pub(super) fn content_size(helper: &Rc<RefCell<Helper>>) -> i64 {
        let slot = helper.borrow().loader.clone();
        let guard = slot.borrow();
        guard.as_ref().map(|l| l.get_content_size()).unwrap_or(0)
    }

    /// The completion status of the loader, if it has one.
    pub(super) fn completion_error_code(helper: &Rc<RefCell<Helper>>) -> Option<i32> {
        let slot = helper.borrow().loader.clone();
        let guard = slot.borrow();
        guard
            .as_ref()?
            .with_completion_status(|s| s.map(|s| s.error_code))
    }

    /// The decoded body length of the completion status.
    pub(super) fn decoded_body_length(helper: &Rc<RefCell<Helper>>) -> Option<u64> {
        let slot = helper.borrow().loader.clone();
        let guard = slot.borrow();
        guard
            .as_ref()?
            .with_completion_status(|s| s.map(|s| s.decoded_body_length.size))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The 200 response of the C++ `/echoheader?foo` (the header value is echoed).
fn echo_header_reply(request: &URLRequest, header: &str) -> Reply {
    let value = request
        .headers
        .headers
        .iter()
        .find(|h| h.key.eq_ignore_ascii_case(header))
        .map(|h| h.value.clone())
        .unwrap_or_default();
    Reply::ok(200, &value)
}

#[test]
fn basic_request() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |request| echo_header_reply(request, "foo"));
        let mut request = ResourceRequest {
            url: url_parse_s1::gurl("https://example.com/echoheader?foo"),
            method: b"GET".to_vec(),
            ..ResourceRequest::default()
        };
        request.headers.set_header(b"foo", b"Expected Response");
        let (helper, factory) = fx.helper_with_request(case, request);
        fx.run(&helper, factory);

        assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(
            Some(OK),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        if !case.is_headers_only() {
            assert_eq!(
                Some(b"Expected Response".to_vec()),
                helper.borrow().response_body,
                "{case:?}"
            );
            assert_eq!(17, Fixture::content_size(&helper), "{case:?}");
            assert_eq!(Some(17), Fixture::decoded_body_length(&helper), "{case:?}");
        }
    });
}

#[test]
fn http_error_status_code_response() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |_| Reply::ok(400, b"Echo"));
        let (helper, factory) = fx.helper(case, "https://example.com/echo?status=400");
        fx.run(&helper, factory);

        assert_eq!(
            ERR_HTTP_RESPONSE_CODE_FAILURE,
            Fixture::net_error(&helper),
            "{case:?}"
        );
        assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        assert_eq!(Some(400), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
        assert_eq!(0, Fixture::content_size(&helper), "{case:?}");
    });
}

#[test]
fn http_error_status_code_response_allowed() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |_| Reply::ok(400, b"Echo"));
        let (helper, factory) = fx.helper(case, "https://example.com/echo?status=400");
        let slot = helper.borrow().loader.clone();
        slot.borrow()
            .as_ref()
            .unwrap()
            .set_allow_http_error_results(true);
        fx.run(&helper, factory);

        assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(
            Some(OK),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(Some(400), Fixture::response_code(&helper), "{case:?}");
        if !case.is_headers_only() {
            assert_eq!(
                Some(b"Echo".to_vec()),
                helper.borrow().response_body,
                "{case:?}"
            );
            assert_eq!(4, Fixture::content_size(&helper), "{case:?}");
            assert_eq!(Some(4), Fixture::decoded_body_length(&helper), "{case:?}");
        }
    });
}

#[test]
fn empty_response_body() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |_| Reply::ok(204, b""));
        let (helper, factory) = fx.helper(case, "https://example.com/nocontent");
        fx.run(&helper, factory);

        assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(
            Some(OK),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(Some(204), Fixture::response_code(&helper), "{case:?}");
        if !case.is_headers_only() {
            assert_eq!(Some(Vec::new()), helper.borrow().response_body, "{case:?}");
            assert_eq!(0, Fixture::content_size(&helper), "{case:?}");
            assert_eq!(Some(0), Fixture::decoded_body_length(&helper), "{case:?}");
        }
    });
}

/// A body of `n` bytes, each `a`, as the `/response-size?<n>` handler of C++.
fn a_body(n: usize) -> Vec<u8> {
    vec![b'a'; n]
}

/// The reply of `/response-size?<n>`.
fn response_size_reply(n: usize) -> Reply {
    Reply::ok(200, &a_body(n))
}

/// Checks the result of a download that delivered `size` bytes of `a`.
fn check_full_body(helper: &Rc<RefCell<Helper>>, case: Case, size: usize) {
    assert_eq!(OK, Fixture::net_error(helper), "{case:?}");
    assert_eq!(Some(OK), Fixture::completion_error_code(helper), "{case:?}");
    assert_eq!(Some(200), Fixture::response_code(helper), "{case:?}");
    if !case.is_headers_only() {
        assert_eq!(
            Some(a_body(size)),
            helper.borrow().response_body,
            "{case:?}"
        );
        assert_eq!(size as i64, Fixture::content_size(helper), "{case:?}");
        assert_eq!(
            Some(size as u64),
            Fixture::decoded_body_length(helper),
            "{case:?}"
        );
    }
}

/// `ResponseBodyWithSize*` and the `BigResponseBodyWithSize*` tests. C++ skips
/// the stream download type for these, so it is skipped here too.
fn check_size_limit(size: usize, limit: i64, partial: bool) {
    for_each_case(true, |case| {
        if case.download_type == DownloadType::AsStream {
            return;
        }
        let fx = Fixture::new(case, move |_| response_size_reply(size));
        let (helper, factory) =
            fx.helper(case, &format!("https://example.com/response-size?{size}"));
        if partial {
            Helper::set_allow_partial_results(&helper, true);
        }
        fx.run_with_limit(&helper, factory, Some(limit));

        let limit = limit as usize;
        if size <= limit {
            check_full_body(&helper, case, size);
        } else if case.is_headers_only() {
            assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
            assert!(
                Fixture::completion_error_code(&helper).is_some(),
                "{case:?}"
            );
            assert_eq!(None, helper.borrow().response_body, "{case:?}");
        } else {
            assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
            assert_eq!(
                ERR_INSUFFICIENT_RESOURCES,
                Fixture::net_error(&helper),
                "{case:?}"
            );
            if partial {
                assert_eq!(
                    Some(a_body(limit)),
                    helper.borrow().response_body,
                    "{case:?}"
                );
                assert_eq!(limit as i64, Fixture::content_size(&helper), "{case:?}");
            } else {
                assert_eq!(None, helper.borrow().response_body, "{case:?}");
                assert_eq!(0, Fixture::content_size(&helper), "{case:?}");
            }
        }
    });
}

#[test]
fn response_body_with_size_matching_limit() {
    check_size_limit(16, 16, false);
}

#[test]
fn response_body_with_size_below_limit() {
    check_size_limit(16, 17, false);
}

#[test]
fn response_body_with_size_above_limit() {
    check_size_limit(16, 15, false);
}

#[test]
fn response_body_with_size_above_limit_partial_response() {
    check_size_limit(16, 15, true);
}

#[test]
fn big_response_body() {
    for_each_case(true, |case| {
        let size = 2 * 1024 * 1024;
        let fx = Fixture::new(case, move |_| response_size_reply(size));
        let (helper, factory) =
            fx.helper(case, &format!("https://example.com/response-size?{size}"));
        fx.run(&helper, factory);
        check_full_body(&helper, case, size);
    });
}

#[test]
fn big_response_body_with_size_matching_limit() {
    check_size_limit(512 * 1024, 512 * 1024, false);
}

#[test]
fn big_response_body_with_size_below_limit() {
    check_size_limit(512 * 1024, 512 * 1024 + 1, false);
}

#[test]
fn big_response_body_with_size_above_limit() {
    check_size_limit(512 * 1024, 512 * 1024 - 1, false);
}

#[test]
fn big_response_body_with_size_above_limit_partial_response() {
    check_size_limit(512 * 1024, 512 * 1024 - 1, true);
}

#[test]
fn net_error_before_headers() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |_| Reply::failed_before_headers(ERR_EMPTY_RESPONSE));
        let (helper, factory) = fx.helper(case, "https://example.com/close-socket");
        fx.run(&helper, factory);

        assert_eq!(ERR_EMPTY_RESPONSE, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(
            Some(ERR_EMPTY_RESPONSE),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert!(
            !helper
                .borrow()
                .loader
                .borrow()
                .as_ref()
                .unwrap()
                .with_response_info(|i| i.is_some()),
            "{case:?}"
        );
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
        assert_eq!(0, Fixture::content_size(&helper), "{case:?}");
        assert_eq!(Some(0), Fixture::decoded_body_length(&helper), "{case:?}");
    });
}

#[test]
fn net_error_before_headers_with_partial_results() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |_| Reply::failed_before_headers(ERR_EMPTY_RESPONSE));
        let (helper, factory) = fx.helper(case, "https://example.com/close-socket");
        Helper::set_allow_partial_results(&helper, true);
        fx.run(&helper, factory);

        assert_eq!(None, helper.borrow().response_body, "{case:?}");
        assert_eq!(ERR_EMPTY_RESPONSE, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(
            Some(ERR_EMPTY_RESPONSE),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(0, Fixture::content_size(&helper), "{case:?}");
        assert_eq!(Some(0), Fixture::decoded_body_length(&helper), "{case:?}");
    });
}

/// The invalid gzip response: a 200 with `Content-Encoding: gzip` whose body
/// fails to decode, so no body bytes are delivered.
fn invalid_gzip_reply() -> Reply {
    Reply {
        head: Some(b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\n\r\n".to_vec()),
        body: Vec::new(),
        status: from_error_code(ERR_CONTENT_DECODING_FAILED, TimeTicks::default()),
        silent: false,
    }
}

#[test]
fn net_error_after_headers() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |_| invalid_gzip_reply());
        let (helper, factory) = fx.helper(case, "https://example.com/invalid-gzip");
        fx.run(&helper, factory);

        assert_eq!(
            ERR_CONTENT_DECODING_FAILED,
            Fixture::net_error(&helper),
            "{case:?}"
        );
        assert_eq!(
            Some(ERR_CONTENT_DECODING_FAILED),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
        assert_eq!(0, Fixture::content_size(&helper), "{case:?}");
        assert_eq!(Some(0), Fixture::decoded_body_length(&helper), "{case:?}");
    });
}

#[test]
fn net_error_after_headers_with_partial_results() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |_| invalid_gzip_reply());
        let (helper, factory) = fx.helper(case, "https://example.com/invalid-gzip");
        Helper::set_allow_partial_results(&helper, true);
        fx.run(&helper, factory);

        assert_eq!(
            ERR_CONTENT_DECODING_FAILED,
            Fixture::net_error(&helper),
            "{case:?}"
        );
        assert_eq!(
            Some(ERR_CONTENT_DECODING_FAILED),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        if !case.is_headers_only() {
            assert_eq!(Some(Vec::new()), helper.borrow().response_body, "{case:?}");
            assert_eq!(0, Fixture::content_size(&helper), "{case:?}");
            assert_eq!(Some(0), Fixture::decoded_body_length(&helper), "{case:?}");
        }
    });
}

/// `/truncated-body`: the head promises more bytes than the 14 that arrive,
/// and the connection closes.
fn truncated_reply() -> Reply {
    let mut reply = Reply::ok(200, TRUNCATED_BODY);
    reply.head = Some(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
            TRUNCATED_BODY.len() + 4
        )
        .into_bytes(),
    );
    reply.status = from_error_code(ERR_CONTENT_LENGTH_MISMATCH, TimeTicks::default());
    reply.status.decoded_body_length.size = TRUNCATED_BODY.len() as u64;
    reply
}

const TRUNCATED_BODY: &[u8] = b"Truncated Body";

#[test]
fn truncated_body() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |_| truncated_reply());
        let (helper, factory) = fx.helper(case, "https://example.com/truncated-body");
        fx.run(&helper, factory);

        assert_eq!(
            ERR_CONTENT_LENGTH_MISMATCH,
            Fixture::net_error(&helper),
            "{case:?}"
        );
        assert_eq!(
            Some(ERR_CONTENT_LENGTH_MISMATCH),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
        assert_eq!(
            TRUNCATED_BODY.len() as i64,
            Fixture::content_size(&helper),
            "{case:?}"
        );
        assert_eq!(
            Some(TRUNCATED_BODY.len() as u64),
            Fixture::decoded_body_length(&helper),
            "{case:?}"
        );
    });
}

#[test]
fn truncated_body_with_partial_results() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |_| truncated_reply());
        let (helper, factory) = fx.helper(case, "https://example.com/truncated-body");
        Helper::set_allow_partial_results(&helper, true);
        fx.run(&helper, factory);

        assert_eq!(
            ERR_CONTENT_LENGTH_MISMATCH,
            Fixture::net_error(&helper),
            "{case:?}"
        );
        assert_eq!(
            Some(ERR_CONTENT_LENGTH_MISMATCH),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        if !case.is_headers_only() {
            assert!(helper.borrow().response_body.is_some(), "{case:?}");
            assert_eq!(
                TRUNCATED_BODY.len() as i64,
                Fixture::content_size(&helper),
                "{case:?}"
            );
            assert_eq!(
                Some(TRUNCATED_BODY.len() as u64),
                Fixture::decoded_body_length(&helper),
                "{case:?}"
            );
        }
    });
}

#[test]
fn destroy_service_before_response_starts() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |_| Reply::hung());
        let (helper, factory) = fx.helper(case, "https://example.com/hung");
        fx.start(&helper, factory);
        // The network service goes away while the response has not started.
        fx.factory.drop_connections();
        fx.wait();

        assert_eq!(ERR_FAILED, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
        assert!(
            !helper
                .borrow()
                .loader
                .borrow()
                .as_ref()
                .unwrap()
                .with_response_info(|i| i.is_some()),
            "{case:?}"
        );
    });
}

#[test]
fn gzip_body() {
    for_each_case(true, |case| {
        // The network service has the gzip stream; the loader gets the decoded
        // body and the encoded length of the stream, which is smaller.
        let content = vec![b'a'; 100];
        let content_clone = content.clone();
        let fx = Fixture::new(case, move |_| {
            let mut reply = Reply::ok(200, &content_clone);
            reply.head = Some(b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\n\r\n".to_vec());
            reply.status.encoded_body_length.size = 20;
            reply
        });
        let (helper, factory) = fx.helper(case, "https://example.com/gzip-body?aaaa");
        fx.run(&helper, factory);

        assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(
            Some(OK),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
        if !case.is_headers_only() {
            assert_eq!(
                Some(content.clone()),
                helper.borrow().response_body,
                "{case:?}"
            );
            assert_eq!(
                content.len() as i64,
                Fixture::content_size(&helper),
                "{case:?}"
            );
            assert_eq!(
                Some(content.len() as u64),
                Fixture::decoded_body_length(&helper),
                "{case:?}"
            );
            let encoded = helper
                .borrow()
                .loader
                .borrow()
                .as_ref()
                .unwrap()
                .with_completion_status(|s| s.map(|s| s.encoded_body_length.size));
            assert!(encoded.unwrap() < content.len() as u64, "{case:?}");
        }
    });
}

#[test]
fn get_final_url() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |_| Reply::ok(200, b"Echo"));
        let (helper, factory) = fx.helper(case, "https://example.com/echo");
        fx.run(&helper, factory);

        assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(
            Some(OK),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        let slot = helper.borrow().loader.clone();
        let final_url = slot.borrow().as_ref().unwrap().get_final_url();
        assert_eq!(
            b"https://example.com/echo".as_slice(),
            final_url.spec(),
            "{case:?}"
        );
    });
}

#[test]
fn destroy_loader_in_on_complete() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |request| echo_header_reply(request, "foo"));
        let mut request = ResourceRequest {
            url: url_parse_s1::gurl("https://example.com/echoheader?foo"),
            method: b"GET".to_vec(),
            ..ResourceRequest::default()
        };
        request.headers.set_header(b"foo", b"Expected Response");
        let (helper, factory) = fx.helper_with_request(case, request);
        helper.borrow_mut().destroy_loader_on_complete = true;
        fx.run(&helper, factory);

        if !case.is_headers_only() {
            assert_eq!(
                Some(b"Expected Response".to_vec()),
                helper.borrow().response_body,
                "{case:?}"
            );
        }
        assert!(helper.borrow().loader.borrow().is_none(), "{case:?}");
    });
}

#[test]
fn disconnected_url_loader() {
    for_each_case(true, |case| {
        let fx = Fixture::new(case, |request| echo_header_reply(request, "foo"));
        fx.factory.disconnected.set(true);
        let mut request = ResourceRequest {
            url: url_parse_s1::gurl("https://example.com/echoheader?foo"),
            method: b"GET".to_vec(),
            ..ResourceRequest::default()
        };
        request.headers.set_header(b"foo", b"Expected Response");
        let (helper, factory) = fx.helper_with_request(case, request);
        fx.run(&helper, factory);

        assert_eq!(ERR_FAILED, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(None, Fixture::completion_error_code(&helper), "{case:?}");
        assert!(
            !helper
                .borrow()
                .loader
                .borrow()
                .as_ref()
                .unwrap()
                .with_response_info(|i| i.is_some()),
            "{case:?}"
        );
    });
}

/// The single parameter set of `SimpleURLLoaderFileTest`, which is not
/// parameterized in C++: `TO_FILE`, no adoption, read-and-discard disabled.
fn file_case() -> Case {
    Case {
        download_type: DownloadType::ToFile,
        read_and_discard: ReadAndDiscard::Disabled,
        adopt: false,
    }
}

#[test]
fn overwrite_file() {
    let case = file_case();
    let fx = Fixture::new(case, |_| Reply::ok(200, b"Echo"));
    let (helper, factory) = fx.helper(case, "https://example.com/echo");
    let dest = fx.dir.join("foo");
    std::fs::write(&dest, vec![b'!'; 100]).expect("junk file");
    assert!(dest.exists());
    fx.run(&helper, factory);

    assert_eq!(OK, Fixture::net_error(&helper));
    assert_eq!(Some(OK), Fixture::completion_error_code(&helper));
    assert!(helper
        .borrow()
        .loader
        .borrow()
        .as_ref()
        .unwrap()
        .with_response_info(|i| i.is_some()));
    assert_eq!(Some(b"Echo".to_vec()), helper.borrow().response_body);
}

#[cfg(unix)]
#[test]
fn download_to_symlink_fails() {
    let case = file_case();
    let fx = Fixture::new(case, |_| Reply::ok(200, b"Echo"));
    let target = fx.dir.join("sensitive_target.txt");
    std::fs::write(&target, b"sensitive data").expect("target file");
    let (helper, factory) = fx.helper(case, "https://example.com/echo");
    let dest = fx.dir.join("foo");
    let _ = std::fs::remove_file(&dest);
    std::os::unix::fs::symlink(&target, &dest).expect("symlink");
    helper.borrow_mut().expect_path_exists_on_error = true;
    fx.run(&helper, factory);

    assert_ne!(OK, Fixture::net_error(&helper));
    assert_eq!(
        b"sensitive data".to_vec(),
        std::fs::read(&target).expect("target")
    );
}
