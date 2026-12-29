// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! The network side of the loader tests. It replaces the `EmbeddedTestServer`
//! and the network service of `simple_url_loader_unittest.cc`: a
//! `URLLoaderFactory` that answers every request with a script. The script for
//! a URL is what the C++ test server answers for that URL, so the tests see the
//! same messages in the same order: `OnReceiveResponse` with a body pipe, the
//! body bytes, then `OnComplete`.
//!
//! [`Helper`] is `SimpleLoaderTestHelper`: it starts the loader for one
//! [`DownloadType`], records what the callback or stream consumer got, and
//! checks the file results as the C++ helper does.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use chromium_base::task::TaskQueue;
use chromium_base::time::TimeTicks;
use chromium_mojom::bindings::{self, PendingReceiver, PendingRemote, Receiver, Remote};
use chromium_mojom::services::network::public::mojom::http_request_headers::HttpRequestHeadersUpdateParams;
use chromium_mojom::services::network::public::mojom::http_response_headers::HttpResponseHeaders;
use chromium_mojom::services::network::public::mojom::mutable_network_traffic_annotation_tag::MutableNetworkTrafficAnnotationTag;
use chromium_mojom::services::network::public::mojom::url_loader::{
    URLLoader, URLLoaderClient, URLRequestRedirectInfo,
};
use chromium_mojom::services::network::public::mojom::url_loader_completion_status::URLLoaderCompletionStatus;
use chromium_mojom::services::network::public::mojom::url_loader_factory::URLLoaderFactory;
use chromium_mojom::services::network::public::mojom::url_request::{
    DataElement, DataElementFile, URLRequest,
};
use chromium_mojom::services::network::public::mojom::url_response_head::URLResponseHead;
use net_base_s2::net_error_list::{ERR_FAILED, ERR_FILE_NOT_FOUND, OK};
use net_extras_s1::redirect_info::RedirectInfo;
use services_network_s3::simple_url_loader_stream_consumer::SimpleURLLoaderStreamConsumer;
use services_network_s4::url_loader_completion_status::from_error_code;
use url_s2::gurl::GURL;

use super::SimpleURLLoader;

/// What the scripted server answers for one request.
#[derive(Clone, Debug, Default)]
pub(super) struct Reply {
    /// The raw status line and headers, as `HttpResponseHeaders` holds them.
    /// `None` means no response is received at all.
    pub head: Option<Vec<u8>>,
    /// The body bytes, written to the body pipe before it is closed.
    pub body: Vec<u8>,
    /// The completion status that `OnComplete` carries.
    pub status: URLLoaderCompletionStatus,
    /// When true the server never answers: no message is sent at all, so the
    /// request stays in progress until the connection is dropped.
    pub silent: bool,
    /// When set, the reply is a redirect: `OnReceiveRedirect` is sent with this
    /// `net::RedirectInfo` and `head`, and the request waits for
    /// `FollowRedirect`. The body and the completion status are not sent.
    pub redirect: Option<RedirectInfo>,
    /// When set, the reply is this sequence of messages, in order, instead of
    /// the reply described by the fields above. It is for tests that close pipes
    /// or send messages out of order.
    pub events: Option<Vec<Event>>,
}

/// One message of a scripted reply, or one pipe action, in the order that the
/// test sends them.
#[derive(Clone, Debug)]
pub(super) enum Event {
    /// `OnReceiveResponse` with `head`, and a body pipe when `body` is set.
    Response { head: Vec<u8>, body: bool },
    /// `OnReceiveRedirect` with `info` and the response head `head`.
    Redirect { info: RedirectInfo, head: Vec<u8> },
    /// Writes `data` to the body pipe.
    BodyData(Vec<u8>),
    /// Closes the body pipe, which completes the body.
    BodyClosed,
    /// `OnComplete` with `status`.
    Complete(URLLoaderCompletionStatus),
}

impl Reply {
    /// A response with status line `HTTP/1.1 <code> <reason>` and `body`,
    /// completing with OK and the body length.
    pub(super) fn ok(code: u16, body: &[u8]) -> Self {
        let head = format!(
            "HTTP/1.1 {code} Status\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        let mut status = from_error_code(OK, TimeTicks::default());
        status.decoded_body_length.size = body.len() as u64;
        Self {
            head: Some(wire_head(head.as_bytes())),
            body: body.to_vec(),
            status,
            silent: false,
            redirect: None,
            events: None,
        }
    }

    /// A reply that fails with `error` before any response head, as when the
    /// server closes the socket (`OnComplete` only).
    pub(super) fn failed_before_headers(error: i32) -> Self {
        Self {
            head: None,
            body: Vec::new(),
            status: from_error_code(error, TimeTicks::default()),
            silent: false,
            redirect: None,
            events: None,
        }
    }

    /// A reply that never arrives.
    pub(super) fn hung() -> Self {
        Self {
            silent: true,
            ..Self::default()
        }
    }

    /// A redirect with status `code` to `new_url`, as the C++ test server's
    /// `/server-redirect` sends it: a `Location` header and no body.
    pub(super) fn redirect(code: u16, reason: &str, new_url: &GURL) -> Self {
        let location = String::from_utf8_lossy(new_url.spec());
        let head = format!("HTTP/1.1 {code} {reason}\r\nLocation: {location}\r\n\r\n");
        let info = RedirectInfo {
            status_code: i32::from(code),
            new_method: String::from("GET"),
            new_url: new_url.clone(),
            ..RedirectInfo::default()
        };
        Self {
            head: Some(wire_head(head.as_bytes())),
            redirect: Some(info),
            ..Self::default()
        }
    }

    /// The messages of this reply, in order.
    fn into_events(self) -> Vec<Event> {
        if let Some(events) = self.events {
            return events;
        }
        if self.silent {
            return Vec::new();
        }
        if let Some(info) = self.redirect {
            return vec![Event::Redirect {
                info,
                head: self.head.unwrap_or_default(),
            }];
        }
        let mut events = Vec::new();
        if let Some(head) = self.head {
            events.push(Event::Response { head, body: true });
            events.push(Event::BodyData(self.body));
            events.push(Event::BodyClosed);
        }
        events.push(Event::Complete(self.status));
        events
    }
}

/// Converts a response head written with CR LF line ends into the serialized
/// form that Mojo carries: each line ends with a NUL, and the block ends with
/// one more NUL.
pub(super) fn wire_head(text: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() + 2);
    for line in text.split(|&byte| byte == b'\n') {
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() {
            continue;
        }
        out.extend_from_slice(line);
        out.push(0);
    }
    out.push(0);
    out
}

/// The status line and headers of a response, in the serialized form that
/// Mojo carries: the status line, a NUL, and a NUL that ends the block.
pub(super) fn head_with_status(code: u16) -> URLResponseHead {
    URLResponseHead {
        headers: Some(HttpResponseHeaders {
            headers: format!("HTTP/1.1 {code} Status\0\0").into_bytes(),
        }),
        ..URLResponseHead::default()
    }
}

/// The script of a scripted server: the reply for each request, given the
/// request and the bytes of its upload body (empty when it has none).
type Script = Rc<dyn Fn(&URLRequest, &[u8]) -> Reply>;

/// One request that the scripted server answers. The loader keeps it, and a
/// redirect continues the same request on the same client.
struct Connection {
    /// The client that gets the messages of the request. Taken when the test
    /// closes the client pipe.
    client: RefCell<Option<Remote<dyn URLLoaderClient>>>,
    /// The body pipe of the response, while the server keeps it open.
    body: RefCell<Option<bindings::DataPipeProducer>>,
    /// The request as it was last sent. A redirect changes its URL and headers.
    /// Its upload body has been read and is in `upload`.
    request: RefCell<Option<URLRequest>>,
    /// The upload body that was read. A redirect that keeps the body sends it
    /// again.
    upload: RefCell<Vec<u8>>,
    /// The URL that the pending redirect goes to, until it is followed.
    redirect_to: RefCell<Option<String>>,
}

impl Connection {
    /// Posts `call` to the client, unless the client pipe is closed.
    fn send(&self, call: impl FnOnce(&(dyn URLLoaderClient + 'static)) + 'static) {
        if let Some(client) = self.client.borrow().as_ref() {
            client.call(call);
        }
    }
}

/// Answers a request with `script`, and sends the messages of the reply.
fn answer(
    script: &dyn Fn(&URLRequest, &[u8]) -> Reply,
    requested: &RefCell<Vec<String>>,
    connection: &Connection,
    request: URLRequest,
    upload: Vec<u8>,
) {
    let reply = script(&request, &upload);
    requested.borrow_mut().push(request.url.url.clone());
    *connection.request.borrow_mut() = Some(request);
    *connection.upload.borrow_mut() = upload;
    for event in reply.into_events() {
        run_event(connection, event);
    }
}

/// `OnUploadProgress` for each step of an upload of `total` bytes, as the
/// network service reports it while the body is sent. The last report is the
/// whole body.
fn report_upload_progress(connection: &Connection, total: usize) {
    let total = total as i64;
    let mut position = 0;
    while position < total {
        position = (position + UPLOAD_PROGRESS_STEP).min(total);
        let current = position;
        connection.send(move |c| c.on_upload_progress(current, total, Box::new(|| {})));
    }
}

/// The capacity of the pipe that an upload data pipe element is read into. It
/// holds a whole element, so the getter never waits for a reader.
const UPLOAD_PIPE_CAPACITY: usize = usize::MAX / 2;

/// The size of one read from an upload data pipe.
const UPLOAD_READ_CHUNK: usize = 64 * 1024;

/// Reads the upload body of a request, element by element in order, as the
/// network service does, and calls `done` with its bytes. A file element that
/// cannot be read fails the request with its error. A data pipe element is read
/// through its getter, which writes the whole element before its read returns.
fn read_upload(
    mut elements: std::vec::IntoIter<DataElement>,
    mut body: Vec<u8>,
    done: Box<dyn FnOnce(Result<Vec<u8>, i32>)>,
) {
    let Some(element) = elements.next() else {
        done(Ok(body));
        return;
    };
    match element {
        DataElement::Bytes(bytes) => {
            body.extend_from_slice(&bytes.data);
            read_upload(elements, body, done);
        }
        DataElement::File(file) => match read_file_range(&file) {
            Ok(bytes) => {
                body.extend_from_slice(&bytes);
                read_upload(elements, body, done);
            }
            Err(error) => done(Err(error)),
        },
        DataElement::DataPipe(pipe) => {
            pipe.data_pipe_getter.bind().call(move |getter| {
                let (producer, consumer) = bindings::data_pipe(UPLOAD_PIPE_CAPACITY);
                let failure = Rc::new(Cell::new(None));
                let on_read = failure.clone();
                getter.read(
                    producer,
                    Box::new(move |result: Result<_, i32>| {
                        if let Err(error) = result {
                            on_read.set(Some(error));
                        }
                    }),
                );
                let mut data = Vec::new();
                let mut complete = true;
                loop {
                    match consumer.read(UPLOAD_READ_CHUNK) {
                        Ok(chunk) => data.extend(chunk),
                        Err(bindings::DataPipeError::Closed) => break,
                        Err(_) => {
                            // The getter has not finished, so the body is incomplete.
                            complete = false;
                            break;
                        }
                    }
                }
                if let Some(error) = failure.get() {
                    done(Err(error));
                } else if !complete {
                    done(Err(ERR_FAILED));
                } else {
                    body.extend(data);
                    read_upload(elements, body, done);
                }
            });
        }
        DataElement::ChunkedDataPipe(_) => done(Err(ERR_FAILED)),
    }
}

/// The bytes of a file element: `length` bytes from `offset`, or the rest of the
/// file when `length` is the maximum. A missing file is `ERR_FILE_NOT_FOUND`.
fn read_file_range(file: &DataElementFile) -> Result<Vec<u8>, i32> {
    use std::io::{Read, Seek, SeekFrom};
    let mut handle = std::fs::File::open(&file.path.path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            ERR_FILE_NOT_FOUND
        } else {
            ERR_FAILED
        }
    })?;
    handle
        .seek(SeekFrom::Start(file.offset))
        .map_err(|_| ERR_FAILED)?;
    let mut bytes = Vec::new();
    handle
        .take(file.length)
        .read_to_end(&mut bytes)
        .map_err(|_| ERR_FAILED)?;
    Ok(bytes)
}

/// Does one message or pipe action of a reply.
fn run_event(connection: &Connection, event: Event) {
    match event {
        Event::Response { head, body } => {
            let consumer = body.then(|| {
                // The body pipe holds the whole body, as the scripted body is
                // written in one piece before the test reads it.
                let (producer, consumer) = bindings::data_pipe(BODY_PIPE_CAPACITY);
                *connection.body.borrow_mut() = Some(producer);
                consumer
            });
            let head = URLResponseHead {
                headers: Some(HttpResponseHeaders { headers: head }),
                ..URLResponseHead::default()
            };
            connection.send(move |c| c.on_receive_response(head, consumer, None));
        }
        Event::Redirect { info, head } => {
            *connection.redirect_to.borrow_mut() =
                Some(String::from_utf8_lossy(info.new_url.spec()).into_owned());
            let head = URLResponseHead {
                headers: Some(HttpResponseHeaders { headers: head }),
                ..URLResponseHead::default()
            };
            let redirect = URLRequestRedirectInfo {
                native: bindings::NativeValue::new(info),
            };
            connection.send(move |c| c.on_receive_redirect(redirect, head));
        }
        Event::BodyData(data) => {
            if let Some(producer) = connection.body.borrow().as_ref() {
                let written = producer.write(&data);
                debug_assert_eq!(written.ok(), Some(data.len()));
            }
        }
        Event::BodyClosed => {
            connection.body.borrow_mut().take();
        }
        Event::Complete(status) => connection.send(move |c| c.on_complete(status)),
    }
}

/// The capacity of a scripted body pipe, in bytes. The whole body is written at
/// once, so the capacity must not be less than any body of the tests.
const BODY_PIPE_CAPACITY: usize = usize::MAX / 2;

/// The distance between two upload progress reports, in bytes.
const UPLOAD_PROGRESS_STEP: i64 = 64 * 1024;

/// The URLLoader that the scripted server exposes. `FollowRedirect` sends the
/// request on to the redirect URL, with the headers that the client removed.
struct ScriptedLoader {
    script: Script,
    requested: Rc<RefCell<Vec<String>>>,
    connection: Rc<Connection>,
}

impl URLLoader for ScriptedLoader {
    fn follow_redirect(
        &self,
        headers_update_params: HttpRequestHeadersUpdateParams,
        _new_url: Option<chromium_mojom::url::mojom::url::Url>,
    ) {
        // C++ follows the URL of the redirect it stored, not a URL passed here.
        let Some(to) = self.connection.redirect_to.borrow_mut().take() else {
            return;
        };
        let Some(mut request) = self.connection.request.borrow_mut().take() else {
            return;
        };
        request.url = chromium_mojom::url::mojom::url::Url { url: to };
        // The `modified_headers` of the update are not applied: no test needs them.
        request.headers.headers.retain(|header| {
            !headers_update_params
                .removed_headers
                .iter()
                .any(|removed| removed.eq_ignore_ascii_case(&header.key))
        });
        let upload = self.connection.upload.borrow().clone();
        answer(
            self.script.as_ref(),
            &self.requested,
            &self.connection,
            request,
            upload,
        );
    }

    fn set_priority(
        &self,
        _priority: chromium_mojom::services::network::public::mojom::request_priority::RequestPriority,
        _intra_priority_value: i32,
    ) {
    }
}

/// Serves each request with the reply that `script` gives for it.
pub(super) struct ScriptedFactory {
    script: Script,
    /// The URLs that were requested, in order. A redirect adds its URL.
    pub(super) requested: Rc<RefCell<Vec<String>>>,
    /// Keeps the loader pipes open until the connections are dropped. Each
    /// receiver keeps its connection, which holds the client end.
    loaders: RefCell<Vec<Receiver<dyn URLLoader>>>,
    /// When set, the factory is disconnected: a request gets no pipes at all,
    /// as with a network context that went away (`DisconnectedURLLoader`).
    pub(super) disconnected: std::cell::Cell<bool>,
}

impl ScriptedFactory {
    /// The network service goes away: every pipe is closed, so each request
    /// that is still in progress is disconnected, as in
    /// `DestroyServiceBeforeResponseStarts`.
    pub(super) fn drop_connections(&self) {
        self.loaders.borrow_mut().clear();
    }

    pub(super) fn new(script: impl Fn(&URLRequest) -> Reply + 'static) -> Rc<Self> {
        Self::new_with_upload(move |request, _| script(request))
    }

    /// A factory whose script also gets the bytes of the upload body.
    pub(super) fn new_with_upload(
        script: impl Fn(&URLRequest, &[u8]) -> Reply + 'static,
    ) -> Rc<Self> {
        Rc::new(Self {
            script: Rc::new(script),
            requested: Rc::new(RefCell::new(Vec::new())),
            loaders: RefCell::new(Vec::new()),
            disconnected: std::cell::Cell::new(false),
        })
    }
}

impl URLLoaderFactory for ScriptedFactory {
    fn create_loader_and_start(
        &self,
        loader: PendingReceiver<dyn URLLoader>,
        _request_id: i32,
        _options: u32,
        mut request: URLRequest,
        client: PendingRemote<dyn URLLoaderClient>,
        _traffic_annotation: MutableNetworkTrafficAnnotationTag,
    ) {
        if self.disconnected.get() {
            // Both pipes are dropped unbound: the loader's side sees the close.
            drop(loader);
            drop(client);
            return;
        }
        let elements = request
            .request_body
            .take()
            .map(|body| body.elements)
            .unwrap_or_default();
        let report_progress = request.enable_upload_progress;
        let connection = Rc::new(Connection {
            client: RefCell::new(Some(client.bind())),
            body: RefCell::new(None),
            request: RefCell::new(None),
            upload: RefCell::new(Vec::new()),
            redirect_to: RefCell::new(None),
        });
        let receiver = loader.bind(Rc::new(ScriptedLoader {
            script: self.script.clone(),
            requested: self.requested.clone(),
            connection: connection.clone(),
        }));
        self.loaders.borrow_mut().push(receiver);
        let script = self.script.clone();
        let requested = self.requested.clone();
        read_upload(
            elements.into_iter(),
            Vec::new(),
            Box::new(move |upload| match upload {
                Ok(upload) => {
                    if report_progress {
                        report_upload_progress(&connection, upload.len());
                    }
                    answer(script.as_ref(), &requested, &connection, request, upload);
                }
                Err(error) => {
                    for event in Reply::failed_before_headers(error).into_events() {
                        run_event(&connection, event);
                    }
                }
            }),
        );
    }

    fn clone(&self, _factory: PendingReceiver<dyn URLLoaderFactory>) {
        // The tests use one factory per run, so a clone is never made.
    }
}

/// The download types of the C++ test matrix (`SimpleLoaderTestHelper::DownloadType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DownloadType {
    ToString,
    ToFile,
    ToTempFile,
    HeadersOnly,
    AsStream,
}

/// Every download type, in the order of the C++ `kDownloadTypeTestingValues`.
pub(super) const ALL_DOWNLOAD_TYPES: [DownloadType; 5] = [
    DownloadType::ToString,
    DownloadType::ToFile,
    DownloadType::ToTempFile,
    DownloadType::HeadersOnly,
    DownloadType::AsStream,
];

impl DownloadType {
    /// True when the body is saved to disk.
    pub(super) fn is_file(self) -> bool {
        matches!(self, Self::ToFile | Self::ToTempFile)
    }
}

/// `SimpleLoaderTestHelper`: starts a loader for one download type and records
/// what its callback or stream consumer receives. The loader sits in a shared
/// slot, so that `destroy_loader_on_complete` can drop it from the callback.
pub(super) struct Helper {
    download_type: DownloadType,
    /// The loader. Taken away when the helper destroys it.
    pub(super) loader: Rc<RefCell<Option<SimpleURLLoader>>>,
    /// The destination file of `ToFile`, in the directory of the test.
    dest_path: PathBuf,
    done: bool,
    /// The body that the callback got. `None` when no body was delivered.
    pub(super) response_body: Option<Vec<u8>>,
    stream_body: Vec<u8>,
    pub(super) allow_http_error_results: bool,
    pub(super) destroy_loader_on_complete: bool,
    /// `set_expect_path_exists_on_error`: a file may exist after an error.
    pub(super) expect_path_exists_on_error: bool,
    /// How often the stream consumer was asked to retry
    /// (`download_as_stream_retries`).
    pub(super) stream_retries: usize,
    /// `set_download_to_stream_capture_resume`: when set, `on_data_received`
    /// keeps its resume closure instead of running it.
    pub(super) capture_resume: bool,
    /// The resume closure that was kept (`captured_stream_resume_`).
    captured_resume: Option<Box<dyn FnOnce()>>,
    /// `set_download_to_stream_async_resume`: when set, `on_data_received`
    /// posts its resume on this queue instead of running it.
    pub(super) async_resume: Option<TaskQueue>,
    /// `set_download_to_stream_destroy_on_data_received`: the loader is
    /// destroyed in `on_data_received`, before the data is read.
    pub(super) destroy_on_data_received: bool,
    /// `set_download_to_stream_destroy_on_retry`: the loader is destroyed in
    /// `on_retry`, instead of starting the retry.
    pub(super) destroy_on_retry: bool,
}

impl Helper {
    /// A helper for `loader`, which downloads to `dir/foo` for `ToFile`.
    pub(super) fn new(
        download_type: DownloadType,
        loader: SimpleURLLoader,
        dir: &std::path::Path,
    ) -> Rc<RefCell<Self>> {
        Rc::new(RefCell::new(Self {
            download_type,
            loader: Rc::new(RefCell::new(Some(loader))),
            dest_path: dir.join("foo"),
            done: false,
            response_body: None,
            stream_body: Vec::new(),
            allow_http_error_results: false,
            destroy_loader_on_complete: false,
            expect_path_exists_on_error: false,
            stream_retries: 0,
            capture_resume: false,
            captured_resume: None,
            async_resume: None,
            destroy_on_data_received: false,
            destroy_on_retry: false,
        }))
    }

    /// `TakeCapturedStreamResume`.
    pub(super) fn take_captured_resume(&mut self) -> Option<Box<dyn FnOnce()>> {
        self.captured_resume.take()
    }

    /// `StartSimpleLoader`: starts the loader with `factory`, or with `None`
    /// when the loader adopts a request that is already in progress. A size of
    /// `None` is the C++ default (no limit; for `ToString` the bounded limit is
    /// not used, so the unbounded variant is called).
    pub(super) fn start(
        this: &Rc<RefCell<Self>>,
        factory: Option<Rc<dyn URLLoaderFactory>>,
        max_body_size: Option<i64>,
    ) {
        let (download_type, slot, dest_path) = {
            let h = this.borrow();
            (h.download_type, h.loader.clone(), h.dest_path.clone())
        };
        let guard = slot.borrow();
        let Some(loader) = guard.as_ref() else {
            return;
        };
        match download_type {
            DownloadType::ToString => {
                let weak = Rc::downgrade(this);
                let callback = Box::new(move |body: Option<Vec<u8>>| {
                    if let Some(helper) = weak.upgrade() {
                        helper.borrow_mut().downloaded_to_string(body);
                    }
                });
                match max_body_size {
                    Some(size) => loader.download_to_string(factory, callback, size as usize),
                    None => loader.download_to_string_of_unbounded_size(factory, callback),
                }
            }
            DownloadType::ToFile | DownloadType::ToTempFile => {
                let weak = Rc::downgrade(this);
                let callback = Box::new(move |path: PathBuf| {
                    if let Some(helper) = weak.upgrade() {
                        helper.borrow_mut().downloaded_to_file(path);
                    }
                });
                let size = max_body_size.unwrap_or(i64::MAX);
                if download_type == DownloadType::ToFile {
                    loader.download_to_file(factory, callback, dest_path, size);
                } else {
                    loader.download_to_temp_file(factory, callback, size);
                }
            }
            DownloadType::HeadersOnly => {
                let weak = Rc::downgrade(this);
                loader.download_headers_only(
                    factory,
                    Box::new(move |_headers| {
                        if let Some(helper) = weak.upgrade() {
                            let mut h = helper.borrow_mut();
                            assert!(!h.done);
                            if h.destroy_loader_on_complete {
                                h.loader.borrow_mut().take();
                            }
                            h.done = true;
                        }
                    }),
                );
            }
            DownloadType::AsStream => {
                assert!(max_body_size.is_none(), "streams have no size limit");
                let consumer: Rc<RefCell<dyn SimpleURLLoaderStreamConsumer>> =
                    Rc::new(RefCell::new(StreamAdapter(this.clone())));
                loader.download_as_stream(factory, consumer);
            }
        }
    }

    fn downloaded_to_string(&mut self, body: Option<Vec<u8>>) {
        assert!(!self.done);
        assert_eq!(self.download_type, DownloadType::ToString);
        if self.destroy_loader_on_complete {
            self.loader.borrow_mut().take();
        }
        self.response_body = body;
        self.done = true;
    }

    fn downloaded_to_file(&mut self, path: PathBuf) {
        assert!(!self.done);
        assert!(self.download_type.is_file());
        if self.destroy_loader_on_complete {
            self.loader.borrow_mut().take();
        }
        let delivered = !path.as_os_str().is_empty();
        if delivered {
            assert!(path.exists());
            self.response_body = std::fs::read(&path).ok();
        }
        if self.download_type == DownloadType::ToFile {
            assert_eq!(
                delivered || self.expect_path_exists_on_error,
                self.dest_path.exists()
            );
            if delivered {
                assert_eq!(path, self.dest_path);
            }
        }
        if delivered {
            let _ = std::fs::remove_file(&path);
        }
        self.done = true;
    }

    /// `SimpleLoaderTestHelper::SetAllowPartialResults`: sets the flag on the
    /// loader and on the helper, which the stream consumer reads.
    pub(super) fn set_allow_partial_results(this: &Rc<RefCell<Self>>, allow: bool) {
        let slot = {
            let mut h = this.borrow_mut();
            h.allow_http_error_results = allow;
            h.loader.clone()
        };
        let guard = slot.borrow();
        if let Some(loader) = guard.as_ref() {
            loader.set_allow_partial_results(allow);
        }
    }

    /// Whether the callback or the stream consumer has finished.
    pub(super) fn done(&self) -> bool {
        self.done
    }
}

/// The helper as a stream consumer. In C++ the helper is both the owner of the
/// callbacks and the `SimpleURLLoaderStreamConsumer`.
pub(super) struct StreamAdapter(pub(super) Rc<RefCell<Helper>>);

impl SimpleURLLoaderStreamConsumer for StreamAdapter {
    fn on_data_received(&mut self, data: &[u8], resume: Box<dyn FnOnce()>) {
        let destroy = self.0.borrow().destroy_on_data_received;
        if destroy {
            // The loader goes before the data is read, and the resume is never run.
            let slot = self.0.borrow().loader.clone();
            slot.borrow_mut().take();
            let mut h = self.0.borrow_mut();
            h.stream_body.extend_from_slice(data);
            h.done = true;
            return;
        }
        let mut h = self.0.borrow_mut();
        h.stream_body.extend_from_slice(data);
        if let Some(queue) = h.async_resume.clone() {
            drop(h);
            queue.post(resume);
            return;
        }
        if h.capture_resume {
            // The earlier closure runs first, as in C++, and is not dropped.
            let earlier = h.captured_resume.replace(resume);
            drop(h);
            if let Some(earlier) = earlier {
                earlier();
            }
            return;
        }
        drop(h);
        resume();
    }

    fn on_complete(&mut self, success: bool) {
        let (slot, allow_http_error) = {
            let h = self.0.borrow();
            assert!(!h.done);
            (h.loader.clone(), h.allow_http_error_results)
        };
        let has_response = slot
            .borrow()
            .as_ref()
            .is_some_and(|l| l.with_response_info(|info| info.is_some()));
        let mut h = self.0.borrow_mut();
        if success || (allow_http_error && has_response) {
            h.response_body = Some(h.stream_body.clone());
        }
        if h.destroy_loader_on_complete {
            drop(h);
            slot.borrow_mut().take();
            h = self.0.borrow_mut();
        }
        h.done = true;
    }

    fn on_retry(&mut self, start_retry: Box<dyn FnOnce()>) {
        let destroy = {
            let mut h = self.0.borrow_mut();
            h.stream_body.clear();
            h.stream_retries += 1;
            h.destroy_on_retry
        };
        if destroy {
            let slot = self.0.borrow().loader.clone();
            slot.borrow_mut().take();
            self.0.borrow_mut().done = true;
            return;
        }
        start_retry();
    }
}
