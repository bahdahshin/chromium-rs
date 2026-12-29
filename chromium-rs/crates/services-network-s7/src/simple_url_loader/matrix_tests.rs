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

use std::cell::{Cell, RefCell};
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
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::net_error_list::{
    ERR_ACCESS_DENIED, ERR_CONTENT_DECODING_FAILED, ERR_CONTENT_LENGTH_MISMATCH,
    ERR_EMPTY_RESPONSE, ERR_FAILED, ERR_HTTP_RESPONSE_CODE_FAILURE, ERR_INSUFFICIENT_RESOURCES,
    ERR_NAME_NOT_RESOLVED, ERR_UNKNOWN_URL_SCHEME, OK,
};
use net_extras_s1::redirect_info::RedirectInfo;
use services_network_s4::url_loader_completion_status::from_error_code;
use services_network_s6::resource_request::ResourceRequest;
use url_s2::gurl::GURL;

use super::scripted_server::{
    wire_head, DownloadType, Helper, Reply, ScriptedFactory, ALL_DOWNLOAD_TYPES,
};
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
    env: Rc<dyn SimpleUrlLoaderEnvironment>,
}

static NEXT_DIR: AtomicUsize = AtomicUsize::new(0);

impl Fixture {
    /// Sets up the loader for `case`, with `script` as the server.
    pub(super) fn new(case: Case, script: impl Fn(&URLRequest) -> Reply + 'static) -> Self {
        Self::with_factory(case, ScriptedFactory::new(script))
    }

    /// Like [`Fixture::new`], for a script that also gets the upload body.
    pub(super) fn new_with_upload(
        case: Case,
        script: impl Fn(&URLRequest, &[u8]) -> Reply + 'static,
    ) -> Self {
        Self::with_factory(case, ScriptedFactory::new_with_upload(script))
    }

    fn with_factory(case: Case, factory: Rc<ScriptedFactory>) -> Self {
        let queue = TaskQueue::default();
        let env: Rc<dyn SimpleUrlLoaderEnvironment> = Rc::new(TestEnvironment {
            queue: queue.clone(),
        });
        Self::with_env(case, factory, queue, env)
    }

    /// Sets up the loader for `case`, with `env` as the environment of the
    /// loader and `queue` as its queue.
    pub(super) fn with_env(
        case: Case,
        factory: Rc<ScriptedFactory>,
        queue: TaskQueue,
        env: Rc<dyn SimpleUrlLoaderEnvironment>,
    ) -> Self {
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
            factory,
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
        let factory: Rc<dyn URLLoaderFactory> = self.factory.clone();
        self.helper_with_factory(factory, case, request)
    }

    /// `CreateHelper` for a request that is served by `factory`: the scripted
    /// server, or a mock. For an adopting case the factory creates the loader.
    pub(super) fn helper_with_factory(
        &self,
        factory: Rc<dyn URLLoaderFactory>,
        case: Case,
        request: ResourceRequest,
    ) -> (Rc<RefCell<Helper>>, Option<Rc<dyn URLLoaderFactory>>) {
        let original_url = request.url.clone();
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

/// A request with `method` for `url`, as `CreateHelperForURL` makes it.
pub(super) fn request_with_method(url: &str, method: &[u8]) -> ResourceRequest {
    ResourceRequest {
        url: url_parse_s1::gurl(url),
        method: method.to_vec(),
        ..ResourceRequest::default()
    }
}

/// The 200 response of the C++ `/echoheader?foo`: the value of the request
/// header, or `None` when the request does not have it.
fn echo_header_reply(request: &URLRequest, header: &str) -> Reply {
    let value = request
        .headers
        .headers
        .iter()
        .find(|h| h.key.eq_ignore_ascii_case(header))
        .map(|h| h.value.clone())
        .unwrap_or_else(|| b"None".to_vec());
    Reply::ok(200, &value)
}

/// The path of a `https://example.com` URL of these tests.
pub(super) fn path_of(url: &str) -> &str {
    url.strip_prefix("https://example.com").unwrap_or(url)
}

/// The script of the C++ `EmbeddedTestServer` for the URLs of these tests:
/// `/echo`, `/echoheader?<name>`, and `/server-redirect?<url>` and
/// `/server-redirect-307?<url>`. A redirect to a URL that is not http or https
/// fails with `ERR_UNKNOWN_URL_SCHEME`, as the URLRequest does.
pub(super) fn server_script(request: &URLRequest) -> Reply {
    let path = path_of(&request.url.url);
    if let Some(target) = path.strip_prefix("/server-redirect-307?") {
        // A 307 keeps the method and the body of the request.
        let mut reply = redirect_reply(307, "Temporary Redirect", target);
        if let Some(info) = reply.redirect.as_mut() {
            info.new_method = request.method.clone();
        }
        return reply;
    }
    if let Some(target) = path.strip_prefix("/server-redirect?") {
        return redirect_reply(301, "Moved Permanently", target);
    }
    if let Some(name) = path.strip_prefix("/echoheader?") {
        return echo_header_reply(request, name);
    }
    if path == "/echo" {
        return Reply::ok(200, b"Echo");
    }
    Reply::failed_before_headers(ERR_FAILED)
}

fn redirect_reply(code: u16, reason: &str, target: &str) -> Reply {
    let url = url_parse_s1::gurl(target);
    if url.scheme_is_http_or_https() {
        Reply::redirect(code, reason, &url)
    } else {
        Reply::failed_before_headers(ERR_UNKNOWN_URL_SCHEME)
    }
}

/// The value of header `name` in a raw response head, as `GetNormalizedHeader`
/// returns it: the value is trimmed, and the name is compared without case.
fn raw_header_value(head: &URLResponseHead, name: &str) -> Option<String> {
    let raw = &head.headers.as_ref()?.headers;
    raw.split(|&b| b == 0).find_map(|line| {
        let line = std::str::from_utf8(line).ok()?.trim_end_matches('\r');
        let (key, value) = line.split_once(':')?;
        key.trim()
            .eq_ignore_ascii_case(name)
            .then(|| value.trim().to_string())
    })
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
pub(super) fn a_body(n: usize) -> Vec<u8> {
    vec![b'a'; n]
}

/// The reply of `/response-size?<n>`.
pub(super) fn response_size_reply(n: usize) -> Reply {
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
        head: Some(wire_head(
            b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\n\r\n",
        )),
        body: Vec::new(),
        status: from_error_code(ERR_CONTENT_DECODING_FAILED, TimeTicks::default()),
        silent: false,
        redirect: None,
        events: None,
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
    reply.head = Some(wire_head(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n",
            TRUNCATED_BODY.len() + 4
        )
        .as_bytes(),
    ));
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
            reply.head = Some(wire_head(
                b"HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\n\r\n",
            ));
            reply.status.encoded_body_length.size = 20;
            reply
        });
        let url = format!("https://example.com/gzip-body?{}", "a".repeat(100));
        let (helper, factory) = fx.helper(case, &url);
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

/// `kExpectedResponse` of `simple_url_loader_unittest.cc`.
const EXPECTED_RESPONSE: &[u8] = b"Expected Response";

const REDIRECT_TO_ECHO: &str = "https://example.com/server-redirect?https://example.com/echo";

/// Starts the loader of `case` for `url`, with the server of these tests.
fn redirect_fixture(
    case: Case,
    url: &str,
) -> (
    Fixture,
    Rc<RefCell<Helper>>,
    Option<Rc<dyn URLLoaderFactory>>,
) {
    let fx = Fixture::new(case, server_script);
    let (helper, factory) = fx.helper(case, url);
    (fx, helper, factory)
}

/// The URL before a redirect and the `RedirectInfo` that the redirect callback
/// got, with the response code of its head, one entry per redirect.
type RedirectLog = Rc<RefCell<Vec<(String, String, Option<i32>)>>>;

fn logging_callback(
    log: &RedirectLog,
    remove: &'static [&'static str],
) -> crate::simple_url_loader::RedirectCallback {
    let log = log.clone();
    Rc::new(
        move |url_before: &GURL,
              info: &RedirectInfo,
              head: &URLResponseHead,
              removed: &mut Vec<String>| {
            log.borrow_mut().push((
                String::from_utf8_lossy(url_before.spec()).into_owned(),
                String::from_utf8_lossy(info.new_url.spec()).into_owned(),
                head.headers
                    .as_ref()
                    .and_then(|h| status_code_of(&h.headers)),
            ));
            removed.extend(remove.iter().map(|r| r.to_string()));
        },
    )
}

/// `Redirect`: redirects are followed.
#[test]
fn redirect() {
    for_each_case(true, |case| {
        let (fx, helper, factory) = redirect_fixture(case, REDIRECT_TO_ECHO);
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
                Some(b"Echo".to_vec()),
                helper.borrow().response_body,
                "{case:?}"
            );
        }
    });
}

/// `RedirectFile`: a redirect to a file URL fails.
#[test]
fn redirect_file() {
    for_each_case(true, |case| {
        let (fx, helper, factory) = redirect_fixture(
            case,
            "https://example.com/server-redirect?file:///etc/passwd",
        );
        fx.run(&helper, factory);

        assert_eq!(
            ERR_UNKNOWN_URL_SCHEME,
            Fixture::net_error(&helper),
            "{case:?}"
        );
        assert_eq!(
            Some(ERR_UNKNOWN_URL_SCHEME),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(None, Fixture::response_code(&helper), "{case:?}");
        let slot = helper.borrow().loader.clone();
        assert!(
            !slot
                .borrow()
                .as_ref()
                .unwrap()
                .with_response_info(|i| i.is_some()),
            "{case:?}"
        );
    });
}

/// `RedirectData`: a redirect to a data URL fails.
#[test]
fn redirect_data() {
    for_each_case(true, |case| {
        let (fx, helper, factory) = redirect_fixture(
            case,
            "https://example.com/server-redirect?data:text/plain;charset=utf-8;base64,Zm9v",
        );
        fx.run(&helper, factory);

        assert_eq!(
            ERR_UNKNOWN_URL_SCHEME,
            Fixture::net_error(&helper),
            "{case:?}"
        );
        assert_eq!(
            Some(ERR_UNKNOWN_URL_SCHEME),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert_eq!(None, Fixture::response_code(&helper), "{case:?}");
        let slot = helper.borrow().loader.clone();
        assert!(
            !slot
                .borrow()
                .as_ref()
                .unwrap()
                .with_response_info(|i| i.is_some()),
            "{case:?}"
        );
    });
}

/// `OnRedirectCallback`: the callback is invoked on a redirect.
#[test]
fn on_redirect_callback() {
    for_each_case(true, |case| {
        let (fx, helper, factory) = redirect_fixture(case, REDIRECT_TO_ECHO);
        let log = RedirectLog::default();
        let slot = helper.borrow().loader.clone();
        slot.borrow()
            .as_ref()
            .unwrap()
            .set_redirect_callback(logging_callback(&log, &[]));
        fx.run(&helper, factory);

        if !case.is_headers_only() {
            assert_eq!(
                Some(b"Echo".to_vec()),
                helper.borrow().response_body,
                "{case:?}"
            );
        }
        assert_eq!(
            vec![(
                "https://example.com/server-redirect?https://example.com/echo".to_string(),
                "https://example.com/echo".to_string(),
                Some(301),
            ),],
            *log.borrow(),
            "{case:?}"
        );
    });
}

/// `OnRedirectCallbackTwoRedirects`: the callback is invoked on each redirect.
#[test]
fn on_redirect_callback_two_redirects() {
    for_each_case(true, |case| {
        let initial = format!("https://example.com/server-redirect?{REDIRECT_TO_ECHO}");
        let (fx, helper, factory) = redirect_fixture(case, &initial);
        let log = RedirectLog::default();
        let slot = helper.borrow().loader.clone();
        slot.borrow()
            .as_ref()
            .unwrap()
            .set_redirect_callback(logging_callback(&log, &[]));
        fx.run(&helper, factory);

        if !case.is_headers_only() {
            assert_eq!(
                Some(b"Echo".to_vec()),
                helper.borrow().response_body,
                "{case:?}"
            );
        }
        let urls: Vec<String> = log
            .borrow()
            .iter()
            .map(|(before, _, _)| before.clone())
            .collect();
        assert_eq!(
            vec![initial, REDIRECT_TO_ECHO.to_string()],
            urls,
            "{case:?}"
        );
    });
}

/// `DeleteInOnRedirectCallback`: the loader is destroyed in the callback, and
/// nothing more happens.
#[test]
fn delete_in_on_redirect_callback() {
    for_each_case(true, |case| {
        let (fx, helper, factory) = redirect_fixture(case, REDIRECT_TO_ECHO);
        let slot = helper.borrow().loader.clone();
        let ran = Rc::new(Cell::new(false));
        let ran_in_callback = ran.clone();
        let callback_slot = slot.clone();
        slot.borrow()
            .as_ref()
            .unwrap()
            .set_redirect_callback(Rc::new(
                move |url_before: &GURL,
                      info: &RedirectInfo,
                      _head: &URLResponseHead,
                      _removed: &mut Vec<String>| {
                    // The loader is destroyed, then the parameters must still be usable.
                    callback_slot.borrow_mut().take();
                    assert!(!url_before.spec().is_empty());
                    assert!(!info.new_url.spec().is_empty());
                    ran_in_callback.set(true);
                },
            ));
        fx.start(&helper, factory);
        fx.wait();

        assert!(ran.get(), "{case:?}");
        assert!(slot.borrow().is_none(), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
    });
}

/// `OnRedirectCallbackReturnsExistingToBeRemovedHeaders`: a header that the
/// callback removes is not sent to the redirect target.
#[test]
fn on_redirect_callback_returns_existing_to_be_removed_headers() {
    for_each_case(true, |case| {
        let mut request = ResourceRequest {
            url: url_parse_s1::gurl(
                "https://example.com/server-redirect?https://example.com/echoheader?foo",
            ),
            method: b"GET".to_vec(),
            ..ResourceRequest::default()
        };
        request.headers.set_header(b"foo", EXPECTED_RESPONSE);
        let fx = Fixture::new(case, server_script);
        let (helper, factory) = fx.helper_with_request(case, request);
        let log = RedirectLog::default();
        let slot = helper.borrow().loader.clone();
        slot.borrow()
            .as_ref()
            .unwrap()
            .set_redirect_callback(logging_callback(&log, &["foo"]));
        fx.run(&helper, factory);

        assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
        if !case.is_headers_only() {
            assert_eq!(
                Some(b"None".to_vec()),
                helper.borrow().response_body,
                "{case:?}"
            );
        }
        assert_eq!(1, log.borrow().len(), "{case:?}");
    });
}

/// `OnRedirectCallbackReturnsNonExistingToBeRemovedHeaders`: removing a header
/// that the request does not have leaves the others.
#[test]
fn on_redirect_callback_returns_non_existing_to_be_removed_headers() {
    for_each_case(true, |case| {
        let mut request = ResourceRequest {
            url: url_parse_s1::gurl(
                "https://example.com/server-redirect?https://example.com/echoheader?foo",
            ),
            method: b"GET".to_vec(),
            ..ResourceRequest::default()
        };
        request.headers.set_header(b"foo", EXPECTED_RESPONSE);
        let fx = Fixture::new(case, server_script);
        let (helper, factory) = fx.helper_with_request(case, request);
        let log = RedirectLog::default();
        let slot = helper.borrow().loader.clone();
        slot.borrow()
            .as_ref()
            .unwrap()
            .set_redirect_callback(logging_callback(&log, &["bar"]));
        fx.run(&helper, factory);

        assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
        if !case.is_headers_only() {
            assert_eq!(
                Some(EXPECTED_RESPONSE.to_vec()),
                helper.borrow().response_body,
                "{case:?}"
            );
        }
        assert_eq!(1, log.borrow().len(), "{case:?}");
    });
}

/// `GetFinalURLAfterRedirect`: the final URL is the URL of the redirect target.
#[test]
fn get_final_url_after_redirect() {
    for_each_case(true, |case| {
        let (fx, helper, factory) = redirect_fixture(case, REDIRECT_TO_ECHO);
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

/// The final URL and the `foo` header that `OnResponseStartedCallback` got.
type SeenResponse = (String, Option<String>);

/// `OnResponseStartedCallback`: the callback gets the final URL, and the head of
/// the response that the redirect target sent.
#[test]
fn on_response_started_callback() {
    for_each_case(true, |case| {
        // The URL is canonical: GURL escapes the space of the query.
        let target = "https://example.com/set-header?foo:%20bar";
        let initial = format!("https://example.com/server-redirect?{target}");
        let fx = Fixture::new(case, |request| {
            if path_of(&request.url.url) == "/set-header?foo:%20bar" {
                let mut reply = Reply::ok(200, b"");
                reply.head = Some(wire_head(b"HTTP/1.1 200 OK\r\nfoo: bar\r\n\r\n"));
                reply
            } else {
                server_script(request)
            }
        });
        let (helper, factory) = fx.helper(case, &initial);
        let seen: Rc<RefCell<Option<SeenResponse>>> = Rc::new(RefCell::new(None));
        let seen_in_callback = seen.clone();
        let slot = helper.borrow().loader.clone();
        slot.borrow()
            .as_ref()
            .unwrap()
            .set_on_response_started_callback(Box::new(
                move |final_url: &GURL, head: &URLResponseHead| {
                    *seen_in_callback.borrow_mut() = Some((
                        String::from_utf8_lossy(final_url.spec()).into_owned(),
                        raw_header_value(head, "foo"),
                    ));
                },
            ));
        fx.run(&helper, factory);

        assert_eq!(
            Some((target.to_string(), Some("bar".to_string()))),
            seen.borrow().clone(),
            "{case:?}"
        );
    });
}

/// `RetryOn5xx`: a 5xx response is retried when the retry mode says so, up to
/// the number of retries.
#[test]
fn retry_on_5xx() {
    struct TestCase {
        max_retries: i32,
        retry_mode: i32,
        num_5xx: usize,
        expect_success: bool,
        expected_num_requests: usize,
    }
    let cases = [
        TestCase {
            max_retries: 0,
            retry_mode: SimpleURLLoader::RETRY_NEVER,
            num_5xx: 1,
            expect_success: false,
            expected_num_requests: 1,
        },
        TestCase {
            max_retries: 1,
            retry_mode: SimpleURLLoader::RETRY_ON_NETWORK_CHANGE,
            num_5xx: 1,
            expect_success: false,
            expected_num_requests: 1,
        },
        TestCase {
            max_retries: 1,
            retry_mode: SimpleURLLoader::RETRY_ON_5XX,
            num_5xx: 1,
            expect_success: true,
            expected_num_requests: 2,
        },
        TestCase {
            max_retries: 1,
            retry_mode: SimpleURLLoader::RETRY_ON_5XX | SimpleURLLoader::RETRY_ON_NETWORK_CHANGE,
            num_5xx: 1,
            expect_success: true,
            expected_num_requests: 2,
        },
        TestCase {
            max_retries: 2,
            retry_mode: SimpleURLLoader::RETRY_ON_5XX,
            num_5xx: 2,
            expect_success: true,
            expected_num_requests: 3,
        },
        TestCase {
            max_retries: 2,
            retry_mode: SimpleURLLoader::RETRY_ON_5XX,
            num_5xx: 1,
            expect_success: true,
            expected_num_requests: 2,
        },
        TestCase {
            max_retries: 1,
            retry_mode: SimpleURLLoader::RETRY_ON_5XX,
            num_5xx: 2,
            expect_success: false,
            expected_num_requests: 2,
        },
    ];
    for_each_case(false, |case| {
        for test in &cases {
            let served = Rc::new(Cell::new(0usize));
            let counter = served.clone();
            let num_5xx = test.num_5xx;
            let fx = Fixture::new(case, move |_| {
                let n = counter.get();
                counter.set(n + 1);
                if n < num_5xx {
                    Reply::ok(501, b"")
                } else {
                    Reply::ok(200, b"x")
                }
            });
            let (helper, factory) = fx.helper(case, "foo://bar/initial");
            let slot = helper.borrow().loader.clone();
            slot.borrow()
                .as_ref()
                .unwrap()
                .set_retry_options(test.max_retries, test.retry_mode);
            fx.run(&helper, factory);

            if test.expect_success {
                assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
                assert_eq!(
                    Some(OK),
                    Fixture::completion_error_code(&helper),
                    "{case:?}"
                );
                assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
                if !case.is_headers_only() {
                    assert_eq!(
                        1,
                        helper.borrow().response_body.as_ref().map_or(0, Vec::len),
                        "{case:?}"
                    );
                }
            } else {
                assert_eq!(Some(501), Fixture::response_code(&helper), "{case:?}");
                assert_eq!(None, helper.borrow().response_body, "{case:?}");
            }
            assert_eq!(
                test.expected_num_requests,
                fx.factory.requested.borrow().len(),
                "{case:?}"
            );
            assert!(
                fx.factory
                    .requested
                    .borrow()
                    .iter()
                    .all(|url| url == "foo://bar/initial"),
                "{case:?}"
            );
            if case.download_type == DownloadType::AsStream {
                assert_eq!(
                    test.expected_num_requests - 1,
                    helper.borrow().stream_retries,
                    "{case:?}"
                );
            }
            assert_eq!(
                (test.expected_num_requests - 1) as i32,
                slot.borrow().as_ref().unwrap().get_num_retries(),
                "{case:?}"
            );
        }
    });
}

/// `RetryOnNameNotResolved`: a resolution error is retried when the retry mode
/// says so, up to the number of retries.
#[test]
fn retry_on_name_not_resolved() {
    struct TestCase {
        max_retries: i32,
        retry_mode: i32,
        num_errors: usize,
        expect_success: bool,
        expected_num_requests: usize,
    }
    let cases = [
        TestCase {
            max_retries: 0,
            retry_mode: SimpleURLLoader::RETRY_NEVER,
            num_errors: 1,
            expect_success: false,
            expected_num_requests: 1,
        },
        TestCase {
            max_retries: 1,
            retry_mode: SimpleURLLoader::RETRY_ON_NETWORK_CHANGE,
            num_errors: 1,
            expect_success: false,
            expected_num_requests: 1,
        },
        TestCase {
            max_retries: 1,
            retry_mode: SimpleURLLoader::RETRY_ON_NAME_NOT_RESOLVED,
            num_errors: 1,
            expect_success: true,
            expected_num_requests: 2,
        },
        TestCase {
            max_retries: 1,
            retry_mode: SimpleURLLoader::RETRY_ON_NAME_NOT_RESOLVED
                | SimpleURLLoader::RETRY_ON_NETWORK_CHANGE,
            num_errors: 1,
            expect_success: true,
            expected_num_requests: 2,
        },
        TestCase {
            max_retries: 2,
            retry_mode: SimpleURLLoader::RETRY_ON_NAME_NOT_RESOLVED,
            num_errors: 2,
            expect_success: true,
            expected_num_requests: 3,
        },
        TestCase {
            max_retries: 2,
            retry_mode: SimpleURLLoader::RETRY_ON_NAME_NOT_RESOLVED,
            num_errors: 1,
            expect_success: true,
            expected_num_requests: 2,
        },
        TestCase {
            max_retries: 1,
            retry_mode: SimpleURLLoader::RETRY_ON_NAME_NOT_RESOLVED,
            num_errors: 2,
            expect_success: false,
            expected_num_requests: 2,
        },
    ];
    for_each_case(false, |case| {
        for test in &cases {
            let served = Rc::new(Cell::new(0usize));
            let counter = served.clone();
            let num_errors = test.num_errors;
            let fx = Fixture::new(case, move |_| {
                let n = counter.get();
                counter.set(n + 1);
                if n < num_errors {
                    Reply::failed_before_headers(ERR_NAME_NOT_RESOLVED)
                } else {
                    Reply::ok(200, b"x")
                }
            });
            let (helper, factory) = fx.helper(case, "foo://bar/initial");
            let slot = helper.borrow().loader.clone();
            slot.borrow()
                .as_ref()
                .unwrap()
                .set_retry_options(test.max_retries, test.retry_mode);
            fx.run(&helper, factory);

            if test.expect_success {
                assert_eq!(OK, Fixture::net_error(&helper), "{case:?}");
                assert_eq!(
                    Some(OK),
                    Fixture::completion_error_code(&helper),
                    "{case:?}"
                );
                assert_eq!(Some(200), Fixture::response_code(&helper), "{case:?}");
                if !case.is_headers_only() {
                    assert_eq!(
                        1,
                        helper.borrow().response_body.as_ref().map_or(0, Vec::len),
                        "{case:?}"
                    );
                }
            } else {
                assert_eq!(
                    ERR_NAME_NOT_RESOLVED,
                    Fixture::net_error(&helper),
                    "{case:?}"
                );
                assert_eq!(
                    Some(ERR_NAME_NOT_RESOLVED),
                    Fixture::completion_error_code(&helper),
                    "{case:?}"
                );
            }
            assert_eq!(
                test.expected_num_requests,
                fx.factory.requested.borrow().len(),
                "{case:?}"
            );
            assert!(
                fx.factory
                    .requested
                    .borrow()
                    .iter()
                    .all(|url| url == "foo://bar/initial"),
                "{case:?}"
            );
            if case.download_type == DownloadType::AsStream {
                assert_eq!(
                    test.expected_num_requests - 1,
                    helper.borrow().stream_retries,
                    "{case:?}"
                );
            }
            assert_eq!(
                (test.expected_num_requests - 1) as i32,
                slot.borrow().as_ref().unwrap().get_num_retries(),
                "{case:?}"
            );
        }
    });
}

/// `NoRetryOn4xx`: with retries on 5xx enabled, a 4xx response is not retried.
#[test]
fn no_retry_on_4xx() {
    for_each_case(false, |case| {
        let fx = Fixture::new(case, |_| Reply::ok(401, b""));
        let (helper, factory) = fx.helper(case, "foo://bar/");
        let slot = helper.borrow().loader.clone();
        slot.borrow()
            .as_ref()
            .unwrap()
            .set_retry_options(1, SimpleURLLoader::RETRY_ON_5XX);
        fx.run(&helper, factory);

        assert_eq!(Some(401), Fixture::response_code(&helper), "{case:?}");
        assert_eq!(None, helper.borrow().response_body, "{case:?}");
        assert_eq!(1, fx.factory.requested.borrow().len(), "{case:?}");
        if case.download_type == DownloadType::AsStream {
            assert_eq!(0, helper.borrow().stream_retries, "{case:?}");
        }
    });
}

/// `FileCreateError`: a download to a path that cannot be created fails with
/// the error of the file. The directory at the path stays.
#[test]
fn file_create_error() {
    let case = file_case();
    let fx = Fixture::new(case, |_| Reply::ok(200, b"Echo"));
    std::fs::create_dir(fx.dir.join("foo")).expect("test directory");
    let (helper, factory) = fx.helper(case, "https://example.com/echo");
    helper.borrow_mut().expect_path_exists_on_error = true;
    fx.run(&helper, factory);

    assert_eq!(ERR_ACCESS_DENIED, Fixture::net_error(&helper));
    assert_eq!(None, Fixture::completion_error_code(&helper));
    let slot = helper.borrow().loader.clone();
    assert!(slot
        .borrow()
        .as_ref()
        .unwrap()
        .with_response_info(|i| i.is_some()));
    assert_eq!(None, helper.borrow().response_body);
}
