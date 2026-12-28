// Copyright 2014 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/url_fetcher_downloader_unittest.cc`.
//!
//! The C++ tests run on a thread pool with a real network stack, driven by
//! `TestURLLoaderFactory`. Here everything runs on one thread. The file work
//! runs on a sequence that the test pumps, the real `NetworkFetcherImpl` runs
//! over a loader factory that delivers canned responses, and the real
//! `ReferencePrimitives` hashes the payloads. The C++ `FakeResumable`,
//! `CompletingOnCancel`, `SynchronousCompleting` and null fetchers are ported
//! as fetchers that script the completion.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::{symlink, PermissionsExt};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime};

use chromium_base::metrics::Histograms;
use chromium_base::task::TaskQueue;
use chromium_base::time::{Clock, TestClock, Time};
use components_bookmarks_s2::crx_downloader::{
    DownloadCallback, DownloadMetrics, ProgressCallback as DownloadProgress,
};
use components_update_client_s1::cancellation::{CancelCallback, CancelMode};
use components_update_client_s1::network::{
    DownloadToFileCompleteCallback, DownloadToFileResumableCompleteCallback, NetworkFetcher,
    NetworkFetcherFactory, PostRequestCompleteCallback, ProgressCallback, ResponseStartedCallback,
    ResumableDownloadResult,
};
use components_update_client_s1::update_client_errors::CrxDownloaderError;
use components_zucchini_s2::utils::{
    delete_path_recursively, get_partial_download_app_dir, get_partial_download_dir,
    system_time_to_time, PARTIAL_PAYLOAD_FILE_NAME, URL_FETCHER_PARTIAL_DIR,
};
use crypto_s1::hash::HashKind;
use crypto_s1::primitives::Primitives;
use crypto_s1::reference::ReferencePrimitives;
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s2::net_error_list::{
    ERR_ABORTED, ERR_CONNECTION_RESET, ERR_FAILED, ERR_FILE_NO_SPACE,
    ERR_HTTP_RESPONSE_CODE_FAILURE, ERR_INVALID_RESPONSE, OK,
};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

use crate::net::network_impl::{
    DownloadRequest, FetcherDeps, LoaderState, NetworkFetcherChromiumFactory, OneShotTimer,
    ResponseHead, ResponseStartedHook, SendCookiesPredicate, SequencedRunner, SimpleUrlLoader,
    SimpleUrlLoaderFactory, SimpleUrlLoaderStreamConsumer,
};

use super::*;

const APP_ID: &str = "app_id";
const URL: &str = "http://localhost/download/test.crx";
const OTHER_URL: &str = "http://localhost/download/other.crx";
const HASH: &str = "6fc4b93fd11134de1300c2c0bb88c12b644a4ec0fd7c9b12cb7cc067667bde87";
const PAYLOAD: &str = "partial-download-resumption-payload";

fn sha256_hex(data: &[u8]) -> String {
    let mut state = ReferencePrimitives.hash_start(HashKind::Sha256);
    state.update(data);
    state
        .finish()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn payload_hash() -> String {
    sha256_hex(PAYLOAD.as_bytes())
}

fn code(error: CrxDownloaderError) -> i32 {
    error as i32
}

// ---------------------------------------------------------------------------
// Headers and temporary directories.
// ---------------------------------------------------------------------------

struct HeaderDeps;

impl ResponseHeadersDeps for HeaderDeps {
    fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }
    fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
        None
    }
    fn parse_content_type(
        &self,
        _value: &[u8],
        _mime_type: &mut Vec<u8>,
        _charset: &mut Vec<u8>,
        _had_charset: &mut bool,
    ) {
    }
    fn cache_control_immutable_enabled(&self) -> bool {
        false
    }
    fn record_enumeration(
        &self,
        _histogram: &str,
        _sample: HttpStatusCode,
        _boundary: HttpStatusCode,
    ) {
    }
}

/// Converts header lines written as `"Name: value\r\n"` to the serialized
/// block of `URLResponseHead.headers`.
fn raw_headers(lines: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for line in lines.split("\r\n").filter(|line| !line.is_empty()) {
        out.extend_from_slice(line.as_bytes());
        out.push(0);
    }
    out.push(0);
    out
}

fn parse_headers(lines: &str) -> HttpResponseHeaders {
    HttpResponseHeaders::new(&HeaderDeps, &raw_headers(lines))
}

fn status_of(raw: Option<&str>) -> i32 {
    raw.map_or(-1, |lines| parse_headers(lines).response_code())
}

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

/// A unique temporary directory, removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let n = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "url-fetcher-downloader-test-{}-{n}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create the test directory");
        TempDir(path)
    }

    fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Writes `data` to `path`, creating the parent directories.
fn put(path: &Path, data: impl AsRef<[u8]>) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create the parent directory");
    }
    fs::write(path, data).expect("write the test file");
}

/// Restores a directory mode when dropped.
#[cfg(unix)]
struct RestoreMode(PathBuf, u32);

#[cfg(unix)]
impl Drop for RestoreMode {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(self.1));
    }
}

// ---------------------------------------------------------------------------
// The sequences, the timer and the deps.
// ---------------------------------------------------------------------------

/// A sequence: the posted tasks run one at a time, when the test pumps.
#[derive(Default)]
struct Sequence {
    tasks: RefCell<VecDeque<Box<dyn FnOnce()>>>,
}

impl SequencedRunner for Sequence {
    fn post_task(&self, task: Box<dyn FnOnce()>) {
        self.tasks.borrow_mut().push_back(task);
    }
}

impl Sequence {
    fn run_until_idle(&self) {
        loop {
            let next = self.tasks.borrow_mut().pop_front();
            match next {
                Some(task) => task(),
                None => return,
            }
        }
    }

    fn is_empty(&self) -> bool {
        self.tasks.borrow().is_empty()
    }
}

/// The timers of the fetcher never fire in these tests.
struct NoTimer;

impl OneShotTimer for NoTimer {
    fn start(&mut self, _delay: Duration, _task: Box<dyn FnOnce()>) {}
    fn reset(&mut self) {}
    fn stop(&mut self) {}
    fn is_running(&self) -> bool {
        false
    }
}

struct FetcherSurroundings {
    background: Rc<Sequence>,
}

impl FetcherDeps for FetcherSurroundings {
    fn sequence(&self) -> Rc<dyn SequencedRunner> {
        self.background.clone()
    }
    fn file_sequence(&self) -> Rc<dyn SequencedRunner> {
        self.background.clone()
    }
    fn new_timer(&self) -> Box<dyn OneShotTimer> {
        Box::new(NoTimer)
    }
    fn is_url_potentially_trustworthy(&self, _url: &GURL) -> bool {
        true
    }
    fn site_for_cookies(&self, url: &GURL) -> SiteForCookies {
        SiteForCookies::from_url(&Url::default(), &RuleList::new(&[], &[]), url)
    }
}

struct TestDeps {
    background: Rc<Sequence>,
    primitives: Rc<dyn Primitives>,
    clock: TestClock,
    histograms: Histograms,
}

impl UrlFetcherDeps for TestDeps {
    fn background(&self) -> Rc<dyn SequencedRunner> {
        self.background.clone()
    }
    fn primitives(&self) -> Rc<dyn Primitives> {
        self.primitives.clone()
    }
    fn clock(&self) -> Rc<dyn Clock> {
        Rc::new(self.clock.clone())
    }
    fn histograms(&self) -> Histograms {
        self.histograms.clone()
    }
    fn is_feature_enabled(&self, _feature: &Feature) -> bool {
        true
    }
}

// ---------------------------------------------------------------------------
// The canned HTTP layer: a loader factory whose responses the test sets.
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Canned {
    /// The raw header lines, or `None` for a response without headers.
    raw: Option<String>,
    body: Vec<u8>,
    net_error: i32,
}

fn canned(raw: Option<&str>, body: &[u8]) -> Canned {
    Canned {
        raw: raw.map(str::to_owned),
        body: body.to_vec(),
        net_error: OK,
    }
}

fn ok_200(body: &[u8]) -> Canned {
    canned(
        Some(&format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n",
            body.len()
        )),
        body,
    )
}

/// The Range header of a request that the fetcher sent.
struct Request {
    range: Option<String>,
}

enum Mode {
    Idle,
    Stream {
        consumer: Option<Rc<dyn SimpleUrlLoaderStreamConsumer>>,
    },
    ToFile {
        path: PathBuf,
        complete: Option<Box<dyn FnOnce(LoaderState)>>,
    },
}

/// One request of the loader. It stays pending until a response is delivered
/// or the loader is dropped.
struct Core {
    url: GURL,
    mode: Mode,
    on_response_started: Option<ResponseStartedHook>,
    destroyed: bool,
}

#[derive(Default)]
struct Net {
    canned: RefCell<HashMap<String, Canned>>,
    requests: RefCell<Vec<Request>>,
    pending: RefCell<Vec<Rc<RefCell<Core>>>>,
}

impl Net {
    /// Delivers the canned response to every pending request that has one.
    /// Returns true if a response was delivered.
    fn deliver_pending(&self) -> bool {
        let batch = std::mem::take(&mut *self.pending.borrow_mut());
        let mut delivered = false;
        let mut keep = Vec::new();
        for core in batch {
            let (destroyed, key) = {
                let guard = core.borrow();
                (
                    guard.destroyed,
                    String::from_utf8_lossy(guard.url.spec()).into_owned(),
                )
            };
            if destroyed {
                continue;
            }
            let response = self.canned.borrow().get(&key).cloned();
            match response {
                Some(response) => {
                    deliver(&core, &response);
                    delivered = true;
                }
                None => keep.push(core),
            }
        }
        // Requests that started while the responses were delivered are kept.
        let newer = std::mem::take(&mut *self.pending.borrow_mut());
        keep.extend(newer);
        *self.pending.borrow_mut() = keep;
        delivered
    }

    fn pending_count(&self) -> usize {
        self.pending
            .borrow()
            .iter()
            .filter(|core| !core.borrow().destroyed)
            .count()
    }

    fn pending_core(&self) -> Option<Rc<RefCell<Core>>> {
        self.pending
            .borrow()
            .iter()
            .rev()
            .find(|core| !core.borrow().destroyed)
            .cloned()
    }
}

struct LoaderFactory(Rc<Net>);

impl SimpleUrlLoaderFactory for LoaderFactory {
    fn create(&self, request: DownloadRequest) -> Box<dyn SimpleUrlLoader> {
        self.0.requests.borrow_mut().push(Request {
            range: request.headers.get("Range").cloned(),
        });
        Box::new(FakeLoader {
            core: Rc::new(RefCell::new(Core {
                url: request.url,
                mode: Mode::Idle,
                on_response_started: None,
                destroyed: false,
            })),
            net: self.0.clone(),
        })
    }
}

struct FakeLoader {
    core: Rc<RefCell<Core>>,
    net: Rc<Net>,
}

impl Drop for FakeLoader {
    fn drop(&mut self) {
        if let Ok(mut core) = self.core.try_borrow_mut() {
            core.destroyed = true;
        }
    }
}

impl SimpleUrlLoader for FakeLoader {
    fn set_retry_options(&mut self, _max_retries: i32) {}
    fn set_allow_partial_results(&mut self, _allow_partial_results: bool) {}
    fn attach_string_for_upload(&mut self, _body: &str, _content_type: &str) {}
    fn set_on_response_started(&mut self, callback: ResponseStartedHook) {
        self.core.borrow_mut().on_response_started = Some(callback);
    }
    fn set_on_download_progress(&mut self, _callback: Rc<dyn Fn(u64)>) {}
    fn download_to_string(
        self: Box<Self>,
        _max_size: usize,
        _complete: Box<dyn FnOnce(Option<String>, LoaderState)>,
    ) {
        panic!("the downloader does not download to a string");
    }
    fn download_to_file(&mut self, file_path: &Path, complete: Box<dyn FnOnce(LoaderState)>) {
        // The loader creates the file, or truncates it.
        put(file_path, b"");
        self.core.borrow_mut().mode = Mode::ToFile {
            path: file_path.to_path_buf(),
            complete: Some(complete),
        };
        self.net.pending.borrow_mut().push(self.core.clone());
    }
    fn download_as_stream(&mut self, consumer: Box<dyn SimpleUrlLoaderStreamConsumer>) {
        self.core.borrow_mut().mode = Mode::Stream {
            consumer: Some(Rc::from(consumer)),
        };
        self.net.pending.borrow_mut().push(self.core.clone());
    }
}

/// Sends the response head, and runs the response-started hook once.
fn send_head(core: &Rc<RefCell<Core>>, raw: Option<&str>, content_length: i64) {
    let (hook, url) = {
        let mut guard = core.borrow_mut();
        if guard.destroyed {
            return;
        }
        (guard.on_response_started.take(), guard.url.clone())
    };
    if let Some(hook) = hook {
        hook(
            &url,
            &ResponseHead {
                headers: raw.map(parse_headers),
                content_length,
            },
        );
    }
}

/// Sends stream data to the consumer, without a completion.
fn send_stream_data(core: &Rc<RefCell<Core>>, data: &[u8]) {
    let consumer = {
        let guard = core.borrow();
        if guard.destroyed {
            return;
        }
        match &guard.mode {
            Mode::Stream {
                consumer: Some(consumer),
            } => Some(consumer.clone()),
            _ => None,
        }
    };
    if let Some(consumer) = consumer {
        consumer.on_data_received(data, Box::new(|| {}));
    }
}

/// Ends a stream with `net_error`. The consumer gets `OnComplete`.
fn complete_stream(core: &Rc<RefCell<Core>>, net_error: i32) {
    let consumer = {
        let guard = core.borrow();
        if guard.destroyed {
            return;
        }
        match &guard.mode {
            Mode::Stream {
                consumer: Some(consumer),
            } => Some(consumer.clone()),
            _ => None,
        }
    };
    if let Some(consumer) = consumer {
        consumer.on_complete(net_error == OK, net_error);
    }
}

/// Delivers a canned response. An HTTP error status fails the request with
/// `ERR_HTTP_RESPONSE_CODE_FAILURE`, as `SimpleURLLoader` does.
fn deliver(core: &Rc<RefCell<Core>>, response: &Canned) {
    let body_len = response.body.len() as i64;
    send_head(core, response.raw.as_deref(), body_len);
    let mut net_error = response.net_error;
    if net_error == OK && status_of(response.raw.as_deref()) >= 400 {
        net_error = ERR_HTTP_RESPONSE_CODE_FAILURE;
    }
    let (consumer, to_file) = {
        let guard = core.borrow();
        if guard.destroyed {
            return;
        }
        let consumer = match &guard.mode {
            Mode::Stream {
                consumer: Some(consumer),
            } => Some(consumer.clone()),
            _ => None,
        };
        let to_file = match &guard.mode {
            Mode::ToFile { path, .. } => Some(path.clone()),
            _ => None,
        };
        (consumer, to_file)
    };
    if let Some(consumer) = consumer {
        if response.body.is_empty() {
            consumer.on_complete(net_error == OK, net_error);
        } else {
            // As the loader does, the completion comes after the consumer has
            // resumed from the data.
            let core = core.clone();
            consumer.on_data_received(
                &response.body,
                Box::new(move || complete_stream(&core, net_error)),
            );
        }
        return;
    }
    if let Some(path) = to_file {
        put(&path, &response.body);
        let complete = {
            let mut guard = core.borrow_mut();
            match &mut guard.mode {
                Mode::ToFile { complete, .. } => complete.take(),
                _ => None,
            }
        };
        if let Some(complete) = complete {
            complete(LoaderState {
                net_error,
                content_size: body_len,
                response_head: Some(ResponseHead {
                    headers: response.raw.as_deref().map(parse_headers),
                    content_length: body_len,
                }),
            });
        }
    }
}

// ---------------------------------------------------------------------------
// Scripted fetchers, for the completions that the C++ fakes script.
// ---------------------------------------------------------------------------

/// `FakeResumableNetworkFetcher`: reports `response_code` and `result` from a
/// posted task. `on_before` runs before the completion, `on_after` after it.
#[derive(Clone)]
struct Script {
    response_code: Option<i32>,
    result: ResumableDownloadResult,
    on_before: Option<Rc<dyn Fn()>>,
    on_after: Option<Rc<dyn Fn()>>,
}

impl Script {
    fn new(result: ResumableDownloadResult) -> Self {
        Script {
            response_code: None,
            result,
            on_before: None,
            on_after: None,
        }
    }
}

struct ScriptedFactory {
    main: Rc<TaskQueue>,
    script: Script,
}

impl NetworkFetcherFactory for ScriptedFactory {
    fn create(&self) -> Option<Box<dyn NetworkFetcher>> {
        Some(Box::new(Scripted {
            main: self.main.clone(),
            script: self.script.clone(),
        }))
    }
}

struct Scripted {
    main: Rc<TaskQueue>,
    script: Script,
}

impl NetworkFetcher for Scripted {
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
        panic!("the downloader does not post");
    }

    fn download_to_file(
        &self,
        _url: &GURL,
        _file_path: &Path,
        _response_started_callback: ResponseStartedCallback,
        _progress_callback: ProgressCallback,
        _download_to_file_complete_callback: DownloadToFileCompleteCallback,
    ) -> Box<dyn FnOnce()> {
        panic!("the resumable download is used");
    }

    fn download_to_file_resumable(
        &self,
        _url: &GURL,
        _file_path: &Path,
        _initial_offset: i64,
        response_started_callback: ResponseStartedCallback,
        _progress_callback: ProgressCallback,
        complete_callback: DownloadToFileResumableCompleteCallback,
    ) -> Box<dyn FnOnce()> {
        let script = self.script.clone();
        let _ = self.main.post(move || {
            if let Some(code) = script.response_code {
                response_started_callback(code, script.result.content_size);
            }
            if let Some(before) = &script.on_before {
                before();
            }
            complete_callback(script.result);
            if let Some(after) = &script.on_after {
                after();
            }
        });
        Box::new(|| {})
    }
}

/// `CompletingOnCancelNetworkFetcher`: never completes on its own. Cancelling
/// it reports `ERR_ABORTED` from a posted task.
struct CompletingOnCancel {
    main: Rc<TaskQueue>,
}

impl NetworkFetcher for CompletingOnCancel {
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
        panic!("the downloader does not post");
    }

    fn download_to_file(
        &self,
        _url: &GURL,
        _file_path: &Path,
        _response_started_callback: ResponseStartedCallback,
        _progress_callback: ProgressCallback,
        complete: DownloadToFileCompleteCallback,
    ) -> Box<dyn FnOnce()> {
        let main = self.main.clone();
        Box::new(move || {
            let _ = main.post(move || complete(ERR_ABORTED, -1));
        })
    }
}

struct CompletingOnCancelFactory {
    main: Rc<TaskQueue>,
}

impl NetworkFetcherFactory for CompletingOnCancelFactory {
    fn create(&self) -> Option<Box<dyn NetworkFetcher>> {
        Some(Box::new(CompletingOnCancel {
            main: self.main.clone(),
        }))
    }
}

/// `SynchronousCompletingNetworkFetcher`: completes inside `download_to_file`,
/// and returns a cancel closure that must never run.
struct SynchronousFetcher {
    destroyed: Rc<Cell<bool>>,
    survived_sync_callback: Rc<Cell<bool>>,
    stale_cancel_invoked: Rc<Cell<bool>>,
}

impl Drop for SynchronousFetcher {
    fn drop(&mut self) {
        self.destroyed.set(true);
    }
}

impl NetworkFetcher for SynchronousFetcher {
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
        panic!("the downloader does not post");
    }

    fn download_to_file(
        &self,
        _url: &GURL,
        _file_path: &Path,
        _response_started_callback: ResponseStartedCallback,
        _progress_callback: ProgressCallback,
        complete: DownloadToFileCompleteCallback,
    ) -> Box<dyn FnOnce()> {
        complete(ERR_FAILED, -1);
        self.survived_sync_callback.set(!self.destroyed.get());
        let stale = self.stale_cancel_invoked.clone();
        Box::new(move || stale.set(true))
    }
}

struct SynchronousFactory {
    destroyed: Rc<Cell<bool>>,
    survived_sync_callback: Rc<Cell<bool>>,
    stale_cancel_invoked: Rc<Cell<bool>>,
}

impl NetworkFetcherFactory for SynchronousFactory {
    fn create(&self) -> Option<Box<dyn NetworkFetcher>> {
        Some(Box::new(SynchronousFetcher {
            destroyed: self.destroyed.clone(),
            survived_sync_callback: self.survived_sync_callback.clone(),
            stale_cancel_invoked: self.stale_cancel_invoked.clone(),
        }))
    }
}

/// `NullNetworkFetcherFactory`.
struct NullFactory;

impl NetworkFetcherFactory for NullFactory {
    fn create(&self) -> Option<Box<dyn NetworkFetcher>> {
        None
    }
}

// ---------------------------------------------------------------------------
// The harness.
// ---------------------------------------------------------------------------

/// The completions of a downloader, in order.
#[derive(Clone, Default)]
struct Log(Rc<RefCell<Vec<DownloadResult>>>);

impl Log {
    fn callback(&self) -> DownloadCallback {
        let log = self.clone();
        Box::new(move |result: &DownloadResult| log.0.borrow_mut().push(result.clone()))
    }

    fn count(&self) -> usize {
        self.0.borrow().len()
    }

    /// The only completion. Fails the test if there is not exactly one.
    fn only(&self) -> DownloadResult {
        let results = self.0.borrow();
        assert_eq!(results.len(), 1, "expected exactly one completion");
        results[0].clone()
    }
}

/// The progress reports of a downloader, as `(downloaded, total)`.
#[derive(Clone, Default)]
struct Progress(Rc<RefCell<Vec<(i64, i64)>>>);

impl Progress {
    fn callback(&self) -> DownloadProgress {
        let progress = self.clone();
        Rc::new(move |downloaded: i64, total: i64| {
            progress.0.borrow_mut().push((downloaded, total));
        })
    }

    fn last(&self) -> Option<(i64, i64)> {
        self.0.borrow().last().copied()
    }
}

/// A `UrlFetcherDownloader` under test, with its backend state.
struct Subject {
    crx: Rc<CrxDownloader>,
    inner: Rc<Inner>,
}

impl Subject {
    fn start(&self, hash: &str, progress: Option<DownloadProgress>, log: &Log) -> CancelCallback {
        self.crx
            .start_download_from_url(&gurl(URL), hash, progress, log.callback(), -1)
    }

    /// `download_dir_`.
    fn download_dir(&self) -> PathBuf {
        self.inner.state.borrow().download_dir.clone()
    }

    /// `UrlFetcherDownloader::Cancel()`, called directly.
    fn cancel_backend(&self, mode: CancelMode) {
        self.inner.cancel(mode);
    }

    fn metrics(&self) -> Vec<DownloadMetrics> {
        self.crx.download_metrics()
    }

    /// Removes the download directory, as the C++ tests do.
    fn remove_download_dir(&self) {
        let dir = self.download_dir();
        if !dir.as_os_str().is_empty() {
            let _ = delete_path_recursively(&dir);
        }
    }
}

struct World {
    main: Rc<TaskQueue>,
    background: Rc<Sequence>,
    net: Rc<Net>,
    histograms: Histograms,
    clock: TestClock,
    primitives: Rc<dyn Primitives>,
}

impl World {
    fn new() -> Self {
        // The file times of the tests are real, so the clock is real too.
        let clock = TestClock::default();
        clock.set_now(system_time_to_time(SystemTime::now()));
        World {
            main: Rc::new(TaskQueue::default()),
            background: Rc::new(Sequence::default()),
            net: Rc::new(Net::default()),
            histograms: Histograms::default(),
            clock,
            primitives: Rc::new(ReferencePrimitives),
        }
    }

    /// Runs the posted tasks, and delivers the canned responses, until
    /// nothing is left to run.
    fn pump(&self) {
        loop {
            self.background.run_until_idle();
            self.main.run_until_idle();
            let delivered = self.net.deliver_pending();
            if !delivered && self.background.is_empty() && self.main.pending_count() == 0 {
                return;
            }
        }
    }

    fn deps(&self) -> Rc<dyn UrlFetcherDeps> {
        Rc::new(TestDeps {
            background: self.background.clone(),
            primitives: self.primitives.clone(),
            clock: self.clock.clone(),
            histograms: self.histograms.clone(),
        })
    }

    /// The real network fetcher over the canned loader factory.
    fn http(&self) -> Rc<dyn NetworkFetcherFactory> {
        let no_cookies: SendCookiesPredicate = Rc::new(|_: &GURL| false);
        Rc::new(NetworkFetcherChromiumFactory::new(
            Rc::new(FetcherSurroundings {
                background: self.background.clone(),
            }),
            Rc::new(LoaderFactory(self.net.clone())),
            no_cookies,
        ))
    }

    fn scripted(&self, script: Script) -> Rc<dyn NetworkFetcherFactory> {
        Rc::new(ScriptedFactory {
            main: self.main.clone(),
            script,
        })
    }

    fn subject(
        &self,
        factory: Rc<dyn NetworkFetcherFactory>,
        app_id: &str,
        cache_root: Option<&Path>,
    ) -> Subject {
        let (crx, inner) = build_url_fetcher_downloader(
            None,
            factory,
            app_id,
            "UrlFetcherDownloaderTest",
            cache_root.map(Path::to_path_buf),
            self.main.clone(),
            self.deps(),
        );
        Subject { crx, inner }
    }

    fn clear_responses(&self) {
        self.net.canned.borrow_mut().clear();
        self.net.requests.borrow_mut().clear();
    }

    fn respond(&self, response: Canned) {
        self.net
            .canned
            .borrow_mut()
            .insert(URL.to_owned(), response);
    }

    /// The Range header of the `index`-th request.
    fn range_of(&self, index: usize) -> Option<String> {
        self.net.requests.borrow()[index].range.clone()
    }

    fn partial_file(&self, cache: &Path, app_id: &str, hash: &str) -> PathBuf {
        get_partial_download_dir(self.primitives.as_ref(), cache, app_id, hash)
            .join(PARTIAL_PAYLOAD_FILE_NAME)
    }

    fn app_dir(&self, cache: &Path, app_id: &str) -> PathBuf {
        get_partial_download_app_dir(self.primitives.as_ref(), cache, app_id)
    }
}

/// Starts a download of `PAYLOAD` over HTTP with no response yet, pumps, and
/// streams `first` as the first part of the body, with `total` as the length.
/// Then it cancels with `mode`, and pumps again.
fn stream_partial_and_cancel(
    world: &World,
    subject: &Subject,
    hash: &str,
    first: &[u8],
    total: i64,
    mode: CancelMode,
) -> (Log, Progress) {
    let log = Log::default();
    let progress = Progress::default();
    let cancel = subject.start(hash, Some(progress.callback()), &log);
    world.pump();
    let core = world.net.pending_core().expect("the request is pending");
    send_head(
        &core,
        Some(&format!("HTTP/1.1 200 OK\r\nContent-Length: {total}\r\n")),
        total,
    );
    send_stream_data(&core, first);
    world.pump();
    let reported = progress.last().map_or(0, |(downloaded, _)| downloaded);
    assert!(
        reported >= first.len() as i64,
        "the progress reaches the first chunk"
    );
    cancel(mode);
    world.pump();
    (log, progress)
}

/// A 206 response for the bytes from `split` to the end of `payload`.
fn partial_206(payload: &str, split: usize, body: &[u8]) -> Canned {
    canned(
        Some(&format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes {split}-{}/{}\r\nContent-Length: {}\r\n",
            payload.len() - 1,
            payload.len(),
            body.len()
        )),
        body,
    )
}

// ---------------------------------------------------------------------------
// Tests.
// ---------------------------------------------------------------------------

/// Cancelling before the download directory has been created reports the
/// cancellation once, when the directory becomes ready.
#[test]
fn cancel_before_download_dir_created() {
    let world = World::new();
    let subject = world.subject(world.http(), APP_ID, None);
    let log = Log::default();
    let cancel = subject.start(HASH, None, &log);
    cancel(CancelMode::DeletePartialDownload);
    world.pump();

    assert_eq!(log.count(), 1);
    assert_eq!(code(CrxDownloaderError::Cancelled), log.only().error);
    // The download directory, created after the cancellation, is not leaked.
    let dir = subject.download_dir();
    assert!(!dir.as_os_str().is_empty());
    assert!(!dir.exists());
}

/// Cancelling while the network fetch is in flight reports the cancellation
/// once and stops the fetch.
#[test]
fn cancel_while_fetch_in_flight() {
    let world = World::new();
    let subject = world.subject(world.http(), APP_ID, None);
    let log = Log::default();
    let cancel = subject.start(HASH, None, &log);
    // The response is never provided.
    world.pump();
    assert_eq!(log.count(), 0);
    assert_eq!(world.net.pending_count(), 1);

    cancel(CancelMode::DeletePartialDownload);
    world.pump();

    assert_eq!(log.count(), 1);
    assert_eq!(code(CrxDownloaderError::Cancelled), log.only().error);
    assert_eq!(world.net.pending_count(), 0);
    // The cancellation is recorded like any other completion.
    let metrics = subject.metrics();
    assert_eq!(metrics.len(), 1);
    assert_eq!(code(CrxDownloaderError::Cancelled), metrics[0].error);
    subject.remove_download_dir();
}

/// Cancelling after the download has completed does nothing.
#[test]
fn cancel_after_completion_is_noop() {
    let world = World::new();
    world.respond(canned(None, b"not a crx"));
    let subject = world.subject(world.http(), APP_ID, None);
    let log = Log::default();
    let cancel = subject.start(HASH, None, &log);
    world.pump();

    assert_eq!(log.count(), 1);
    // The content does not match the hash, which is the expected outcome.
    assert_eq!(code(CrxDownloaderError::BadHash), log.only().error);
    cancel(CancelMode::DeletePartialDownload);
    world.pump();
    assert_eq!(log.count(), 1);
}

/// A network fetcher that reports completion asynchronously after being
/// cancelled results in exactly one CANCELLED completion.
#[test]
fn cancel_with_fetcher_completing_on_cancel() {
    let world = World::new();
    let factory = Rc::new(CompletingOnCancelFactory {
        main: world.main.clone(),
    });
    let subject = world.subject(factory, APP_ID, None);
    let log = Log::default();
    let cancel = subject.start(HASH, None, &log);
    world.pump();
    assert_eq!(log.count(), 0);

    cancel(CancelMode::DeletePartialDownload);
    world.pump();

    assert_eq!(log.count(), 1);
    assert_eq!(code(CrxDownloaderError::Cancelled), log.only().error);
    subject.remove_download_dir();
}

/// A second cancellation is a no-op.
#[test]
fn cancel_twice() {
    let world = World::new();
    let subject = world.subject(world.http(), APP_ID, None);
    let log = Log::default();
    let cancel = subject.start(HASH, None, &log);
    world.pump();

    cancel(CancelMode::DeletePartialDownload);
    subject.cancel_backend(CancelMode::DeletePartialDownload);
    world.pump();

    assert_eq!(log.count(), 1);
    assert_eq!(code(CrxDownloaderError::Cancelled), log.only().error);
    subject.remove_download_dir();
}

/// A factory that fails to create network fetchers fails the download once,
/// after trying every URL, without leaking the download directories.
#[test]
fn no_network_fetcher() {
    let world = World::new();
    let subject = world.subject(Rc::new(NullFactory), APP_ID, None);
    let log = Log::default();
    let _ = subject.crx.start_download(
        &[gurl(URL), gurl(OTHER_URL)],
        HASH,
        None,
        log.callback(),
        -1,
    );
    world.pump();

    assert_eq!(log.count(), 1);
    assert_eq!(code(CrxDownloaderError::NoNetworkFetcher), log.only().error);
    // The downloader does not treat this error as handled, so it tries each URL.
    let metrics = subject.metrics();
    assert_eq!(metrics.len(), 2);
    assert_eq!(metrics[0].url, gurl(URL));
    assert_eq!(metrics[1].url, gurl(OTHER_URL));
    for attempt in &metrics {
        assert_eq!(code(CrxDownloaderError::NoNetworkFetcher), attempt.error);
    }
    // The download directory holds the directory of the last attempt.
    let dir = subject.download_dir();
    assert!(!dir.as_os_str().is_empty());
    assert!(!dir.exists());
}

/// Synchronous fetcher completion defers fetcher destruction across stack
/// unwinding and does not arm the returned cancel closure.
#[test]
fn synchronous_fetcher_completion_defers_deletion_and_ignores_cancel() {
    let world = World::new();
    let destroyed = Rc::new(Cell::new(false));
    let survived = Rc::new(Cell::new(false));
    let stale = Rc::new(Cell::new(false));
    let factory = Rc::new(SynchronousFactory {
        destroyed: destroyed.clone(),
        survived_sync_callback: survived.clone(),
        stale_cancel_invoked: stale.clone(),
    });
    let subject = world.subject(factory, APP_ID, None);
    let results = Rc::new(RefCell::new(Vec::new()));
    let destroyed_before_complete = Rc::new(Cell::new(false));
    let cancel = {
        let results = results.clone();
        let destroyed = destroyed.clone();
        let destroyed_before_complete = destroyed_before_complete.clone();
        subject.crx.start_download_from_url(
            &gurl(URL),
            HASH,
            None,
            Box::new(move |result: &DownloadResult| {
                destroyed_before_complete.set(destroyed.get());
                results.borrow_mut().push(result.clone());
            }),
            -1,
        )
    };
    world.pump();

    assert!(survived.get());
    assert!(destroyed_before_complete.get());
    assert!(destroyed.get());
    assert!(subject.inner.state.borrow().cancel_callback.is_none());
    assert_eq!(results.borrow().len(), 1);
    assert_eq!(results.borrow()[0].error, ERR_FAILED);

    subject.cancel_backend(CancelMode::DeletePartialDownload);
    cancel(CancelMode::DeletePartialDownload);
    world.pump();
    assert!(!stale.get());
    assert_eq!(results.borrow().len(), 1);
}

#[test]
fn keep_partial_download_preserves_file_and_resumes_with_206() {
    let world = World::new();
    let cache = TempDir::new();
    let hash = payload_hash();
    let split = PAYLOAD.len() / 2;
    let (first, second) = PAYLOAD.as_bytes().split_at(split);

    let subject = world.subject(world.http(), APP_ID, Some(cache.path()));
    let (log, _) = stream_partial_and_cancel(
        &world,
        &subject,
        &hash,
        first,
        PAYLOAD.len() as i64,
        CancelMode::KeepPartialDownload,
    );
    assert_eq!(code(CrxDownloaderError::Cancelled), log.only().error);
    let part = world.partial_file(cache.path(), APP_ID, &hash);
    assert_eq!(fs::read(&part).expect("read the partial file"), first);

    world.clear_responses();
    world.respond(partial_206(PAYLOAD, split, second));
    let resumed = world.subject(world.http(), APP_ID, Some(cache.path()));
    let log = Log::default();
    let progress = Progress::default();
    let _ = resumed.start(&hash, Some(progress.callback()), &log);
    world.pump();

    assert_eq!(world.range_of(0), Some(format!("bytes={split}-")));
    let result = log.only();
    assert_eq!(result.error, 0);
    assert_eq!(
        progress.last(),
        Some((PAYLOAD.len() as i64, PAYLOAD.len() as i64))
    );
    let metrics = resumed.metrics();
    assert_eq!(metrics.len(), 1);
    assert_eq!(metrics[0].downloaded_bytes, second.len() as i64);
    assert_eq!(
        fs::read_to_string(&result.response).expect("read the download"),
        PAYLOAD
    );
    resumed.remove_download_dir();
}

#[test]
fn delete_partial_download_deletes_partial_file() {
    let world = World::new();
    let cache = TempDir::new();
    let hash = payload_hash();
    let subject = world.subject(world.http(), APP_ID, Some(cache.path()));
    let (log, _) = stream_partial_and_cancel(
        &world,
        &subject,
        &hash,
        &PAYLOAD.as_bytes()[..8],
        PAYLOAD.len() as i64,
        CancelMode::DeletePartialDownload,
    );

    assert_eq!(code(CrxDownloaderError::Cancelled), log.only().error);
    assert!(!world.app_dir(cache.path(), APP_ID).exists());
}

#[test]
fn server_fallback_200_truncates_partial_file() {
    let world = World::new();
    let cache = TempDir::new();
    let hash = payload_hash();
    let part = world.partial_file(cache.path(), APP_ID, &hash);
    put(&part, "stale-prefix");
    world.respond(ok_200(PAYLOAD.as_bytes()));

    let subject = world.subject(world.http(), APP_ID, Some(cache.path()));
    let log = Log::default();
    let _ = subject.start(&hash, None, &log);
    world.pump();

    let result = log.only();
    assert_eq!(result.error, 0);
    let metrics = subject.metrics();
    assert_eq!(metrics.len(), 1);
    assert_eq!(metrics[0].downloaded_bytes, PAYLOAD.len() as i64);
    assert_eq!(
        fs::read_to_string(&result.response).expect("read the download"),
        PAYLOAD
    );
    subject.remove_download_dir();
}

#[test]
fn range_416_verifies_complete_or_purges_corrupt() {
    let world = World::new();
    let cache = TempDir::new();
    let hash = payload_hash();
    let part = world.partial_file(cache.path(), APP_ID, &hash);
    put(&part, PAYLOAD);
    world.respond(canned(
        Some(&format!(
            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\n",
            PAYLOAD.len()
        )),
        b"",
    ));

    let valid = world.subject(world.http(), APP_ID, Some(cache.path()));
    let log = Log::default();
    let _ = valid.start(&hash, None, &log);
    world.pump();
    assert_eq!(log.only().error, 0);
    let metrics = valid.metrics();
    assert_eq!(metrics.len(), 1);
    assert_eq!(metrics[0].downloaded_bytes, 0);
    assert_eq!(metrics[0].total_bytes, PAYLOAD.len() as i64);
    valid.remove_download_dir();

    put(&part, "x".repeat(PAYLOAD.len()));
    let corrupt = world.subject(world.http(), APP_ID, Some(cache.path()));
    let log = Log::default();
    let _ = corrupt.start(&hash, None, &log);
    world.pump();

    let result = log.only();
    assert_eq!(code(CrxDownloaderError::BadHash), result.error);
    assert_eq!(result.extra_code1, 0);
    assert!(!part.exists());
}

#[test]
fn invalid_206_purges_and_http_503_preserves_partial() {
    let world = World::new();
    let cache = TempDir::new();
    let hash = payload_hash();
    let part = world.partial_file(cache.path(), APP_ID, &hash);
    put(&part, "prefix");
    world.respond(canned(Some("HTTP/1.1 503 Service Unavailable\r\n"), b""));

    let first = world.subject(world.http(), APP_ID, Some(cache.path()));
    let log = Log::default();
    let _ = first.start(&hash, None, &log);
    world.pump();
    assert_eq!(log.only().error, 503);
    assert!(part.exists());
    first.remove_download_dir();

    world.clear_responses();
    world.respond(canned(
        Some("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 99-105/120\r\n"),
        b"bad",
    ));
    let second = world.subject(world.http(), APP_ID, Some(cache.path()));
    let log = Log::default();
    let _ = second.start(&hash, None, &log);
    world.pump();

    let result = log.only();
    assert_eq!(result.error, 206);
    assert_eq!(result.extra_code1, ERR_INVALID_RESPONSE);
    assert!(!part.exists());
    second.remove_download_dir();
}

#[test]
fn expired_ttl_and_stray_entries_cleaned_while_sibling_hash_preserved() {
    let world = World::new();
    let cache = TempDir::new();
    let hash = payload_hash();
    let sibling = world.partial_file(cache.path(), APP_ID, &"0".repeat(64));
    put(&sibling, "sibling");
    let expired = world.partial_file(cache.path(), APP_ID, &hash);
    put(&expired, "expired-prefix");
    let stray = expired
        .parent()
        .expect("the hash directory")
        .join("decoded_xz");
    put(&stray, "stray");
    let eight_days_ago = SystemTime::now() - Duration::from_secs(8 * 24 * 60 * 60);
    fs::File::options()
        .write(true)
        .open(&expired)
        .and_then(|file| file.set_modified(eight_days_ago))
        .expect("age the partial file");
    world.respond(ok_200(PAYLOAD.as_bytes()));

    let subject = world.subject(world.http(), APP_ID, Some(cache.path()));
    let log = Log::default();
    let _ = subject.start(&hash, None, &log);
    world.pump();

    assert!(sibling.exists());
    assert!(!stray.exists());
    assert_eq!(world.range_of(0), None);
    assert_eq!(log.only().error, 0);
    subject.remove_download_dir();
}

#[test]
fn disk_full_purges_app_partial_downloads() {
    let world = World::new();
    let cache = TempDir::new();
    let hash = payload_hash();
    let sibling = world.partial_file(cache.path(), APP_ID, &"0".repeat(64));
    put(&sibling, "sibling");
    let factory = world.scripted(Script::new(ResumableDownloadResult {
        net_error: ERR_FILE_NO_SPACE,
        is_disk_full: true,
        ..Default::default()
    }));
    let subject = world.subject(factory, APP_ID, Some(cache.path()));
    let log = Log::default();
    let _ = subject.start(&hash, None, &log);
    world.pump();

    assert_eq!(log.only().error, ERR_FILE_NO_SPACE);
    assert!(!world.app_dir(cache.path(), APP_ID).exists());
}

#[test]
fn uppercase_expected_hash_normalizes_partial_dir() {
    let world = World::new();
    let cache = TempDir::new();
    let lower = payload_hash();
    let upper = lower.to_ascii_uppercase();
    let split = PAYLOAD.len() / 2;
    let (first, second) = PAYLOAD.as_bytes().split_at(split);
    put(&world.partial_file(cache.path(), APP_ID, &lower), first);
    world.respond(partial_206(PAYLOAD, split, second));

    let subject = world.subject(world.http(), APP_ID, Some(cache.path()));
    let log = Log::default();
    let _ = subject.start(&upper, None, &log);
    world.pump();

    assert_eq!(world.range_of(0), Some(format!("bytes={split}-")));
    let result = log.only();
    assert_eq!(result.error, 0);
    assert_eq!(
        fs::read_to_string(&result.response).expect("read the download"),
        PAYLOAD
    );
    subject.remove_download_dir();
}

#[cfg(unix)]
#[test]
fn symlinked_partial_root_falls_back_to_temp_dir() {
    let world = World::new();
    let cache = TempDir::new();
    let external = TempDir::new();
    symlink(external.path(), cache.path().join(URL_FETCHER_PARTIAL_DIR))
        .expect("create the symbolic link");
    let hash = payload_hash();
    world.respond(ok_200(PAYLOAD.as_bytes()));

    let subject = world.subject(world.http(), APP_ID, Some(cache.path()));
    let log = Log::default();
    let _ = subject.start(&hash, None, &log);
    world.pump();

    assert_eq!(log.only().error, 0);
    let dir = subject.download_dir();
    assert!(!dir.as_os_str().is_empty());
    assert!(!dir.starts_with(external.path()));
    assert!(!dir.starts_with(cache.path()));
    assert!(fs::read_dir(external.path())
        .expect("read the external directory")
        .next()
        .is_none());
    subject.remove_download_dir();
}

#[cfg(unix)]
#[test]
fn undeletable_symlink_payload_falls_back_to_temp_dir() {
    // Permissions are not enforced for root.
    let is_root = std::process::Command::new("id")
        .arg("-u")
        .output()
        .is_ok_and(|output| output.stdout.starts_with(b"0"));
    if is_root {
        eprintln!("skipped: permissions are not enforced for root");
        return;
    }
    let world = World::new();
    let cache = TempDir::new();
    let external = TempDir::new();
    let target = external.path().join("target");
    put(&target, "untouched");
    let hash = payload_hash();
    let part = world.partial_file(cache.path(), APP_ID, &hash);
    let hash_dir = part.parent().expect("the hash directory").to_path_buf();
    fs::create_dir_all(&hash_dir).expect("create the hash directory");
    symlink(&target, &part).expect("create the symbolic link");
    // Declared after `cache`, so the mode is restored before it is removed.
    let _restore = RestoreMode(hash_dir.clone(), 0o700);
    fs::set_permissions(&hash_dir, fs::Permissions::from_mode(0o500))
        .expect("make the hash directory read-only");
    world.respond(ok_200(PAYLOAD.as_bytes()));

    let subject = world.subject(world.http(), APP_ID, Some(cache.path()));
    let log = Log::default();
    let _ = subject.start(&hash, None, &log);
    world.pump();

    let result = log.only();
    assert_eq!(result.error, 0);
    let dir = subject.download_dir();
    assert!(!dir.as_os_str().is_empty());
    assert!(!dir.starts_with(cache.path()));
    assert_eq!(
        fs::read_to_string(&result.response).expect("read the download"),
        PAYLOAD
    );
    assert_eq!(
        fs::read_to_string(&target).expect("read the target"),
        "untouched"
    );
    subject.remove_download_dir();
}

#[test]
fn blocked_partial_dir_falls_back_to_temp_dir() {
    let world = World::new();
    let cache = TempDir::new();
    put(&cache.path().join(URL_FETCHER_PARTIAL_DIR), "blocker");
    let hash = payload_hash();
    world.respond(ok_200(PAYLOAD.as_bytes()));

    let subject = world.subject(world.http(), APP_ID, Some(cache.path()));
    let log = Log::default();
    let _ = subject.start(&hash, None, &log);
    world.pump();

    let result = log.only();
    assert_eq!(result.error, 0);
    let dir = subject.download_dir();
    assert!(!dir.as_os_str().is_empty());
    assert!(!dir.starts_with(cache.path()));
    assert_eq!(
        fs::read_to_string(&result.response).expect("read the download"),
        PAYLOAD
    );
    subject.remove_download_dir();
}

#[test]
fn failed_416_with_net_error_does_not_verify_hash() {
    let world = World::new();
    let cache = TempDir::new();
    let hash = payload_hash();
    let part = world.partial_file(cache.path(), APP_ID, &hash);
    put(&part, PAYLOAD);
    let factory = world.scripted(Script {
        response_code: Some(416),
        ..Script::new(ResumableDownloadResult {
            net_error: ERR_FAILED,
            ..Default::default()
        })
    });
    let subject = world.subject(factory, APP_ID, Some(cache.path()));
    let log = Log::default();
    let _ = subject.start(&hash, None, &log);
    world.pump();

    let result = log.only();
    assert_eq!(result.error, 416);
    assert_eq!(result.extra_code1, ERR_FAILED);
    assert!(part.exists());
}

#[test]
fn late_delete_cancel_purges_partials_during_error_cleanup_and_success() {
    let hash = payload_hash();

    // Cancel(kDeletePartialDownload) arrives while the HTTP 503 cleanup is in
    // flight.
    {
        let world = World::new();
        let cache = TempDir::new();
        let part = world.partial_file(cache.path(), APP_ID, &hash);
        put(&part, "prefix");
        put(
            &world.partial_file(cache.path(), APP_ID, &"0".repeat(64)),
            "sibling",
        );
        let slot: Rc<RefCell<Option<CancelCallback>>> = Rc::new(RefCell::new(None));
        let late_cancel = {
            let slot = slot.clone();
            Rc::new(move || {
                let cancel = slot.borrow_mut().take();
                if let Some(cancel) = cancel {
                    cancel(CancelMode::DeletePartialDownload);
                }
            })
        };
        let factory = world.scripted(Script {
            response_code: Some(503),
            on_after: Some(late_cancel),
            ..Script::new(ResumableDownloadResult {
                net_error: ERR_HTTP_RESPONSE_CODE_FAILURE,
                ..Default::default()
            })
        });
        let subject = world.subject(factory, APP_ID, Some(cache.path()));
        let log = Log::default();
        *slot.borrow_mut() = Some(subject.start(&hash, None, &log));
        world.pump();

        assert_eq!(code(CrxDownloaderError::Cancelled), log.only().error);
        let metrics = subject.metrics();
        assert_eq!(metrics.len(), 1);
        assert_eq!(metrics[0].error, 503);
        assert!(!world.app_dir(cache.path(), APP_ID).exists());
    }

    // Cancel(kDeletePartialDownload) arrives before the posted success
    // completion runs.
    {
        let world = World::new();
        let cache = TempDir::new();
        let part = world.partial_file(cache.path(), APP_ID, &hash);
        put(&part, PAYLOAD);
        put(
            &world.partial_file(cache.path(), APP_ID, &"0".repeat(64)),
            "sibling",
        );
        let slot: Rc<RefCell<Option<CancelCallback>>> = Rc::new(RefCell::new(None));
        let late_cancel = {
            let slot = slot.clone();
            Rc::new(move || {
                let cancel = slot.borrow_mut().take();
                if let Some(cancel) = cancel {
                    cancel(CancelMode::DeletePartialDownload);
                }
            })
        };
        let factory = world.scripted(Script {
            response_code: Some(200),
            on_after: Some(late_cancel),
            ..Script::new(ResumableDownloadResult {
                net_error: OK,
                content_size: PAYLOAD.len() as i64,
                ..Default::default()
            })
        });
        let subject = world.subject(factory, APP_ID, Some(cache.path()));
        let log = Log::default();
        *slot.borrow_mut() = Some(subject.start(&hash, None, &log));
        world.pump();

        let result = log.only();
        assert_eq!(code(CrxDownloaderError::Cancelled), result.error);
        assert!(result.response.as_os_str().is_empty());
        let metrics = subject.metrics();
        assert_eq!(metrics.len(), 1);
        assert_eq!(code(CrxDownloaderError::Cancelled), metrics[0].error);
        assert!(!world.app_dir(cache.path(), APP_ID).exists());
    }
}

#[test]
fn resume_outcome_and_bytes_histograms() {
    let world = World::new();
    let cache = TempDir::new();

    // A fresh download: HTTP 200 without a cached prefix.
    {
        let payload = "fresh-payload";
        world.clear_responses();
        world.respond(ok_200(payload.as_bytes()));
        let subject = world.subject(world.http(), APP_ID, Some(cache.path()));
        let log = Log::default();
        let _ = subject.start(&sha256_hex(payload.as_bytes()), None, &log);
        world.pump();
        assert_eq!(log.only().error, 0);
        subject.remove_download_dir();
    }

    // A resumed HTTP 206, and an already complete HTTP 416, with a 2 MiB
    // prefix.
    let large_prefix = "a".repeat(2 * 1024 * 1024);
    let large_suffix = "tail";
    let large_payload = format!("{large_prefix}{large_suffix}");
    let large_hash = sha256_hex(large_payload.as_bytes());
    let large_part = world.partial_file(cache.path(), APP_ID, &large_hash);
    put(&large_part, &large_prefix);
    world.clear_responses();
    world.respond(partial_206(
        &large_payload,
        large_prefix.len(),
        large_suffix.as_bytes(),
    ));
    {
        let subject = world.subject(world.http(), APP_ID, Some(cache.path()));
        let log = Log::default();
        let _ = subject.start(&large_hash, None, &log);
        world.pump();
        assert_eq!(log.only().error, 0);
        subject.remove_download_dir();
    }

    put(&large_part, &large_payload);
    world.clear_responses();
    world.respond(canned(
        Some(&format!(
            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */{}\r\n",
            large_payload.len()
        )),
        b"",
    ));
    {
        let subject = world.subject(world.http(), APP_ID, Some(cache.path()));
        let log = Log::default();
        let _ = subject.start(&large_hash, None, &log);
        world.pump();
        assert_eq!(log.only().error, 0);
        subject.remove_download_dir();
    }

    // A restarted HTTP 200 despite an existing cached prefix.
    {
        let payload = "restarted-payload";
        let hash = sha256_hex(payload.as_bytes());
        put(
            &world.partial_file(cache.path(), APP_ID, &hash),
            "stale-prefix",
        );
        world.clear_responses();
        world.respond(ok_200(payload.as_bytes()));
        let subject = world.subject(world.http(), APP_ID, Some(cache.path()));
        let log = Log::default();
        let _ = subject.start(&hash, None, &log);
        world.pump();
        assert_eq!(log.only().error, 0);
        subject.remove_download_dir();
    }

    // A range mismatch HTTP 416.
    {
        let payload = "mismatch-payload";
        let hash = sha256_hex(payload.as_bytes());
        put(
            &world.partial_file(cache.path(), APP_ID, &hash),
            "mismatch-prefix",
        );
        let factory = world.scripted(Script {
            response_code: Some(416),
            ..Script::new(ResumableDownloadResult {
                net_error: ERR_FAILED,
                invalidate_partial_file: true,
                ..Default::default()
            })
        });
        let subject = world.subject(factory, APP_ID, Some(cache.path()));
        let log = Log::default();
        let _ = subject.start(&hash, None, &log);
        world.pump();
        assert_eq!(log.only().error, 416);
    }

    let outcomes = "UpdateClient.UrlFetcherDownloader.ResumeOutcome";
    let mebibytes = "UpdateClient.UrlFetcherDownloader.ResumedBytes";
    assert_eq!(world.histograms.count(outcomes, 0), 1, "FreshDownload");
    assert_eq!(world.histograms.count(outcomes, 1), 1, "Resumed206");
    assert_eq!(world.histograms.count(outcomes, 2), 1, "Restarted200");
    assert_eq!(world.histograms.count(outcomes, 3), 1, "RangeMismatch416");
    assert_eq!(world.histograms.count(outcomes, 5), 1, "AlreadyComplete416");
    assert_eq!(world.histograms.total(outcomes), 5);
    assert_eq!(world.histograms.count(mebibytes, 2), 2);
    assert_eq!(world.histograms.total(mebibytes), 2);
}

#[test]
fn resume_outcome_cache_purged_and_unrecorded_cases() {
    let world = World::new();
    let hash = payload_hash();

    // A disk full error purges the cache: `kCachePurged`.
    {
        let cache = TempDir::new();
        put(&world.partial_file(cache.path(), APP_ID, &hash), "prefix");
        let factory = world.scripted(Script {
            response_code: Some(206),
            ..Script::new(ResumableDownloadResult {
                net_error: ERR_FILE_NO_SPACE,
                is_disk_full: true,
                ..Default::default()
            })
        });
        let subject = world.subject(factory, APP_ID, Some(cache.path()));
        let log = Log::default();
        let _ = subject.start(&hash, None, &log);
        world.pump();
    }

    // A late delete-cancel overrides the success: `kCachePurged`.
    {
        let cache = TempDir::new();
        put(&world.partial_file(cache.path(), APP_ID, &hash), PAYLOAD);
        let slot: Rc<RefCell<Option<CancelCallback>>> = Rc::new(RefCell::new(None));
        let late_cancel = {
            let slot = slot.clone();
            Rc::new(move || {
                let cancel = slot.borrow_mut().take();
                if let Some(cancel) = cancel {
                    cancel(CancelMode::DeletePartialDownload);
                }
            })
        };
        let factory = world.scripted(Script {
            response_code: Some(200),
            on_after: Some(late_cancel),
            ..Script::new(ResumableDownloadResult {
                net_error: OK,
                content_size: PAYLOAD.len() as i64,
                ..Default::default()
            })
        });
        let subject = world.subject(factory, APP_ID, Some(cache.path()));
        let log = Log::default();
        *slot.borrow_mut() = Some(subject.start(&hash, None, &log));
        world.pump();
    }

    // An HTTP 503 preserves the partial cache, and emits no `ResumeOutcome`.
    {
        let cache = TempDir::new();
        put(&world.partial_file(cache.path(), APP_ID, &hash), "prefix");
        world.clear_responses();
        world.respond(canned(Some("HTTP/1.1 503 Service Unavailable\r\n"), b""));
        let subject = world.subject(world.http(), APP_ID, Some(cache.path()));
        let log = Log::default();
        let _ = subject.start(&hash, None, &log);
        world.pump();
    }

    // A mid-stream network error keeps the prefix, and emits no
    // `ResumeOutcome` or `ResumedBytes`.
    for response_code in [200, 206, 416] {
        let cache = TempDir::new();
        put(&world.partial_file(cache.path(), APP_ID, &hash), "prefix");
        let factory = world.scripted(Script {
            response_code: Some(response_code),
            ..Script::new(ResumableDownloadResult {
                net_error: ERR_CONNECTION_RESET,
                ..Default::default()
            })
        });
        let subject = world.subject(factory, APP_ID, Some(cache.path()));
        let log = Log::default();
        let _ = subject.start(&hash, None, &log);
        world.pump();
    }

    // A `kKeepPartialDownload` cancel keeps the prefix, and emits nothing.
    for response_code in [206, 416] {
        let cache = TempDir::new();
        let content = if response_code == 416 {
            PAYLOAD
        } else {
            "prefix"
        };
        put(&world.partial_file(cache.path(), APP_ID, &hash), content);
        let slot: Rc<RefCell<Option<CancelCallback>>> = Rc::new(RefCell::new(None));
        let keep_cancel = {
            let slot = slot.clone();
            Rc::new(move || {
                let cancel = slot.borrow_mut().take();
                if let Some(cancel) = cancel {
                    cancel(CancelMode::KeepPartialDownload);
                }
            })
        };
        let (net_error, content_size) = if response_code == 416 {
            (OK, PAYLOAD.len() as i64)
        } else {
            (ERR_ABORTED, -1)
        };
        let factory = world.scripted(Script {
            response_code: Some(response_code),
            on_before: Some(keep_cancel),
            ..Script::new(ResumableDownloadResult {
                net_error,
                content_size,
                ..Default::default()
            })
        });
        let subject = world.subject(factory, APP_ID, Some(cache.path()));
        let log = Log::default();
        *slot.borrow_mut() = Some(subject.start(&hash, None, &log));
        world.pump();
        assert_eq!(code(CrxDownloaderError::Cancelled), log.only().error);
    }

    // A download without a cache root emits no `ResumeOutcome`.
    {
        world.clear_responses();
        world.respond(ok_200(PAYLOAD.as_bytes()));
        let subject = world.subject(world.http(), APP_ID, None);
        let log = Log::default();
        let _ = subject.start(&hash, None, &log);
        world.pump();
        assert_eq!(log.only().error, 0);
        subject.remove_download_dir();
    }

    let outcomes = "UpdateClient.UrlFetcherDownloader.ResumeOutcome";
    assert_eq!(world.histograms.count(outcomes, 4), 2, "CachePurged");
    assert_eq!(world.histograms.total(outcomes), 2);
    assert_eq!(
        world
            .histograms
            .total("UpdateClient.UrlFetcherDownloader.ResumedBytes"),
        0
    );
}
