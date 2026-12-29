// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test doubles for the `HttpStreamParser` tests. They stand in for
//! `SequencedSocketData` and `MockTCPClientSocket` of `net/socket/socket_test_util`,
//! which no crate of this tree provides, and for the upload streams that the
//! C++ tests build from `ChunkedUploadDataStream` and `ElementsUploadDataStream`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::Time;
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{ERR_IO_PENDING, ERR_UNEXPECTED, OK};
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer};
use net_http_s1::http_response_headers::ResponseHeadersDeps;
use net_http_s1::http_status_code::HttpStatusCode;
use net_socket_s1::socket::{Socket, SocketBase};
use net_socket_s1::stream_socket::StreamSocket;

use super::{CompletionOnceCallback, UploadBody};

/// A queued unit of work.
type Task = Box<dyn FnOnce()>;

/// Work that is posted for later, as `PostTask` does in C++.
#[derive(Clone, Default)]
pub struct Tasks(Rc<RefCell<VecDeque<Task>>>);

impl Tasks {
    pub fn post(&self, task: Box<dyn FnOnce()>) {
        self.0.borrow_mut().push_back(task);
    }

    /// Runs posted work until none is left. Work may post more work.
    pub fn run_until_idle(&self) {
        loop {
            let task = self.0.borrow_mut().pop_front();
            match task {
                Some(task) => task(),
                None => break,
            }
        }
    }
}

/// The C++ `TestCompletionCallback`: the callback records its result.
pub struct Completion {
    slot: Rc<Cell<Option<i32>>>,
}

impl Completion {
    pub fn new() -> (CompletionOnceCallback, Completion) {
        let slot = Rc::new(Cell::new(None));
        let sink = Rc::clone(&slot);
        let callback: CompletionOnceCallback = Box::new(move |rv| sink.set(Some(rv)));
        (callback, Completion { slot })
    }

    /// The result of the callback, after running posted work if `result` is
    /// pending. Same as `TestCompletionCallback::GetResult()`.
    pub fn get_result(&self, tasks: &Tasks, result: i32) -> i32 {
        if result != ERR_IO_PENDING {
            return result;
        }
        tasks.run_until_idle();
        self.slot.get().unwrap_or(ERR_IO_PENDING)
    }

    pub fn has_result(&self) -> Option<i32> {
        self.slot.get()
    }
}

/// Whether a scripted operation completes now or later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Sync,
    Async,
}

/// The outcome of a scripted read or write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Data(Vec<u8>),
    Error(i32),
    /// The socket stops here until the test calls `resume()`. This is the C++
    /// `MockRead(ASYNC, ERR_IO_PENDING, seq)` used to pause a sequence.
    Pause,
}

/// A scripted read, like `MockRead`.
#[derive(Clone, Debug)]
pub struct MockRead {
    pub mode: Mode,
    pub outcome: Outcome,
}

/// A scripted write, like `MockWrite`. Data is compared with what is written.
#[derive(Clone, Debug)]
pub struct MockWrite {
    pub mode: Mode,
    pub outcome: Outcome,
}

impl MockRead {
    pub fn data(mode: Mode, data: &[u8]) -> MockRead {
        MockRead {
            mode,
            outcome: Outcome::Data(data.to_vec()),
        }
    }

    pub fn pause() -> MockRead {
        MockRead {
            mode: Mode::Async,
            outcome: Outcome::Pause,
        }
    }
}

impl MockWrite {
    pub fn data(mode: Mode, data: &[u8]) -> MockWrite {
        MockWrite {
            mode,
            outcome: Outcome::Data(data.to_vec()),
        }
    }

    pub fn error(mode: Mode, error: i32) -> MockWrite {
        MockWrite {
            mode,
            outcome: Outcome::Error(error),
        }
    }
}

/// Total bytes of the writes in `writes`, as the C++ `CountWriteByteSize`.
pub fn count_write_byte_size(writes: &[MockWrite]) -> u64 {
    writes
        .iter()
        .map(|w| match &w.outcome {
            Outcome::Data(d) => d.len() as u64,
            Outcome::Error(_) | Outcome::Pause => 0,
        })
        .sum()
}

/// A connected socket that replays its reads and checks its writes in order.
///
/// Reads and writes are kept in two lists. Within a list the order is the
/// order of the C++ sequence. A read that is larger than the buffer leaves the
/// rest for the next read. A write that does not match its script fails with
/// `ERR_UNEXPECTED`, and so does an operation with no script left.
pub struct SequencedSocket {
    base: SocketBase,
    reads: VecDeque<MockRead>,
    read_offset: usize,
    writes: VecDeque<MockWrite>,
    /// Bytes of the first write that have matched.
    write_offset: usize,
    tasks: Tasks,
    peer: IPEndPoint,
    received_bytes: i64,
    ever_used: bool,
    unconnected: bool,
    /// The read that is waiting for `resume()`, with its buffer and callback.
    paused: Option<(Rc<dyn IOBuffer>, i32, CompletionOnceCallback)>,
}

impl SequencedSocket {
    pub fn new(reads: Vec<MockRead>, writes: Vec<MockWrite>, tasks: Tasks) -> Self {
        SequencedSocket {
            base: SocketBase::new(),
            reads: reads.into(),
            read_offset: 0,
            writes: writes.into(),
            write_offset: 0,
            tasks,
            peer: IPEndPoint::new(
                net_base_s1::ip_address::IPAddress::new(&[127, 0, 0, 1]),
                80,
                None,
            ),
            received_bytes: 0,
            ever_used: false,
            unconnected: false,
            paused: None,
        }
    }

    /// Whether a read is waiting at a `pause()` step.
    pub fn is_paused(&self) -> bool {
        self.paused.is_some()
    }

    /// Completes the read that is waiting at a pause step, and lets the
    /// sequence go on, as `SequencedSocketData::Resume()` does.
    pub fn resume(&mut self) {
        let Some((buf, buf_len, callback)) = self.paused.take() else {
            return;
        };
        // The callback is shared so that it can be run later, whichever way
        // the read finishes.
        let slot: Rc<RefCell<Option<CompletionOnceCallback>>> =
            Rc::new(RefCell::new(Some(callback)));
        let sink = Rc::clone(&slot);
        let rv = self.read(
            buf,
            buf_len,
            Box::new(move |r| {
                let cb = sink.borrow_mut().take();
                if let Some(cb) = cb {
                    cb(r);
                }
            }),
        );
        if rv != ERR_IO_PENDING {
            self.tasks.post(Box::new(move || {
                let cb = slot.borrow_mut().take();
                if let Some(cb) = cb {
                    cb(rv);
                }
            }));
        }
    }
}

impl Socket for SequencedSocket {
    fn base(&self) -> &SocketBase {
        &self.base
    }

    fn base_mut(&mut self) -> &mut SocketBase {
        &mut self.base
    }

    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        self.ever_used = true;
        if matches!(
            self.reads.front(),
            Some(MockRead {
                outcome: Outcome::Pause,
                ..
            })
        ) {
            self.reads.pop_front();
            self.paused = Some((buf, buf_len, callback));
            return ERR_IO_PENDING;
        }
        let Some(step) = self.reads.front().cloned() else {
            return ERR_UNEXPECTED;
        };
        let (result, chunk) = match step.outcome {
            Outcome::Pause => (ERR_UNEXPECTED, Vec::new()),
            Outcome::Error(error) => {
                self.reads.pop_front();
                (error, Vec::new())
            }
            Outcome::Data(data) => {
                let room = usize::try_from(buf_len.max(0)).unwrap_or(0);
                let rest = &data[self.read_offset..];
                let n = rest.len().min(room);
                let chunk = rest[..n].to_vec();
                self.read_offset += n;
                if self.read_offset >= data.len() {
                    self.reads.pop_front();
                    self.read_offset = 0;
                }
                (i32::try_from(n).unwrap_or(i32::MAX), chunk)
            }
        };
        self.received_bytes += i64::from(result.max(0));
        match step.mode {
            Mode::Sync => {
                if result > 0 {
                    buf.fill(&chunk);
                }
                result
            }
            Mode::Async => {
                self.tasks.post(Box::new(move || {
                    if result > 0 {
                        buf.fill(&chunk);
                    }
                    callback(result);
                }));
                ERR_IO_PENDING
            }
        }
    }

    fn read_if_ready(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        self.read(buf, buf_len, callback)
    }

    fn write(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
        _traffic_annotation: &net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag,
    ) -> i32 {
        self.ever_used = true;
        let len = usize::try_from(buf_len).unwrap_or(0);
        let Some(step) = self.writes.front().cloned() else {
            return ERR_UNEXPECTED;
        };
        // Like SequencedSocketData, a write matches the start of the script.
        // The script entry is used up only when all of its bytes have matched,
        // so a write can finish a script entry in several calls.
        let result = match &step.outcome {
            Outcome::Error(error) => {
                self.writes.pop_front();
                *error
            }
            Outcome::Pause => ERR_UNEXPECTED,
            Outcome::Data(expected) => {
                let actual = buf.first(len);
                let rest = &expected[self.write_offset..];
                let n = rest.len().min(actual.len());
                if actual[..n] != rest[..n] {
                    self.writes.pop_front();
                    self.write_offset = 0;
                    ERR_UNEXPECTED
                } else {
                    self.write_offset += n;
                    if self.write_offset >= expected.len() {
                        self.writes.pop_front();
                        self.write_offset = 0;
                    }
                    i32::try_from(n).unwrap_or(i32::MAX)
                }
            }
        };
        match step.mode {
            Mode::Sync => result,
            Mode::Async => {
                self.tasks.post(Box::new(move || callback(result)));
                ERR_IO_PENDING
            }
        }
    }

    fn set_receive_buffer_size(&mut self, _size: i32) -> i32 {
        OK
    }

    fn set_send_buffer_size(&mut self, _size: i32) -> i32 {
        OK
    }
}

impl StreamSocket for SequencedSocket {
    fn set_before_connect_callback(
        &mut self,
        _before_connect_callback: net_socket_s1::stream_socket::BeforeConnectCallback,
    ) {
    }

    fn connect(&mut self, _callback: CompletionOnceCallback) -> i32 {
        OK
    }

    fn disconnect(&mut self) {
        self.unconnected = true;
    }

    fn is_connected(&self) -> bool {
        !self.unconnected
    }

    fn is_connected_and_idle(&self) -> bool {
        !self.unconnected
    }

    fn get_peer_address(&self) -> Result<IPEndPoint, i32> {
        if self.unconnected {
            Err(net_base_s2::net_error_list::ERR_SOCKET_NOT_CONNECTED)
        } else {
            Ok(self.peer.clone())
        }
    }

    fn get_local_address(&self) -> Result<IPEndPoint, i32> {
        Ok(self.peer.clone())
    }

    fn net_log(&self) -> &net_extras_s1::net_log_with_source::NetLogWithSource<'_> {
        unreachable!("the parser tests do not read the socket's net log")
    }

    fn was_ever_used(&self) -> bool {
        self.ever_used
    }

    fn get_negotiated_protocol(&self) -> net_ssl_s1::next_proto::NextProto {
        net_ssl_s1::next_proto::NextProto::ProtoHTTP11
    }

    fn get_ssl_info(&self) -> Option<net_ssl_s1::ssl_info::SSLInfo> {
        None
    }

    fn get_total_received_bytes(&self) -> i64 {
        self.received_bytes
    }

    fn apply_socket_tag(&mut self, _tag: &net_socket_s1::socket_tag::SocketTag) {}
}

/// The `ReadErrorUploadDataStream` and the other upload streams of the C++
/// tests. A read gives the next piece of `data`, or an error. In chunked
/// mode a read with no data waits until `append` is called.
pub struct ScriptedUpload {
    pub chunked: bool,
    pub in_memory: bool,
    /// The length of a non-chunked body.
    pub total: u64,
    /// The bytes that are available to read.
    available: VecDeque<u8>,
    /// The number of bytes that have been read.
    pub position: u64,
    /// Whether the last chunk has been appended.
    final_appended: bool,
    eof: bool,
    /// Errors returned by every read, with the mode.
    pub read_error: Option<(Mode, i32)>,
    /// Whether reads complete later.
    pub async_reads: bool,
    /// Whether a read must ask for exactly the bytes that are left, as the
    /// C++ `BufferSizeCheckingUploadDataStream` does.
    pub exact_read_len: bool,
    tasks: Tasks,
    waiting: Option<(Rc<dyn IOBuffer>, i32, CompletionOnceCallback)>,
    /// Calls to `read`, for the tests that count them.
    pub reads: usize,
}

impl ScriptedUpload {
    pub fn new(chunked: bool, in_memory: bool, data: &[u8], tasks: Tasks) -> Self {
        ScriptedUpload {
            chunked,
            in_memory,
            total: data.len() as u64,
            available: data.iter().copied().collect(),
            position: 0,
            final_appended: !chunked,
            eof: false,
            read_error: None,
            async_reads: false,
            exact_read_len: false,
            tasks,
            waiting: None,
            reads: 0,
        }
    }

    /// Starts the initialization, which completes later with OK, as the C++
    /// `InitAsyncUploadDataStream` does.
    pub fn init_async(&self, callback: CompletionOnceCallback) -> i32 {
        self.tasks
            .post(Box::new(move || callback(net_base_s2::net_error_list::OK)));
        ERR_IO_PENDING
    }

    /// Back to the start: no data, and no position, as `UploadDataStream::Reset()`.
    pub fn reset(&mut self) {
        self.available.clear();
        self.position = 0;
        self.final_appended = !self.chunked;
        self.eof = false;
        self.waiting = None;
    }

    /// The size and position reported by `GetUploadProgress()`. A chunked body
    /// has no size.
    pub fn progress(&self) -> (u64, u64) {
        let size = if self.chunked { 0 } else { self.total };
        (size, self.position)
    }

    /// Adds data to a chunked body, and whether it is the last part.
    pub fn append(&mut self, data: &[u8], last: bool) {
        self.available.extend(data.iter().copied());
        if last {
            self.final_appended = true;
        }
        if let Some((buf, len, callback)) = self.waiting.take() {
            let result = self.take_now(&buf, len);
            self.tasks.post(Box::new(move || callback(result)));
        }
    }

    /// Takes data for a read now, or 0 at the end. Returns ERR_IO_PENDING if
    /// no data is available yet in chunked mode.
    fn take_now(&mut self, buf: &Rc<dyn IOBuffer>, len: i32) -> i32 {
        let room = usize::try_from(len.max(0)).unwrap_or(0);
        if self.available.is_empty() {
            if self.final_appended {
                self.eof = true;
                return 0;
            }
            return ERR_IO_PENDING;
        }
        let n = room.min(self.available.len());
        let chunk: Vec<u8> = self.available.drain(..n).collect();
        buf.fill(&chunk);
        self.position += n as u64;
        i32::try_from(n).unwrap_or(i32::MAX)
    }
}

impl UploadBody for ScriptedUpload {
    fn is_chunked(&self) -> bool {
        self.chunked
    }

    fn is_in_memory(&self) -> bool {
        self.in_memory
    }

    fn size(&self) -> u64 {
        if self.chunked {
            0
        } else {
            self.total
        }
    }

    fn is_eof(&self) -> bool {
        // A non-chunked body is at its end when all of its bytes are read, as
        // the C++ `IsEOF()` says. A chunked body ends with the empty chunk.
        if self.chunked {
            self.eof
        } else {
            self.position >= self.total
        }
    }

    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: Option<CompletionOnceCallback>,
    ) -> i32 {
        self.reads += 1;
        if self.exact_read_len {
            let remaining = self.available.len() as i32;
            assert!(buf_len > 1, "read length {buf_len} is not above 1");
            assert_eq!(buf_len, remaining, "read must ask for the rest of the body");
        }
        if let Some((mode, error)) = self.read_error {
            return match mode {
                Mode::Sync => error,
                Mode::Async => {
                    let callback = callback.unwrap_or_else(|| Box::new(|_| {}));
                    self.tasks.post(Box::new(move || callback(error)));
                    ERR_IO_PENDING
                }
            };
        }
        let result = self.take_now(&buf, buf_len);
        if result == ERR_IO_PENDING {
            self.waiting = callback.map(|cb| (buf, buf_len, cb));
            return ERR_IO_PENDING;
        }
        if self.async_reads && result >= 0 {
            // The data is already in the buffer; only the completion waits.
            let callback = callback.unwrap_or_else(|| Box::new(|_| {}));
            self.tasks.post(Box::new(move || callback(result)));
            return ERR_IO_PENDING;
        }
        result
    }
}

/// Dependencies of the response header parser, for tests. The tests do not use
/// the dates, the content types or the histograms of the headers.
pub struct TestHeaderDeps;

impl ResponseHeadersDeps for TestHeaderDeps {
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

/// A response that the parser fills in.
pub fn new_response() -> Rc<RefCell<net_http_s4::http_response_info::HttpResponseInfo>> {
    Rc::new(RefCell::new(
        net_http_s4::http_response_info::HttpResponseInfo::default(),
    ))
}

/// A buffer that the socket fills, of `size` bytes.
pub fn fill_buffer(size: usize) -> Rc<FillOnceIOBuffer> {
    Rc::new(FillOnceIOBuffer::new(size))
}

/// `TRAFFIC_ANNOTATION_FOR_TESTS`.
pub fn traffic_annotation_for_tests(
) -> net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag {
    net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag {
        unique_id_hash_code: 0,
    }
}

/// The parser of the C++ tests: the feature list is the default one.
pub fn default_features() -> chromium_base::feature::FeatureList {
    chromium_base::feature::FeatureList::default()
}

/// Total bytes of the reads in `reads`, as the C++ `CountReadByteSize`.
pub fn count_read_byte_size(reads: &[MockRead]) -> u64 {
    reads
        .iter()
        .map(|r| match &r.outcome {
            Outcome::Data(d) => d.len() as u64,
            Outcome::Error(_) | Outcome::Pause => 0,
        })
        .sum()
}
