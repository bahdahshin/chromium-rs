// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The network call that the printer classes make: `SimpleURLLoader::Create`
//! followed by `DownloadToString`.
//!
//! This is not a port of a file of the slice. The classes in this crate fetch
//! a URL and take the body as a string, which is the one call they make of the
//! network stack. The caller supplies the loader as a [`UrlDownloader`], as the
//! C++ callers supply a `SharedURLLoaderFactory`. The body is bytes, as the
//! `std::string` of the C++ is.

use url_s2::gurl::GURL;

/// The request that the printer classes make: the URL, the load flags and
/// whether cookies are left out. Those are the fields of the C++ request that
/// the classes set.
#[derive(Clone, Debug)]
pub struct DownloadRequest {
    pub url: GURL,
    pub load_flags: i32,
    pub omit_credentials: bool,
}

/// The result of a download: the body, or the network error code (`net::Error`).
pub type DownloadResult = Result<Vec<u8>, i32>;

/// Receives the result of a download. It runs once, on the thread of the
/// downloader.
pub type DownloadCallback = Box<dyn FnOnce(DownloadResult)>;

/// Downloads URLs into memory, as `SimpleURLLoader::DownloadToString` does.
pub trait UrlDownloader {
    /// Starts the download of `request`, with a body of at most
    /// `max_body_size` bytes. `callback` gets the body, or the network error
    /// when the download fails, including an HTTP error status.
    fn download_to_string(
        &self,
        request: DownloadRequest,
        max_body_size: usize,
        callback: DownloadCallback,
    );
}

/// A network for the tests: each URL has a response that the test sets.
#[cfg(test)]
pub(crate) mod fake {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use chromium_base::task::TaskQueue;
    use net_base_s2::net_errors::ERR_HTTP_RESPONSE_CODE_FAILURE;

    use super::{DownloadCallback, DownloadRequest, DownloadResult, UrlDownloader};

    /// One response of the fake network.
    #[derive(Clone)]
    struct Response {
        body: Vec<u8>,
        status: u16,
    }

    /// Answers the URLs that the test registered, each answer as a task of the
    /// queue, as a network reply is. A status other than 200 fails the download
    /// with `ERR_HTTP_RESPONSE_CODE_FAILURE`. A URL that was not registered
    /// fails with `ERR_FILE_NOT_FOUND`.
    pub(crate) struct FakeDownloader {
        queue: TaskQueue,
        responses: RefCell<BTreeMap<Vec<u8>, Response>>,
    }

    impl FakeDownloader {
        pub(crate) fn new(queue: TaskQueue) -> Rc<Self> {
            Rc::new(Self {
                queue,
                responses: RefCell::new(BTreeMap::new()),
            })
        }

        /// Answers `url` with `body` and HTTP status 200, or replaces the answer.
        pub(crate) fn add_response(&self, url: &str, body: &[u8]) {
            self.add_response_with_status(url, body, 200);
        }

        pub(crate) fn add_response_with_status(&self, url: &str, body: &[u8], status: u16) {
            self.responses.borrow_mut().insert(
                url.as_bytes().to_vec(),
                Response {
                    body: body.to_vec(),
                    status,
                },
            );
        }
    }

    impl UrlDownloader for FakeDownloader {
        fn download_to_string(
            &self,
            request: DownloadRequest,
            _max_body_size: usize,
            callback: DownloadCallback,
        ) {
            let response = self.responses.borrow().get(request.url.spec()).cloned();
            let result: DownloadResult = match response {
                Some(Response { body, status: 200 }) => Ok(body),
                Some(_) => Err(ERR_HTTP_RESPONSE_CODE_FAILURE),
                None => Err(net_base_s2::net_errors::ERR_FILE_NOT_FOUND),
            };
            self.queue.post(move || callback(result));
        }
    }
}
