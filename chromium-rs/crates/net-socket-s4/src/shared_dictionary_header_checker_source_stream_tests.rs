// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Tests of `shared_dictionary_header_checker_source_stream.rs`, the port of
//! `net/shared_dictionary/shared_dictionary_header_checker_source_stream_unittest.cc`.
//!
//! The C++ fixture is parameterized over the two types. Each C++ test runs
//! once per type here, in the `for_each_type` helper, with the type name as the
//! label of the failure.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use chromium_mojom::services::network::public::mojom::hash_value::SHA256HashValue;
use net_base_s2::net_error_list::{
    ERR_FAILED, ERR_IO_PENDING, ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER, OK,
};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer};
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;

use crate::shared_dictionary_header_checker_source_stream::{
    HeaderValidationFailureReason, SharedDictionaryHeaderCheckerSourceStream, Type,
};

const TEST_HASH: [u8; 32] = [
    0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e, 0x0f, 0x10,
    0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f, 0x20,
];

const BROTLI_SIGNATURE: [u8; 4] = [0xff, 0x44, 0x43, 0x42];
const WRONG_BROTLI_SIGNATURE: [u8; 4] = [0xf0, 0x44, 0x43, 0x42];
const ZSTD_SIGNATURE: [u8; 8] = [0x5e, 0x2a, 0x4d, 0x18, 0x20, 0x00, 0x00, 0x00];
const WRONG_ZSTD_SIGNATURE: [u8; 8] = [0x50, 0x2a, 0x4d, 0x18, 0x20, 0x00, 0x00, 0x00];

const OUTPUT_BUFFER_SIZE: usize = 1024;
const TEST_BODY_DATA: &[u8] = b"test body data";

const BROTLI_HISTOGRAM: &str = "Net.SharedDictionary.HeaderValidationFailureReason.Dcb";
const ZSTD_HISTOGRAM: &str = "Net.SharedDictionary.HeaderValidationFailureReason.Dcz";

fn test_hash() -> SHA256HashValue {
    SHA256HashValue { data: TEST_HASH }
}

fn signature(type_: Type) -> &'static [u8] {
    match type_ {
        Type::DictionaryCompressedBrotli => &BROTLI_SIGNATURE,
        Type::DictionaryCompressedZstd => &ZSTD_SIGNATURE,
    }
}

fn wrong_signature(type_: Type) -> &'static [u8] {
    match type_ {
        Type::DictionaryCompressedBrotli => &WRONG_BROTLI_SIGNATURE,
        Type::DictionaryCompressedZstd => &WRONG_ZSTD_SIGNATURE,
    }
}

fn signature_and_hash(type_: Type) -> Vec<u8> {
    let mut out = signature(type_).to_vec();
    out.extend_from_slice(&TEST_HASH);
    out
}

/// The first half of the signature and hash, as `kTooSmall*Header` has it.
fn too_small_header(type_: Type) -> Vec<u8> {
    let full = signature_and_hash(type_);
    full[full.len() / 2..].to_vec()
}

fn histogram_name(type_: Type) -> &'static str {
    match type_ {
        Type::DictionaryCompressedBrotli => BROTLI_HISTOGRAM,
        Type::DictionaryCompressedZstd => ZSTD_HISTOGRAM,
    }
}

/// Runs `test` once for each type, as the C++ `TEST_P` does.
fn for_each_type(test: impl Fn(Type)) {
    for type_ in [
        Type::DictionaryCompressedBrotli,
        Type::DictionaryCompressedZstd,
    ] {
        test(type_);
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Sync,
    Async,
}

/// A read that the scripted stream answers.
struct ScriptedRead {
    data: Vec<u8>,
    error: i32,
    mode: Mode,
}

impl ScriptedRead {
    /// `AddReadResult(span, error, mode)`: the data is copied into the buffer,
    /// and the result is the count of bytes, unless there is an error.
    fn result(&self) -> i32 {
        if self.error == OK {
            i32::try_from(self.data.len()).unwrap()
        } else {
            self.error
        }
    }
}

/// An asynchronous read that the test completes with `complete_next_read`.
struct PendingRead {
    dest: Rc<dyn IOBuffer>,
    callback: CompletionOnceCallback,
    data: Vec<u8>,
    result: i32,
}

#[derive(Default)]
struct MockState {
    reads: VecDeque<ScriptedRead>,
    pending: VecDeque<PendingRead>,
}

/// Stores `data` in `dest`. The stream's buffers are fill-once, and the
/// test's output buffer is too, so a read that has data fills it once.
fn deliver(dest: &Rc<dyn IOBuffer>, data: &[u8]) {
    if !data.is_empty() {
        assert!(dest.fill(data), "destination buffer could not be filled");
    }
}

/// The upstream source stream of the tests, which plays the scripted reads.
struct MockSourceStream {
    state: Rc<RefCell<MockState>>,
}

impl SourceStream for MockSourceStream {
    fn stream_type(&self) -> SourceStreamType {
        SourceStreamType::None
    }

    fn read(
        &mut self,
        dest_buffer: Rc<dyn IOBuffer>,
        _buffer_size: i32,
        callback: CompletionOnceCallback,
    ) -> i32 {
        let scripted = self
            .state
            .borrow_mut()
            .reads
            .pop_front()
            .expect("the stream read more than the test scripted");
        let result = scripted.result();
        match scripted.mode {
            Mode::Sync => {
                deliver(&dest_buffer, &scripted.data);
                result
            }
            Mode::Async => {
                self.state.borrow_mut().pending.push_back(PendingRead {
                    dest: dest_buffer,
                    callback,
                    data: scripted.data,
                    result,
                });
                ERR_IO_PENDING
            }
        }
    }

    fn description(&self) -> String {
        "MockSourceStream".to_string()
    }

    fn may_have_more_bytes(&self) -> bool {
        true
    }
}

/// Completes the oldest pending read. The state is not borrowed while the
/// callback runs, since the stream may start another read from it.
fn complete_next_read(state: &Rc<RefCell<MockState>>) {
    let pending = state
        .borrow_mut()
        .pending
        .pop_front()
        .expect("no pending read to complete");
    deliver(&pending.dest, &pending.data);
    (pending.callback)(pending.result);
}

/// The result of one read, set by its callback.
type Completion = Rc<Cell<Option<i32>>>;

struct Fixture {
    type_: Type,
    state: Rc<RefCell<MockState>>,
    stream: Option<SharedDictionaryHeaderCheckerSourceStream>,
    histograms: Histograms,
    buffer: Rc<FillOnceIOBuffer>,
}

impl Fixture {
    fn new(type_: Type) -> Self {
        Self {
            type_,
            state: Rc::new(RefCell::new(MockState::default())),
            stream: None,
            histograms: Histograms::default(),
            buffer: Rc::new(FillOnceIOBuffer::new(OUTPUT_BUFFER_SIZE)),
        }
    }

    fn add_read(&mut self, data: &[u8], mode: Mode) {
        self.state.borrow_mut().reads.push_back(ScriptedRead {
            data: data.to_vec(),
            error: OK,
            mode,
        });
    }

    fn add_error(&mut self, error: i32, mode: Mode) {
        self.state.borrow_mut().reads.push_back(ScriptedRead {
            data: Vec::new(),
            error,
            mode,
        });
    }

    fn create_header_checker_source_stream(&mut self) {
        let upstream = MockSourceStream {
            state: Rc::clone(&self.state),
        };
        self.stream = Some(SharedDictionaryHeaderCheckerSourceStream::new(
            Box::new(upstream),
            self.type_,
            test_hash(),
            self.histograms.clone(),
        ));
    }

    /// Starts a read into the output buffer, with a callback that records the
    /// result.
    fn start_read(&mut self) -> (i32, Completion) {
        let completion: Completion = Rc::new(Cell::new(None));
        let recorded = Rc::clone(&completion);
        let dest: Rc<dyn IOBuffer> = self.buffer.clone();
        let stream = self.stream.as_mut().expect("stream was not created");
        let rv = stream.read(
            dest,
            OUTPUT_BUFFER_SIZE as i32,
            Box::new(move |result| recorded.set(Some(result))),
        );
        (rv, completion)
    }

    fn check_sync_read(&mut self, expected_result: i32) {
        let (rv, completion) = self.start_read();
        assert_eq!(rv, expected_result);
        assert_eq!(completion.get(), None, "the callback ran for a sync read");
    }

    fn check_async_read(&mut self, expected_result: i32, mock_stream_read_count: usize) {
        let (rv, completion) = self.start_read();
        assert_eq!(rv, ERR_IO_PENDING);
        assert_eq!(completion.get(), None);
        for _ in 0..mock_stream_read_count - 1 {
            complete_next_read(&self.state);
            assert_eq!(completion.get(), None);
        }
        complete_next_read(&self.state);
        assert_eq!(completion.get(), Some(expected_result));
    }

    fn complete_next_read(&self) {
        complete_next_read(&self.state);
    }

    fn expect_failure_reason(&self, sample: HeaderValidationFailureReason) {
        let name = histogram_name(self.type_);
        assert_eq!(self.histograms.samples(name), vec![sample as i64]);
        // Only the histogram of this type has a sample.
        let other = if name == BROTLI_HISTOGRAM {
            ZSTD_HISTOGRAM
        } else {
            BROTLI_HISTOGRAM
        };
        assert!(self.histograms.samples(other).is_empty());
    }

    fn expect_no_failure_reason(&self) {
        assert!(self.histograms.samples(BROTLI_HISTOGRAM).is_empty());
        assert!(self.histograms.samples(ZSTD_HISTOGRAM).is_empty());
    }

    /// The bytes that the output buffer holds, from the start.
    fn output(&self, len: usize) -> &[u8] {
        self.buffer.span().get(..len).unwrap_or(&[])
    }
}

#[test]
fn description() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_error(OK, Mode::Sync);
        f.create_header_checker_source_stream();
        assert_eq!(
            f.stream.as_ref().unwrap().description(),
            "SharedDictionaryHeaderCheckerSourceStream"
        );
    });
}

#[test]
fn may_have_more_bytes() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_error(OK, Mode::Sync);
        f.create_header_checker_source_stream();
        assert!(f.stream.as_ref().unwrap().may_have_more_bytes());
    });
}

#[test]
fn sync_read_error() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_error(ERR_FAILED, Mode::Sync);
        f.create_header_checker_source_stream();
        f.check_sync_read(ERR_FAILED);
        f.expect_no_failure_reason();
    });
}

#[test]
fn async_read_error() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_error(ERR_FAILED, Mode::Async);
        f.create_header_checker_source_stream();
        f.check_async_read(ERR_FAILED, 1);
        f.expect_no_failure_reason();
    });
}

#[test]
fn empty_stream_sync_complete() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_error(OK, Mode::Sync);
        f.create_header_checker_source_stream();
        f.check_sync_read(ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER);
        f.expect_failure_reason(HeaderValidationFailureReason::EmptyHeader);
    });
}

#[test]
fn empty_stream_async_complete_before_read() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_error(OK, Mode::Async);
        f.create_header_checker_source_stream();
        f.check_async_read(ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER, 1);
        f.expect_failure_reason(HeaderValidationFailureReason::EmptyHeader);
    });
}

#[test]
fn empty_stream_async_complete_after_read() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_error(OK, Mode::Async);
        f.create_header_checker_source_stream();
        f.complete_next_read();
        f.check_sync_read(ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER);
        f.expect_failure_reason(HeaderValidationFailureReason::EmptyHeader);
    });
}

#[test]
fn too_small_header_sync_data_sync_complete() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_read(&too_small_header(type_), Mode::Sync);
        f.add_error(OK, Mode::Sync);
        f.create_header_checker_source_stream();
        f.check_sync_read(ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER);
        f.expect_failure_reason(HeaderValidationFailureReason::IncompleteHeader);
    });
}

#[test]
fn too_small_header_sync_data_async_complete_before_read() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_read(&too_small_header(type_), Mode::Sync);
        f.add_error(OK, Mode::Async);
        f.create_header_checker_source_stream();
        f.complete_next_read();
        f.check_sync_read(ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER);
        f.expect_failure_reason(HeaderValidationFailureReason::IncompleteHeader);
    });
}

#[test]
fn too_small_header_sync_data_async_complete_after_read() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_read(&too_small_header(type_), Mode::Sync);
        f.add_error(OK, Mode::Async);
        f.create_header_checker_source_stream();
        f.check_async_read(ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER, 1);
        f.expect_failure_reason(HeaderValidationFailureReason::IncompleteHeader);
    });
}

#[test]
fn header_sync() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_read(&signature_and_hash(type_), Mode::Sync);
        f.add_read(TEST_BODY_DATA, Mode::Sync);
        f.add_error(OK, Mode::Sync);
        f.create_header_checker_source_stream();
        f.check_sync_read(TEST_BODY_DATA.len() as i32);
        assert_eq!(f.output(TEST_BODY_DATA.len()), TEST_BODY_DATA);
        f.check_sync_read(OK);
        f.expect_no_failure_reason();
    });
}

#[test]
fn header_splitted_sync() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_read(signature(type_), Mode::Sync);
        f.add_read(&TEST_HASH, Mode::Sync);
        f.add_read(TEST_BODY_DATA, Mode::Sync);
        f.add_error(OK, Mode::Sync);
        f.create_header_checker_source_stream();
        f.check_sync_read(TEST_BODY_DATA.len() as i32);
        assert_eq!(f.output(TEST_BODY_DATA.len()), TEST_BODY_DATA);
        f.check_sync_read(OK);
        f.expect_no_failure_reason();
    });
}

#[test]
fn header_async() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_read(&signature_and_hash(type_), Mode::Async);
        f.add_read(TEST_BODY_DATA, Mode::Async);
        f.add_error(OK, Mode::Async);
        f.create_header_checker_source_stream();
        f.check_async_read(TEST_BODY_DATA.len() as i32, 2);
        assert_eq!(f.output(TEST_BODY_DATA.len()), TEST_BODY_DATA);
        f.check_async_read(OK, 1);
        f.expect_no_failure_reason();
    });
}

#[test]
fn header_splitted_async() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_read(signature(type_), Mode::Async);
        f.add_read(&TEST_HASH, Mode::Async);
        f.add_read(TEST_BODY_DATA, Mode::Async);
        f.add_error(OK, Mode::Async);
        f.create_header_checker_source_stream();
        f.check_async_read(TEST_BODY_DATA.len() as i32, 3);
        assert_eq!(f.output(TEST_BODY_DATA.len()), TEST_BODY_DATA);
        f.check_async_read(OK, 1);
        f.expect_no_failure_reason();
    });
}

#[test]
fn wrong_signature_sync() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_read(wrong_signature(type_), Mode::Sync);
        f.add_read(&TEST_HASH, Mode::Sync);
        f.create_header_checker_source_stream();
        f.check_sync_read(ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER);
        f.expect_failure_reason(HeaderValidationFailureReason::SignatureMismatch);
    });
}

#[test]
fn wrong_signature_async() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_read(wrong_signature(type_), Mode::Async);
        f.add_read(&TEST_HASH, Mode::Async);
        f.create_header_checker_source_stream();
        f.check_async_read(ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER, 2);
        f.expect_failure_reason(HeaderValidationFailureReason::SignatureMismatch);
    });
}

#[test]
fn wrong_hash_sync() {
    for_each_type(|type_| {
        let mut wrong_hash = [0u8; 32];
        wrong_hash[0] = 0x01;
        let mut f = Fixture::new(type_);
        f.add_read(signature(type_), Mode::Sync);
        f.add_read(&wrong_hash, Mode::Sync);
        f.create_header_checker_source_stream();
        f.check_sync_read(ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER);
        f.expect_failure_reason(HeaderValidationFailureReason::DictionaryHashMismatch);
    });
}

#[test]
fn wrong_hash_async() {
    for_each_type(|type_| {
        let mut wrong_hash = [0u8; 32];
        wrong_hash[0] = 0x01;
        let mut f = Fixture::new(type_);
        f.add_read(signature(type_), Mode::Async);
        f.add_read(&wrong_hash, Mode::Async);
        f.create_header_checker_source_stream();
        f.check_async_read(ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER, 2);
        f.expect_failure_reason(HeaderValidationFailureReason::DictionaryHashMismatch);
    });
}

#[test]
fn repeated_read_after_failure_records_reason_once() {
    for_each_type(|type_| {
        let mut f = Fixture::new(type_);
        f.add_read(wrong_signature(type_), Mode::Async);
        f.add_read(&TEST_HASH, Mode::Async);
        f.create_header_checker_source_stream();
        f.check_async_read(ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER, 2);
        f.expect_failure_reason(HeaderValidationFailureReason::SignatureMismatch);
        f.check_sync_read(ERR_UNEXPECTED_CONTENT_DICTIONARY_HEADER);
        f.expect_failure_reason(HeaderValidationFailureReason::SignatureMismatch);
    });
}

#[test]
fn failure_reason_values_are_stable() {
    // The values are persisted to logs, so they must not change.
    assert_eq!(HeaderValidationFailureReason::EmptyHeader as i32, 0);
    assert_eq!(HeaderValidationFailureReason::IncompleteHeader as i32, 1);
    assert_eq!(HeaderValidationFailureReason::SignatureMismatch as i32, 2);
    assert_eq!(
        HeaderValidationFailureReason::DictionaryHashMismatch as i32,
        3
    );
    assert_eq!(
        HeaderValidationFailureReason::MAX_VALUE,
        HeaderValidationFailureReason::DictionaryHashMismatch
    );
}
