// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chromeos/printing/remote_ppd_fetcher.{h,cc}`.
//!
//! A [`RemotePpdFetcher`] fetches the contents of a PPD file that is hosted at
//! an HTTP or HTTPS URL. The PPD file then configures a printer in CUPS. The
//! contents are bytes, as the C++ `std::string` is.

use std::rc::Rc;

use chromium_base::task::TaskQueue;
use url_s2::gurl::GURL;

use crate::url_download::{DownloadCallback, DownloadRequest, DownloadResult, UrlDownloader};

#[cfg(test)]
mod tests;

/// `SimpleURLLoader::kMaxBoundedStringDownloadSize`.
const MAX_BOUNDED_STRING_DOWNLOAD_SIZE: usize =
    services_network_s7::simple_url_loader::SimpleURLLoader::K_MAX_BOUNDED_STRING_DOWNLOAD_SIZE;

/// `RemotePpdFetcher::FetchResultCode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FetchResultCode {
    Success,
    /// The catch-all for network errors, such as an unreachable URL.
    NetworkError,
}

/// `RemotePpdFetcher::FetchCallback`. It runs once, as a task of the queue.
pub type FetchCallback = Box<dyn FnOnce(FetchResultCode, Vec<u8>)>;

/// `RemotePpdFetcher`.
pub trait RemotePpdFetcher {
    /// Fetches the contents of `url`, which must be HTTP or HTTPS. `cb` gets
    /// `Success` and the contents, or `NetworkError` and no contents.
    fn fetch(&self, url: &GURL, cb: FetchCallback);
}

/// `RemotePpdFetcher::Create`. `queue` runs the callbacks. `downloader` makes
/// the requests.
pub fn create(queue: TaskQueue, downloader: Rc<dyn UrlDownloader>) -> Box<dyn RemotePpdFetcher> {
    Box::new(RemotePpdFetcherImpl { queue, downloader })
}

/// `RemotePpdFetcherImpl`.
struct RemotePpdFetcherImpl {
    queue: TaskQueue,
    downloader: Rc<dyn UrlDownloader>,
}

impl RemotePpdFetcher for RemotePpdFetcherImpl {
    fn fetch(&self, url: &GURL, cb: FetchCallback) {
        debug_assert!(url.scheme_is_http_or_https());
        // The request has the defaults of the C++ request, with only the URL set.
        let request = DownloadRequest {
            url: url.clone(),
            load_flags: 0,
            omit_credentials: false,
        };
        let queue = self.queue.clone();
        let callback: DownloadCallback =
            Box::new(move |result| on_remote_url_loaded(&queue, cb, result));
        self.downloader
            .download_to_string(request, MAX_BOUNDED_STRING_DOWNLOAD_SIZE, callback);
    }
}

/// `OnRemoteUrlLoaded`: passes the contents, or the error, to the callback.
fn on_remote_url_loaded(queue: &TaskQueue, cb: FetchCallback, result: DownloadResult) {
    match result {
        Ok(contents) => invoke_callback_with_contents(queue, cb, contents),
        Err(_net_error) => invoke_callback_with_error(queue, cb),
    }
}

/// `InvokeCallbackWithContents`: runs `cb` with the contents, as a task.
fn invoke_callback_with_contents(queue: &TaskQueue, cb: FetchCallback, contents: Vec<u8>) {
    queue.post(move || cb(FetchResultCode::Success, contents));
}

/// `InvokeCallbackWithError`: runs `cb` with a network error and no contents, as
/// a task.
fn invoke_callback_with_error(queue: &TaskQueue, cb: FetchCallback) {
    queue.post(move || cb(FetchResultCode::NetworkError, Vec::new()));
}
