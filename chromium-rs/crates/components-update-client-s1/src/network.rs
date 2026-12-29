// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/network.h` and `network.cc`.

use std::collections::BTreeMap;
use std::path::Path;
use std::rc::Rc;

use url_s2::gurl::GURL;

/// `NetworkFetcher::PostRequestCompleteCallback`. The arguments are the response
/// body (`None` on failure), the net error, the ETag, the `X-Cup-Server-Proof`
/// header, the `Set-Cookie` header, and the `X-Retry-After` value in seconds
/// (-1 when the header is absent).
pub type PostRequestCompleteCallback = Box<dyn FnOnce(Option<String>, i32, &str, &str, &str, i64)>;

/// `NetworkFetcher::DownloadToFileCompleteCallback`: the net error and the
/// content size.
pub type DownloadToFileCompleteCallback = Box<dyn FnOnce(i32, i64)>;

/// `NetworkFetcher::ResponseStartedCallback`: the response code and the content
/// length (-1 if not known). Repeating, so it is shared.
pub type ResponseStartedCallback = Rc<dyn Fn(i32, i64)>;

/// `NetworkFetcher::ProgressCallback`: the number of bytes received so far.
pub type ProgressCallback = Rc<dyn Fn(i64)>;

/// `NetworkFetcher::ResumableDownloadResult`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ResumableDownloadResult {
    /// A net error code; `net::OK` (0) on success.
    pub net_error: i32,
    /// Bytes written by this call, excluding prior file contents.
    pub content_size: i64,
    /// True if the caller must delete the partial file instead of resuming.
    pub invalidate_partial_file: bool,
    /// True if a write or flush failed because the disk is full.
    pub is_disk_full: bool,
}

/// `NetworkFetcher::DownloadToFileResumableCompleteCallback`.
pub type DownloadToFileResumableCompleteCallback = Box<dyn FnOnce(ResumableDownloadResult)>;

/// `NetworkFetcher::kHeaderEtag`.
pub const HEADER_ETAG: &str = "ETag";
/// `NetworkFetcher::kHeaderXCupServerProof`.
pub const HEADER_X_CUP_SERVER_PROOF: &str = "X-Cup-Server-Proof";
/// `NetworkFetcher::kHeaderXRetryAfter`.
pub const HEADER_X_RETRY_AFTER: &str = "X-Retry-After";
/// `NetworkFetcher::kHeaderCookie`.
pub const HEADER_COOKIE: &str = "Cookie";
/// `NetworkFetcher::kHeaderSetCookie`.
pub const HEADER_SET_COOKIE: &str = "Set-Cookie";

/// `NetworkFetcher`. The methods take `&self`, as the C++ methods are not
/// const but may be called again from a callback that the fetcher runs. An
/// implementation keeps its state behind interior mutability. The download
/// methods return a closure that cancels the download. Running it after
/// completion does nothing.
pub trait NetworkFetcher {
    /// Posts `post_data` to `url`.
    #[allow(clippy::too_many_arguments)]
    fn post_request(
        &self,
        url: &GURL,
        post_data: &str,
        content_type: &str,
        post_additional_headers: &BTreeMap<String, String>,
        response_started_callback: ResponseStartedCallback,
        progress_callback: ProgressCallback,
        post_request_complete_callback: PostRequestCompleteCallback,
    );

    /// Downloads `url` to `file_path`. `download_to_file_complete_callback`
    /// runs exactly once. A cancelled download completes with
    /// `net::ERR_ABORTED`.
    fn download_to_file(
        &self,
        url: &GURL,
        file_path: &Path,
        response_started_callback: ResponseStartedCallback,
        progress_callback: ProgressCallback,
        download_to_file_complete_callback: DownloadToFileCompleteCallback,
    ) -> Box<dyn FnOnce()>;

    /// Downloads `url` to `file_path`, appending after `initial_offset` bytes
    /// when the server honors the range.
    ///
    /// The default implementation ignores `initial_offset`, delegates to
    /// `download_to_file`, and sets `invalidate_partial_file` on failure.
    ///
    /// # Panics
    ///
    /// Panics if `initial_offset` is negative, as `CHECK_GE` does in C++.
    fn download_to_file_resumable(
        &self,
        url: &GURL,
        file_path: &Path,
        initial_offset: i64,
        response_started_callback: ResponseStartedCallback,
        progress_callback: ProgressCallback,
        complete_callback: DownloadToFileResumableCompleteCallback,
    ) -> Box<dyn FnOnce()> {
        assert!(initial_offset >= 0, "initial_offset must not be negative");
        self.download_to_file(
            url,
            file_path,
            response_started_callback,
            progress_callback,
            Box::new(move |net_error, content_size| {
                complete_callback(ResumableDownloadResult {
                    net_error,
                    content_size: content_size.max(0),
                    invalidate_partial_file: net_error != 0,
                    is_disk_full: false,
                });
            }),
        )
    }
}

/// `NetworkFetcherFactory`. Returns `None` when a fetcher cannot be created.
pub trait NetworkFetcherFactory {
    fn create(&self) -> Option<Box<dyn NetworkFetcher>>;
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;
    use std::rc::Rc;

    use net_base_s2::net_error_list::{ERR_ABORTED, ERR_CONNECTION_RESET, OK};

    use super::*;

    #[derive(Default)]
    struct FakeState {
        last_url: Option<GURL>,
        last_file_path: PathBuf,
        response_started: Option<ResponseStartedCallback>,
        progress: Option<ProgressCallback>,
        complete: Option<DownloadToFileCompleteCallback>,
        cancelled: bool,
    }

    /// A fetcher that records its calls. The cancel closure shares the state,
    /// so it does not borrow the fetcher.
    #[derive(Default)]
    struct FakeNetworkFetcher {
        state: Rc<RefCell<FakeState>>,
    }

    impl FakeNetworkFetcher {
        fn simulate_response_started(&self, response_code: i32, content_length: i64) {
            let callback = self.state.borrow().response_started.clone();
            if let Some(callback) = callback {
                callback(response_code, content_length);
            }
        }

        fn simulate_progress(&self, current: i64) {
            let callback = self.state.borrow().progress.clone();
            if let Some(callback) = callback {
                callback(current);
            }
        }

        fn complete(&self, net_error: i32, content_size: i64) {
            let callback = self.state.borrow_mut().complete.take();
            if let Some(callback) = callback {
                callback(net_error, content_size);
            }
        }
    }

    impl NetworkFetcher for FakeNetworkFetcher {
        fn post_request(
            &self,
            _url: &GURL,
            _post_data: &str,
            _content_type: &str,
            _post_additional_headers: &BTreeMap<String, String>,
            _response_started_callback: ResponseStartedCallback,
            _progress_callback: ProgressCallback,
            _post_request_complete_callback: PostRequestCompleteCallback,
        ) {
            panic!("PostRequest is not expected");
        }

        fn download_to_file(
            &self,
            url: &GURL,
            file_path: &Path,
            response_started_callback: ResponseStartedCallback,
            progress_callback: ProgressCallback,
            download_to_file_complete_callback: DownloadToFileCompleteCallback,
        ) -> Box<dyn FnOnce()> {
            {
                let mut state = self.state.borrow_mut();
                state.last_url = Some(url.clone());
                state.last_file_path = file_path.to_path_buf();
                state.response_started = Some(response_started_callback);
                state.progress = Some(progress_callback);
                state.complete = Some(download_to_file_complete_callback);
            }
            let state = self.state.clone();
            Box::new(move || {
                let complete = {
                    let mut state = state.borrow_mut();
                    state.cancelled = true;
                    state.complete.take()
                };
                if let Some(complete) = complete {
                    complete(ERR_ABORTED, 0);
                }
            })
        }
    }

    type Captured = Rc<Cell<Option<ResumableDownloadResult>>>;

    fn capture() -> (Captured, DownloadToFileResumableCompleteCallback) {
        let slot: Captured = Rc::new(Cell::new(None));
        let writer = slot.clone();
        (slot, Box::new(move |result| writer.set(Some(result))))
    }

    #[test]
    fn download_to_file_resumable_default_delegates() {
        let fetcher = &mut FakeNetworkFetcher::default();
        let url = url_parse_s1::gurl("http://localhost/payload.bin");
        let file_path = Path::new("/tmp/payload.bin");
        let started = Rc::new(RefCell::new(Vec::new()));
        let s = started.clone();
        let progress = Rc::new(RefCell::new(Vec::new()));
        let p = progress.clone();
        let (done, complete) = capture();

        let _cancel = fetcher.download_to_file_resumable(
            &url,
            file_path,
            128,
            Rc::new(move |code, length| s.borrow_mut().push((code, length))),
            Rc::new(move |current| p.borrow_mut().push(current)),
            complete,
        );
        assert_eq!(
            fetcher.state.borrow().last_url.as_ref().map(GURL::spec),
            Some(url.spec())
        );
        assert_eq!(fetcher.state.borrow().last_file_path, file_path);

        fetcher.simulate_response_started(200, 512);
        assert_eq!(*started.borrow(), vec![(200, 512)]);
        fetcher.simulate_progress(256);
        assert_eq!(*progress.borrow(), vec![256]);
        fetcher.complete(OK, 512);
        let result = done.get().expect("download completed");
        assert_eq!(result.net_error, OK);
        assert_eq!(result.content_size, 512);
        assert!(!result.invalidate_partial_file);
        assert!(!result.is_disk_full);
    }

    #[test]
    fn download_to_file_resumable_default_forwards_cancel() {
        let fetcher = &mut FakeNetworkFetcher::default();
        let url = url_parse_s1::gurl("http://localhost/payload.bin");
        let (done, complete) = capture();
        let cancel = fetcher.download_to_file_resumable(
            &url,
            Path::new("/tmp/payload.bin"),
            64,
            Rc::new(|_, _| {}),
            Rc::new(|_| {}),
            complete,
        );
        cancel();
        assert!(fetcher.state.borrow().cancelled);
        let result = done.get().expect("cancel completed");
        assert_eq!(result.net_error, ERR_ABORTED);
        assert_eq!(result.content_size, 0);
        assert!(result.invalidate_partial_file);
        assert!(!result.is_disk_full);
    }

    #[test]
    fn download_to_file_resumable_default_invalidates_and_clamps_on_error() {
        let fetcher = &mut FakeNetworkFetcher::default();
        let url = url_parse_s1::gurl("http://localhost/payload.bin");
        let (done, complete) = capture();
        let _cancel = fetcher.download_to_file_resumable(
            &url,
            Path::new("/tmp/payload.bin"),
            64,
            Rc::new(|_, _| {}),
            Rc::new(|_| {}),
            complete,
        );
        fetcher.complete(ERR_CONNECTION_RESET, -1);
        let result = done.get().expect("download completed");
        assert_eq!(result.net_error, ERR_CONNECTION_RESET);
        assert_eq!(result.content_size, 0);
        assert!(result.invalidate_partial_file);
        assert!(!result.is_disk_full);
    }

    #[test]
    #[should_panic(expected = "initial_offset must not be negative")]
    fn negative_initial_offset_panics() {
        let fetcher = &mut FakeNetworkFetcher::default();
        let url = url_parse_s1::gurl("http://localhost/payload.bin");
        let (_done, complete) = capture();
        let _ = fetcher.download_to_file_resumable(
            &url,
            Path::new("/tmp/payload.bin"),
            -1,
            Rc::new(|_, _| {}),
            Rc::new(|_| {}),
            complete,
        );
    }
}
