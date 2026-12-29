// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/http/http_stream_parser_unittest.cc`.

use std::cell::RefCell;
use std::rc::Rc;

use chromium_base::time::{Clock, TestClock, TimeDelta};
use net_base_s2::net_error_list::{ERR_INVALID_ARGUMENT, ERR_IO_PENDING, OK};
use net_base_s4::io_buffer::{GrowableIOBuffer, IOBuffer};
use net_extras_s1::net_log_with_source::NetLogWithSource;
use net_http_9::http_connection_info::HttpConnectionInfo;
use net_http_s1::http_request_headers::HttpRequestHeaders;

use super::test_support::*;
use super::{HttpStreamParser, UploadBody, CHUNK_HEADER_FOOTER_SIZE};

const OUTPUT_SIZE: usize = 1024;
const MAX_PAYLOAD_SIZE: usize = OUTPUT_SIZE - CHUNK_HEADER_FOOTER_SIZE;

/// The socket, tasks and the parser of one test.
struct Harness {
    tasks: Tasks,
    socket: Rc<RefCell<SequencedSocket>>,
    clock: TestClock,
}

impl Harness {
    fn new(reads: Vec<MockRead>, writes: Vec<MockWrite>) -> Harness {
        let tasks = Tasks::default();
        let socket = Rc::new(RefCell::new(SequencedSocket::new(
            reads,
            writes,
            tasks.clone(),
        )));
        Harness {
            tasks,
            socket,
            clock: TestClock::default(),
        }
    }

    /// Runs the posted work until the socket is paused at a pause step.
    fn run_until_paused(&self) {
        self.tasks.run_until_idle();
        assert!(self.socket.borrow().is_paused(), "socket is not paused");
    }

    fn resume(&self) {
        self.socket.borrow_mut().resume();
    }

    fn read_buffer() -> Rc<RefCell<GrowableIOBuffer>> {
        Rc::new(RefCell::new(GrowableIOBuffer::new()))
    }

    /// Same as the C++ `HttpStreamParser` constructor, with the default
    /// feature list, the test header dependencies and a fixed clock.
    fn parser(
        &self,
        is_reused: bool,
        is_for_get_to_http_proxy: bool,
        url: &str,
        method: &str,
        upload: Option<Rc<RefCell<dyn UploadBody>>>,
        read_buffer: Rc<RefCell<GrowableIOBuffer>>,
    ) -> HttpStreamParser {
        let socket: Rc<RefCell<dyn net_socket_s1::stream_socket::StreamSocket>> =
            self.socket.clone();
        HttpStreamParser::new(
            socket,
            is_reused,
            is_for_get_to_http_proxy,
            url_parse_s1::gurl(url),
            method,
            upload,
            read_buffer,
            NetLogWithSource::default(),
            &default_features(),
            Rc::new(TestHeaderDeps),
            Rc::new(self.clock.clone()),
        )
    }

    /// `HttpStreamParser` for a GET with no body.
    fn get_parser(&self, read_buffer: Rc<RefCell<GrowableIOBuffer>>) -> HttpStreamParser {
        self.parser(false, false, "http://localhost", "GET", None, read_buffer)
    }

    /// Sends a request and waits for its result, as `TestCompletionCallback` does.
    fn send(
        &self,
        parser: &mut HttpStreamParser,
        request_line: &str,
        headers: &HttpRequestHeaders,
        response: &Rc<RefCell<net_http_s4::http_response_info::HttpResponseInfo>>,
    ) -> (i32, Completion) {
        let (callback, completion) = Completion::new();
        let result = parser.send_request(
            request_line,
            headers,
            traffic_annotation_for_tests(),
            Rc::clone(response),
            callback,
        );
        (result, completion)
    }
}

fn no_headers() -> HttpRequestHeaders {
    HttpRequestHeaders::new()
}

// The empty payload is how the last chunk is encoded.
#[test]
fn encode_chunk_empty_payload() {
    let mut output = [0u8; OUTPUT_SIZE];
    let payload: &[u8] = b"";
    let expected: &[u8] = b"0\r\n\r\n";
    let written = HttpStreamParser::encode_chunk(payload, &mut output);
    assert_eq!(expected.len(), usize::try_from(written).unwrap_or(0));
    assert_eq!(expected, &output[..expected.len()]);
}

#[test]
fn encode_chunk_short_payload() {
    let mut output = [0u8; OUTPUT_SIZE];
    let payload: &[u8] = b"foo\x00\x11\x22";
    // 11 = payload size + sizeof("6") + CRLF x 2.
    let expected: &[u8] = b"6\r\nfoo\x00\x11\x22\r\n";
    let written = HttpStreamParser::encode_chunk(payload, &mut output);
    assert_eq!(expected.len(), usize::try_from(written).unwrap_or(0));
    assert_eq!(expected, &output[..expected.len()]);
}

#[test]
fn encode_chunk_large_payload() {
    let mut output = [0u8; OUTPUT_SIZE];
    let payload = vec![0xffu8; 1000];
    // 3E8 = 1000 in hex.
    let mut expected = b"3E8\r\n".to_vec();
    expected.extend_from_slice(&payload);
    expected.extend_from_slice(b"\r\n");
    let written = HttpStreamParser::encode_chunk(&payload, &mut output);
    assert_eq!(expected.len(), usize::try_from(written).unwrap_or(0));
    assert_eq!(expected, &output[..expected.len()]);
}

#[test]
fn encode_chunk_full_payload() {
    let mut output = [0u8; OUTPUT_SIZE];
    let payload = vec![0xffu8; MAX_PAYLOAD_SIZE];
    // 3F4 = 1012 in hex.
    let mut expected = b"3F4\r\n".to_vec();
    expected.extend_from_slice(&payload);
    expected.extend_from_slice(b"\r\n");
    let written = HttpStreamParser::encode_chunk(&payload, &mut output);
    assert_eq!(expected.len(), usize::try_from(written).unwrap_or(0));
    assert_eq!(expected, &output[..expected.len()]);
}

#[test]
fn encode_chunk_too_large_payload() {
    let mut output = [0u8; OUTPUT_SIZE];
    // The payload is one byte larger than the output buffer can hold.
    let payload = vec![0xffu8; MAX_PAYLOAD_SIZE + 1];
    let written = HttpStreamParser::encode_chunk(&payload, &mut output);
    assert_eq!(ERR_INVALID_ARGUMENT, written);
}

#[test]
fn should_merge_request_headers_and_body_no_body() {
    // Shouldn't be merged if upload data is non-existent.
    assert!(!HttpStreamParser::should_merge_request_headers_and_body(
        b"some header",
        None
    ));
}

#[test]
fn should_merge_request_headers_and_body_empty_body() {
    let tasks = Tasks::default();
    let body = ScriptedUpload::new(false, true, b"", tasks);
    // Shouldn't be merged if upload data is empty.
    assert!(!HttpStreamParser::should_merge_request_headers_and_body(
        b"some header",
        Some(&body)
    ));
}

#[test]
fn should_merge_request_headers_and_body_chunked_body() {
    let tasks = Tasks::default();
    let mut body = ScriptedUpload::new(true, true, b"", tasks);
    body.append(b"123", true);
    // Shouldn't be merged if upload data carries chunked data.
    assert!(!HttpStreamParser::should_merge_request_headers_and_body(
        b"some header",
        Some(&body)
    ));
}

#[test]
fn should_merge_request_headers_and_body_file_body() {
    // An empty file is not in memory, so the body is never merged.
    let tasks = Tasks::default();
    let body = ScriptedUpload::new(false, false, b"", tasks);
    assert!(!HttpStreamParser::should_merge_request_headers_and_body(
        b"some header",
        Some(&body)
    ));
}

#[test]
fn should_merge_request_headers_and_body_small_body_in_memory() {
    let tasks = Tasks::default();
    let body = ScriptedUpload::new(false, true, b"123", tasks);
    // Yes, should be merged if the in-memory body is small here.
    assert!(HttpStreamParser::should_merge_request_headers_and_body(
        b"some header",
        Some(&body)
    ));
}

#[test]
fn should_merge_request_headers_and_body_large_body_in_memory() {
    let tasks = Tasks::default();
    let payload = vec![b'a'; 10000];
    let body = ScriptedUpload::new(false, true, &payload, tasks);
    // Shouldn't be merged if the in-memory body is large here.
    assert!(!HttpStreamParser::should_merge_request_headers_and_body(
        b"some header",
        Some(&body)
    ));
}

#[test]
fn sent_bytes_no_headers() {
    let writes = vec![MockWrite::data(Mode::Sync, b"GET / HTTP/1.1\r\n\r\n")];
    let total = count_write_byte_size(&writes);
    let h = Harness::new(vec![], writes);
    let read_buffer = Harness::read_buffer();
    let mut parser = h.get_parser(read_buffer);
    let response = new_response();
    let (result, _) = h.send(&mut parser, "GET / HTTP/1.1\r\n", &no_headers(), &response);
    assert_eq!(OK, result);
    assert_eq!(total, parser.sent_bytes());
}

#[test]
fn sent_bytes_with_headers() {
    let writes = vec![MockWrite::data(
        Mode::Sync,
        b"GET / HTTP/1.1\r\nHost: localhost\r\nConnection: Keep-Alive\r\n\r\n",
    )];
    let total = count_write_byte_size(&writes);
    let h = Harness::new(vec![], writes);
    let mut parser = h.get_parser(Harness::read_buffer());
    let response = new_response();
    let mut headers = HttpRequestHeaders::new();
    headers.set_header(b"Host", b"localhost");
    headers.set_header(b"Connection", b"Keep-Alive");
    let (result, _) = h.send(&mut parser, "GET / HTTP/1.1\r\n", &headers, &response);
    assert_eq!(OK, result);
    assert_eq!(total, parser.sent_bytes());
}

#[test]
fn sent_bytes_with_headers_multi_write() {
    let writes = vec![
        MockWrite::data(Mode::Sync, b"GET / HTTP/1.1\r\n"),
        MockWrite::data(Mode::Sync, b"Host: localhost\r\n"),
        MockWrite::data(Mode::Sync, b"Connection: Keep-Alive\r\n\r\n"),
    ];
    let total = count_write_byte_size(&writes);
    let h = Harness::new(vec![], writes);
    let mut parser = h.get_parser(Harness::read_buffer());
    let response = new_response();
    let mut headers = HttpRequestHeaders::new();
    headers.set_header(b"Host", b"localhost");
    headers.set_header(b"Connection", b"Keep-Alive");
    let (result, _) = h.send(&mut parser, "GET / HTTP/1.1\r\n", &headers, &response);
    assert_eq!(OK, result);
    assert_eq!(total, parser.sent_bytes());
}

#[test]
fn sent_bytes_with_error_writing_headers() {
    let writes = vec![
        MockWrite::data(Mode::Sync, b"GET / HTTP/1.1\r\n"),
        MockWrite::data(Mode::Sync, b"Host: localhost\r\n"),
        MockWrite::error(
            Mode::Sync,
            net_base_s2::net_error_list::ERR_CONNECTION_RESET,
        ),
    ];
    let total = count_write_byte_size(&writes);
    let h = Harness::new(vec![], writes);
    let mut parser = h.get_parser(Harness::read_buffer());
    let response = new_response();
    let mut headers = HttpRequestHeaders::new();
    headers.set_header(b"Host", b"localhost");
    headers.set_header(b"Connection", b"Keep-Alive");
    let (result, _) = h.send(&mut parser, "GET / HTTP/1.1\r\n", &headers, &response);
    assert_eq!(net_base_s2::net_error_list::ERR_CONNECTION_RESET, result);
    assert_eq!(total, parser.sent_bytes());
}

#[test]
fn sent_bytes_post() {
    let writes = vec![
        MockWrite::data(Mode::Sync, b"POST / HTTP/1.1\r\n"),
        MockWrite::data(Mode::Sync, b"Content-Length: 12\r\n\r\n"),
        MockWrite::data(Mode::Sync, b"hello world!"),
    ];
    let total = count_write_byte_size(&writes);
    let h = Harness::new(vec![], writes);
    let body = Rc::new(RefCell::new(ScriptedUpload::new(
        false,
        true,
        b"hello world!",
        h.tasks.clone(),
    )));
    let body_dyn: Rc<RefCell<dyn UploadBody>> = body.clone();
    let mut parser = h.parser(
        false,
        false,
        "http://localhost",
        "POST",
        Some(body_dyn),
        Harness::read_buffer(),
    );
    let response = new_response();
    let mut headers = HttpRequestHeaders::new();
    headers.set_header(b"Content-Length", b"12");
    let (result, _) = h.send(&mut parser, "POST / HTTP/1.1\r\n", &headers, &response);
    assert_eq!(OK, result);
    assert_eq!(total, parser.sent_bytes());
    assert_eq!(12, body.borrow().size());
    assert_eq!(12, body.borrow().position);
}

#[test]
fn merged_upload_data_stream_not_read_one_byte_at_a_time() {
    let writes = vec![MockWrite::data(
        Mode::Sync,
        b"POST / HTTP/1.1\r\nContent-Length: 12\r\n\r\nhello world!",
    )];
    let h = Harness::new(vec![], writes);
    let mut body = ScriptedUpload::new(false, true, b"hello world!", h.tasks.clone());
    body.exact_read_len = true;
    let body = Rc::new(RefCell::new(body));
    let body_dyn: Rc<RefCell<dyn UploadBody>> = body.clone();
    let mut parser = h.parser(
        false,
        false,
        "http://localhost",
        "POST",
        Some(body_dyn),
        Harness::read_buffer(),
    );
    let response = new_response();
    let mut headers = HttpRequestHeaders::new();
    headers.set_header(b"Content-Length", b"12");
    let (result, _) = h.send(&mut parser, "POST / HTTP/1.1\r\n", &headers, &response);
    assert_eq!(OK, result);
}

#[test]
fn data_read_error_synchronous() {
    let writes = vec![
        MockWrite::data(Mode::Sync, b"POST / HTTP/1.1\r\n"),
        MockWrite::data(Mode::Sync, b"Content-Length: 12\r\n\r\n"),
    ];
    let total = count_write_byte_size(&writes);
    let h = Harness::new(vec![], writes);
    // The C++ ReadErrorUploadDataStream is chunked.
    let mut upload = ScriptedUpload::new(true, false, b"", h.tasks.clone());
    upload.read_error = Some((Mode::Sync, net_base_s2::net_error_list::ERR_FAILED));
    let upload = Rc::new(RefCell::new(upload));
    let upload_dyn: Rc<RefCell<dyn UploadBody>> = upload.clone();
    let mut parser = h.parser(
        false,
        false,
        "http://localhost",
        "POST",
        Some(upload_dyn),
        Harness::read_buffer(),
    );
    let response = new_response();
    let mut headers = HttpRequestHeaders::new();
    headers.set_header(b"Content-Length", b"12");
    let (result, _) = h.send(&mut parser, "POST / HTTP/1.1\r\n", &headers, &response);
    assert_eq!(net_base_s2::net_error_list::ERR_FAILED, result);
    assert_eq!(0, upload.borrow().position);
    assert_eq!(total, parser.sent_bytes());
}

#[test]
fn data_read_error_asynchronous() {
    let writes = vec![
        MockWrite::data(Mode::Async, b"POST / HTTP/1.1\r\n"),
        MockWrite::data(Mode::Async, b"Content-Length: 12\r\n\r\n"),
    ];
    let total = count_write_byte_size(&writes);
    let h = Harness::new(vec![], writes);
    // The C++ ReadErrorUploadDataStream is chunked.
    let mut upload = ScriptedUpload::new(true, false, b"", h.tasks.clone());
    upload.read_error = Some((Mode::Async, net_base_s2::net_error_list::ERR_FAILED));
    let upload = Rc::new(RefCell::new(upload));
    let upload_dyn: Rc<RefCell<dyn UploadBody>> = upload.clone();
    let mut parser = h.parser(
        false,
        false,
        "http://localhost",
        "POST",
        Some(upload_dyn),
        Harness::read_buffer(),
    );
    let response = new_response();
    let mut headers = HttpRequestHeaders::new();
    headers.set_header(b"Content-Length", b"12");
    let (callback, completion) = Completion::new();
    let result = parser.send_request(
        "POST / HTTP/1.1\r\n",
        &headers,
        traffic_annotation_for_tests(),
        Rc::clone(&response),
        callback,
    );
    assert_eq!(ERR_IO_PENDING, result);
    assert_eq!(
        net_base_s2::net_error_list::ERR_FAILED,
        completion.get_result(&h.tasks, result)
    );
    assert_eq!(total, parser.sent_bytes());
}

/// Upload of chunks that are appended by the test, as `ChunkedUploadDataStream`.
fn chunked_upload(h: &Harness, first: Option<(&[u8], bool)>) -> Rc<RefCell<ScriptedUpload>> {
    let mut upload = ScriptedUpload::new(true, false, b"", h.tasks.clone());
    if let Some((data, last)) = first {
        upload.append(data, last);
    }
    Rc::new(RefCell::new(upload))
}

/// Reads the response status and headers, then the body of `kBodySize` bytes.
fn read_response_and_body(
    h: &Harness,
    parser: &mut HttpStreamParser,
    body_size: usize,
) -> Completion {
    let (callback, completion) = Completion::new();
    let result = parser.read_response_headers(callback);
    assert_eq!(ERR_IO_PENDING, result, "headers are read asynchronously");
    assert_eq!(OK, completion.get_result(&h.tasks, result));

    let (callback, completion) = Completion::new();
    let body = fill_buffer(body_size);
    let result = parser.read_response_body(body, body_size as i32, callback);
    assert_eq!(body_size as i32, completion.get_result(&h.tasks, result));
    completion
}

#[test]
fn async_single_chunk_and_async_socket() {
    let writes = vec![
        MockWrite::data(
            Mode::Async,
            b"GET /one.html HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
        ),
        MockWrite::data(Mode::Async, b"5\r\nChunk\r\n"),
        MockWrite::data(Mode::Async, b"0\r\n\r\n"),
    ];
    let reads = vec![
        MockRead::data(Mode::Async, b"HTTP/1.1 200 OK\r\n"),
        MockRead::data(Mode::Async, b"Content-Length: 8\r\n\r\n"),
        MockRead::data(Mode::Async, b"one.html"),
        MockRead::data(Mode::Sync, b""),
    ];
    let total_writes = count_write_byte_size(&writes);
    let total_reads = count_read_byte_size(&reads);
    let h = Harness::new(reads, writes);
    let upload = chunked_upload(&h, None);
    let upload_dyn: Rc<RefCell<dyn UploadBody>> = upload.clone();
    let mut parser = h.parser(
        false,
        false,
        "http://localhost",
        "GET",
        Some(upload_dyn),
        Harness::read_buffer(),
    );
    let mut request_headers = HttpRequestHeaders::new();
    request_headers.set_header(b"Transfer-Encoding", b"chunked");
    let response = new_response();
    let (callback, completion) = Completion::new();
    let result = parser.send_request(
        "GET /one.html HTTP/1.1\r\n",
        &request_headers,
        traffic_annotation_for_tests(),
        Rc::clone(&response),
        callback,
    );
    assert_eq!(ERR_IO_PENDING, result);
    // Complete the initial request write. The callback is not invoked yet.
    h.tasks.run_until_idle();
    assert!(completion.has_result().is_none());
    // Now append the only chunk and wait for the callback.
    upload.borrow_mut().append(b"Chunk", true);
    assert_eq!(OK, completion.get_result(&h.tasks, result));
    let body = read_response_and_body(&h, &mut parser, 8);
    assert!(body.has_result().is_some());
    assert_eq!(total_writes, parser.sent_bytes());
    assert_eq!(total_reads, parser.received_bytes());
}

#[test]
fn sync_single_chunk_and_async_socket() {
    let writes = vec![
        MockWrite::data(
            Mode::Async,
            b"GET /one.html HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
        ),
        MockWrite::data(Mode::Async, b"5\r\nChunk\r\n"),
        MockWrite::data(Mode::Async, b"0\r\n\r\n"),
    ];
    let reads = vec![
        MockRead::data(Mode::Async, b"HTTP/1.1 200 OK\r\n"),
        MockRead::data(Mode::Async, b"Content-Length: 8\r\n\r\n"),
        MockRead::data(Mode::Async, b"one.html"),
        MockRead::data(Mode::Sync, b""),
    ];
    let total_writes = count_write_byte_size(&writes);
    let total_reads = count_read_byte_size(&reads);
    let h = Harness::new(reads, writes);
    // The only chunk is appended before the request is sent.
    let upload = chunked_upload(&h, Some((b"Chunk", true)));
    let upload_dyn: Rc<RefCell<dyn UploadBody>> = upload.clone();
    let mut parser = h.parser(
        false,
        false,
        "http://localhost",
        "GET",
        Some(upload_dyn),
        Harness::read_buffer(),
    );
    let mut request_headers = HttpRequestHeaders::new();
    request_headers.set_header(b"Transfer-Encoding", b"chunked");
    let response = new_response();
    let (callback, completion) = Completion::new();
    let result = parser.send_request(
        "GET /one.html HTTP/1.1\r\n",
        &request_headers,
        traffic_annotation_for_tests(),
        Rc::clone(&response),
        callback,
    );
    assert_eq!(ERR_IO_PENDING, result);
    assert_eq!(OK, completion.get_result(&h.tasks, result));
    let body = read_response_and_body(&h, &mut parser, 8);
    assert!(body.has_result().is_some());
    assert_eq!(total_writes, parser.sent_bytes());
    assert_eq!(total_reads, parser.received_bytes());
}

#[test]
fn async_chunk_and_async_socket_with_multiple_chunks() {
    let writes = vec![
        MockWrite::data(
            Mode::Async,
            b"GET /one.html HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
        ),
        MockWrite::data(Mode::Async, b"7\r\nChunk 1\r\n"),
        MockWrite::data(Mode::Async, b"8\r\nChunky 2\r\n"),
        MockWrite::data(Mode::Async, b"6\r\nTest 3\r\n"),
        MockWrite::data(Mode::Async, b"0\r\n\r\n"),
    ];
    let reads = vec![
        MockRead::data(Mode::Async, b"HTTP/1.1 200 OK\r\n"),
        MockRead::data(Mode::Async, b"Content-Length: 8\r\n\r\n"),
        MockRead::data(Mode::Async, b"one.html"),
        MockRead::data(Mode::Sync, b""),
    ];
    let total_writes = count_write_byte_size(&writes);
    let total_reads = count_read_byte_size(&reads);
    let h = Harness::new(reads, writes);
    let upload = chunked_upload(&h, Some((b"Chunk 1", false)));
    let upload_dyn: Rc<RefCell<dyn UploadBody>> = upload.clone();
    let mut parser = h.parser(
        false,
        false,
        "http://localhost",
        "GET",
        Some(upload_dyn),
        Harness::read_buffer(),
    );
    let mut request_headers = HttpRequestHeaders::new();
    request_headers.set_header(b"Transfer-Encoding", b"chunked");
    let response = new_response();
    let (callback, completion) = Completion::new();
    let result = parser.send_request(
        "GET /one.html HTTP/1.1\r\n",
        &request_headers,
        traffic_annotation_for_tests(),
        Rc::clone(&response),
        callback,
    );
    assert_eq!(ERR_IO_PENDING, result);
    assert!(completion.has_result().is_none());
    // Sending the request and the first chunk completes.
    h.tasks.run_until_idle();
    assert!(completion.has_result().is_none());
    // Now append another chunk, and then the final one, while the write of the
    // second is still pending.
    upload.borrow_mut().append(b"Chunky 2", false);
    assert!(completion.has_result().is_none());
    upload.borrow_mut().append(b"Test 3", true);
    assert!(completion.has_result().is_none());
    assert_eq!(OK, completion.get_result(&h.tasks, result));
    let body = read_response_and_body(&h, &mut parser, 8);
    assert!(body.has_result().is_some());
    assert_eq!(total_writes, parser.sent_bytes());
    assert_eq!(total_reads, parser.received_bytes());
}

#[test]
fn async_empty_chunked_upload() {
    let writes = vec![
        MockWrite::data(
            Mode::Async,
            b"GET /one.html HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
        ),
        MockWrite::data(Mode::Async, b"0\r\n\r\n"),
    ];
    let reads = vec![
        MockRead::data(Mode::Async, b"HTTP/1.1 200 OK\r\n"),
        MockRead::data(Mode::Async, b"Content-Length: 8\r\n\r\n"),
        MockRead::data(Mode::Async, b"one.html"),
        MockRead::data(Mode::Sync, b""),
    ];
    let total_writes = count_write_byte_size(&writes);
    let total_reads = count_read_byte_size(&reads);
    let h = Harness::new(reads, writes);
    let upload = chunked_upload(&h, None);
    let upload_dyn: Rc<RefCell<dyn UploadBody>> = upload.clone();
    let mut parser = h.parser(
        false,
        false,
        "http://localhost",
        "GET",
        Some(upload_dyn),
        Harness::read_buffer(),
    );
    let mut request_headers = HttpRequestHeaders::new();
    request_headers.set_header(b"Transfer-Encoding", b"chunked");
    let response = new_response();
    let (callback, completion) = Completion::new();
    let result = parser.send_request(
        "GET /one.html HTTP/1.1\r\n",
        &request_headers,
        traffic_annotation_for_tests(),
        Rc::clone(&response),
        callback,
    );
    assert_eq!(ERR_IO_PENDING, result);
    // The request headers are sent, and the empty last chunk comes afterwards.
    h.tasks.run_until_idle();
    assert!(completion.has_result().is_none());
    upload.borrow_mut().append(b"", true);
    assert_eq!(OK, completion.get_result(&h.tasks, result));
    let body = read_response_and_body(&h, &mut parser, 8);
    assert!(body.has_result().is_some());
    assert_eq!(total_writes, parser.sent_bytes());
    assert_eq!(total_reads, parser.received_bytes());
}

#[test]
fn sync_empty_chunked_upload() {
    let writes = vec![
        MockWrite::data(
            Mode::Async,
            b"GET /one.html HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n",
        ),
        MockWrite::data(Mode::Async, b"0\r\n\r\n"),
    ];
    let reads = vec![
        MockRead::data(Mode::Async, b"HTTP/1.1 200 OK\r\n"),
        MockRead::data(Mode::Async, b"Content-Length: 8\r\n\r\n"),
        MockRead::data(Mode::Async, b"one.html"),
        MockRead::data(Mode::Sync, b""),
    ];
    let total_writes = count_write_byte_size(&writes);
    let total_reads = count_read_byte_size(&reads);
    let h = Harness::new(reads, writes);
    // The final empty chunk is appended before the request starts.
    let upload = chunked_upload(&h, Some((b"", true)));
    let upload_dyn: Rc<RefCell<dyn UploadBody>> = upload.clone();
    let mut parser = h.parser(
        false,
        false,
        "http://localhost",
        "GET",
        Some(upload_dyn),
        Harness::read_buffer(),
    );
    let mut request_headers = HttpRequestHeaders::new();
    request_headers.set_header(b"Transfer-Encoding", b"chunked");
    let response = new_response();
    let (callback, completion) = Completion::new();
    let result = parser.send_request(
        "GET /one.html HTTP/1.1\r\n",
        &request_headers,
        traffic_annotation_for_tests(),
        Rc::clone(&response),
        callback,
    );
    assert_eq!(ERR_IO_PENDING, result);
    assert_eq!(OK, completion.get_result(&h.tasks, result));
    let body = read_response_and_body(&h, &mut parser, 8);
    assert!(body.has_result().is_some());
    assert_eq!(total_writes, parser.sent_bytes());
    assert_eq!(total_reads, parser.received_bytes());
}

#[test]
fn truncated_headers() {
    let truncated_status: Vec<MockRead> = vec![
        MockRead::data(Mode::Sync, b"HTTP/1.1 20"),
        MockRead::data(Mode::Sync, b""),
    ];
    let truncated_after_status: Vec<MockRead> = vec![
        MockRead::data(Mode::Sync, b"HTTP/1.1 200 Ok\r\n"),
        MockRead::data(Mode::Sync, b""),
    ];
    let truncated_in_header: Vec<MockRead> = vec![
        MockRead::data(Mode::Sync, b"HTTP/1.1 200 Ok\r\nHead"),
        MockRead::data(Mode::Sync, b""),
    ];
    let truncated_after_header: Vec<MockRead> = vec![
        MockRead::data(Mode::Sync, b"HTTP/1.1 200 Ok\r\nHeader: foo\r\n"),
        MockRead::data(Mode::Sync, b""),
    ];
    let truncated_after_final_newline: Vec<MockRead> = vec![
        MockRead::data(Mode::Sync, b"HTTP/1.1 200 Ok\r\nHeader: foo\r\n\r"),
        MockRead::data(Mode::Sync, b""),
    ];
    let not_truncated: Vec<MockRead> = vec![
        MockRead::data(Mode::Sync, b"HTTP/1.1 200 Ok\r\nHeader: foo\r\n\r\n"),
        MockRead::data(Mode::Sync, b""),
    ];
    let all_reads = [
        truncated_status,
        truncated_after_status,
        truncated_in_header,
        truncated_after_header,
        truncated_after_final_newline,
        not_truncated,
    ];
    let writes = || vec![MockWrite::data(Mode::Sync, b"GET / HTTP/1.1\r\n\r\n")];
    let write_total = count_write_byte_size(&writes());

    for is_https in [false, true] {
        for (i, reads) in all_reads.iter().enumerate() {
            let read_total = count_read_byte_size(reads);
            let h = Harness::new(reads.clone(), writes());
            let url = if is_https {
                "https://localhost"
            } else {
                "http://localhost"
            };
            let mut parser = h.parser(false, false, url, "GET", None, Harness::read_buffer());
            let response = new_response();
            let (result, _) = h.send(&mut parser, "GET / HTTP/1.1\r\n", &no_headers(), &response);
            assert_eq!(OK, result, "case {i}");
            let (callback, completion) = Completion::new();
            let rv = parser.read_response_headers(callback);
            let rv = completion.get_result(&h.tasks, rv);
            assert_eq!(write_total, parser.sent_bytes(), "case {i}");
            let has_headers = response.borrow().headers.is_some();
            if i == all_reads.len() - 1 {
                assert_eq!(OK, rv, "case {i}");
                assert!(has_headers, "case {i}");
                assert_eq!(read_total, parser.received_bytes(), "case {i}");
            } else if !is_https {
                assert_eq!(
                    net_base_s2::net_error_list::ERR_CONNECTION_CLOSED,
                    rv,
                    "case {i}"
                );
                assert!(has_headers, "case {i}");
                assert_eq!(read_total, parser.received_bytes(), "case {i}");
            } else {
                assert_eq!(
                    net_base_s2::net_error_list::ERR_RESPONSE_HEADERS_TRUNCATED,
                    rv,
                    "case {i}"
                );
                assert!(!has_headers, "case {i}");
                assert_eq!(0, parser.received_bytes(), "case {i}");
            }
        }
    }
}

/// Confirms that on a 101 response, the headers are parsed but the data that
/// follows remains in the buffer.
#[test]
fn web_socket_101_response() {
    let reads = vec![MockRead::data(
        Mode::Sync,
        b"HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\r\na fake websocket frame",
    )];
    let writes = vec![MockWrite::data(Mode::Sync, b"GET / HTTP/1.1\r\n\r\n")];
    let total_reads = count_read_byte_size(&reads);
    let total_writes = count_write_byte_size(&writes);
    let h = Harness::new(reads, writes);
    let read_buffer = Harness::read_buffer();
    let mut parser = h.get_parser(Rc::clone(&read_buffer));
    let response = new_response();
    let (result, _) = h.send(&mut parser, "GET / HTTP/1.1\r\n", &no_headers(), &response);
    assert_eq!(OK, result);
    let (callback, completion) = Completion::new();
    let rv = parser.read_response_headers(callback);
    assert_eq!(OK, completion.get_result(&h.tasks, rv));
    let response = response.borrow();
    let headers = response.headers.clone().expect("headers");
    assert_eq!(101, headers.response_code());
    assert!(headers.has_header_value(b"Connection", b"Upgrade"));
    assert!(headers.has_header_value(b"Upgrade", b"websocket"));
    let buffer = read_buffer.borrow();
    assert_eq!(buffer.capacity(), buffer.offset());
    assert_eq!(&b"a fake websocket frame"[..], buffer.everything());
    assert_eq!(total_writes, parser.sent_bytes());
    assert_eq!(
        total_reads - "a fake websocket frame".len() as u64,
        parser.received_bytes()
    );
}

/// The C++ `SimpleGetRunner`: a GET with one scripted response, read in steps.
struct SimpleGetRunner {
    url: String,
    is_for_get_to_http_proxy: bool,
    reads: Vec<MockRead>,
    writes: Vec<MockWrite>,
    read_buffer: Rc<RefCell<GrowableIOBuffer>>,
    response: Rc<RefCell<net_http_s4::http_response_info::HttpResponseInfo>>,
    harness: Option<Harness>,
    parser: Option<HttpStreamParser>,
}

impl SimpleGetRunner {
    fn new() -> Self {
        SimpleGetRunner {
            url: "http://localhost".to_owned(),
            is_for_get_to_http_proxy: false,
            reads: Vec::new(),
            writes: vec![MockWrite::data(Mode::Sync, b"GET / HTTP/1.1\r\n\r\n")],
            read_buffer: Rc::new(RefCell::new(GrowableIOBuffer::new())),
            response: new_response(),
            harness: None,
            parser: None,
        }
    }

    fn set_url(&mut self, url: &str) {
        self.url = url.to_owned();
    }

    fn set_is_for_get_to_http_proxy(&mut self, value: bool) {
        self.is_for_get_to_http_proxy = value;
    }

    /// Data that is already in the read buffer before the request is sent.
    fn add_initial_data(&mut self, data: &[u8]) {
        let mut buffer = self.read_buffer.borrow_mut();
        let offset = buffer.offset();
        buffer.set_capacity(offset + data.len() as i32);
        let start = offset as usize;
        buffer.everything_mut()[start..start + data.len()].copy_from_slice(data);
        buffer.set_offset(offset + data.len() as i32);
    }

    fn add_read(&mut self, data: &[u8]) {
        self.reads.push(MockRead::data(Mode::Sync, data));
    }

    fn add_async_read(&mut self, data: &[u8]) {
        self.reads.push(MockRead::data(Mode::Async, data));
    }

    fn setup_parser_and_send_request(&mut self) {
        // The end of the response is an EOF.
        self.reads.push(MockRead::data(Mode::Sync, b""));
        let harness = Harness::new(self.reads.clone(), self.writes.clone());
        let mut parser = harness.parser(
            false,
            self.is_for_get_to_http_proxy,
            &self.url,
            "GET",
            None,
            Rc::clone(&self.read_buffer),
        );
        let (result, _) = harness.send(
            &mut parser,
            "GET / HTTP/1.1\r\n",
            &no_headers(),
            &self.response,
        );
        assert_eq!(OK, result);
        self.harness = Some(harness);
        self.parser = Some(parser);
    }

    fn parser(&mut self) -> &mut HttpStreamParser {
        self.parser.as_mut().expect("parser is set up")
    }

    fn read_buffer(&self) -> Rc<RefCell<GrowableIOBuffer>> {
        Rc::clone(&self.read_buffer)
    }

    fn read_headers_expecting_error(&mut self, error: i32) {
        let (callback, completion) = Completion::new();
        let rv = self.parser().read_response_headers(callback);
        let tasks = self.harness.as_ref().expect("harness").tasks.clone();
        assert_eq!(error, completion.get_result(&tasks, rv));
    }

    fn read_headers(&mut self) {
        self.read_headers_expecting_error(OK);
    }

    /// Reads the body in steps of `user_buf_len` bytes. `read_lengths` gives
    /// the result of each call, and of each pending call's callback.
    fn read_body(&mut self, user_buf_len: usize, read_lengths: &[i32]) -> Vec<u8> {
        let tasks = self.harness.as_ref().expect("harness").tasks.clone();
        let mut body = Vec::new();
        let mut i = 0;
        loop {
            let (callback, completion) = Completion::new();
            let buffer = fill_buffer(user_buf_len);
            let mut rv = self.parser().read_response_body(
                Rc::clone(&buffer) as Rc<dyn net_base_s4::io_buffer::IOBuffer>,
                user_buf_len as i32,
                callback,
            );
            assert_eq!(read_lengths[i], rv);
            if rv == ERR_IO_PENDING {
                rv = completion.get_result(&tasks, rv);
                i += 1;
                assert_eq!(read_lengths[i], rv);
            }
            if rv > 0 {
                body.extend_from_slice(&IOBuffer::span(&*buffer)[..rv as usize]);
            } else {
                return body;
            }
            i += 1;
        }
    }
}

#[test]
fn http09_port_tests() {
    struct TestCase {
        url: &'static str,
        expected_09_header_error: i32,
        expected_shoutcast_header_error: i32,
    }
    let invalid = net_base_s2::net_error_list::ERR_INVALID_HTTP_RESPONSE;
    let cases = [
        // Default ports work for HTTP/0.9, whether the port is given or not.
        TestCase {
            url: "http://foo.com/",
            expected_09_header_error: OK,
            expected_shoutcast_header_error: OK,
        },
        TestCase {
            url: "http://foo.com:80/",
            expected_09_header_error: OK,
            expected_shoutcast_header_error: OK,
        },
        TestCase {
            url: "https://foo.com/",
            expected_09_header_error: OK,
            expected_shoutcast_header_error: OK,
        },
        TestCase {
            url: "https://foo.com:443/",
            expected_09_header_error: OK,
            expected_shoutcast_header_error: OK,
        },
        // Non-standard ports do not support HTTP/0.9 by default.
        TestCase {
            url: "http://foo.com:8080/",
            expected_09_header_error: invalid,
            expected_shoutcast_header_error: OK,
        },
        TestCase {
            url: "https://foo.com:8080/",
            expected_09_header_error: invalid,
            expected_shoutcast_header_error: invalid,
        },
        TestCase {
            url: "http://foo.com:443/",
            expected_09_header_error: invalid,
            expected_shoutcast_header_error: OK,
        },
        TestCase {
            url: "https://foo.com:80/",
            expected_09_header_error: invalid,
            expected_shoutcast_header_error: invalid,
        },
    ];

    let response = b"hello\r\nworld\r\n";
    for case in &cases {
        let mut runner = SimpleGetRunner::new();
        runner.set_url(case.url);
        runner.add_read(response);
        runner.setup_parser_and_send_request();
        runner.read_headers_expecting_error(case.expected_09_header_error);
        if case.expected_09_header_error != OK {
            continue;
        }
        let headers = runner.response.borrow().headers.clone().expect("headers");
        assert_eq!(b"HTTP/0.9 200 OK", headers.get_status_line().as_slice());
        assert_eq!(0, runner.parser().received_bytes());
        let read_lengths = [response.len() as i32, 0];
        runner.read_body(response.len(), &read_lengths);
        assert_eq!(response.len() as u64, runner.parser().received_bytes());
        assert_eq!(
            HttpConnectionInfo::Http09,
            runner.response.borrow().connection_info
        );
    }

    let shoutcast = b"ICY 200 blah\r\n\r\n";
    for case in &cases {
        let mut runner = SimpleGetRunner::new();
        runner.set_url(case.url);
        runner.add_read(shoutcast);
        runner.setup_parser_and_send_request();
        runner.read_headers_expecting_error(case.expected_shoutcast_header_error);
        if case.expected_shoutcast_header_error != OK {
            continue;
        }
        let headers = runner.response.borrow().headers.clone().expect("headers");
        assert_eq!(b"HTTP/0.9 200 OK", headers.get_status_line().as_slice());
        assert_eq!(0, runner.parser().received_bytes());
        let read_lengths = [shoutcast.len() as i32, 0];
        runner.read_body(shoutcast.len(), &read_lengths);
        assert_eq!(shoutcast.len() as u64, runner.parser().received_bytes());
        assert_eq!(
            HttpConnectionInfo::Http09,
            runner.response.borrow().connection_info
        );
    }
}

/// HTTP/0.9, including Shoutcast, is not allowed for non-tunneled HTTP proxy
/// requests, even when the URL uses the default port.
#[test]
fn http09_disallowed_for_http_proxy() {
    for url in [
        "http://foo.com/",
        "http://foo.com:80/",
        "http://foo.com:8080/",
    ] {
        for response in [
            &b"hello\r\nworld\r\n"[..],
            b"ICY 200 blah\r\n\r\n",
            b"small",
        ] {
            let mut runner = SimpleGetRunner::new();
            runner.set_url(url);
            runner.set_is_for_get_to_http_proxy(true);
            runner.add_read(response);
            runner.setup_parser_and_send_request();
            runner.read_headers_expecting_error(
                net_base_s2::net_error_list::ERR_INVALID_HTTP_RESPONSE,
            );
        }
    }
}

#[test]
fn continue_with_body() {
    let response = b"HTTP/1.1 100 Continue\r\n\r\nhello\r\nworld\r\n";
    let mut runner = SimpleGetRunner::new();
    runner.set_url("http://foo.com/");
    runner.add_read(response);
    runner.setup_parser_and_send_request();
    runner.read_headers_expecting_error(OK);
    let headers = runner.response.borrow().headers.clone().expect("headers");
    assert_eq!(
        b"HTTP/1.1 100 Continue",
        headers.get_status_line().as_slice()
    );
    // Informational responses are skipped, and the next response in the stream
    // is read. This is the behaviour that is simulated here.
    runner.read_headers_expecting_error(net_base_s2::net_error_list::ERR_INVALID_HTTP_RESPONSE);
}

#[test]
fn null_fails() {
    let test_headers: &[u8] = b"HTTP/1.1 200 OK\r\nFoo: Bar\r\nContent-Length: 4\r\n\r\n";
    // Try a null at each position. Every location must give an error. Start at
    // 4 because the response is HTTP/0.9 unless "HTTP" is seen, and end before
    // the last byte, because "\r\n\r" is a valid end of headers.
    for i in 4..test_headers.len() - 1 {
        let mut read_data = test_headers.to_vec();
        read_data.insert(i, 0);
        read_data.extend_from_slice(b"body");
        let mut runner = SimpleGetRunner::new();
        runner.set_url("http://foo.test/");
        runner.add_read(&read_data);
        runner.setup_parser_and_send_request();
        runner.read_headers_expecting_error(net_base_s2::net_error_list::ERR_INVALID_HTTP_RESPONSE);
    }
}

/// Shoutcast is recognised when the response arrives one byte at a time.
#[test]
fn shoutcast_single_byte_reads() {
    let mut runner = SimpleGetRunner::new();
    runner.set_url("http://foo.com:8080/");
    runner.add_read(b"i");
    runner.add_read(b"c");
    runner.add_read(b"Y");
    // HttpStreamParser::Read returns ERR_CONNECTION_CLOSED on small response
    // headers, which the transaction turns into OK.
    runner.add_read(b" Extra stuff");
    runner.setup_parser_and_send_request();
    runner.read_headers_expecting_error(OK);
    let headers = runner.response.borrow().headers.clone().expect("headers");
    assert_eq!(b"HTTP/0.9 200 OK", headers.get_status_line().as_slice());
}

/// Shoutcast is recognised for any string that starts with "ICY", whatever its
/// capitalisation, and without a space after it.
#[test]
fn shoutcast_weird_header() {
    let mut runner = SimpleGetRunner::new();
    runner.set_url("http://foo.com:8080/");
    runner.add_read(b"iCyCreamSundae");
    runner.setup_parser_and_send_request();
    runner.read_headers_expecting_error(OK);
    let headers = runner.response.borrow().headers.clone().expect("headers");
    assert_eq!(b"HTTP/0.9 200 OK", headers.get_status_line().as_slice());
}

/// HTTP/0.9 is not allowed for a truncated header on a non-default port.
#[test]
fn http09_truncated_header_port_test() {
    let mut runner = SimpleGetRunner::new();
    runner.set_url("http://foo.com:8080/");
    runner.add_read(b"HT");
    runner.setup_parser_and_send_request();
    runner.read_headers_expecting_error(net_base_s2::net_error_list::ERR_INVALID_HTTP_RESPONSE);
}

#[test]
fn received_bytes_normal() {
    let headers = "HTTP/1.0 200 OK\r\nContent-Length: 7\r\n\r\n";
    let body = "content";
    let response = format!("{headers}{body}");
    let mut runner = SimpleGetRunner::new();
    runner.add_read(response.as_bytes());
    runner.setup_parser_and_send_request();
    runner.read_headers();
    assert_eq!(headers.len() as u64, runner.parser().received_bytes());
    runner.read_body(body.len(), &[body.len() as i32, 0]);
    assert_eq!(response.len() as u64, runner.parser().received_bytes());
    assert_eq!(
        HttpConnectionInfo::Http10,
        runner.response.borrow().connection_info
    );
}

/// Bytes of the next response are not counted as part of this response.
#[test]
fn received_bytes_excludes_next_response() {
    let headers = "HTTP/1.1 200 OK\r\nContent-Length:  8\r\n\r\n";
    let body = "content8";
    let response = format!("{headers}{body}");
    let next_response = "HTTP/1.1 200 OK\r\n\r\nFOO";
    let data = format!("{response}{next_response}");
    let mut runner = SimpleGetRunner::new();
    runner.add_read(data.as_bytes());
    runner.setup_parser_and_send_request();
    runner.read_headers();
    assert_eq!(39, runner.parser().received_bytes());
    assert_eq!(headers.len() as u64, runner.parser().received_bytes());
    runner.read_body(body.len(), &[body.len() as i32, 0]);
    assert_eq!(response.len() as u64, runner.parser().received_bytes());
    assert_eq!(0, runner.read_buffer().borrow().offset());
    assert_eq!(
        HttpConnectionInfo::Http11,
        runner.response.borrow().connection_info
    );
}

/// The received bytes are right when the last read holds more than the user
/// asked for.
#[test]
fn received_bytes_multi_read_excludes_next_response() {
    let headers = "HTTP/1.1 200 OK\r\nContent-Length: 36\r\n\r\n";
    let user_buf_len = 32usize;
    let body_start = "#".repeat(user_buf_len);
    let response_start = format!("{headers}{body_start}");
    let body_end = "abcd";
    let next_response = "HTTP/1.1 200 OK\r\n\r\nFOO";
    let response_end = format!("{body_end}{next_response}");
    let mut runner = SimpleGetRunner::new();
    runner.add_read(response_start.as_bytes());
    runner.add_read(response_end.as_bytes());
    runner.setup_parser_and_send_request();
    runner.read_headers();
    assert_eq!(headers.len() as u64, runner.parser().received_bytes());
    runner.read_body(
        user_buf_len,
        &[user_buf_len as i32, body_end.len() as i32, 0],
    );
    assert_eq!(
        (response_start.len() + body_end.len()) as u64,
        runner.parser().received_bytes()
    );
    assert_eq!(0, runner.read_buffer().borrow().offset());
    assert!(!runner.parser().can_reuse_connection());
}

#[test]
fn received_bytes_multi_read_excludes_extra_data() {
    let headers = "HTTP/1.1 200 OK\r\nContent-Length: 36\r\n\r\n";
    let user_buf_len = 32usize;
    let body_start = "#".repeat(user_buf_len);
    let body_end = "abcd";
    let body = format!("{body_start}{body_end}");
    let extra_data = "HTTP/1.1 200 OK\r\n\r\nFOO";
    let read_data = format!("{body}{extra_data}");
    let mut runner = SimpleGetRunner::new();
    runner.add_read(headers.as_bytes());
    runner.add_read(read_data.as_bytes());
    runner.setup_parser_and_send_request();
    runner.read_headers();
    assert_eq!(headers.len() as u64, runner.parser().received_bytes());
    runner.read_body(
        user_buf_len,
        &[user_buf_len as i32, body_end.len() as i32, 0],
    );
    assert_eq!(
        (headers.len() + body.len()) as u64,
        runner.parser().received_bytes()
    );
    assert_eq!(0, runner.read_buffer().borrow().offset());
    assert!(!runner.parser().can_reuse_connection());
}

#[test]
fn received_bytes_async_multi_read_excludes_extra_data() {
    let headers = "HTTP/1.1 200 OK\r\nContent-Length: 36\r\n\r\n";
    let user_buf_len = 32usize;
    let body_start = "#".repeat(user_buf_len);
    let body_end = "abcd";
    let body = format!("{body_start}{body_end}");
    let extra_data = "HTTP/1.1 200 OK\r\n\r\nFOO";
    let read_data = format!("{body_end}{extra_data}");
    let mut runner = SimpleGetRunner::new();
    runner.add_read(headers.as_bytes());
    runner.add_read(body_start.as_bytes());
    runner.add_async_read(read_data.as_bytes());
    runner.setup_parser_and_send_request();
    runner.read_headers();
    assert_eq!(headers.len() as u64, runner.parser().received_bytes());
    runner.read_body(
        user_buf_len,
        &[
            user_buf_len as i32,
            ERR_IO_PENDING,
            body_end.len() as i32,
            0,
        ],
    );
    assert_eq!(
        (headers.len() + body.len()) as u64,
        runner.parser().received_bytes()
    );
    assert_eq!(0, runner.read_buffer().borrow().offset());
    assert!(!runner.parser().can_reuse_connection());
}

#[test]
fn received_bytes_excludes_extra_data_large_buffer() {
    let headers = "HTTP/1.1 200 OK\r\nContent-Length: 36\r\n\r\n";
    let body = "#".repeat(36);
    let extra_data = "!".repeat(14);
    let response = format!("{headers}{body}{extra_data}");
    let mut runner = SimpleGetRunner::new();
    runner.add_read(response.as_bytes());
    runner.setup_parser_and_send_request();
    runner.read_headers();
    assert_eq!(headers.len() as u64, runner.parser().received_bytes());
    runner.read_body(response.len(), &[body.len() as i32, 0]);
    assert_eq!(
        (headers.len() + body.len()) as u64,
        runner.parser().received_bytes()
    );
    assert_eq!(0, runner.read_buffer().borrow().offset());
    assert!(!runner.parser().can_reuse_connection());
}

#[test]
fn received_bytes_excludes_extra_data_small_buffer() {
    let headers = "HTTP/1.1 200 OK\r\nContent-Length: 36\r\n\r\n";
    let body = "#".repeat(36);
    let extra_data = "!".repeat(14);
    let response = format!("{headers}{body}{extra_data}");
    let mut runner = SimpleGetRunner::new();
    runner.add_read(response.as_bytes());
    runner.setup_parser_and_send_request();
    runner.read_headers();
    assert_eq!(headers.len() as u64, runner.parser().received_bytes());
    runner.read_body(10, &[10, 10, 10, 6, 0]);
    assert_eq!(
        (headers.len() + body.len()) as u64,
        runner.parser().received_bytes()
    );
    assert_eq!(0, runner.read_buffer().borrow().offset());
    assert!(!runner.parser().can_reuse_connection());
}

#[test]
fn received_bytes_from_read_buf_excludes_next_response() {
    let headers = "HTTP/1.1 200 OK\r\nContent-Length: 7\r\n\r\n";
    let body = "content";
    let response = format!("{headers}{body}");
    let next_response = "HTTP/1.1 200 OK\r\n\r\nFOO";
    let data = format!("{response}{next_response}");
    let mut runner = SimpleGetRunner::new();
    runner.add_initial_data(data.as_bytes());
    runner.setup_parser_and_send_request();
    runner.read_headers();
    assert_eq!(headers.len() as u64, runner.parser().received_bytes());
    runner.read_body(body.len(), &[body.len() as i32, 0]);
    assert_eq!(response.len() as u64, runner.parser().received_bytes());
    assert_eq!(0, runner.read_buffer().borrow().offset());
    assert!(!runner.parser().can_reuse_connection());
}

#[test]
fn received_bytes_use_read_buf() {
    let buffer = "HTTP/1.1 200 OK\r\n";
    let remaining_headers = "Content-Length: 7\r\n\r\n";
    let headers_size = buffer.len() + remaining_headers.len();
    let body = "content";
    let response = format!("{remaining_headers}{body}");
    let mut runner = SimpleGetRunner::new();
    runner.add_initial_data(buffer.as_bytes());
    runner.add_read(response.as_bytes());
    runner.setup_parser_and_send_request();
    runner.read_headers();
    assert_eq!(headers_size as u64, runner.parser().received_bytes());
    runner.read_body(body.len(), &[body.len() as i32, 0]);
    assert_eq!(
        (headers_size + body.len()) as u64,
        runner.parser().received_bytes()
    );
    assert_eq!(0, runner.read_buffer().borrow().offset());
}

#[test]
fn received_bytes_chunked_transfer_excludes_next_response() {
    let response = "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n\
                    7\r\nChunk 1\r\n8\r\nChunky 2\r\n6\r\nTest 3\r\n0\r\n\r\n";
    let next_response = "foo bar\r\n";
    let data = format!("{response}{next_response}");
    let mut runner = SimpleGetRunner::new();
    runner.add_initial_data(data.as_bytes());
    runner.setup_parser_and_send_request();
    runner.read_headers();
    runner.read_body(7, &[4, 3, 6, 2, 6, 0]);
    assert_eq!(response.len() as u64, runner.parser().received_bytes());
    assert_eq!(
        next_response.len() as i32,
        runner.read_buffer().borrow().offset()
    );
}

#[test]
fn received_bytes_multiple_reads() {
    let headers = "HTTP/1.1 200 OK\r\nContent-Length: 33\r\n\r\n";
    let body = "foo bar baz\r\nsputnik mir babushka";
    let response = format!("{headers}{body}");
    let mut runner = SimpleGetRunner::new();
    for block in response.as_bytes().chunks(4) {
        runner.add_read(block);
    }
    runner.setup_parser_and_send_request();
    runner.read_headers();
    assert_eq!(headers.len() as u64, runner.parser().received_bytes());
    runner.read_body(5, &[1, 4, 4, 4, 4, 4, 4, 4, 4, 0]);
    assert_eq!(response.len() as u64, runner.parser().received_bytes());
}

fn one_second() -> TimeDelta {
    TimeDelta::from_secs_f64(1.0)
}

#[test]
fn non_informational_response_start() {
    let response_headers1 = "HTTP/1.1 200 OK\r\n";
    let response_headers2 = "Content-Length: 7\r\n\r\n";
    let response_body = "content";
    let response_headers_size = (response_headers1.len() + response_headers2.len()) as u64;
    let response_size = response_headers_size + response_body.len() as u64;
    let writes = vec![MockWrite::data(Mode::Sync, b"GET / HTTP/1.1\r\n\r\n")];
    let reads = vec![
        MockRead::data(Mode::Async, response_headers1.as_bytes()),
        MockRead::pause(),
        MockRead::data(Mode::Async, response_headers2.as_bytes()),
        MockRead::data(Mode::Async, response_body.as_bytes()),
    ];
    let h = Harness::new(reads, writes);
    let mut parser = h.get_parser(Harness::read_buffer());
    let response = new_response();
    let (callback, completion) = Completion::new();
    let rv = parser.send_request(
        "GET / HTTP/1.1\r\n",
        &HttpRequestHeaders::new(),
        traffic_annotation_for_tests(),
        Rc::clone(&response),
        callback,
    );
    assert_eq!(OK, rv);
    let (callback, completion_headers) = Completion::new();
    let rv = parser.read_response_headers(callback);
    assert_eq!(ERR_IO_PENDING, rv);
    drop(completion);

    h.clock.advance(one_second());
    let first_response_start_time = h.clock.now_ticks();
    h.run_until_paused();
    h.clock.advance(one_second());
    h.resume();
    assert_eq!(OK, completion_headers.get_result(&h.tasks, rv));

    assert_eq!(
        200,
        response
            .borrow()
            .headers
            .as_ref()
            .expect("headers")
            .response_code()
    );
    assert_eq!(response_headers_size, parser.received_bytes());
    assert_eq!(
        Some(first_response_start_time),
        parser.first_response_start_time()
    );
    assert_eq!(
        Some(first_response_start_time),
        parser.non_informational_response_start_time()
    );

    let (callback, completion_body) = Completion::new();
    let body = fill_buffer(response_body.len());
    let rv = parser.read_response_body(
        Rc::clone(&body) as Rc<dyn IOBuffer>,
        response_body.len() as i32,
        callback,
    );
    assert_eq!(
        response_body.len() as i32,
        completion_body.get_result(&h.tasks, rv)
    );
    assert_eq!(response_size, parser.received_bytes());
}

#[test]
fn non_informational_response_start_without_body() {
    let response_headers1 = "HTTP/1.1 200 OK\r\n";
    let response_headers2 = "Content-Length: 0\r\n\r\n";
    let response_size = (response_headers1.len() + response_headers2.len()) as u64;
    let writes = vec![MockWrite::data(Mode::Sync, b"GET / HTTP/1.1\r\n\r\n")];
    let reads = vec![
        MockRead::data(Mode::Async, response_headers1.as_bytes()),
        MockRead::pause(),
        MockRead::data(Mode::Async, response_headers2.as_bytes()),
    ];
    let h = Harness::new(reads, writes);
    let mut parser = h.get_parser(Harness::read_buffer());
    let response = new_response();
    let (callback, completion) = Completion::new();
    let rv = parser.send_request(
        "GET / HTTP/1.1\r\n",
        &HttpRequestHeaders::new(),
        traffic_annotation_for_tests(),
        Rc::clone(&response),
        callback,
    );
    assert_eq!(OK, rv);
    let (callback, completion_headers) = Completion::new();
    let rv = parser.read_response_headers(callback);
    assert_eq!(ERR_IO_PENDING, rv);
    drop(completion);

    h.clock.advance(one_second());
    let first_response_start_time = h.clock.now_ticks();
    h.run_until_paused();
    h.clock.advance(one_second());
    h.resume();
    assert_eq!(OK, completion_headers.get_result(&h.tasks, rv));

    assert_eq!(
        200,
        response
            .borrow()
            .headers
            .as_ref()
            .expect("headers")
            .response_code()
    );
    assert_eq!(response_size, parser.received_bytes());
    assert_eq!(
        Some(first_response_start_time),
        parser.first_response_start_time()
    );
    assert_eq!(
        Some(first_response_start_time),
        parser.non_informational_response_start_time()
    );

    let (callback, completion_body) = Completion::new();
    let body = fill_buffer(10);
    let rv = parser.read_response_body(Rc::clone(&body) as Rc<dyn IOBuffer>, 10, callback);
    assert_eq!(OK, completion_body.get_result(&h.tasks, rv));
}

/// The 100 Continue header is counted in the received bytes, and the start
/// times are kept apart for the informational and the final response.
#[test]
fn received_bytes_includes_continue_header() {
    let status100_headers1 = "HTTP/1.1 100 ";
    let status100_headers2 = "Continue\r\n\r\n";
    let status100_size = (status100_headers1.len() + status100_headers2.len()) as u64;
    let response_headers1 = "HTTP/1.1 200 OK\r\n";
    let response_headers2 = "Content-Length: 7\r\n\r\n";
    let response_headers_size = (response_headers1.len() + response_headers2.len()) as u64;
    let response_body = "content";
    let response_size = status100_size + response_headers_size + response_body.len() as u64;
    let writes = vec![MockWrite::data(Mode::Sync, b"GET / HTTP/1.1\r\n\r\n")];
    let reads = vec![
        MockRead::data(Mode::Async, status100_headers1.as_bytes()),
        MockRead::pause(),
        MockRead::data(Mode::Async, status100_headers2.as_bytes()),
        MockRead::pause(),
        MockRead::data(Mode::Async, response_headers1.as_bytes()),
        MockRead::pause(),
        MockRead::data(Mode::Async, response_headers2.as_bytes()),
        MockRead::data(Mode::Async, response_body.as_bytes()),
    ];
    let h = Harness::new(reads, writes);
    let mut parser = h.get_parser(Harness::read_buffer());
    let response = new_response();
    let (callback, _) = Completion::new();
    let rv = parser.send_request(
        "GET / HTTP/1.1\r\n",
        &HttpRequestHeaders::new(),
        traffic_annotation_for_tests(),
        Rc::clone(&response),
        callback,
    );
    assert_eq!(OK, rv);

    let (callback, completion) = Completion::new();
    let rv = parser.read_response_headers(callback);
    assert_eq!(ERR_IO_PENDING, rv);
    let first_response_start_time = h.clock.now_ticks();
    h.run_until_paused();
    h.clock.advance(one_second());
    h.resume();
    assert_eq!(OK, completion.get_result(&h.tasks, rv));
    assert_eq!(
        100,
        response
            .borrow()
            .headers
            .as_ref()
            .expect("headers")
            .response_code()
    );
    assert_eq!(status100_size, parser.received_bytes());

    let (callback, completion) = Completion::new();
    let rv = parser.read_response_headers(callback);
    assert_eq!(ERR_IO_PENDING, rv);
    h.run_until_paused();
    h.clock.advance(one_second());
    let non_informational_response_start_time = h.clock.now_ticks();
    h.resume();
    h.run_until_paused();
    h.clock.advance(one_second());
    h.resume();
    assert_eq!(OK, completion.get_result(&h.tasks, rv));
    h.clock.advance(one_second());

    assert_eq!(
        200,
        response
            .borrow()
            .headers
            .as_ref()
            .expect("headers")
            .response_code()
    );
    assert_eq!(
        status100_size + response_headers_size,
        parser.received_bytes()
    );
    assert_eq!(
        Some(first_response_start_time),
        parser.first_response_start_time()
    );
    assert_eq!(
        Some(non_informational_response_start_time),
        parser.non_informational_response_start_time()
    );
    assert!(first_response_start_time < non_informational_response_start_time);

    let (callback, completion_body) = Completion::new();
    let body = fill_buffer(response_body.len());
    let rv = parser.read_response_body(
        Rc::clone(&body) as Rc<dyn IOBuffer>,
        response_body.len() as i32,
        callback,
    );
    assert_eq!(
        response_body.len() as i32,
        completion_body.get_result(&h.tasks, rv)
    );
    assert_eq!(response_size, parser.received_bytes());
}

#[test]
fn early_hints() {
    let status103_headers1 = "HTTP/1.1 103 Early Hints\r\n";
    let status103_headers2 = "Link: </style.css>; rel=preload; as=style\r\n";
    let status103_headers3 = "Link: </script.js>; rel=preload; as=script\r\n\r\n";
    let status103_size =
        (status103_headers1.len() + status103_headers2.len() + status103_headers3.len()) as u64;
    let response_headers1 = "HTTP/1.1 200 OK\r\n";
    let response_headers2 = "Content-Length: 7\r\n\r\n";
    let response_headers_size = (response_headers1.len() + response_headers2.len()) as u64;
    let response_body = "content";
    let response_size = status103_size + response_headers_size + response_body.len() as u64;
    let writes = vec![MockWrite::data(Mode::Sync, b"GET / HTTP/1.1\r\n\r\n")];
    let reads = vec![
        MockRead::data(Mode::Async, status103_headers1.as_bytes()),
        MockRead::pause(),
        MockRead::data(Mode::Async, status103_headers2.as_bytes()),
        MockRead::pause(),
        MockRead::data(Mode::Async, status103_headers3.as_bytes()),
        MockRead::pause(),
        MockRead::data(Mode::Async, response_headers1.as_bytes()),
        MockRead::pause(),
        MockRead::data(Mode::Async, response_headers2.as_bytes()),
        MockRead::data(Mode::Async, response_body.as_bytes()),
    ];
    let h = Harness::new(reads, writes);
    let mut parser = h.get_parser(Harness::read_buffer());
    let response = new_response();
    let (callback, _) = Completion::new();
    let rv = parser.send_request(
        "GET / HTTP/1.1\r\n",
        &HttpRequestHeaders::new(),
        traffic_annotation_for_tests(),
        Rc::clone(&response),
        callback,
    );
    assert_eq!(OK, rv);

    let (callback, completion) = Completion::new();
    let rv = parser.read_response_headers(callback);
    assert_eq!(ERR_IO_PENDING, rv);
    let first_response_start_time = h.clock.now_ticks();
    h.run_until_paused();
    h.clock.advance(one_second());
    h.resume();
    h.run_until_paused();
    h.clock.advance(one_second());
    h.resume();
    assert_eq!(OK, completion.get_result(&h.tasks, rv));
    assert_eq!(
        103,
        response
            .borrow()
            .headers
            .as_ref()
            .expect("headers")
            .response_code()
    );
    assert_eq!(status103_size, parser.received_bytes());

    let (callback, completion) = Completion::new();
    let rv = parser.read_response_headers(callback);
    assert_eq!(ERR_IO_PENDING, rv);
    h.run_until_paused();
    h.clock.advance(one_second());
    let non_informational_response_start_time = h.clock.now_ticks();
    h.resume();
    h.run_until_paused();
    h.clock.advance(one_second());
    h.resume();
    assert_eq!(OK, completion.get_result(&h.tasks, rv));
    h.clock.advance(one_second());

    assert_eq!(
        200,
        response
            .borrow()
            .headers
            .as_ref()
            .expect("headers")
            .response_code()
    );
    assert_eq!(
        status103_size + response_headers_size,
        parser.received_bytes()
    );
    assert_eq!(
        Some(first_response_start_time),
        parser.first_response_start_time()
    );
    assert_eq!(
        Some(first_response_start_time),
        parser.first_early_hints_time()
    );
    assert_eq!(
        Some(non_informational_response_start_time),
        parser.non_informational_response_start_time()
    );
    assert!(first_response_start_time < non_informational_response_start_time);

    let (callback, completion_body) = Completion::new();
    let body = fill_buffer(response_body.len());
    let rv = parser.read_response_body(
        Rc::clone(&body) as Rc<dyn IOBuffer>,
        response_body.len() as i32,
        callback,
    );
    assert_eq!(
        response_body.len() as i32,
        completion_body.get_result(&h.tasks, rv)
    );
    assert_eq!(response_size, parser.received_bytes());
}

#[test]
fn mixed_response_headers() {
    let status100_headers = "HTTP/1.1 100 ";
    let mixed_headers = "Continue\r\n\r\nHTTP/1.1 200 OK\r\n";
    let response_headers = "Content-Length: 7\r\n\r\n";
    let status100_size = (status100_headers.len() + "Continue\r\n\r\n".len()) as u64;
    let response_headers_size = (response_headers.len() + "HTTP/1.1 200 OK\r\n".len()) as u64;
    let response_body = "content";
    let response_size = status100_size + response_headers_size + response_body.len() as u64;
    let writes = vec![MockWrite::data(Mode::Sync, b"GET / HTTP/1.1\r\n\r\n")];
    let reads = vec![
        MockRead::data(Mode::Async, status100_headers.as_bytes()),
        MockRead::pause(),
        MockRead::data(Mode::Async, mixed_headers.as_bytes()),
        MockRead::pause(),
        MockRead::data(Mode::Async, response_headers.as_bytes()),
        MockRead::data(Mode::Async, response_body.as_bytes()),
    ];
    let h = Harness::new(reads, writes);
    let mut parser = h.get_parser(Harness::read_buffer());
    let response = new_response();
    let (callback, _) = Completion::new();
    let rv = parser.send_request(
        "GET / HTTP/1.1\r\n",
        &HttpRequestHeaders::new(),
        traffic_annotation_for_tests(),
        Rc::clone(&response),
        callback,
    );
    assert_eq!(OK, rv);

    let (callback, completion) = Completion::new();
    let rv = parser.read_response_headers(callback);
    assert_eq!(ERR_IO_PENDING, rv);
    let first_response_start_time = h.clock.now_ticks();
    h.run_until_paused();
    h.clock.advance(one_second());
    h.resume();
    assert_eq!(OK, completion.get_result(&h.tasks, rv));
    assert_eq!(
        100,
        response
            .borrow()
            .headers
            .as_ref()
            .expect("headers")
            .response_code()
    );
    assert_eq!(status100_size, parser.received_bytes());

    let (callback, completion) = Completion::new();
    let rv = parser.read_response_headers(callback);
    assert_eq!(ERR_IO_PENDING, rv);
    let non_informational_response_start_time = h.clock.now_ticks();
    h.run_until_paused();
    h.clock.advance(one_second());
    h.resume();
    assert_eq!(OK, completion.get_result(&h.tasks, rv));

    assert_eq!(
        200,
        response
            .borrow()
            .headers
            .as_ref()
            .expect("headers")
            .response_code()
    );
    assert_eq!(
        status100_size + response_headers_size,
        parser.received_bytes()
    );
    assert_eq!(
        Some(first_response_start_time),
        parser.first_response_start_time()
    );
    assert_eq!(
        Some(non_informational_response_start_time),
        parser.non_informational_response_start_time()
    );
    assert!(first_response_start_time < non_informational_response_start_time);

    let (callback, completion_body) = Completion::new();
    let body = fill_buffer(response_body.len());
    let rv = parser.read_response_body(
        Rc::clone(&body) as Rc<dyn IOBuffer>,
        response_body.len() as i32,
        callback,
    );
    assert_eq!(
        response_body.len() as i32,
        completion_body.get_result(&h.tasks, rv)
    );
    assert_eq!(response_size, parser.received_bytes());
}

/// The parser must not depend on the upload or the request objects after the
/// response headers are read. Here the upload handle held by the test is
/// dropped, and the parser still reads the body.
#[test]
fn read_after_unowned_objects_destroyed() {
    let writes = vec![MockWrite::data(
        Mode::Sync,
        b"GET /foo.html HTTP/1.1\r\nContent-Length: 3\r\n\r\n123",
    )];
    let reads = vec![
        MockRead::data(Mode::Sync, b"HTTP/1.1 200 OK\r\n"),
        MockRead::data(Mode::Sync, b"Content-Length: 1\r\n"),
        MockRead::data(Mode::Sync, b"Connection: Keep-Alive\r\n\r\n"),
        MockRead::data(Mode::Sync, b"1"),
        MockRead::data(Mode::Sync, b""),
    ];
    let total_writes = count_write_byte_size(&writes);
    let total_reads = count_read_byte_size(&reads);
    let h = Harness::new(reads, writes);
    let upload = Rc::new(RefCell::new(ScriptedUpload::new(
        false,
        true,
        b"123",
        h.tasks.clone(),
    )));
    let upload_dyn: Rc<RefCell<dyn UploadBody>> = upload.clone();
    let mut parser = h.parser(
        false,
        false,
        "http://somewhere/foo.html",
        "POST",
        Some(upload_dyn),
        Harness::read_buffer(),
    );
    let mut headers = HttpRequestHeaders::new();
    headers.set_header(b"Content-Length", b"3");
    let response = new_response();
    let (result, _) = h.send(
        &mut parser,
        "GET /foo.html HTTP/1.1\r\n",
        &headers,
        &response,
    );
    assert_eq!(OK, result);
    let (callback, completion) = Completion::new();
    let rv = parser.read_response_headers(callback);
    assert_eq!(OK, completion.get_result(&h.tasks, rv));
    drop(upload);
    drop(headers);
    let (callback, completion_body) = Completion::new();
    let body = fill_buffer(1);
    let rv = parser.read_response_body(Rc::clone(&body) as Rc<dyn IOBuffer>, 1, callback);
    assert_eq!(1, completion_body.get_result(&h.tasks, rv));
    assert_eq!(total_writes, parser.sent_bytes());
    assert_eq!(total_reads, parser.received_bytes());
}

#[test]
fn receive_one_byte_at_a_time() {
    let response_headers = "HTTP/1.0 200 OK\r\nFoo: Bar\r\n\r\n";
    let response_body = "hi";
    let mut runner = SimpleGetRunner::new();
    for byte in response_headers.as_bytes().chunks(1) {
        runner.add_read(byte);
    }
    for byte in response_body.as_bytes().chunks(1) {
        runner.add_read(byte);
    }
    runner.add_read(b"");
    runner.setup_parser_and_send_request();
    runner.read_headers();
    let headers = runner.response.borrow().headers.clone().expect("headers");
    assert_eq!(Some(b"Bar".to_vec()), headers.get_normalized_header(b"Foo"));
    let body = runner.read_body(response_body.len(), &[1, 1, 0]);
    assert_eq!(response_body.as_bytes(), body.as_slice());
}

#[test]
fn init_asynchronous_upload_data_stream() {
    let writes = vec![
        MockWrite::data(Mode::Async, b"POST / HTTP/1.1\r\n"),
        MockWrite::data(Mode::Async, b"Transfer-Encoding: chunked\r\n\r\n"),
        MockWrite::data(Mode::Async, b"7\r\nChunk 1\r\n"),
    ];
    let h = Harness::new(vec![], writes);
    let upload = Rc::new(RefCell::new(ScriptedUpload::new(
        true,
        false,
        b"",
        h.tasks.clone(),
    )));

    // Initialization completes later. The progress is empty until then.
    let (callback, completion) = Completion::new();
    let result = upload.borrow().init_async(callback);
    assert_eq!(ERR_IO_PENDING, result);
    assert_eq!((0, 0), upload.borrow().progress());
    assert_eq!(OK, completion.get_result(&h.tasks, result));
    assert_eq!((0, 0), upload.borrow().progress());

    let upload_dyn: Rc<RefCell<dyn UploadBody>> = upload.clone();
    let mut parser = h.parser(
        false,
        false,
        "http://localhost",
        "POST",
        Some(upload_dyn),
        Harness::read_buffer(),
    );
    let mut headers = HttpRequestHeaders::new();
    headers.set_header(b"Transfer-Encoding", b"chunked");
    let response = new_response();
    let (callback, _) = Completion::new();
    let result1 = parser.send_request(
        "POST / HTTP/1.1\r\n",
        &headers,
        traffic_annotation_for_tests(),
        Rc::clone(&response),
        callback,
    );
    assert_eq!(ERR_IO_PENDING, result1);
    h.tasks.run_until_idle();
    upload.borrow_mut().append(b"Chunk 1", true);
    // The chunk has been read, but the body has no size.
    assert_eq!((0, 7), upload.borrow().progress());
    upload.borrow_mut().reset();
    assert_eq!((0, 0), upload.borrow().progress());
}

#[test]
fn sent_bytes_chunked_post_error() {
    let writes = vec![
        MockWrite::data(Mode::Async, b"POST / HTTP/1.1\r\n"),
        MockWrite::data(Mode::Async, b"Transfer-Encoding: chunked\r\n\r\n"),
        MockWrite::data(Mode::Async, b"7\r\nChunk 1\r\n"),
        MockWrite::error(Mode::Sync, net_base_s2::net_error_list::ERR_FAILED),
    ];
    let total_writes = count_write_byte_size(&writes);
    let h = Harness::new(vec![], writes);
    let upload = Rc::new(RefCell::new(ScriptedUpload::new(
        true,
        false,
        b"",
        h.tasks.clone(),
    )));
    let upload_dyn: Rc<RefCell<dyn UploadBody>> = upload.clone();
    let mut parser = h.parser(
        false,
        false,
        "http://localhost",
        "POST",
        Some(upload_dyn),
        Harness::read_buffer(),
    );
    let mut headers = HttpRequestHeaders::new();
    headers.set_header(b"Transfer-Encoding", b"chunked");
    let response = new_response();
    let (callback, completion) = Completion::new();
    let result = parser.send_request(
        "POST / HTTP/1.1\r\n",
        &headers,
        traffic_annotation_for_tests(),
        Rc::clone(&response),
        callback,
    );
    assert_eq!(ERR_IO_PENDING, result);
    h.tasks.run_until_idle();
    upload.borrow_mut().append(b"Chunk 1", false);
    h.tasks.run_until_idle();
    // This write fails.
    upload.borrow_mut().append(b"Chunk 1", false);
    assert_eq!(
        net_base_s2::net_error_list::ERR_FAILED,
        completion.get_result(&h.tasks, result)
    );
    assert_eq!(total_writes, parser.sent_bytes());
    assert_eq!((0, 14), upload.borrow().progress());
}

#[test]
fn get_response_header_lines_ends_each_line_with_newline() {
    let headers = net_http_s1::http_response_headers::HttpResponseHeaders::try_to_create(
        &TestHeaderDeps,
        b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\n",
    )
    .expect("headers parse");
    assert_eq!(
        super::get_response_header_lines(&headers),
        b"HTTP/1.1 200 OK\nContent-Length: 5\n".to_vec()
    );
}

#[test]
fn get_response_header_lines_keeps_bytes_that_are_not_utf8() {
    let headers = net_http_s1::http_response_headers::HttpResponseHeaders::try_to_create(
        &TestHeaderDeps,
        b"HTTP/1.1 200 OK\r\nX-Bin: \xff\xfe\r\n\r\n",
    )
    .expect("headers parse");
    assert_eq!(
        super::get_response_header_lines(&headers),
        b"HTTP/1.1 200 OK\nX-Bin: \xff\xfe\n".to_vec()
    );
}
