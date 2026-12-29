// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/url_fetcher_downloader.{h,cc}`.
//!
//! `UrlFetcherDownloader` is the backend of a [`CrxDownloader`]: it starts
//! attempts with a [`NetworkFetcher`], and keeps partial downloads in the
//! partial cache under the cache root.
//!
//! The C++ runs file work on the thread pool (`kTaskTraits`), and replies on
//! the main sequence. Here the file work runs on the sequence given by
//! [`UrlFetcherDeps::background`], and the replies are posted to the main
//! `TaskQueue`. The callbacks of the network fetcher hold the downloader
//! weakly, so they do not keep it alive, unlike the C++ `base::BindOnce` with
//! a reference count.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use chromium_base::feature::Feature;
use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TimeTicks};
use components_bookmarks_s2::crx_downloader::{
    CrxDownloader, CrxDownloaderBackend, DownloadMetrics, Downloader, Result as DownloadResult,
};
use components_bookmarks_s2::update_client_metrics::{
    record_url_fetcher_resume_outcome, record_url_fetcher_resumed_bytes, UrlFetcherResumeOutcome,
};
use components_update_client_s1::cancellation::{CancelCallback, CancelMode};
use components_update_client_s1::network::{
    NetworkFetcher, NetworkFetcherFactory, ProgressCallback, ResponseStartedCallback,
    ResumableDownloadResult,
};
use components_update_client_s1::update_client_errors::CrxDownloaderError;
use components_zucchini_s2::utils::{
    create_temp_directory, delete_empty_directory, delete_file,
    delete_file_and_empty_parent_directory, delete_path_recursively, elapsed_milliseconds_since,
    get_partial_download_app_dir, get_partial_download_dir, is_http_server_error,
    purge_partial_downloads, retry_file_operation, system_time_to_time, utf8_to_string_type,
    PARTIAL_DOWNLOAD_TTL, PARTIAL_PAYLOAD_FILE_NAME, RETRY_FILE_OPERATION_SLEEP,
    RETRY_FILE_OPERATION_TRIES, URL_FETCHER_PARTIAL_DIR,
};
use crypto_s1::primitives::Primitives;
use url_s2::gurl::GURL;

use crate::net::network_impl::SequencedRunner;

/// `kUrlFetcherPartialDownloadResume`, enabled by default.
pub static URL_FETCHER_PARTIAL_DOWNLOAD_RESUME: Feature = Feature {
    name: "UrlFetcherPartialDownloadResume",
    enabled_by_default: true,
};

/// What the downloader needs from its surroundings.
pub trait UrlFetcherDeps {
    /// The sequence of the file work (`kTaskTraits` in C++).
    fn background(&self) -> Rc<dyn SequencedRunner>;
    fn primitives(&self) -> Rc<dyn Primitives>;
    fn clock(&self) -> Rc<dyn Clock>;
    fn histograms(&self) -> Histograms;
    /// `base::FeatureList::IsEnabled()`.
    fn is_feature_enabled(&self, feature: &Feature) -> bool;
}

/// `UrlFetcherDownloader::DownloadDirSetup`.
#[derive(Debug, Default, PartialEq, Eq)]
struct DownloadDirSetup {
    download_dir: PathBuf,
    file_path: PathBuf,
    resumed_bytes: i64,
    use_partial_cache: bool,
}

/// `UrlFetcherDownloader::DownloadOutcome`.
struct DownloadOutcome {
    is_handled: bool,
    is_matching_416: bool,
    result: DownloadResult,
    download_metrics: DownloadMetrics,
}

/// The state that the C++ class keeps in its members.
struct State {
    network_fetcher: Option<Rc<dyn NetworkFetcher>>,
    network_fetcher_created: bool,
    use_partial_cache: bool,
    /// Contains a temporary download directory or partial hash directory.
    download_dir: PathBuf,
    /// Contains the file path to the downloaded file.
    file_path: PathBuf,
    download_start_time: TimeTicks,
    cancel_callback: Option<Box<dyn FnOnce()>>,
    cancel_mode: Option<CancelMode>,
    response_code: i32,
    /// The prefix size at the start of the attempt. Kept when a 200 resets
    /// `resumed_bytes`.
    initial_resumed_bytes: i64,
    resumed_bytes: i64,
    total_bytes: i64,
    /// Bytes received in the current attempt, excluding `resumed_bytes`.
    downloaded_bytes: i64,
}

/// The state that the callbacks share.
struct Inner {
    deps: Rc<dyn UrlFetcherDeps>,
    network_fetcher_factory: Rc<dyn NetworkFetcherFactory>,
    app_id: String,
    prod_id: String,
    download_cache_root: Option<PathBuf>,
    main_task_runner: Rc<TaskQueue>,
    /// The `CrxDownloader` that owns this backend. Weak: the owner owns us.
    owner: RefCell<Weak<CrxDownloader>>,
    state: RefCell<State>,
}

/// The backend of a [`CrxDownloader`] that downloads with a [`NetworkFetcher`].
pub struct UrlFetcherDownloader {
    inner: Rc<Inner>,
}

/// `UrlFetcherDownloader::UrlFetcherDownloader()`. Returns the `CrxDownloader`
/// that uses the backend. `successor` is the downloader that is tried next.
#[allow(clippy::too_many_arguments)]
pub fn new_url_fetcher_downloader(
    successor: Option<Rc<CrxDownloader>>,
    network_fetcher_factory: Rc<dyn NetworkFetcherFactory>,
    app_id: &str,
    prod_id: &str,
    download_cache_root: Option<PathBuf>,
    main_task_runner: Rc<TaskQueue>,
    deps: Rc<dyn UrlFetcherDeps>,
) -> Rc<CrxDownloader> {
    build_url_fetcher_downloader(
        successor,
        network_fetcher_factory,
        app_id,
        prod_id,
        download_cache_root,
        main_task_runner,
        deps,
    )
    .0
}

/// Builds the downloader and its backend. The backend is also returned, so
/// that the tests can read the state that the C++ tests read as members.
#[allow(clippy::too_many_arguments)]
fn build_url_fetcher_downloader(
    successor: Option<Rc<CrxDownloader>>,
    network_fetcher_factory: Rc<dyn NetworkFetcherFactory>,
    app_id: &str,
    prod_id: &str,
    download_cache_root: Option<PathBuf>,
    main_task_runner: Rc<TaskQueue>,
    deps: Rc<dyn UrlFetcherDeps>,
) -> (Rc<CrxDownloader>, Rc<Inner>) {
    let primitives = deps.primitives();
    let inner = Rc::new(Inner {
        deps,
        network_fetcher_factory,
        app_id: app_id.to_string(),
        prod_id: utf8_to_string_type(prod_id),
        download_cache_root,
        main_task_runner: main_task_runner.clone(),
        owner: RefCell::new(Weak::new()),
        state: RefCell::new(State {
            network_fetcher: None,
            network_fetcher_created: false,
            use_partial_cache: false,
            download_dir: PathBuf::new(),
            file_path: PathBuf::new(),
            download_start_time: TimeTicks::default(),
            cancel_callback: None,
            cancel_mode: None,
            response_code: -1,
            initial_resumed_bytes: 0,
            resumed_bytes: 0,
            total_bytes: -1,
            downloaded_bytes: -1,
        }),
    });
    let downloader = CrxDownloader::new(
        successor,
        Box::new(UrlFetcherDownloader {
            inner: inner.clone(),
        }),
        main_task_runner,
        primitives,
    );
    (downloader, inner)
}

/// `base::IsLink()`: whether `path` is a symbolic link, not followed.
fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink())
}

/// Runs `operation` on `path` with the retry policy of `RetryFileOperation()`.
fn retry_operation(operation: fn(&Path) -> bool, path: &Path) -> bool {
    retry_file_operation(
        &mut |path: &Path| operation(path),
        path,
        RETRY_FILE_OPERATION_TRIES,
        RETRY_FILE_OPERATION_SLEEP,
    )
}

/// `DeletePartialCacheEntry()`: deletes `entry` without following links.
fn delete_partial_cache_entry(entry: &Path) {
    if is_link(entry) {
        delete_file(entry);
        return;
    }
    retry_operation(delete_path_recursively, entry);
}

/// `PruneStrayEntries()`: removes the non-payload entries directly under
/// `hash_dir`, links included.
fn prune_stray_entries(hash_dir: &Path) {
    let Ok(entries) = fs::read_dir(hash_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_name() != PARTIAL_PAYLOAD_FILE_NAME {
            delete_partial_cache_entry(&path);
        }
    }
}

/// `InspectPartialPayload()`: returns the reusable byte count of `file_path`,
/// deleting invalid or expired entries. `None` if deleting one fails.
fn inspect_partial_payload(file_path: &Path, clock: &dyn Clock) -> Option<i64> {
    if is_link(file_path) {
        return if delete_file(file_path) {
            Some(0)
        } else {
            None
        };
    }
    let Ok(metadata) = fs::metadata(file_path) else {
        return Some(0);
    };
    let is_directory = metadata.is_dir();
    let size = i64::try_from(metadata.len()).unwrap_or(i64::MAX);
    let last_modified = metadata
        .modified()
        .map(system_time_to_time)
        .unwrap_or_else(|_| clock.now());
    if !is_directory && size > 0 && (clock.now() - last_modified) <= PARTIAL_DOWNLOAD_TTL {
        return Some(size);
    }
    let deleted = if is_directory {
        retry_operation(delete_path_recursively, file_path)
    } else {
        retry_operation(delete_file, file_path)
    };
    if deleted {
        Some(0)
    } else {
        None
    }
}

/// `BuildDeleteCancelCleanupTask()`: the cleanup for
/// `CancelMode::kDeletePartialDownload`, which purges the temporary directory
/// and the cached partial downloads of `app_id`. `None` if there is nothing to
/// clean.
fn build_delete_cancel_cleanup_task(
    primitives: Rc<dyn Primitives>,
    use_partial_cache: bool,
    download_dir: &Path,
    download_cache_root: Option<&Path>,
    app_id: &str,
) -> Option<Box<dyn FnOnce()>> {
    let delete_temp_dir = !use_partial_cache && !download_dir.as_os_str().is_empty();
    let cache_root = download_cache_root
        .filter(|root| !root.as_os_str().is_empty() && !app_id.is_empty())
        .map(Path::to_path_buf);
    if !delete_temp_dir && cache_root.is_none() {
        return None;
    }
    let download_dir = download_dir.to_path_buf();
    let app_id = app_id.to_string();
    Some(Box::new(move || {
        if delete_temp_dir {
            retry_operation(delete_path_recursively, &download_dir);
        }
        if let Some(cache_root) = cache_root.filter(|_| !app_id.is_empty()) {
            purge_partial_downloads(primitives.as_ref(), &cache_root, &app_id);
        }
    }))
}

/// `BuildErrorCleanupTask()`: the cleanup of a failed or cancelled attempt.
#[allow(clippy::too_many_arguments)]
fn build_error_cleanup_task(
    primitives: Rc<dyn Primitives>,
    use_partial_cache: bool,
    download_dir: &Path,
    file_path: &Path,
    download_cache_root: Option<&Path>,
    app_id: &str,
    cancel_mode: Option<CancelMode>,
    fetch_result: &ResumableDownloadResult,
) -> Option<Box<dyn FnOnce()>> {
    if cancel_mode == Some(CancelMode::DeletePartialDownload) {
        return build_delete_cancel_cleanup_task(
            primitives,
            use_partial_cache,
            download_dir,
            download_cache_root,
            app_id,
        );
    }
    if use_partial_cache && fetch_result.is_disk_full {
        let cache_root = download_cache_root?.to_path_buf();
        let app_id = app_id.to_string();
        return Some(Box::new(move || {
            purge_partial_downloads(primitives.as_ref(), &cache_root, &app_id);
        }));
    }
    if download_dir.as_os_str().is_empty() {
        return None;
    }
    if !use_partial_cache {
        let download_dir = download_dir.to_path_buf();
        return Some(Box::new(move || {
            retry_operation(delete_path_recursively, &download_dir);
        }));
    }
    if fetch_result.invalidate_partial_file {
        let file_path = file_path.to_path_buf();
        let app_dir = download_dir.parent().unwrap_or(Path::new("")).to_path_buf();
        return Some(Box::new(move || {
            delete_file_and_empty_parent_directory(&file_path);
            delete_empty_directory(&app_dir);
        }));
    }
    // Keep the partial payload for resumption. Prune only empty directories.
    let download_dir = download_dir.to_path_buf();
    Some(Box::new(move || {
        delete_empty_directory(&download_dir);
        delete_empty_directory(download_dir.parent().unwrap_or(Path::new("")));
    }))
}

/// `ClassifyResumeOutcome()`: the partial-cache outcome of a finished attempt,
/// or `None` when partial caching is off or an error keeps the partial prefix.
#[allow(clippy::too_many_arguments)]
fn classify_resume_outcome(
    use_partial_cache: bool,
    initial_resumed_bytes: i64,
    response_code: i32,
    is_matching_416: bool,
    error: i32,
    cancel_mode: Option<CancelMode>,
    fetch_result: &ResumableDownloadResult,
) -> Option<UrlFetcherResumeOutcome> {
    if !use_partial_cache {
        return None;
    }
    if error != 0 {
        if cancel_mode == Some(CancelMode::DeletePartialDownload) || fetch_result.is_disk_full {
            return Some(UrlFetcherResumeOutcome::CachePurged);
        }
        if fetch_result.invalidate_partial_file {
            return Some(if response_code == 416 && initial_resumed_bytes > 0 {
                UrlFetcherResumeOutcome::RangeMismatch416
            } else {
                UrlFetcherResumeOutcome::CachePurged
            });
        }
        return None;
    }
    if is_matching_416 {
        return Some(UrlFetcherResumeOutcome::AlreadyComplete416);
    }
    if response_code == 206 && initial_resumed_bytes > 0 {
        return Some(UrlFetcherResumeOutcome::Resumed206);
    }
    if response_code == 200 {
        return Some(if initial_resumed_bytes > 0 {
            UrlFetcherResumeOutcome::Restarted200
        } else {
            UrlFetcherResumeOutcome::FreshDownload
        });
    }
    None
}

/// The arguments of [`prepare_download_dir`].
struct DownloadDirRequest<'a> {
    prod_id: &'a str,
    app_id: &'a str,
    expected_hash: &'a str,
    url_filename: &'a str,
    download_cache_root: Option<&'a Path>,
    use_partial_cache: bool,
}

/// `UrlFetcherDownloader::PrepareDownloadDir()`: prepares the partial cache
/// directory, or a temporary download directory when the cache is not usable.
/// It runs on the file sequence.
fn prepare_download_dir(
    env: (&dyn Primitives, &dyn Clock),
    request: DownloadDirRequest<'_>,
) -> DownloadDirSetup {
    let (primitives, clock) = env;
    let DownloadDirRequest {
        prod_id,
        app_id,
        expected_hash,
        url_filename,
        download_cache_root,
        use_partial_cache,
    } = request;
    let make_temp_setup = || {
        let mut setup = DownloadDirSetup::default();
        if let Some(download_dir) = create_temp_directory(&format!("{prod_id}_chrome_url_fetcher_"))
        {
            setup.file_path = download_dir.join(url_filename);
            setup.download_dir = download_dir;
        }
        setup
    };

    let Some(download_cache_root) = download_cache_root.filter(|_| use_partial_cache) else {
        return make_temp_setup();
    };

    let partial_root = download_cache_root.join(URL_FETCHER_PARTIAL_DIR);
    let app_dir = get_partial_download_app_dir(primitives, download_cache_root, app_id);
    let hash_dir = get_partial_download_dir(primitives, download_cache_root, app_id, expected_hash);
    if hash_dir.as_os_str().is_empty()
        || is_link(&partial_root)
        || is_link(&app_dir)
        || is_link(&hash_dir)
        || fs::create_dir_all(&hash_dir).is_err()
        || is_link(&partial_root)
        || is_link(&app_dir)
        || is_link(&hash_dir)
    {
        return make_temp_setup();
    }

    prune_stray_entries(&hash_dir);
    let file_path = hash_dir.join(PARTIAL_PAYLOAD_FILE_NAME);
    let Some(resumed_bytes) = inspect_partial_payload(&file_path, clock) else {
        return make_temp_setup();
    };
    DownloadDirSetup {
        download_dir: hash_dir,
        file_path,
        resumed_bytes,
        use_partial_cache: true,
    }
}

/// The last segment of the URL path, `GURL::ExtractFileName()`. Canonical
/// URL paths are ASCII, so the bytes are read as UTF-8 without loss.
fn url_file_name(url: &GURL) -> String {
    let path = url.path();
    let name = path.rsplit(|byte| *byte == b'/').next().unwrap_or_default();
    String::from_utf8_lossy(name).into_owned()
}

impl CrxDownloaderBackend for UrlFetcherDownloader {
    /// `DoStartDownload()`.
    fn do_start_download(&self, downloader: &Rc<CrxDownloader>, url: &GURL) -> CancelCallback {
        *self.inner.owner.borrow_mut() = Rc::downgrade(downloader);
        let expected_hash = downloader.expected_hash();
        let primitives = self.inner.deps.primitives();
        let use_partial_cache = {
            let state_reset = {
                let mut state = self.inner.state.borrow_mut();
                let old_cancel = state.cancel_callback.take();
                state.cancel_mode = None;
                state.network_fetcher = None;
                state.network_fetcher_created = false;
                state.response_code = -1;
                state.initial_resumed_bytes = 0;
                state.resumed_bytes = 0;
                state.total_bytes = -1;
                state.downloaded_bytes = -1;
                state.download_dir.clear();
                state.file_path.clear();
                old_cancel
            };
            drop(state_reset);
            self.inner.download_cache_root.as_ref().is_some_and(|root| {
                !get_partial_download_dir(
                    primitives.as_ref(),
                    root,
                    &self.inner.app_id,
                    &expected_hash,
                )
                .as_os_str()
                .is_empty()
            }) && self
                .inner
                .deps
                .is_feature_enabled(&URL_FETCHER_PARTIAL_DOWNLOAD_RESUME)
        };
        self.inner.state.borrow_mut().use_partial_cache = use_partial_cache;

        let weak = Rc::downgrade(&self.inner);
        let main = self.inner.main_task_runner.clone();
        let prod_id = self.inner.prod_id.clone();
        let app_id = self.inner.app_id.clone();
        let cache_root = self.inner.download_cache_root.clone();
        let url_filename = url_file_name(url);
        let url_for_reply = url.clone();
        let clock = self.inner.deps.clock();
        self.inner.deps.background().post_task(Box::new(move || {
            let setup = prepare_download_dir(
                (primitives.as_ref(), clock.as_ref()),
                DownloadDirRequest {
                    prod_id: &prod_id,
                    app_id: &app_id,
                    expected_hash: &expected_hash,
                    url_filename: &url_filename,
                    download_cache_root: cache_root.as_deref(),
                    use_partial_cache,
                },
            );
            let _ = main.post(move || {
                if let Some(inner) = weak.upgrade() {
                    inner.start_url_fetch(&url_for_reply, setup);
                }
            });
        }));

        let weak = Rc::downgrade(&self.inner);
        Box::new(move |mode: CancelMode| {
            if let Some(inner) = weak.upgrade() {
                inner.cancel(mode);
            }
        })
    }
}

impl Inner {
    fn owner(&self) -> Option<Rc<CrxDownloader>> {
        self.owner.borrow().upgrade()
    }

    fn url(&self) -> GURL {
        self.owner().map_or_else(GURL::default, |owner| owner.url())
    }

    /// `StartUrlFetch()`.
    fn start_url_fetch(self: &Rc<Self>, url: &GURL, setup: DownloadDirSetup) {
        let (cancelled, download_dir_empty) = {
            let mut state = self.state.borrow_mut();
            state.download_start_time = self.deps.clock().now_ticks();
            state.download_dir = setup.download_dir;
            state.file_path = setup.file_path;
            state.initial_resumed_bytes = setup.resumed_bytes;
            state.resumed_bytes = setup.resumed_bytes;
            state.use_partial_cache = setup.use_partial_cache;
            (
                state.cancel_mode.is_some(),
                state.download_dir.as_os_str().is_empty(),
            )
        };

        if cancelled || download_dir_empty {
            // Nothing to fetch. The completion path derives the error from the
            // state.
            self.finalize_download(ResumableDownloadResult {
                net_error: -1,
                content_size: -1,
                ..Default::default()
            });
            return;
        }

        let Some(fetcher) = self.network_fetcher_factory.create() else {
            // The completion path reports this as NO_NETWORK_FETCHER.
            self.finalize_download(ResumableDownloadResult {
                net_error: -1,
                content_size: -1,
                ..Default::default()
            });
            return;
        };
        let fetcher: Rc<dyn NetworkFetcher> = Rc::from(fetcher);
        let (use_partial_cache, file_path, resumed_bytes) = {
            let mut state = self.state.borrow_mut();
            state.network_fetcher = Some(fetcher.clone());
            state.network_fetcher_created = true;
            (
                state.use_partial_cache,
                state.file_path.clone(),
                state.resumed_bytes,
            )
        };

        let weak = Rc::downgrade(self);
        let response_started: ResponseStartedCallback = {
            let weak = weak.clone();
            Rc::new(move |response_code: i32, content_length: i64| {
                if let Some(inner) = weak.upgrade() {
                    inner.on_response_started(response_code, content_length);
                }
            })
        };
        let progress: ProgressCallback = {
            let weak = weak.clone();
            Rc::new(move |current: i64| {
                if let Some(inner) = weak.upgrade() {
                    inner.on_download_progress(current);
                }
            })
        };
        let cancel_callback = if use_partial_cache {
            fetcher.download_to_file_resumable(
                url,
                &file_path,
                resumed_bytes,
                response_started,
                progress,
                Box::new(move |result| {
                    if let Some(inner) = weak.upgrade() {
                        inner.on_resumable_download_complete(result);
                    }
                }),
            )
        } else {
            fetcher.download_to_file(
                url,
                &file_path,
                response_started,
                progress,
                Box::new(move |net_error: i32, content_size: i64| {
                    if let Some(inner) = weak.upgrade() {
                        inner.on_resumable_download_complete(ResumableDownloadResult {
                            net_error,
                            content_size,
                            ..Default::default()
                        });
                    }
                }),
            )
        };
        // If the fetcher completed during the call, the cancel callback is not
        // kept, as in C++.
        let mut state = self.state.borrow_mut();
        if state.network_fetcher.is_some() {
            state.cancel_callback = Some(cancel_callback);
        }
    }

    /// `Cancel(mode)`: the first call wins.
    fn cancel(&self, mode: CancelMode) {
        let cancel = {
            let mut state = self.state.borrow_mut();
            if state.cancel_mode.is_some() {
                return;
            }
            state.cancel_mode = Some(mode);
            state.cancel_callback.take()
        };
        // If the fetch is in flight, the fetcher reports the cancellation
        // through its completion. Otherwise `start_url_fetch()` does.
        if let Some(cancel) = cancel {
            cancel();
        }
    }

    /// `OnNetworkFetcherComplete()` and `OnResumableDownloadComplete()`.
    fn on_resumable_download_complete(self: &Rc<Self>, fetch_result: ResumableDownloadResult) {
        let (cancel, fetcher) = {
            let mut state = self.state.borrow_mut();
            (state.cancel_callback.take(), state.network_fetcher.take())
        };
        drop(cancel);
        if let Some(fetcher) = fetcher {
            // The fetcher is deleted soon, on the main sequence.
            let _ = self.main_task_runner.post(move || drop(fetcher));
        }
        self.finalize_download(fetch_result);
    }

    /// `OnResponseStarted()`.
    fn on_response_started(&self, response_code: i32, content_length: i64) {
        let mut state = self.state.borrow_mut();
        state.response_code = response_code;
        if state.use_partial_cache && response_code == 206 {
            state.total_bytes = if content_length >= 0 {
                state.resumed_bytes.saturating_add(content_length)
            } else {
                -1
            };
            return;
        }
        if response_code == 200 {
            state.resumed_bytes = 0;
        }
        state.total_bytes = content_length;
    }

    /// `OnDownloadProgress()`.
    fn on_download_progress(&self, current: i64) {
        let (downloaded, total) = {
            let mut state = self.state.borrow_mut();
            state.downloaded_bytes = current;
            let downloaded = if current >= 0 {
                state.resumed_bytes.saturating_add(current)
            } else {
                -1
            };
            (downloaded, state.total_bytes)
        };
        if let Some(owner) = self.owner() {
            owner.on_download_progress(downloaded, total);
        }
    }

    /// `ComputeOutcome()`.
    fn compute_outcome(&self, fetch_result: &ResumableDownloadResult) -> DownloadOutcome {
        let (
            is_matching_416,
            error,
            extra_code1,
            is_handled,
            response,
            reported_downloaded,
            total_bytes,
            download_start_time,
        ) = {
            let mut state = self.state.borrow_mut();
            let is_matching_416 = fetch_result.net_error == 0
                && state.use_partial_cache
                && state.response_code == 416
                && state.resumed_bytes > 0
                && !fetch_result.invalidate_partial_file;
            if state.cancel_mode.is_none() && is_matching_416 {
                state.total_bytes = state.resumed_bytes;
            }

            // A 5xx response ends the request, so that the server is not
            // overloaded.
            let (error, extra_code1): (i32, i32) = if state.cancel_mode.is_some() {
                (CrxDownloaderError::Cancelled as i32, 0)
            } else if state.download_dir.as_os_str().is_empty() {
                (CrxDownloaderError::NoDownloadDir as i32, 0)
            } else if !state.network_fetcher_created {
                (CrxDownloaderError::NoNetworkFetcher as i32, 0)
            } else if is_matching_416
                || (fetch_result.net_error == 0
                    && (state.response_code == 200
                        || (state.use_partial_cache && state.response_code == 206)))
            {
                (0, 0)
            } else if state.response_code != -1 {
                (state.response_code, fetch_result.net_error)
            } else {
                (fetch_result.net_error, 0)
            };

            // A cancelled download is handled: the downloader does not retry it.
            let is_handled =
                error == 0 || is_http_server_error(error) || state.cancel_mode.is_some();

            let response = if error == 0 {
                state.file_path.clone()
            } else {
                PathBuf::new()
            };

            if state.use_partial_cache && fetch_result.content_size > 0 {
                state.downloaded_bytes = state.downloaded_bytes.max(fetch_result.content_size);
            }
            // A failed download reports -1, except a cancelled one, which
            // reports the bytes received in the current attempt.
            let reported_downloaded = if error != 0 {
                if state.cancel_mode.is_some() {
                    state.downloaded_bytes
                } else {
                    -1
                }
            } else if is_matching_416 {
                0
            } else {
                fetch_result.content_size
            };
            (
                is_matching_416,
                error,
                extra_code1,
                is_handled,
                response,
                reported_downloaded,
                state.total_bytes,
                state.download_start_time,
            )
        };
        let elapsed = elapsed_milliseconds_since(self.deps.clock().as_ref(), download_start_time);
        DownloadOutcome {
            is_handled,
            is_matching_416,
            result: DownloadResult {
                error,
                extra_code1,
                response,
            },
            download_metrics: DownloadMetrics {
                url: self.url(),
                downloader: Downloader::UrlFetcher,
                error,
                extra_code1,
                downloaded_bytes: reported_downloaded,
                total_bytes,
                download_time_ms: elapsed,
            },
        }
    }

    /// `FinalizeDownload()`: the single completion path of every outcome.
    fn finalize_download(self: &Rc<Self>, fetch_result: ResumableDownloadResult) {
        let outcome = self.compute_outcome(&fetch_result);
        let (use_partial_cache, initial_resumed_bytes, response_code, cancel_mode) = {
            let state = self.state.borrow();
            (
                state.use_partial_cache,
                state.initial_resumed_bytes,
                state.response_code,
                state.cancel_mode,
            )
        };
        let purged_for_delete_cancel = cancel_mode == Some(CancelMode::DeletePartialDownload);
        let resume_outcome = classify_resume_outcome(
            use_partial_cache,
            initial_resumed_bytes,
            response_code,
            outcome.is_matching_416,
            outcome.result.error,
            cancel_mode,
            &fetch_result,
        );

        let error = outcome.result.error;
        let cleanup = if error != 0 {
            let (download_dir, file_path) = {
                let state = self.state.borrow();
                (state.download_dir.clone(), state.file_path.clone())
            };
            build_error_cleanup_task(
                self.deps.primitives(),
                use_partial_cache,
                &download_dir,
                &file_path,
                self.download_cache_root.as_deref(),
                &self.app_id,
                cancel_mode,
                &fetch_result,
            )
        } else {
            None
        };

        let weak = Rc::downgrade(self);
        let complete: Box<dyn FnOnce()> = Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner.complete_download(
                    outcome.is_handled,
                    outcome.result,
                    outcome.download_metrics,
                    resume_outcome,
                    purged_for_delete_cancel,
                );
            }
        });
        // Clean up before notifying the completion, so that a retry or a
        // fallback cannot race the deletion of the directory or the partial file.
        match cleanup {
            Some(cleanup) => {
                let main = self.main_task_runner.clone();
                self.deps.background().post_task(Box::new(move || {
                    cleanup();
                    let _ = main.post(complete);
                }));
            }
            None => {
                let _ = self.main_task_runner.post(complete);
            }
        }
    }

    /// `CompleteDownload()`: re-checks the cancel mode, records the resume
    /// metrics, and notifies the owner.
    fn complete_download(
        self: &Rc<Self>,
        mut is_handled: bool,
        mut result: DownloadResult,
        mut download_metrics: DownloadMetrics,
        mut resume_outcome: Option<UrlFetcherResumeOutcome>,
        purged_for_delete_cancel: bool,
    ) {
        let (cancel_mode, use_partial_cache, download_dir, initial_resumed_bytes) = {
            let state = self.state.borrow();
            (
                state.cancel_mode,
                state.use_partial_cache,
                state.download_dir.clone(),
                state.initial_resumed_bytes,
            )
        };
        if cancel_mode == Some(CancelMode::DeletePartialDownload) && !purged_for_delete_cancel {
            if result.error == 0 {
                result.response.clear();
                result.error = CrxDownloaderError::Cancelled as i32;
                result.extra_code1 = 0;
                download_metrics.error = result.error;
                download_metrics.extra_code1 = 0;
                is_handled = true;
            }
            if use_partial_cache {
                resume_outcome = Some(UrlFetcherResumeOutcome::CachePurged);
            }
            if let Some(cleanup) = build_delete_cancel_cleanup_task(
                self.deps.primitives(),
                use_partial_cache,
                &download_dir,
                self.download_cache_root.as_deref(),
                &self.app_id,
            ) {
                let weak = Rc::downgrade(self);
                let main = self.main_task_runner.clone();
                self.deps.background().post_task(Box::new(move || {
                    cleanup();
                    let _ = main.post(move || {
                        if let Some(inner) = weak.upgrade() {
                            inner.complete_download(
                                is_handled,
                                result,
                                download_metrics,
                                resume_outcome,
                                true,
                            );
                        }
                    });
                }));
                return;
            }
        }
        if let Some(outcome) = resume_outcome {
            let histograms = self.deps.histograms();
            record_url_fetcher_resume_outcome(&histograms, outcome);
            if outcome == UrlFetcherResumeOutcome::Resumed206
                || outcome == UrlFetcherResumeOutcome::AlreadyComplete416
            {
                record_url_fetcher_resumed_bytes(&histograms, initial_resumed_bytes);
            }
        }
        if let Some(owner) = self.owner() {
            owner.on_download_complete(is_handled, result, download_metrics);
        }
    }
}

#[cfg(test)]
mod tests;
