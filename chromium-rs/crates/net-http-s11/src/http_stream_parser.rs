// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_stream_parser.h` and `.cc`.
//!
//! `HttpStreamParser` sends one HTTP/1.x request on a socket and reads its
//! response. The C++ class is driven by callbacks that hold a weak pointer to
//! it. Here the state lives in an `Rc<RefCell<Inner>>`, and every callback
//! holds a `Weak` to it. A callback takes the user's callback out of the state
//! and runs it after the borrow has ended.
//!
//! Reads and writes use the `IOBuffer` views of `net-base-s4`. A socket read
//! fills a buffer through [`IOBuffer::fill`], and `FillOnceIOBuffer` accepts
//! one fill. So every socket read gets its own buffer, and the bytes are copied
//! or post-processed when the read completes.

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use chromium_base::feature::FeatureList;
use chromium_base::time::{Clock, TimeTicks};
use net_base_s2::ip_endpoint::IPEndPoint;
use net_base_s2::net_error_list::{
    Error, ERR_CONNECTION_CLOSED, ERR_CONNECTION_RESET, ERR_CONTENT_LENGTH_MISMATCH,
    ERR_EMPTY_RESPONSE, ERR_INCOMPLETE_CHUNKED_ENCODING, ERR_INVALID_ARGUMENT,
    ERR_INVALID_HTTP_RESPONSE, ERR_IO_PENDING, ERR_RESPONSE_HEADERS_MULTIPLE_CONTENT_DISPOSITION,
    ERR_RESPONSE_HEADERS_MULTIPLE_CONTENT_LENGTH, ERR_RESPONSE_HEADERS_MULTIPLE_LOCATION,
    ERR_RESPONSE_HEADERS_TOO_BIG, ERR_RESPONSE_HEADERS_TRUNCATED, ERR_SSL_CLIENT_AUTH_CERT_NEEDED,
    OK,
};
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_9::http_chunked_decoder::{HttpChunkedDecoder, ERR_INVALID_CHUNKED_ENCODING};
use net_http_9::http_connection_info::HttpConnectionInfo;
use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
use net_http_s1::http_status_code::HttpStatusCode;
use net_http_s1::http_version::HttpVersion;
use net_http_s4::http_response_info::HttpResponseInfo;
use net_log_s1::net_log_event_type::NetLogEventType;
use net_log_s1::network_traffic_annotation::NetworkTrafficAnnotationTag;

use net_socket_s1::stream_socket::StreamSocket;
use net_ssl_s1::ssl_cert_request_info::SSLCertRequestInfo;
use url_s2::gurl::GURL;

/// The upload body of a request, as the parser uses it.
///
/// `read` gives the buffer to fill. The result is the number of bytes, an
/// error, or `ERR_IO_PENDING`. A pending read calls `callback` later, after the
/// bytes are in the buffer. A buffer can be filled only once.
pub trait UploadBody {
    /// Whether the body is sent with chunked encoding.
    fn is_chunked(&self) -> bool;
    /// Whether the body is in memory, so that a read never waits.
    fn is_in_memory(&self) -> bool;
    /// The total length of the body, in bytes.
    fn size(&self) -> u64;
    /// Whether all of the body has been read.
    fn is_eof(&self) -> bool;
    /// Reads up to `buf_len` bytes into `buf`.
    fn read(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: Option<CompletionOnceCallback>,
    ) -> i32;
}

/// The completion callback of the C++ `CompletionOnceCallback`.
pub type CompletionOnceCallback = Box<dyn FnOnce(i32)>;

/// `HttpStreamParser::kChunkHeaderFooterSize`: 2 CRLFs and up to 8 hex digits.
pub const CHUNK_HEADER_FOOTER_SIZE: usize = 12;

const HEADER_BUF_INITIAL_SIZE: i32 = 4 * 1024;
const MAX_HEADER_BUF_SIZE: i32 = HEADER_BUF_INITIAL_SIZE * 64;
const MAX_BUF_SIZE: i32 = 2 * 1024 * 1024;
const MAX_MERGED_HEADER_AND_BODY_SIZE: u64 = 1400;
const REQUEST_BODY_BUFFER_SIZE: usize = 1 << 14;

/// Feature name `kTruncateBodyToContentLength`.
pub const TRUNCATE_BODY_TO_CONTENT_LENGTH: &chromium_base::feature::Feature =
    &net_base_s3::features::TRUNCATE_BODY_TO_CONTENT_LENGTH;
/// Feature name `kRejectHttp09FromHttpProxy`.
pub const REJECT_HTTP09_FROM_HTTP_PROXY: &chromium_base::feature::Feature =
    &net_base_s3::features::REJECT_HTTP09_FROM_HTTP_PROXY;

/// The state of the request and response. The C++ `State` enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum IoState {
    None,
    SendHeaders,
    SendHeadersComplete,
    SendBody,
    SendBodyComplete,
    SendRequestReadBodyComplete,
    SendRequestComplete,
    ReadHeaders,
    ReadHeadersComplete,
    ReadBody,
    ReadBodyComplete,
    Done,
}

/// `DrainableIOBuffer` with its own storage: the request headers, possibly
/// with the body merged in. The size is the length of `data`.
#[derive(Debug, Default)]
struct DrainableBuf {
    data: Vec<u8>,
    consumed: usize,
}

impl DrainableBuf {
    fn size(&self) -> usize {
        self.data.len()
    }

    fn bytes_remaining(&self) -> usize {
        self.data.len() - self.consumed
    }

    fn bytes_consumed(&self) -> usize {
        self.consumed
    }

    fn did_consume(&mut self, bytes: usize) {
        self.consumed += bytes;
        assert!(self.consumed <= self.data.len());
    }

    fn set_offset(&mut self, offset: usize) {
        assert!(offset <= self.data.len());
        self.consumed = offset;
    }

    fn remaining(&self) -> &[u8] {
        &self.data[self.consumed..]
    }
}

/// The C++ `HttpStreamParser::SeekableIOBuffer`. Bytes are appended with
/// `did_append`, read from `span()`, and consumed with `did_consume`.
#[derive(Debug)]
struct SeekableBuffer {
    data: Vec<u8>,
    bytes_written: usize,
    bytes_consumed: usize,
}

impl SeekableBuffer {
    fn new(capacity: usize) -> Self {
        SeekableBuffer {
            data: vec![0; capacity],
            bytes_written: 0,
            bytes_consumed: 0,
        }
    }

    fn capacity(&self) -> usize {
        self.data.len()
    }

    fn did_consume(&mut self, bytes: usize) {
        self.set_offset(self.bytes_consumed + bytes);
    }

    fn bytes_remaining(&self) -> usize {
        self.bytes_written - self.bytes_consumed
    }

    fn set_offset(&mut self, bytes: usize) {
        assert!(bytes <= self.bytes_written);
        self.bytes_consumed = bytes;
    }

    fn did_append(&mut self, bytes: usize) {
        assert!(self.bytes_written + bytes <= self.capacity());
        self.bytes_written += bytes;
    }

    fn clear(&mut self) {
        self.bytes_written = 0;
        self.set_offset(0);
    }

    /// The unconsumed bytes. A write takes a copy of them.
    fn unconsumed(&self) -> &[u8] {
        &self.data[self.bytes_consumed..self.bytes_written]
    }

    /// Everything from the consumed offset to the end of the capacity, as in
    /// C++ `span()` after `SetOffset()`.
    fn writable(&mut self) -> &mut [u8] {
        let start = self.bytes_consumed;
        &mut self.data[start..]
    }
}

/// `IOBuffer` that holds a copy of some bytes. A write takes one of these.
fn copy_buffer(bytes: &[u8]) -> Rc<dyn IOBuffer> {
    Rc::new(net_base_s4::io_buffer::VectorIOBuffer::from_span(bytes))
}

/// A callback for socket or upload-stream completions. It holds only a weak
/// pointer, so a parser that is dropped first is never called back.
fn io_callback(weak: Weak<RefCell<Inner>>) -> CompletionOnceCallback {
    Box::new(move |result| {
        if let Some(inner) = weak.upgrade() {
            HttpStreamParser::on_io_complete(&inner, result);
        }
    })
}

/// Which buffer a pending read fills, so that its bytes can be copied when the
/// read completes.
enum PendingFill {
    None,
    /// A header read: the bytes are appended to `read_buf`.
    HeaderRead(Rc<FillOnceIOBuffer>),
    /// A request body read: the bytes are the start of `request_body_read_buf`.
    UploadRead(Rc<FillOnceIOBuffer>),
}

/// The fields of the C++ class.
struct Inner {
    self_weak: Weak<RefCell<Inner>>,
    io_state: IoState,
    url: GURL,
    method: String,
    deps: Rc<dyn ResponseHeadersDeps>,

    /// Only non-null while writing the request headers and body.
    upload_data_stream: Option<Rc<RefCell<dyn UploadBody>>>,
    /// The request header data. May include a merged request body.
    request_headers: Option<DrainableBuf>,
    /// Size of just the request headers.
    request_headers_length: usize,
    /// Temporary buffer for reading, shared with the caller.
    read_buf: Rc<RefCell<net_base_s4::io_buffer::GrowableIOBuffer>>,
    /// Offset of the first unused byte in `read_buf`.
    read_buf_unused_offset: usize,
    /// The offset of the status line in the unused data, or `None` if it has
    /// not been found.
    response_header_start_offset: Option<usize>,
    received_bytes: u64,
    sent_bytes: u64,
    /// The parsed response headers. Owned by the caller of SendRequest.
    response: Option<Rc<RefCell<HttpResponseInfo>>>,

    first_response_start_time: Option<TimeTicks>,
    current_response_start_time: Option<TimeTicks>,
    non_informational_response_start_time: Option<TimeTicks>,
    first_early_hints_time: Option<TimeTicks>,

    /// The Content-Length, or -1 if unknown.
    response_body_length: i64,
    response_is_keep_alive: bool,
    has_seen_status_line: bool,
    response_body_read: i64,
    chunked_decoder: Option<HttpChunkedDecoder>,

    /// Where the caller wants the body data.
    user_read_buf: Option<Rc<dyn IOBuffer>>,
    user_read_buf_len: usize,

    confirm_handshake_callback: Option<CompletionOnceCallback>,
    callback: Option<CompletionOnceCallback>,

    /// The socket, owned by the caller. None after `on_connection_close`.
    stream_socket: Option<Rc<RefCell<dyn StreamSocket>>>,
    connection_is_reused: bool,
    is_for_get_to_http_proxy: bool,
    net_log: NetLogWithSource<'static>,

    /// Buffer used to read the request body from the upload stream.
    request_body_read_buf: Option<Rc<RefCell<SeekableBuffer>>>,
    /// Buffer used to send the request body. The same buffer as
    /// `request_body_read_buf` unless the data is chunked.
    request_body_send_buf: Option<Rc<RefCell<SeekableBuffer>>>,
    sent_last_chunk: bool,
    discarded_extra_data: bool,
    truncate_to_content_length_enabled: bool,
    upload_error: Error,

    pending_fill: PendingFill,
    features: FeatureList,
    clock: Rc<dyn Clock>,
    /// The annotation of the request, set by `send_request`.
    traffic_annotation: Option<NetworkTrafficAnnotationTag>,
    /// The bytes of the body read that is in progress, for DoReadBodyComplete.
    body_landing: Option<Rc<FillOnceIOBuffer>>,
}

/// Sends a request and reads its response on a socket. The C++
/// `net::HttpStreamParser`.
pub struct HttpStreamParser {
    inner: Rc<RefCell<Inner>>,
    url: GURL,
    method: String,
}

impl HttpStreamParser {
    /// `HttpStreamParser::kChunkHeaderFooterSize`.
    pub const CHUNK_HEADER_FOOTER_SIZE: usize = CHUNK_HEADER_FOOTER_SIZE;

    /// Same as the C++ constructor. `features` replaces the global feature
    /// list. `read_buffer` is shared with the caller, which may use any data
    /// that is left over after parsing.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        stream_socket: Rc<RefCell<dyn StreamSocket>>,
        connection_is_reused: bool,
        is_for_get_to_http_proxy: bool,
        url: GURL,
        method: &str,
        upload_data_stream: Option<Rc<RefCell<dyn UploadBody>>>,
        read_buffer: Rc<RefCell<net_base_s4::io_buffer::GrowableIOBuffer>>,
        net_log: NetLogWithSource<'static>,
        features: &FeatureList,
        deps: Rc<dyn ResponseHeadersDeps>,
        clock: Rc<dyn Clock>,
    ) -> Self {
        let truncate = features.is_enabled(TRUNCATE_BODY_TO_CONTENT_LENGTH);
        let inner = Rc::new_cyclic(|weak| {
            RefCell::new(Inner {
                self_weak: weak.clone(),
                io_state: IoState::None,
                url: url.clone(),
                method: method.to_owned(),
                deps,
                upload_data_stream,
                request_headers: None,
                request_headers_length: 0,
                read_buf: read_buffer,
                read_buf_unused_offset: 0,
                response_header_start_offset: None,
                received_bytes: 0,
                sent_bytes: 0,
                response: None,
                first_response_start_time: None,
                current_response_start_time: None,
                non_informational_response_start_time: None,
                first_early_hints_time: None,
                response_body_length: -1,
                response_is_keep_alive: false,
                has_seen_status_line: false,
                response_body_read: 0,
                chunked_decoder: None,
                user_read_buf: None,
                user_read_buf_len: 0,
                confirm_handshake_callback: None,
                callback: None,
                stream_socket: Some(stream_socket),
                connection_is_reused,
                is_for_get_to_http_proxy,
                net_log,
                request_body_read_buf: None,
                request_body_send_buf: None,
                sent_last_chunk: false,
                discarded_extra_data: false,
                truncate_to_content_length_enabled: truncate,
                upload_error: OK,
                pending_fill: PendingFill::None,
                features: features.clone(),
                clock,
                traffic_annotation: None,
                body_landing: None,
            })
        });
        HttpStreamParser {
            inner,
            url,
            method: method.to_owned(),
        }
    }

    /// `url()`.
    pub fn url(&self) -> &GURL {
        &self.url
    }

    /// `method()`.
    pub fn method(&self) -> &str {
        &self.method
    }

    /// `received_bytes()`, in bytes.
    pub fn received_bytes(&self) -> u64 {
        self.inner.borrow().received_bytes
    }

    /// `sent_bytes()`, in bytes.
    pub fn sent_bytes(&self) -> u64 {
        self.inner.borrow().sent_bytes
    }

    /// `first_response_start_time()`. None where the C++ time is null.
    pub fn first_response_start_time(&self) -> Option<TimeTicks> {
        self.inner.borrow().first_response_start_time
    }

    /// `non_informational_response_start_time()`. None where the C++ time is null.
    pub fn non_informational_response_start_time(&self) -> Option<TimeTicks> {
        self.inner.borrow().non_informational_response_start_time
    }

    /// `first_early_hints_time()`. None where the C++ time is null.
    pub fn first_early_hints_time(&self) -> Option<TimeTicks> {
        self.inner.borrow().first_early_hints_time
    }

    /// Sends the request line and headers, and then the body. Same as the C++
    /// `SendRequest()`. `response` is shared with the caller.
    pub fn send_request(
        &mut self,
        request_line: &str,
        headers: &net_http_s1::http_request_headers::HttpRequestHeaders,
        traffic_annotation: NetworkTrafficAnnotationTag,
        response: Rc<RefCell<HttpResponseInfo>>,
        callback: CompletionOnceCallback,
    ) -> i32 {
        self.inner.borrow_mut().traffic_annotation = Some(traffic_annotation);
        let inner = Rc::clone(&self.inner);
        let mut st = inner.borrow_mut();
        assert_eq!(st.io_state, IoState::None);
        assert!(st.callback.is_none());

        net_http_s1::http_log_util::net_log_request_headers(
            &st.net_log,
            NetLogEventType::HttpTransactionSendRequestHeaders,
            request_line.as_bytes(),
            headers,
            // Request headers have no challenge to redact.
            |_: &[u8]| net_http_s1::http_log_util::AuthChallengeParts::default(),
        );

        st.response = Some(Rc::clone(&response));

        // Put the peer's IP address and port into the response.
        let peer = match st.stream_socket.as_ref() {
            Some(socket) => socket.borrow().get_peer_address(),
            None => Err(net_base_s2::net_error_list::ERR_SOCKET_NOT_CONNECTED),
        };
        let ip_endpoint: IPEndPoint = match peer {
            Ok(endpoint) => endpoint,
            Err(result) => return result,
        };
        response.borrow_mut().remote_endpoint = ip_endpoint;

        let mut request: Vec<u8> = request_line.as_bytes().to_vec();
        request.extend_from_slice(&headers.to_bytes());
        st.request_headers_length = request.len();

        if let Some(body) = st.upload_data_stream.clone() {
            let send_buf = Rc::new(RefCell::new(SeekableBuffer::new(REQUEST_BODY_BUFFER_SIZE)));
            st.request_body_send_buf = Some(Rc::clone(&send_buf));
            if body.borrow().is_chunked() {
                // The read buffer is smaller, so the encoded chunk fits in the
                // send buffer.
                st.request_body_read_buf = Some(Rc::new(RefCell::new(SeekableBuffer::new(
                    REQUEST_BODY_BUFFER_SIZE - CHUNK_HEADER_FOOTER_SIZE,
                ))));
            } else {
                // No need to encode the request body; send the raw data.
                st.request_body_read_buf = Some(send_buf);
            }
        }

        st.io_state = IoState::SendHeaders;

        // If we have a small request body, merge it with the headers into a
        // single write.
        let mut did_merge = false;
        let merge_body = st.upload_data_stream.clone();
        let may_merge = {
            let guard = merge_body.as_ref().map(|b| b.borrow());
            should_merge_request_headers_and_body_impl(request.len(), guard.as_deref())
        };
        if may_merge {
            let body = match merge_body {
                Some(body) => body,
                None => return ERR_INVALID_ARGUMENT,
            };
            let body_size = body.borrow().size();
            let merged_size = usize::try_from(request.len() as u64 + body_size).unwrap_or(0);
            let mut merged = DrainableBuf {
                data: vec![0; merged_size],
                consumed: 0,
            };
            merged.data[..request.len()].copy_from_slice(&request);
            // Size of IOBuffers always fits within an int.
            merged.did_consume(request.len());
            st.request_headers = Some(merged);

            loop {
                let is_eof = body.borrow().is_eof();
                if is_eof {
                    break;
                }
                let remaining = st
                    .request_headers
                    .as_ref()
                    .map_or(0, |b| b.bytes_remaining());
                assert!(remaining > 0);
                let fill = Rc::new(FillOnceIOBuffer::new(remaining));
                let consumed = body.borrow_mut().read(
                    Rc::clone(&fill) as Rc<dyn IOBuffer>,
                    i32::try_from(remaining).unwrap_or(i32::MAX),
                    None,
                );
                // Read() must succeed synchronously if not chunked and in memory.
                assert!(consumed > 0);
                let n = usize::try_from(consumed).unwrap_or(0);
                if let Some(buf) = st.request_headers.as_mut() {
                    let bytes = fill.span();
                    buf.data[buf.consumed..buf.consumed + n].copy_from_slice(&bytes[..n]);
                    buf.did_consume(n);
                }
            }
            if let Some(buf) = st.request_headers.as_mut() {
                assert_eq!(buf.bytes_remaining(), 0);
                // Reset the offset, so the buffer can be read from the beginning.
                buf.set_offset(0);
            }
            did_merge = true;

            let size = body.borrow().size();
            net_log_send_request_body(&st.net_log, size, false, true);
        }

        if !did_merge {
            // The request headers only.
            st.request_headers = Some(DrainableBuf {
                data: request.clone(),
                consumed: 0,
            });
        }

        drop(st);
        let result = Self::do_loop_locked(&inner, OK);
        let mut st = inner.borrow_mut();
        if result == ERR_IO_PENDING {
            st.callback = Some(callback);
        }
        if result > 0 {
            OK
        } else {
            result
        }
    }

    /// `ConfirmHandshake()`. Calls `callback` when the handshake is confirmed,
    /// if it is still pending.
    pub fn confirm_handshake(&mut self, callback: CompletionOnceCallback) -> i32 {
        let inner = Rc::clone(&self.inner);
        let weak = Rc::downgrade(&inner);
        let ret = {
            let st = inner.borrow();
            match st.stream_socket.as_ref() {
                Some(socket) => {
                    let cb: CompletionOnceCallback = Box::new(move |rv| {
                        if let Some(inner) = weak.upgrade() {
                            let cb = inner.borrow_mut().confirm_handshake_callback.take();
                            if let Some(cb) = cb {
                                cb(rv);
                            }
                        }
                    });
                    socket.borrow_mut().confirm_handshake(cb)
                }
                None => ERR_SOCKET_NOT_CONNECTED_CODE,
            }
        };
        if ret == ERR_IO_PENDING {
            inner.borrow_mut().confirm_handshake_callback = Some(callback);
        }
        ret
    }

    /// `ReadResponseHeaders()`. Returns `OK` once the headers are parsed, or a
    /// network error, or `ERR_IO_PENDING` with `callback` run later.
    pub fn read_response_headers(&mut self, callback: CompletionOnceCallback) -> i32 {
        let inner = Rc::clone(&self.inner);
        let result = {
            let mut st = inner.borrow_mut();
            assert!(matches!(st.io_state, IoState::None | IoState::Done));
            assert!(st.callback.is_none());
            assert_eq!(st.read_buf_unused_offset, 0);
            assert!(st.send_request_buffers_empty());

            // This can be called in STATE_DONE if the connection is closed after
            // seeing just a 1xx response code.
            if st.io_state == IoState::Done {
                return ERR_CONNECTION_CLOSED;
            }

            st.io_state = IoState::ReadHeaders;
            let mut result = OK;
            {
                let mut rb = st.read_buf.borrow_mut();
                if rb.offset() > 0 {
                    // Simulate the state where the data was just read from the socket.
                    result = rb.offset();
                    rb.set_offset(0);
                }
            }
            if result > 0 {
                st.io_state = IoState::ReadHeadersComplete;
            }
            result
        };
        let result = Self::do_loop_locked(&inner, result);
        if result == ERR_IO_PENDING {
            inner.borrow_mut().callback = Some(callback);
        }
        if result > 0 {
            OK
        } else {
            result
        }
    }

    /// `ReadResponseBody()`. `buf` must not have been filled before. Its
    /// content is set when the read returns data.
    pub fn read_response_body(
        &mut self,
        buf: Rc<dyn IOBuffer>,
        buf_len: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let inner = Rc::clone(&self.inner);
        {
            let mut st = inner.borrow_mut();
            assert!(matches!(st.io_state, IoState::None | IoState::Done));
            assert!(st.callback.is_none());
            assert!(buf_len <= MAX_BUF_SIZE);
            assert!(st.send_request_buffers_empty());

            if st.io_state == IoState::Done {
                return OK;
            }
            st.user_read_buf = Some(buf);
            st.user_read_buf_len = usize::try_from(buf_len).unwrap_or(0);
            st.io_state = IoState::ReadBody;
        }
        let result = Self::do_loop_locked(&inner, OK);
        if result == ERR_IO_PENDING {
            inner.borrow_mut().callback = Some(callback);
        }
        result
    }

    /// Whether the response body has been read in full.
    pub fn is_response_body_complete(&self) -> bool {
        self.inner.borrow().is_response_body_complete()
    }

    /// Whether the end of the response can be found.
    pub fn can_find_end_of_response(&self) -> bool {
        self.inner.borrow().can_find_end_of_response()
    }

    /// Whether data after the current response is already buffered.
    pub fn is_more_data_buffered(&self) -> bool {
        self.inner.borrow().is_more_data_buffered()
    }

    /// Whether the connection can be reused. The connection can be reused if
    /// it is still connected, the response is keep-alive, and the end of the
    /// response is known.
    pub fn can_reuse_connection(&self) -> bool {
        let st = self.inner.borrow();
        if !st.can_find_end_of_response() {
            return false;
        }
        if !st.response_is_keep_alive {
            return false;
        }
        // Extra data after the body means the socket is not reused.
        if (st.is_response_body_complete() && st.is_more_data_buffered()) || st.discarded_extra_data
        {
            return false;
        }
        // The socket is None after `on_connection_close()`.
        match st.stream_socket.as_ref() {
            Some(socket) => socket.borrow().is_connected(),
            None => false,
        }
    }

    /// Called when the stream is closed.
    pub fn on_connection_close(&mut self) {
        self.inner.borrow_mut().stream_socket = None;
    }

    /// Encodes `payload` in the chunked format into `output`: `HEX\r\n` then
    /// the payload and `\r\n`. Returns the number of bytes written, or
    /// `ERR_INVALID_ARGUMENT` if `output` is too small.
    pub fn encode_chunk(payload: &[u8], output: &mut [u8]) -> i32 {
        encode_chunk(payload, output)
    }

    /// Whether the request headers and body should be merged. Same as the C++
    /// `ShouldMergeRequestHeadersAndBody()`.
    pub fn should_merge_request_headers_and_body(
        request_headers: &[u8],
        request_body: Option<&dyn UploadBody>,
    ) -> bool {
        should_merge_request_headers_and_body_impl(request_headers.len(), request_body)
    }

    /// Calls the completion of a socket or upload read.
    fn on_io_complete(inner: &Rc<RefCell<Inner>>, result: i32) {
        let (result, callback) = {
            let mut st = inner.borrow_mut();
            st.absorb_pending_fill(result);
            let result = Self::do_loop_on(&mut st, result);
            let callback = if result != ERR_IO_PENDING {
                st.callback.take()
            } else {
                None
            };
            (result, callback)
        };
        // The client callback can do anything, including dropping this object,
        // so it runs after the state is released.
        if let Some(callback) = callback {
            callback(result);
        }
    }

    /// Runs the state machine with the state borrowed, then returns the result.
    fn do_loop_locked(inner: &Rc<RefCell<Inner>>, result: i32) -> i32 {
        let mut st = inner.borrow_mut();
        Self::do_loop_on(&mut st, result)
    }

    fn do_loop_on(st: &mut Inner, result: i32) -> i32 {
        st.do_loop(result)
    }
}

/// The 'socket is not connected' code of the C++ `ERR_SOCKET_NOT_CONNECTED`.
const ERR_SOCKET_NOT_CONNECTED_CODE: Error = net_base_s2::net_error_list::ERR_SOCKET_NOT_CONNECTED;

/// The request body length and whether it is chunked, as the C++
/// `NetLogSendRequestBody` records them.
fn net_log_send_request_body(
    net_log: &NetLogWithSource<'_>,
    length: u64,
    is_chunked: bool,
    did_merge: bool,
) {
    net_log.add_event_with_params(NetLogEventType::HttpTransactionSendRequestBody, || {
        let mut dict = chromium_base::value::Dict::new();
        dict.insert(
            "length".to_owned(),
            chromium_base::value::Value::Int(i32::try_from(length).unwrap_or(i32::MAX)),
        );
        dict.insert(
            "is_chunked".to_owned(),
            chromium_base::value::Value::Bool(is_chunked),
        );
        dict.insert(
            "did_merge".to_owned(),
            chromium_base::value::Value::Bool(did_merge),
        );
        dict
    });
}

/// `ShouldTryReadingOnUploadError`: the server may send an error body after a
/// connection reset while the body is uploaded.
fn should_try_reading_on_upload_error(error_code: Error) -> bool {
    error_code == ERR_CONNECTION_RESET
}

/// The C++ `GetResponseHeaderLines`: each header line, ended by `\n`. The
/// header bytes are not text, so the result is bytes, and nothing is replaced.
pub fn get_response_header_lines(headers: &HttpResponseHeaders) -> Vec<u8> {
    let mut out = Vec::new();
    for piece in headers.raw_headers().split(|&b| b == 0) {
        if piece.is_empty() {
            continue;
        }
        out.extend_from_slice(piece);
        out.push(b'\n');
    }
    out
}

/// Encodes `payload` as a chunk. See [`HttpStreamParser::encode_chunk`].
pub fn encode_chunk(payload: &[u8], output: &mut [u8]) -> i32 {
    if output.len() < payload.len() + CHUNK_HEADER_FOOTER_SIZE {
        return ERR_INVALID_ARGUMENT;
    }
    let header = format!("{:X}\r\n", payload.len());
    let mut written = 0;
    for part in [header.as_bytes(), payload, b"\r\n"] {
        output[written..written + part.len()].copy_from_slice(part);
        written += part.len();
    }
    i32::try_from(written).unwrap_or(i32::MAX)
}

fn should_merge_request_headers_and_body_impl(
    request_headers_len: usize,
    request_body: Option<&dyn UploadBody>,
) -> bool {
    if let Some(body) = request_body {
        // is_in_memory() ensures that the body is not chunked.
        if body.is_in_memory() && body.size() > 0 {
            let merged_size = request_headers_len as u64 + body.size();
            if merged_size <= MAX_MERGED_HEADER_AND_BODY_SIZE {
                return true;
            }
        }
    }
    false
}

impl Inner {
    fn is_response_body_complete(&self) -> bool {
        if let Some(decoder) = self.chunked_decoder.as_ref() {
            return decoder.reached_eof();
        }
        if self.response_body_length != -1 {
            return self.response_body_read >= self.response_body_length;
        }
        // Must read to EOF.
        false
    }

    fn can_find_end_of_response(&self) -> bool {
        self.chunked_decoder.is_some() || self.response_body_length >= 0
    }

    fn is_more_data_buffered(&self) -> bool {
        let rb = self.read_buf.borrow();
        rb.offset() > 0 && (rb.offset() as usize) > self.read_buf_unused_offset
    }

    fn send_request_buffers_empty(&self) -> bool {
        self.request_headers.is_none()
            && self.request_body_send_buf.is_none()
            && self.request_body_read_buf.is_none()
    }

    /// Copies the bytes of a read that completed into the buffer it filled.
    /// `result` is the byte count, or a negative error.
    fn absorb_pending_fill(&mut self, result: i32) {
        match std::mem::replace(&mut self.pending_fill, PendingFill::None) {
            PendingFill::None => {}
            PendingFill::HeaderRead(fill) => {
                if let Ok(n) = usize::try_from(result) {
                    if n > 0 {
                        let offset = self.read_buf.borrow().offset();
                        let mut rb = self.read_buf.borrow_mut();
                        let start = usize::try_from(offset).unwrap_or(0);
                        let dest = rb.everything_mut();
                        dest[start..start + n].copy_from_slice(&fill.span()[..n]);
                    }
                }
            }
            PendingFill::UploadRead(fill) => {
                if let Ok(n) = usize::try_from(result) {
                    if n > 0 {
                        if let Some(buf) = self.request_body_read_buf.as_ref() {
                            let mut buf = buf.borrow_mut();
                            buf.writable()[..n].copy_from_slice(&fill.span()[..n]);
                        }
                    }
                }
            }
        }
    }

    /// Calls the socket's `read` into a fresh buffer. The pending fill
    /// receives the bytes when the read returns.
    fn socket_read(
        &mut self,
        buf_len: usize,
        fill_kind: fn(Rc<FillOnceIOBuffer>) -> PendingFill,
    ) -> i32 {
        let fill = Rc::new(FillOnceIOBuffer::new(buf_len));
        self.pending_fill = fill_kind(Rc::clone(&fill));
        let len = i32::try_from(buf_len).unwrap_or(i32::MAX);
        let result = match self.stream_socket.as_ref() {
            Some(socket) => socket.borrow_mut().read(
                Rc::clone(&fill) as Rc<dyn IOBuffer>,
                len,
                io_callback(self.self_weak.clone()),
            ),
            None => ERR_SOCKET_NOT_CONNECTED_CODE,
        };
        if result != ERR_IO_PENDING {
            self.absorb_pending_fill(result);
        }
        result
    }

    /// Writes `data` to the socket with the request's annotation.
    fn socket_write(&mut self, data: Rc<dyn IOBuffer>, len: i32) -> i32 {
        let Some(tag) = self.traffic_annotation else {
            return ERR_INVALID_ARGUMENT;
        };
        match self.stream_socket.as_ref() {
            Some(socket) => {
                socket
                    .borrow_mut()
                    .write(data, len, io_callback(self.self_weak.clone()), &tag)
            }
            None => ERR_SOCKET_NOT_CONNECTED_CODE,
        }
    }

    /// Runs the state machine until it waits or is done. Same as `DoLoop()`.
    fn do_loop(&mut self, mut result: i32) -> i32 {
        loop {
            assert_ne!(ERR_IO_PENDING, result);
            assert_ne!(IoState::Done, self.io_state);
            assert_ne!(IoState::None, self.io_state);
            let state = self.io_state;
            self.io_state = IoState::None;
            result = match state {
                IoState::SendHeaders => {
                    assert_eq!(OK, result);
                    let r = self.do_send_headers();
                    assert_ne!(IoState::None, self.io_state);
                    r
                }
                IoState::SendHeadersComplete => {
                    let r = self.do_send_headers_complete(result);
                    assert_ne!(IoState::None, self.io_state);
                    r
                }
                IoState::SendBody => {
                    assert_eq!(OK, result);
                    let r = self.do_send_body();
                    assert_ne!(IoState::None, self.io_state);
                    r
                }
                IoState::SendBodyComplete => {
                    let r = self.do_send_body_complete(result);
                    assert_ne!(IoState::None, self.io_state);
                    r
                }
                IoState::SendRequestReadBodyComplete => {
                    let r = self.do_send_request_read_body_complete(result);
                    assert_ne!(IoState::None, self.io_state);
                    r
                }
                IoState::SendRequestComplete => self.do_send_request_complete(result),
                IoState::ReadHeaders => {
                    self.net_log_begin_read_headers();
                    assert!(result >= 0);
                    self.do_read_headers()
                }
                IoState::ReadHeadersComplete => {
                    let r = self.do_read_headers_complete(result);
                    self.net_log_end_read_headers(r);
                    r
                }
                IoState::ReadBody => {
                    assert!(result >= 0);
                    self.do_read_body()
                }
                IoState::ReadBodyComplete => self.do_read_body_complete(result),
                IoState::Done | IoState::None => unreachable!("DoLoop state"),
            };
            if result == ERR_IO_PENDING
                || self.io_state == IoState::Done
                || self.io_state == IoState::None
            {
                break;
            }
        }
        result
    }

    fn net_log_begin_read_headers(&self) {
        self.net_log
            .begin_event(NetLogEventType::HttpStreamParserReadHeaders);
    }

    fn net_log_end_read_headers(&self, result: i32) {
        self.net_log
            .end_event_with_net_error_code(NetLogEventType::HttpStreamParserReadHeaders, result);
    }

    fn do_send_headers(&mut self) -> i32 {
        let (bytes_remaining, is_full) = {
            let buf = self.request_headers.as_ref().expect("request headers");
            (buf.bytes_remaining(), buf.bytes_remaining() == buf.size())
        };
        assert!(bytes_remaining > 0);

        // The best estimate of the request time is when the first bytes of the
        // request headers are sent.
        if is_full {
            if let Some(response) = self.response.as_ref() {
                response.borrow_mut().request_time = self.clock.now();
            }
        }

        self.io_state = IoState::SendHeadersComplete;
        let data = self
            .request_headers
            .as_ref()
            .map(|b| copy_buffer(b.remaining()))
            .unwrap_or_else(|| copy_buffer(&[]));
        self.socket_write(data, i32::try_from(bytes_remaining).unwrap_or(i32::MAX))
    }

    fn do_send_headers_complete(&mut self, result: i32) -> i32 {
        if result < 0 {
            // If the headers and body were merged, all the headers were sent
            // but not all of the body. For an error the server may answer, act
            // as if the request was sent, and keep the error.
            self.io_state = IoState::SendRequestComplete;
            let consumed = self
                .request_headers
                .as_ref()
                .map_or(0, |b| b.bytes_consumed());
            if consumed >= self.request_headers_length && should_try_reading_on_upload_error(result)
            {
                self.upload_error = result;
                return OK;
            }
            return result;
        }

        let n = usize::try_from(result).unwrap_or(0);
        self.sent_bytes += n as u64;
        if let Some(buf) = self.request_headers.as_mut() {
            buf.did_consume(n);
        }
        let remaining = self
            .request_headers
            .as_ref()
            .map_or(0, |b| b.bytes_remaining());
        if remaining > 0 {
            self.io_state = IoState::SendHeaders;
            return OK;
        }

        if let Some(body) = self.upload_data_stream.clone() {
            let (chunked, size, eof) = {
                let b = body.borrow();
                (b.is_chunked(), b.size(), b.is_eof())
            };
            // !is_eof() means that the body was not merged.
            if chunked || (size > 0 && !eof) {
                net_log_send_request_body(&self.net_log, size, chunked, false);
                self.io_state = IoState::SendBody;
                return OK;
            }
        }

        // Finished sending the request.
        self.io_state = IoState::SendRequestComplete;
        OK
    }

    fn do_send_body(&mut self) -> i32 {
        let send = self.request_body_send_buf.clone().expect("send buffer");
        let remaining = send.borrow().bytes_remaining();
        if remaining > 0 {
            self.io_state = IoState::SendBodyComplete;
            let data = copy_buffer(send.borrow().unconsumed());
            return self.socket_write(data, i32::try_from(remaining).unwrap_or(i32::MAX));
        }

        let body = self.upload_data_stream.clone().expect("upload stream");
        if body.borrow().is_chunked() && self.sent_last_chunk {
            // Finished sending the request.
            self.io_state = IoState::SendRequestComplete;
            return OK;
        }

        let read = self.request_body_read_buf.clone().expect("read buffer");
        let capacity = read.borrow().capacity();
        read.borrow_mut().clear();
        self.io_state = IoState::SendRequestReadBodyComplete;
        let fill = Rc::new(FillOnceIOBuffer::new(capacity));
        self.pending_fill = PendingFill::UploadRead(Rc::clone(&fill));
        let result = body.borrow_mut().read(
            Rc::clone(&fill) as Rc<dyn IOBuffer>,
            i32::try_from(capacity).unwrap_or(i32::MAX),
            Some(io_callback(self.self_weak.clone())),
        );
        if result != ERR_IO_PENDING {
            self.absorb_pending_fill(result);
        }
        result
    }

    fn do_send_body_complete(&mut self, result: i32) -> i32 {
        if result < 0 {
            // Stash the error if it is one to read after, and act as if the
            // request was sent.
            self.io_state = IoState::SendRequestComplete;
            if should_try_reading_on_upload_error(result) {
                self.upload_error = result;
                return OK;
            }
            return result;
        }

        let n = usize::try_from(result).unwrap_or(0);
        self.sent_bytes += n as u64;
        if let Some(send) = self.request_body_send_buf.as_ref() {
            send.borrow_mut().did_consume(n);
        }
        self.io_state = IoState::SendBody;
        OK
    }

    fn do_send_request_read_body_complete(&mut self, mut result: i32) -> i32 {
        // `result` is the result of the read of the request body in DoSendBody().
        if result < 0 {
            self.io_state = IoState::SendRequestComplete;
            return result;
        }

        let body = self.upload_data_stream.clone().expect("upload stream");
        let chunked = body.borrow().is_chunked();
        // Chunked data needs to be encoded.
        if chunked {
            if result == 0 {
                // Reached the end.
                assert!(body.borrow().is_eof());
                self.sent_last_chunk = true;
            }
            // Encode the buffer as one chunk.
            let read = self.request_body_read_buf.clone().expect("read buffer");
            let n = usize::try_from(result).unwrap_or(0);
            let payload: Vec<u8> = read.borrow().data[..n].to_vec();
            let send = self.request_body_send_buf.clone().expect("send buffer");
            send.borrow_mut().clear();
            result = encode_chunk(&payload, send.borrow_mut().writable());
        }

        if result == 0 {
            // Reaching EOF means the body is sent unless it is chunked, in
            // which case the terminal chunk is still needed.
            assert!(body.borrow().is_eof());
            assert!(!chunked);
            // Finished sending the request.
            self.io_state = IoState::SendRequestComplete;
        } else if result > 0 {
            if let Some(send) = self.request_body_send_buf.as_ref() {
                send.borrow_mut()
                    .did_append(usize::try_from(result).unwrap_or(0));
            }
            result = 0;
            self.io_state = IoState::SendBody;
        }
        result
    }

    fn do_send_request_complete(&mut self, result: i32) -> i32 {
        assert_ne!(ERR_IO_PENDING, result);
        self.request_headers = None;
        self.upload_data_stream = None;
        self.request_body_send_buf = None;
        self.request_body_read_buf = None;
        result
    }

    fn do_read_headers(&mut self) -> i32 {
        self.io_state = IoState::ReadHeadersComplete;

        // Grow the read buffer if necessary.
        {
            let mut rb = self.read_buf.borrow_mut();
            if rb.remaining_capacity() == 0 {
                let cap = rb.capacity() + HEADER_BUF_INITIAL_SIZE;
                rb.set_capacity(cap);
            }
        }
        let remaining = self.read_buf.borrow().remaining_capacity();
        let remaining = usize::try_from(remaining).unwrap_or(0);
        self.socket_read(remaining, PendingFill::HeaderRead)
    }

    fn do_read_headers_complete(&mut self, result: i32) -> i32 {
        // The result of the read is (byte count | error); this returns (error | OK).
        let mut result = self.handle_read_header_result(result);

        // If still reading the headers, just return the result.
        if self.io_state == IoState::ReadHeaders {
            return result;
        }

        assert_ne!(ERR_IO_PENDING, result);

        // If there was an error uploading the request body, the result may
        // need to change.
        if self.upload_error != OK {
            // On errors, use the original error received when sending the
            // request.
            if result < 0 {
                self.io_state = IoState::Done;
                // Don't let the caller see the headers.
                if let Some(response) = self.response.as_ref() {
                    response.borrow_mut().headers = None;
                }
                result = self.upload_error;
            } else {
                // Skip 1xx responses, and let 4xx/5xx error responses override
                // the upload error. For other status codes, return the upload
                // error.
                let class = self
                    .response
                    .as_ref()
                    .and_then(|r| r.borrow().headers.as_ref().map(|h| h.response_code() / 100));
                if let Some(class) = class {
                    if class != 1 && class != 4 && class != 5 {
                        self.io_state = IoState::Done;
                        if let Some(response) = self.response.as_ref() {
                            response.borrow_mut().headers = None;
                        }
                        result = self.upload_error;
                    }
                }
            }
        }

        // If there will be no more header reads, clear the request and response
        // pointers. The body may be read after the caller has dropped the
        // objects that own them.
        let is_1xx = self
            .response
            .as_ref()
            .and_then(|r| {
                r.borrow()
                    .headers
                    .as_ref()
                    .map(|h| h.response_code() / 100 == 1)
            })
            .unwrap_or(false);
        let has_headers = self
            .response
            .as_ref()
            .map(|r| r.borrow().headers.is_some())
            .unwrap_or(false);
        if self.io_state == IoState::Done || !has_headers || !is_1xx {
            self.response = None;
        }

        result
    }

    fn do_read_body(&mut self) -> i32 {
        self.io_state = IoState::ReadBodyComplete;

        let user_len = self.user_read_buf_len;
        assert!(self.user_read_buf.is_some());

        // There may be additional data after the end of the body waiting in
        // the socket. Read as much as possible, and discard any extra data.
        let mut remaining_read_len = user_len as u64;
        let mut remaining_body: u64 = 0;
        if self.truncate_to_content_length_enabled
            && self.chunked_decoder.is_none()
            && self.response_body_length >= 0
        {
            remaining_body =
                u64::try_from(self.response_body_length - self.response_body_read).unwrap_or(0);
            remaining_read_len = remaining_read_len.min(remaining_body);
        }

        // There may be data left over from reading the response headers.
        let read_offset = self.read_buf.borrow().offset();
        if read_offset > 0 {
            let read_offset_s = read_offset as usize;
            assert!(read_offset_s >= self.read_buf_unused_offset);
            let available = read_offset_s - self.read_buf_unused_offset;
            if available > 0 {
                let bytes_from_buffer = (available as u64).min(remaining_read_len) as usize;
                let start = self.read_buf_unused_offset;
                let bytes: Vec<u8> =
                    self.read_buf.borrow().everything()[start..start + bytes_from_buffer].to_vec();
                // The bytes go through DoReadBodyComplete, which filters them
                // and then fills the caller's buffer.
                let landing = Rc::new(FillOnceIOBuffer::new(user_len));
                landing.fill(&bytes);
                self.body_landing = Some(landing);
                self.read_buf_unused_offset += bytes_from_buffer;
                // Clear the remaining data if the end of the body was reached.
                if self.truncate_to_content_length_enabled
                    && remaining_body == bytes_from_buffer as u64
                    && available > bytes_from_buffer
                {
                    self.read_buf.borrow_mut().set_capacity(0);
                    self.read_buf_unused_offset = 0;
                    self.discarded_extra_data = true;
                } else if bytes_from_buffer == available {
                    self.read_buf.borrow_mut().set_capacity(0);
                    self.read_buf_unused_offset = 0;
                }
                return i32::try_from(bytes_from_buffer).unwrap_or(i32::MAX);
            }
            self.read_buf.borrow_mut().set_capacity(0);
            self.read_buf_unused_offset = 0;
        }

        // Check whether the body is complete.
        if self.is_response_body_complete() {
            return 0;
        }

        // DoReadBodyComplete truncates the amount read, whether the read
        // completes synchronously or not. The socket fills a private buffer,
        // which is copied to the caller's buffer afterwards.
        assert_eq!(0, self.read_buf.borrow().offset());
        let landing = Rc::new(FillOnceIOBuffer::new(user_len));
        self.body_landing = Some(Rc::clone(&landing));
        let len = i32::try_from(user_len).unwrap_or(i32::MAX);
        let weak = self.self_weak.clone();
        match self.stream_socket.as_ref() {
            Some(socket) => {
                socket
                    .borrow_mut()
                    .read(landing as Rc<dyn IOBuffer>, len, io_callback(weak))
            }
            None => ERR_SOCKET_NOT_CONNECTED_CODE,
        }
    }

    fn do_read_body_complete(&mut self, mut result: i32) -> i32 {
        let landing = self.body_landing.take();
        let user = self.user_read_buf.clone();
        // The bytes of this read, before any filtering.
        let mut payload: Vec<u8> = match (&landing, result > 0) {
            (Some(l), true) => l.first(usize::try_from(result).unwrap_or(0)).to_vec(),
            _ => Vec::new(),
        };

        // Check whether too much was read, and discard what is past the
        // Content-Length.
        if self.truncate_to_content_length_enabled
            && self.chunked_decoder.is_none()
            && self.response_body_length >= 0
        {
            let remaining_body =
                u64::try_from(self.response_body_length - self.response_body_read).unwrap_or(0);
            let remaining_read_len = (self.user_read_buf_len as u64).min(remaining_body);
            if result > 0 && result as u64 > remaining_read_len {
                // Truncate to only what is in the body.
                result = i32::try_from(remaining_read_len).unwrap_or(0);
                self.discarded_extra_data = true;
            }
        }

        // The connection was closed. See the cases described in the C++ source:
        // an incomplete body is an error when the length is known.
        if result == 0 && !self.is_response_body_complete() && self.can_find_end_of_response() {
            result = if self.chunked_decoder.is_some() {
                ERR_INCOMPLETE_CHUNKED_ENCODING
            } else {
                ERR_CONTENT_LENGTH_MISMATCH
            };
        }

        if result > 0 {
            self.received_bytes += result as u64;
        }

        // Filter incoming data if it is chunked. Filtering may fail.
        if result > 0 {
            if let Some(decoder) = self.chunked_decoder.as_mut() {
                let n = usize::try_from(result).unwrap_or(0);
                payload.resize(n, 0);
                result = match decoder.filter_buf(&mut payload[..n]) {
                    Ok(filtered) => i32::try_from(filtered).unwrap_or(i32::MAX),
                    Err(_) => ERR_INVALID_CHUNKED_ENCODING,
                };
                if result == 0 && !decoder.reached_eof() {
                    // Do not signal the end of the read yet, or it looks like
                    // end of file. Wait for more data.
                    self.io_state = IoState::ReadBody;
                    return OK;
                }
            }
        }

        if result > 0 {
            self.response_body_read += i64::from(result);
        }

        if result <= 0 || self.is_response_body_complete() {
            self.io_state = IoState::Done;

            // Save the overflow data, which can be in two places: some in the
            // caller's read, and more in `read_buf`. The part from the caller's
            // read came from `read_buf`, so there is room to put it back first.
            let read_offset_s = usize::try_from(self.read_buf.borrow().offset()).unwrap_or(0);
            assert!(read_offset_s >= self.read_buf_unused_offset);
            let additional_save_amount = read_offset_s - self.read_buf_unused_offset;
            let mut save_amount: i32 = 0;
            if let Some(decoder) = self.chunked_decoder.as_ref() {
                save_amount = i32::try_from(decoder.bytes_after_eof()).unwrap_or(i32::MAX);
            } else if self.response_body_length >= 0 {
                let extra_data_read = self.response_body_read - self.response_body_length;
                if extra_data_read > 0 {
                    save_amount = i32::try_from(extra_data_read).unwrap_or(i32::MAX);
                    if result > 0 {
                        result -= save_amount;
                    }
                }
            }

            let new_capacity = usize::try_from(save_amount).unwrap_or(0) + additional_save_amount;
            let new_capacity_i32 = i32::try_from(new_capacity).unwrap_or(i32::MAX);
            assert!(new_capacity_i32 <= MAX_BUF_SIZE);
            {
                let mut rb = self.read_buf.borrow_mut();
                if rb.capacity() < new_capacity_i32 {
                    rb.set_capacity(new_capacity_i32);
                }
            }

            if save_amount > 0 {
                let save_size = save_amount as usize;
                self.received_bytes = self.received_bytes.saturating_sub(save_size as u64);
                let start = usize::try_from(result).unwrap_or(0);
                let source: Vec<u8> = payload
                    .get(start..start + save_size)
                    .unwrap_or(&[])
                    .to_vec();
                let mut rb = self.read_buf.borrow_mut();
                let dest = rb.everything_mut();
                dest[..source.len()].copy_from_slice(&source);
            }
            self.read_buf.borrow_mut().set_offset(save_amount);
            if additional_save_amount > 0 {
                let start = self.read_buf_unused_offset;
                let save = save_amount as usize;
                let mut rb = self.read_buf.borrow_mut();
                let extra: Vec<u8> =
                    rb.everything()[start..start + additional_save_amount].to_vec();
                rb.everything_mut()[save..save + additional_save_amount].copy_from_slice(&extra);
                rb.set_offset(new_capacity_i32);
            }
            self.read_buf_unused_offset = 0;
        } else {
            // Now waiting for more of the body to be read.
            self.user_read_buf = None;
            self.user_read_buf_len = 0;
        }

        // The caller's buffer receives the body bytes that this read returns.
        if result > 0 {
            if let Some(user) = user {
                let n = usize::try_from(result).unwrap_or(0);
                user.fill(&payload[..n.min(payload.len())]);
            }
        }
        result
    }

    /// Handles the result of a header read, and parses the headers if they are
    /// complete. This is most of `DoReadHeadersComplete()`.
    fn handle_read_header_result(&mut self, mut result: i32) -> i32 {
        assert_eq!(0, self.read_buf_unused_offset);

        if result == 0 {
            result = ERR_CONNECTION_CLOSED;
        }

        if result == ERR_CONNECTION_CLOSED {
            // The connection closed without any more data.
            if self.read_buf.borrow().offset() == 0 {
                self.io_state = IoState::Done;
                // An unused connection may have sent a 0-length HTTP/0.9
                // response. Otherwise it was most likely an error.
                if !self.connection_is_reused {
                    return ERR_EMPTY_RESPONSE;
                }
                return result;
            }

            // Accepting truncated headers over HTTPS could allow a MITM to
            // truncate the response. Treat them as an error.
            if self.url.scheme_is_cryptographic() {
                self.io_state = IoState::Done;
                return ERR_RESPONSE_HEADERS_TRUNCATED;
            }

            // Parse what there is and let the caller decide what to do.
            let end_offset = if self.response_header_start_offset.is_some() {
                // The response looks like a truncated set of HTTP headers.
                self.io_state = IoState::ReadBodyComplete;
                usize::try_from(self.read_buf.borrow().offset()).unwrap_or(0)
            } else {
                // The response is HTTP/0.9. The entire response is the body.
                0
            };
            let rv = self.parse_response_headers(end_offset);
            if rv < 0 {
                return rv;
            }
            return result;
        }

        if result < 0 {
            if result == ERR_SSL_CLIENT_AUTH_CERT_NEEDED {
                assert!(self.url.scheme_is_cryptographic());
                let info = match self.stream_socket.as_ref() {
                    Some(socket) => socket.borrow().get_ssl_cert_request_info(),
                    None => None,
                };
                if let Some(response) = self.response.as_ref() {
                    response.borrow_mut().cert_request_info =
                        Some(Arc::new(info.unwrap_or_else(SSLCertRequestInfo::new)));
                }
            }
            self.io_state = IoState::Done;
            return result;
        }

        // The best estimate of the response time is when the first bytes of the
        // response headers are read.
        if self.read_buf.borrow().offset() == 0 {
            if let Some(response) = self.response.as_ref() {
                let mut response = response.borrow_mut();
                let now = self.clock.now();
                response.response_time = now;
                response.original_response_time = now;
            }
            // Also keep the time as TimeTicks for the start times.
            self.current_response_start_time = Some(self.clock.now_ticks());
        }

        // For the first response start time, use the time that the first byte
        // of any response was received, including 1xx responses.
        if self.first_response_start_time.is_none() {
            self.first_response_start_time = self.current_response_start_time;
        }

        let new_offset = self.read_buf.borrow().offset() + result;
        self.read_buf.borrow_mut().set_offset(new_offset);
        assert!(new_offset <= self.read_buf.borrow().capacity());
        assert!(result > 0);

        let end_of_header_offset = self.find_and_parse_response_headers(result);

        // -1 means that the end of the headers was not found. Anything less is
        // an error.
        if end_of_header_offset < -1 {
            return end_of_header_offset;
        }

        if end_of_header_offset == -1 {
            self.io_state = IoState::ReadHeaders;
            // Prevent growing the headers buffer indefinitely.
            if self.read_buf.borrow().offset() >= MAX_HEADER_BUF_SIZE {
                self.io_state = IoState::Done;
                return ERR_RESPONSE_HEADERS_TOO_BIG;
            }
            return OK;
        }

        self.calculate_response_body_size();

        let Some(headers) = self.response_headers() else {
            return ERR_INVALID_HTTP_RESPONSE;
        };
        let code = headers.response_code();

        // Record the response start time if this response is not informational.
        if code / 100 != 1 {
            assert!(self.non_informational_response_start_time.is_none());
            self.non_informational_response_start_time = self.current_response_start_time;
        }

        // If the body is zero length, the caller may not call ReadResponseBody,
        // which is where extra data is copied to read_buf, so move it here.
        let end = usize::try_from(end_of_header_offset).unwrap_or(0);
        if self.response_body_length == 0 {
            let extra: Vec<u8> = {
                let rb = self.read_buf.borrow();
                let before = rb.span_before_offset();
                before.get(end..).unwrap_or(&[]).to_vec()
            };
            {
                let mut rb = self.read_buf.borrow_mut();
                if !extra.is_empty() {
                    rb.everything_mut()[..extra.len()].copy_from_slice(&extra);
                }
                rb.set_capacity(i32::try_from(extra.len()).unwrap_or(i32::MAX));
            }
            if code / 100 == 1 {
                // After a 1xx response the caller asks for the next headers, so
                // reset the state. A 1xx response is not dropped: it cannot be
                // returned in reply to a CONNECT request, so the caller inspects
                // it and can reject it.
                self.response_header_start_offset = None;
                self.response_body_length = -1;
                // The time of the 103 Early Hints response.
                if code == HttpStatusCode::HTTP_EARLY_HINTS.0
                    && self.first_early_hints_time.is_none()
                {
                    self.first_early_hints_time = self.current_response_start_time;
                }
            } else {
                // Only set keep-alive based on the final set of headers.
                self.response_is_keep_alive = headers.is_keep_alive();
                self.io_state = IoState::Done;
            }
            return OK;
        }

        // Only set keep-alive based on the final set of headers.
        self.response_is_keep_alive = headers.is_keep_alive();

        // Note where the headers stop.
        self.read_buf_unused_offset = end;
        OK
    }

    /// The parsed response headers, if the response is set.
    fn response_headers(&self) -> Option<Arc<HttpResponseHeaders>> {
        self.response
            .as_ref()
            .and_then(|r| r.borrow().headers.clone())
    }

    /// Looks for the end of the headers in `read_buf`. If they are complete,
    /// parses them. Returns the offset after the headers, -1 if they are not
    /// complete, or an error. Same as `FindAndParseResponseHeaders()`.
    fn find_and_parse_response_headers(&mut self, new_bytes: i32) -> i32 {
        assert!(new_bytes > 0);
        assert_eq!(0, self.read_buf_unused_offset);
        let mut end_offset: Option<usize> = None;

        // Look for the start of the status line, if it is not found yet.
        if self.response_header_start_offset.is_none() {
            let start = {
                let rb = self.read_buf.borrow();
                net_http_s1_locate_start_of_status_line(rb.span_before_offset())
            };
            self.response_header_start_offset = start;
        }

        if let Some(start) = self.response_header_start_offset {
            // The end of the headers includes at most the last 3 bytes from the
            // past read. This avoids quadratic work when each read is short.
            let offset = usize::try_from(self.read_buf.borrow().offset()).unwrap_or(0);
            let lower_bound = offset
                .saturating_sub(usize::try_from(new_bytes).unwrap_or(0))
                .saturating_sub(3);
            let search_start = start.max(lower_bound);
            end_offset = {
                let rb = self.read_buf.borrow();
                net_http_s1_locate_end_of_headers(rb.span_before_offset(), search_start)
            };
        } else if self.read_buf.borrow().offset() >= 8 {
            // Enough data to decide that this is an HTTP/0.9 response: 4 bytes
            // of junk and "http".
            end_offset = Some(0);
        }

        let Some(end) = end_offset else {
            return -1;
        };
        let rv = self.parse_response_headers(end);
        if rv < 0 {
            return rv;
        }
        i32::try_from(end).unwrap_or(i32::MAX)
    }

    /// Parses the headers in `read_buf` up to `end_offset` into the response.
    /// Returns OK, or a network error. Same as `ParseResponseHeaders()`.
    fn parse_response_headers(&mut self, end_offset: usize) -> i32 {
        assert_eq!(0, self.read_buf_unused_offset);

        let headers: Arc<HttpResponseHeaders> = if self.response_header_start_offset.is_some() {
            self.received_bytes += end_offset as u64;
            let bytes: Vec<u8> = self
                .read_buf
                .borrow()
                .everything()
                .get(..end_offset)
                .unwrap_or(&[])
                .to_vec();
            match HttpResponseHeaders::try_to_create(self.deps.as_ref(), &bytes) {
                Some(headers) => {
                    self.has_seen_status_line = true;
                    headers
                }
                None => return ERR_INVALID_HTTP_RESPONSE,
            }
        } else {
            // There is no status line: this is HTTP/0.9, or the server does not
            // speak HTTP.
            if self.has_seen_status_line
                || (self.is_for_get_to_http_proxy
                    && self.features.is_enabled(REJECT_HTTP09_FROM_HTTP_PROXY))
            {
                // A server that sent a status line before speaks HTTP/1.x, and
                // HTTP/0.9 is never valid from an HTTP proxy.
                return ERR_INVALID_HTTP_RESPONSE;
            }

            let scheme = self.url.scheme().to_vec();
            if default_port_differs(&self.url, &scheme) {
                // Shoutcast responses over HTTP are allowed on other ports.
                let offset = self.read_buf.borrow().offset();
                let first3: Vec<u8> = if offset >= 3 {
                    self.read_buf.borrow().everything()[..3].to_vec()
                } else {
                    Vec::new()
                };
                if offset < 3 || scheme != b"http" || !first3.eq_ignore_ascii_case(b"icy") {
                    return ERR_INVALID_HTTP_RESPONSE;
                }
            }

            Arc::new(HttpResponseHeaders::new(
                self.deps.as_ref(),
                b"HTTP/0.9 200 OK",
            ))
        };

        // Multiple Content-Length headers with different values, in a response
        // that is not chunked, are a possible response smuggling attack.
        if !headers.is_chunk_encoded()
            && headers_contain_multiple_copies_of_field(&headers, b"Content-Length")
        {
            return ERR_RESPONSE_HEADERS_MULTIPLE_CONTENT_LENGTH;
        }
        // Multiple Content-Disposition or Location headers are also a possible
        // smuggling attack.
        if headers_contain_multiple_copies_of_field(&headers, b"Content-Disposition") {
            return ERR_RESPONSE_HEADERS_MULTIPLE_CONTENT_DISPOSITION;
        }
        if headers_contain_multiple_copies_of_field(&headers, b"Location") {
            return ERR_RESPONSE_HEADERS_MULTIPLE_LOCATION;
        }

        let version = headers.get_http_version();
        if let Some(response) = self.response.as_ref() {
            let mut response = response.borrow_mut();
            response.headers = Some(Arc::clone(&headers));
            if version == HttpVersion::new(0, 9) {
                response.connection_info = HttpConnectionInfo::Http09;
            } else if version == HttpVersion::new(1, 0) {
                response.connection_info = HttpConnectionInfo::Http10;
            } else if version == HttpVersion::new(1, 1) {
                response.connection_info = HttpConnectionInfo::Http11;
            }
        }
        OK
    }

    /// Works out the response body length from the headers. Same as
    /// `CalculateResponseBodySize()`.
    fn calculate_response_body_size(&mut self) {
        // RFC 7230 section 3.3: responses to HEAD, 1xx, 204, 205 and 304 have no
        // body.
        let Some(headers) = self.response_headers() else {
            return;
        };
        let code = headers.response_code();
        if code / 100 == 1 {
            self.response_body_length = 0;
        } else {
            match code {
                // 204 No Content, 205 Reset Content, 304 Not Modified.
                204 | 205 | 304 => {
                    self.response_body_length = 0;
                }
                _ => {}
            }
        }

        if self.method == "HEAD" {
            self.response_body_length = 0;
        }

        if self.response_body_length == -1 {
            // Transfer-Encoding: chunked takes precedence over Content-Length.
            if headers.is_chunk_encoded() {
                self.chunked_decoder = Some(HttpChunkedDecoder::new());
            } else {
                self.response_body_length = match headers.get_content_length() {
                    Some(length) => i64::try_from(length).unwrap_or(-1),
                    // Otherwise the server must close the connection.
                    None => -1,
                };
            }
        }
    }
}

/// Whether `DefaultPortForScheme(scheme)` differs from `EffectiveIntPort()` of
/// `url`. Same test as the C++ `ParseResponseHeaders()`.
fn default_port_differs(url: &GURL, scheme: &[u8]) -> bool {
    let deps = url_parse_s1::Url::default();
    url_s3::url_canon_stdurl::default_port_for_scheme(scheme) != url.effective_int_port(&deps)
}

/// `HttpUtil::HeadersContainMultipleCopiesOfField()`: true if the field occurs
/// more than once with different values.
fn headers_contain_multiple_copies_of_field(headers: &HttpResponseHeaders, field: &[u8]) -> bool {
    let mut it = 0usize;
    let first = headers.enumerate_header(Some(&mut it), field);
    if first.is_none() {
        return false;
    }
    // There is at least one such header. Any later one with a different value
    // makes it true.
    loop {
        let next = headers.enumerate_header(Some(&mut it), field);
        match next {
            None => return false,
            Some(value) => {
                if Some(value) != first {
                    return true;
                }
            }
        }
    }
}

fn net_http_s1_locate_start_of_status_line(buf: &[u8]) -> Option<usize> {
    http_util::http_util::locate_start_of_status_line(buf)
}

fn net_http_s1_locate_end_of_headers(buf: &[u8], start: usize) -> Option<usize> {
    http_util::http_util::locate_end_of_headers(buf, start)
}

#[cfg(test)]
mod test_support;
#[cfg(test)]
mod tests;
