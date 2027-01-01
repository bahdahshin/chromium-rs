// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `remote_ppd_fetcher_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use url_parse_s1::gurl;

use super::*;
use crate::url_download::fake::FakeDownloader;

/// The code and the contents that a fetch answered with.
type Answer = (FetchResultCode, Vec<u8>);

/// Fetches `url` and runs the queue. Returns the code and the contents that the
/// callback got.
fn fetch(url: &str, loader: Rc<FakeDownloader>, queue: &TaskQueue) -> (FetchResultCode, Vec<u8>) {
    let fetcher = create(queue.clone(), loader);
    let slot: Rc<RefCell<Option<Answer>>> = Rc::new(RefCell::new(None));
    let sink = slot.clone();
    fetcher.fetch(
        &gurl(url),
        Box::new(move |code, contents| *sink.borrow_mut() = Some((code, contents))),
    );
    queue.run_until_idle();
    let answer = slot.borrow_mut().take();
    answer.expect("the fetch must answer")
}

#[test]
fn fetch_successful() {
    let queue = TaskQueue::default();
    let loader = FakeDownloader::new(queue.clone());
    loader.add_response("https://good-url/", b"ppd-content");

    let (code, result) = fetch("https://good-url/", loader, &queue);
    assert_eq!(code, FetchResultCode::Success);
    assert_eq!(result, b"ppd-content".to_vec());
}

#[test]
fn network_error() {
    let queue = TaskQueue::default();
    let loader = FakeDownloader::new(queue.clone());
    loader.add_response_with_status("https://bad-url/", b"", 404);

    let (code, _result) = fetch("https://bad-url/", loader, &queue);
    assert_eq!(code, FetchResultCode::NetworkError);
}
