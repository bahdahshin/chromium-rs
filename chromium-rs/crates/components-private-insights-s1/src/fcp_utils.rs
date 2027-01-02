// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Helpers for the federated compute HTTP client, from
//! `components/private_insights/fcp_utils.h` and `.cc`.
//!
//! The FCP library (`third_party/federated_compute`) is not in the source
//! tree, and no crate has its types. This module has the parts of them that
//! these helpers use:
//!
//! - [`FcpMethod`] is `fcp::client::http::HttpRequest::Method`.
//! - [`HeaderList`] is `fcp::client::http::HeaderList`.
//! - [`FcpHttpRequest`] is the part of `fcp::client::http::HttpRequest` that
//!   [`read_request_body`] calls, as a trait.
//! - [`Status`] and [`StatusCode`] are `absl::Status` and `absl::StatusCode`,
//!   with the codes that the helpers produce and the names of the others.

use net_base_s2::net_error_list::{
    Error, ERR_ABORTED, ERR_ADDRESS_UNREACHABLE, ERR_CONNECTION_ABORTED, ERR_CONNECTION_CLOSED,
    ERR_CONNECTION_REFUSED, ERR_CONNECTION_RESET, ERR_CONNECTION_TIMED_OUT,
    ERR_INTERNET_DISCONNECTED, ERR_NAME_NOT_RESOLVED, ERR_NAME_RESOLUTION_FAILED,
    ERR_NETWORK_CHANGED, ERR_TIMED_OUT, ERR_TOO_MANY_REDIRECTS, OK,
};
use net_base_s2::net_errors::error_to_string;
use net_http_s1::http_request_headers::HttpRequestHeaders;
use net_http_s1::http_response_headers::HttpResponseHeaders;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

/// `absl::StatusCode`. Only the names are kept: the helpers never compare the
/// numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StatusCode {
    Ok,
    Cancelled,
    Unknown,
    InvalidArgument,
    DeadlineExceeded,
    NotFound,
    AlreadyExists,
    PermissionDenied,
    ResourceExhausted,
    FailedPrecondition,
    Aborted,
    OutOfRange,
    Unimplemented,
    Internal,
    Unavailable,
    DataLoss,
    Unauthenticated,
}

/// `absl::Status`: a code and a message. The message is empty for `OK`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Status {
    code: StatusCode,
    message: String,
}

impl Status {
    /// `absl::Status(code, message)`.
    pub fn new(code: StatusCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// `absl::OkStatus()`.
    pub fn ok() -> Self {
        Self::new(StatusCode::Ok, "")
    }

    /// `code()`.
    pub fn code(&self) -> StatusCode {
        self.code
    }

    /// `message()`.
    pub fn message(&self) -> &str {
        &self.message
    }
}

/// `fcp::client::http::HttpRequest::Method`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FcpMethod {
    Head,
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

/// `fcp::client::http::HeaderList`: the header lines, in order. A name can
/// appear more than once. The bytes are kept as they are.
pub type HeaderList = Vec<(Vec<u8>, Vec<u8>)>;

/// The part of `fcp::client::http::HttpRequest` that [`read_request_body`]
/// uses.
pub trait FcpHttpRequest {
    /// `HasBody()`.
    fn has_body(&self) -> bool;

    /// `ReadBody(buffer, size)`: reads at most `buffer.len()` bytes and returns
    /// their number. An `OutOfRange` status means that there is no more data.
    fn read_body(&mut self, buffer: &mut [u8]) -> Result<usize, Status>;
}

/// `ProcessedRequestHeaders`.
#[derive(Debug)]
pub struct ProcessedRequestHeaders {
    pub headers: HttpRequestHeaders,
    pub has_explicit_accept_encoding: bool,
    pub upload_content_type: Vec<u8>,
}

impl Default for ProcessedRequestHeaders {
    fn default() -> Self {
        Self {
            headers: HttpRequestHeaders::default(),
            has_explicit_accept_encoding: false,
            upload_content_type: b"application/octet-stream".to_vec(),
        }
    }
}

/// `GetMethodString`: the standard HTTP method string of `method`.
pub fn get_method_string(method: FcpMethod) -> &'static str {
    match method {
        FcpMethod::Head => "HEAD",
        FcpMethod::Get => "GET",
        FcpMethod::Post => "POST",
        FcpMethod::Put => "PUT",
        FcpMethod::Patch => "PATCH",
        FcpMethod::Delete => "DELETE",
    }
}

/// `ConvertNetErrorToFcpStatus`: the status that FCP expects for the net error
/// `net_error`.
pub fn convert_net_error_to_fcp_status(net_error: Error) -> Status {
    if net_error == OK {
        return Status::ok();
    }
    let message = error_to_string(net_error);
    match net_error {
        // Cancellation by the user. ERR_CONNECTION_ABORTED is not one.
        ERR_ABORTED => Status::new(StatusCode::Cancelled, message),
        ERR_TIMED_OUT | ERR_CONNECTION_TIMED_OUT => {
            Status::new(StatusCode::DeadlineExceeded, message)
        }
        // The error may be transient.
        ERR_INTERNET_DISCONNECTED
        | ERR_NETWORK_CHANGED
        | ERR_NAME_NOT_RESOLVED
        | ERR_NAME_RESOLUTION_FAILED
        | ERR_CONNECTION_REFUSED
        | ERR_CONNECTION_RESET
        | ERR_CONNECTION_CLOSED
        | ERR_CONNECTION_ABORTED
        | ERR_ADDRESS_UNREACHABLE => Status::new(StatusCode::Unavailable, message),
        ERR_TOO_MANY_REDIRECTS => Status::new(StatusCode::OutOfRange, message),
        _ => Status::new(StatusCode::Internal, message),
    }
}

/// `ProcessFcpRequestHeaders`: filters out the headers that the net stack
/// computes itself, and finds the explicit Accept-Encoding and the Content-Type.
/// Repeated names are joined with ", ".
pub fn process_fcp_request_headers(headers: &HeaderList) -> ProcessedRequestHeaders {
    let mut result = ProcessedRequestHeaders::default();
    for (name, value) in headers {
        if name.eq_ignore_ascii_case(b"Content-Length")
            || name.eq_ignore_ascii_case(b"Host")
            || name.eq_ignore_ascii_case(b"Transfer-Encoding")
        {
            // These headers are unsafe to pass on, as the net stack computes
            // them itself.
            continue;
        }

        if name.eq_ignore_ascii_case(b"Accept-Encoding") {
            result.has_explicit_accept_encoding = true;
        }

        if name.eq_ignore_ascii_case(b"Content-Type") {
            result.upload_content_type = value.clone();
        }

        // A header list can repeat a name. Join the values, so that the last
        // one does not overwrite the others.
        match result.headers.get_header(name) {
            Some(existing) => {
                let mut joined = existing;
                joined.extend_from_slice(b", ");
                joined.extend_from_slice(value);
                result.headers.set_header(name, &joined);
            }
            None => result.headers.set_header(name, value),
        }
    }
    result
}

/// `ConvertResponseHeadersToFcp`: the header lines of `headers` for FCP, with
/// the headers that FCP decodes itself removed. Without an explicit
/// Accept-Encoding, Content-Encoding and Content-Length are removed too.
pub fn convert_response_headers_to_fcp(
    headers: Option<&HttpResponseHeaders>,
    request_had_explicit_accept_encoding: bool,
) -> HeaderList {
    let mut result = HeaderList::new();
    let Some(headers) = headers else {
        return result;
    };

    let mut iter = 0;
    while let Some((name, value)) = headers.enumerate_header_lines(&mut iter) {
        if name.eq_ignore_ascii_case(b"Transfer-Encoding") {
            // FCP expects Transfer-Encoding to be stripped when the body is
            // decoded.
            continue;
        }

        if !request_had_explicit_accept_encoding
            && (name.eq_ignore_ascii_case(b"Content-Encoding")
                || name.eq_ignore_ascii_case(b"Content-Length"))
        {
            // The body is decompressed when there is no explicit
            // Accept-Encoding, so these headers would not match it.
            continue;
        }

        result.push((name, value));
    }

    result
}

/// `ReadRequestBody`: reads the whole body of `request`. An error of the read
/// is returned as it is. A read that returns zero bytes ends the body, as in
/// C++, where that case is a DCHECK failure.
pub fn read_request_body(request: &mut dyn FcpHttpRequest) -> Result<Vec<u8>, Status> {
    let mut body = Vec::new();
    if !request.has_body() {
        return Ok(body);
    }

    let mut buffer = [0u8; 4096];
    loop {
        match request.read_body(&mut buffer) {
            Err(status) => {
                // OutOfRange means that there is no more data.
                if status.code() == StatusCode::OutOfRange {
                    break;
                }
                // Any other error is returned, as `OnResponseError` needs it.
                return Err(status);
            }
            Ok(read) => {
                debug_assert!(read > 0, "ReadBody should return at least one byte");
                if read == 0 {
                    break;
                }
                let chunk = buffer.get(..read).ok_or_else(|| {
                    Status::new(
                        StatusCode::Internal,
                        "ReadBody returned more bytes than the buffer holds",
                    )
                })?;
                body.extend_from_slice(chunk);
            }
        }
    }

    Ok(body)
}

/// `CountdownLatch`: a latch that blocks the calling thread until `count`
/// calls of [`CountdownLatch::count_down`] have been made. It lets a thread
/// that must be synchronous wait for asynchronous work on another thread.
#[derive(Debug)]
pub struct CountdownLatch {
    count: AtomicUsize,
    /// The event: true once it is signaled, and it stays signaled.
    done: Mutex<bool>,
    done_changed: Condvar,
}

impl CountdownLatch {
    /// `CountdownLatch(count)`. With a count of zero, the latch is already
    /// signaled, so `wait` returns at once.
    pub fn new(count: usize) -> Self {
        let latch = Self {
            count: AtomicUsize::new(count),
            done: Mutex::new(false),
            done_changed: Condvar::new(),
        };
        if count == 0 {
            latch.signal();
        }
        latch
    }

    /// Locks the event flag. A poisoned lock is used as it is: the flag is a
    /// plain bool, which cannot be left half-written.
    fn lock_done(&self) -> MutexGuard<'_, bool> {
        self.done.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn signal(&self) {
        *self.lock_done() = true;
        self.done_changed.notify_all();
    }

    /// `CountDown()`: decrements the count, and signals the event when it
    /// reaches zero.
    pub fn count_down(&self) {
        // C++ decrements an unsigned count, which wraps at zero. An atomic
        // `fetch_sub` wraps the same way.
        let previous = self.count.fetch_sub(1, Ordering::SeqCst);
        if previous.wrapping_sub(1) == 0 {
            self.signal();
        }
    }

    /// `Wait()`: blocks the calling thread until the event is signaled.
    pub fn wait(&self) {
        let mut done = self.lock_done();
        while !*done {
            done = self
                .done_changed
                .wait(done)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chromium_base::time::Time;
    use net_base_s2::net_error_list::ERR_FAILED;
    use net_http_s1::http_response_headers::ResponseHeadersDeps;
    use std::sync::Arc;

    /// The functions of `base` and `net/base` that the header parser calls.
    /// The tests do not read dates or content types, so they return nothing.
    struct TestDeps;

    impl ResponseHeadersDeps for TestDeps {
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
            _sample: net_http_s1::http_status_code::HttpStatusCode,
            _boundary: net_http_s1::http_status_code::HttpStatusCode,
        ) {
        }
    }

    fn parse_headers(text: &str) -> Option<Arc<HttpResponseHeaders>> {
        HttpResponseHeaders::try_to_create(&TestDeps, text.as_bytes())
    }

    fn pair(name: &str, value: &str) -> (Vec<u8>, Vec<u8>) {
        (name.as_bytes().to_vec(), value.as_bytes().to_vec())
    }

    /// A request whose body is given in chunks, as the test requests of the C++
    /// code are.
    struct ChunkedRequest {
        chunks: Vec<Vec<u8>>,
        next_chunk: usize,
    }

    impl FcpHttpRequest for ChunkedRequest {
        fn has_body(&self) -> bool {
            true
        }
        fn read_body(&mut self, buffer: &mut [u8]) -> Result<usize, Status> {
            let Some(chunk) = self.chunks.get(self.next_chunk) else {
                return Err(Status::new(StatusCode::OutOfRange, "End of sequence"));
            };
            self.next_chunk += 1;
            assert!(buffer.len() > chunk.len());
            buffer
                .get_mut(..chunk.len())
                .ok_or_else(|| Status::new(StatusCode::Internal, "buffer too small"))?
                .copy_from_slice(chunk);
            Ok(chunk.len())
        }
    }

    /// A request whose body is read with a fixed error.
    struct FailingRequest {
        error: Status,
    }

    impl FcpHttpRequest for FailingRequest {
        fn has_body(&self) -> bool {
            true
        }
        fn read_body(&mut self, _buffer: &mut [u8]) -> Result<usize, Status> {
            Err(self.error.clone())
        }
    }

    /// A request whose body is read as zero bytes.
    struct ZeroByteRequest;

    impl FcpHttpRequest for ZeroByteRequest {
        fn has_body(&self) -> bool {
            true
        }
        fn read_body(&mut self, _buffer: &mut [u8]) -> Result<usize, Status> {
            Ok(0)
        }
    }

    /// A request with a body that is given at once, as `InMemoryHttpRequest`
    /// gives it.
    struct BodyRequest {
        body: Vec<u8>,
        read: bool,
    }

    impl FcpHttpRequest for BodyRequest {
        fn has_body(&self) -> bool {
            !self.body.is_empty()
        }
        fn read_body(&mut self, buffer: &mut [u8]) -> Result<usize, Status> {
            if self.read {
                return Err(Status::new(StatusCode::OutOfRange, "End of sequence"));
            }
            self.read = true;
            let n = self.body.len().min(buffer.len());
            buffer[..n].copy_from_slice(&self.body[..n]);
            Ok(n)
        }
    }

    #[test]
    fn get_method_mapping() {
        assert_eq!("GET", get_method_string(FcpMethod::Get));
        assert_eq!("POST", get_method_string(FcpMethod::Post));
        assert_eq!("PUT", get_method_string(FcpMethod::Put));
        assert_eq!("DELETE", get_method_string(FcpMethod::Delete));
        assert_eq!("HEAD", get_method_string(FcpMethod::Head));
        assert_eq!("PATCH", get_method_string(FcpMethod::Patch));
    }

    #[test]
    fn convert_net_error_to_fcp_status_error_mapping() {
        assert_eq!(StatusCode::Ok, convert_net_error_to_fcp_status(OK).code());
        assert_eq!(
            StatusCode::Cancelled,
            convert_net_error_to_fcp_status(ERR_ABORTED).code()
        );
        assert_eq!(
            StatusCode::DeadlineExceeded,
            convert_net_error_to_fcp_status(ERR_TIMED_OUT).code()
        );
        assert_eq!(
            StatusCode::DeadlineExceeded,
            convert_net_error_to_fcp_status(ERR_CONNECTION_TIMED_OUT).code()
        );
        for transient in [
            ERR_INTERNET_DISCONNECTED,
            ERR_NETWORK_CHANGED,
            ERR_NAME_NOT_RESOLVED,
            ERR_NAME_RESOLUTION_FAILED,
            ERR_CONNECTION_REFUSED,
            ERR_CONNECTION_RESET,
            ERR_CONNECTION_CLOSED,
            ERR_CONNECTION_ABORTED,
            ERR_ADDRESS_UNREACHABLE,
        ] {
            assert_eq!(
                StatusCode::Unavailable,
                convert_net_error_to_fcp_status(transient).code()
            );
        }
        assert_eq!(
            StatusCode::OutOfRange,
            convert_net_error_to_fcp_status(ERR_TOO_MANY_REDIRECTS).code()
        );
        assert_eq!(
            StatusCode::Internal,
            convert_net_error_to_fcp_status(ERR_FAILED).code()
        );
    }

    #[test]
    fn convert_net_error_keeps_the_net_error_text_as_the_message() {
        let status = convert_net_error_to_fcp_status(ERR_ABORTED);
        assert_eq!(error_to_string(ERR_ABORTED), status.message());
        assert_eq!("", convert_net_error_to_fcp_status(OK).message());
    }

    #[test]
    fn process_request_headers_default_values() {
        let headers = HeaderList::new();
        let result = process_fcp_request_headers(&headers);
        assert!(!result.has_explicit_accept_encoding);
        assert_eq!(
            b"application/octet-stream".as_slice(),
            result.upload_content_type
        );
        assert!(result.headers.get_header_vector().is_empty());
    }

    #[test]
    fn process_request_headers_header_filtering_and_extraction() {
        let headers = vec![
            pair("Host", "example.com"),
            pair("Content-Length", "123"),
            pair("Transfer-Encoding", "chunked"),
            pair("Accept-Encoding", "gzip, deflate"),
            pair("Content-Type", "application/x-protobuf"),
            pair("X-Custom-Header", "custom_value"),
        ];
        let result = process_fcp_request_headers(&headers);
        assert!(result.has_explicit_accept_encoding);
        assert_eq!(
            b"application/x-protobuf".as_slice(),
            result.upload_content_type
        );

        // Unsafe headers are stripped.
        assert!(!result.headers.has_header(b"Host"));
        assert!(!result.headers.has_header(b"Content-Length"));
        assert!(!result.headers.has_header(b"Transfer-Encoding"));

        // Allowed headers are kept.
        assert_eq!(
            Some(b"gzip, deflate".to_vec()),
            result.headers.get_header(b"Accept-Encoding")
        );
        assert_eq!(
            Some(b"application/x-protobuf".to_vec()),
            result.headers.get_header(b"Content-Type")
        );
        assert_eq!(
            Some(b"custom_value".to_vec()),
            result.headers.get_header(b"X-Custom-Header")
        );
    }

    #[test]
    fn process_request_headers_multiple_header_values() {
        let headers = vec![
            pair("X-Multi-Header", "value1"),
            pair("X-Multi-Header-2", "valueA, valueB"),
            pair("X-Multi-Header", "value2"),
        ];
        let result = process_fcp_request_headers(&headers);
        assert_eq!(
            Some(b"value1, value2".to_vec()),
            result.headers.get_header(b"X-Multi-Header")
        );
        assert_eq!(
            Some(b"valueA, valueB".to_vec()),
            result.headers.get_header(b"X-Multi-Header-2")
        );
    }

    #[test]
    fn convert_response_headers_without_explicit_accept_encoding() {
        let headers = parse_headers(
            "HTTP/1.1 200 OK\r\n\
             Content-Type: application/json\r\n\
             Transfer-Encoding: chunked\r\n\
             Content-Length: 100\r\n\
             Content-Encoding: gzip\r\n\
             X-Custom-Header: foo\r\n\r\n",
        )
        .expect("the headers parse");

        // Without an explicit Accept-Encoding, Transfer-Encoding,
        // Content-Length and Content-Encoding are stripped.
        let result = convert_response_headers_to_fcp(Some(&headers), false);
        assert_eq!(
            vec![
                pair("Content-Type", "application/json"),
                pair("X-Custom-Header", "foo"),
            ],
            result
        );
    }

    #[test]
    fn convert_response_headers_with_explicit_accept_encoding() {
        let headers = parse_headers(
            "HTTP/1.1 200 OK\r\n\
             Content-Type: application/json\r\n\
             Transfer-Encoding: chunked\r\n\
             Content-Length: 100\r\n\
             Content-Encoding: gzip\r\n\
             X-Custom-Header: foo\r\n\r\n",
        )
        .expect("the headers parse");

        // With an explicit Accept-Encoding, Content-Length and Content-Encoding
        // are kept. Transfer-Encoding is stripped.
        let result = convert_response_headers_to_fcp(Some(&headers), true);
        assert_eq!(
            vec![
                pair("Content-Type", "application/json"),
                pair("Content-Length", "100"),
                pair("Content-Encoding", "gzip"),
                pair("X-Custom-Header", "foo"),
            ],
            result
        );
    }

    #[test]
    fn convert_response_headers_case_insensitive_matching() {
        let headers = parse_headers(
            "HTTP/1.1 200 OK\r\n\
             content-type: application/json\r\n\
             transfer-encoding: chunked\r\n\
             CONTENT-LENGTH: 100\r\n\
             Content-encoding: gzip\r\n\
             x-custom-header: foo\r\n\r\n",
        )
        .expect("the headers parse");

        // The matching ignores case, so the headers are stripped with any
        // casing.
        let result = convert_response_headers_to_fcp(Some(&headers), false);
        assert_eq!(
            vec![
                pair("content-type", "application/json"),
                pair("x-custom-header", "foo"),
            ],
            result
        );
    }

    #[test]
    fn convert_response_headers_multiple_header_values() {
        let headers = parse_headers(
            "HTTP/1.1 200 OK\r\n\
             X-Multi-Header: value1\r\n\
             X-Multi-Header-2: valueA, valueB\r\n\
             X-Multi-Header: value2\r\n\r\n",
        )
        .expect("the headers parse");

        let result = convert_response_headers_to_fcp(Some(&headers), false);
        assert_eq!(
            vec![
                pair("X-Multi-Header", "value1"),
                pair("X-Multi-Header-2", "valueA, valueB"),
                pair("X-Multi-Header", "value2"),
            ],
            result
        );
    }

    #[test]
    fn convert_response_headers_null_headers() {
        let result = convert_response_headers_to_fcp(None, false);
        assert!(result.is_empty());
    }

    #[test]
    fn read_request_body_empty_body() {
        let mut request = BodyRequest {
            body: Vec::new(),
            read: false,
        };
        let body = read_request_body(&mut request).expect("an empty body reads");
        assert!(body.is_empty());
    }

    #[test]
    fn read_request_body_non_empty_body() {
        let expected_body = b"test payload data".to_vec();
        let mut request = BodyRequest {
            body: expected_body.clone(),
            read: false,
        };
        let body = read_request_body(&mut request).expect("the body reads");
        assert_eq!(expected_body, body);
    }

    #[test]
    fn read_request_body_multiple_chunks() {
        let mut request = ChunkedRequest {
            chunks: vec![
                b"hello ".to_vec(),
                b"world! ".to_vec(),
                b"multi-chunk ".to_vec(),
                b"test".to_vec(),
            ],
            next_chunk: 0,
        };
        let body = read_request_body(&mut request).expect("the body reads");
        assert_eq!(b"hello world! multi-chunk test".to_vec(), body);
    }

    /// In C++ a zero-byte read is a DCHECK failure. Debug builds stop there, as
    /// the DCHECK does. Release builds end the body.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic]
    fn read_request_body_zero_bytes_returned_is_a_dcheck_failure() {
        let _ = read_request_body(&mut ZeroByteRequest);
    }

    #[test]
    #[cfg(not(debug_assertions))]
    fn read_request_body_zero_bytes_returned_ends_the_body() {
        let body = read_request_body(&mut ZeroByteRequest).expect("the body reads");
        assert!(body.is_empty());
    }

    #[test]
    fn read_request_body_error_reading_body() {
        let mut request = FailingRequest {
            error: Status::new(StatusCode::ResourceExhausted, "Custom quota exceeded error"),
        };
        let status = read_request_body(&mut request).expect_err("the read fails");
        assert_eq!(StatusCode::ResourceExhausted, status.code());
        assert_eq!("Custom quota exceeded error", status.message());
    }

    #[test]
    fn count_down_latch_zero_initial_count() {
        let latch = CountdownLatch::new(0);
        // wait returns at once for a count of zero.
        latch.wait();
    }

    #[test]
    fn count_down_latch_single_thread_count_down() {
        let latch = CountdownLatch::new(1);
        latch.count_down();
        latch.wait();
    }

    #[test]
    fn count_down_latch_multi_threaded_count_down() {
        const NUM_TASKS: usize = 5;
        let latch = Arc::new(CountdownLatch::new(NUM_TASKS));
        let (completed_tx, completed_rx) = std::sync::mpsc::channel::<()>();

        // A thread waits on the latch, as the background task of the C++ test.
        let waiter_latch = Arc::clone(&latch);
        let waiter = std::thread::spawn(move || {
            waiter_latch.wait();
            let _ = completed_tx.send(());
        });

        // Count down four times. The waiting thread cannot finish yet.
        for _ in 0..NUM_TASKS - 1 {
            latch.count_down();
        }
        assert!(completed_rx.try_recv().is_err());

        // The fifth and final count down.
        latch.count_down();
        // The waiter finishes, and reports it.
        assert!(completed_rx.recv().is_ok());
        assert!(waiter.join().is_ok());
    }
}
