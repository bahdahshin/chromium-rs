// Copyright 2016 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/filter/filter_source_stream.{h,cc}`.
//!
//! A [`FilterSourceStream`] reads from an upstream [`SourceStream`], passes the
//! data through a filter, and returns what the filter produces. The filter is a
//! [`FilterSourceStreamImpl`], which takes the place of the pure virtual methods
//! of the C++ subclass.
//!
//! Reads that the upstream completes later call back into the stream. The state
//! of the stream is shared in an `Rc<RefCell<..>>`, and the callback holds only a
//! `Weak` reference to it, so the upstream does not keep the stream alive.
//!
//! Buffers are shared (`Rc<dyn IOBuffer>`), and data is written into them with
//! `IOBuffer::fill`, which stores the data once. So every upstream read gets a
//! new input buffer, and each filter output goes into the buffer that the caller
//! passed to that `read`.
//!
//! The brotli, gzip and zstd source streams are not ported. The function
//! [`create_decoding_source_stream`] takes them as a [`DecodingSourceStreamFactory`].

use std::cell::RefCell;
use std::rc::{Rc, Weak};

use net_base_s2::net_error_list::{Error, ERR_IO_PENDING, ERR_UNEXPECTED, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{DrainableIOBuffer, FillOnceIOBuffer, IOBuffer};
use net_http_s1::http_response_headers::HttpResponseHeaders;
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;

/// `FilterSourceStream::kBufferSize`: the size of the buffer that reads from the
/// upstream stream.
pub const BUFFER_SIZE: usize = 32 * 1024;

/// The methods that a subclass of `FilterSourceStream` implements: `FilterData`,
/// `GetTypeAsString` and `NeedMoreData` in C++.
pub trait FilterSourceStreamImpl {
    /// `FilterData`: filters data from `input_buffer`, the first
    /// `input_buffer_size` bytes of it, and writes the output to `output_buffer`.
    ///
    /// Returns the number of bytes written to the output, or an error code. It
    /// must complete synchronously and must not return `ERR_IO_PENDING`. If it
    /// returns 0, `consumed_bytes` must equal `input_buffer_size`. The upstream
    /// has reached EOF when `upstream_eof_reached` is true.
    ///
    /// An implementation writes to `output_buffer` only when it returns a count
    /// above 0, since a shared buffer can be filled once.
    fn filter_data(
        &mut self,
        output_buffer: &dyn IOBuffer,
        output_buffer_size: usize,
        input_buffer: &dyn IOBuffer,
        input_buffer_size: usize,
        consumed_bytes: &mut usize,
        upstream_eof_reached: bool,
    ) -> Result<usize, Error>;

    /// `GetTypeAsString`: a name for this stream, for UMA logging.
    fn get_type_as_string(&self) -> String;

    /// `NeedMoreData`: whether the stream still needs input from the upstream.
    /// By default it reads until the upstream reaches EOF or an error. An
    /// implementation can return false to skip the rest of the input.
    fn need_more_data(&self, upstream_end_reached: bool) -> bool {
        !upstream_end_reached
    }
}

/// The states of the state machine (`State` in C++). The C++ states
/// `STATE_FILTER_DATA_COMPLETE` and `STATE_DONE` are never entered, so they are
/// not here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    None,
    // Reading data from the upstream into the input buffer.
    ReadData,
    // Reading data from the upstream completed.
    ReadDataComplete,
    // Filtering the data in the input buffer.
    FilterData,
}

/// The state that a [`FilterSourceStream`] shares with the callbacks of its
/// upstream reads.
struct StreamState {
    // Refers to the `Rc` that holds this state, for the callbacks of upstream reads.
    self_ref: Weak<RefCell<StreamState>>,
    // The stream from which this one reads data.
    upstream: Box<dyn SourceStream>,
    filter: Box<dyn FilterSourceStreamImpl>,
    next_state: State,
    // Whether the first `read` has started. In C++, the input buffer is made then.
    started: bool,
    // The buffer that the last upstream read filled.
    input_buffer: Rc<dyn IOBuffer>,
    // The unread part of `input_buffer`.
    drainable_input_buffer: Option<DrainableIOBuffer>,
    // Set while a read is pending.
    output_buffer: Option<Rc<dyn IOBuffer>>,
    output_buffer_size: usize,
    callback: Option<CompletionOnceCallback>,
    // The upstream returned 0 bytes or an error.
    upstream_end_reached: bool,
}

impl StreamState {
    /// `DoLoop`: runs the states until one is pending or none is next.
    fn do_loop(&mut self, result: i32) -> i32 {
        debug_assert_ne!(self.next_state, State::None);
        let mut rv = result;
        loop {
            let state = std::mem::replace(&mut self.next_state, State::None);
            rv = match state {
                State::ReadData => self.do_read_data(),
                State::ReadDataComplete => self.do_read_data_complete(rv),
                State::FilterData => {
                    debug_assert!(rv >= OK);
                    self.do_filter_data()
                }
                State::None => return rv,
            };
            if rv == ERR_IO_PENDING || self.next_state == State::None {
                return rv;
            }
        }
    }

    /// `DoReadData`: starts a read of the upstream into a new buffer.
    fn do_read_data(&mut self) -> i32 {
        // Reading more data means the filter has used all of the input, or this
        // is the first read.
        debug_assert!(self
            .drainable_input_buffer
            .as_ref()
            .is_none_or(|buffer| buffer.bytes_remaining() == 0));

        self.next_state = State::ReadDataComplete;
        let buffer: Rc<dyn IOBuffer> = Rc::new(FillOnceIOBuffer::new(BUFFER_SIZE));
        self.input_buffer = Rc::clone(&buffer);
        let weak = self.self_ref.clone();
        let callback: CompletionOnceCallback = Box::new(move |result| {
            // The stream owns the upstream, so it outlives the read. The check is
            // for a stream that was dropped while the read was pending.
            if let Some(state) = weak.upgrade() {
                FilterSourceStream::on_io_complete(&state, result);
            }
        });
        self.upstream.read(
            buffer,
            i32::try_from(BUFFER_SIZE).unwrap_or(i32::MAX),
            callback,
        )
    }

    /// `DoReadDataComplete`: takes the result of an upstream read.
    fn do_read_data_complete(&mut self, result: i32) -> i32 {
        debug_assert_ne!(result, ERR_IO_PENDING);
        if result >= OK {
            let size = usize::try_from(result).unwrap_or(0);
            self.drainable_input_buffer =
                Some(DrainableIOBuffer::new(Rc::clone(&self.input_buffer), size));
            self.next_state = State::FilterData;
        }
        if result <= OK {
            self.upstream_end_reached = true;
        }
        result
    }

    /// `DoFilterData`: runs the filter on the unread input.
    fn do_filter_data(&mut self) -> i32 {
        let StreamState {
            upstream_end_reached,
            next_state,
            filter,
            output_buffer,
            output_buffer_size,
            drainable_input_buffer,
            ..
        } = self;
        let (Some(output), Some(input)) =
            (output_buffer.as_deref(), drainable_input_buffer.as_mut())
        else {
            // C++ has DCHECKs for both buffers. The read cannot continue without them.
            return ERR_UNEXPECTED;
        };

        let input_size = usize::try_from(input.bytes_remaining()).unwrap_or(0);
        let mut consumed_bytes: usize = 0;
        let bytes_output = filter.filter_data(
            output,
            *output_buffer_size,
            &*input,
            input_size,
            &mut consumed_bytes,
            *upstream_end_reached,
        );

        match bytes_output {
            Ok(0) => debug_assert_eq!(consumed_bytes, input_size),
            _ => debug_assert!(consumed_bytes <= input_size),
        }
        if let Err(error) = bytes_output {
            debug_assert_ne!(error, ERR_IO_PENDING);
        }

        if consumed_bytes > 0 {
            input.did_consume(checked_int(consumed_bytes));
        }

        match bytes_output {
            Err(error) => {
                assert!(error < OK, "FilterData returned success as an error");
                return error;
            }
            Ok(written) if written != 0 => return checked_int(written),
            Ok(_) => {}
        }

        // The filter returned no data. Read more if the filter needs it.
        if filter.need_more_data(*upstream_end_reached) {
            debug_assert_eq!(input.bytes_remaining(), 0);
            *next_state = State::ReadData;
        }
        OK
    }
}

/// Converts a count that the filter produced into an `int`. The C++ `CHECK`s
/// that it fits, and so does this.
///
/// # Panics
///
/// Panics if `value` does not fit in an `i32`.
fn checked_int(value: usize) -> i32 {
    assert!(i32::try_from(value).is_ok(), "count does not fit in an int");
    i32::try_from(value).unwrap_or(i32::MAX)
}

/// `FilterSourceStream`: a `SourceStream` that filters the data of an upstream
/// stream. Its subclasses are [`FilterSourceStreamImpl`]s.
pub struct FilterSourceStream {
    stream_type: SourceStreamType,
    state: Rc<RefCell<StreamState>>,
}

impl FilterSourceStream {
    /// Creates a stream of `stream_type` that reads from `upstream` and filters
    /// the data with `filter`.
    pub fn new(
        stream_type: SourceStreamType,
        upstream: Box<dyn SourceStream>,
        filter: Box<dyn FilterSourceStreamImpl>,
    ) -> Self {
        let state = Rc::new_cyclic(|self_ref| {
            RefCell::new(StreamState {
                self_ref: self_ref.clone(),
                upstream,
                filter,
                next_state: State::None,
                started: false,
                input_buffer: Rc::new(FillOnceIOBuffer::new(0)),
                drainable_input_buffer: None,
                output_buffer: None,
                output_buffer_size: 0,
                callback: None,
                upstream_end_reached: false,
            })
        });
        Self { stream_type, state }
    }

    /// `OnIOComplete`: the upstream finished a read. The state of the stream is
    /// not borrowed while the caller's callback runs, since the caller may start
    /// another read.
    fn on_io_complete(state: &Rc<RefCell<StreamState>>, result: i32) {
        let (rv, callback) = {
            let mut inner = state.borrow_mut();
            debug_assert_eq!(inner.next_state, State::ReadDataComplete);
            let rv = inner.do_loop(result);
            if rv == ERR_IO_PENDING {
                return;
            }
            inner.output_buffer = None;
            inner.output_buffer_size = 0;
            (rv, inner.callback.take())
        };
        debug_assert!(callback.is_some(), "no callback for a pending read");
        if let Some(callback) = callback {
            callback(rv);
        }
    }
}

impl SourceStream for FilterSourceStream {
    fn stream_type(&self) -> SourceStreamType {
        self.stream_type
    }

    /// `Read`. Returns the bytes read, 0 at EOF, or an error code. If the result
    /// is `ERR_IO_PENDING`, `callback` is called later with the result.
    fn read(
        &mut self,
        dest_buffer: Rc<dyn IOBuffer>,
        buffer_size: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let mut state = self.state.borrow_mut();
        let rv = state.start_read(dest_buffer, buffer_size);
        if rv == ERR_IO_PENDING {
            state.callback = Some(callback);
        } else {
            state.output_buffer = None;
            state.output_buffer_size = 0;
        }
        rv
    }

    /// `Description`: the names of the streams in the order of the data flow,
    /// separated by commas. The name of the stream itself comes last.
    fn description(&self) -> String {
        let state = self.state.borrow();
        let upstream = state.upstream.description();
        let own = state.filter.get_type_as_string();
        if upstream.is_empty() {
            own
        } else {
            format!("{upstream},{own}")
        }
    }

    /// `MayHaveMoreBytes`: false once the upstream reached EOF or an error.
    fn may_have_more_bytes(&self) -> bool {
        !self.state.borrow().upstream_end_reached
    }
}

impl StreamState {
    /// The start of `Read`: runs the state machine on a new read.
    fn start_read(&mut self, read_buffer: Rc<dyn IOBuffer>, read_buffer_size: i32) -> i32 {
        debug_assert_eq!(self.next_state, State::None);
        // C++ `base::checked_cast<size_t>` CHECKs this, even in release builds.
        assert!(
            read_buffer_size >= 0,
            "the read buffer size is negative: {read_buffer_size}"
        );
        debug_assert!(read_buffer_size > 0);
        // The first read starts by reading from the upstream. Later reads start
        // by filtering the input that is left over.
        self.next_state = if self.started {
            State::FilterData
        } else {
            State::ReadData
        };
        self.started = true;
        self.output_buffer = Some(read_buffer);
        self.output_buffer_size = usize::try_from(read_buffer_size).unwrap_or(0);
        self.do_loop(OK)
    }
}

/// `FilterSourceStream::ParseEncodingType`: the stream type of one
/// `Content-Encoding` token. The comparison ignores ASCII case.
pub fn parse_encoding_type(encoding: &str) -> SourceStreamType {
    parse_encoding_type_bytes(encoding.as_bytes())
}

/// [`parse_encoding_type`] for header values, which are bytes. A value that is
/// not UTF-8 matches no encoding, as in C++.
fn parse_encoding_type_bytes(encoding: &[u8]) -> SourceStreamType {
    match encoding.to_ascii_lowercase().as_slice() {
        b"" => SourceStreamType::None,
        b"br" => SourceStreamType::Brotli,
        b"deflate" => SourceStreamType::Deflate,
        b"gzip" | b"x-gzip" => SourceStreamType::Gzip,
        b"zstd" => SourceStreamType::Zstd,
        _ => SourceStreamType::Unknown,
    }
}

/// `FilterSourceStream::GetContentEncodingTypes`: the decoding types of the
/// `Content-Encoding` headers, in the order they appear. Returns an empty
/// vector if there is no such header, if one is empty, or if an encoding is
/// unknown or identity. The raw body is then passed through.
pub fn get_content_encoding_types(headers: &HttpResponseHeaders) -> Vec<SourceStreamType> {
    let mut types = Vec::new();
    let mut iter: usize = 0;
    while let Some(type_bytes) = headers.enumerate_header(Some(&mut iter), b"Content-Encoding") {
        let source_type = parse_encoding_type_bytes(type_bytes);
        match source_type {
            SourceStreamType::Brotli
            | SourceStreamType::Deflate
            | SourceStreamType::Gzip
            | SourceStreamType::Zstd => types.push(source_type),
            // Identity encoding and unknown encodings pass the raw response body
            // through. Unknown encodings do not cancel the request; the user
            // sees malformed output.
            SourceStreamType::None | SourceStreamType::Unknown => return Vec::new(),
        }
    }
    types
}

/// The source streams for the encodings that are not ported in this crate: brotli,
/// gzip (and deflate) and zstd. Each returns `None` when it cannot be made, as
/// the C++ factories do when a codec is disabled. The upstream is then dropped.
pub trait DecodingSourceStreamFactory {
    /// `CreateBrotliSourceStream`.
    fn create_brotli_source_stream(
        &self,
        upstream: Box<dyn SourceStream>,
    ) -> Option<Box<dyn SourceStream>>;

    /// `GzipSourceStream::Create`. `stream_type` is `Gzip` or `Deflate`.
    fn create_gzip_source_stream(
        &self,
        upstream: Box<dyn SourceStream>,
        stream_type: SourceStreamType,
    ) -> Option<Box<dyn SourceStream>>;

    /// `CreateZstdSourceStream`.
    fn create_zstd_source_stream(
        &self,
        upstream: Box<dyn SourceStream>,
    ) -> Option<Box<dyn SourceStream>>;
}

/// `FilterSourceStream::CreateDecodingSourceStream`: wraps `upstream` in one
/// decoding stream for each of `types`. The decoding is in the reverse order of
/// `types`, so the first type is the outermost stream.
///
/// Returns `None` if a decoding stream cannot be made. A type of `None` or
/// `Unknown` is not allowed. The C++ calls `NOTREACHED`, and this returns `None`
/// instead.
pub fn create_decoding_source_stream(
    upstream: Box<dyn SourceStream>,
    types: &[SourceStreamType],
    factory: &dyn DecodingSourceStreamFactory,
) -> Option<Box<dyn SourceStream>> {
    let mut upstream = upstream;
    for &source_type in types.iter().rev() {
        let downstream = match source_type {
            SourceStreamType::Brotli => factory.create_brotli_source_stream(upstream),
            SourceStreamType::Gzip | SourceStreamType::Deflate => {
                factory.create_gzip_source_stream(upstream, source_type)
            }
            SourceStreamType::Zstd => factory.create_zstd_source_stream(upstream),
            SourceStreamType::None | SourceStreamType::Unknown => return None,
        };
        // A decoder that cannot be made, for example because zstd is disabled, is
        // an error for the whole chain.
        upstream = downstream?;
    }
    Some(upstream)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;
    use std::rc::Rc;
    use std::thread;

    use chromium_base::time::Time;
    use http_util::assemble_raw_headers;
    use net_base_s2::net_error_list::{
        ERR_CONTENT_DECODING_FAILED, ERR_IO_PENDING, ERR_UNEXPECTED, OK,
    };
    use net_base_s3::completion_once_callback::CompletionOnceCallback;
    use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer};
    use net_http_s1::http_response_headers::{HttpResponseHeaders, ResponseHeadersDeps};
    use net_http_s1::http_status_code::HttpStatusCode;
    use net_http_s1::source_stream_type::SourceStreamType;
    use net_url_request_s3::source_stream::SourceStream;

    use super::*;

    /// Answers the header parser's questions with empty results. Content
    /// encodings do not need them.
    struct NoHeaderDeps;

    impl ResponseHeadersDeps for NoHeaderDeps {
        fn time_from_utc_string(&self, _text: &[u8]) -> Option<Time> {
            None
        }

        fn time_from_string(&self, _text: &[u8]) -> Option<Time> {
            None
        }

        fn parse_content_type(
            &self,
            _value: &[u8],
            mime_type: &mut Vec<u8>,
            charset: &mut Vec<u8>,
            had_charset: &mut bool,
        ) {
            mime_type.clear();
            charset.clear();
            *had_charset = false;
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

    #[test]
    fn content_encoding_types_of_headers() {
        use SourceStreamType::{Brotli, Deflate, Gzip, Zstd};
        let cases: Vec<(&str, Vec<SourceStreamType>)> = vec![
            ("HTTP/1.1 200 OK\n", vec![]),
            (
                "HTTP/1.1 200 OK\nContent-Encoding: deflate\n",
                vec![Deflate],
            ),
            ("HTTP/1.1 200 OK\nContent-Encoding: gzip\n", vec![Gzip]),
            ("HTTP/1.1 200 OK\nContent-Encoding: x-gzip\n", vec![Gzip]),
            ("HTTP/1.1 200 OK\nContent-Encoding: br\n", vec![Brotli]),
            ("HTTP/1.1 200 OK\nContent-Encoding: zstd\n", vec![Zstd]),
            (
                "HTTP/1.1 200 OK\nContent-Encoding: br, gzip\n",
                vec![Brotli, Gzip],
            ),
            (
                "HTTP/1.1 200 OK\nContent-Encoding: gzip, br\n",
                vec![Gzip, Brotli],
            ),
            ("HTTP/1.1 200 OK\nContent-Encoding: unknown\n", vec![]),
            ("HTTP/1.1 200 OK\nContent-Encoding: identity\n", vec![]),
            ("HTTP/1.1 200 OK\nContent-Encoding: gzip, unknown\n", vec![]),
            (
                "HTTP/1.1 200 OK\nContent-Encoding:  gzip, br\n",
                vec![Gzip, Brotli],
            ),
            ("HTTP/1.1 200 OK\ncontent-encoding: GZip\n", vec![Gzip]),
            ("HTTP/1.1 200 OK\nContent-Encoding: BR\n", vec![Brotli]),
            (
                "HTTP/1.1 200 OK\nContent-Encoding: deflate, gzip, br\n",
                vec![Deflate, Gzip, Brotli],
            ),
        ];
        for (raw, expected) in cases {
            let headers =
                HttpResponseHeaders::new(&NoHeaderDeps, &assemble_raw_headers(raw.as_bytes()));
            assert_eq!(get_content_encoding_types(&headers), expected, "{raw:?}");
        }
    }

    /// `TestCompletionCallback`: records the result of a callback, for the test to
    /// read after it has run.
    #[derive(Clone, Default)]
    struct TestCompletionCallback {
        result: Rc<Cell<Option<i32>>>,
    }

    impl TestCompletionCallback {
        fn callback(&self) -> CompletionOnceCallback {
            let result = Rc::clone(&self.result);
            Box::new(move |rv| result.set(Some(rv)))
        }

        /// Returns the result. The callbacks of the tests run on this thread, so a
        /// result that is not there yet is an error in the test.
        fn wait_for_result(&self) -> i32 {
            self.result
                .take()
                .unwrap_or_else(|| panic!("no result yet"))
        }
    }

    /// `MockSourceStream::Mode`.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Mode {
        Sync,
        Async,
    }

    struct QueuedResult {
        data: Vec<u8>,
        error: Error,
        mode: Mode,
    }

    /// The state of a [`MockSourceStream`], which the test keeps a handle to.
    struct MockState {
        results: VecDeque<QueuedResult>,
        awaiting_completion: bool,
        dest_buffer: Option<Rc<dyn IOBuffer>>,
        callback: Option<CompletionOnceCallback>,
        expect_all_input_consumed: bool,
    }

    impl Drop for MockState {
        fn drop(&mut self) {
            if thread::panicking() {
                return;
            }
            debug_assert!(!self.awaiting_completion);
            if self.expect_all_input_consumed {
                assert!(self.results.is_empty(), "not all reads were used");
            }
        }
    }

    /// `MockSourceStream` from `net/filter/mock_source_stream.{h,cc}`, a fake for
    /// the tests. It returns the results that were added, in order. Its
    /// `Read` returns at once for a `Sync` result, and otherwise waits for
    /// [`MockSourceStream::complete_next_read`].
    #[derive(Clone)]
    struct MockSourceStream {
        state: Rc<RefCell<MockState>>,
    }

    impl MockSourceStream {
        fn new() -> Self {
            Self {
                state: Rc::new(RefCell::new(MockState {
                    results: VecDeque::new(),
                    awaiting_completion: false,
                    dest_buffer: None,
                    callback: None,
                    expect_all_input_consumed: true,
                })),
            }
        }

        /// `AddReadResult`: queues one result. `data` is copied.
        fn add_read_result(&self, data: &[u8], error: Error, mode: Mode) {
            if error != OK {
                debug_assert!(data.is_empty());
            } else {
                debug_assert!(data.len() <= 32 * 1024);
            }
            self.state.borrow_mut().results.push_back(QueuedResult {
                data: data.to_vec(),
                error,
                mode,
            });
        }

        /// `CompleteNextRead`: completes the waiting read and runs its callback.
        fn complete_next_read(&self) {
            let (dest, callback, rv) = {
                let mut state = self.state.borrow_mut();
                debug_assert!(state.awaiting_completion);
                state.awaiting_completion = false;
                let Some(result) = state.results.pop_front() else {
                    panic!("no read is waiting");
                };
                debug_assert_eq!(result.mode, Mode::Async);
                let dest = state.dest_buffer.take();
                let callback = state.callback.take();
                let Some(dest) = dest else {
                    panic!("no buffer for the waiting read");
                };
                let rv = deliver(dest.as_ref(), &result.data, result.error);
                (dest, callback, rv)
            };
            drop(dest);
            // The callback runs without the borrow, since it may read again.
            let Some(callback) = callback else {
                panic!("no callback for the waiting read");
            };
            callback(rv);
        }
    }

    /// Stores `data` in `dest` and returns the result of the read.
    fn deliver(dest: &dyn IOBuffer, data: &[u8], error: Error) -> i32 {
        assert!(dest.fill(data), "the read buffer is too small or filled");
        if error == OK {
            i32::try_from(data.len()).unwrap_or(i32::MAX)
        } else {
            error
        }
    }

    impl SourceStream for MockSourceStream {
        fn stream_type(&self) -> SourceStreamType {
            SourceStreamType::None
        }

        fn read(
            &mut self,
            dest_buffer: Rc<dyn IOBuffer>,
            buffer_size: i32,
            callback: CompletionOnceCallback,
        ) -> i32 {
            let mut state = self.state.borrow_mut();
            debug_assert!(!state.awaiting_completion);
            let Some(front) = state.results.front() else {
                return ERR_UNEXPECTED;
            };
            let (mode, len) = (front.mode, front.data.len());
            assert!(i64::from(buffer_size) >= i64::try_from(len).unwrap_or(i64::MAX));
            if mode == Mode::Async {
                state.awaiting_completion = true;
                state.dest_buffer = Some(dest_buffer);
                state.callback = Some(callback);
                return ERR_IO_PENDING;
            }
            let Some(result) = state.results.pop_front() else {
                return ERR_UNEXPECTED;
            };
            deliver(dest_buffer.as_ref(), &result.data, result.error)
        }

        fn description(&self) -> String {
            String::new()
        }

        fn may_have_more_bytes(&self) -> bool {
            true
        }
    }

    /// The state that the test filters share: the data they have not yet passed on,
    /// and the type string.
    #[derive(Default)]
    struct TestFilterBase {
        buffer: Vec<u8>,
        type_string: String,
    }

    impl TestFilterBase {
        fn named(type_string: &str) -> Self {
            Self {
                buffer: Vec::new(),
                type_string: type_string.to_string(),
            }
        }

        /// Writes the buffered data to `output` and removes what was written.
        fn write_buffer_to_output(
            &mut self,
            output: &dyn IOBuffer,
            output_size: usize,
        ) -> Result<usize, Error> {
            let bytes_to_filter = self.buffer.len().min(output_size);
            let written = write_output(output, &self.buffer[..bytes_to_filter])?;
            self.buffer.drain(..bytes_to_filter);
            Ok(written)
        }
    }

    impl Drop for TestFilterBase {
        fn drop(&mut self) {
            if !thread::panicking() {
                assert!(self.buffer.is_empty(), "filter dropped with data left");
            }
        }
    }

    /// Copies `data` into `output`. Empty data is not written, so that the buffer
    /// is still free for the data that comes later.
    fn write_output(output: &dyn IOBuffer, data: &[u8]) -> Result<usize, Error> {
        if data.is_empty() {
            return Ok(0);
        }
        if output.fill(data) {
            Ok(data.len())
        } else {
            Err(ERR_UNEXPECTED)
        }
    }

    /// A filter that needs all of its input before it returns any output.
    struct NeedsAllInputFilter {
        base: TestFilterBase,
        // Remaining bytes to be received from the upstream.
        expected_input_bytes: usize,
    }

    impl FilterSourceStreamImpl for NeedsAllInputFilter {
        fn filter_data(
            &mut self,
            output_buffer: &dyn IOBuffer,
            output_buffer_size: usize,
            input_buffer: &dyn IOBuffer,
            input_buffer_size: usize,
            consumed_bytes: &mut usize,
            upstream_eof_reached: bool,
        ) -> Result<usize, Error> {
            self.base
                .buffer
                .extend_from_slice(input_buffer.first(input_buffer_size));
            assert!(self.expected_input_bytes >= input_buffer_size);
            self.expected_input_bytes -= input_buffer_size;
            *consumed_bytes = input_buffer_size;
            if !upstream_eof_reached {
                // Keep returning 0 bytes read until all input has been consumed.
                return Ok(0);
            }
            assert_eq!(0, self.expected_input_bytes);
            self.base
                .write_buffer_to_output(output_buffer, output_buffer_size)
        }

        fn get_type_as_string(&self) -> String {
            self.base.type_string.clone()
        }
    }

    /// A filter that repeats every input byte `multiplier` times.
    struct MultiplySourceStream {
        base: TestFilterBase,
        multiplier: usize,
    }

    impl FilterSourceStreamImpl for MultiplySourceStream {
        fn filter_data(
            &mut self,
            output_buffer: &dyn IOBuffer,
            output_buffer_size: usize,
            input_buffer: &dyn IOBuffer,
            input_buffer_size: usize,
            consumed_bytes: &mut usize,
            _upstream_eof_reached: bool,
        ) -> Result<usize, Error> {
            for &byte in input_buffer.first(input_buffer_size) {
                for _ in 0..self.multiplier {
                    self.base.buffer.push(byte);
                }
            }
            *consumed_bytes = input_buffer_size;
            self.base
                .write_buffer_to_output(output_buffer, output_buffer_size)
        }

        fn get_type_as_string(&self) -> String {
            self.base.type_string.clone()
        }
    }

    /// A filter that passes its data through unchanged.
    struct PassThroughFilter {
        base: TestFilterBase,
    }

    impl FilterSourceStreamImpl for PassThroughFilter {
        fn filter_data(
            &mut self,
            output_buffer: &dyn IOBuffer,
            output_buffer_size: usize,
            input_buffer: &dyn IOBuffer,
            input_buffer_size: usize,
            consumed_bytes: &mut usize,
            _upstream_eof_reached: bool,
        ) -> Result<usize, Error> {
            self.base
                .buffer
                .extend_from_slice(input_buffer.first(input_buffer_size));
            *consumed_bytes = input_buffer_size;
            self.base
                .write_buffer_to_output(output_buffer, output_buffer_size)
        }

        fn get_type_as_string(&self) -> String {
            self.base.type_string.clone()
        }
    }

    /// A filter that returns its data one byte at a time.
    struct ThrottleSourceStream {
        base: TestFilterBase,
    }

    impl FilterSourceStreamImpl for ThrottleSourceStream {
        fn filter_data(
            &mut self,
            output_buffer: &dyn IOBuffer,
            _output_buffer_size: usize,
            input_buffer: &dyn IOBuffer,
            input_buffer_size: usize,
            consumed_bytes: &mut usize,
            _upstream_eof_reached: bool,
        ) -> Result<usize, Error> {
            self.base
                .buffer
                .extend_from_slice(input_buffer.first(input_buffer_size));
            *consumed_bytes = input_buffer_size;
            let bytes_to_read = self.base.buffer.len().min(1);
            let written = write_output(output_buffer, &self.base.buffer[..bytes_to_read])?;
            self.base.buffer.drain(..bytes_to_read);
            Ok(written)
        }

        fn get_type_as_string(&self) -> String {
            self.base.type_string.clone()
        }
    }

    /// A filter that consumes all of its input and returns no output.
    struct NoOutputSourceStream {
        base: TestFilterBase,
        // Remaining bytes to be received from the upstream.
        expected_input_size: usize,
        // Shared with the test, which reads it after the stream has consumed the input.
        consumed_all_input: Rc<Cell<bool>>,
    }

    impl FilterSourceStreamImpl for NoOutputSourceStream {
        fn filter_data(
            &mut self,
            _output_buffer: &dyn IOBuffer,
            _output_buffer_size: usize,
            _input_buffer: &dyn IOBuffer,
            input_buffer_size: usize,
            consumed_bytes: &mut usize,
            _upstream_eof_reached: bool,
        ) -> Result<usize, Error> {
            assert!(self.expected_input_size >= input_buffer_size);
            self.expected_input_size -= input_buffer_size;
            *consumed_bytes = input_buffer_size;
            self.consumed_all_input.set(self.expected_input_size == 0);
            Ok(0)
        }

        fn get_type_as_string(&self) -> String {
            self.base.type_string.clone()
        }
    }

    /// A filter that always fails with `ERR_CONTENT_DECODING_FAILED`.
    struct ErrorFilterSourceStream;

    impl FilterSourceStreamImpl for ErrorFilterSourceStream {
        fn filter_data(
            &mut self,
            _output_buffer: &dyn IOBuffer,
            _output_buffer_size: usize,
            _input_buffer: &dyn IOBuffer,
            _input_buffer_size: usize,
            _consumed_bytes: &mut usize,
            _upstream_eof_reached: bool,
        ) -> Result<usize, Error> {
            Err(ERR_CONTENT_DECODING_FAILED)
        }

        fn get_type_as_string(&self) -> String {
            String::new()
        }
    }

    const DEFAULT_BUFFER_SIZE: i32 = 4096;
    const SMALL_BUFFER_SIZE: i32 = 1;

    /// A new buffer for one read. A shared buffer can be filled once, so each read
    /// gets its own.
    fn output_buffer(size: i32) -> Rc<dyn IOBuffer> {
        Rc::new(FillOnceIOBuffer::new(usize::try_from(size).unwrap_or(0)))
    }

    /// Queues `input` in chunks of `read_size` bytes. Returns the number of chunks.
    fn add_chunks(source: &MockSourceStream, input: &[u8], read_size: usize, mode: Mode) -> usize {
        let mut count = 0;
        for offset in (0..input.len()).step_by(read_size) {
            let end = (offset + read_size).min(input.len());
            source.add_read_result(&input[offset..end], OK, mode);
            count += 1;
        }
        count
    }

    /// `FilterSourceStreamTest::CompleteReadIfAsync`: in async mode, completes
    /// `num_reads` reads and returns the result of the callback. In sync mode,
    /// returns `previous_result`.
    fn complete_read_if_async(
        mode: Mode,
        previous_result: i32,
        callback: &TestCompletionCallback,
        mock_stream: &MockSourceStream,
        num_reads: usize,
    ) -> i32 {
        if mode == Mode::Async {
            assert_eq!(ERR_IO_PENDING, previous_result);
            for _ in 0..num_reads {
                mock_stream.complete_next_read();
            }
            return callback.wait_for_result();
        }
        previous_result
    }

    fn filter_data_return_no_bytes_except_last(mode: Mode) {
        let source = MockSourceStream::new();
        let input = b"hello, world!";
        let mut num_reads = add_chunks(&source, input, 2, mode);
        // EOF.
        source.add_read_result(&[], OK, mode);
        num_reads += 1;

        let mut stream = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(source.clone()),
            Box::new(NeedsAllInputFilter {
                base: TestFilterBase::default(),
                expected_input_bytes: input.len(),
            }),
        );
        let callback = TestCompletionCallback::default();
        let mut actual_output = Vec::new();
        loop {
            let output = output_buffer(DEFAULT_BUFFER_SIZE);
            let mut rv = stream.read(Rc::clone(&output), DEFAULT_BUFFER_SIZE, callback.callback());
            if rv == ERR_IO_PENDING {
                rv = complete_read_if_async(mode, rv, &callback, &source, num_reads);
            }
            if rv == OK {
                break;
            }
            assert!(rv > OK);
            actual_output.extend_from_slice(output.first(usize::try_from(rv).unwrap()));
        }
        assert_eq!(input.as_slice(), actual_output.as_slice());
    }

    #[test]
    fn filter_data_return_no_bytes_except_last_sync() {
        filter_data_return_no_bytes_except_last(Mode::Sync);
    }

    #[test]
    fn filter_data_return_no_bytes_except_last_async() {
        filter_data_return_no_bytes_except_last(Mode::Async);
    }

    fn filter_data_return_no_byte(mode: Mode) {
        let source = MockSourceStream::new();
        source.add_read_result(&[], OK, mode);
        let mut stream = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(source.clone()),
            Box::new(PassThroughFilter {
                base: TestFilterBase::default(),
            }),
        );
        let output = output_buffer(DEFAULT_BUFFER_SIZE);
        let callback = TestCompletionCallback::default();
        let rv = stream.read(output, DEFAULT_BUFFER_SIZE, callback.callback());
        let rv = complete_read_if_async(mode, rv, &callback, &source, 1);
        assert_eq!(OK, rv);
    }

    #[test]
    fn filter_data_return_no_byte_sync() {
        filter_data_return_no_byte(Mode::Sync);
    }

    #[test]
    fn filter_data_return_no_byte_async() {
        filter_data_return_no_byte(Mode::Async);
    }

    fn filter_data_output_no_data(mode: Mode) {
        let source = MockSourceStream::new();
        let input = b"hello, world!";
        let mut num_reads = add_chunks(&source, input, 2, mode);
        // A 0 byte read to signal EOF.
        source.add_read_result(&[], OK, mode);
        num_reads += 1;

        let consumed_all_input = Rc::new(Cell::new(false));
        let mut stream = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(source.clone()),
            Box::new(NoOutputSourceStream {
                base: TestFilterBase::default(),
                expected_input_size: input.len(),
                consumed_all_input: Rc::clone(&consumed_all_input),
            }),
        );
        let output = output_buffer(DEFAULT_BUFFER_SIZE);
        let callback = TestCompletionCallback::default();
        let rv = stream.read(output, DEFAULT_BUFFER_SIZE, callback.callback());
        let rv = complete_read_if_async(mode, rv, &callback, &source, num_reads);
        assert_eq!(OK, rv);
        assert!(consumed_all_input.get());
    }

    #[test]
    fn filter_data_output_no_data_sync() {
        filter_data_output_no_data(Mode::Sync);
    }

    #[test]
    fn filter_data_output_no_data_async() {
        filter_data_output_no_data(Mode::Async);
    }

    fn filter_data_return_data(mode: Mode) {
        let source = MockSourceStream::new();
        let input = b"hello, world!";
        let read_size: usize = 2;
        add_chunks(&source, input, read_size, mode);
        // A 0 byte read to signal EOF.
        source.add_read_result(&[], OK, mode);
        let mut stream = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(source.clone()),
            Box::new(PassThroughFilter {
                base: TestFilterBase::default(),
            }),
        );
        let callback = TestCompletionCallback::default();
        let mut actual_output = Vec::new();
        loop {
            let output = output_buffer(DEFAULT_BUFFER_SIZE);
            let rv = stream.read(Rc::clone(&output), DEFAULT_BUFFER_SIZE, callback.callback());
            let rv = complete_read_if_async(mode, rv, &callback, &source, 1);
            if rv == OK {
                break;
            }
            assert!(read_size >= usize::try_from(rv).unwrap());
            assert!(rv > OK);
            actual_output.extend_from_slice(output.first(usize::try_from(rv).unwrap()));
        }
        assert_eq!(input.as_slice(), actual_output.as_slice());
    }

    #[test]
    fn filter_data_return_data_sync() {
        filter_data_return_data(Mode::Sync);
    }

    #[test]
    fn filter_data_return_data_async() {
        filter_data_return_data(Mode::Async);
    }

    fn filter_data_return_more_data(mode: Mode) {
        let source = MockSourceStream::new();
        let input = b"hello, world!";
        let read_size = 2;
        add_chunks(&source, input, read_size, mode);
        // A 0 byte read to signal EOF.
        source.add_read_result(&[], OK, mode);
        let multiplier = 2;
        let mut stream = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(source.clone()),
            Box::new(MultiplySourceStream {
                base: TestFilterBase::default(),
                multiplier,
            }),
        );
        let callback = TestCompletionCallback::default();
        let mut actual_output = Vec::new();
        loop {
            let output = output_buffer(DEFAULT_BUFFER_SIZE);
            let rv = stream.read(Rc::clone(&output), DEFAULT_BUFFER_SIZE, callback.callback());
            let rv = complete_read_if_async(mode, rv, &callback, &source, 1);
            if rv == OK {
                break;
            }
            assert!(read_size * multiplier >= usize::try_from(rv).unwrap());
            assert!(rv > OK);
            actual_output.extend_from_slice(output.first(usize::try_from(rv).unwrap()));
        }
        assert_eq!(
            b"hheelllloo,,  wwoorrlldd!!".as_slice(),
            actual_output.as_slice()
        );
    }

    #[test]
    fn filter_data_return_more_data_sync() {
        filter_data_return_more_data(Mode::Sync);
    }

    #[test]
    fn filter_data_return_more_data_async() {
        filter_data_return_more_data(Mode::Async);
    }

    fn filter_data_output_space(mode: Mode) {
        let source = MockSourceStream::new();
        let input = b"hello, world!";
        let read_size = 2;
        add_chunks(&source, input, read_size, mode);
        // A 0 byte read to signal EOF.
        source.add_read_result(&[], OK, mode);
        let mut stream = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(source.clone()),
            Box::new(PassThroughFilter {
                base: TestFilterBase::default(),
            }),
        );
        let callback = TestCompletionCallback::default();
        let mut actual_output = Vec::new();
        loop {
            // A very small buffer, so that FilterData needs more output space.
            let output = output_buffer(SMALL_BUFFER_SIZE);
            let mut rv = stream.read(Rc::clone(&output), SMALL_BUFFER_SIZE, callback.callback());
            if rv == ERR_IO_PENDING {
                rv = complete_read_if_async(mode, rv, &callback, &source, 1);
            }
            if rv == OK {
                break;
            }
            assert!(rv > OK);
            assert!(SMALL_BUFFER_SIZE >= rv);
            actual_output.extend_from_slice(output.first(usize::try_from(rv).unwrap()));
        }
        assert_eq!(input.as_slice(), actual_output.as_slice());
    }

    #[test]
    fn filter_data_output_space_sync() {
        filter_data_output_space(Mode::Sync);
    }

    #[test]
    fn filter_data_output_space_async() {
        filter_data_output_space(Mode::Async);
    }

    fn filter_data_return_error(mode: Mode) {
        let source = MockSourceStream::new();
        source.add_read_result(&[], OK, mode);
        let mut stream = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(source.clone()),
            Box::new(ErrorFilterSourceStream),
        );
        let output = output_buffer(DEFAULT_BUFFER_SIZE);
        let callback = TestCompletionCallback::default();
        let rv = stream.read(Rc::clone(&output), DEFAULT_BUFFER_SIZE, callback.callback());
        let rv = complete_read_if_async(mode, rv, &callback, &source, 1);
        assert_eq!(ERR_CONTENT_DECODING_FAILED, rv);
        // Reading again returns the same error.
        let rv = stream.read(output, DEFAULT_BUFFER_SIZE, callback.callback());
        assert_eq!(ERR_CONTENT_DECODING_FAILED, rv);
    }

    #[test]
    fn filter_data_return_error_sync() {
        filter_data_return_error(Mode::Sync);
    }

    #[test]
    fn filter_data_return_error_async() {
        filter_data_return_error(Mode::Async);
    }

    fn filter_chaining(mode: Mode) {
        let source = MockSourceStream::new();
        let input = b"hello, world!";
        source.add_read_result(input, OK, mode);
        // EOF.
        source.add_read_result(&[], OK, mode);

        let pass_through_source = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(source.clone()),
            Box::new(PassThroughFilter {
                base: TestFilterBase::named("FIRST_PASS_THROUGH"),
            }),
        );
        let needs_all_input_source = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(pass_through_source),
            Box::new(NeedsAllInputFilter {
                base: TestFilterBase::named("NEEDS_ALL"),
                expected_input_bytes: input.len(),
            }),
        );
        let mut second_pass_through_source = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(needs_all_input_source),
            Box::new(PassThroughFilter {
                base: TestFilterBase::named("SECOND_PASS_THROUGH"),
            }),
        );
        let callback = TestCompletionCallback::default();
        let mut actual_output = Vec::new();
        loop {
            let output = output_buffer(DEFAULT_BUFFER_SIZE);
            let mut rv = second_pass_through_source.read(
                Rc::clone(&output),
                DEFAULT_BUFFER_SIZE,
                callback.callback(),
            );
            if rv == ERR_IO_PENDING {
                rv = complete_read_if_async(mode, rv, &callback, &source, 2);
            }
            if rv == OK {
                break;
            }
            assert!(rv > OK);
            actual_output.extend_from_slice(output.first(usize::try_from(rv).unwrap()));
        }
        assert_eq!(input.as_slice(), actual_output.as_slice());
        // The type strings are in the order of the data flow.
        assert_eq!(
            "FIRST_PASS_THROUGH,NEEDS_ALL,SECOND_PASS_THROUGH",
            second_pass_through_source.description()
        );
    }

    #[test]
    fn filter_chaining_sync() {
        filter_chaining(Mode::Sync);
    }

    #[test]
    fn filter_chaining_async() {
        filter_chaining(Mode::Async);
    }

    fn output_space_for_one_read(mode: Mode) {
        let source = MockSourceStream::new();
        let input = b"hello, world!";
        source.add_read_result(input, OK, mode);
        // A 0 byte read to signal EOF.
        source.add_read_result(&[], OK, mode);
        let mut stream = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(source.clone()),
            Box::new(PassThroughFilter {
                base: TestFilterBase::default(),
            }),
        );
        let callback = TestCompletionCallback::default();
        let mut actual_output = Vec::new();
        loop {
            // A 1 byte buffer, so that FilterData returns several times for one read.
            let output = output_buffer(SMALL_BUFFER_SIZE);
            let mut rv = stream.read(Rc::clone(&output), SMALL_BUFFER_SIZE, callback.callback());
            if rv == ERR_IO_PENDING {
                rv = complete_read_if_async(mode, rv, &callback, &source, 1);
            }
            if rv == OK {
                break;
            }
            assert!(rv > OK);
            assert!(SMALL_BUFFER_SIZE >= rv);
            actual_output.extend_from_slice(output.first(usize::try_from(rv).unwrap()));
        }
        assert_eq!(input.as_slice(), actual_output.as_slice());
    }

    #[test]
    fn output_space_for_one_read_sync() {
        output_space_for_one_read(Mode::Sync);
    }

    #[test]
    fn output_space_for_one_read_async() {
        output_space_for_one_read(Mode::Async);
    }

    fn throttle_source_stream(mode: Mode) {
        let source = MockSourceStream::new();
        let input = b"hello, world!";
        source.add_read_result(input, OK, mode);
        // A 0 byte read to signal EOF.
        source.add_read_result(&[], OK, mode);
        let mut stream = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(source.clone()),
            Box::new(ThrottleSourceStream {
                base: TestFilterBase::default(),
            }),
        );
        let callback = TestCompletionCallback::default();
        let mut actual_output = Vec::new();
        loop {
            let output = output_buffer(DEFAULT_BUFFER_SIZE);
            let mut rv = stream.read(Rc::clone(&output), DEFAULT_BUFFER_SIZE, callback.callback());
            if rv == ERR_IO_PENDING {
                rv = complete_read_if_async(mode, rv, &callback, &source, 1);
            }
            if rv == OK {
                break;
            }
            assert!(rv > OK);
            // ThrottleSourceStream returns 1 byte at a time.
            assert!(1 >= rv);
            // The stream has let go of the buffer.
            assert_eq!(Rc::strong_count(&output), 1);
            actual_output.extend_from_slice(output.first(usize::try_from(rv).unwrap()));
        }
        assert_eq!(input.as_slice(), actual_output.as_slice());
    }

    #[test]
    fn throttle_source_stream_sync() {
        throttle_source_stream(Mode::Sync);
    }

    #[test]
    fn throttle_source_stream_async() {
        throttle_source_stream(Mode::Async);
    }

    #[test]
    fn releases_output_buffer_on_sync_error() {
        let source = MockSourceStream::new();
        let input = b"hello";
        source.add_read_result(input, OK, Mode::Sync);
        let mut stream = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(source.clone()),
            Box::new(ErrorFilterSourceStream),
        );
        let output = output_buffer(DEFAULT_BUFFER_SIZE);
        let callback = TestCompletionCallback::default();

        let rv = stream.read(Rc::clone(&output), DEFAULT_BUFFER_SIZE, callback.callback());
        assert_eq!(ERR_CONTENT_DECODING_FAILED, rv);
        assert_eq!(Rc::strong_count(&output), 1);
    }

    #[test]
    #[should_panic(expected = "the read buffer size is negative")]
    fn read_with_negative_size_panics() {
        let source = MockSourceStream::new();
        let mut stream = FilterSourceStream::new(
            SourceStreamType::None,
            Box::new(source),
            Box::new(PassThroughFilter {
                base: TestFilterBase::default(),
            }),
        );
        let output = output_buffer(DEFAULT_BUFFER_SIZE);
        let callback = TestCompletionCallback::default();
        stream.read(output, -1, callback.callback());
    }

    /// A factory that cannot make any decoding stream, as when every codec is
    /// disabled.
    struct RefusesAll;

    impl DecodingSourceStreamFactory for RefusesAll {
        fn create_brotli_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }

        fn create_gzip_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
            _stream_type: SourceStreamType,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }

        fn create_zstd_source_stream(
            &self,
            _upstream: Box<dyn SourceStream>,
        ) -> Option<Box<dyn SourceStream>> {
            None
        }
    }

    #[test]
    fn create_decoding_source_stream_without_types_returns_upstream() {
        let source = MockSourceStream::new();
        let stream = create_decoding_source_stream(Box::new(source), &[], &RefusesAll);
        assert!(stream.is_some());
    }

    #[test]
    fn create_decoding_source_stream_fails_when_a_decoder_is_refused() {
        let source = MockSourceStream::new();
        let types = [SourceStreamType::Gzip, SourceStreamType::Brotli];
        let stream = create_decoding_source_stream(Box::new(source), &types, &RefusesAll);
        assert!(stream.is_none());
    }

    #[test]
    fn create_decoding_source_stream_rejects_identity_and_unknown_types() {
        for source_type in [SourceStreamType::None, SourceStreamType::Unknown] {
            let source = MockSourceStream::new();
            let stream =
                create_decoding_source_stream(Box::new(source), &[source_type], &RefusesAll);
            assert!(stream.is_none(), "{source_type:?}");
        }
    }
}
