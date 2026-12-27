// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of the parts of `google_apis/common/base_requests_unittest.cc` that
//! need no network service. The tests that start a request to a test server
//! (`UrlFetchRequestBaseResponseCodeOverride`, `CrossOriginRedirectFailsRequest`,
//! `AuthorizationHeaderKeptOnSameOriginRedirect` and
//! `ExtraCorsExemptRequestHeadersSent`) need `net::EmbeddedTestServer` and the
//! network service, and are not here.

#![allow(clippy::expect_used)]

use super::*;
use chromium_base::task::TaskQueue;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use std::cell::{Cell, RefCell};
use url_s2::gurl::GURL;

/// A sender whose task queue the test runs, and that counts the finished
/// requests.
struct FakeSender {
    queue: TaskQueue,
    finished: Cell<usize>,
}

impl FakeSender {
    fn new() -> Rc<Self> {
        Rc::new(Self {
            queue: TaskQueue::default(),
            finished: Cell::new(0),
        })
    }
}

impl RequestSender for FakeSender {
    fn get_traffic_annotation_tag(&self) -> MutableNetworkTrafficAnnotationTag {
        MutableNetworkTrafficAnnotationTag {
            unique_id_hash_code: 0,
        }
    }

    fn url_loader_factory(&self) -> Option<Rc<dyn URLLoaderFactory>> {
        None
    }

    fn task_runner(&self) -> TaskQueue {
        self.queue.clone()
    }

    fn blocking_task_runner(&self) -> TaskQueue {
        self.queue.clone()
    }

    fn request_finished(&self, _request: &UrlFetchRequestBase) {
        self.finished.set(self.finished.get() + 1);
    }
}

/// A request whose URL is `url`, and that records the premature failures.
struct FakeRequest {
    url: GURL,
    premature_failures: RefCell<Vec<ApiErrorCode>>,
    successful: ApiErrorCode,
    prepare_code: ApiErrorCode,
}

impl UrlFetchRequestHooks for FakeRequest {
    fn prepare(&self, _base: &UrlFetchRequestBase, callback: PrepareCallback) {
        callback(self.prepare_code);
    }

    fn get_url(&self) -> GURL {
        self.url.clone()
    }

    fn map_reason_to_error(&self, code: ApiErrorCode, reason: &str) -> ApiErrorCode {
        if reason == "rateLimitExceeded" {
            return ApiErrorCode::HTTP_SERVICE_UNAVAILABLE;
        }
        code
    }

    fn is_successful_error_code(&self, error: ApiErrorCode) -> bool {
        error == self.successful
    }

    fn process_url_fetch_results(
        &self,
        base: &UrlFetchRequestBase,
        _response_head: Option<&URLResponseHead>,
        _response_file: PathBuf,
        _response_body: Vec<u8>,
    ) {
        base.on_process_url_fetch_results_complete();
    }

    fn run_callback_on_premature_failure(&self, _base: &UrlFetchRequestBase, code: ApiErrorCode) {
        self.premature_failures.borrow_mut().push(code);
    }
}

fn new_request(sender: &Rc<FakeSender>, url: &str) -> (UrlFetchRequestBase, Rc<FakeRequest>) {
    let hooks = Rc::new(FakeRequest {
        url: url_parse_s1::gurl(url),
        premature_failures: RefCell::new(Vec::new()),
        successful: ApiErrorCode::HTTP_SUCCESS,
        prepare_code: ApiErrorCode::HTTP_SUCCESS,
    });
    let request = UrlFetchRequestBase::new(sender.clone(), hooks.clone(), None, None);
    (request, hooks)
}

fn valid_json() -> &'static str {
    "{ \"test\": 123 }"
}

#[test]
fn parse_valid_json() {
    let json = parse_json(valid_json().as_bytes());
    let Some(json) = json else {
        panic!("valid JSON must parse");
    };
    let root_dict = json.as_dict().expect("the root is a dictionary");
    assert_eq!(root_dict.get("test").and_then(Value::as_int), Some(123));
}

#[test]
fn parse_invalid_json() {
    assert!(parse_json(b"$$$").is_none());
}

#[test]
fn parse_json_rejects_text_that_is_not_utf8() {
    assert!(parse_json(&[b'"', 0xff, b'"']).is_none());
}

#[test]
fn http_request_method_converts_to_string() {
    assert_eq!(http_request_method_to_string(HttpRequestMethod::Get), "GET");
    assert_eq!(
        http_request_method_to_string(HttpRequestMethod::Post),
        "POST"
    );
    assert_eq!(http_request_method_to_string(HttpRequestMethod::Put), "PUT");
    assert_eq!(
        http_request_method_to_string(HttpRequestMethod::Patch),
        "PATCH"
    );
    assert_eq!(
        http_request_method_to_string(HttpRequestMethod::Delete),
        "DELETE"
    );
}

#[test]
fn http_request_method_names_are_the_net_constants() {
    use net_http_s1::http_request_headers::{
        DELETE_METHOD, GET_METHOD, PATCH_METHOD, POST_METHOD, PUT_METHOD,
    };
    assert_eq!(
        http_request_method_to_string(HttpRequestMethod::Get).as_bytes(),
        GET_METHOD
    );
    assert_eq!(
        http_request_method_to_string(HttpRequestMethod::Post).as_bytes(),
        POST_METHOD
    );
    assert_eq!(
        http_request_method_to_string(HttpRequestMethod::Put).as_bytes(),
        PUT_METHOD
    );
    assert_eq!(
        http_request_method_to_string(HttpRequestMethod::Patch).as_bytes(),
        PATCH_METHOD
    );
    assert_eq!(
        http_request_method_to_string(HttpRequestMethod::Delete).as_bytes(),
        DELETE_METHOD
    );
}

#[test]
fn map_json_error_to_reason_reads_the_first_error() {
    let body = br#"{"error": {"errors": [{"domain": "usageLimits", "reason": "rateLimitExceeded"}], "code": 403}}"#;
    assert_eq!(
        map_json_error_to_reason(body).as_deref(),
        Some("rateLimitExceeded")
    );
}

#[test]
fn map_json_error_to_reason_reads_error_info_details() {
    let body = br#"{"error": {"details": [
        {"@type": "type.googleapis.com/google.rpc.Help"},
        {"@type": "type.googleapis.com/google.rpc.ErrorInfo", "reason": "quotaExceeded"}
    ]}}"#;
    assert_eq!(
        map_json_error_to_reason(body).as_deref(),
        Some("quotaExceeded")
    );
}

#[test]
fn map_json_error_to_reason_without_a_reason() {
    assert_eq!(
        map_json_error_to_reason(br#"{"error": {"code": 500}}"#),
        None
    );
    assert_eq!(map_json_error_to_reason(b"not json"), None);
    assert_eq!(
        map_json_error_to_reason(br#"{"error": {"errors": []}}"#),
        None
    );
}

#[test]
fn start_with_a_failed_prepare_and_an_empty_url_fails_later_with_other_error() {
    let sender = FakeSender::new();
    // Prepare fails with a code that is not a success, and there is no URL.
    let hooks = Rc::new(FakeRequest {
        url: GURL::default(),
        premature_failures: RefCell::new(Vec::new()),
        successful: ApiErrorCode::HTTP_SUCCESS,
        prepare_code: ApiErrorCode::HTTP_NOT_FOUND,
    });
    let request = Rc::new(UrlFetchRequestBase::new(
        sender.clone(),
        hooks.clone(),
        None,
        None,
    ));
    let callback: ReAuthenticateCallback =
        Rc::new(|_request: &dyn AuthenticatedRequestInterface| {});
    request.start("token", "", callback);
    // The error is reported on the task queue, not during Start.
    assert!(hooks.premature_failures.borrow().is_empty());
    sender.queue.run_until_idle();
    assert_eq!(
        *hooks.premature_failures.borrow(),
        vec![ApiErrorCode::OTHER_ERROR]
    );
    assert_eq!(sender.finished.get(), 1);
}

#[test]
fn cancel_reports_cancelled_and_finishes_the_request() {
    let sender = FakeSender::new();
    let (request, hooks) = new_request(&sender, "https://example.com/");
    request.cancel();
    assert_eq!(
        *hooks.premature_failures.borrow(),
        vec![ApiErrorCode::CANCELLED]
    );
    assert_eq!(sender.finished.get(), 1);
}

#[test]
fn weak_pointer_is_dead_after_the_request_is_dropped() {
    let sender = FakeSender::new();
    let (request, _hooks) = new_request(&sender, "https://example.com/");
    let weak = request.get_weak_ptr();
    assert!(weak.is_alive());
    drop(request);
    assert!(!weak.is_alive());
    assert!(weak.get().is_none());
}

#[test]
fn net_error_of_a_cancelled_request_is_err_failed() {
    let sender = FakeSender::new();
    let (request, _hooks) = new_request(&sender, "https://example.com/");
    // C++ does not set the error code on a cancel, so GetErrorCode is not read.
    assert_eq!(request.net_error(), ERR_FAILED);
    request.cancel();
    assert_eq!(request.net_error(), ERR_FAILED);
}
