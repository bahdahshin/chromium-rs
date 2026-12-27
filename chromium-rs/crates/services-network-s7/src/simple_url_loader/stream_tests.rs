// Copyright 2017 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of the `SimpleURLLoaderStreamTest` tests of
//! `simple_url_loader_unittest.cc`. They download to a stream, through the
//! `SimpleURLLoaderStreamConsumer` of the helper.

use net_base_s2::net_error_list::OK;

use super::matrix_tests::{
    a_body, request_with_method, response_size_reply, Case, Fixture, ReadAndDiscard,
};
use super::scripted_server::DownloadType;
use super::upload_tests::{
    attach_string, upload_script, with_loader, FAIL_ONCE_URL, SHORT_UPLOAD_BODY,
};
use super::SimpleURLLoader;

/// The case of `SimpleURLLoaderStreamTest`: a download to a stream.
fn stream_case() -> Case {
    Case {
        download_type: DownloadType::AsStream,
        read_and_discard: ReadAndDiscard::Disabled,
        adopt: false,
    }
}

/// `OnDataReceivedCompletesAsync`: the data is resumed from a posted task, and
/// the whole body arrives.
#[test]
fn on_data_received_completes_async() {
    let case = stream_case();
    let size = 2 * 1024 * 1024;
    let fx = Fixture::new(case, move |_| response_size_reply(size));
    let (helper, factory) = fx.helper_with_request(
        case,
        request_with_method("https://example.com/response-size", b"GET"),
    );
    helper.borrow_mut().async_resume = Some(fx.queue.clone());
    fx.run(&helper, factory);
    assert_eq!(OK, Fixture::net_error(&helper));
    assert_eq!(Some(OK), Fixture::completion_error_code(&helper));
    assert_eq!(Some(200), Fixture::response_code(&helper));
    assert_eq!(Some(a_body(size)), helper.borrow().response_body);
    assert_eq!(0, helper.borrow().stream_retries);
}

/// `OnDataReceivedDestruction`: the class is destroyed during `OnDataReceived`,
/// which must not crash.
#[test]
fn on_data_received_destruction() {
    let case = stream_case();
    let fx = Fixture::new(case, |_| response_size_reply(1));
    let (helper, factory) = fx.helper_with_request(
        case,
        request_with_method("https://example.com/response-size?1", b"GET"),
    );
    helper.borrow_mut().destroy_on_data_received = true;
    fx.run(&helper, factory);
    assert!(helper.borrow().loader.borrow().is_none());
    // Make sure no pending task results in a crash.
    fx.wait();
}

/// `OnRetryCompletesAsync`: a 5xx response is retried, and the retried body is
/// streamed to the consumer.
#[test]
fn on_retry_completes_async() {
    let case = stream_case();
    let fx = Fixture::new_with_upload(case, upload_script());
    let (helper, factory) =
        fx.helper_with_request(case, request_with_method(FAIL_ONCE_URL, b"POST"));
    attach_string(&helper, SHORT_UPLOAD_BODY.to_vec());
    with_loader(&helper, |loader| {
        loader.set_retry_options(1, SimpleURLLoader::RETRY_ON_5XX);
    });
    fx.run(&helper, factory);
    assert_eq!(OK, Fixture::net_error(&helper));
    assert_eq!(Some(OK), Fixture::completion_error_code(&helper));
    assert_eq!(
        Some(SHORT_UPLOAD_BODY.to_vec()),
        helper.borrow().response_body
    );
    assert_eq!(1, helper.borrow().stream_retries);
}

/// `OnRetryDestruction`: the class is destroyed during `OnRetry`, which must
/// not crash.
#[test]
fn on_retry_destruction() {
    let case = stream_case();
    let fx = Fixture::new_with_upload(case, upload_script());
    let (helper, factory) =
        fx.helper_with_request(case, request_with_method(FAIL_ONCE_URL, b"POST"));
    attach_string(&helper, SHORT_UPLOAD_BODY.to_vec());
    helper.borrow_mut().destroy_on_retry = true;
    with_loader(&helper, |loader| {
        loader.set_retry_options(1, SimpleURLLoader::RETRY_ON_5XX);
    });
    fx.run(&helper, factory);
    assert!(helper.borrow().loader.borrow().is_none());
    // Make sure no pending task results in a crash.
    fx.wait();
}
