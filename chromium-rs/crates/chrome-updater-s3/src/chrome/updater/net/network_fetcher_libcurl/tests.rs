// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `network_fetcher_libcurl`, with a fake easy handle in place of
//! libcurl and of the test server. The fake answers the requests of the C++
//! tests with the responses that those tests expect.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use chromium_base::task::TaskQueue;
use components_update_client_s1::network::NetworkFetcher;
use net_base_s2::net_error_list::{ERR_ABORTED, OK};
use url_parse_s1::gurl;
use url_s2::gurl::GURL;

use super::{
    CurlEasy, CurlInfo, CurlLibrary, CurlOpt, CurlSink, Destination, LibcurlNetworkFetcher,
    Transfer,
};

const CRX_BODY: &str = "crx-bytes";
const UPDATE_RESPONSE: &str = "<response protocol=\"3.1\"/>";
/// The proxy that the fake accepts. Any other proxy refuses connections.
const PROXY: &str = "http://127.0.0.1:8080";
const REFUSED_PROXY: &str = "http://127.0.0.1:9";
/// The server that the tests name without a proxy.
const SERVER: &str = "http://127.0.0.1:8000";

/// A host that only the proxy can resolve, so a proxied request must reach the
/// proxy as sent.
fn origin_url(path: &str) -> String {
    format!("http://downloads.example.com{path}")
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ReceivedRequest {
    method: String,
    host: String,
    path: String,
    content: String,
}

fn request(method: &str, host: &str, path: &str, content: &str) -> ReceivedRequest {
    ReceivedRequest {
        method: method.to_owned(),
        host: host.to_owned(),
        path: path.to_owned(),
        content: content.to_owned(),
    }
}

/// Runs when a request arrives, with its path.
type RequestHook = Box<dyn Fn(&str) + Send>;

/// The server of the fake: what it has received, and a hook that runs when a
/// request arrives.
#[derive(Default)]
struct Network {
    requests: Mutex<Vec<ReceivedRequest>>,
    on_request: Mutex<Option<RequestHook>>,
}

impl Network {
    fn record(&self, received: ReceivedRequest) {
        let path = received.path.clone();
        self.requests.lock().unwrap().push(received);
        if let Some(hook) = self.on_request.lock().unwrap().as_ref() {
            hook(&path);
        }
    }

    fn requests(&self) -> Vec<ReceivedRequest> {
        self.requests.lock().unwrap().clone()
    }
}

/// The library of the fake.
struct FakeLibrary {
    network: Arc<Network>,
}

impl CurlLibrary for FakeLibrary {
    type Easy = FakeEasy;

    fn easy_init(&self) -> Option<FakeEasy> {
        Some(FakeEasy::new(self.network.clone()))
    }
}

/// The response of the fake: the status, the location of a redirect, and the
/// body.
struct Response {
    code: i32,
    location: Option<String>,
    body: &'static str,
}

fn route(path: &str) -> Response {
    let (code, location, body) = match path {
        "/update.crx" => (200, None, CRX_BODY),
        "/redirect" => (302, Some(origin_url("/update.crx")), "moved"),
        "/redirect-to-ftp" => (302, Some("ftp://ftp.example.com/update.crx".into()), ""),
        "/service/update2" => (200, None, UPDATE_RESPONSE),
        // No body: libcurl's progress callback never sees this response.
        _ => (404, None, ""),
    };
    Response {
        code,
        location,
        body,
    }
}

/// Splits `http://host/path` into the scheme, the host and the path.
fn split_url(url: &str) -> (&str, &str, &str) {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let (host, path) = match rest.find('/') {
        Some(pos) => (&rest[..pos], &rest[pos..]),
        None => (rest, "/"),
    };
    (scheme, host, path)
}

/// The easy handle of the fake. Its options are the ones the fetcher sets.
struct FakeEasy {
    network: Arc<Network>,
    url: Option<String>,
    post: bool,
    post_fields: Vec<u8>,
    proxy: Option<String>,
    protocols: i64,
    redir_protocols: i64,
    follow_location: bool,
    max_redirects: i64,
    response_code: i32,
    size_download: i64,
    /// CURLOPT_NOPROGRESS. libcurl's default after a reset is 1: the progress
    /// callback is not called.
    no_progress: bool,
}

impl FakeEasy {
    fn new(network: Arc<Network>) -> Self {
        Self {
            network,
            url: None,
            post: false,
            post_fields: Vec::new(),
            proxy: None,
            protocols: 0,
            redir_protocols: 0,
            follow_location: false,
            max_redirects: 0,
            response_code: 0,
            size_download: 0,
            no_progress: true,
        }
    }

    // The error codes of the fake. They are labels, not libcurl's values.
    const CURLE_UNSUPPORTED_PROTOCOL: i32 = 103;
    const CURLE_COULDNT_CONNECT: i32 = 104;
    const CURLE_TOO_MANY_REDIRECTS: i32 = 105;

    /// What `/hang` does: it waits for the cancel flag, as the transfer waits
    /// for a server that never answers.
    fn hang(&mut self, sink: &mut dyn CurlSink) -> i32 {
        // Without progress libcurl never calls the callback, so a cancel could
        // not reach the transfer. The fake ends the wait at once instead.
        if self.no_progress {
            return Self::CURLE_OK;
        }
        loop {
            if sink.xferinfo(&mut *self, 0, 0, 0, 0) != 0 {
                return Self::CURLE_ABORTED_BY_CALLBACK;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl CurlInfo for FakeEasy {
    fn response_code(&mut self) -> Result<i32, i32> {
        Ok(self.response_code)
    }

    fn size_download(&mut self) -> Result<i64, i32> {
        Ok(self.size_download)
    }
}

impl CurlEasy for FakeEasy {
    const CURLE_OK: i32 = 0;
    const CURLE_FAILED_INIT: i32 = 100;
    const CURLE_WRITE_ERROR: i32 = 101;
    const CURLE_ABORTED_BY_CALLBACK: i32 = 102;
    const CURLPROTO_HTTP: i64 = 1;
    const CURLPROTO_HTTPS: i64 = 2;
    const CURL_MAX_WRITE_SIZE: usize = 16_384;

    fn reset(&mut self) {
        let network = self.network.clone();
        *self = Self::new(network);
    }

    fn setopt(&mut self, opt: CurlOpt<'_>) -> i32 {
        match opt {
            CurlOpt::Url(url) => self.url = Some(url.to_owned()),
            CurlOpt::HttpGet => self.post = false,
            CurlOpt::HttpPost => self.post = true,
            CurlOpt::PostFields(data) => self.post_fields = data.to_vec(),
            CurlOpt::Proxy(proxy) => self.proxy = Some(proxy.to_owned()),
            CurlOpt::Protocols(protocols) => self.protocols = protocols,
            CurlOpt::RedirProtocols(protocols) => self.redir_protocols = protocols,
            CurlOpt::FollowLocation(follow) => self.follow_location = follow,
            CurlOpt::MaxRedirs(max) => self.max_redirects = max,
            CurlOpt::NoProgress(no_progress) => self.no_progress = no_progress,
            CurlOpt::PostFieldSize(_)
            | CurlOpt::HttpHeader(_)
            | CurlOpt::UserAgent(_)
            | CurlOpt::NoSignal(_)
            | CurlOpt::ConnectTimeout(_)
            | CurlOpt::LowSpeedLimit(_)
            | CurlOpt::LowSpeedTime(_)
            | CurlOpt::NoProxy(_)
            | CurlOpt::SuppressConnectHeaders(_) => {}
        }
        Self::CURLE_OK
    }

    fn perform(&mut self, sink: &mut dyn CurlSink) -> i32 {
        let Some(mut url) = self.url.clone() else {
            return Self::CURLE_FAILED_INIT;
        };
        let mut redirects = 0;
        loop {
            let (scheme, host, path) = split_url(&url);
            // The first request is limited by PROTOCOLS, the redirects by
            // REDIR_PROTOCOLS.
            let allowed = if redirects == 0 {
                self.protocols
            } else {
                self.redir_protocols
            };
            let bit = match scheme {
                "http" => Self::CURLPROTO_HTTP,
                "https" => Self::CURLPROTO_HTTPS,
                _ => 0,
            };
            if bit == 0 || allowed & bit == 0 {
                return Self::CURLE_UNSUPPORTED_PROTOCOL;
            }
            if let Some(proxy) = &self.proxy {
                if proxy.as_str() != PROXY {
                    return Self::CURLE_COULDNT_CONNECT;
                }
            }

            let content = if self.post {
                String::from_utf8_lossy(&self.post_fields).into_owned()
            } else {
                String::new()
            };
            self.network.record(request(
                if self.post { "POST" } else { "GET" },
                host,
                path,
                &content,
            ));
            if path == "/hang" {
                return self.hang(sink);
            }

            let response = route(path);
            self.response_code = response.code;
            self.size_download = 0;
            if sink.header(format!("HTTP/1.1 {} Status\r\n", response.code).as_bytes()) == 0 {
                return Self::CURLE_WRITE_ERROR;
            }
            if let Some(location) = &response.location {
                let line = format!("Location: {location}\r\n");
                if sink.header(line.as_bytes()) == 0 {
                    return Self::CURLE_WRITE_ERROR;
                }
            }
            sink.header(b"\r\n");

            let body = response.body.as_bytes();
            let length = body.len() as i64;
            let is_redirect = (300..400).contains(&response.code);
            if self.follow_location && is_redirect {
                // A followed redirect's body is not written, but libcurl still
                // reports its progress.
                if !body.is_empty()
                    && !self.no_progress
                    && sink.xferinfo(&mut *self, length, length, 0, 0) != 0
                {
                    return Self::CURLE_ABORTED_BY_CALLBACK;
                }
                let Some(location) = response.location else {
                    return Self::CURLE_WRITE_ERROR;
                };
                if redirects >= self.max_redirects {
                    return Self::CURLE_TOO_MANY_REDIRECTS;
                }
                redirects += 1;
                url = location;
                continue;
            }

            if !body.is_empty() {
                if sink.write(body) != body.len() {
                    return Self::CURLE_WRITE_ERROR;
                }
                self.size_download = length;
                if !self.no_progress && sink.xferinfo(&mut *self, length, length, 0, 0) != 0 {
                    return Self::CURLE_ABORTED_BY_CALLBACK;
                }
            }
            return Self::CURLE_OK;
        }
    }
}

/// A directory of the test, removed when the test ends.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "libcurl-fetcher-test-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&path).expect("create the temp dir");
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The outcome of a download, as the callbacks saw it.
#[derive(Default)]
struct DownloadOutcome {
    net_error: Option<i32>,
    content_size: i64,
    response: Option<(i32, i64)>,
    /// Set if progress was reported before the response was.
    progress_before_response: bool,
}

/// The outcome of a post request, as the callbacks saw it.
#[derive(Default)]
struct PostOutcome {
    body: Option<Option<String>>,
    net_error: Option<i32>,
    response: Option<(i32, i64)>,
    progress_calls: usize,
}

struct Harness {
    queue: TaskQueue,
    network: Arc<Network>,
    library: FakeLibrary,
    dir: TempDir,
}

impl Harness {
    fn new() -> Self {
        let network = Arc::new(Network::default());
        Self {
            queue: TaskQueue::default(),
            library: FakeLibrary {
                network: network.clone(),
            },
            network,
            dir: TempDir::new(),
        }
    }

    fn download_path(&self) -> PathBuf {
        self.dir.0.join("download")
    }

    /// `proxy` is passed to the fetcher as is; empty means no proxy.
    fn make_fetcher(&self, proxy: &str) -> LibcurlNetworkFetcher<FakeEasy> {
        LibcurlNetworkFetcher::create(
            &self.library,
            proxy.to_owned(),
            "Updater 1.2.3.4".to_owned(),
            self.queue.remote_poster(),
        )
        .expect("the fake makes a handle")
    }

    /// Runs the queue until `done` holds.
    fn wait_until(&self, done: impl Fn() -> bool) {
        self.queue.run_until_idle();
        while !done() {
            assert!(
                self.queue.run_until_remote_task(Duration::from_secs(10)),
                "the transfer did not complete"
            );
        }
        self.queue.run_until_idle();
    }

    /// Downloads `url` and waits for completion. If `cancel` is set, runs the
    /// cancel closure once the server has received the request, so the transfer
    /// is cancelled while it waits on the server.
    fn download(
        &self,
        fetcher: &LibcurlNetworkFetcher<FakeEasy>,
        url: &GURL,
        cancel: bool,
    ) -> DownloadOutcome {
        let outcome = Rc::new(RefCell::new(DownloadOutcome::default()));
        let done = Rc::new(Cell::new(false));
        let (request_tx, request_rx) = mpsc::channel();
        if cancel {
            *self.network.on_request.lock().unwrap() = Some(Box::new(move |path: &str| {
                if path == "/hang" {
                    let _ = request_tx.send(());
                }
            }));
        }

        let response_outcome = outcome.clone();
        let progress_outcome = outcome.clone();
        let complete_outcome = outcome.clone();
        let complete_done = done.clone();
        let cancel_closure = fetcher.download_to_file(
            url,
            &self.download_path(),
            Rc::new(move |response_code, content_length| {
                response_outcome.borrow_mut().response = Some((response_code, content_length));
            }),
            Rc::new(move |_current| {
                let mut outcome = progress_outcome.borrow_mut();
                if outcome.response.is_none() {
                    outcome.progress_before_response = true;
                }
            }),
            Box::new(move |net_error, content_size| {
                let mut outcome = complete_outcome.borrow_mut();
                outcome.net_error = Some(net_error);
                outcome.content_size = content_size;
                complete_done.set(true);
            }),
        );
        if cancel {
            request_rx
                .recv_timeout(Duration::from_secs(10))
                .expect("the server receives the request");
            cancel_closure();
        }
        self.wait_until(|| done.get());
        Rc::try_unwrap(outcome)
            .ok()
            .expect("no callback is left")
            .into_inner()
    }

    /// Posts `data` to `url` and waits for completion.
    fn post(
        &self,
        fetcher: &LibcurlNetworkFetcher<FakeEasy>,
        url: &GURL,
        data: &str,
    ) -> PostOutcome {
        let outcome = Rc::new(RefCell::new(PostOutcome::default()));
        let done = Rc::new(Cell::new(false));
        let response_outcome = outcome.clone();
        let progress_outcome = outcome.clone();
        let complete_outcome = outcome.clone();
        let complete_done = done.clone();
        fetcher.post_request(
            url,
            data,
            "application/xml",
            &Default::default(),
            Rc::new(move |response_code, content_length| {
                response_outcome.borrow_mut().response = Some((response_code, content_length));
            }),
            Rc::new(move |_current| {
                progress_outcome.borrow_mut().progress_calls += 1;
            }),
            Box::new(
                move |body, net_error, _etag, _proof, _cookie, _retry_after| {
                    let mut outcome = complete_outcome.borrow_mut();
                    outcome.body = Some(body);
                    outcome.net_error = Some(net_error);
                    complete_done.set(true);
                },
            ),
        );
        self.wait_until(|| done.get());
        Rc::try_unwrap(outcome)
            .ok()
            .expect("no callback is left")
            .into_inner()
    }

    fn read_download(&self) -> String {
        std::fs::read_to_string(self.download_path()).expect("the download exists")
    }
}

#[test]
fn downloads_file() {
    let harness = Harness::new();
    let fetcher = harness.make_fetcher("");
    let outcome = harness.download(&fetcher, &gurl(&format!("{SERVER}/update.crx")), false);

    assert_eq!(outcome.net_error, Some(OK));
    assert_eq!(outcome.content_size, CRX_BODY.len() as i64);
    assert_eq!(harness.read_download(), CRX_BODY);
    assert_eq!(outcome.response, Some((200, CRX_BODY.len() as i64)));
}

#[test]
fn downloads_through_proxy() {
    let harness = Harness::new();
    let fetcher = harness.make_fetcher(PROXY);
    let outcome = harness.download(&fetcher, &gurl(&origin_url("/update.crx")), false);

    assert_eq!(outcome.net_error, Some(OK));
    assert_eq!(harness.read_download(), CRX_BODY);
    assert_eq!(
        harness.network.requests(),
        vec![request("GET", "downloads.example.com", "/update.crx", "")]
    );
}

#[test]
fn post_reports_progress_of_response_with_body() {
    let harness = Harness::new();
    let fetcher = harness.make_fetcher("");
    let outcome = harness.post(
        &fetcher,
        &gurl(&format!("{SERVER}/service/update2")),
        "<request/>",
    );

    assert_eq!(outcome.net_error, Some(OK));
    // The progress of a post's response is reported, as the C++ code turns the
    // progress callback on for posts.
    assert_eq!(outcome.progress_calls, 1);
    assert_eq!(outcome.response, Some((200, UPDATE_RESPONSE.len() as i64)));
}

#[test]
fn file_destination_writes_all_of_a_write() {
    let queue = TaskQueue::default();
    let dir = TempDir::new();
    let path = dir.0.join("file");
    let mut transfer = Transfer::new(1, queue.remote_poster(), None, 16_384);
    transfer.dest = Destination::File(std::fs::File::create(&path).expect("create the file"));
    let data = vec![b'x'; 10_000];
    assert_eq!(transfer.write(&data), data.len());
    transfer.close_file();
    assert_eq!(std::fs::read(&path).expect("read the file"), data);
}

#[test]
fn posts_through_proxy() {
    let harness = Harness::new();
    let fetcher = harness.make_fetcher(PROXY);
    let outcome = harness.post(
        &fetcher,
        &gurl(&origin_url("/service/update2")),
        "<request/>",
    );

    assert_eq!(outcome.net_error, Some(OK));
    assert_eq!(outcome.body, Some(Some(UPDATE_RESPONSE.to_owned())));
    assert_eq!(outcome.response, Some((200, UPDATE_RESPONSE.len() as i64)));
    assert_eq!(
        harness.network.requests(),
        vec![request(
            "POST",
            "downloads.example.com",
            "/service/update2",
            "<request/>"
        )]
    );
}

#[test]
fn follows_redirects() {
    let harness = Harness::new();
    let fetcher = harness.make_fetcher(PROXY);
    let outcome = harness.download(&fetcher, &gurl(&origin_url("/redirect")), false);

    assert_eq!(outcome.net_error, Some(OK));
    assert_eq!(harness.read_download(), CRX_BODY);
    assert_eq!(outcome.response, Some((200, CRX_BODY.len() as i64)));
    // The redirect's own body is not progress of the download.
    assert!(!outcome.progress_before_response);
    assert_eq!(
        harness.network.requests(),
        vec![
            request("GET", "downloads.example.com", "/redirect", ""),
            request("GET", "downloads.example.com", "/update.crx", ""),
        ]
    );
}

#[test]
fn does_not_follow_redirect_to_non_http_scheme() {
    let harness = Harness::new();
    let fetcher = harness.make_fetcher("");
    let outcome = harness.download(&fetcher, &gurl(&format!("{SERVER}/redirect-to-ftp")), false);

    assert_eq!(
        outcome.net_error,
        Some(FakeEasy::CURLE_UNSUPPORTED_PROTOCOL)
    );
    assert_eq!(outcome.response, None);
    assert_eq!(
        harness
            .network
            .requests()
            .iter()
            .map(|received| received.path.as_str())
            .collect::<Vec<_>>(),
        vec!["/redirect-to-ftp"]
    );
}

#[test]
fn reports_status_of_response_without_body() {
    let harness = Harness::new();
    let fetcher = harness.make_fetcher("");
    let outcome = harness.download(&fetcher, &gurl(&format!("{SERVER}/missing.crx")), false);

    assert_eq!(outcome.net_error, Some(OK));
    assert_eq!(outcome.response, Some((404, 0)));
}

#[test]
fn post_reports_status_of_response_without_body() {
    let harness = Harness::new();
    let fetcher = harness.make_fetcher("");
    let outcome = harness.post(&fetcher, &gurl(&format!("{SERVER}/missing")), "<request/>");

    assert_eq!(outcome.net_error, Some(OK));
    assert_eq!(outcome.response, Some((404, 0)));
    // The request body's upload is not download progress.
    assert_eq!(outcome.progress_calls, 0);
}

#[test]
fn cancel_completes_with_err_aborted() {
    let harness = Harness::new();
    let fetcher = harness.make_fetcher("");
    let outcome = harness.download(&fetcher, &gurl(&format!("{SERVER}/hang")), true);

    assert_eq!(outcome.net_error, Some(ERR_ABORTED));
    assert_eq!(outcome.response, None);
    // The transfer was cancelled while blocked on the server's response.
    assert_eq!(
        harness
            .network
            .requests()
            .iter()
            .map(|received| received.path.as_str())
            .collect::<Vec<_>>(),
        vec!["/hang"]
    );
}

#[test]
#[should_panic(expected = "performs a single transfer.")]
fn rejects_second_transfer() {
    let harness = Harness::new();
    let fetcher = harness.make_fetcher("");
    let first = harness.post(
        &fetcher,
        &gurl(&format!("{SERVER}/service/update2")),
        "<request/>",
    );
    assert_eq!(first.net_error, Some(OK));

    harness.post(
        &fetcher,
        &gurl(&format!("{SERVER}/service/update2")),
        "<request/>",
    );
}

#[test]
fn fails_when_proxy_refuses_connections() {
    let harness = Harness::new();
    let fetcher = harness.make_fetcher(REFUSED_PROXY);
    let outcome = harness.download(&fetcher, &gurl(&origin_url("/update.crx")), false);

    assert_eq!(outcome.net_error, Some(FakeEasy::CURLE_COULDNT_CONNECT));
    assert_eq!(outcome.response, None);
    assert!(harness.network.requests().is_empty());
}

#[test]
fn post_fails_when_proxy_refuses_connections() {
    let harness = Harness::new();
    let fetcher = harness.make_fetcher(REFUSED_PROXY);
    let outcome = harness.post(
        &fetcher,
        &gurl(&origin_url("/service/update2")),
        "<request/>",
    );

    assert_eq!(outcome.net_error, Some(FakeEasy::CURLE_COULDNT_CONNECT));
    assert_eq!(outcome.response, None);
    assert!(harness.network.requests().is_empty());
}

#[test]
fn fails_when_download_file_cannot_be_created() {
    let harness = Harness::new();
    let fetcher = harness.make_fetcher("");
    // The directory of the download does not exist.
    let url = gurl(&format!("{SERVER}/update.crx"));
    let missing = harness.dir.0.join("missing").join("download");
    let outcome = Rc::new(RefCell::new(None));
    let complete = outcome.clone();
    let done = Rc::new(Cell::new(false));
    let complete_done = done.clone();
    let _cancel = fetcher.download_to_file(
        &url,
        &missing,
        Rc::new(|_, _| {}),
        Rc::new(|_| {}),
        Box::new(move |net_error, _| {
            *complete.borrow_mut() = Some(net_error);
            complete_done.set(true);
        }),
    );
    harness.wait_until(|| done.get());

    assert_eq!(*outcome.borrow(), Some(FakeEasy::CURLE_WRITE_ERROR));
    assert!(harness.network.requests().is_empty());
}
