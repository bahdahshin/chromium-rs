// Copyright 2018 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/public/browser/background_fetch_response.h` and `.cc`.

use std::rc::Rc;

use chromium_base::time::Time;
use net_base_s6::file_path::FilePath;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use url_s2::gurl::GURL;

/// `content::BackgroundFetchResponse`: the response after a background fetch
/// has started.
#[derive(Clone, Debug)]
pub struct BackgroundFetchResponse {
    /// The URLs of the redirect chain.
    pub url_chain: Vec<GURL>,
    /// The response headers. `None` if there are none (the C++ may be null).
    pub headers: Option<Rc<HttpResponseHeaders>>,
}

impl BackgroundFetchResponse {
    /// `BackgroundFetchResponse::BackgroundFetchResponse`.
    pub fn new(url_chain: Vec<GURL>, headers: Option<Rc<HttpResponseHeaders>>) -> Self {
        BackgroundFetchResponse { url_chain, headers }
    }
}

/// `content::BackgroundFetchResult`: the result of a download.
#[derive(Debug)]
pub struct BackgroundFetchResult {
    /// The response of the download, if there is one.
    pub response: Option<Box<BackgroundFetchResponse>>,
    /// When the response was received.
    pub response_time: Time,
    /// The path of the downloaded file. Empty unless the result is a file.
    pub file_path: FilePath,
    /// The size, in bytes, of the file at `file_path`, if any.
    pub file_size: u64,
    /// The downloaded data, for in-memory downloads.
    pub in_memory_data: Option<Rc<Vec<u8>>>,
    /// Why the download failed, or `NoFailure`.
    pub failure_reason: FailureReason,
}

/// `BackgroundFetchResult::FailureReason`. Failures that happen after the
/// download has started are reported via
/// `BackgroundFetchDelegate::Client::OnDownloadComplete`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FailureReason {
    /// None of the failures below occurred. The fetch could still have failed
    /// with an error code such as 404.
    NoFailure,
    /// The download was aborted after reaching a threshold where it was decided
    /// it is not worth attempting to start again.
    Network,
    /// The download was not completed before the timeout.
    TimedOut,
    /// The download was cancelled by the user.
    Cancelled,
    /// Catch-all error, used when the reason is unknown or not exposed to the
    /// developer.
    FetchError,
}

impl BackgroundFetchResult {
    /// `BackgroundFetchResult::BackgroundFetchResult` for failed downloads.
    pub fn new_failed(
        response: Option<Box<BackgroundFetchResponse>>,
        response_time: Time,
        failure_reason: FailureReason,
    ) -> Self {
        BackgroundFetchResult {
            response,
            response_time,
            file_path: FilePath::new(Vec::new()),
            file_size: 0,
            in_memory_data: None,
            failure_reason,
        }
    }

    /// `BackgroundFetchResult::BackgroundFetchResult` for successful
    /// file-backed downloads.
    pub fn new_file(
        response: Option<Box<BackgroundFetchResponse>>,
        response_time: Time,
        path: FilePath,
        file_size: u64,
    ) -> Self {
        BackgroundFetchResult {
            response,
            response_time,
            file_path: path,
            file_size,
            in_memory_data: None,
            failure_reason: FailureReason::NoFailure,
        }
    }

    /// `BackgroundFetchResult::BackgroundFetchResult` for successful
    /// in-memory downloads.
    pub fn new_in_memory(
        response: Option<Box<BackgroundFetchResponse>>,
        response_time: Time,
        in_memory_data: Rc<Vec<u8>>,
    ) -> Self {
        BackgroundFetchResult {
            response,
            response_time,
            file_path: FilePath::new(Vec::new()),
            file_size: 0,
            in_memory_data: Some(in_memory_data),
            failure_reason: FailureReason::NoFailure,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_result_has_no_file_and_no_data() {
        let result =
            BackgroundFetchResult::new_failed(None, Time::default(), FailureReason::Cancelled);
        assert_eq!(result.failure_reason, FailureReason::Cancelled);
        assert!(result.file_path.is_empty());
        assert_eq!(result.file_size, 0);
        assert!(result.in_memory_data.is_none());
        assert!(result.response.is_none());
    }

    #[test]
    fn file_result_keeps_the_path_and_has_no_failure() {
        let path = FilePath::new(b"/tmp/file".to_vec());
        let result = BackgroundFetchResult::new_file(None, Time::default(), path.clone(), 42);
        assert_eq!(result.failure_reason, FailureReason::NoFailure);
        assert_eq!(result.file_path, path);
        assert_eq!(result.file_size, 42);
    }

    #[test]
    fn in_memory_result_keeps_the_data() {
        let data = Rc::new(vec![1u8, 2, 3]);
        let result = BackgroundFetchResult::new_in_memory(None, Time::default(), Rc::clone(&data));
        assert_eq!(result.failure_reason, FailureReason::NoFailure);
        assert_eq!(result.in_memory_data.as_deref(), Some(&vec![1u8, 2, 3]));
    }

    #[test]
    fn response_keeps_the_chain() {
        let response = BackgroundFetchResponse::new(Vec::new(), None);
        assert!(response.url_chain.is_empty());
        assert!(response.headers.is_none());
    }
}
