// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `content/browser/loader/merkle_integrity_source_stream_unittest.cc`.
//!
//! Each test runs once for each of the eight parameter sets of the C++
//! `INSTANTIATE_TEST_SUITE_P`. The upstream is a fake `MockSourceStream`.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::strings::base64_decode;
use crypto_s1::reference::ReferencePrimitives;
use net_base_s2::net_error_list::{
    Error, ERR_CONTENT_DECODING_FAILED, ERR_FAILED, ERR_IO_PENDING, ERR_UNEXPECTED, OK,
};
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer};
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;

use crate::merkle_integrity_source_stream::create_source_stream;

const K_BIG_BUFFER_SIZE: usize = 4096;
const K_SMALL_BUFFER_SIZE: usize = 1;

const MI_EMPTY_BODY: &str = "mi-sha256-03=bjQLnP+zepicpUTmu3gKLHiQHT+zNzh2hRGjBhevoB0=";
const MI_SINGLE_RECORD: &str = "mi-sha256-03=dcRDgR2GM35DluAV13PzgnG6+pvQwPywfFvAu1UeFrs=";
const MI_MULTIPLE_RECORDS: &str = "mi-sha256-03=IVa9shfs0nyKEhHqtB3WVNANJ2Njm5KjQLjRtnbkYJ4=";
const MI_WHOLE_NUMBER_OF_RECORDS: &str =
    "mi-sha256-03=L2vdwBplKvIr0ZPkcuskWZfEVDgVdHa6aD363UpKuZs=";

/// `net::MockSourceStream::Mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Sync,
    Async,
}

/// `MerkleIntegrityTestParam`.
#[derive(Clone, Copy, Debug)]
struct Param {
    buffer_size: usize,
    mode: Mode,
    /// `ReadResultType::ONE_BYTE_AT_A_TIME`.
    one_byte_at_a_time: bool,
}

/// The eight instantiations, in the order of the C++ `::testing::Values`.
const PARAMS: [Param; 8] = [
    Param {
        buffer_size: K_BIG_BUFFER_SIZE,
        mode: Mode::Sync,
        one_byte_at_a_time: false,
    },
    Param {
        buffer_size: K_SMALL_BUFFER_SIZE,
        mode: Mode::Sync,
        one_byte_at_a_time: false,
    },
    Param {
        buffer_size: K_BIG_BUFFER_SIZE,
        mode: Mode::Async,
        one_byte_at_a_time: false,
    },
    Param {
        buffer_size: K_SMALL_BUFFER_SIZE,
        mode: Mode::Async,
        one_byte_at_a_time: false,
    },
    Param {
        buffer_size: K_BIG_BUFFER_SIZE,
        mode: Mode::Sync,
        one_byte_at_a_time: true,
    },
    Param {
        buffer_size: K_SMALL_BUFFER_SIZE,
        mode: Mode::Sync,
        one_byte_at_a_time: true,
    },
    Param {
        buffer_size: K_BIG_BUFFER_SIZE,
        mode: Mode::Async,
        one_byte_at_a_time: true,
    },
    Param {
        buffer_size: K_SMALL_BUFFER_SIZE,
        mode: Mode::Async,
        one_byte_at_a_time: true,
    },
];

/// A read result queued in the mock.
struct QueuedResult {
    data: Vec<u8>,
    error: Error,
    mode: Mode,
}

/// A read that waits for `complete_next_read`: its buffer, its result and its
/// callback.
type PendingRead = (Rc<dyn IOBuffer>, QueuedResult, Box<dyn FnOnce(i32)>);

/// The state of `MockSourceStream`, shared with the test.
#[derive(Default)]
struct MockState {
    results: VecDeque<QueuedResult>,
    one_byte_at_a_time: bool,
    pending: Option<PendingRead>,
}

/// `net::MockSourceStream`: returns the queued results in order. An `Async`
/// result waits until `complete_next_read` is called.
struct MockSourceStream {
    state: Rc<RefCell<MockState>>,
}

/// Stores `result`'s data in `dest` and returns the result of the read.
fn deliver(dest: &dyn IOBuffer, result: &QueuedResult) -> i32 {
    assert!(
        dest.fill(&result.data),
        "the read buffer is too small or filled"
    );
    if result.error == OK {
        i32::try_from(result.data.len()).unwrap_or(i32::MAX)
    } else {
        result.error
    }
}

impl SourceStream for MockSourceStream {
    fn stream_type(&self) -> SourceStreamType {
        SourceStreamType::None
    }

    fn read(
        &mut self,
        dest_buffer: Rc<dyn IOBuffer>,
        _buffer_size: i32,
        callback: Box<dyn FnOnce(i32)>,
    ) -> i32 {
        let mut state = self.state.borrow_mut();
        assert!(state.pending.is_none(), "a read is already waiting");
        let Some(result) = state.results.pop_front() else {
            return ERR_UNEXPECTED;
        };
        if result.mode == Mode::Async {
            state.pending = Some((dest_buffer, result, callback));
            return ERR_IO_PENDING;
        }
        deliver(dest_buffer.as_ref(), &result)
    }

    fn description(&self) -> String {
        String::new()
    }

    fn may_have_more_bytes(&self) -> bool {
        !self.state.borrow().results.is_empty()
    }
}

/// `CompleteNextRead`: finishes the waiting read and calls its callback. The
/// state is not borrowed while the callback runs.
fn complete_next_read(state: &Rc<RefCell<MockState>>) {
    let pending = state.borrow_mut().pending.take();
    if let Some((dest, result, callback)) = pending {
        let rv = deliver(dest.as_ref(), &result);
        callback(rv);
    }
}

/// One test run with one parameter set: the stream, its fake upstream and the
/// `MockSourceStream` handle the test keeps.
struct Harness {
    param: Param,
    state: Rc<RefCell<MockState>>,
    stream: Box<dyn SourceStream>,
}

impl Harness {
    /// `Init`: the stream for the `Digest` header value `mi_header_value`.
    fn new(param: Param, mi_header_value: &str) -> Self {
        let state = Rc::new(RefCell::new(MockState {
            one_byte_at_a_time: param.one_byte_at_a_time,
            ..MockState::default()
        }));
        let source = MockSourceStream {
            state: Rc::clone(&state),
        };
        let stream = create_source_stream(
            mi_header_value.as_bytes(),
            Box::new(source),
            Rc::new(ReferencePrimitives),
        );
        Self {
            param,
            state,
            stream: Box::new(stream),
        }
    }

    /// `AddReadResult`. With one byte at a time, each byte is its own result.
    fn add_read_result(&self, data: &[u8], error: Error) {
        let mut state = self.state.borrow_mut();
        if !data.is_empty() && state.one_byte_at_a_time {
            for byte in data {
                state.results.push_back(QueuedResult {
                    data: vec![*byte],
                    error,
                    mode: self.param.mode,
                });
            }
            return;
        }
        state.results.push_back(QueuedResult {
            data: data.to_vec(),
            error,
            mode: self.param.mode,
        });
    }

    /// `CompleteReadsIfAsync`.
    fn complete_reads_if_async(&self, previous_result: i32, result: &Cell<Option<i32>>) -> i32 {
        if self.param.mode == Mode::Async {
            assert_eq!(ERR_IO_PENDING, previous_result);
            while self.state.borrow().pending.is_some() {
                complete_next_read(&self.state);
            }
            return result.get().unwrap_or(ERR_UNEXPECTED);
        }
        previous_result
    }

    /// `ReadStream`: reads until an error occurs or the EOF is reached. On an
    /// error, returns the error code. At EOF, returns the number of bytes read
    /// and appends the data read to `output`.
    fn read_stream(&mut self, output: &mut Vec<u8>) -> i32 {
        let mut bytes_read = 0;
        loop {
            let buffer = Rc::new(FillOnceIOBuffer::new(self.param.buffer_size));
            let dest: Rc<dyn IOBuffer> = buffer.clone();
            let result = Rc::new(Cell::new(None));
            let result_for_callback = Rc::clone(&result);
            let mut rv = self.stream.read(
                dest,
                i32::try_from(self.param.buffer_size).unwrap_or(i32::MAX),
                Box::new(move |rv| result_for_callback.set(Some(rv))),
            );
            if rv == ERR_IO_PENDING {
                rv = self.complete_reads_if_async(rv, &result);
            }
            if rv == OK {
                break;
            }
            if rv < OK {
                return rv;
            }
            let Ok(count) = usize::try_from(rv) else {
                return ERR_UNEXPECTED;
            };
            bytes_read += rv;
            output.extend_from_slice(&buffer.span()[..count]);
        }
        bytes_read
    }
}

/// `Base64Decode` of the test, with the size check of the C++ helper.
fn base64(text: &str) -> Vec<u8> {
    let decoded = base64_decode(text).unwrap_or_default();
    assert_eq!(32, decoded.len());
    decoded
}

/// Runs `body` once for each parameter set.
fn for_each_param(mut body: impl FnMut(Param)) {
    for param in PARAMS {
        body(param);
    }
}

/// Runs one stream over `reads` and returns the result and the output.
fn run(param: Param, header: &str, reads: &[(Vec<u8>, Error)]) -> (i32, Vec<u8>) {
    let mut harness = Harness::new(param, header);
    for (data, error) in reads {
        harness.add_read_result(data, *error);
    }
    let mut output = Vec::new();
    let rv = harness.read_stream(&mut output);
    (rv, output)
}

const RECORD_SIZE_41: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 41];
const RECORD_SIZE_16: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 16];
const WATERMELON: &[u8] = b"When I grow up, I want to be a watermelon";
const WATERMELON_EXCLAMATION: &[u8] = b"When I grow up, I want to be a watermelon!";
const WATERMELON_EMOJI: &[u8] = b"When I grow up, I want to be a watermelon!! \xf0\x9f\x8d\x89";
const WATERMELON_TRUNCATED: &[u8] = b"When I grow up, I want to be a w";

fn no_data() -> Vec<u8> {
    Vec::new()
}

/// Reads that end at a clean EOF, as the C++ tests add them.
fn eof() -> (Vec<u8>, Error) {
    (no_data(), OK)
}

fn ok(data: &[u8]) -> (Vec<u8>, Error) {
    (data.to_vec(), OK)
}

#[test]
fn empty_stream() {
    for_each_param(|p| {
        let (result, _) = run(p, MI_EMPTY_BODY, &[eof()]);
        assert_eq!(OK, result);
    });
}

#[test]
fn empty_stream_wrong_hash() {
    for_each_param(|p| {
        let (result, _) = run(p, MI_SINGLE_RECORD, &[eof()]);
        assert_eq!(ERR_CONTENT_DECODING_FAILED, result);
    });
}

#[test]
fn too_short_mi_header() {
    for_each_param(|p| {
        let (result, _) = run(p, "z", &[eof()]);
        assert_eq!(ERR_CONTENT_DECODING_FAILED, result);
    });
}

#[test]
fn malformed_mi_header() {
    for_each_param(|p| {
        let (result, _) = run(p, "invalid-MI-header-value", &[eof()]);
        assert_eq!(ERR_CONTENT_DECODING_FAILED, result);
    });
}

#[test]
fn wrong_mi_attribute_name() {
    for_each_param(|p| {
        let (result, _) = run(
            p,
            "mi-sha256-01=bjQLnP+zepicpUTmu3gKLHiQHT+zNzh2hRGjBhevoB0=",
            &[eof()],
        );
        assert_eq!(ERR_CONTENT_DECODING_FAILED, result);
    });
}

#[test]
fn hash_too_short() {
    for_each_param(|p| {
        let (result, _) = run(
            p,
            "mi-sha256-03=bjQLnP+zepicpUTmu3gKLHiQHT+zNzh2hRGjBhevoA==",
            &[eof()],
        );
        assert_eq!(ERR_CONTENT_DECODING_FAILED, result);
    });
}

#[test]
fn hash_too_long() {
    for_each_param(|p| {
        let (result, _) = run(
            p,
            "mi-sha256-03=bjQLnP+zepicpUTmu3gKLHiQHT+zNzh2hRGjBhevoB0A",
            &[eof()],
        );
        assert_eq!(ERR_CONTENT_DECODING_FAILED, result);
    });
}

#[test]
fn record_size_only() {
    for_each_param(|p| {
        let (result, _) = run(p, MI_EMPTY_BODY, &[ok(&[0, 0, 0, 0, 0, 0, 0, 10]), eof()]);
        assert_eq!(ERR_CONTENT_DECODING_FAILED, result);
    });
}

#[test]
fn truncated_record_size() {
    for_each_param(|p| {
        let (result, _) = run(p, MI_EMPTY_BODY, &[ok(&[0, 0, 0, 0, 0, 0, 1]), eof()]);
        assert_eq!(ERR_CONTENT_DECODING_FAILED, result);
    });
}

#[test]
fn record_size_only_wrong_hash() {
    for_each_param(|p| {
        let (result, _) = run(
            p,
            MI_SINGLE_RECORD,
            &[ok(&[0, 0, 0, 0, 0, 0, 0, 10]), eof()],
        );
        assert_eq!(ERR_CONTENT_DECODING_FAILED, result);
    });
}

#[test]
fn record_size_huge() {
    for_each_param(|p| {
        // 2^64 - 1 is far too large.
        let (result, _) = run(
            p,
            MI_EMPTY_BODY,
            &[ok(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff])],
        );
        assert_eq!(ERR_CONTENT_DECODING_FAILED, result);
    });
}

#[test]
fn record_size_too_big() {
    for_each_param(|p| {
        // 2^16 + 1 just exceeds the limit.
        let (result, _) = run(
            p,
            MI_EMPTY_BODY,
            &[ok(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40, 0x01])],
        );
        assert_eq!(ERR_CONTENT_DECODING_FAILED, result);
    });
}

#[test]
fn record_size_zero() {
    for_each_param(|p| {
        // Zero is not a valid record size.
        let (result, _) = run(
            p,
            MI_EMPTY_BODY,
            &[ok(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00])],
        );
        assert_eq!(ERR_CONTENT_DECODING_FAILED, result);
    });
}

#[test]
fn single_record() {
    for_each_param(|p| {
        let (rv, output) = run(
            p,
            MI_SINGLE_RECORD,
            &[ok(&RECORD_SIZE_41), ok(WATERMELON), eof()],
        );
        assert_eq!(i32::try_from(WATERMELON.len()).unwrap_or(-1), rv);
        assert_eq!(WATERMELON, output.as_slice());
    });
}

#[test]
fn single_record_wrong_hash() {
    for_each_param(|p| {
        let (rv, output) = run(
            p,
            MI_EMPTY_BODY,
            &[ok(&RECORD_SIZE_41), ok(WATERMELON), eof()],
        );
        assert_eq!(ERR_CONTENT_DECODING_FAILED, rv);
        assert_eq!(0, output.len());
    });
}

#[test]
fn single_record_too_large() {
    for_each_param(|p| {
        let (rv, output) = run(
            p,
            MI_SINGLE_RECORD,
            &[ok(&[0, 0, 0, 0, 0, 0, 0, 40]), ok(WATERMELON), eof()],
        );
        assert_eq!(ERR_CONTENT_DECODING_FAILED, rv);
        assert!(output.is_empty());
    });
}

/// The two records of `MI_MULTIPLE_RECORDS` and their hashes.
const MULTIPLE_HASH_1: &str = "OElbplJlPK+Rv6JNK6p5/515IaoPoZo+2elWL7OQ60A=";
const MULTIPLE_HASH_2: &str = "iPMpmgExHPrbEX3/RvwP4d16fWlK4l++p75PUu/KyN0=";

#[test]
fn multiple_records() {
    for_each_param(|p| {
        let (rv, output) = run(
            p,
            MI_MULTIPLE_RECORDS,
            &[
                ok(&RECORD_SIZE_16),
                ok(&WATERMELON[..16]),
                ok(&base64(MULTIPLE_HASH_1)),
                ok(&WATERMELON[16..32]),
                ok(&base64(MULTIPLE_HASH_2)),
                ok(&WATERMELON[32..]),
                eof(),
            ],
        );
        assert_eq!(i32::try_from(WATERMELON.len()).unwrap_or(-1), rv);
        assert_eq!(WATERMELON, output.as_slice());
    });
}

#[test]
fn multiple_records_all_at_once() {
    for_each_param(|p| {
        let mut body = Vec::new();
        body.extend_from_slice(&RECORD_SIZE_16);
        body.extend_from_slice(&WATERMELON[..16]);
        body.extend_from_slice(&base64(MULTIPLE_HASH_1));
        body.extend_from_slice(&WATERMELON[16..32]);
        body.extend_from_slice(&base64(MULTIPLE_HASH_2));
        body.extend_from_slice(&WATERMELON[32..]);
        let (rv, output) = run(p, MI_MULTIPLE_RECORDS, &[ok(&body), eof()]);
        assert_eq!(i32::try_from(WATERMELON.len()).unwrap_or(-1), rv);
        assert_eq!(WATERMELON, output.as_slice());
    });
}

#[test]
fn multiple_records_wrong_last_record_hash() {
    for_each_param(|p| {
        let (rv, output) = run(
            p,
            MI_MULTIPLE_RECORDS,
            &[
                ok(&RECORD_SIZE_16),
                ok(&WATERMELON_EXCLAMATION[..16]),
                ok(&base64(MULTIPLE_HASH_1)),
                ok(&WATERMELON_EXCLAMATION[16..32]),
                ok(&base64(MULTIPLE_HASH_2)),
                ok(&WATERMELON_EXCLAMATION[32..]),
                eof(),
            ],
        );
        assert_eq!(ERR_CONTENT_DECODING_FAILED, rv);
        assert_eq!(&WATERMELON_EXCLAMATION[..32], output.as_slice());
    });
}

#[test]
fn multiple_records_wrong_first_record_hash() {
    for_each_param(|p| {
        let (rv, output) = run(
            p,
            MI_EMPTY_BODY,
            &[
                ok(&RECORD_SIZE_16),
                ok(&WATERMELON_EXCLAMATION[..16]),
                ok(&base64(MULTIPLE_HASH_1)),
            ],
        );
        assert_eq!(ERR_CONTENT_DECODING_FAILED, rv);
        assert!(output.is_empty());
    });
}

#[test]
fn trailing_net_error() {
    for_each_param(|p| {
        let (rv, output) = run(
            p,
            MI_MULTIPLE_RECORDS,
            &[
                ok(&RECORD_SIZE_16),
                ok(&WATERMELON[..16]),
                ok(&base64(MULTIPLE_HASH_1)),
                ok(&WATERMELON[16..32]),
                ok(&base64(MULTIPLE_HASH_2)),
                ok(&WATERMELON[32..]),
                (no_data(), ERR_FAILED),
            ],
        );
        assert_eq!(ERR_FAILED, rv);
        // MerkleIntegritySourceStream cannot read the last record without a
        // clean EOF to denote its end.
        assert_eq!(&WATERMELON[..32], output.as_slice());
    });
}

#[test]
fn truncated() {
    for_each_param(|p| {
        let (rv, output) = run(
            p,
            MI_MULTIPLE_RECORDS,
            &[
                ok(&RECORD_SIZE_16),
                ok(&WATERMELON_TRUNCATED[..16]),
                ok(&base64(MULTIPLE_HASH_1)),
                ok(&WATERMELON_TRUNCATED[16..32]),
                ok(&base64(MULTIPLE_HASH_2)),
                // `MULTIPLE_HASH_2` is the hash of "atermelon", but this stream
                // ends early. Decoding thus should fail.
                eof(),
            ],
        );
        assert_eq!(ERR_CONTENT_DECODING_FAILED, rv);
        assert_eq!(WATERMELON_TRUNCATED, output.as_slice());
    });
}

#[test]
fn empty_final_record() {
    for_each_param(|p| {
        let (rv, output) = run(
            p,
            "mi-sha256-03=JJnIuaOEc2247K9V88VQAQy1GJuQ6ylaVM7mG69QkE4=",
            &[
                ok(&RECORD_SIZE_16),
                ok(&WATERMELON_EMOJI[..16]),
                ok(&base64("hhJEKpkbuZoWUjzBPAZxMUN2DXdJ6epkS0McZh77IXo=")),
                ok(&WATERMELON_EMOJI[16..32]),
                ok(&base64("RKTTVSMiH3bkxUQKreVATPL1KUd5eqRdmDgRQcZq/80=")),
                ok(&WATERMELON_EMOJI[32..48]),
                ok(&base64("bjQLnP+zepicpUTmu3gKLHiQHT+zNzh2hRGjBhevoB0=")),
                eof(),
            ],
        );
        assert_eq!(ERR_CONTENT_DECODING_FAILED, rv);
        assert_eq!(WATERMELON_EMOJI, output.as_slice());
    });
}

#[test]
fn whole_number_of_records() {
    for_each_param(|p| {
        let (rv, output) = run(
            p,
            MI_WHOLE_NUMBER_OF_RECORDS,
            &[
                ok(&RECORD_SIZE_16),
                ok(&WATERMELON_EMOJI[..16]),
                ok(&base64("2s+MNG6NrTt556s//HYnQTjG3WOktEcXZ61O8mzG9f4=")),
                ok(&WATERMELON_EMOJI[16..32]),
                ok(&base64("qa/cQSMjFyZsm0cnYG4H6LqwOM/hzMSclK6I8iVoZYQ=")),
                ok(&WATERMELON_EMOJI[32..48]),
                eof(),
            ],
        );
        assert_eq!(i32::try_from(WATERMELON_EMOJI.len()).unwrap_or(-1), rv);
        assert_eq!(WATERMELON_EMOJI, output.as_slice());
    });
}

#[test]
fn whole_number_of_records_all_at_once() {
    for_each_param(|p| {
        let mut body = Vec::new();
        body.extend_from_slice(&RECORD_SIZE_16);
        body.extend_from_slice(&WATERMELON_EMOJI[..16]);
        body.extend_from_slice(&base64("2s+MNG6NrTt556s//HYnQTjG3WOktEcXZ61O8mzG9f4="));
        body.extend_from_slice(&WATERMELON_EMOJI[16..32]);
        body.extend_from_slice(&base64("qa/cQSMjFyZsm0cnYG4H6LqwOM/hzMSclK6I8iVoZYQ="));
        body.extend_from_slice(&WATERMELON_EMOJI[32..48]);
        let (rv, output) = run(p, MI_WHOLE_NUMBER_OF_RECORDS, &[ok(&body), eof()]);
        assert_eq!(i32::try_from(WATERMELON_EMOJI.len()).unwrap_or(-1), rv);
        assert_eq!(WATERMELON_EMOJI, output.as_slice());
    });
}
