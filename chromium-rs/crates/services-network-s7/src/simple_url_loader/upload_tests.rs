// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the upload tests of `SimpleURLLoaderNoAdoptInProgressLoadTest` in
//! `simple_url_loader_unittest.cc`, and the two redirect tests that upload a
//! body. Each runs for every download type and read-and-discard setting, as the
//! C++ instantiation does.
//!
//! The C++ server reads the upload body and answers `/echo` (for POST and PUT)
//! with it, and `/echoall` with a page that shows the body and the raw request.
//! [`upload_script`] does the same. The test file that the file tests upload is
//! not in the source tree, so each test writes [`TEST_FILE_CONTENTS`] to a file
//! of its own and compares with those bytes.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use chromium_mojom::services::network::public::mojom::url_request::URLRequest;
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::net_error_list::{ERR_FILE_NOT_FOUND, OK};
use url_s2::gurl::GURL;

use super::matrix_tests::{
    for_each_case, path_of, request_with_method, server_script, Case, Fixture,
};
use super::scripted_server::{DownloadType, Helper, Reply};
use super::SimpleURLLoader;

/// `kShortUploadBody` of the C++ test.
pub(super) const SHORT_UPLOAD_BODY: &[u8] = b"Though this upload be but little, it is fierce.";

/// The contents of the file that the file tests upload. The C++ test uploads
/// `services/test/data/title1.html`, which is not in this source tree.
const TEST_FILE_CONTENTS: &[u8] =
    b"<!doctype html>\n<title>Title 1</title>\n<p>Upload test file.</p>\n";

const ECHO_URL: &str = "https://example.com/echo";
const ECHO_ALL_URL: &str = "https://example.com/echoall";
pub(super) const FAIL_ONCE_URL: &str = "https://example.com/fail-once-then-echo-body";
const HUNG_URL: &str = "https://example.com/hung";
const REDIRECT_307_URL: &str = "https://example.com/server-redirect-307?https://example.com/echo";

/// `GetLongUploadBody()`: a string longer than the largest upload that is
/// copied into the request, so that it is streamed.
pub(super) fn long_upload_body() -> Vec<u8> {
    long_upload_body_of_size(SimpleURLLoader::K_MAX_UPLOAD_STRING_SIZE_TO_COPY)
}

/// `GetLongUploadBody(size)`: a body that is longer than `size`.
pub(super) fn long_upload_body_of_size(size: usize) -> Vec<u8> {
    let mut body = Vec::new();
    while body.len() <= size {
        body.extend_from_slice(SHORT_UPLOAD_BODY);
    }
    body
}

/// The upload body of the scripted server's `/echo`, and the page of its
/// `/echoall`, which lists the body split at `&` and the request as sent.
fn echo_all_page(request: &URLRequest, upload: &[u8]) -> Vec<u8> {
    let mut page = b"<!doctype html><title>EmbeddedTestServer - EchoAll</title><style>\
pre { border: 1px solid black; margin: 5px; padding: 5px }</style>\
<div style=\"float: right\"><a href=\"/echo\">back to referring page</a></div>\
<h1>Request Body:</h1><pre>"
        .to_vec();
    for part in upload.split(|&byte| byte == b'&') {
        page.extend_from_slice(part);
        page.push(b'\n');
    }
    page.extend_from_slice(b"</pre><h1>Request Headers:</h1><pre id='request-headers'>");
    page.extend_from_slice(
        format!(
            "{} {} HTTP/1.1\r\n",
            request.method,
            path_of(&request.url.url)
        )
        .as_bytes(),
    );
    for header in &request.headers.headers {
        page.extend_from_slice(format!("{}: ", header.key).as_bytes());
        page.extend_from_slice(&header.value);
        page.extend_from_slice(b"\r\n");
    }
    page.extend_from_slice(b"</pre>");
    page
}

/// The server of the upload tests. `/fail-once-then-echo-body` answers 500 the
/// first time and then echoes the body, as `FailOnceThenEchoBody` does for the
/// fixture.
pub(super) fn upload_script() -> impl Fn(&URLRequest, &[u8]) -> Reply + 'static {
    let failed_once = Cell::new(false);
    move |request, upload| {
        let is_upload = request.method == "POST" || request.method == "PUT";
        match path_of(&request.url.url) {
            "/echo" if is_upload => Reply::ok(200, upload),
            "/echoall" => Reply::ok(200, &echo_all_page(request, upload)),
            "/fail-once-then-echo-body" => {
                if failed_once.replace(true) {
                    Reply::ok(200, upload)
                } else {
                    Reply::ok(500, b"")
                }
            }
            "/hung" => Reply::hung(),
            _ => server_script(request),
        }
    }
}

/// Runs `f` on the loader of `helper`, which the test configures before it starts.
pub(super) fn with_loader<R>(
    helper: &Rc<RefCell<Helper>>,
    f: impl FnOnce(&SimpleURLLoader) -> R,
) -> R {
    let slot = helper.borrow().loader.clone();
    let guard = slot.borrow();
    f(guard.as_ref().expect("the loader is alive"))
}

/// Attaches a string upload of `body` with the content type `text/plain`.
pub(super) fn attach_string(helper: &Rc<RefCell<Helper>>, body: Vec<u8>) {
    with_loader(helper, |loader| {
        loader.attach_string_for_upload(body, Some(b"text/plain"));
    });
}

/// Writes the test file into the directory of `fx` and returns its path.
fn write_test_file(fx: &Fixture) -> PathBuf {
    let path = fx.dir.join("title1.html");
    std::fs::write(&path, TEST_FILE_CONTENTS).expect("test file");
    path
}

/// The body that the callback got, for the checks of `if (!IsHeadersOnly())`.
fn response_body(helper: &Rc<RefCell<Helper>>) -> Option<Vec<u8>> {
    helper.borrow().response_body.clone()
}

/// The checks that every upload test makes on the loader: no error, and the
/// completion status is OK.
pub(super) fn assert_ok(helper: &Rc<RefCell<Helper>>, case: Case) {
    assert_eq!(OK, Fixture::net_error(helper), "{case:?}");
    assert_eq!(Some(OK), Fixture::completion_error_code(helper), "{case:?}");
}

/// `if (GetDownloadType() == AS_STREAM) EXPECT_EQ(1, retries)`.
fn assert_stream_retries(helper: &Rc<RefCell<Helper>>, case: Case, retries: usize) {
    if case.download_type == DownloadType::AsStream {
        assert_eq!(retries, helper.borrow().stream_retries, "{case:?}");
    }
}

/// The response body must be `expected`, unless the download is headers only.
pub(super) fn assert_body(helper: &Rc<RefCell<Helper>>, case: Case, expected: &[u8]) {
    if !case.is_headers_only() {
        assert_eq!(Some(expected.to_vec()), response_body(helper), "{case:?}");
    }
}

/// Checks the echo of `/echoall` for a request with `method` and `content_type`.
fn assert_echo_all_request(body: &[u8], method: &str, content_type: &str) {
    let text = String::from_utf8_lossy(body);
    assert!(
        text.contains(&format!("Content-Type: {content_type}")),
        "{text}"
    );
    assert!(text.contains(&format!("{method} /")), "{text}");
}

#[test]
fn upload_short_string() {
    for_each_case(false, |case| {
        let fx = Fixture::new_with_upload(case, upload_script());
        let (helper, factory) =
            fx.helper_with_request(case, request_with_method(ECHO_URL, b"POST"));
        attach_string(&helper, SHORT_UPLOAD_BODY.to_vec());
        fx.run(&helper, factory);
        assert_ok(&helper, case);
        assert_body(&helper, case, SHORT_UPLOAD_BODY);
    });
}

#[test]
fn upload_long_string() {
    for_each_case(false, |case| {
        let fx = Fixture::new_with_upload(case, upload_script());
        let long = long_upload_body();
        let (helper, factory) =
            fx.helper_with_request(case, request_with_method(ECHO_URL, b"POST"));
        attach_string(&helper, long.clone());
        fx.run(&helper, factory);
        assert_ok(&helper, case);
        assert_body(&helper, case, &long);
    });
}

#[test]
fn upload_empty_string() {
    for_each_case(false, |case| {
        let fx = Fixture::new_with_upload(case, upload_script());
        let (helper, factory) =
            fx.helper_with_request(case, request_with_method(ECHO_URL, b"POST"));
        attach_string(&helper, Vec::new());
        fx.run(&helper, factory);
        assert_ok(&helper, case);
        assert_body(&helper, case, b"");

        // Also make sure the correct method was sent, with the right content-type.
        let (helper, factory) =
            fx.helper_with_request(case, request_with_method(ECHO_ALL_URL, b"POST"));
        attach_string(&helper, Vec::new());
        fx.run(&helper, factory);
        assert_ok(&helper, case);
        if !case.is_headers_only() {
            let body = response_body(&helper).expect("a body");
            assert_echo_all_request(&body, "POST", "text/plain");
            assert!(!String::from_utf8_lossy(&body).contains("PUT /"));
        }
    });
}

#[test]
fn upload_short_string_with_retry() {
    for_each_case(false, |case| {
        let fx = Fixture::new_with_upload(case, upload_script());
        let (helper, factory) =
            fx.helper_with_request(case, request_with_method(FAIL_ONCE_URL, b"POST"));
        attach_string(&helper, SHORT_UPLOAD_BODY.to_vec());
        with_loader(&helper, |loader| {
            loader.set_retry_options(1, SimpleURLLoader::RETRY_ON_5XX);
        });
        fx.run(&helper, factory);
        assert_ok(&helper, case);
        assert_body(&helper, case, SHORT_UPLOAD_BODY);
        assert_stream_retries(&helper, case, 1);
    });
}

#[test]
fn upload_long_string_with_retry() {
    for_each_case(false, |case| {
        let fx = Fixture::new_with_upload(case, upload_script());
        let long = long_upload_body();
        let (helper, factory) =
            fx.helper_with_request(case, request_with_method(FAIL_ONCE_URL, b"POST"));
        attach_string(&helper, long.clone());
        with_loader(&helper, |loader| {
            loader.set_retry_options(1, SimpleURLLoader::RETRY_ON_5XX);
        });
        fx.run(&helper, factory);
        assert_ok(&helper, case);
        assert_body(&helper, case, &long);
        assert_stream_retries(&helper, case, 1);
    });
}

#[test]
fn upload_file() {
    for_each_case(false, |case| {
        let fx = Fixture::new_with_upload(case, upload_script());
        let path = write_test_file(&fx);
        let (helper, factory) =
            fx.helper_with_request(case, request_with_method(ECHO_URL, b"POST"));
        with_loader(&helper, |loader| {
            loader.attach_file_for_upload(path.clone(), Some(b"text/plain"), 0, u64::MAX);
        });
        fx.run(&helper, factory);
        assert_ok(&helper, case);
        assert_body(&helper, case, TEST_FILE_CONTENTS);

        // Also make sure the correct method was sent, with the right content-type.
        let (helper, factory) =
            fx.helper_with_request(case, request_with_method(ECHO_ALL_URL, b"POST"));
        with_loader(&helper, |loader| {
            loader.attach_file_for_upload(path, Some(b"text/plain"), 0, u64::MAX);
        });
        fx.run(&helper, factory);
        assert_ok(&helper, case);
        if !case.is_headers_only() {
            let body = response_body(&helper).expect("a body");
            assert_echo_all_request(&body, "POST", "text/plain");
            assert!(!String::from_utf8_lossy(&body).contains("PUT /"));
        }
    });
}

#[test]
fn upload_file_range() {
    for_each_case(false, |case| {
        let fx = Fixture::new_with_upload(case, upload_script());
        let path = write_test_file(&fx);
        // These two values give a range of the test file.
        let offset: u64 = 7;
        let length: u64 = 13;
        let (helper, factory) =
            fx.helper_with_request(case, request_with_method(ECHO_URL, b"POST"));
        with_loader(&helper, |loader| {
            loader.attach_file_for_upload(path, Some(b"text/plain"), offset, length);
        });
        fx.run(&helper, factory);
        assert_ok(&helper, case);
        let range = &TEST_FILE_CONTENTS[offset as usize..(offset + length) as usize];
        assert_body(&helper, case, range);
    });
}

#[test]
fn upload_file_with_put() {
    for_each_case(false, |case| {
        let fx = Fixture::new_with_upload(case, upload_script());
        let path = write_test_file(&fx);
        let (helper, factory) = fx.helper_with_request(case, request_with_method(ECHO_URL, b"PUT"));
        with_loader(&helper, |loader| {
            loader.attach_file_for_upload(path.clone(), Some(b"text/plain"), 0, u64::MAX);
        });
        fx.run(&helper, factory);
        assert_ok(&helper, case);
        assert_body(&helper, case, TEST_FILE_CONTENTS);

        // Also make sure the correct method was sent, with the right content-type.
        let (helper, factory) =
            fx.helper_with_request(case, request_with_method(ECHO_ALL_URL, b"PUT"));
        with_loader(&helper, |loader| {
            loader.attach_file_for_upload(path, Some(b"text/salted"), 0, u64::MAX);
        });
        fx.run(&helper, factory);
        assert_ok(&helper, case);
        if !case.is_headers_only() {
            let body =
                String::from_utf8_lossy(&response_body(&helper).expect("a body")).into_owned();
            assert!(body.contains("Content-Type: text/salted"), "{body}");
            assert!(!body.contains("Content-Type: text/plain"), "{body}");
            assert!(!body.contains("POST /"), "{body}");
            assert!(body.contains("PUT /"), "{body}");
        }
    });
}

#[test]
fn upload_file_with_retry() {
    for_each_case(false, |case| {
        let fx = Fixture::new_with_upload(case, upload_script());
        let path = write_test_file(&fx);
        let (helper, factory) =
            fx.helper_with_request(case, request_with_method(FAIL_ONCE_URL, b"POST"));
        with_loader(&helper, |loader| {
            loader.attach_file_for_upload(path, Some(b"text/plain"), 0, u64::MAX);
            loader.set_retry_options(1, SimpleURLLoader::RETRY_ON_5XX);
        });
        fx.run(&helper, factory);
        assert_ok(&helper, case);
        if !case.is_headers_only() {
            assert_eq!(
                Some(TEST_FILE_CONTENTS.to_vec()),
                response_body(&helper),
                "{case:?}"
            );
            assert_eq!(
                TEST_FILE_CONTENTS.len() as i64,
                Fixture::content_size(&helper),
                "{case:?}"
            );
            assert_eq!(
                Some(TEST_FILE_CONTENTS.len() as u64),
                Fixture::decoded_body_length(&helper),
                "{case:?}"
            );
        }
        assert_stream_retries(&helper, case, 1);
    });
}

#[test]
fn upload_nonexistent_file() {
    for_each_case(false, |case| {
        let fx = Fixture::new_with_upload(case, upload_script());
        let (helper, factory) =
            fx.helper_with_request(case, request_with_method(ECHO_URL, b"POST"));
        // A path under the test directory that does not exist.
        let missing = fx.dir.join("this/file/does/not/exist");
        with_loader(&helper, |loader| {
            loader.attach_file_for_upload(missing, Some(b"text/plain"), 0, u64::MAX);
        });
        fx.run(&helper, factory);
        assert_eq!(ERR_FILE_NOT_FOUND, Fixture::net_error(&helper), "{case:?}");
        assert_eq!(
            Some(ERR_FILE_NOT_FOUND),
            Fixture::completion_error_code(&helper),
            "{case:?}"
        );
        assert!(
            with_loader(&helper, |loader| loader
                .with_response_info(|info| info.is_none())),
            "{case:?}"
        );
        assert_eq!(None, response_body(&helper), "{case:?}");
        assert_eq!(0, Fixture::content_size(&helper), "{case:?}");
        assert_eq!(Some(0), Fixture::decoded_body_length(&helper), "{case:?}");
    });
}

/// The upload is canceled before the request has been started by the loader.
#[test]
fn upload_file_canceled_before_loader_started() {
    for_each_case(false, |case| {
        let fx = Fixture::new_with_upload(case, upload_script());
        let path = write_test_file(&fx);
        let (helper, factory) = fx.helper_with_request(
            case,
            request_with_method("http://does_not_matter:7/", b"POST"),
        );
        with_loader(&helper, |loader| {
            loader.attach_file_for_upload(path, Some(b"text/plain"), 0, u64::MAX);
        });
        fx.start(&helper, factory);
        drop(helper);
        fx.wait();
    });
}

#[test]
fn upload_file_canceled_with_retry() {
    for_each_case(false, |case| {
        let fx = Fixture::new_with_upload(case, upload_script());
        let path = write_test_file(&fx);
        let (helper, factory) =
            fx.helper_with_request(case, request_with_method(HUNG_URL, b"POST"));
        with_loader(&helper, |loader| {
            loader.attach_file_for_upload(path, Some(b"text/plain"), 0, u64::MAX);
            loader.set_retry_options(2, SimpleURLLoader::RETRY_ON_5XX);
        });
        fx.start(&helper, factory);
        fx.wait();
        drop(helper);
        fx.wait();
    });
}

/// `UploadShortStringWithRedirect` and `UploadLongStringWithRedirect`: a 307
/// redirect keeps the method and the body, so the echo has the body.
fn upload_with_redirect(case: Case, body: Vec<u8>) {
    let fx = Fixture::new_with_upload(case, upload_script());
    let (helper, factory) =
        fx.helper_with_request(case, request_with_method(REDIRECT_307_URL, b"POST"));
    attach_string(&helper, body.clone());
    let redirects = Rc::new(Cell::new(0));
    let counter = redirects.clone();
    with_loader(&helper, |loader| {
        loader.set_on_redirect_callback(Rc::new(
            move |_: &GURL, _: &URLResponseHead, _: &mut Vec<String>| {
                counter.set(counter.get() + 1);
            },
        ));
    });
    fx.run(&helper, factory);
    assert_ok(&helper, case);
    assert_body(&helper, case, &body);
    // Make sure request really was redirected.
    assert_eq!(1, redirects.get(), "{case:?}");
}

#[test]
fn upload_short_string_with_redirect() {
    for_each_case(false, |case| {
        upload_with_redirect(case, SHORT_UPLOAD_BODY.to_vec())
    });
}

#[test]
fn upload_long_string_with_redirect() {
    for_each_case(false, |case| upload_with_redirect(case, long_upload_body()));
}
