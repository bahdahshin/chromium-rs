// Copyright 2019 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/update_client/net/network_impl.{h,cc}`.
//!
//! The C++ class drives `network::SimpleURLLoader` on the Mojo network
//! service, and posts file writes to a `base::SequenceBound` of
//! `ResumableFileWriter`. This crate does not contain that loader, so the
//! loader is the trait [`SimpleUrlLoader`], created by a
//! [`SimpleUrlLoaderFactory`]. The sequences and the no-progress timers are
//! the traits [`SequencedRunner`] and [`OneShotTimer`], and the caller supplies
//! them in [`FetcherDeps`].
//!
//! Contract of the loader traits: the loader never runs a callback inside the
//! method that starts the transfer, and a callback may drop the loader that
//! calls it, so the loader must not touch itself after it has called one.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::rc::{Rc, Weak};
use std::time::Duration;

use components_update_client_s1::net::resumable_file_writer::{CloseReason, ResumableFileWriter};
use components_update_client_s1::network::{
    DownloadToFileCompleteCallback, DownloadToFileResumableCompleteCallback, NetworkFetcher,
    NetworkFetcherFactory, PostRequestCompleteCallback, ProgressCallback, ResponseStartedCallback,
    ResumableDownloadResult, HEADER_ETAG, HEADER_X_CUP_SERVER_PROOF, HEADER_X_RETRY_AFTER,
};
use net_base_s2::net_error_list::{
    ERR_ABORTED, ERR_CONTENT_LENGTH_MISMATCH, ERR_HTTP_RESPONSE_CODE_FAILURE, ERR_INVALID_RESPONSE,
    ERR_TIMED_OUT, OK,
};
use net_cookies_s2::site_for_cookies::SiteForCookies;
use net_http_s1::http_response_headers::{HttpResponseHeaders, CONTENT_RANGE};
use url_s2::gurl::GURL;

/// `NetworkFetcherImpl::kDownloadNoProgressTimeout`: 15 minutes.
pub const DOWNLOAD_NO_PROGRESS_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// `NetworkFetcherImpl::kMaxRetriesOnNetworkChange`.
pub const MAX_RETRIES_ON_NETWORK_CHANGE: i32 = 3;

const MAX_RESPONSE_SIZE: usize = 1024 * 1024;
const HTTP_OK: i32 = 200;
const HTTP_PARTIAL_CONTENT: i32 = 206;
const HTTP_REQUESTED_RANGE_NOT_SATISFIABLE: i32 = 416;

/// The callback that a loader runs when the response starts: the final URL and
/// the response head.
pub type ResponseStartedHook = Box<dyn FnOnce(&GURL, &ResponseHead)>;

/// `SendCookiesPredicate`: whether cookies may be sent to a URL.
pub type SendCookiesPredicate = Rc<dyn Fn(&GURL) -> bool>;

/// A sequence of `base::SequencedTaskRunner`: tasks posted to it run one at a
/// time, in the order they were posted, and never on the caller's stack.
pub trait SequencedRunner {
    fn post_task(&self, task: Box<dyn FnOnce()>);
}

/// `base::OneShotTimer`. Reset restarts the task that was given to `start`,
/// with the same delay.
pub trait OneShotTimer {
    fn start(&mut self, delay: Duration, task: Box<dyn FnOnce()>);
    fn reset(&mut self);
    fn stop(&mut self);
    fn is_running(&self) -> bool;
}

/// What the fetcher needs from its surroundings.
pub trait FetcherDeps {
    /// The sequence that the fetcher and its callbacks run on.
    fn sequence(&self) -> Rc<dyn SequencedRunner>;
    /// The sequence of the file writes (`kTaskTraits` in C++).
    fn file_sequence(&self) -> Rc<dyn SequencedRunner>;
    fn new_timer(&self) -> Box<dyn OneShotTimer>;
    /// `net::IsUrlPotentiallyTrustworthy`.
    fn is_url_potentially_trustworthy(&self, url: &GURL) -> bool;
    /// `net::SiteForCookies::FromUrl`.
    fn site_for_cookies(&self, url: &GURL) -> SiteForCookies;
}

/// The request that the fetcher gives to a loader: the parts of
/// `network::ResourceRequest` that this file sets.
pub struct DownloadRequest {
    pub url: GURL,
    /// `"GET"` or `"POST"`.
    pub method: &'static str,
    pub headers: BTreeMap<String, String>,
    /// `net::LOAD_DISABLE_CACHE`.
    pub load_disable_cache: bool,
    /// `credentials_mode = kOmit`. Otherwise `site_for_cookies` is set.
    pub omit_credentials: bool,
    pub site_for_cookies: Option<SiteForCookies>,
}

/// `network::mojom::URLResponseHead`, the parts that this file reads.
pub struct ResponseHead {
    /// `nullptr` when the response had no headers.
    pub headers: Option<HttpResponseHeaders>,
    pub content_length: i64,
}

impl ResponseHead {
    /// `response_head.headers ? headers->response_code() : -1`.
    pub fn response_code(&self) -> i32 {
        self.headers
            .as_ref()
            .map_or(-1, |headers| headers.response_code())
    }
}

/// What the loader reports when a transfer ends: `NetError()`,
/// `GetContentSize()` and `ResponseInfo()`.
pub struct LoaderState {
    pub net_error: i32,
    pub content_size: i64,
    pub response_head: Option<ResponseHead>,
}

/// The parts of `network::SimpleURLLoader` that the fetcher calls.
pub trait SimpleUrlLoader {
    /// `SetRetryOptions(max_retries, RETRY_ON_NETWORK_CHANGE)`.
    fn set_retry_options(&mut self, max_retries: i32);
    fn set_allow_partial_results(&mut self, allow_partial_results: bool);
    /// `AttachStringForUpload(body, content_type)`. The content type replaces
    /// any `Content-Type` header of the request.
    fn attach_string_for_upload(&mut self, body: &str, content_type: &str);
    fn set_on_response_started(&mut self, callback: ResponseStartedHook);
    fn set_on_download_progress(&mut self, callback: Rc<dyn Fn(u64)>);
    /// `DownloadToString`. The loader is consumed.
    fn download_to_string(
        self: Box<Self>,
        max_size: usize,
        complete: Box<dyn FnOnce(Option<String>, LoaderState)>,
    );
    /// `DownloadToFile`.
    fn download_to_file(&mut self, file_path: &Path, complete: Box<dyn FnOnce(LoaderState)>);
    /// `DownloadAsStream`. The loader owns `consumer` from now on.
    fn download_as_stream(&mut self, consumer: Box<dyn SimpleUrlLoaderStreamConsumer>);
}

/// `network::SimpleURLLoaderStreamConsumer`.
pub trait SimpleUrlLoaderStreamConsumer {
    fn on_data_received(&self, data: &[u8], resume: Box<dyn FnOnce()>);
    /// `net_error` is what `SimpleURLLoader::NetError()` returns at this time.
    fn on_complete(&self, success: bool, net_error: i32);
    fn on_retry(&self, start_retry: Box<dyn FnOnce()>);
}

/// Creates the loader of a request. It stands for `SimpleURLLoader::Create`
/// with the shared URL loader factory.
pub trait SimpleUrlLoaderFactory {
    fn create(&self, request: DownloadRequest) -> Box<dyn SimpleUrlLoader>;
}

/// `base::TRIM_ALL` on ASCII text: trims the six ASCII whitespace bytes.
fn trim_all_ascii(text: &[u8]) -> &[u8] {
    let is_space = |b: &u8| matches!(*b, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r');
    let start = text.iter().position(|b| !is_space(b)).unwrap_or(text.len());
    let end = text
        .iter()
        .rposition(|b| !is_space(b))
        .map_or(start, |i| i + 1);
    &text[start..end.max(start)]
}

/// Returns the `Content-Range` value if there is exactly one.
fn get_single_content_range_header(headers: &HttpResponseHeaders) -> Option<&[u8]> {
    let mut iter = 0usize;
    let header = headers.enumerate_header(Some(&mut iter), CONTENT_RANGE)?;
    if headers
        .enumerate_header(Some(&mut iter), CONTENT_RANGE)
        .is_some()
    {
        return None;
    }
    Some(header)
}

/// Returns true if `headers` declares any non-identity `Content-Encoding`.
fn has_non_identity_content_encoding(headers: &HttpResponseHeaders) -> bool {
    let mut iter = 0usize;
    while let Some(encoding) = headers.enumerate_header(Some(&mut iter), b"Content-Encoding") {
        let trimmed = trim_all_ascii(encoding);
        if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case(b"identity") {
            return true;
        }
    }
    false
}

/// Parses `Content-Range: bytes */<length>` from a 416 response.
fn parse_unsatisfied_content_range_length(headers: &HttpResponseHeaders) -> Option<i64> {
    let header = get_single_content_range_header(headers)?;
    let value = trim_all_ascii(header);
    const PREFIX: &[u8] = b"bytes */";
    if value.len() < PREFIX.len() || !value[..PREFIX.len()].eq_ignore_ascii_case(PREFIX) {
        return None;
    }
    let length_str = &value[PREFIX.len()..];
    if length_str.is_empty() || !length_str.iter().all(u8::is_ascii_digit) {
        return None;
    }
    std::str::from_utf8(length_str).ok()?.parse::<i64>().ok()
}

/// `GetStringHeader()`: the first value of a header, or "" if missing.
/// The value is read as UTF-8 with replacement characters. The NetworkFetcher
/// trait takes `&str`, so a header value that is not UTF-8 changes here.
fn get_string_header(state: &LoaderState, header_name: &str) -> String {
    state
        .response_head
        .as_ref()
        .and_then(|head| head.headers.as_ref())
        .and_then(|headers| headers.enumerate_header(None, header_name.as_bytes()))
        .map_or_else(String::new, |value| {
            String::from_utf8_lossy(value).into_owned()
        })
}

/// `GetInt64Header()`: the integer value of a header, or -1.
fn get_int64_header(state: &LoaderState, header_name: &str) -> i64 {
    state
        .response_head
        .as_ref()
        .and_then(|head| head.headers.as_ref())
        .and_then(|headers| headers.get_int64_header_value(header_name.as_bytes()))
        .unwrap_or(-1)
}

/// `BuildDownloadResourceRequest()`: an uncached GET. Cookies are sent only if
/// `cookie_predicate` allows the URL and the URL is potentially trustworthy.
fn build_download_request(
    deps: &dyn FetcherDeps,
    cookie_predicate: &SendCookiesPredicate,
    url: &GURL,
) -> DownloadRequest {
    let omit_credentials = !cookie_predicate(url) || !deps.is_url_potentially_trustworthy(url);
    DownloadRequest {
        url: url.clone(),
        method: "GET",
        headers: BTreeMap::new(),
        load_disable_cache: true,
        omit_credentials,
        site_for_cookies: if omit_credentials {
            None
        } else {
            Some(deps.site_for_cookies(url))
        },
    }
}

/// `NetworkFetcherImpl::OnResponseStartedCallback()`: runs the callback with the
/// response code (-1 without headers) and the content length.
fn on_response_started_callback(response_started: &ResponseStartedCallback, head: &ResponseHead) {
    response_started(head.response_code(), head.content_length);
}

/// `NetworkFetcherImpl::OnProgressCallback()`: the byte count as `int64_t`.
fn on_progress_callback(progress: &ProgressCallback, current: u64) {
    progress(saturated_i64(current));
}

/// Converts a byte count to the `int64_t` of the callbacks, saturating.
fn saturated_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// The no-progress timer of a download. It runs `task` through a weak
/// reference, so the timer never keeps its owner alive.
fn start_timer_with<T: 'static>(timer: &mut dyn OneShotTimer, owner: Weak<T>, on_timeout: fn(&T)) {
    timer.start(
        DOWNLOAD_NO_PROGRESS_TIMEOUT,
        Box::new(move || {
            if let Some(owner) = owner.upgrade() {
                on_timeout(&owner);
            }
        }),
    );
}

/// `NetworkFetcherImpl::ResumableStreamDownloader`: downloads one response for
/// `DownloadToFileResumable()` and writes it to the file on the file sequence.
/// It runs `complete_callback` once, after the file is closed, including after
/// `Cancel()`, unless the owner was destroyed first.
pub struct ResumableStreamDownloader {
    deps: Rc<dyn FetcherDeps>,
    file_writer: Rc<RefCell<ResumableFileWriter>>,
    initial_offset: i64,
    weak_self: Weak<ResumableStreamDownloader>,
    state: RefCell<DownloaderState>,
}

struct DownloaderState {
    /// Total and range lengths from a 206 `Content-Range`. Unset otherwise.
    expected_instance_length: Option<i64>,
    expected_range_length: Option<i64>,
    bytes_received: i64,
    response_started_callback: Option<ResponseStartedCallback>,
    progress_callback: ProgressCallback,
    complete_callback: Option<DownloadToFileResumableCompleteCallback>,
    simple_url_loader: Option<Box<dyn SimpleUrlLoader>>,
    no_progress_timer: Box<dyn OneShotTimer>,
    last_written_bytes: i64,
    /// Set by `finish()`. Later loader and file events are ignored.
    finishing: bool,
    /// Set when the owner has been destroyed.
    destroyed: bool,
    invalidate_partial_file: bool,
    /// The net error passed to `finish()`. OK means use the file outcome.
    pending_net_error: i32,
}

impl ResumableStreamDownloader {
    /// Creates the downloader and its loader. It does not start the transfer.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        deps: Rc<dyn FetcherDeps>,
        loader: Box<dyn SimpleUrlLoader>,
        file_path: &Path,
        initial_offset: i64,
        response_started_callback: ResponseStartedCallback,
        progress_callback: ProgressCallback,
        complete_callback: DownloadToFileResumableCompleteCallback,
    ) -> Rc<Self> {
        let no_progress_timer = deps.new_timer();
        let file_writer = Rc::new(RefCell::new(ResumableFileWriter::new(
            file_path.to_path_buf(),
        )));
        Rc::new_cyclic(|weak| ResumableStreamDownloader {
            deps,
            file_writer,
            initial_offset,
            weak_self: weak.clone(),
            state: RefCell::new(DownloaderState {
                expected_instance_length: None,
                expected_range_length: None,
                bytes_received: 0,
                response_started_callback: Some(response_started_callback),
                progress_callback,
                complete_callback: Some(complete_callback),
                simple_url_loader: Some(loader),
                no_progress_timer,
                last_written_bytes: 0,
                finishing: false,
                destroyed: false,
                invalidate_partial_file: false,
                pending_net_error: OK,
            }),
        })
    }

    /// `Start()`: arms the no-progress timer and starts the stream.
    pub fn start(self: &Rc<Self>) {
        let mut state = self.state.borrow_mut();
        start_timer_with(
            state.no_progress_timer.as_mut(),
            self.weak_self.clone(),
            Self::on_no_progress_timeout,
        );
        let weak = self.weak_self.clone();
        let consumer = Box::new(DownloaderStreamConsumer {
            downloader: weak.clone(),
        });
        if let Some(loader) = state.simple_url_loader.as_mut() {
            loader.set_on_response_started(Box::new(move |_final_url, head| {
                if let Some(downloader) = weak.upgrade() {
                    downloader.on_response_started(head);
                }
            }));
            loader.download_as_stream(consumer);
        }
    }

    /// `GetWeakPtr()`.
    pub fn get_weak_ptr(&self) -> Weak<ResumableStreamDownloader> {
        self.weak_self.clone()
    }

    /// `Cancel()`.
    pub fn cancel(&self) {
        self.finish(ERR_ABORTED);
    }

    fn is_gone(&self) -> bool {
        let state = self.state.borrow();
        state.destroyed || state.finishing
    }

    /// Runs a file operation on the file sequence and `reply` on the owner's
    /// sequence with its result.
    fn post_file_op<T: 'static>(
        &self,
        operation: impl FnOnce(&mut ResumableFileWriter) -> T + 'static,
        reply: impl FnOnce(T) + 'static,
    ) {
        let writer = self.file_writer.clone();
        let sequence = self.deps.sequence();
        self.deps.file_sequence().post_task(Box::new(move || {
            let result = operation(&mut writer.borrow_mut());
            sequence.post_task(Box::new(move || reply(result)));
        }));
    }

    fn on_no_progress_timeout(&self) {
        self.finish(ERR_TIMED_OUT);
    }

    fn on_response_started(&self, response_head: &ResponseHead) {
        {
            let mut state = self.state.borrow_mut();
            if state.no_progress_timer.is_running() {
                state.no_progress_timer.reset();
            }
        }
        let response_code = response_head.response_code();
        let is_matching_416 = response_code == HTTP_REQUESTED_RANGE_NOT_SATISFIABLE
            && self.initial_offset > 0
            && response_head.headers.as_ref().is_some_and(|headers| {
                parse_unsatisfied_content_range_length(headers) == Some(self.initial_offset)
            });
        let response_started = self.state.borrow_mut().response_started_callback.take();
        if let Some(response_started) = response_started {
            let content_length = if is_matching_416 {
                0
            } else {
                response_head.content_length
            };
            response_started(response_code, content_length);
        }
        // Running the callback may destroy this object or finish it.
        if self.is_gone() {
            return;
        }

        if response_code == HTTP_PARTIAL_CONTENT {
            self.handle_partial_content_response(response_head);
        } else if response_code == HTTP_OK {
            let weak = self.weak_self.clone();
            self.post_file_op(
                |writer| writer.open_for_truncate(),
                move |outcome| {
                    if let Some(downloader) = weak.upgrade() {
                        downloader.on_open_done(outcome);
                    }
                },
            );
        } else if response_code == HTTP_REQUESTED_RANGE_NOT_SATISFIABLE {
            self.handle_range_not_satisfiable_response(is_matching_416);
        } else if response_code / 100 == 2 || response_code == -1 {
            // Non-2xx codes other than 416 are left for the loader to fail with
            // `ERR_HTTP_RESPONSE_CODE_FAILURE` while keeping the partial file.
            // Unexpected 2xx codes and headerless (-1) responses are rejected
            // here, because the loader would take them as 200 OK.
            self.finish(ERR_HTTP_RESPONSE_CODE_FAILURE);
        }
    }

    fn handle_partial_content_response(&self, response_head: &ResponseHead) {
        let mut first_byte: i64 = -1;
        let mut last_byte: i64 = -1;
        let mut instance_length: i64 = -1;
        // `GetContentRangeFor206()` needs a numeric instance length and rejects
        // `bytes N-M/*`. Invalidating makes the caller restart from byte 0.
        let valid = self.initial_offset > 0
            && response_head.headers.as_ref().is_some_and(|headers| {
                get_single_content_range_header(headers).is_some()
                    && !has_non_identity_content_encoding(headers)
                    && headers.get_content_range_for_206(
                        &mut first_byte,
                        &mut last_byte,
                        &mut instance_length,
                    )
                    && first_byte == self.initial_offset
            });
        let expected_range_length = last_byte
            .checked_sub(first_byte)
            .and_then(|difference| difference.checked_add(1));
        let Some(expected_range_length) = expected_range_length.filter(|_| valid) else {
            self.state.borrow_mut().invalidate_partial_file = true;
            self.finish(ERR_INVALID_RESPONSE);
            return;
        };
        if response_head.content_length >= 0
            && response_head.content_length != expected_range_length
        {
            self.state.borrow_mut().invalidate_partial_file = true;
            self.finish(ERR_INVALID_RESPONSE);
            return;
        }
        {
            let mut state = self.state.borrow_mut();
            state.expected_instance_length = Some(instance_length);
            state.expected_range_length = Some(expected_range_length);
        }
        let weak = self.weak_self.clone();
        let initial_offset = self.initial_offset;
        self.post_file_op(
            move |writer| writer.open_for_append(initial_offset),
            move |outcome| {
                if let Some(downloader) = weak.upgrade() {
                    downloader.on_open_done(outcome);
                }
            },
        );
    }

    fn handle_range_not_satisfiable_response(&self, is_matching_416: bool) {
        if is_matching_416 {
            let loader = {
                let mut state = self.state.borrow_mut();
                state.no_progress_timer.stop();
                state.simple_url_loader.take()
            };
            drop(loader);
            let weak = self.weak_self.clone();
            let initial_offset = self.initial_offset;
            self.post_file_op(
                move |writer| writer.verify_file_length(initial_offset),
                move |outcome| {
                    if let Some(downloader) = weak.upgrade() {
                        downloader.on_verify_416_length_done(outcome);
                    }
                },
            );
        } else {
            self.state.borrow_mut().invalidate_partial_file = true;
            self.finish(ERR_HTTP_RESPONSE_CODE_FAILURE);
        }
    }

    fn on_data_received(&self, data: &[u8], resume: Box<dyn FnOnce()>) {
        if self.is_gone() {
            return;
        }
        let too_much = {
            let mut state = self.state.borrow_mut();
            match state.expected_range_length {
                Some(expected_range_length) => {
                    let remaining =
                        u64::try_from(expected_range_length - state.bytes_received).unwrap_or(0);
                    if data.len() as u64 > remaining {
                        state.invalidate_partial_file = true;
                        true
                    } else {
                        state.bytes_received += saturated_i64(data.len() as u64);
                        false
                    }
                }
                None => false,
            }
        };
        if too_much {
            self.finish(ERR_INVALID_RESPONSE);
            return;
        }
        {
            let mut state = self.state.borrow_mut();
            if !data.is_empty() && state.no_progress_timer.is_running() {
                state.no_progress_timer.reset();
            }
        }
        let weak = self.weak_self.clone();
        self.post_file_op(
            {
                let chunk = data.to_vec();
                move |writer| writer.write_chunk(&chunk)
            },
            move |outcome| {
                if let Some(downloader) = weak.upgrade() {
                    downloader.on_write_chunk_done(resume, outcome);
                }
            },
        );
    }

    fn on_complete(&self, net_error: i32) {
        if !self.state.borrow().finishing {
            self.finish(net_error);
        }
    }

    fn on_retry(&self, _start_retry: Box<dyn FnOnce()>) {
        // Retries are not enabled on the loader of a resumable stream.
        unreachable!("retries are not enabled for resumable streams");
    }

    fn on_open_done(&self, outcome: ResumableDownloadResult) {
        if self.is_gone() || outcome.net_error == OK {
            return;
        }
        {
            let mut state = self.state.borrow_mut();
            state.invalidate_partial_file |= outcome.invalidate_partial_file;
        }
        self.finish(outcome.net_error);
    }

    fn on_verify_416_length_done(&self, outcome: ResumableDownloadResult) {
        if self.is_gone() {
            return;
        }
        self.state.borrow_mut().invalidate_partial_file |= outcome.invalidate_partial_file;
        self.finish(outcome.net_error);
    }

    fn on_write_chunk_done(&self, resume: Box<dyn FnOnce()>, outcome: ResumableDownloadResult) {
        if self.is_gone() {
            return;
        }
        if outcome.net_error != OK {
            self.state.borrow_mut().invalidate_partial_file |= outcome.invalidate_partial_file;
            self.finish(outcome.net_error);
            return;
        }
        let progress_callback = {
            let mut state = self.state.borrow_mut();
            if outcome.content_size > state.last_written_bytes {
                state.last_written_bytes = outcome.content_size;
                if state.no_progress_timer.is_running() {
                    state.no_progress_timer.reset();
                }
            }
            state.progress_callback.clone()
        };
        progress_callback(outcome.content_size);
        // Running the callback may destroy this object or finish it.
        if self.is_gone() {
            return;
        }
        resume();
    }

    /// `Finish()`: stops the transfer and closes the file.
    fn finish(&self, net_error: i32) {
        let loader = {
            let mut state = self.state.borrow_mut();
            if state.finishing {
                return;
            }
            state.finishing = true;
            state.no_progress_timer.stop();
            state.pending_net_error = net_error;
            state.simple_url_loader.take()
        };
        drop(loader);
        let reason = if net_error != OK {
            CloseReason::RequestFailed
        } else {
            CloseReason::Success
        };
        let weak = self.weak_self.clone();
        self.post_file_op(
            move |writer| writer.flush_and_close(reason),
            move |outcome| {
                if let Some(downloader) = weak.upgrade() {
                    downloader.on_flush_and_close_done(outcome);
                }
            },
        );
    }

    fn on_flush_and_close_done(&self, file_outcome: ResumableDownloadResult) {
        let (complete_callback, pending_net_error, invalidate, expected_instance_length) = {
            let mut state = self.state.borrow_mut();
            if state.destroyed {
                return;
            }
            (
                state.complete_callback.take(),
                state.pending_net_error,
                state.invalidate_partial_file,
                state.expected_instance_length,
            )
        };
        let mut result = file_outcome;
        result.invalidate_partial_file = invalidate || file_outcome.invalidate_partial_file;
        if pending_net_error != OK {
            result.net_error = pending_net_error;
        }
        if let Some(expected_instance_length) = expected_instance_length {
            let expected_remaining = expected_instance_length - self.initial_offset;
            if result.content_size > expected_remaining {
                result.invalidate_partial_file = true;
                if result.net_error == OK {
                    result.net_error = ERR_INVALID_RESPONSE;
                }
            } else if result.net_error == OK && result.content_size < expected_remaining {
                result.net_error = ERR_CONTENT_LENGTH_MISMATCH;
            }
        }
        if let Some(complete_callback) = complete_callback {
            complete_callback(result);
        }
    }

    /// The destructor: a stream that did not finish closes its file as a
    /// failed request. Calling this more than once does nothing more.
    fn destroy(&self) {
        let (loader, must_close) = {
            let mut state = self.state.borrow_mut();
            if state.destroyed {
                return;
            }
            state.destroyed = true;
            (state.simple_url_loader.take(), !state.finishing)
        };
        drop(loader);
        if must_close {
            self.post_file_op(
                |writer| writer.flush_and_close(CloseReason::RequestFailed),
                |_outcome: ResumableDownloadResult| {},
            );
        }
    }
}

impl Drop for ResumableStreamDownloader {
    fn drop(&mut self) {
        self.destroy();
    }
}

/// The loader's view of a downloader. It holds the downloader weakly, so the
/// loader that the downloader owns does not keep it alive.
struct DownloaderStreamConsumer {
    downloader: Weak<ResumableStreamDownloader>,
}

impl SimpleUrlLoaderStreamConsumer for DownloaderStreamConsumer {
    fn on_data_received(&self, data: &[u8], resume: Box<dyn FnOnce()>) {
        if let Some(downloader) = self.downloader.upgrade() {
            downloader.on_data_received(data, resume);
        }
    }

    fn on_complete(&self, _success: bool, net_error: i32) {
        if let Some(downloader) = self.downloader.upgrade() {
            downloader.on_complete(net_error);
        }
    }

    fn on_retry(&self, start_retry: Box<dyn FnOnce()>) {
        if let Some(downloader) = self.downloader.upgrade() {
            downloader.on_retry(start_retry);
        }
    }
}

/// The state of `NetworkFetcherImpl` that is shared with its callbacks.
struct FetcherInner {
    deps: Rc<dyn FetcherDeps>,
    factory: Rc<dyn SimpleUrlLoaderFactory>,
    cookie_predicate: SendCookiesPredicate,
    state: RefCell<FetcherState>,
}

struct FetcherState {
    /// The loader and the completion callback of the download in progress.
    simple_url_loader: Option<Box<dyn SimpleUrlLoader>>,
    download_to_file_complete_callback: Option<DownloadToFileCompleteCallback>,
    download_no_progress_timer: Box<dyn OneShotTimer>,
    last_download_progress_bytes: u64,
    /// The resumable download in progress, if any.
    resumable_downloader: Option<Rc<ResumableStreamDownloader>>,
}

impl Drop for FetcherInner {
    fn drop(&mut self) {
        let downloader = self.state.get_mut().resumable_downloader.take();
        if let Some(downloader) = downloader {
            downloader.destroy();
        }
    }
}

impl FetcherInner {
    /// `OnDownloadToFileComplete()`.
    fn on_download_to_file_complete(&self, outcome: LoaderState) {
        let (loader, callback) = {
            let mut state = self.state.borrow_mut();
            assert!(
                state.simple_url_loader.is_some(),
                "the loader of the download must exist"
            );
            state.download_no_progress_timer.stop();
            state.last_download_progress_bytes = 0;
            (
                state.simple_url_loader.take(),
                state.download_to_file_complete_callback.take(),
            )
        };
        // The loader is destroyed after its result has been read.
        if let Some(callback) = callback {
            callback(outcome.net_error, outcome.content_size);
        }
        drop(loader);
    }

    /// `OnDownloadNoProgressTimeout()`.
    fn on_download_no_progress_timeout(&self) {
        let (loader, callback) = {
            let mut state = self.state.borrow_mut();
            if state.simple_url_loader.is_none() {
                return;
            }
            state.last_download_progress_bytes = 0;
            (
                state.simple_url_loader.take(),
                state.download_to_file_complete_callback.take(),
            )
        };
        drop(loader);
        if let Some(callback) = callback {
            callback(ERR_TIMED_OUT, 0);
        }
    }

    /// `CancelDownloadToFile()`.
    fn cancel_download_to_file(&self) {
        let (loader, callback) = {
            let mut state = self.state.borrow_mut();
            if state.simple_url_loader.is_none() {
                // The download has already completed, timed out or was cancelled.
                return;
            }
            state.download_no_progress_timer.stop();
            state.last_download_progress_bytes = 0;
            (
                state.simple_url_loader.take(),
                state.download_to_file_complete_callback.take(),
            )
        };
        // Destroying the loader stops the download, and then it never runs the
        // completion callback. The callback runs here, once, as a new task.
        drop(loader);
        if let Some(callback) = callback {
            self.deps
                .sequence()
                .post_task(Box::new(move || callback(ERR_ABORTED, 0)));
        }
    }

    /// `OnDownloadProgressCallback()`.
    fn on_download_progress(&self, current: u64, progress_callback: &ProgressCallback) {
        // The loader may restart the count from 0 on a network change without a
        // new response. The timer restarts on every non-zero change, so retries
        // make progress and a stalled count still times out.
        {
            let mut state = self.state.borrow_mut();
            if current > 0 && current != state.last_download_progress_bytes {
                state.last_download_progress_bytes = current;
                if state.download_no_progress_timer.is_running() {
                    state.download_no_progress_timer.reset();
                }
            }
        }
        on_progress_callback(progress_callback, current);
    }

    /// `OnDownloadResponseStartedCallback()` with the response callback.
    fn on_download_response_started(
        &self,
        response_head: &ResponseHead,
        response_started_callback: &ResponseStartedCallback,
    ) {
        {
            let mut state = self.state.borrow_mut();
            if state.download_no_progress_timer.is_running() {
                state.download_no_progress_timer.reset();
            }
        }
        on_response_started_callback(response_started_callback, response_head);
    }
}

/// `update_client::NetworkFetcherImpl`: the Chromium network stack's
/// `NetworkFetcher`, with the loader supplied through [`SimpleUrlLoaderFactory`].
pub struct NetworkFetcherImpl {
    inner: Rc<FetcherInner>,
}

impl NetworkFetcherImpl {
    pub fn new(
        deps: Rc<dyn FetcherDeps>,
        factory: Rc<dyn SimpleUrlLoaderFactory>,
        cookie_predicate: SendCookiesPredicate,
    ) -> Self {
        let download_no_progress_timer = deps.new_timer();
        NetworkFetcherImpl {
            inner: Rc::new(FetcherInner {
                deps,
                factory,
                cookie_predicate,
                state: RefCell::new(FetcherState {
                    simple_url_loader: None,
                    download_to_file_complete_callback: None,
                    download_no_progress_timer,
                    last_download_progress_bytes: 0,
                    resumable_downloader: None,
                }),
            }),
        }
    }
}

impl NetworkFetcher for NetworkFetcherImpl {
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
    ) {
        let request = DownloadRequest {
            url: url.clone(),
            method: "POST",
            headers: post_additional_headers.clone(),
            load_disable_cache: true,
            omit_credentials: true,
            site_for_cookies: None,
        };
        let mut loader = self.inner.factory.create(request);
        loader.set_retry_options(MAX_RETRIES_ON_NETWORK_CHANGE);
        // The `Content-Type` of the body overwrites any header of the request.
        loader.attach_string_for_upload(post_data, content_type);
        let weak = Rc::downgrade(&self.inner);
        loader.set_on_response_started(Box::new(move |_final_url, head| {
            if weak.upgrade().is_some() {
                on_response_started_callback(&response_started_callback, head);
            }
        }));
        let weak = Rc::downgrade(&self.inner);
        loader.set_on_download_progress(Rc::new(move |current: u64| {
            if weak.upgrade().is_some() {
                on_progress_callback(&progress_callback, current);
            }
        }));
        loader.download_to_string(
            MAX_RESPONSE_SIZE,
            Box::new(move |response_body, state| {
                let etag = get_string_header(&state, HEADER_ETAG);
                let server_proof = get_string_header(&state, HEADER_X_CUP_SERVER_PROOF);
                let retry_after = get_int64_header(&state, HEADER_X_RETRY_AFTER);
                post_request_complete_callback(
                    response_body,
                    state.net_error,
                    &etag,
                    &server_proof,
                    "",
                    retry_after,
                );
            }),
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
        {
            let mut state = self.inner.state.borrow_mut();
            assert!(state.simple_url_loader.is_none());
            assert!(state.resumable_downloader.is_none());
            assert!(state.download_to_file_complete_callback.is_none());
            state.last_download_progress_bytes = 0;
            state.download_to_file_complete_callback = Some(download_to_file_complete_callback);
        }
        let request =
            build_download_request(self.inner.deps.as_ref(), &self.inner.cookie_predicate, url);
        let mut loader = self.inner.factory.create(request);
        loader.set_retry_options(MAX_RETRIES_ON_NETWORK_CHANGE);
        loader.set_allow_partial_results(true);
        let weak = Rc::downgrade(&self.inner);
        loader.set_on_response_started(Box::new(move |_final_url, head| {
            if let Some(inner) = weak.upgrade() {
                inner.on_download_response_started(head, &response_started_callback);
            }
        }));
        let weak = Rc::downgrade(&self.inner);
        loader.set_on_download_progress(Rc::new(move |current: u64| {
            if let Some(inner) = weak.upgrade() {
                inner.on_download_progress(current, &progress_callback);
            }
        }));
        let weak = Rc::downgrade(&self.inner);
        loader.download_to_file(
            file_path,
            Box::new(move |outcome| {
                if let Some(inner) = weak.upgrade() {
                    inner.on_download_to_file_complete(outcome);
                }
            }),
        );
        {
            let mut state = self.inner.state.borrow_mut();
            state.simple_url_loader = Some(loader);
            let weak = Rc::downgrade(&self.inner);
            start_timer_with(
                state.download_no_progress_timer.as_mut(),
                weak,
                FetcherInner::on_download_no_progress_timeout,
            );
        }
        let weak = Rc::downgrade(&self.inner);
        Box::new(move || {
            if let Some(inner) = weak.upgrade() {
                inner.cancel_download_to_file();
            }
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn download_to_file_resumable(
        &self,
        url: &GURL,
        file_path: &Path,
        initial_offset: i64,
        response_started_callback: ResponseStartedCallback,
        progress_callback: ProgressCallback,
        complete_callback: DownloadToFileResumableCompleteCallback,
    ) -> Box<dyn FnOnce()> {
        {
            let state = self.inner.state.borrow();
            assert!(state.simple_url_loader.is_none());
            assert!(state.resumable_downloader.is_none());
            assert!(state.download_to_file_complete_callback.is_none());
        }
        assert!(initial_offset >= 0, "initial_offset must not be negative");
        let mut request =
            build_download_request(self.inner.deps.as_ref(), &self.inner.cookie_predicate, url);
        if initial_offset > 0 {
            // `HttpByteRange::RightUnbounded(offset).GetHeaderValue()`.
            request
                .headers
                .insert("Range".to_string(), format!("bytes={initial_offset}-"));
        }
        let loader = self.inner.factory.create(request);
        let weak = Rc::downgrade(&self.inner);
        let complete_wrapper: DownloadToFileResumableCompleteCallback = Box::new(move |result| {
            if let Some(inner) = weak.upgrade() {
                // The downloader is destroyed after `complete_callback`.
                let downloader = inner.state.borrow_mut().resumable_downloader.take();
                complete_callback(result);
                drop(downloader);
            }
        });
        let downloader = ResumableStreamDownloader::new(
            self.inner.deps.clone(),
            loader,
            file_path,
            initial_offset,
            response_started_callback,
            progress_callback,
            complete_wrapper,
        );
        self.inner.state.borrow_mut().resumable_downloader = Some(downloader.clone());
        downloader.start();
        let weak = downloader.get_weak_ptr();
        Box::new(move || {
            if let Some(downloader) = weak.upgrade() {
                downloader.cancel();
            }
        })
    }
}

/// `update_client::NetworkFetcherChromiumFactory`.
pub struct NetworkFetcherChromiumFactory {
    deps: Rc<dyn FetcherDeps>,
    factory: Rc<dyn SimpleUrlLoaderFactory>,
    cookie_predicate: SendCookiesPredicate,
}

impl NetworkFetcherChromiumFactory {
    pub fn new(
        deps: Rc<dyn FetcherDeps>,
        factory: Rc<dyn SimpleUrlLoaderFactory>,
        cookie_predicate: SendCookiesPredicate,
    ) -> Self {
        NetworkFetcherChromiumFactory {
            deps,
            factory,
            cookie_predicate,
        }
    }
}

impl NetworkFetcherFactory for NetworkFetcherChromiumFactory {
    fn create(&self) -> Option<Box<dyn NetworkFetcher>> {
        Some(Box::new(NetworkFetcherImpl::new(
            self.deps.clone(),
            self.factory.clone(),
            self.cookie_predicate.clone(),
        )))
    }
}

#[cfg(test)]
mod tests;
