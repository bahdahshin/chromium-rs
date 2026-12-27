// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/crx_downloader.h` and `crx_downloader.cc`.
//!
//! `CrxDownloader` is a chain of downloaders, where each one that fails hands
//! the download to its successor. The C++ class is abstract: the attempts are
//! made by the subclasses in `url_fetcher_downloader`, `background_downloader`
//! and `delivery_optimization` (in other slices). Here the attempt is the
//! trait [`CrxDownloaderBackend`], which the caller supplies.
//!
//! The downloader is shared with `Rc`, and the posted tasks hold `Rc`s. The
//! cancellation callback that `start_download` returns holds an `Rc` as well.
//!
//! The C++ runs the hash check on the thread pool and then posts the reply to
//! the main sequence. Here both steps run as tasks on the main [`TaskQueue`]:
//! the check runs first, and its reply is posted after it.

use std::cell::RefCell;
use std::fmt;
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use components_update_client_s1::cancellation::{CancelCallback, CancelMode};
use components_update_client_s1::update_client_errors::CrxDownloaderError;
use components_zucchini_s2::utils::{delete_file_and_empty_parent_directory, verify_file_hash256};
use crypto_s1::primitives::Primitives;
use url_s2::gurl::GURL;

/// `CrxDownloader::DownloadMetrics`: what one attempt did.
#[derive(Clone, Debug)]
pub struct DownloadMetrics {
    pub url: GURL,
    pub downloader: Downloader,
    /// Zero for success.
    pub error: i32,
    pub extra_code1: i32,
    /// `-1` means that the byte count is unknown.
    pub downloaded_bytes: i64,
    pub total_bytes: i64,
    pub download_time_ms: u64,
}

impl Default for DownloadMetrics {
    fn default() -> Self {
        Self {
            url: GURL::default(),
            downloader: Downloader::None,
            error: 0,
            extra_code1: 0,
            downloaded_bytes: -1,
            total_bytes: -1,
            download_time_ms: 0,
        }
    }
}

/// `DownloadMetrics::Downloader`. The values are persisted to logs, so they are
/// not renumbered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Downloader {
    None = 0,
    UrlFetcher = 1,
    Bits = 2,
    BackgroundMac = 3,
    DeliveryOptimization = 4,
}

impl Downloader {
    /// The value of the enum, as the metrics record it.
    pub fn value(self) -> i64 {
        i64::from(self as u8)
    }
}

impl fmt::Display for Downloader {
    /// `operator<<` for `Downloader`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Downloader::None => f.write_str("none"),
            Downloader::UrlFetcher => f.write_str("direct"),
            Downloader::Bits => f.write_str("bits"),
            Downloader::BackgroundMac => f.write_str("nsurlsession_background"),
            Downloader::DeliveryOptimization => f.write_str("delivery_optimization"),
        }
    }
}

impl fmt::Display for DownloadMetrics {
    /// `operator<<` for `DownloadMetrics`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "DownloadMetrics{{url={}, downloader={}, error={}, extra_code1={}, downloaded_bytes={}, total_bytes={}, download_time_ms={}}}",
            String::from_utf8_lossy(self.url.spec()),
            self.downloader,
            self.error,
            self.extra_code1,
            self.downloaded_bytes,
            self.total_bytes,
            self.download_time_ms
        )
    }
}

/// `CrxDownloader::Result`: the outcome of the download.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Result {
    /// Zero for success.
    pub error: i32,
    pub extra_code1: i32,
    /// The path of the downloaded file, if the download succeeded.
    pub response: PathBuf,
}

/// `CrxDownloader::DownloadCallback`: runs once, on the main queue.
pub type DownloadCallback = Box<dyn FnOnce(&Result)>;

/// `CrxDownloader::ProgressCallback`: may run several times.
pub type ProgressCallback = Rc<dyn Fn(i64, i64)>;

/// The attempts of one downloader: what `DoStartDownload` does in the C++
/// subclasses.
pub trait CrxDownloaderBackend {
    /// `DoStartDownload(url)`. Starts one attempt, and returns the callback that
    /// cancels it. The attempt reports its outcome to `downloader` with
    /// [`CrxDownloader::on_download_complete`]. It may do so before it returns.
    fn do_start_download(&self, downloader: &Rc<CrxDownloader>, url: &GURL) -> CancelCallback;
}

/// The state that the C++ class keeps in its members.
struct State {
    urls: Vec<GURL>,
    /// The position of the current URL. When it is not below the length, the
    /// list has no URL left.
    current_url: usize,
    /// The SHA-256 hash of the payload, in hexadecimal.
    expected_hash: String,
    /// The expected size, or `-1` if it is unknown.
    expected_size: i64,
    download_callback: Option<DownloadCallback>,
    progress_callback: Option<ProgressCallback>,
    download_metrics: Vec<DownloadMetrics>,
    /// True once the cancellation callback returned by `start_download` has run.
    is_cancelled: bool,
    /// True while an attempt is in progress, from `do_start_download` until
    /// `on_download_complete`.
    is_attempt_in_progress: bool,
    /// Cancels the attempt in progress, or the successor's download.
    cancel_attempt_callback: Option<CancelCallback>,
}

/// `CrxDownloader`.
pub struct CrxDownloader {
    backend: Box<dyn CrxDownloaderBackend>,
    successor: Option<Rc<CrxDownloader>>,
    main_task_runner: Rc<TaskQueue>,
    primitives: Rc<dyn Primitives>,
    state: RefCell<State>,
}

impl CrxDownloader {
    /// `CrxDownloader(successor)`. The C++ takes the current sequence as the
    /// main task runner. Here it is given.
    pub fn new(
        successor: Option<Rc<CrxDownloader>>,
        backend: Box<dyn CrxDownloaderBackend>,
        main_task_runner: Rc<TaskQueue>,
        primitives: Rc<dyn Primitives>,
    ) -> Rc<CrxDownloader> {
        Rc::new(CrxDownloader {
            backend,
            successor,
            main_task_runner,
            primitives,
            state: RefCell::new(State {
                urls: Vec::new(),
                current_url: 0,
                expected_hash: String::new(),
                expected_size: -1,
                download_callback: None,
                progress_callback: None,
                download_metrics: Vec::new(),
                is_cancelled: false,
                is_attempt_in_progress: false,
                cancel_attempt_callback: None,
            }),
        })
    }

    /// `url()`: the URL that is being downloaded from, or an empty URL.
    pub fn url(&self) -> GURL {
        let state = self.state.borrow();
        state
            .urls
            .get(state.current_url)
            .cloned()
            .unwrap_or_default()
    }

    /// `download_metrics()`: the metrics of this downloader, then those of its
    /// successors.
    pub fn download_metrics(&self) -> Vec<DownloadMetrics> {
        let mut metrics = self.state.borrow().download_metrics.clone();
        if let Some(successor) = &self.successor {
            metrics.extend(successor.download_metrics());
        }
        metrics
    }

    /// `StartDownloadFromUrl(url, ...)`.
    pub fn start_download_from_url(
        self: &Rc<Self>,
        url: &GURL,
        expected_hash: &str,
        progress_callback: Option<ProgressCallback>,
        download_callback: DownloadCallback,
        expected_size: i64,
    ) -> CancelCallback {
        self.start_download(
            std::slice::from_ref(url),
            expected_hash,
            progress_callback,
            download_callback,
            expected_size,
        )
    }

    /// `StartDownload(urls, ...)`. One instance handles one download. The
    /// callback is posted when the download ends, or right away if the
    /// arguments are not valid. The returned callback cancels the download.
    pub fn start_download(
        self: &Rc<Self>,
        urls: &[GURL],
        expected_hash: &str,
        progress_callback: Option<ProgressCallback>,
        download_callback: DownloadCallback,
        expected_size: i64,
    ) -> CancelCallback {
        let error = if urls.is_empty() {
            CrxDownloaderError::NoUrl
        } else if expected_hash.is_empty() {
            CrxDownloaderError::NoHash
        } else {
            CrxDownloaderError::None
        };
        if error != CrxDownloaderError::None {
            let result = Result {
                error: error as i32,
                ..Result::default()
            };
            let _ = self
                .main_task_runner
                .post(move || download_callback(&result));
            return Box::new(|_: CancelMode| {});
        }

        let first_url = urls.first().cloned().unwrap_or_default();
        {
            let mut state = self.state.borrow_mut();
            state.urls = urls.to_vec();
            state.expected_hash = expected_hash.to_owned();
            state.expected_size = if expected_size > 0 { expected_size } else { -1 };
            state.current_url = 0;
            state.download_callback = Some(download_callback);
            state.progress_callback = progress_callback;
        }

        self.start_attempt(&first_url);
        // The returned callback keeps the downloader alive while the caller
        // holds it. The downloader does not keep this callback, so there is no
        // cycle.
        let this = Rc::clone(self);
        Box::new(move |mode: CancelMode| this.cancel_download(mode))
    }

    /// `StartAttempt(url)`: runs the backend for `url`, and keeps the callback
    /// that cancels the attempt, unless the attempt completed during the call.
    fn start_attempt(self: &Rc<Self>, url: &GURL) {
        self.state.borrow_mut().is_attempt_in_progress = true;
        let cancel_attempt_callback = self.backend.do_start_download(self, url);
        let stale = {
            let mut state = self.state.borrow_mut();
            if state.is_attempt_in_progress {
                state
                    .cancel_attempt_callback
                    .replace(cancel_attempt_callback)
            } else {
                // The callback would never run: drop it outside the borrow.
                Some(cancel_attempt_callback)
            }
        };
        drop(stale);
    }

    /// `CancelDownload(mode)`: the callback returned by `start_download`. The
    /// second call does nothing. The attempt in progress is cancelled with
    /// `mode`.
    fn cancel_download(&self, mode: CancelMode) {
        let cancel = {
            let mut state = self.state.borrow_mut();
            if state.is_cancelled {
                return;
            }
            state.is_cancelled = true;
            state.cancel_attempt_callback.take()
        };
        // The callback runs without a borrow: it may call back into this object.
        if let Some(cancel) = cancel {
            cancel(mode);
        }
    }

    /// `FinishDownload(result)`: posts the download callback with `result`.
    fn finish_download(&self, result: Result) {
        let callback = self.state.borrow_mut().download_callback.take();
        if let Some(callback) = callback {
            let _ = self.main_task_runner.post(move || callback(&result));
        }
    }

    /// `OnDownloadComplete(is_handled, result, download_metrics)`: called by the
    /// backend when an attempt ends. `is_handled` means that the server failed
    /// or rate-limited the request (5xx or 429), so the URL is not tried again.
    ///
    /// # Panics
    ///
    /// If `result` is a success and `download_metrics` is not, or the success
    /// is not handled (CHECK).
    pub fn on_download_complete(
        self: &Rc<Self>,
        is_handled: bool,
        result: Result,
        download_metrics: DownloadMetrics,
    ) {
        // The attempt is over: a later cancellation must not run its callback.
        let old_cancel = {
            let mut state = self.state.borrow_mut();
            state.is_attempt_in_progress = false;
            state.cancel_attempt_callback.take()
        };
        drop(old_cancel);

        if result.error != 0 {
            let this = Rc::clone(self);
            let _ = self.main_task_runner.post(move || {
                this.handle_download_error(is_handled, result, download_metrics);
            });
            return;
        }

        assert_eq!(0, download_metrics.error, "a success has no error");
        assert!(is_handled, "a success is always handled");

        let path = result.response.clone();
        let expected_hash = self.state.borrow().expected_hash.clone();
        let this = Rc::clone(self);
        let queue = Rc::clone(&self.main_task_runner);
        let _ = self.main_task_runner.post(move || {
            // The hash check, which the C++ runs on the thread pool.
            let error = if verify_file_hash256(this.primitives.as_ref(), &path, &expected_hash) {
                CrxDownloaderError::None
            } else {
                // The input file is deleted in case of errors.
                delete_file_and_empty_parent_directory(&path);
                CrxDownloaderError::BadHash
            };
            // The reply, which the C++ posts to the main sequence.
            let _ = queue.post(move || {
                this.on_verify_reply(result, download_metrics, error);
            });
        });
    }

    /// The reply of the hash check. A verified file is reported. A failed one
    /// retries the download from another URL, or the next downloader.
    fn on_verify_reply(
        self: &Rc<Self>,
        mut result: Result,
        mut download_metrics: DownloadMetrics,
        error: CrxDownloaderError,
    ) {
        if error == CrxDownloaderError::None {
            // This includes a cancelled download whose downloader could not
            // interrupt the transfer: the verified file is reported, which keeps
            // it available to downloaders that cache it, such as the macOS
            // background downloader.
            self.state
                .borrow_mut()
                .download_metrics
                .push(download_metrics);
            self.finish_download(result);
            return;
        }
        result.response.clear();
        result.error = error as i32;
        download_metrics.error = result.error;
        let this = Rc::clone(self);
        let _ = self.main_task_runner.post(move || {
            this.handle_download_error(true, result, download_metrics);
        });
    }

    /// `OnDownloadProgress(downloaded, total)`: calls the progress callback, if
    /// there is one.
    pub fn on_download_progress(&self, downloaded_bytes: i64, total_bytes: i64) {
        let callback = self.state.borrow().progress_callback.clone();
        if let Some(callback) = callback {
            callback(downloaded_bytes, total_bytes);
        }
    }

    /// `expected_hash()`: a copy of the hash.
    pub fn expected_hash(&self) -> String {
        self.state.borrow().expected_hash.clone()
    }

    /// `expected_size()`: the expected size, or `-1` if it is unknown.
    pub fn expected_size(&self) -> i64 {
        self.state.borrow().expected_size
    }

    /// `main_task_runner()`.
    pub fn main_task_runner(&self) -> Rc<TaskQueue> {
        Rc::clone(&self.main_task_runner)
    }

    /// `HandleDownloadError(is_handled, result, download_metrics)`: records the
    /// failed attempt, and then tries the next URL, the successor, or ends the
    /// download.
    ///
    /// # Panics
    ///
    /// If the result is not an error, or carries a file, or the metrics have no
    /// error (CHECK).
    fn handle_download_error(
        self: &Rc<Self>,
        is_handled: bool,
        result: Result,
        download_metrics: DownloadMetrics,
    ) {
        assert_ne!(0, result.error, "an error is expected");
        assert!(
            result.response.as_os_str().is_empty(),
            "an error has no file"
        );
        assert_ne!(0, download_metrics.error, "the metrics have the error");

        self.state
            .borrow_mut()
            .download_metrics
            .push(download_metrics);

        // Prevent the downloader from attempting other URLs or falling back to
        // other downloader types (like BITS) once a cancellation is triggered.
        if result.error == CrxDownloaderError::Cancelled as i32 {
            self.finish_download(result);
            return;
        }

        // The downloader may ignore the cancellation and fail later with
        // another error. Don't start a new transfer in that case.
        if self.state.borrow().is_cancelled {
            // The metrics keep the actual error and extra code of the transfer.
            self.finish_download(Result {
                error: CrxDownloaderError::Cancelled as i32,
                ..Result::default()
            });
            return;
        }

        // Try the next URL. If the server failed or rate-limited the URL, it is
        // removed from the list, so that it is never tried again down the chain.
        let next_url = {
            let mut state = self.state.borrow_mut();
            if is_handled {
                if state.current_url < state.urls.len() {
                    let current = state.current_url;
                    state.urls.remove(current);
                }
            } else {
                state.current_url += 1;
            }
            state.urls.get(state.current_url).cloned()
        };
        if let Some(next_url) = next_url {
            self.start_attempt(&next_url);
            return;
        }

        // Try downloading using the next downloader.
        if let Some(successor) = self.successor.clone() {
            let handover = {
                let mut state = self.state.borrow_mut();
                if state.urls.is_empty() {
                    None
                } else {
                    Some((
                        state.urls.clone(),
                        state.expected_hash.clone(),
                        state.progress_callback.clone(),
                        state.download_callback.take(),
                        state.expected_size,
                    ))
                }
            };
            if let Some((urls, expected_hash, progress, callback, expected_size)) = handover {
                let Some(callback) = callback else {
                    return;
                };
                let cancel = successor.start_download(
                    &urls,
                    &expected_hash,
                    progress,
                    callback,
                    expected_size,
                );
                let stale = self
                    .state
                    .borrow_mut()
                    .cancel_attempt_callback
                    .replace(cancel);
                drop(stale);
                return;
            }
        }

        // The download ends here, since there is no URL or downloader left.
        self.finish_download(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crypto_s1::reference::ReferencePrimitives;
    use std::cell::Cell;
    use std::rc::Weak;

    /// `net::ERR_FAILED`.
    const ERR_FAILED: i32 = -2;
    /// `net::ERR_ABORTED`.
    const ERR_ABORTED: i32 = -3;
    /// `net::ERR_FILE_NOT_FOUND`.
    const ERR_FILE_NOT_FOUND: i32 = -6;

    fn url(name: &str) -> GURL {
        url_parse_s1::gurl(&format!("http://localhost/download/{name}"))
    }

    /// `ControlledDownloader`: an attempt completes only when the test says so.
    /// Attempts are numbered from 0. Running the cancellation callback of an
    /// attempt records its number. If `completes_on_cancel`, the attempt then
    /// completes with CANCELLED, as UrlFetcherDownloader does. Otherwise the
    /// transfer goes on, as BITS does.
    #[derive(Default)]
    struct Controlled {
        completes_on_cancel: bool,
        num_attempts: Cell<usize>,
        last_expected_size: Cell<Option<i64>>,
        cancelled_attempts: RefCell<Vec<(usize, CancelMode)>>,
        downloader: RefCell<Weak<CrxDownloader>>,
    }

    impl Controlled {
        fn cancel_attempt(&self, attempt: usize, mode: CancelMode) {
            self.cancelled_attempts.borrow_mut().push((attempt, mode));
            if !self.completes_on_cancel {
                return;
            }
            let downloader = self.downloader.borrow().upgrade();
            if let Some(downloader) = downloader {
                let error = CrxDownloaderError::Cancelled as i32;
                let metrics = DownloadMetrics {
                    url: downloader.url(),
                    error,
                    ..DownloadMetrics::default()
                };
                downloader.on_download_complete(
                    true,
                    Result {
                        error,
                        ..Result::default()
                    },
                    metrics,
                );
            }
        }
    }

    struct ControlledBackend(Rc<Controlled>);

    impl CrxDownloaderBackend for ControlledBackend {
        fn do_start_download(&self, downloader: &Rc<CrxDownloader>, _url: &GURL) -> CancelCallback {
            let attempt = self.0.num_attempts.get();
            self.0.num_attempts.set(attempt + 1);
            self.0
                .last_expected_size
                .set(Some(downloader.expected_size()));
            *self.0.downloader.borrow_mut() = Rc::downgrade(downloader);
            let state = Rc::clone(&self.0);
            Box::new(move |mode: CancelMode| state.cancel_attempt(attempt, mode))
        }
    }

    /// `FailingSuccessorDownloader`: fails at once. It counts the attempts,
    /// so that a test can check that it was never started.
    struct FailingBackend(Rc<Cell<usize>>);

    impl CrxDownloaderBackend for FailingBackend {
        fn do_start_download(&self, downloader: &Rc<CrxDownloader>, url: &GURL) -> CancelCallback {
            self.0.set(self.0.get() + 1);
            let error = CrxDownloaderError::GenericError as i32;
            let metrics = DownloadMetrics {
                url: url.clone(),
                error,
                ..DownloadMetrics::default()
            };
            downloader.on_download_complete(
                true,
                Result {
                    error,
                    ..Result::default()
                },
                metrics,
            );
            Box::new(|_: CancelMode| {})
        }
    }

    /// The main queue, the primitives, and the helpers of the tests.
    struct Env {
        queue: Rc<TaskQueue>,
        primitives: Rc<dyn Primitives>,
    }

    impl Env {
        fn new() -> Self {
            Self {
                queue: Rc::new(TaskQueue::default()),
                primitives: Rc::new(ReferencePrimitives),
            }
        }

        fn controlled(
            &self,
            successor: Option<Rc<CrxDownloader>>,
            completes_on_cancel: bool,
        ) -> (Rc<CrxDownloader>, Rc<Controlled>) {
            let state = Rc::new(Controlled {
                completes_on_cancel,
                ..Controlled::default()
            });
            let downloader = CrxDownloader::new(
                successor,
                Box::new(ControlledBackend(Rc::clone(&state))),
                Rc::clone(&self.queue),
                Rc::clone(&self.primitives),
            );
            (downloader, state)
        }

        fn failing(&self) -> (Rc<CrxDownloader>, Rc<Cell<usize>>) {
            let attempts = Rc::new(Cell::new(0));
            let downloader = CrxDownloader::new(
                None,
                Box::new(FailingBackend(Rc::clone(&attempts))),
                Rc::clone(&self.queue),
                Rc::clone(&self.primitives),
            );
            (downloader, attempts)
        }

        /// Runs the posted tasks, as `RunLoop::Run` does until the queue is idle.
        fn wait(&self) {
            self.queue.run_until_idle();
        }
    }

    /// `DownloadRecorder`: records how a download completes.
    #[derive(Default)]
    struct Recorder {
        completions: Rc<Cell<usize>>,
        result: Rc<RefCell<Option<Result>>>,
    }

    impl Recorder {
        fn callback(&self) -> DownloadCallback {
            let completions = Rc::clone(&self.completions);
            let result = Rc::clone(&self.result);
            Box::new(move |download: &Result| {
                completions.set(completions.get() + 1);
                *result.borrow_mut() = Some(download.clone());
            })
        }

        fn result(&self) -> Result {
            self.result.borrow().clone().unwrap_or_default()
        }
    }

    /// `FailAttempt(error)`: fails the attempt in progress, so that the
    /// download may go on with the next URL or the successor.
    fn fail_attempt(downloader: &Rc<CrxDownloader>, error: i32) {
        downloader.on_download_complete(
            false,
            Result {
                error,
                ..Result::default()
            },
            DownloadMetrics {
                url: downloader.url(),
                error,
                ..DownloadMetrics::default()
            },
        );
    }

    fn no_progress() -> Option<ProgressCallback> {
        Some(Rc::new(|_: i64, _: i64| {}))
    }

    // `CrxDownloaderTest.NoUrl`. The C++ fixture uses UrlFetcherDownloader, but
    // the check is in the base class, which this test uses.
    #[test]
    fn no_url() {
        let env = Env::new();
        let (downloader, _) = env.controlled(None, false);
        let recorder = Recorder::default();
        let progress_calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&progress_calls);
        let progress: ProgressCallback = Rc::new(move |_, _| counter.set(counter.get() + 1));
        let _cancel =
            downloader.start_download(&[], "abcd", Some(progress), recorder.callback(), -1);
        env.wait();

        assert_eq!(1, recorder.completions.get());
        assert_eq!(CrxDownloaderError::NoUrl as i32, recorder.result().error);
        assert_eq!(0, recorder.result().extra_code1);
        assert!(recorder.result().response.as_os_str().is_empty());
        assert_eq!(0, progress_calls.get());
    }

    // `CrxDownloaderTest.NoHash`.
    #[test]
    fn no_hash() {
        let env = Env::new();
        let (downloader, _) = env.controlled(None, false);
        let recorder = Recorder::default();
        let _cancel = downloader.start_download(
            &[url("somefile")],
            "",
            no_progress(),
            recorder.callback(),
            -1,
        );
        env.wait();

        assert_eq!(1, recorder.completions.get());
        assert_eq!(CrxDownloaderError::NoHash as i32, recorder.result().error);
        assert_eq!(0, recorder.result().extra_code1);
        assert!(recorder.result().response.as_os_str().is_empty());
    }

    // `CrxDownloaderTest.CancelInterruptsUrlRetry`.
    #[test]
    fn cancel_interrupts_url_retry() {
        let env = Env::new();
        let (successor, successor_attempts) = env.failing();
        let (downloader, state) = env.controlled(Some(successor), true);
        let recorder = Recorder::default();
        let cancel = downloader.start_download(
            &[url("first.crx"), url("second.crx")],
            "hash",
            no_progress(),
            recorder.callback(),
            -1,
        );
        assert_eq!(1, state.num_attempts.get());

        fail_attempt(&downloader, ERR_FILE_NOT_FOUND);
        env.wait();
        assert_eq!(2, state.num_attempts.get());

        cancel(CancelMode::DeletePartialDownload);
        env.wait();

        assert_eq!(
            vec![(1, CancelMode::DeletePartialDownload)],
            *state.cancelled_attempts.borrow()
        );
        assert_eq!(1, recorder.completions.get());
        assert_eq!(
            CrxDownloaderError::Cancelled as i32,
            recorder.result().error
        );
        assert!(recorder.result().response.as_os_str().is_empty());
        assert_eq!(0, successor_attempts.get());

        let metrics = downloader.download_metrics();
        assert_eq!(2, metrics.len());
        assert_eq!(ERR_FILE_NOT_FOUND, metrics[0].error);
        assert_eq!(CrxDownloaderError::Cancelled as i32, metrics[1].error);
    }

    // `CrxDownloaderTest.CancelInterruptsSuccessor`.
    #[test]
    fn cancel_interrupts_successor() {
        let env = Env::new();
        let (successor, successor_state) = env.controlled(None, true);
        let (downloader, downloader_state) = env.controlled(Some(successor), true);
        let recorder = Recorder::default();
        let cancel = downloader.start_download_from_url(
            &url("jebgalgnebhfojomionfpkfelancnnkf.crx"),
            "hash",
            no_progress(),
            recorder.callback(),
            -1,
        );

        fail_attempt(&downloader, ERR_FILE_NOT_FOUND);
        env.wait();
        assert_eq!(1, successor_state.num_attempts.get());

        cancel(CancelMode::KeepPartialDownload);
        env.wait();

        assert!(downloader_state.cancelled_attempts.borrow().is_empty());
        assert_eq!(
            vec![(0, CancelMode::KeepPartialDownload)],
            *successor_state.cancelled_attempts.borrow()
        );
        assert_eq!(1, recorder.completions.get());
        assert_eq!(
            CrxDownloaderError::Cancelled as i32,
            recorder.result().error
        );
        assert!(recorder.result().response.as_os_str().is_empty());

        let metrics = downloader.download_metrics();
        assert_eq!(2, metrics.len());
        assert_eq!(ERR_FILE_NOT_FOUND, metrics[0].error);
        assert_eq!(CrxDownloaderError::Cancelled as i32, metrics[1].error);
    }

    // `CrxDownloaderTest.CancelPreventsRetryAfterUninterruptibleFailure`.
    #[test]
    fn cancel_prevents_retry_after_uninterruptible_failure() {
        let env = Env::new();
        let (successor, successor_attempts) = env.failing();
        let (downloader, state) = env.controlled(Some(successor), false);
        let recorder = Recorder::default();
        let cancel = downloader.start_download(
            &[url("first.crx"), url("second.crx")],
            "hash",
            no_progress(),
            recorder.callback(),
            -1,
        );

        cancel(CancelMode::KeepPartialDownload);
        assert_eq!(
            vec![(0, CancelMode::KeepPartialDownload)],
            *state.cancelled_attempts.borrow()
        );

        fail_attempt(&downloader, ERR_ABORTED);
        env.wait();

        assert_eq!(1, state.num_attempts.get());
        assert_eq!(1, recorder.completions.get());
        assert_eq!(
            CrxDownloaderError::Cancelled as i32,
            recorder.result().error
        );
        assert_eq!(0, recorder.result().extra_code1);
        assert!(recorder.result().response.as_os_str().is_empty());
        assert_eq!(0, successor_attempts.get());

        // The metrics report the actual outcome of the transfer.
        let metrics = downloader.download_metrics();
        assert_eq!(1, metrics.len());
        assert_eq!(ERR_ABORTED, metrics[0].error);
    }

    // `CrxDownloaderTest.CancelAfterFailureDoesNotCancelCompletedAttempt`.
    #[test]
    fn cancel_after_failure_does_not_cancel_completed_attempt() {
        let env = Env::new();
        let (successor, successor_attempts) = env.failing();
        let (downloader, state) = env.controlled(Some(successor), true);
        let recorder = Recorder::default();
        let cancel = downloader.start_download(
            &[url("first.crx"), url("second.crx")],
            "hash",
            no_progress(),
            recorder.callback(),
            -1,
        );

        // The failure is handled by a posted task, which runs after the
        // cancellation.
        fail_attempt(&downloader, ERR_FILE_NOT_FOUND);
        cancel(CancelMode::DeletePartialDownload);
        env.wait();

        assert!(state.cancelled_attempts.borrow().is_empty());
        assert_eq!(1, state.num_attempts.get());
        assert_eq!(0, successor_attempts.get());
        assert_eq!(1, recorder.completions.get());
        assert_eq!(
            CrxDownloaderError::Cancelled as i32,
            recorder.result().error
        );
        assert!(recorder.result().response.as_os_str().is_empty());

        let metrics = downloader.download_metrics();
        assert_eq!(1, metrics.len());
        assert_eq!(ERR_FILE_NOT_FOUND, metrics[0].error);
    }

    // `CrxDownloaderTest.CancelUninterruptibleSuccessorPreventsFallback`.
    #[test]
    fn cancel_uninterruptible_successor_prevents_fallback() {
        let env = Env::new();
        let (successor_of_successor, successor_of_successor_attempts) = env.failing();
        let (successor, successor_state) = env.controlled(Some(successor_of_successor), false);
        let (downloader, downloader_state) = env.controlled(Some(successor.clone()), true);
        let recorder = Recorder::default();
        let cancel = downloader.start_download(
            &[url("first.crx"), url("second.crx")],
            "hash",
            no_progress(),
            recorder.callback(),
            -1,
        );

        // Both URLs fail in the first downloader, which falls back to the
        // successor.
        fail_attempt(&downloader, ERR_FILE_NOT_FOUND);
        env.wait();
        assert_eq!(2, downloader_state.num_attempts.get());
        fail_attempt(&downloader, ERR_FILE_NOT_FOUND);
        env.wait();
        assert_eq!(1, successor_state.num_attempts.get());

        cancel(CancelMode::DeletePartialDownload);
        assert_eq!(
            vec![(0, CancelMode::DeletePartialDownload)],
            *successor_state.cancelled_attempts.borrow()
        );

        fail_attempt(&successor, ERR_ABORTED);
        env.wait();

        assert!(downloader_state.cancelled_attempts.borrow().is_empty());
        assert_eq!(1, successor_state.num_attempts.get());
        assert_eq!(0, successor_of_successor_attempts.get());
        assert_eq!(1, recorder.completions.get());
        assert_eq!(
            CrxDownloaderError::Cancelled as i32,
            recorder.result().error
        );
        assert!(recorder.result().response.as_os_str().is_empty());

        let metrics = downloader.download_metrics();
        assert_eq!(3, metrics.len());
        assert_eq!(ERR_FILE_NOT_FOUND, metrics[0].error);
        assert_eq!(ERR_FILE_NOT_FOUND, metrics[1].error);
        assert_eq!(ERR_ABORTED, metrics[2].error);
    }

    // `CrxDownloaderTest.ForwardsExpectedSizeToSuccessor`.
    #[test]
    fn forwards_expected_size_to_successor() {
        let env = Env::new();
        let (successor, successor_state) = env.controlled(None, false);
        let (downloader, downloader_state) = env.controlled(Some(successor.clone()), false);
        let recorder = Recorder::default();
        let _cancel = downloader.start_download(
            &[url("first.crx")],
            "hash",
            no_progress(),
            recorder.callback(),
            123_456,
        );
        assert_eq!(Some(123_456), downloader_state.last_expected_size.get());

        fail_attempt(&downloader, ERR_FAILED);
        env.wait();

        assert_eq!(Some(123_456), successor_state.last_expected_size.get());
        fail_attempt(&successor, ERR_FAILED);
        env.wait();
        assert_eq!(1, recorder.completions.get());
        assert_eq!(ERR_FAILED, recorder.result().error);
    }

    // `CrxDownloaderTest.NormalizesNonPositiveExpectedSize`.
    #[test]
    fn normalizes_non_positive_expected_size() {
        for input in [0, -5] {
            let env = Env::new();
            let (downloader, state) = env.controlled(None, false);
            let recorder = Recorder::default();
            let _cancel = downloader.start_download(
                &[url("first.crx")],
                "hash",
                no_progress(),
                recorder.callback(),
                input,
            );
            assert_eq!(Some(-1), state.last_expected_size.get());
            fail_attempt(&downloader, ERR_FAILED);
            env.wait();
            assert_eq!(ERR_FAILED, recorder.result().error);
        }
    }

    /// The bytes of the file that the verification tests write.
    const CRX_BYTES: &[u8] = b"a file whose hash the test computes";

    /// A directory for the files of one test. It is removed when the test ends.
    struct TestDir(PathBuf);

    impl TestDir {
        fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("crx-downloader-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("the test directory can be created");
            Self(path)
        }

        fn file(&self) -> PathBuf {
            self.0.join("download.crx")
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// The SHA-256 hash of `data`, in hexadecimal, as `start_download` takes it.
    fn hash_hex(env: &Env, data: &[u8]) -> String {
        crypto_s1::hash::sha256(env.primitives.as_ref(), data)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// Writes `CRX_BYTES` to the file of `dir`.
    fn write_crx(dir: &TestDir) -> PathBuf {
        let file = dir.file();
        std::fs::write(&file, CRX_BYTES).expect("the test file can be written");
        file
    }

    /// The `CancelDuringHashVerificationCompletesSuccessfully` case, with a file
    /// that the test writes, and whose hash the test computes, in place of
    /// `jebgalgnebhfojomionfpkfelancnnkf.crx`, which is not in the source tree.
    #[test]
    fn cancel_during_hash_verification_completes_successfully() {
        let env = Env::new();
        let dir = TestDir::new("cancel-during-verification");
        let file = write_crx(&dir);
        let hash = hash_hex(&env, CRX_BYTES);

        let (successor, successor_attempts) = env.failing();
        let (downloader, state) = env.controlled(Some(successor), true);
        let recorder = Recorder::default();
        let cancel = downloader.start_download_from_url(
            &url("download.crx"),
            &hash,
            no_progress(),
            recorder.callback(),
            -1,
        );

        // The file is verified by a task, whose reply runs after the
        // cancellation.
        downloader.on_download_complete(
            true,
            Result {
                response: file.clone(),
                ..Result::default()
            },
            DownloadMetrics {
                url: url("download.crx"),
                ..DownloadMetrics::default()
            },
        );
        cancel(CancelMode::DeletePartialDownload);
        env.wait();

        assert!(state.cancelled_attempts.borrow().is_empty());
        assert_eq!(0, successor_attempts.get());
        assert_eq!(1, recorder.completions.get());
        assert_eq!(0, recorder.result().error);
        assert_eq!(file, recorder.result().response);
        assert!(file.exists());
        let metrics = downloader.download_metrics();
        assert_eq!(1, metrics.len());
        assert_eq!(0, metrics[0].error);
    }

    /// A file whose hash matches is reported, with its metrics.
    #[test]
    fn verified_file_is_reported() {
        let env = Env::new();
        let dir = TestDir::new("verified");
        let file = write_crx(&dir);
        let hash = hash_hex(&env, CRX_BYTES);

        let (downloader, _) = env.controlled(None, false);
        let recorder = Recorder::default();
        let _cancel = downloader.start_download(
            &[url("download.crx")],
            &hash,
            no_progress(),
            recorder.callback(),
            -1,
        );
        downloader.on_download_complete(
            true,
            Result {
                response: file.clone(),
                ..Result::default()
            },
            DownloadMetrics {
                url: url("download.crx"),
                ..DownloadMetrics::default()
            },
        );
        env.wait();

        assert_eq!(1, recorder.completions.get());
        assert_eq!(0, recorder.result().error);
        assert_eq!(file, recorder.result().response);
        assert!(file.exists());
        let metrics = downloader.download_metrics();
        assert_eq!(1, metrics.len());
        assert_eq!(0, metrics[0].error);
    }

    /// A file whose hash does not match is deleted, and the download fails with
    /// `BadHash`, since there is no other URL and no successor.
    #[test]
    fn bad_hash_deletes_the_file_and_fails() {
        let env = Env::new();
        let dir = TestDir::new("bad-hash");
        let file = write_crx(&dir);
        let wrong_hash = hash_hex(&env, b"other bytes");

        let (downloader, _) = env.controlled(None, false);
        let recorder = Recorder::default();
        let _cancel = downloader.start_download(
            &[url("download.crx")],
            &wrong_hash,
            no_progress(),
            recorder.callback(),
            -1,
        );
        downloader.on_download_complete(
            true,
            Result {
                response: file.clone(),
                ..Result::default()
            },
            DownloadMetrics {
                url: url("download.crx"),
                ..DownloadMetrics::default()
            },
        );
        env.wait();

        assert_eq!(1, recorder.completions.get());
        assert_eq!(CrxDownloaderError::BadHash as i32, recorder.result().error);
        assert!(recorder.result().response.as_os_str().is_empty());
        assert!(!file.exists());
        let metrics = downloader.download_metrics();
        assert_eq!(1, metrics.len());
        assert_eq!(CrxDownloaderError::BadHash as i32, metrics[0].error);
    }

    #[test]
    fn download_metrics_print() {
        let metrics = DownloadMetrics {
            downloader: Downloader::Bits,
            error: 7,
            ..DownloadMetrics::default()
        };
        assert_eq!(
            format!("{metrics}"),
            "DownloadMetrics{url=, downloader=bits, error=7, extra_code1=0, downloaded_bytes=-1, total_bytes=-1, download_time_ms=0}"
        );
        assert_eq!(
            Downloader::DeliveryOptimization.to_string(),
            "delivery_optimization"
        );
    }
}
