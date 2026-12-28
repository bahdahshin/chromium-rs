// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Ports of `components/update_client/net/network_impl_unittest.cc`.
//!
//! The C++ tests drive a `network::TestURLLoaderFactory` and Mojo data pipes
//! on a mock-time task environment. Here the loader is [`FakeLoader`], which
//! follows the same events: a canned response is delivered from the queue of
//! [`Sequence`] after the request starts, and the test sends further events
//! through [`Attempt`]. The timers are [`FakeTimer`] on the mock clock of
//! [`Harness`]. The file writes run for real, in a temporary directory.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use chromium_base::time::Time;
use components_update_client_s1::network::{
    DownloadToFileCompleteCallback, DownloadToFileResumableCompleteCallback, NetworkFetcher,
    NetworkFetcherFactory, ProgressCallback, ResponseStartedCallback, ResumableDownloadResult,
};
use net_base_s1::registry_controlled_domain::RuleList;
use net_base_s2::net_error_list::{
    ERR_ABORTED, ERR_CONNECTION_RESET, ERR_CONTENT_LENGTH_MISMATCH, ERR_FILE_NOT_FOUND,
    ERR_HTTP_RESPONSE_CODE_FAILURE, ERR_INVALID_RESPONSE, ERR_NETWORK_CHANGED, ERR_TIMED_OUT, OK,
};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use url_parse_s1::{gurl, Url};
use url_s2::gurl::GURL;

use super::*;

const DOWNLOAD_URL: &str = "https://example.com/download.crx";
const TEST_URL: &str = "http://localhost/download/payload.bin";

// ---------------------------------------------------------------------------
// Test doubles for the headers, the URLs and the temporary directory.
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
/// block of `URLResponseHead.headers`: each line ends with a NUL byte, and the
/// block ends with one more.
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

/// The response code of a raw header block, or -1 without headers.
fn status_of(raw: Option<&str>) -> i32 {
    raw.map_or(-1, |lines| parse_headers(lines).response_code())
}

/// `TempDir`: a unique directory that is removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "update-client-network-impl-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temporary directory");
        TempDir(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct FakeDeps {
    sequence: Rc<Sequence>,
    clock: Rc<RefCell<Clock>>,
}

impl FetcherDeps for FakeDeps {
    fn sequence(&self) -> Rc<dyn SequencedRunner> {
        self.sequence.clone()
    }
    fn file_sequence(&self) -> Rc<dyn SequencedRunner> {
        self.sequence.clone()
    }
    fn new_timer(&self) -> Box<dyn OneShotTimer> {
        let state = Rc::new(RefCell::new(TimerState::default()));
        self.clock.borrow_mut().timers.push(state.clone());
        Box::new(FakeTimer {
            state,
            clock: self.clock.clone(),
        })
    }
    fn is_url_potentially_trustworthy(&self, url: &GURL) -> bool {
        url.scheme_is(b"https") || url.spec().starts_with(b"http://localhost")
    }
    fn site_for_cookies(&self, url: &GURL) -> SiteForCookies {
        SiteForCookies::from_url(&Url::default(), &RuleList::new(&[], &[]), url)
    }
}

// ---------------------------------------------------------------------------
// The sequence and the mock clock.
// ---------------------------------------------------------------------------

/// A sequence: the posted tasks run one at a time, when the test runs them.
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
    /// `RunUntilIdle()`: runs the tasks until none is left.
    fn run_until_idle(&self) {
        loop {
            let next = self.tasks.borrow_mut().pop_front();
            match next {
                Some(task) => task(),
                None => return,
            }
        }
    }
}

#[derive(Default)]
struct TimerState {
    deadline: Option<Duration>,
    delay: Duration,
    task: Option<Box<dyn FnOnce()>>,
}

#[derive(Default)]
struct Clock {
    now: Duration,
    timers: Vec<Rc<RefCell<TimerState>>>,
}

/// `base::OneShotTimer` on the mock clock.
struct FakeTimer {
    state: Rc<RefCell<TimerState>>,
    clock: Rc<RefCell<Clock>>,
}

impl OneShotTimer for FakeTimer {
    fn start(&mut self, delay: Duration, task: Box<dyn FnOnce()>) {
        let now = self.clock.borrow().now;
        let mut state = self.state.borrow_mut();
        state.delay = delay;
        state.deadline = Some(now + delay);
        state.task = Some(task);
    }
    fn reset(&mut self) {
        let now = self.clock.borrow().now;
        let mut state = self.state.borrow_mut();
        if state.task.is_some() {
            state.deadline = Some(now + state.delay);
        }
    }
    fn stop(&mut self) {
        let mut state = self.state.borrow_mut();
        state.deadline = None;
        state.task = None;
    }
    fn is_running(&self) -> bool {
        self.state.borrow().deadline.is_some()
    }
}

// ---------------------------------------------------------------------------
// The fake network: loaders, canned responses and recorded requests.
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct Canned {
    /// The raw header lines, or `None` for a response without headers.
    raw: Option<String>,
    body: Vec<u8>,
    net_error: i32,
}

struct RecordedRequest {
    url: String,
    method: &'static str,
    headers: BTreeMap<String, String>,
}

enum Mode {
    Unset,
    ToFile {
        path: PathBuf,
        complete: Option<Box<dyn FnOnce(LoaderState)>>,
        written: u64,
    },
    Stream {
        consumer: Option<Rc<dyn SimpleUrlLoaderStreamConsumer>>,
    },
    ToString {
        complete: Option<StringComplete>,
    },
}

/// One request of a loader, as the fake network sees it.
struct Core {
    url: GURL,
    url_spec: String,
    retries_left: i32,
    on_response_started: Option<ResponseStartedHook>,
    on_progress: Option<Rc<dyn Fn(u64)>>,
    mode: Mode,
    /// Set when the fetcher destroys its loader: no event happens after that.
    destroyed: bool,
    /// Set when the loader is consumed by `download_to_string`. Dropping the
    /// consumed loader does not cancel the request.
    detached: bool,
    /// The last response head: its raw headers and its content length.
    last_head: Option<(Option<String>, i64)>,
}

#[derive(Default)]
struct Net {
    sequence: Rc<Sequence>,
    canned: RefCell<Vec<(String, Canned)>>,
    /// Requests that have no canned response yet.
    waiting: RefCell<Vec<Rc<RefCell<Core>>>>,
    /// Every attempt in order. A retry is an attempt of the same loader.
    attempts: RefCell<Vec<Rc<RefCell<Core>>>>,
    requests: RefCell<Vec<RecordedRequest>>,
}

impl Net {
    fn lookup(&self, url: &str) -> Option<Canned> {
        self.canned
            .borrow()
            .iter()
            .find(|(canned_url, _)| canned_url == url)
            .map(|(_, canned)| canned.clone())
    }

    /// Starts a request: a canned response is delivered later, from the
    /// sequence. Without one, the request waits for `add_response`.
    fn start(self: &Rc<Self>, core: &Rc<RefCell<Core>>) {
        let url = core.borrow().url_spec.clone();
        match self.lookup(&url) {
            Some(canned) => {
                let net = self.clone();
                let core = core.clone();
                self.sequence
                    .post_task(Box::new(move || deliver(&net, &core, &canned)));
            }
            None => self.waiting.borrow_mut().push(core.clone()),
        }
    }
}

/// `network::TestURLLoaderFactory`, as a `SimpleUrlLoaderFactory`.
struct Factory(Rc<Net>);

impl SimpleUrlLoaderFactory for Factory {
    fn create(&self, request: DownloadRequest) -> Box<dyn SimpleUrlLoader> {
        let url_spec = String::from_utf8_lossy(request.url.spec()).into_owned();
        self.0.requests.borrow_mut().push(RecordedRequest {
            url: url_spec.clone(),
            method: request.method,
            headers: request.headers.clone(),
        });
        let core = Rc::new(RefCell::new(Core {
            url: request.url,
            url_spec,
            retries_left: 0,
            on_response_started: None,
            on_progress: None,
            mode: Mode::Unset,
            destroyed: false,
            detached: false,
            last_head: None,
        }));
        self.0.attempts.borrow_mut().push(core.clone());
        Box::new(FakeLoader {
            core,
            net: self.0.clone(),
        })
    }
}

/// The loader that the fetcher owns. Dropping it cancels the request.
/// The completion of a string download.
type StringComplete = Box<dyn FnOnce(Option<String>, LoaderState)>;

/// A cancel closure that the test keeps in a slot.
type Cancel = Box<dyn FnOnce()>;

struct FakeLoader {
    core: Rc<RefCell<Core>>,
    net: Rc<Net>,
}

impl Drop for FakeLoader {
    fn drop(&mut self) {
        if let Ok(mut core) = self.core.try_borrow_mut() {
            if !core.detached {
                core.destroyed = true;
            }
        }
    }
}

impl SimpleUrlLoader for FakeLoader {
    fn set_retry_options(&mut self, max_retries: i32) {
        self.core.borrow_mut().retries_left = max_retries;
    }
    fn set_allow_partial_results(&mut self, _allow_partial_results: bool) {}
    fn attach_string_for_upload(&mut self, _body: &str, _content_type: &str) {}
    fn set_on_response_started(&mut self, callback: ResponseStartedHook) {
        self.core.borrow_mut().on_response_started = Some(callback);
    }
    fn set_on_download_progress(&mut self, callback: Rc<dyn Fn(u64)>) {
        self.core.borrow_mut().on_progress = Some(callback);
    }
    fn download_to_string(
        self: Box<Self>,
        _max_size: usize,
        complete: Box<dyn FnOnce(Option<String>, LoaderState)>,
    ) {
        {
            let mut core = self.core.borrow_mut();
            core.mode = Mode::ToString {
                complete: Some(complete),
            };
            core.detached = true;
        }
        self.net.start(&self.core);
    }
    fn download_to_file(&mut self, file_path: &Path, complete: Box<dyn FnOnce(LoaderState)>) {
        // The loader creates the file, or truncates it.
        let _ = fs::File::create(file_path);
        self.core.borrow_mut().mode = Mode::ToFile {
            path: file_path.to_path_buf(),
            complete: Some(complete),
            written: 0,
        };
        self.net.start(&self.core);
    }
    fn download_as_stream(&mut self, consumer: Box<dyn SimpleUrlLoaderStreamConsumer>) {
        self.core.borrow_mut().mode = Mode::Stream {
            consumer: Some(Rc::from(consumer)),
        };
        self.net.start(&self.core);
    }
}

/// The state that the loader reports at the end: `NetError()` and
/// `GetContentSize()`, with the last response head.
fn loader_state(core: &Core, net_error: i32, content_size: i64) -> LoaderState {
    LoaderState {
        net_error,
        content_size,
        response_head: core
            .last_head
            .as_ref()
            .map(|(raw, content_length)| ResponseHead {
                headers: raw.as_deref().map(parse_headers),
                content_length: *content_length,
            }),
    }
}

fn is_destroyed(core: &Rc<RefCell<Core>>) -> bool {
    core.borrow().destroyed
}

/// Sends the response head, and runs the response-started hook once.
fn respond(core: &Rc<RefCell<Core>>, raw: Option<&str>, content_length: i64) {
    let (hook, url) = {
        let mut guard = core.borrow_mut();
        if guard.destroyed {
            return;
        }
        guard.last_head = Some((raw.map(str::to_owned), content_length));
        (guard.on_response_started.take(), guard.url.clone())
    };
    if let Some(hook) = hook {
        let head = ResponseHead {
            headers: raw.map(parse_headers),
            content_length,
        };
        hook(&url, &head);
    }
}

/// Writes body bytes to a file download, and reports the progress.
fn write_body(core: &Rc<RefCell<Core>>, data: &[u8]) {
    let progress = {
        let mut guard = core.borrow_mut();
        if guard.destroyed {
            return;
        }
        let inner = &mut *guard;
        let Mode::ToFile { path, written, .. } = &mut inner.mode else {
            return;
        };
        let mut file = OpenOptions::new()
            .append(true)
            .open(&*path)
            .expect("open the download file");
        file.write_all(data).expect("write the download file");
        *written += data.len() as u64;
        inner
            .on_progress
            .clone()
            .map(|progress| (progress, *written))
    };
    if let Some((progress, total)) = progress {
        progress(total);
    }
}

/// Ends a file download. A network change restarts the download from 0, as
/// the loader does while it has retries left.
fn complete_download(net: &Rc<Net>, core: &Rc<RefCell<Core>>, net_error: i32, content_size: i64) {
    let retry = {
        let mut guard = core.borrow_mut();
        if guard.destroyed {
            return;
        }
        let retry = guard.retries_left > 0
            && net_error == ERR_NETWORK_CHANGED
            && matches!(guard.mode, Mode::ToFile { .. });
        if retry {
            guard.retries_left -= 1;
            if let Mode::ToFile { path, written, .. } = &mut guard.mode {
                let _ = fs::File::create(&*path);
                *written = 0;
            }
        }
        retry
    };
    if retry {
        net.attempts.borrow_mut().push(core.clone());
        return;
    }
    let (complete, state) = {
        let mut guard = core.borrow_mut();
        let complete = match &mut guard.mode {
            Mode::ToFile { complete, .. } => complete.take(),
            _ => None,
        };
        let state = loader_state(&guard, net_error, content_size);
        (complete, state)
    };
    if let Some(complete) = complete {
        complete(state);
    }
}

/// Ends a stream. The consumer gets `OnComplete`.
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

/// Sends stream data to the consumer.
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

/// Delivers a canned response, as a `TestURLLoaderFactory` does after the
/// request starts. An HTTP error code fails the stream with
/// `ERR_HTTP_RESPONSE_CODE_FAILURE`, as `SimpleURLLoader` does.
fn deliver(net: &Rc<Net>, core: &Rc<RefCell<Core>>, canned: &Canned) {
    respond(core, canned.raw.as_deref(), canned.body.len() as i64);
    let stream = {
        let guard = core.borrow();
        match &guard.mode {
            Mode::Stream {
                consumer: Some(consumer),
            } => Some(consumer.clone()),
            _ => None,
        }
    };
    if let Some(consumer) = stream {
        if is_destroyed(core) {
            return;
        }
        let mut net_error = canned.net_error;
        if net_error == OK && status_of(canned.raw.as_deref()) >= 400 {
            net_error = ERR_HTTP_RESPONSE_CODE_FAILURE;
        }
        if canned.body.is_empty() {
            consumer.on_complete(net_error == OK, net_error);
        } else {
            // As the loader does, the completion comes after the consumer has
            // resumed from the data. A consumer that stopped sends none.
            let core = core.clone();
            consumer.on_data_received(
                &canned.body,
                Box::new(move || complete_stream(&core, net_error)),
            );
        }
        return;
    }
    let to_file = matches!(core.borrow().mode, Mode::ToFile { .. });
    if to_file {
        write_body(core, &canned.body);
        complete_download(net, core, canned.net_error, canned.body.len() as i64);
        return;
    }
    let complete = {
        let mut guard = core.borrow_mut();
        if guard.destroyed {
            return;
        }
        match &mut guard.mode {
            Mode::ToString { complete } => complete.take(),
            _ => None,
        }
    };
    if let Some(complete) = complete {
        let body =
            (canned.net_error == OK).then(|| String::from_utf8_lossy(&canned.body).into_owned());
        let state = {
            let guard = core.borrow();
            loader_state(&guard, canned.net_error, canned.body.len() as i64)
        };
        complete(body, state);
    }
}

/// Test handle of one attempt of a loader: the events that the C++ test
/// sends through `TestURLLoaderFactory::PendingRequest::client`.
#[derive(Clone)]
struct Attempt {
    net: Rc<Net>,
    core: Rc<RefCell<Core>>,
}

impl Attempt {
    /// `OnReceiveResponse` with the head.
    fn send_response(&self, raw: Option<&str>, content_length: i64) {
        respond(&self.core, raw, content_length);
    }

    /// `WriteAllData` on the body pipe.
    fn send_data(&self, data: &[u8]) {
        let is_stream = matches!(self.core.borrow().mode, Mode::Stream { .. });
        if is_stream {
            send_stream_data(&self.core, data);
        } else {
            write_body(&self.core, data);
        }
    }

    /// `OnComplete` with the net error and the decoded body length.
    fn complete(&self, net_error: i32, content_size: i64) {
        let is_stream = matches!(self.core.borrow().mode, Mode::Stream { .. });
        if is_stream {
            complete_stream(&self.core, net_error);
        } else {
            complete_download(&self.net, &self.core, net_error, content_size);
        }
    }

    /// `OnComplete` with `OK` and `body_bytes` of content.
    fn complete_ok(&self, body_bytes: i64) {
        self.complete(OK, body_bytes);
    }
}

/// The harness of one test: the mock clock, the sequence, the fake network
/// and a temporary directory.
struct Harness {
    temp: TempDir,
    sequence: Rc<Sequence>,
    clock: Rc<RefCell<Clock>>,
    net: Rc<Net>,
}

impl Harness {
    fn new() -> Self {
        let sequence = Rc::new(Sequence::default());
        let net = Rc::new(Net {
            sequence: sequence.clone(),
            ..Net::default()
        });
        Harness {
            temp: TempDir::new(),
            sequence,
            clock: Rc::new(RefCell::new(Clock::default())),
            net,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.temp.0.join(name)
    }

    fn deps(&self) -> Rc<dyn FetcherDeps> {
        Rc::new(FakeDeps {
            sequence: self.sequence.clone(),
            clock: self.clock.clone(),
        })
    }

    fn factory(&self) -> Rc<dyn SimpleUrlLoaderFactory> {
        Rc::new(Factory(self.net.clone()))
    }

    fn cookie_predicate(&self) -> SendCookiesPredicate {
        Rc::new(|_url: &GURL| false)
    }

    fn fetcher(&self) -> NetworkFetcherImpl {
        NetworkFetcherImpl::new(self.deps(), self.factory(), self.cookie_predicate())
    }

    fn chromium_fetcher(&self) -> Box<dyn NetworkFetcher> {
        NetworkFetcherChromiumFactory::new(self.deps(), self.factory(), self.cookie_predicate())
            .create()
            .expect("a fetcher")
    }

    /// `RunUntilIdle()`.
    fn run_until_idle(&self) {
        self.sequence.run_until_idle();
    }

    /// `FastForwardBy()`: runs each timer that is due, in order, with the
    /// tasks that it posts, and then moves the clock to the end.
    fn fast_forward_by(&self, delta: Duration) {
        let target = self.clock.borrow().now + delta;
        loop {
            let mut next: Option<(Duration, Rc<RefCell<TimerState>>)> = None;
            for timer in self.clock.borrow().timers.iter() {
                let state = timer.borrow();
                if let Some(deadline) = state.deadline {
                    if deadline <= target && next.as_ref().is_none_or(|(d, _)| deadline < *d) {
                        next = Some((deadline, timer.clone()));
                    }
                }
            }
            let Some((deadline, timer)) = next else {
                break;
            };
            self.clock.borrow_mut().now = deadline;
            let task = {
                let mut state = timer.borrow_mut();
                state.deadline = None;
                state.task.take()
            };
            if let Some(task) = task {
                task();
            }
            self.run_until_idle();
        }
        self.clock.borrow_mut().now = target;
    }

    /// `AddResponse()`: answers the requests for `url` that wait, and the
    /// requests that start later.
    fn add_response(&self, url: &str, raw: Option<&str>, body: &[u8]) {
        let canned = Canned {
            raw: raw.map(str::to_owned),
            body: body.to_vec(),
            net_error: OK,
        };
        self.net
            .canned
            .borrow_mut()
            .push((url.to_owned(), canned.clone()));
        let waiting: Vec<Rc<RefCell<Core>>> = {
            let mut waiting = self.net.waiting.borrow_mut();
            let (matching, rest): (Vec<_>, Vec<_>) = waiting
                .drain(..)
                .partition(|core| core.borrow().url_spec == url);
            *waiting = rest;
            matching
        };
        for core in waiting {
            let net = self.net.clone();
            let canned = canned.clone();
            self.sequence
                .post_task(Box::new(move || deliver(&net, &core, &canned)));
        }
    }

    /// `ClearResponses()`.
    fn clear_responses(&self) {
        self.net.canned.borrow_mut().clear();
    }

    /// `GetPendingRequest(i)`: the i-th attempt, if any.
    fn attempt(&self, index: usize) -> Option<Attempt> {
        self.net.attempts.borrow().get(index).map(|core| Attempt {
            net: self.net.clone(),
            core: core.clone(),
        })
    }

    /// `WaitForRequest()` and the first attempt.
    fn first_attempt(&self) -> Attempt {
        self.attempt(0).expect("a request was started")
    }

    fn requests(&self) -> Vec<(String, &'static str, BTreeMap<String, String>)> {
        self.net
            .requests
            .borrow()
            .iter()
            .map(|request| (request.url.clone(), request.method, request.headers.clone()))
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Callbacks that record their calls, as the C++ TestFuture does.
// ---------------------------------------------------------------------------

type Log<T> = Rc<RefCell<Vec<T>>>;

fn log<T>() -> Log<T> {
    Rc::new(RefCell::new(Vec::new()))
}

fn started_cb(log: &Log<(i32, i64)>) -> ResponseStartedCallback {
    let log = log.clone();
    Rc::new(move |code, length| log.borrow_mut().push((code, length)))
}

fn progress_cb(log: &Log<i64>) -> ProgressCallback {
    let log = log.clone();
    Rc::new(move |current| log.borrow_mut().push(current))
}

fn complete_cb(log: &Log<(i32, i64)>) -> DownloadToFileCompleteCallback {
    let log = log.clone();
    Box::new(move |net_error, content_size| log.borrow_mut().push((net_error, content_size)))
}

fn resumable_cb(log: &Log<ResumableDownloadResult>) -> DownloadToFileResumableCompleteCallback {
    let log = log.clone();
    Box::new(move |result| log.borrow_mut().push(result))
}

/// A download to a file: the callbacks and the cancel closure.
struct Download {
    cancel: Option<Box<dyn FnOnce()>>,
    started: Log<(i32, i64)>,
    progress: Log<i64>,
    completed: Log<(i32, i64)>,
}

fn start_download(h: &Harness, fetcher: &NetworkFetcherImpl, path: &Path) -> Download {
    let download = Download {
        cancel: None,
        started: log(),
        progress: log(),
        completed: log(),
    };
    let cancel = fetcher.download_to_file(
        &gurl(DOWNLOAD_URL),
        path,
        started_cb(&download.started),
        progress_cb(&download.progress),
        complete_cb(&download.completed),
    );
    h.run_until_idle();
    Download {
        cancel: Some(cancel),
        ..download
    }
}

/// A resumable download: the callbacks and the cancel closure.
struct Resumable {
    cancel: Option<Box<dyn FnOnce()>>,
    started: Log<(i32, i64)>,
    progress: Log<i64>,
    done: Log<ResumableDownloadResult>,
}

fn part_path(h: &Harness) -> PathBuf {
    h.path("payload.part")
}

fn start_resumable(h: &Harness, fetcher: &dyn NetworkFetcher, offset: i64) -> Resumable {
    let download = Resumable {
        cancel: None,
        started: log(),
        progress: log(),
        done: log(),
    };
    let cancel = fetcher.download_to_file_resumable(
        &gurl(TEST_URL),
        &part_path(h),
        offset,
        started_cb(&download.started),
        progress_cb(&download.progress),
        resumable_cb(&download.done),
    );
    h.run_until_idle();
    Resumable {
        cancel: Some(cancel),
        ..download
    }
}

/// `done.Take()`: the only result of a resumable download.
fn result_of(download: &Resumable) -> ResumableDownloadResult {
    *download
        .done
        .borrow()
        .last()
        .expect("the download completed")
}

fn read_file(path: &Path) -> String {
    fs::read_to_string(path).expect("read the file")
}

/// Sends the response head of a streaming download, as `SendStreamingHeaders`
/// does, and runs the tasks.
fn send_streaming_headers(h: &Harness, raw: Option<&str>, content_length: i64) {
    h.first_attempt().send_response(raw, content_length);
    h.run_until_idle();
}

// ---------------------------------------------------------------------------
// NetworkFetcherImplTest: downloads to a file.
// ---------------------------------------------------------------------------

#[test]
fn download_times_out_without_response() {
    let h = Harness::new();
    let fetcher = h.fetcher();
    let download = start_download(&h, &fetcher, &h.path("out.crx"));
    assert!(h.attempt(0).is_some());

    h.fast_forward_by(DOWNLOAD_NO_PROGRESS_TIMEOUT - Duration::from_secs(1));
    assert!(download.completed.borrow().is_empty());

    h.fast_forward_by(Duration::from_secs(1));
    assert_eq!(*download.completed.borrow(), vec![(ERR_TIMED_OUT, 0)]);
}

#[test]
fn download_times_out_after_response_started_stalls() {
    let h = Harness::new();
    let fetcher = h.fetcher();
    let download = start_download(&h, &fetcher, &h.path("out.crx"));
    let attempt = h.first_attempt();

    // Headers arrive after 10 minutes and reset the no-progress timer.
    h.fast_forward_by(Duration::from_secs(10 * 60));
    assert!(download.completed.borrow().is_empty());
    attempt.send_response(Some("HTTP/1.1 200 OK\r\n"), -1);
    h.run_until_idle();
    assert_eq!(download.started.borrow().first().map(|s| s.0), Some(200));

    // The body then stalls: still active at +14m59s, timed out at +15m.
    h.fast_forward_by(DOWNLOAD_NO_PROGRESS_TIMEOUT - Duration::from_secs(1));
    assert!(download.completed.borrow().is_empty());

    h.fast_forward_by(Duration::from_secs(1));
    assert_eq!(*download.completed.borrow(), vec![(ERR_TIMED_OUT, 0)]);
}

#[test]
fn download_progress_resets_timeout_and_succeeds() {
    let h = Harness::new();
    let fetcher = h.fetcher();
    let dest = h.path("out.crx");
    let download = start_download(&h, &fetcher, &dest);
    let attempt = h.first_attempt();

    attempt.send_response(Some("HTTP/1.1 200 OK\r\n"), -1);
    h.run_until_idle();
    assert_eq!(download.started.borrow().len(), 1);

    // Two chunks 10 minutes apart: more than the window in total, but not
    // between two updates.
    h.fast_forward_by(Duration::from_secs(10 * 60));
    attempt.send_data(b"abcde");
    h.run_until_idle();
    assert_eq!(download.progress.borrow().last(), Some(&5));
    assert!(download.completed.borrow().is_empty());

    h.fast_forward_by(Duration::from_secs(10 * 60));
    attempt.send_data(b"fghij");
    h.run_until_idle();
    assert_eq!(download.progress.borrow().last(), Some(&10));
    assert!(download.completed.borrow().is_empty());

    h.fast_forward_by(Duration::from_secs(10 * 60));
    assert!(download.completed.borrow().is_empty());

    attempt.complete_ok(10);
    h.run_until_idle();
    assert_eq!(*download.completed.borrow(), vec![(OK, 10)]);
    assert_eq!(read_file(&dest), "abcdefghij");
}

#[test]
fn download_times_out_after_partial_progress_stalls() {
    let h = Harness::new();
    let fetcher = h.fetcher();
    let download = start_download(&h, &fetcher, &h.path("out.crx"));
    let attempt = h.first_attempt();

    attempt.send_response(Some("HTTP/1.1 200 OK\r\n"), -1);
    h.run_until_idle();
    attempt.send_data(b"abcde");
    h.run_until_idle();
    assert_eq!(download.progress.borrow().last(), Some(&5));

    h.fast_forward_by(DOWNLOAD_NO_PROGRESS_TIMEOUT - Duration::from_secs(1));
    assert!(download.completed.borrow().is_empty());

    h.fast_forward_by(Duration::from_secs(1));
    assert_eq!(
        download.completed.borrow().first().map(|c| c.0),
        Some(ERR_TIMED_OUT)
    );
}

#[test]
fn non_monotonic_progress_on_network_change_retry_resets_timeout() {
    let h = Harness::new();
    let fetcher = h.fetcher();
    let dest = h.path("out.crx");
    let download = start_download(&h, &fetcher, &dest);
    let attempt0 = h.first_attempt();

    // The first attempt transfers 10 bytes, then fails with
    // ERR_NETWORK_CHANGED after 10 minutes. The loader retries from 0 without
    // a new response-started callback.
    attempt0.send_response(Some("HTTP/1.1 200 OK\r\n"), -1);
    h.run_until_idle();
    attempt0.send_data(b"0123456789");
    h.run_until_idle();
    assert_eq!(download.progress.borrow().last(), Some(&10));

    h.fast_forward_by(Duration::from_secs(10 * 60));
    attempt0.complete(ERR_NETWORK_CHANGED, 0);
    h.run_until_idle();

    let attempt1 = h.attempt(1).expect("the retry");
    attempt1.send_response(Some("HTTP/1.1 200 OK\r\n"), -1);
    h.run_until_idle();

    // The retry delivers 4 bytes, fewer than before. That must still reset
    // the timer, so 10 more minutes do not time out.
    attempt1.send_data(b"abcd");
    h.run_until_idle();
    assert_eq!(download.progress.borrow().last(), Some(&4));

    h.fast_forward_by(Duration::from_secs(10 * 60));
    assert!(download.completed.borrow().is_empty());

    attempt1.send_data(b"efgh");
    h.run_until_idle();
    assert_eq!(download.progress.borrow().last(), Some(&8));

    attempt1.complete_ok(8);
    h.run_until_idle();
    assert_eq!(*download.completed.borrow(), vec![(OK, 8)]);
    assert_eq!(read_file(&dest), "abcdefgh");
}

#[test]
fn cancel_before_timeout_prevents_timeout() {
    let h = Harness::new();
    let fetcher = h.fetcher();
    let mut download = start_download(&h, &fetcher, &h.path("out.crx"));
    assert!(h.attempt(0).is_some());

    (download.cancel.take().expect("a cancel closure"))();
    h.run_until_idle();
    assert_eq!(*download.completed.borrow(), vec![(ERR_ABORTED, 0)]);

    // Advancing past the timeout must not complete the download again.
    h.fast_forward_by(DOWNLOAD_NO_PROGRESS_TIMEOUT + Duration::from_secs(60));
    assert_eq!(download.completed.borrow().len(), 1);
}

#[test]
fn can_reuse_fetcher_after_timeout() {
    let h = Harness::new();
    let fetcher = h.fetcher();
    let mut first = start_download(&h, &fetcher, &h.path("out1.crx"));
    assert!(h.attempt(0).is_some());

    h.fast_forward_by(DOWNLOAD_NO_PROGRESS_TIMEOUT);
    assert_eq!(*first.completed.borrow(), vec![(ERR_TIMED_OUT, 0)]);

    // The stale cancel closure after the timeout does nothing.
    (first.cancel.take().expect("a cancel closure"))();
    h.run_until_idle();
    assert_eq!(first.completed.borrow().len(), 1);

    // A later download on the same fetcher succeeds.
    let dest2 = h.path("out2.crx");
    let second = start_download(&h, &fetcher, &dest2);
    let attempt1 = h.attempt(1).expect("the second request");
    attempt1.send_response(Some("HTTP/1.1 200 OK\r\n"), -1);
    h.run_until_idle();
    attempt1.send_data(b"ok");
    h.run_until_idle();
    attempt1.complete_ok(2);
    h.run_until_idle();

    assert_eq!(second.started.borrow().len(), 1);
    assert_eq!(*second.completed.borrow(), vec![(OK, 2)]);
}

// ---------------------------------------------------------------------------
// NetworkFetcherImplResumableTest: downloads as a stream.
// ---------------------------------------------------------------------------

#[test]
fn keeps_partial_file_on_cancel() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    let mut download = start_resumable(&h, fetcher.as_ref(), 0);
    send_streaming_headers(&h, Some("HTTP/1.1 200 OK\r\n"), 64);

    let chunk = b"partial-bytes";
    h.first_attempt().send_data(chunk);
    h.run_until_idle();
    assert_eq!(
        download.progress.borrow().last(),
        Some(&(chunk.len() as i64))
    );

    (download.cancel.take().expect("a cancel closure"))();
    h.run_until_idle();
    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_ABORTED);
    assert_eq!(result.content_size, chunk.len() as i64);
    assert!(!result.invalidate_partial_file);
    assert_eq!(read_file(&part_path(&h)), "partial-bytes");
}

#[test]
fn no_range_header_when_initial_offset_is_zero() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    h.add_response(TEST_URL, Some("HTTP/1.1 200 OK\r\n"), b"payload");
    let download = start_resumable(&h, fetcher.as_ref(), 0);
    assert_eq!(result_of(&download).net_error, OK);

    let requests = h.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].2.get("Range"), None);
}

#[test]
fn appends_on_206() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix-").expect("write");
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 7-11/12\r\n"),
        b"world",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 7);

    let requests = h.requests();
    assert_eq!(
        requests[0].2.get("Range").map(String::as_str),
        Some("bytes=7-")
    );
    let result = result_of(&download);
    assert_eq!(result.net_error, OK);
    assert_eq!(result.content_size, 5);
    assert_eq!(read_file(&part_path(&h)), "prefix-world");
}

#[test]
fn truncates_on_200() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "stale-prefix").expect("write");
    h.add_response(TEST_URL, Some("HTTP/1.1 200 OK\r\n"), b"fresh");
    let download = start_resumable(&h, fetcher.as_ref(), 12);

    let result = result_of(&download);
    assert_eq!(result.net_error, OK);
    assert_eq!(result.content_size, 5);
    assert_eq!(read_file(&part_path(&h)), "fresh");
}

#[test]
fn keeps_file_on_http_error() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix").expect("write");
    h.add_response(TEST_URL, Some("HTTP/1.1 503 Service Unavailable\r\n"), b"");
    let download = start_resumable(&h, fetcher.as_ref(), 6);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_HTTP_RESPONSE_CODE_FAILURE);
    assert!(!result.invalidate_partial_file);
    assert_eq!(read_file(&part_path(&h)), "prefix");
}

#[test]
fn keeps_file_on_unexpected_2xx() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix").expect("write");
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 203 Non-Authoritative Information\r\n"),
        b"portal",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 6);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_HTTP_RESPONSE_CODE_FAILURE);
    assert!(!result.invalidate_partial_file);
    assert_eq!(read_file(&part_path(&h)), "prefix");
}

#[test]
fn keeps_file_on_headerless_response() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix").expect("write");
    let download = start_resumable(&h, fetcher.as_ref(), 6);
    send_streaming_headers(&h, None, -1);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_HTTP_RESPONSE_CODE_FAILURE);
    assert!(!result.invalidate_partial_file);
    assert_eq!(read_file(&part_path(&h)), "prefix");
}

#[test]
fn invalidates_on_content_range_mismatch() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix").expect("write");
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 2-5/10\r\n"),
        b"bad",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 6);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_INVALID_RESPONSE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn invalidates_on_206_with_unknown_instance_length() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix-").expect("write");
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 7-11/*\r\n"),
        b"world",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 7);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_INVALID_RESPONSE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn invalidates_on_206_when_initial_offset_is_zero() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 0-3/10\r\n"),
        b"data",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 0);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_INVALID_RESPONSE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn short_206_fails_and_keeps_partial_file() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix-").expect("write");
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 7-9/12\r\n"),
        b"wor",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 7);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_CONTENT_LENGTH_MISMATCH);
    assert_eq!(result.content_size, 3);
    assert!(!result.invalidate_partial_file);
    assert_eq!(read_file(&part_path(&h)), "prefix-wor");
}

#[test]
fn long_206_fails_and_invalidates() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix-").expect("write");
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 7-9/10\r\n"),
        b"world",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 7);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_INVALID_RESPONSE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn range_416_with_matching_content_range_succeeds() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix").expect("write");
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */6\r\n"),
        b"",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 6);

    let result = result_of(&download);
    assert_eq!(result.net_error, OK);
    assert_eq!(result.content_size, 0);
    assert!(!result.invalidate_partial_file);
    assert_eq!(read_file(&part_path(&h)), "prefix");
}

#[test]
fn range_416_with_mismatched_content_range_invalidates() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix").expect("write");
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */4\r\n"),
        b"",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 6);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_HTTP_RESPONSE_CODE_FAILURE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn range_416_with_missing_content_range_invalidates() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix").expect("write");
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 416 Range Not Satisfiable\r\n"),
        b"",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 6);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_HTTP_RESPONSE_CODE_FAILURE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn network_error_mid_body_keeps_partial_file() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    let download = start_resumable(&h, fetcher.as_ref(), 0);
    send_streaming_headers(&h, Some("HTTP/1.1 200 OK\r\n"), 64);

    let partial = b"partial-body";
    h.first_attempt().send_data(partial);
    h.run_until_idle();
    assert_eq!(
        download.progress.borrow().last(),
        Some(&(partial.len() as i64))
    );

    h.first_attempt().complete(ERR_CONNECTION_RESET, 0);
    h.run_until_idle();
    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_CONNECTION_RESET);
    assert_eq!(result.content_size, partial.len() as i64);
    assert!(!result.invalidate_partial_file);
    assert_eq!(read_file(&part_path(&h)), "partial-body");
}

#[test]
fn open_for_append_missing_file_invalidates() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 6-10/11\r\n"),
        b"world",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 6);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_FILE_NOT_FOUND);
    assert!(result.invalidate_partial_file);
}

#[test]
fn open_for_append_wrong_length_invalidates() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "abc").expect("write");
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 6-10/11\r\n"),
        b"world",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 6);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_INVALID_RESPONSE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn cancel_before_data_deletes_empty_file() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    let mut download = start_resumable(&h, fetcher.as_ref(), 0);
    send_streaming_headers(&h, Some("HTTP/1.1 200 OK\r\n"), -1);
    assert_eq!(download.started.borrow().last().map(|s| s.0), Some(200));

    (download.cancel.take().expect("a cancel closure"))();
    h.run_until_idle();
    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_ABORTED);
    assert_eq!(result.content_size, 0);
    assert!(!part_path(&h).exists());
}

#[test]
fn cancel_before_data_on_200_resume_deletes_file() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix").expect("write");
    let mut download = start_resumable(&h, fetcher.as_ref(), 6);
    send_streaming_headers(&h, Some("HTTP/1.1 200 OK\r\n"), -1);
    assert_eq!(download.started.borrow().last().map(|s| s.0), Some(200));

    (download.cancel.take().expect("a cancel closure"))();
    h.run_until_idle();
    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_ABORTED);
    assert_eq!(result.content_size, 0);
    assert!(!part_path(&h).exists());
}

#[test]
fn allows_empty_200_response() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    h.add_response(TEST_URL, Some("HTTP/1.1 200 OK\r\n"), b"");
    let download = start_resumable(&h, fetcher.as_ref(), 0);

    let result = result_of(&download);
    assert_eq!(result.net_error, OK);
    assert_eq!(result.content_size, 0);
    assert!(part_path(&h).exists());
    assert_eq!(read_file(&part_path(&h)), "");
}

#[test]
fn destroy_fetcher_mid_download() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    let download = start_resumable(&h, fetcher.as_ref(), 0);
    send_streaming_headers(&h, Some("HTTP/1.1 200 OK\r\n"), 64);

    h.first_attempt().send_data(b"hello");
    h.run_until_idle();
    assert_eq!(download.progress.borrow().last(), Some(&5));

    drop(fetcher);
    h.run_until_idle();
    assert!(download.done.borrow().is_empty());
    assert_eq!(read_file(&part_path(&h)), "hello");
}

#[test]
fn destroy_fetcher_before_data_deletes_empty_file() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    let download = start_resumable(&h, fetcher.as_ref(), 0);
    send_streaming_headers(&h, Some("HTTP/1.1 200 OK\r\n"), 64);
    assert_eq!(download.started.borrow().last().map(|s| s.0), Some(200));

    drop(fetcher);
    h.run_until_idle();
    assert!(download.done.borrow().is_empty());
    assert!(!part_path(&h).exists());
}

#[test]
fn cancel_from_response_started_callback() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    h.add_response(TEST_URL, Some("HTTP/1.1 200 OK\r\n"), b"payload");

    // The response-started callback cancels the download it belongs to.
    let cancel: Rc<RefCell<Option<Cancel>>> = Rc::new(RefCell::new(None));
    let started_cancel = cancel.clone();
    let done = log();
    let started: ResponseStartedCallback = Rc::new(move |_code, _length| {
        if let Some(cancel) = started_cancel.borrow_mut().take() {
            cancel();
        }
    });
    let download_cancel = fetcher.download_to_file_resumable(
        &gurl(TEST_URL),
        &part_path(&h),
        0,
        started,
        Rc::new(|_| {}),
        resumable_cb(&done),
    );
    *cancel.borrow_mut() = Some(download_cancel);
    h.run_until_idle();

    assert_eq!(done.borrow().last().map(|r| r.net_error), Some(ERR_ABORTED));
}

#[test]
fn cancel_from_progress_callback() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    h.add_response(TEST_URL, Some("HTTP/1.1 200 OK\r\n"), b"payload");

    let cancel: Rc<RefCell<Option<Cancel>>> = Rc::new(RefCell::new(None));
    let progress_cancel = cancel.clone();
    let progress: ProgressCallback = Rc::new(move |_current| {
        if let Some(cancel) = progress_cancel.borrow_mut().take() {
            cancel();
        }
    });
    let done = log();
    let download_cancel = fetcher.download_to_file_resumable(
        &gurl(TEST_URL),
        &part_path(&h),
        0,
        Rc::new(|_, _| {}),
        progress,
        resumable_cb(&done),
    );
    *cancel.borrow_mut() = Some(download_cancel);
    h.run_until_idle();

    assert_eq!(done.borrow().last().map(|r| r.net_error), Some(ERR_ABORTED));
}

#[test]
fn stale_cancel_closure_does_not_cancel_next_download() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    h.add_response(TEST_URL, Some("HTTP/1.1 200 OK\r\n"), b"first");
    let first = start_resumable(&h, fetcher.as_ref(), 0);
    assert_eq!(result_of(&first).net_error, OK);

    h.clear_responses();
    let second = start_resumable(&h, fetcher.as_ref(), 0);
    let mut first_cancel = first.cancel;
    (first_cancel.take().expect("a cancel closure"))();

    h.add_response(TEST_URL, Some("HTTP/1.1 200 OK\r\n"), b"second");
    h.run_until_idle();
    let second_result = result_of(&second);
    assert_eq!(second_result.net_error, OK);
    assert_eq!(read_file(&part_path(&h)), "second");
}

#[test]
fn resumable_download_times_out_without_response() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    let download = start_resumable(&h, fetcher.as_ref(), 0);
    assert!(h.attempt(0).is_some());

    h.fast_forward_by(DOWNLOAD_NO_PROGRESS_TIMEOUT - Duration::from_secs(1));
    assert!(download.done.borrow().is_empty());

    h.fast_forward_by(Duration::from_secs(1));
    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_TIMED_OUT);
    assert_eq!(result.content_size, 0);
    assert!(!result.invalidate_partial_file);
}

#[test]
fn resumable_download_times_out_after_headers_deletes_empty_file() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    let download = start_resumable(&h, fetcher.as_ref(), 0);

    h.fast_forward_by(Duration::from_secs(10 * 60));
    assert!(download.done.borrow().is_empty());

    send_streaming_headers(&h, Some("HTTP/1.1 200 OK\r\n"), 64);
    assert_eq!(download.started.borrow().last().map(|s| s.0), Some(200));

    h.fast_forward_by(DOWNLOAD_NO_PROGRESS_TIMEOUT - Duration::from_secs(1));
    assert!(download.done.borrow().is_empty());

    h.fast_forward_by(Duration::from_secs(1));
    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_TIMED_OUT);
    assert_eq!(result.content_size, 0);
    assert!(!part_path(&h).exists());
}

#[test]
fn resumable_download_times_out_mid_body_keeps_partial_file() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    let download = start_resumable(&h, fetcher.as_ref(), 0);
    send_streaming_headers(&h, Some("HTTP/1.1 200 OK\r\n"), 64);

    h.fast_forward_by(Duration::from_secs(10 * 60));
    assert!(download.done.borrow().is_empty());

    let partial = b"partial-body";
    h.first_attempt().send_data(partial);
    h.run_until_idle();
    assert_eq!(
        download.progress.borrow().last(),
        Some(&(partial.len() as i64))
    );

    h.fast_forward_by(DOWNLOAD_NO_PROGRESS_TIMEOUT - Duration::from_secs(1));
    assert!(download.done.borrow().is_empty());

    h.fast_forward_by(Duration::from_secs(1));
    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_TIMED_OUT);
    assert_eq!(result.content_size, partial.len() as i64);
    assert!(!result.invalidate_partial_file);
    assert_eq!(read_file(&part_path(&h)), "partial-body");
}

#[test]
fn range_416_with_missing_file_invalidates() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */6\r\n"),
        b"",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 6);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_FILE_NOT_FOUND);
    assert!(result.invalidate_partial_file);
}

#[test]
fn range_416_with_wrong_file_length_invalidates() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "abc").expect("write");
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */6\r\n"),
        b"",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 6);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_INVALID_RESPONSE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn range_416_with_non_empty_error_body_reports_zero_content_length() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix").expect("write");
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */6\r\n"),
        b"error body from server",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 6);

    assert_eq!(download.started.borrow().last(), Some(&(416, 0)));
    let result = result_of(&download);
    assert_eq!(result.net_error, OK);
    assert_eq!(result.content_size, 0);
    assert!(!result.invalidate_partial_file);
    assert_eq!(read_file(&part_path(&h)), "prefix");
}

#[test]
fn range_416_when_initial_offset_is_zero_invalidates() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */0\r\n"),
        b"",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 0);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_HTTP_RESPONSE_CODE_FAILURE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn duplicate_content_range_on_416_invalidates() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix").expect("write");
    h.add_response(
        TEST_URL,
        Some(
            "HTTP/1.1 416 Range Not Satisfiable\r\nContent-Range: bytes */6\r\n\
             Content-Range: bytes */10\r\n",
        ),
        b"",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 6);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_HTTP_RESPONSE_CODE_FAILURE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn duplicate_content_range_on_206_invalidates() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix-").expect("write");
    h.add_response(
        TEST_URL,
        Some(
            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 7-11/12\r\n\
             Content-Range: bytes 7-10/11\r\n",
        ),
        b"world",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 7);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_INVALID_RESPONSE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn mismatched_206_range_length_and_body_invalidates() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix-").expect("write");
    h.add_response(
        TEST_URL,
        Some("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 7-9/12\r\n"),
        b"world",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 7);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_INVALID_RESPONSE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn oversized_206_stream_exceeding_range_length_invalidates() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix-").expect("write");
    let download = start_resumable(&h, fetcher.as_ref(), 7);
    send_streaming_headers(
        &h,
        Some("HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 7-9/12\r\n"),
        -1,
    );
    h.first_attempt().send_data(b"world");
    h.run_until_idle();

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_INVALID_RESPONSE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn partial_206_with_non_identity_content_encoding_invalidates() {
    let h = Harness::new();
    let fetcher = h.chromium_fetcher();
    fs::write(part_path(&h), "prefix-").expect("write");
    h.add_response(
        TEST_URL,
        Some(
            "HTTP/1.1 206 Partial Content\r\nContent-Range: bytes 7-11/12\r\n\
             Content-Encoding: gzip\r\n",
        ),
        b"world",
    );
    let download = start_resumable(&h, fetcher.as_ref(), 7);

    let result = result_of(&download);
    assert_eq!(result.net_error, ERR_INVALID_RESPONSE);
    assert!(result.invalidate_partial_file);
}

#[test]
fn destroy_fetcher_in_response_started_callback() {
    let h = Harness::new();
    let fetcher: Rc<RefCell<Option<Box<dyn NetworkFetcher>>>> =
        Rc::new(RefCell::new(Some(h.chromium_fetcher())));
    h.add_response(TEST_URL, Some("HTTP/1.1 200 OK\r\n"), b"payload");

    let destroy = fetcher.clone();
    let started: ResponseStartedCallback = Rc::new(move |_code, _length| {
        destroy.borrow_mut().take();
    });
    let completed = log();
    let guard = fetcher.borrow();
    let download = guard
        .as_ref()
        .expect("a fetcher")
        .download_to_file_resumable(
            &gurl(TEST_URL),
            &part_path(&h),
            0,
            started,
            Rc::new(|_| {}),
            resumable_cb(&completed),
        );
    drop(guard);
    h.run_until_idle();
    drop(download);

    assert!(fetcher.borrow().is_none());
    assert!(completed.borrow().is_empty());
    assert!(!part_path(&h).exists());
}

#[test]
fn destroy_fetcher_in_progress_callback() {
    let h = Harness::new();
    let fetcher: Rc<RefCell<Option<Box<dyn NetworkFetcher>>>> =
        Rc::new(RefCell::new(Some(h.chromium_fetcher())));
    h.add_response(TEST_URL, Some("HTTP/1.1 200 OK\r\n"), b"payload");

    let destroy = fetcher.clone();
    let progress: ProgressCallback = Rc::new(move |_current| {
        destroy.borrow_mut().take();
    });
    let completed = log();
    let guard = fetcher.borrow();
    let download = guard
        .as_ref()
        .expect("a fetcher")
        .download_to_file_resumable(
            &gurl(TEST_URL),
            &part_path(&h),
            0,
            Rc::new(|_, _| {}),
            progress,
            resumable_cb(&completed),
        );
    drop(guard);
    h.run_until_idle();
    drop(download);

    assert!(fetcher.borrow().is_none());
    assert!(completed.borrow().is_empty());
}

#[test]
fn destroy_fetcher_and_start_next_download_in_complete_callback() {
    let h = Harness::new();
    let fetcher: Rc<RefCell<Option<Box<dyn NetworkFetcher>>>> =
        Rc::new(RefCell::new(Some(h.chromium_fetcher())));
    h.add_response(TEST_URL, Some("HTTP/1.1 200 OK\r\n"), b"first");

    // The complete callback starts the next download on the same fetcher.
    let second_done = log();
    let next_done = second_done.clone();
    let next_fetcher = fetcher.clone();
    let next_handle = h.net.clone();
    let part = part_path(&h);
    let first_done: DownloadToFileResumableCompleteCallback = Box::new(move |first_result| {
        assert_eq!(first_result.net_error, OK);
        next_handle.canned.borrow_mut().clear();
        let guard = next_fetcher.borrow();
        let fetcher = guard.as_ref().expect("a fetcher");
        next_handle.canned.borrow_mut().push((
            TEST_URL.to_owned(),
            Canned {
                raw: Some("HTTP/1.1 200 OK\r\n".to_owned()),
                body: b"second".to_vec(),
                net_error: OK,
            },
        ));
        let _ = fetcher.download_to_file_resumable(
            &gurl(TEST_URL),
            &part,
            0,
            Rc::new(|_, _| {}),
            Rc::new(|_| {}),
            resumable_cb(&next_done),
        );
    });
    let guard = fetcher.borrow();
    let _first_cancel = guard
        .as_ref()
        .expect("a fetcher")
        .download_to_file_resumable(
            &gurl(TEST_URL),
            &part_path(&h),
            0,
            Rc::new(|_, _| {}),
            Rc::new(|_| {}),
            first_done,
        );
    drop(guard);
    h.run_until_idle();

    assert_eq!(second_done.borrow().last().map(|r| r.net_error), Some(OK));
    assert_eq!(read_file(&part_path(&h)), "second");

    // Destroying the fetcher directly from the complete callback is safe.
    let destroy_fetcher = fetcher.clone();
    let destroy: DownloadToFileResumableCompleteCallback = Box::new(move |result| {
        assert_eq!(result.net_error, OK);
        destroy_fetcher.borrow_mut().take();
    });
    let guard = fetcher.borrow();
    let _ = guard
        .as_ref()
        .expect("a fetcher")
        .download_to_file_resumable(
            &gurl(TEST_URL),
            &part_path(&h),
            0,
            Rc::new(|_, _| {}),
            Rc::new(|_| {}),
            destroy,
        );
    drop(guard);
    h.add_response(TEST_URL, Some("HTTP/1.1 200 OK\r\n"), b"third");
    h.run_until_idle();
    assert!(fetcher.borrow().is_none());
}
