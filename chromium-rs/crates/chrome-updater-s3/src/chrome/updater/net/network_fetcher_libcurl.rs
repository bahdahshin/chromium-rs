// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `chrome/updater/net/network_fetcher_libcurl.{h,cc}`.
//!
//! The C++ fetcher runs its libcurl transfer on a `base::SequenceBound`
//! sequence and posts the callbacks back to the sequence that created it. Here
//! the transfer runs on a thread of its own, and only plain data crosses to
//! it. The callbacks of `update_client::NetworkFetcher` are not `Send`, so they
//! stay on the caller's thread, in a registry keyed by a fetcher id. The
//! transfer posts events to the caller's [`RemotePoster`], and the events run
//! the callbacks on that queue's thread, in the order of the C++ posts.
//!
//! libcurl itself is behind the traits [`CurlLibrary`], [`CurlEasy`],
//! [`CurlInfo`] and [`CurlSink`]. The curl constants that the C++ code uses are
//! associated constants of [`CurlEasy`], because no curl header is in the
//! source tree. A binding supplies them from `curl.h`.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use chromium_base::strings::string_to_int;
use chromium_base::task::RemotePoster;
use components_update_client_s1::network::{
    DownloadToFileCompleteCallback, NetworkFetcher, PostRequestCompleteCallback, ProgressCallback,
    ResponseStartedCallback, HEADER_ETAG, HEADER_SET_COOKIE, HEADER_X_CUP_SERVER_PROOF,
    HEADER_X_RETRY_AFTER,
};
use net_base_s2::net_error_list::ERR_ABORTED;
use url_s2::gurl::GURL;

#[cfg(test)]
mod tests;

/// The timeout of the connection, in seconds.
const CONNECT_TIMEOUT_SECONDS: i64 = 30;
/// A transfer slower than this many bytes per second for `LOW_SPEED_TIME_SECONDS`
/// is aborted.
const LOW_SPEED_LIMIT_BYTES_PER_SECOND: i64 = 1;
/// See `LOW_SPEED_LIMIT_BYTES_PER_SECOND`.
const LOW_SPEED_TIME_SECONDS: i64 = 60;
/// The most redirects that a download follows.
const MAX_REDIRECTS: i64 = 5;

/// A libcurl library: the source of easy handles, `curl_easy_init`.
pub trait CurlLibrary {
    /// The easy handle of this library.
    type Easy: CurlEasy;

    /// `curl_easy_init()`. `None` if the handle cannot be made.
    fn easy_init(&self) -> Option<Self::Easy>;
}

/// The information that a transfer reports during the callbacks.
pub trait CurlInfo {
    /// `CURLINFO_RESPONSE_CODE`. The C++ code reads a `long`; response codes
    /// are three-digit numbers, so the trait gives an `i32`. The error is a
    /// `CURLcode` other than `CURLE_OK`.
    fn response_code(&mut self) -> Result<i32, i32>;

    /// `CURLINFO_SIZE_DOWNLOAD_T`. The error is a `CURLcode` other than
    /// `CURLE_OK`.
    fn size_download(&mut self) -> Result<i64, i32>;
}

/// The options of an easy handle that the fetcher sets.
///
/// The callbacks of C++ (`CURLOPT_WRITEFUNCTION`, `CURLOPT_HEADERFUNCTION` and
/// `CURLOPT_XFERINFOFUNCTION`, with their data pointers) are the arguments of
/// [`CurlEasy::perform`] instead, so they are not options here.
#[derive(Clone, Copy, Debug)]
pub enum CurlOpt<'a> {
    /// `CURLOPT_URL`.
    Url(&'a str),
    /// `CURLOPT_HTTPGET` with 1.
    HttpGet,
    /// `CURLOPT_HTTPPOST` with 1.
    HttpPost,
    /// `CURLOPT_POSTFIELDSIZE`.
    PostFieldSize(i64),
    /// `CURLOPT_POSTFIELDS`.
    PostFields(&'a [u8]),
    /// `CURLOPT_HTTPHEADER`: the header lines, without their line ends.
    HttpHeader(&'a [String]),
    /// `CURLOPT_USERAGENT`.
    UserAgent(&'a str),
    /// `CURLOPT_NOPROGRESS`.
    NoProgress(bool),
    /// `CURLOPT_NOSIGNAL`.
    NoSignal(bool),
    /// `CURLOPT_CONNECTTIMEOUT`, in seconds.
    ConnectTimeout(i64),
    /// `CURLOPT_LOW_SPEED_LIMIT`.
    LowSpeedLimit(i64),
    /// `CURLOPT_LOW_SPEED_TIME`, in seconds.
    LowSpeedTime(i64),
    /// `CURLOPT_PROTOCOLS`, a bit mask of `CURLPROTO_*`.
    Protocols(i64),
    /// `CURLOPT_REDIR_PROTOCOLS`, a bit mask of `CURLPROTO_*`.
    RedirProtocols(i64),
    /// `CURLOPT_FOLLOWLOCATION`.
    FollowLocation(bool),
    /// `CURLOPT_MAXREDIRS`.
    MaxRedirs(i64),
    /// `CURLOPT_PROXY`.
    Proxy(&'a str),
    /// `CURLOPT_NOPROXY`.
    NoProxy(&'a str),
    /// `CURLOPT_SUPPRESS_CONNECT_HEADERS`.
    SuppressConnectHeaders(bool),
}

/// The callbacks of one transfer. A binding calls them during
/// [`CurlEasy::perform`], on the thread of the transfer.
pub trait CurlSink {
    /// The body data. Returns the number of bytes taken; less than `data.len()`
    /// aborts the transfer.
    fn write(&mut self, data: &[u8]) -> usize;

    /// One header line, with its line end. Returns the number of bytes taken;
    /// 0 aborts the transfer.
    fn header(&mut self, line: &[u8]) -> usize;

    /// The progress of the transfer. Non-zero from the callback aborts the
    /// transfer with `CURLE_ABORTED_BY_CALLBACK`.
    fn xferinfo(
        &mut self,
        info: &mut dyn CurlInfo,
        dltotal: i64,
        dlnow: i64,
        ultotal: i64,
        ulnow: i64,
    ) -> i32;
}

/// An easy handle, `CURL*`. The constants are the values that the C++ code
/// reads from `curl.h`.
pub trait CurlEasy: CurlInfo + Send {
    /// `CURLE_OK`.
    const CURLE_OK: i32;
    /// `CURLE_FAILED_INIT`.
    const CURLE_FAILED_INIT: i32;
    /// `CURLE_WRITE_ERROR`.
    const CURLE_WRITE_ERROR: i32;
    /// `CURLE_ABORTED_BY_CALLBACK`.
    const CURLE_ABORTED_BY_CALLBACK: i32;
    /// `CURLPROTO_HTTP`.
    const CURLPROTO_HTTP: i64;
    /// `CURLPROTO_HTTPS`.
    const CURLPROTO_HTTPS: i64;
    /// `CURL_MAX_WRITE_SIZE`: the most bytes that one write callback gets.
    const CURL_MAX_WRITE_SIZE: usize;

    /// `curl_easy_reset`.
    fn reset(&mut self);

    /// `curl_easy_setopt`. Returns a `CURLcode`.
    fn setopt(&mut self, opt: CurlOpt<'_>) -> i32;

    /// `curl_easy_perform`. Returns a `CURLcode`.
    fn perform(&mut self, sink: &mut dyn CurlSink) -> i32;
}

/// The callbacks of one fetcher, kept on the thread of its queue.
#[derive(Default)]
struct Callbacks {
    response_started: Option<ResponseStartedCallback>,
    progress: Option<ProgressCallback>,
    post_request_complete: Option<PostRequestCompleteCallback>,
    download_to_file_complete: Option<DownloadToFileCompleteCallback>,
}

thread_local! {
    /// The callbacks of the fetchers of this thread, by fetcher id. An entry
    /// is removed when its transfer completes.
    static CALLBACKS: RefCell<BTreeMap<u64, Callbacks>> = const { RefCell::new(BTreeMap::new()) };
}

/// The ids of fetchers, unique in the process.
static NEXT_FETCHER_ID: AtomicU64 = AtomicU64::new(1);

/// What a transfer tells the fetcher's thread. The C++ posts the callbacks
/// themselves; here the data is posted and the callback runs on the queue.
#[derive(Debug)]
enum Event {
    ResponseStarted(i32, i64),
    Progress(i64),
    PostRequestComplete {
        body: Option<String>,
        net_error: i32,
        etag: String,
        x_cup_server_proof: String,
        set_cookie: String,
        x_retry_after: i64,
    },
    DownloadToFileComplete(i32, i64),
}

/// Runs an event on the thread of its queue.
fn dispatch(id: u64, event: Event) {
    match event {
        Event::ResponseStarted(response_code, content_length) => {
            let callback = CALLBACKS.with(|map| {
                map.borrow()
                    .get(&id)
                    .and_then(|callbacks| callbacks.response_started.clone())
            });
            if let Some(callback) = callback {
                callback(response_code, content_length);
            }
        }
        Event::Progress(current) => {
            let callback = CALLBACKS.with(|map| {
                map.borrow()
                    .get(&id)
                    .and_then(|callbacks| callbacks.progress.clone())
            });
            if let Some(callback) = callback {
                callback(current);
            }
        }
        Event::PostRequestComplete {
            body,
            net_error,
            etag,
            x_cup_server_proof,
            set_cookie,
            x_retry_after,
        } => {
            let callback = CALLBACKS.with(|map| {
                map.borrow_mut()
                    .remove(&id)
                    .and_then(|callbacks| callbacks.post_request_complete)
            });
            if let Some(callback) = callback {
                callback(
                    body,
                    net_error,
                    &etag,
                    &x_cup_server_proof,
                    &set_cookie,
                    x_retry_after,
                );
            }
        }
        Event::DownloadToFileComplete(net_error, content_size) => {
            let callback = CALLBACKS.with(|map| {
                map.borrow_mut()
                    .remove(&id)
                    .and_then(|callbacks| callbacks.download_to_file_complete)
            });
            if let Some(callback) = callback {
                callback(net_error, content_size);
            }
        }
    }
}

/// Where the body of a transfer goes.
enum Destination {
    /// A post request: the body is kept with the headers of the response.
    Memory {
        body: Vec<u8>,
        headers: BTreeMap<String, String>,
    },
    /// A download: the body is written to the file.
    File(File),
    /// The file is closed: no more data is taken.
    Closed,
}

/// The state that the callbacks of a transfer use. It is the [`CurlSink`] of
/// the transfer, and it is moved to the thread of the transfer.
struct Transfer {
    id: u64,
    poster: RemotePoster,
    /// Set by the cancel closure of a download.
    cancel: Option<Arc<AtomicBool>>,
    /// True until the response has been reported once, as the C++ code moves
    /// its response-started callback when it posts it.
    response_started_pending: bool,
    /// `CURL_MAX_WRITE_SIZE` of the library.
    max_write_size: usize,
    dest: Destination,
}

impl Transfer {
    fn new(
        id: u64,
        poster: RemotePoster,
        cancel: Option<Arc<AtomicBool>>,
        max_write_size: usize,
    ) -> Self {
        Self {
            id,
            poster,
            cancel,
            response_started_pending: true,
            max_write_size,
            dest: Destination::Memory {
                body: Vec::new(),
                headers: BTreeMap::new(),
            },
        }
    }

    fn post(&self, event: Event) {
        let id = self.id;
        // A queue that is gone drops the event, as a C++ PostTask does.
        let _ = self.poster.post(move || dispatch(id, event));
    }

    fn is_cancelled(&self) -> bool {
        self.cancel
            .as_ref()
            .is_some_and(|flag| flag.load(Ordering::SeqCst))
    }

    /// The bytes of the body of a post request.
    fn body(&self) -> &[u8] {
        match &self.dest {
            Destination::Memory { body, .. } => body,
            _ => &[],
        }
    }

    /// The value of a response header, or an empty string. `header` is
    /// matched in lower case.
    fn header_value(&self, header: &str) -> String {
        let lower = header.to_ascii_lowercase();
        match &self.dest {
            Destination::Memory { headers, .. } => headers.get(&lower).cloned().unwrap_or_default(),
            _ => String::new(),
        }
    }

    /// `OnTransferInfo`: reports the status and the progress of the response.
    fn on_transfer_info(&mut self, info: &mut dyn CurlInfo, total: i64, current: i64) {
        let Ok(response_code) = info.response_code() else {
            return;
        };
        // Nothing is reported until the final response arrives: not for an
        // interim 1xx, not for a status without a body, and not for a redirect
        // that is about to be followed.
        if response_code < 200 || (300..400).contains(&response_code) {
            return;
        }
        if self.response_started_pending && total != 0 {
            self.response_started_pending = false;
            self.post(Event::ResponseStarted(response_code, total));
        }
        if current != 0 {
            self.post(Event::Progress(current));
        }
    }

    /// `ReportResponseStarted`: reports the status of a response that did not
    /// report it through [`Transfer::on_transfer_info`].
    fn report_response_started(&mut self, info: &mut dyn CurlInfo, content_length: i64) {
        if !self.response_started_pending {
            return;
        }
        if let Ok(response_code) = info.response_code() {
            if response_code != 0 {
                self.response_started_pending = false;
                self.post(Event::ResponseStarted(response_code, content_length));
            }
        }
    }

    fn close_file(&mut self) {
        self.dest = Destination::Closed;
    }
}

/// Trims the whitespace of `base::TrimWhitespaceASCII` with `TRIM_ALL`.
fn trim_whitespace_ascii(text: &str) -> &str {
    text.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\x0B' | '\x0C'))
}

impl CurlSink for Transfer {
    fn write(&mut self, data: &[u8]) -> usize {
        match &mut self.dest {
            Destination::Memory { body, .. } => {
                body.extend_from_slice(data);
                data.len()
            }
            Destination::File(file) => {
                // CHECK_LE(size, CURL_MAX_WRITE_SIZE): the C++ code asserts it.
                assert!(
                    data.len() <= self.max_write_size,
                    "a write is larger than CURL_MAX_WRITE_SIZE"
                );
                // base::File::WriteAtCurrentPos writes all of the data, retrying
                // short writes. It returns nothing when the write fails.
                match file.write_all(data) {
                    Ok(()) => data.len(),
                    Err(_) => 0,
                }
            }
            Destination::Closed => 0,
        }
    }

    fn header(&mut self, line: &[u8]) -> usize {
        match &mut self.dest {
            Destination::Memory { headers, .. } => {
                // RFC 5987: a header that is not ASCII aborts the transfer.
                if !line.is_ascii() {
                    return 0;
                }
                if let Ok(text) = std::str::from_utf8(line) {
                    if let Some(pos) = text.find(':') {
                        let key = trim_whitespace_ascii(&text[..pos]);
                        let value = trim_whitespace_ascii(&text[pos + 1..]);
                        // Names are case insensitive: they are kept in lower case.
                        if !key.is_empty() && !value.is_empty() {
                            headers.insert(key.to_ascii_lowercase(), value.to_owned());
                        }
                    }
                }
                line.len()
            }
            _ => line.len(),
        }
    }

    fn xferinfo(
        &mut self,
        info: &mut dyn CurlInfo,
        dltotal: i64,
        dlnow: i64,
        _ultotal: i64,
        _ulnow: i64,
    ) -> i32 {
        // A non-zero return aborts the transfer with CURLE_ABORTED_BY_CALLBACK.
        if self.is_cancelled() {
            return 1;
        }
        // The upload of the request body is not reported.
        if dltotal != 0 || dlnow != 0 {
            self.on_transfer_info(info, dltotal, dlnow);
        }
        0
    }
}

/// The arguments of a post request, as the worker thread takes them.
struct PostJob {
    url: String,
    post_data: Vec<u8>,
    content_type: String,
    post_additional_headers: BTreeMap<String, String>,
    proxy: String,
    user_agent: String,
}

/// The arguments of a download, as the worker thread takes them.
struct DownloadJob {
    url: String,
    file_path: PathBuf,
    proxy: String,
    user_agent: String,
}

/// The easy handle and the state of one transfer, on the thread of the
/// transfer. `curl_` and `callback_sequence_` of the C++ impl.
struct Worker<E: CurlEasy> {
    easy: E,
    transfer: Transfer,
}

impl<E: CurlEasy> Worker<E> {
    /// `SetTransferOptions`: the options that every transfer shares, and the
    /// proxy if one is set.
    fn set_transfer_options(&mut self, proxy: &str) -> bool {
        // Restricts the request and its redirects to HTTP and HTTPS. Older
        // libcurl versions follow redirects to FTP by default.
        let restrict = self
            .easy
            .setopt(CurlOpt::Protocols(E::CURLPROTO_HTTP | E::CURLPROTO_HTTPS))
            == E::CURLE_OK
            && self.easy.setopt(CurlOpt::RedirProtocols(
                E::CURLPROTO_HTTP | E::CURLPROTO_HTTPS,
            )) == E::CURLE_OK;
        if !restrict
            // CURLOPT_NOSIGNAL keeps the timeouts from using signals in a
            // multithreaded process.
            || self.easy.setopt(CurlOpt::NoSignal(true)) != E::CURLE_OK
            || self
                .easy
                .setopt(CurlOpt::ConnectTimeout(CONNECT_TIMEOUT_SECONDS))
                != E::CURLE_OK
            || self
                .easy
                .setopt(CurlOpt::LowSpeedLimit(LOW_SPEED_LIMIT_BYTES_PER_SECOND))
                != E::CURLE_OK
            || self
                .easy
                .setopt(CurlOpt::LowSpeedTime(LOW_SPEED_TIME_SECONDS))
                != E::CURLE_OK
        {
            return false;
        }
        if proxy.is_empty() {
            return true;
        }
        // An empty CURLOPT_NOPROXY overrides the no_proxy environment variable,
        // and the proxy's CONNECT reply is kept out of the header callback.
        self.easy.setopt(CurlOpt::Proxy(proxy)) == E::CURLE_OK
            && self.easy.setopt(CurlOpt::NoProxy("")) == E::CURLE_OK
            && self.easy.setopt(CurlOpt::SuppressConnectHeaders(true)) == E::CURLE_OK
    }

    /// `LibcurlNetworkFetcherImpl::PostRequest`.
    fn post_request(mut self, job: PostJob) {
        self.easy.reset();

        let mut headers = vec![format!("Content-Type: {}", job.content_type)];
        for (key, value) in &job.post_additional_headers {
            headers.push(format!("{key}: {value}"));
        }

        let options_ok = self.easy.setopt(CurlOpt::Url(&job.url)) == E::CURLE_OK
            && self.easy.setopt(CurlOpt::HttpPost) == E::CURLE_OK
            && self.set_transfer_options(&job.proxy)
            && self.easy.setopt(CurlOpt::UserAgent(&job.user_agent)) == E::CURLE_OK
            && self.easy.setopt(CurlOpt::HttpHeader(&headers)) == E::CURLE_OK
            && self
                .easy
                .setopt(CurlOpt::PostFieldSize(job.post_data.len() as i64))
                == E::CURLE_OK
            && self.easy.setopt(CurlOpt::PostFields(&job.post_data)) == E::CURLE_OK
            // CURLOPT_NOPROGRESS 0: the progress callback reports the response.
            && self.easy.setopt(CurlOpt::NoProgress(false)) == E::CURLE_OK;
        if !options_ok {
            self.transfer.post(Event::PostRequestComplete {
                body: None,
                net_error: E::CURLE_FAILED_INIT,
                etag: String::new(),
                x_cup_server_proof: String::new(),
                set_cookie: String::new(),
                x_retry_after: -1,
            });
            return;
        }

        let result = self.easy.perform(&mut self.transfer);
        if result == E::CURLE_OK {
            let body_size = self.transfer.body().len() as i64;
            self.transfer
                .report_response_started(&mut self.easy, body_size);
        }

        let x_retry_after =
            string_to_int::<i32>(&self.transfer.header_value(HEADER_X_RETRY_AFTER)).unwrap_or(-1);
        let body = String::from_utf8_lossy(self.transfer.body()).into_owned();
        self.transfer.post(Event::PostRequestComplete {
            body: Some(body),
            net_error: result,
            etag: self.transfer.header_value(HEADER_ETAG),
            x_cup_server_proof: self.transfer.header_value(HEADER_X_CUP_SERVER_PROOF),
            set_cookie: self.transfer.header_value(HEADER_SET_COOKIE),
            x_retry_after: i64::from(x_retry_after),
        });
    }

    /// `LibcurlNetworkFetcherImpl::DownloadToFile`.
    fn download_to_file(mut self, job: DownloadJob) {
        // base::File with FLAG_CREATE_ALWAYS and FLAG_WRITE.
        match File::create(&job.file_path) {
            Ok(file) => self.transfer.dest = Destination::File(file),
            Err(_) => {
                self.transfer
                    .post(Event::DownloadToFileComplete(E::CURLE_WRITE_ERROR, 0));
                return;
            }
        }

        self.easy.reset();
        let options_ok = self.easy.setopt(CurlOpt::Url(&job.url)) == E::CURLE_OK
            && self.easy.setopt(CurlOpt::HttpGet) == E::CURLE_OK
            && self.set_transfer_options(&job.proxy)
            && self.easy.setopt(CurlOpt::FollowLocation(true)) == E::CURLE_OK
            && self.easy.setopt(CurlOpt::MaxRedirs(MAX_REDIRECTS)) == E::CURLE_OK
            && self.easy.setopt(CurlOpt::UserAgent(&job.user_agent)) == E::CURLE_OK
            && self.easy.setopt(CurlOpt::NoProgress(false)) == E::CURLE_OK;
        if !options_ok {
            self.transfer
                .post(Event::DownloadToFileComplete(E::CURLE_FAILED_INIT, 0));
            return;
        }

        let result = self.easy.perform(&mut self.transfer);
        let downloaded_bytes = if result == E::CURLE_OK {
            // A failed query leaves the count at 0, as in C++.
            self.easy.size_download().unwrap_or(0)
        } else {
            0
        };
        if result == E::CURLE_OK {
            self.transfer
                .report_response_started(&mut self.easy, downloaded_bytes);
        }

        // update_client expects a cancelled download to complete with ERR_ABORTED.
        let net_error = if result == E::CURLE_ABORTED_BY_CALLBACK {
            ERR_ABORTED
        } else {
            result
        };
        self.transfer.close_file();
        self.transfer
            .post(Event::DownloadToFileComplete(net_error, downloaded_bytes));
    }
}

/// A libcurl fetcher. It performs one transfer, as update_client uses it: a
/// second transfer is a programming error and panics.
pub struct LibcurlNetworkFetcher<E: CurlEasy> {
    /// The easy handle, until the transfer takes it.
    easy: RefCell<Option<E>>,
    transfer_started: Cell<bool>,
    id: u64,
    proxy: String,
    user_agent: String,
    poster: RemotePoster,
}

impl<E: CurlEasy + 'static> LibcurlNetworkFetcher<E> {
    /// `LibcurlNetworkFetcher::Create`. Returns `None` if the easy handle
    /// cannot be made. `proxy` is a proxy in libcurl's syntax, such as
    /// "http://proxy:3128"; empty means libcurl's defaults, which honor the
    /// proxy environment variables. `user_agent` is `GetUpdaterUserAgent()`.
    /// The callbacks run on the thread of `callback_queue`, which the fetcher
    /// must be used on.
    pub fn create<L: CurlLibrary<Easy = E>>(
        library: &L,
        proxy: String,
        user_agent: String,
        callback_queue: RemotePoster,
    ) -> Option<Self> {
        let easy = library.easy_init()?;
        Some(Self {
            easy: RefCell::new(Some(easy)),
            transfer_started: Cell::new(false),
            id: NEXT_FETCHER_ID.fetch_add(1, Ordering::Relaxed),
            proxy,
            user_agent,
            poster: callback_queue,
        })
    }

    /// Registers the callbacks, and starts `run` on a thread with the handle.
    fn start<J: Send + 'static>(
        &self,
        callbacks: Callbacks,
        cancel: Option<Arc<AtomicBool>>,
        job: J,
        run: fn(Worker<E>, J),
    ) {
        CALLBACKS.with(|map| {
            map.borrow_mut().insert(self.id, callbacks);
        });
        let easy = self.easy.borrow_mut().take();
        let Some(easy) = easy else {
            // The handle is taken only by the one transfer that the assert
            // in the caller allows.
            unreachable!("the easy handle is taken by the one transfer");
        };
        let worker = Worker {
            easy,
            transfer: Transfer::new(self.id, self.poster.clone(), cancel, E::CURL_MAX_WRITE_SIZE),
        };
        // The transfer is detached, as the impl of the C++ fetcher outlives
        // its owner until its last task has run.
        std::thread::spawn(move || run(worker, job));
    }
}

impl<E: CurlEasy + 'static> NetworkFetcher for LibcurlNetworkFetcher<E> {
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
        assert!(
            !self.transfer_started.replace(true),
            "A LibcurlNetworkFetcher performs a single transfer."
        );
        let callbacks = Callbacks {
            response_started: Some(response_started_callback),
            progress: Some(progress_callback),
            post_request_complete: Some(post_request_complete_callback),
            download_to_file_complete: None,
        };
        // GURL specs are canonical ASCII.
        let job = PostJob {
            url: String::from_utf8_lossy(url.spec()).into_owned(),
            post_data: post_data.as_bytes().to_vec(),
            content_type: content_type.to_owned(),
            post_additional_headers: post_additional_headers.clone(),
            proxy: self.proxy.clone(),
            user_agent: self.user_agent.clone(),
        };
        self.start(callbacks, None, job, Worker::post_request);
    }

    fn download_to_file(
        &self,
        url: &GURL,
        file_path: &std::path::Path,
        response_started_callback: ResponseStartedCallback,
        progress_callback: ProgressCallback,
        download_to_file_complete_callback: DownloadToFileCompleteCallback,
    ) -> Box<dyn FnOnce()> {
        assert!(
            !self.transfer_started.replace(true),
            "A LibcurlNetworkFetcher performs a single transfer."
        );
        let callbacks = Callbacks {
            response_started: Some(response_started_callback),
            progress: Some(progress_callback),
            post_request_complete: None,
            download_to_file_complete: Some(download_to_file_complete_callback),
        };
        let cancel_flag = Arc::new(AtomicBool::new(false));
        let job = DownloadJob {
            url: String::from_utf8_lossy(url.spec()).into_owned(),
            file_path: file_path.to_path_buf(),
            proxy: self.proxy.clone(),
            user_agent: self.user_agent.clone(),
        };
        self.start(
            callbacks,
            Some(cancel_flag.clone()),
            job,
            Worker::download_to_file,
        );
        // The cancel closure sets the flag, which the progress callback reads.
        Box::new(move || cancel_flag.store(true, Ordering::SeqCst))
    }
}
