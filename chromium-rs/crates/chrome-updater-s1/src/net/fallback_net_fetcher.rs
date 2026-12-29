// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/net/fallback_net_fetcher.h` and
//! `fallback_net_fetcher.cc`.
//!
//! The C++ callbacks hold `this` as an unretained pointer. Here the state that
//! they use is shared through an `Rc`, so each callback keeps it alive. The
//! C++ `DCHECK_CALLED_ON_VALID_SEQUENCE` checks are left out.
//!
//! No `RefCell` borrow is held while a fetcher runs, since a fetcher may run a
//! callback that starts another request on this fetcher.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use components_update_client_s1::cancellation::Cancellation;
use components_update_client_s1::network::{
    DownloadToFileCompleteCallback, NetworkFetcher, PostRequestCompleteCallback, ProgressCallback,
    ResponseStartedCallback,
};
use url_s2::gurl::GURL;

/// The state that the callbacks of a `FallbackNetFetcher` share.
struct Shared {
    impl_fetcher: Box<dyn NetworkFetcher>,
    next: Option<Box<dyn NetworkFetcher>>,
    http_status_code: Cell<i32>,
    cancellation: Rc<Cancellation>,
}

impl Shared {
    /// `ResponseStarted`: records the status code, then runs the caller's
    /// callback.
    fn response_started(
        &self,
        callback: &ResponseStartedCallback,
        http_status_code: i32,
        content_length: i64,
    ) {
        self.http_status_code.set(http_status_code);
        callback(http_status_code, content_length);
    }

    /// `PostRequestDone`: falls back to the next fetcher on an error or a
    /// status other than 200, if there is one.
    #[allow(clippy::too_many_arguments)]
    fn post_request_done(
        &self,
        url: &GURL,
        post_data: &str,
        content_type: &str,
        post_additional_headers: &BTreeMap<String, String>,
        response_started_callback: ResponseStartedCallback,
        progress_callback: ProgressCallback,
        post_request_complete_callback: PostRequestCompleteCallback,
        response_body: Option<String>,
        net_error: i32,
        header_etag: &str,
        header_x_cup_server_proof: &str,
        header_set_cookie: &str,
        xheader_retry_after_sec: i64,
    ) {
        let should_fallback = net_error != 0 || self.http_status_code.get() != 200;
        if should_fallback {
            if let Some(next) = self.next.as_ref() {
                next.post_request(
                    url,
                    post_data,
                    content_type,
                    post_additional_headers,
                    response_started_callback,
                    progress_callback,
                    post_request_complete_callback,
                );
                return;
            }
        }
        post_request_complete_callback(
            response_body,
            net_error,
            header_etag,
            header_x_cup_server_proof,
            header_set_cookie,
            xheader_retry_after_sec,
        );
    }

    /// `DownloadToFileDone`: falls back to the next fetcher on an error or a
    /// status other than 200, unless the download was cancelled.
    #[allow(clippy::too_many_arguments)]
    fn download_to_file_done(
        self: &Rc<Self>,
        url: &GURL,
        file_path: &Path,
        response_started_callback: ResponseStartedCallback,
        progress_callback: ProgressCallback,
        download_to_file_complete_callback: DownloadToFileCompleteCallback,
        net_error: i32,
        content_size: i64,
    ) {
        self.cancellation.clear();
        // A cancelled download is not retried by the next fetcher.
        let should_fallback = (net_error != 0 || self.http_status_code.get() != 200)
            && !self.cancellation.is_cancelled();
        if should_fallback {
            if let Some(next) = self.next.as_ref() {
                let cancel = next.download_to_file(
                    url,
                    file_path,
                    response_started_callback,
                    progress_callback,
                    download_to_file_complete_callback,
                );
                self.cancellation
                    .on_cancel(Some(Box::new(move |_mode| cancel())));
                return;
            }
        }
        download_to_file_complete_callback(net_error, content_size);
    }
}

/// `updater::FallbackNetFetcher`: a network fetcher that tries `impl` first,
/// and then `next` when `impl` fails.
pub struct FallbackNetFetcher {
    shared: Rc<Shared>,
}

impl FallbackNetFetcher {
    /// `FallbackNetFetcher(impl, next)`. `next` may be `None`, and then there
    /// is nothing to fall back to.
    pub fn new(
        impl_fetcher: Box<dyn NetworkFetcher>,
        next: Option<Box<dyn NetworkFetcher>>,
    ) -> Self {
        Self {
            shared: Rc::new(Shared {
                impl_fetcher,
                next,
                http_status_code: Cell::new(200),
                cancellation: Rc::new(Cancellation::new()),
            }),
        }
    }
}

impl NetworkFetcher for FallbackNetFetcher {
    fn post_request(
        &self,
        url: &GURL,
        post_data: &str,
        content_type: &str,
        post_additional_headers: &BTreeMap<String, String>,
        response_started_callback: ResponseStartedCallback,
        progress_callback: ProgressCallback,
        post_request_complete_callback: PostRequestCompleteCallback,
    ) {
        let shared = self.shared.clone();
        let response_started = {
            let shared = shared.clone();
            let callback = response_started_callback.clone();
            Rc::new(move |code: i32, length: i64| shared.response_started(&callback, code, length))
                as ResponseStartedCallback
        };
        // The request is retried with the same arguments, so they are kept.
        let url_copy = url.clone();
        let post_data_copy = post_data.to_string();
        let content_type_copy = content_type.to_string();
        let headers_copy = post_additional_headers.clone();
        let progress_for_done = progress_callback.clone();
        let response_started_for_done = response_started_callback.clone();
        let done_shared = shared.clone();
        let done: PostRequestCompleteCallback = Box::new(
            move |response_body, net_error, etag, proof, set_cookie, retry_after| {
                done_shared.post_request_done(
                    &url_copy,
                    &post_data_copy,
                    &content_type_copy,
                    &headers_copy,
                    response_started_for_done,
                    progress_for_done,
                    post_request_complete_callback,
                    response_body,
                    net_error,
                    etag,
                    proof,
                    set_cookie,
                    retry_after,
                );
            },
        );
        shared.impl_fetcher.post_request(
            url,
            post_data,
            content_type,
            post_additional_headers,
            response_started,
            progress_callback,
            done,
        );
    }

    fn download_to_file(
        &self,
        url: &GURL,
        file_path: &Path,
        response_started_callback: ResponseStartedCallback,
        progress_callback: ProgressCallback,
        download_to_file_complete_callback: DownloadToFileCompleteCallback,
    ) -> Box<dyn FnOnce()> {
        let shared = self.shared.clone();
        let response_started = {
            let shared = shared.clone();
            let callback = response_started_callback.clone();
            Rc::new(move |code: i32, length: i64| shared.response_started(&callback, code, length))
                as ResponseStartedCallback
        };
        let url_copy: GURL = url.clone();
        let path_copy: PathBuf = file_path.to_path_buf();
        let done_shared = shared.clone();
        let progress_for_done = progress_callback.clone();
        let response_started_for_done = response_started_callback.clone();
        let done: DownloadToFileCompleteCallback = Box::new(move |net_error, content_size| {
            done_shared.download_to_file_done(
                &url_copy,
                &path_copy,
                response_started_for_done,
                progress_for_done,
                download_to_file_complete_callback,
                net_error,
                content_size,
            );
        });
        let impl_cancel = shared.impl_fetcher.download_to_file(
            url,
            file_path,
            response_started,
            progress_callback,
            done,
        );
        // The C++ registers the cancel closure of `impl` after the download
        // call returns, which replaces any closure that the call registered.
        shared
            .cancellation
            .on_cancel(Some(Box::new(move |_mode| impl_cancel())));
        let cancellation = shared.cancellation.clone();
        Box::new(move || cancellation.cancel())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    type PostFn = Box<dyn FnOnce(PostRequestCompleteCallback)>;
    type DownloadFn = Box<dyn FnOnce(DownloadToFileCompleteCallback) -> Box<dyn FnOnce()>>;

    /// A fetcher that completes every request at once with success. Unlike
    /// `FakeFetcher`, it can be used more than once.
    struct AlwaysOkFetcher;

    impl NetworkFetcher for AlwaysOkFetcher {
        fn post_request(
            &self,
            _url: &GURL,
            _post_data: &str,
            _content_type: &str,
            _post_additional_headers: &BTreeMap<String, String>,
            _response_started_callback: ResponseStartedCallback,
            _progress_callback: ProgressCallback,
            post_request_complete_callback: PostRequestCompleteCallback,
        ) {
            post_request_complete_callback(None, 0, "", "", "", 0);
        }

        fn download_to_file(
            &self,
            _url: &GURL,
            _file_path: &Path,
            _response_started_callback: ResponseStartedCallback,
            _progress_callback: ProgressCallback,
            download_to_file_complete_callback: DownloadToFileCompleteCallback,
        ) -> Box<dyn FnOnce()> {
            download_to_file_complete_callback(0, 0);
            Box::new(|| {})
        }
    }

    /// `FakeFetcher`: runs the given closures in place of the network.
    struct FakeFetcher {
        post_request: RefCell<Option<PostFn>>,
        download_to_file: RefCell<Option<DownloadFn>>,
    }

    impl NetworkFetcher for FakeFetcher {
        fn post_request(
            &self,
            _url: &GURL,
            _post_data: &str,
            _content_type: &str,
            _post_additional_headers: &BTreeMap<String, String>,
            _response_started_callback: ResponseStartedCallback,
            _progress_callback: ProgressCallback,
            post_request_complete_callback: PostRequestCompleteCallback,
        ) {
            // The closure is taken out first, so that no borrow is held while it runs.
            let post_request = self.post_request.borrow_mut().take();
            if let Some(post_request) = post_request {
                post_request(post_request_complete_callback);
            }
        }

        fn download_to_file(
            &self,
            _url: &GURL,
            _file_path: &Path,
            _response_started_callback: ResponseStartedCallback,
            _progress_callback: ProgressCallback,
            download_to_file_complete_callback: DownloadToFileCompleteCallback,
        ) -> Box<dyn FnOnce()> {
            let download = self.download_to_file.borrow_mut().take();
            match download {
                Some(download) => download(download_to_file_complete_callback),
                None => Box::new(|| {}),
            }
        }
    }

    fn make_fake_fetcher_for_post(
        error_supplier: impl FnOnce() -> i32 + 'static,
    ) -> Box<dyn NetworkFetcher> {
        Box::new(FakeFetcher {
            post_request: RefCell::new(Some(Box::new(
                move |callback: PostRequestCompleteCallback| {
                    callback(None, error_supplier(), "", "", "", 0);
                },
            ))),
            download_to_file: RefCell::new(Some(Box::new(
                |callback: DownloadToFileCompleteCallback| {
                    callback(0, 0);
                    Box::new(|| {})
                },
            ))),
        })
    }

    fn make_fake_fetcher_for_download(
        error_supplier: impl FnOnce() -> i32 + 'static,
    ) -> Box<dyn NetworkFetcher> {
        Box::new(FakeFetcher {
            post_request: RefCell::new(Some(Box::new(|callback: PostRequestCompleteCallback| {
                callback(None, 0, "", "", "", 0);
            }))),
            download_to_file: RefCell::new(Some(Box::new(
                move |callback: DownloadToFileCompleteCallback| {
                    callback(error_supplier(), 0);
                    Box::new(|| {})
                },
            ))),
        })
    }

    fn post_done_callback(called_back: Rc<Cell<bool>>) -> PostRequestCompleteCallback {
        Box::new(move |_body, _error, _etag, _proof, _cookie, _retry| called_back.set(true))
    }

    fn noop_response_started() -> ResponseStartedCallback {
        Rc::new(|_, _| {})
    }

    fn noop_progress() -> ProgressCallback {
        Rc::new(|_| {})
    }

    fn post(fetcher: &FallbackNetFetcher, callback: PostRequestCompleteCallback) {
        fetcher.post_request(
            &GURL::default(),
            "",
            "",
            &BTreeMap::new(),
            noop_response_started(),
            noop_progress(),
            callback,
        );
    }

    fn download(
        fetcher: &FallbackNetFetcher,
        callback: DownloadToFileCompleteCallback,
    ) -> Box<dyn FnOnce()> {
        fetcher.download_to_file(
            &GURL::default(),
            Path::new(""),
            noop_response_started(),
            noop_progress(),
            callback,
        )
    }

    #[test]
    fn no_fallback_on_success_post() {
        let ran1 = Rc::new(Cell::new(false));
        let ran2 = Rc::new(Cell::new(false));
        let called_back = Rc::new(Cell::new(false));
        let (r1, r2) = (ran1.clone(), ran2.clone());
        let fetcher = FallbackNetFetcher::new(
            make_fake_fetcher_for_post(move || {
                r1.set(true);
                0
            }),
            Some(make_fake_fetcher_for_post(move || {
                r2.set(true);
                0
            })),
        );
        post(&fetcher, post_done_callback(called_back.clone()));
        assert!(ran1.get());
        assert!(!ran2.get());
        assert!(called_back.get());
    }

    #[test]
    fn no_fallback_on_success_download() {
        let ran1 = Rc::new(Cell::new(false));
        let ran2 = Rc::new(Cell::new(false));
        let called_back = Rc::new(Cell::new(false));
        let (r1, r2) = (ran1.clone(), ran2.clone());
        let fetcher = FallbackNetFetcher::new(
            make_fake_fetcher_for_download(move || {
                r1.set(true);
                0
            }),
            Some(make_fake_fetcher_for_download(move || {
                r2.set(true);
                0
            })),
        );
        let cb = called_back.clone();
        let _cancel = download(&fetcher, Box::new(move |_error, _size| cb.set(true)));
        assert!(ran1.get());
        assert!(!ran2.get());
        assert!(called_back.get());
    }

    #[test]
    fn fallback_on_failure_post() {
        let ran1 = Rc::new(Cell::new(false));
        let ran2 = Rc::new(Cell::new(false));
        let called_back = Rc::new(Cell::new(false));
        let (r1, r2) = (ran1.clone(), ran2.clone());
        let fetcher = FallbackNetFetcher::new(
            make_fake_fetcher_for_post(move || {
                r1.set(true);
                1
            }),
            Some(make_fake_fetcher_for_post(move || {
                r2.set(true);
                0
            })),
        );
        post(&fetcher, post_done_callback(called_back.clone()));
        assert!(ran1.get());
        assert!(ran2.get());
        assert!(called_back.get());
    }

    #[test]
    fn fallback_on_failure_download() {
        let ran1 = Rc::new(Cell::new(false));
        let ran2 = Rc::new(Cell::new(false));
        let called_back = Rc::new(Cell::new(false));
        let (r1, r2) = (ran1.clone(), ran2.clone());
        let fetcher = FallbackNetFetcher::new(
            make_fake_fetcher_for_download(move || {
                r1.set(true);
                1
            }),
            Some(make_fake_fetcher_for_download(move || {
                r2.set(true);
                0
            })),
        );
        let cb = called_back.clone();
        let _cancel = download(&fetcher, Box::new(move |_error, _size| cb.set(true)));
        assert!(ran1.get());
        assert!(ran2.get());
        assert!(called_back.get());
    }

    /// A cancelled download is not retried by the next fetcher.
    #[test]
    fn no_fallback_on_cancel_download() {
        let ran2 = Rc::new(Cell::new(false));
        // The first fetcher completes with an error only when it is cancelled.
        let first = Box::new(FakeFetcher {
            post_request: RefCell::new(Some(Box::new(|_callback: PostRequestCompleteCallback| {
                panic!("the post request must not run");
            }))),
            download_to_file: RefCell::new(Some(Box::new(
                |callback: DownloadToFileCompleteCallback| Box::new(move || callback(-3, 0)),
            ))),
        });
        let r2 = ran2.clone();
        let fetcher = FallbackNetFetcher::new(
            first,
            Some(make_fake_fetcher_for_download(move || {
                r2.set(true);
                0
            })),
        );
        let called_back = Rc::new(Cell::new(false));
        let cb = called_back.clone();
        let cancel = download(
            &fetcher,
            Box::new(move |error, _size| {
                assert_eq!(-3, error);
                cb.set(true);
            }),
        );
        cancel();
        assert!(!ran2.get());
        assert!(called_back.get());
    }

    #[test]
    fn no_crash_on_nullptr_post() {
        let ran1 = Rc::new(Cell::new(false));
        let called_back = Rc::new(Cell::new(false));
        let r1 = ran1.clone();
        let fetcher = FallbackNetFetcher::new(
            make_fake_fetcher_for_post(move || {
                r1.set(true);
                1
            }),
            None,
        );
        post(&fetcher, post_done_callback(called_back.clone()));
        assert!(ran1.get());
        assert!(called_back.get());
    }

    #[test]
    fn no_crash_on_nullptr_download() {
        let ran1 = Rc::new(Cell::new(false));
        let called_back = Rc::new(Cell::new(false));
        let r1 = ran1.clone();
        let fetcher = FallbackNetFetcher::new(
            make_fake_fetcher_for_download(move || {
                r1.set(true);
                1
            }),
            None,
        );
        let cb = called_back.clone();
        let _cancel = download(&fetcher, Box::new(move |_error, _size| cb.set(true)));
        assert!(ran1.get());
        assert!(called_back.get());
    }

    /// The fetchers complete synchronously, and the caller's callback starts a
    /// second request on the same fallback fetcher. No borrow may be held
    /// while the fetchers run, so this must not panic.
    #[test]
    fn callback_may_start_another_request() {
        let fetcher = Rc::new(FallbackNetFetcher::new(
            Box::new(AlwaysOkFetcher),
            Some(Box::new(AlwaysOkFetcher)),
        ));
        let second_done = Rc::new(Cell::new(false));
        let inner = fetcher.clone();
        let second = second_done.clone();
        let first_done = Rc::new(Cell::new(false));
        let first = first_done.clone();
        post(
            &fetcher,
            Box::new(move |_body, _error, _etag, _proof, _cookie, _retry| {
                first.set(true);
                let second = second.clone();
                post(
                    &inner,
                    Box::new(move |_body, _error, _etag, _proof, _cookie, _retry| {
                        second.set(true);
                    }),
                );
            }),
        );
        assert!(first_done.get());
        assert!(second_done.get());
    }
}
