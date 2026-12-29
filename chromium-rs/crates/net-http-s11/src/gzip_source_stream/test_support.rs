// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Test helpers for the gzip filter: a decoder that stands in for zlib, an
//! encoder that writes the framing of `CompressGzip`, and the mock upstream
//! stream of `net/filter/mock_source_stream`.
//!
//! The test decoder reads stored and fixed-Huffman blocks, and the zlib
//! wrapper with its Adler-32. These are the only blocks that the tests use, so
//! a dynamic-Huffman block panics. The encoder writes stored blocks only, so
//! its bytes differ from zlib's. The tests check the decoded bytes and the
//! return codes, not the compressed bytes.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;

use chromium_base::time::{Clock, Time, TimeDelta, TimeTicks};
use net_base_s2::net_error_list::{Error, ERR_IO_PENDING, ERR_UNEXPECTED, OK};
use net_base_s3::completion_once_callback::CompletionOnceCallback;
use net_base_s4::io_buffer::{FillOnceIOBuffer, IOBuffer};
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;

use crate::gzip_source_stream::{
    Inflate, InflateFactory, InflateStep, Z_DATA_ERROR, Z_OK, Z_STREAM_END,
};

/// The gzip header that `CompressGzip` writes: no mtime, no name, OS unknown.
const GZIP_HEADER: [u8; 10] = [0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff];

/// The largest payload of a stored block.
const MAX_STORED_BLOCK: usize = 65_535;

const LEN_BASE: [usize; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const LEN_EXTRA: [u32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE: [usize; 30] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577,
];
const DIST_EXTRA: [u32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];

/// A decoding step that needs no more input than it was given.
enum Decode<T> {
    Ok(T),
    NeedInput,
    Invalid,
}

/// Where the decoder is in the stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// The zlib header, two bytes.
    Header,
    /// The three bits of a block header.
    BlockHeader,
    /// The payload of a stored block that has this many bytes left.
    Stored { remaining: usize, last: bool },
    /// The symbols of a fixed-Huffman block.
    Fixed { last: bool },
    /// The rest of a back-reference of `remaining` bytes at `dist`.
    Copy {
        dist: usize,
        remaining: usize,
        last: bool,
    },
    /// The Adler-32 after the last block, of a zlib stream.
    Checksum,
    /// The end of the stream has been reached.
    Ended,
}

/// The result of one step of the decoder.
enum Step {
    /// The step wrote this many bytes of output, possibly none.
    Wrote(usize),
    /// The step needs more bytes of input.
    NeedInput,
    /// The data is not valid, and the step returns this zlib code.
    Error(i32),
}

/// A decoder of raw deflate, or of a zlib stream when `zlib` is set.
///
/// It keeps the bytes it was given in `input`, and it decodes from them one
/// step at a time. A step that needs a byte that is not there yet waits, so
/// the decoder takes the input one byte at a time, and it consumes only the
/// bytes it needs. Like zlib, it writes output only as far as the caller's
/// buffer allows, and it keeps the rest of a back-reference for the next call.
pub struct TestInflate {
    zlib: bool,
    input: Vec<u8>,
    bit_pos: usize,
    history: Vec<u8>,
    state: State,
    error: Option<i32>,
}

impl TestInflate {
    /// Creates a decoder. `zlib` expects the two-byte zlib header and the
    /// Adler-32 checksum, as `inflateInit` does. Otherwise the stream is raw
    /// deflate, as `inflateInit2` with `-MAX_WBITS` gives.
    pub fn new(zlib: bool) -> Self {
        Self {
            zlib,
            input: Vec::new(),
            bit_pos: 0,
            history: Vec::new(),
            state: if zlib {
                State::Header
            } else {
                State::BlockHeader
            },
            error: None,
        }
    }

    /// The `n` bits from bit position `pos`, least significant bit first, or
    /// `None` if the input does not have them yet.
    fn bits(&self, pos: usize, n: u32) -> Option<u32> {
        let mut value = 0u32;
        for i in 0..n {
            let p = pos + i as usize;
            let byte = *self.input.get(p / 8)?;
            let bit = u32::from((byte >> (p % 8)) & 1);
            value |= bit << i;
        }
        Some(value)
    }

    /// The bit position rounded up to a byte boundary.
    fn aligned(pos: usize) -> usize {
        pos.div_ceil(8) * 8
    }

    /// The state after the last block: the checksum of a zlib stream, or the end
    /// of a raw stream.
    fn after_last_block(&self) -> State {
        if self.zlib {
            State::Checksum
        } else {
            State::Ended
        }
    }

    /// Reads one literal/length symbol of the fixed Huffman code, whose codes
    /// are read most significant bit first. Returns the symbol and the position
    /// after it.
    fn fixed_literal(&self, pos: usize) -> Decode<(u32, usize)> {
        let mut code = 0u32;
        for len in 1..=9u32 {
            let Some(bit) = self.bits(pos + len as usize - 1, 1) else {
                return Decode::NeedInput;
            };
            code = (code << 1) | bit;
            let symbol = match (len, code) {
                (7, 0..=23) => Some(256 + code),
                (8, 48..=191) => Some(code - 48),
                (8, 192..=199) => Some(280 + code - 192),
                (9, 400..=511) => Some(144 + code - 400),
                _ => None,
            };
            if let Some(symbol) = symbol {
                return Decode::Ok((symbol, pos + len as usize));
            }
        }
        Decode::Invalid
    }

    /// Reads one distance symbol of the fixed Huffman code: five bits, most
    /// significant first.
    fn fixed_distance(&self, pos: usize) -> Decode<(u32, usize)> {
        let mut code = 0u32;
        for i in 0..5usize {
            let Some(bit) = self.bits(pos + i, 1) else {
                return Decode::NeedInput;
            };
            code = (code << 1) | bit;
        }
        Decode::Ok((code, pos + 5))
    }

    /// Runs one step. Output goes to the start of `out`, which is not empty.
    fn step(&mut self, out: &mut [u8]) -> Step {
        match self.state {
            State::Header => {
                if self.input.len() < 2 {
                    return Step::NeedInput;
                }
                let (cmf, flg) = (self.input[0], self.input[1]);
                let check = (u16::from(cmf) << 8) | u16::from(flg);
                if cmf & 0x0f != 8 || cmf >> 4 > 7 || check % 31 != 0 || flg & 0x20 != 0 {
                    return Step::Error(Z_DATA_ERROR);
                }
                self.bit_pos = 16;
                self.state = State::BlockHeader;
                Step::Wrote(0)
            }
            State::BlockHeader => {
                let Some(header) = self.bits(self.bit_pos, 3) else {
                    return Step::NeedInput;
                };
                let last = header & 1 == 1;
                match header >> 1 {
                    0 => {
                        // A stored block starts at a byte boundary, with LEN
                        // and NLEN.
                        let byte = Self::aligned(self.bit_pos + 3) / 8;
                        if self.input.len() < byte + 4 {
                            return Step::NeedInput;
                        }
                        let len = u16::from_le_bytes([self.input[byte], self.input[byte + 1]]);
                        let nlen = u16::from_le_bytes([self.input[byte + 2], self.input[byte + 3]]);
                        if nlen != !len {
                            return Step::Error(Z_DATA_ERROR);
                        }
                        self.bit_pos = (byte + 4) * 8;
                        self.state = State::Stored {
                            remaining: usize::from(len),
                            last,
                        };
                        Step::Wrote(0)
                    }
                    1 => {
                        self.bit_pos += 3;
                        self.state = State::Fixed { last };
                        Step::Wrote(0)
                    }
                    2 => panic!("the test inflate does not decode dynamic Huffman blocks"),
                    _ => Step::Error(Z_DATA_ERROR),
                }
            }
            State::Stored { remaining, last } => {
                if remaining == 0 {
                    self.state = if last {
                        self.after_last_block()
                    } else {
                        State::BlockHeader
                    };
                    return Step::Wrote(0);
                }
                let byte = self.bit_pos / 8;
                let available = self.input.len().saturating_sub(byte);
                if available == 0 {
                    return Step::NeedInput;
                }
                let n = remaining.min(out.len()).min(available);
                out[..n].copy_from_slice(&self.input[byte..byte + n]);
                self.history.extend_from_slice(&out[..n]);
                self.bit_pos += 8 * n;
                let left = remaining - n;
                self.state = if left > 0 {
                    State::Stored {
                        remaining: left,
                        last,
                    }
                } else if last {
                    self.after_last_block()
                } else {
                    State::BlockHeader
                };
                Step::Wrote(n)
            }
            State::Fixed { last } => {
                let (symbol, next) = match self.fixed_literal(self.bit_pos) {
                    Decode::Ok(found) => found,
                    Decode::NeedInput => return Step::NeedInput,
                    Decode::Invalid => return Step::Error(Z_DATA_ERROR),
                };
                match symbol {
                    0..=255 => {
                        out[0] = symbol as u8;
                        self.history.push(symbol as u8);
                        self.bit_pos = next;
                        Step::Wrote(1)
                    }
                    256 => {
                        self.bit_pos = next;
                        self.state = if last {
                            self.after_last_block()
                        } else {
                            State::BlockHeader
                        };
                        Step::Wrote(0)
                    }
                    257..=285 => {
                        let index = (symbol - 257) as usize;
                        let extra = LEN_EXTRA[index];
                        let Some(len_extra) = self.bits(next, extra) else {
                            return Step::NeedInput;
                        };
                        let length = LEN_BASE[index] + len_extra as usize;
                        let dist_pos = next + extra as usize;
                        let (dist_code, after_code) = match self.fixed_distance(dist_pos) {
                            Decode::Ok(found) => found,
                            Decode::NeedInput => return Step::NeedInput,
                            Decode::Invalid => return Step::Error(Z_DATA_ERROR),
                        };
                        let Some(&dist_base) = DIST_BASE.get(dist_code as usize) else {
                            return Step::Error(Z_DATA_ERROR);
                        };
                        let dist_extra = DIST_EXTRA[dist_code as usize];
                        let Some(dist_bits) = self.bits(after_code, dist_extra) else {
                            return Step::NeedInput;
                        };
                        let dist = dist_base + dist_bits as usize;
                        if dist > self.history.len() {
                            return Step::Error(Z_DATA_ERROR);
                        }
                        self.bit_pos = after_code + dist_extra as usize;
                        self.state = State::Copy {
                            dist,
                            remaining: length,
                            last,
                        };
                        Step::Wrote(0)
                    }
                    // Symbols 286 and 287 are not used.
                    _ => Step::Error(Z_DATA_ERROR),
                }
            }
            State::Copy {
                dist,
                remaining,
                last,
            } => {
                let n = remaining.min(out.len());
                for slot in out[..n].iter_mut() {
                    let byte = self.history[self.history.len() - dist];
                    *slot = byte;
                    self.history.push(byte);
                }
                let left = remaining - n;
                self.state = if left > 0 {
                    State::Copy {
                        dist,
                        remaining: left,
                        last,
                    }
                } else {
                    State::Fixed { last }
                };
                Step::Wrote(n)
            }
            State::Checksum => {
                let byte = Self::aligned(self.bit_pos) / 8;
                if self.input.len() < byte + 4 {
                    return Step::NeedInput;
                }
                let expected = u32::from_be_bytes([
                    self.input[byte],
                    self.input[byte + 1],
                    self.input[byte + 2],
                    self.input[byte + 3],
                ]);
                if adler32(&self.history) != expected {
                    return Step::Error(Z_DATA_ERROR);
                }
                self.bit_pos = (byte + 4) * 8;
                self.state = State::Ended;
                Step::Wrote(0)
            }
            State::Ended => Step::Wrote(0),
        }
    }
}

impl Inflate for TestInflate {
    fn inflate(&mut self, input: &[u8], output: &mut [u8]) -> InflateStep {
        if let Some(ret) = self.error {
            return InflateStep {
                ret,
                consumed: 0,
                produced: 0,
            };
        }
        let mut consumed = 0usize;
        let mut produced = 0usize;
        loop {
            if self.state == State::Ended {
                return InflateStep {
                    ret: Z_STREAM_END,
                    consumed,
                    produced,
                };
            }
            if produced == output.len() {
                return InflateStep {
                    ret: Z_OK,
                    consumed,
                    produced,
                };
            }
            match self.step(&mut output[produced..]) {
                Step::Wrote(n) => produced += n,
                Step::Error(ret) => {
                    self.error = Some(ret);
                    return InflateStep {
                        ret,
                        consumed,
                        produced,
                    };
                }
                Step::NeedInput => {
                    let Some(&byte) = input.get(consumed) else {
                        return InflateStep {
                            ret: Z_OK,
                            consumed,
                            produced,
                        };
                    };
                    self.input.push(byte);
                    consumed += 1;
                }
            }
        }
    }

    fn reset(&mut self) -> i32 {
        *self = Self::new(self.zlib);
        Z_OK
    }
}

/// `Adler-32` of `data`, as RFC 1950 defines it.
pub fn adler32(data: &[u8]) -> u32 {
    const MOD: u32 = 65_521;
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in data {
        a = (a + u32::from(byte)) % MOD;
        b = (b + a) % MOD;
    }
    (b << 16) | a
}

/// CRC-32 of `data`, as RFC 1952 defines it.
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xedb8_8320 & mask);
        }
    }
    !crc
}

/// Frames `source` as gzip (`gzip_framing`) or as a zlib stream, with stored
/// blocks. This stands in for `CompressGzip`.
pub fn compress_gzip(source: &[u8], gzip_framing: bool) -> Vec<u8> {
    let mut out = Vec::new();
    if gzip_framing {
        out.extend_from_slice(&GZIP_HEADER);
    } else {
        out.extend_from_slice(&[0x78, 0x01]);
    }
    let chunks: Vec<&[u8]> = if source.is_empty() {
        vec![&[]]
    } else {
        source.chunks(MAX_STORED_BLOCK).collect()
    };
    for (index, chunk) in chunks.iter().enumerate() {
        let last = index + 1 == chunks.len();
        out.push(u8::from(last));
        let len = u16::try_from(chunk.len()).expect("a stored block fits in 16 bits");
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    if gzip_framing {
        out.extend_from_slice(&crc32(source).to_le_bytes());
        let size = u32::try_from(source.len()).expect("the test data fits in 32 bits");
        out.extend_from_slice(&size.to_le_bytes());
    } else {
        out.extend_from_slice(&adler32(source).to_be_bytes());
    }
    out
}

/// The factory of [`TestInflate`] decoders.
pub struct TestInflateFactory;

impl InflateFactory for TestInflateFactory {
    fn create(&self, raw_deflate: bool) -> Result<Box<dyn Inflate>, i32> {
        Ok(Box::new(TestInflate::new(!raw_deflate)))
    }
}

/// A clock whose ticks advance by one microsecond at each call, so that the
/// decoder has a positive decoding time.
#[derive(Default)]
pub struct TickingClock(Cell<i64>);

impl Clock for TickingClock {
    fn now(&self) -> Time {
        Time::UNIX_EPOCH
    }

    fn now_ticks(&self) -> TimeTicks {
        let micros = self.0.get() + 1;
        self.0.set(micros);
        TimeTicks::default() + TimeDelta::from_micros(micros)
    }
}

/// `TestCompletionCallback`: records the result of a callback.
#[derive(Clone, Default)]
pub struct TestCallback(Rc<Cell<Option<i32>>>);

impl TestCallback {
    pub fn callback(&self) -> CompletionOnceCallback {
        let result = Rc::clone(&self.0);
        Box::new(move |rv| result.set(Some(rv)))
    }

    /// The result, once the callback has run.
    pub fn take(&self) -> Option<i32> {
        self.0.take()
    }
}

/// `MockSourceStream::Mode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Sync,
    Async,
}

struct QueuedResult {
    data: Vec<u8>,
    error: Error,
    mode: Mode,
}

/// The state that the stream and the test share.
#[derive(Default)]
struct MockState {
    results: VecDeque<QueuedResult>,
    one_byte_at_a_time: bool,
    awaiting_completion: bool,
    dest_buffer: Option<Rc<dyn IOBuffer>>,
    callback: Option<CompletionOnceCallback>,
}

/// The test's side of a [`MockSourceStream`].
#[derive(Clone)]
pub struct MockHandle {
    state: Rc<RefCell<MockState>>,
}

impl MockHandle {
    /// `SetReadOneByteAtATime`: each later result of data is split into reads
    /// of one byte.
    pub fn set_read_one_byte_at_a_time(&self, on: bool) {
        self.state.borrow_mut().one_byte_at_a_time = on;
    }

    /// `AddReadResult`: queues a result, which is copied.
    pub fn add_read_result(&self, data: &[u8], error: Error, mode: Mode) {
        let mut state = self.state.borrow_mut();
        if state.one_byte_at_a_time && !data.is_empty() {
            for byte in data {
                state.results.push_back(QueuedResult {
                    data: vec![*byte],
                    error,
                    mode,
                });
            }
            return;
        }
        state.results.push_back(QueuedResult {
            data: data.to_vec(),
            error,
            mode,
        });
    }

    /// Whether an asynchronous read waits for `complete_next_read`.
    pub fn awaiting_completion(&self) -> bool {
        self.state.borrow().awaiting_completion
    }

    /// `CompleteNextRead`: finishes the waiting read and runs its callback.
    pub fn complete_next_read(&self) {
        let (dest, callback, rv) = {
            let mut state = self.state.borrow_mut();
            assert!(state.awaiting_completion, "no read is waiting");
            state.awaiting_completion = false;
            let Some(result) = state.results.pop_front() else {
                panic!("no result is queued");
            };
            assert_eq!(
                result.mode,
                Mode::Async,
                "the waiting result is synchronous"
            );
            let (Some(dest), Some(callback)) = (state.dest_buffer.take(), state.callback.take())
            else {
                panic!("the waiting read has no buffer or callback");
            };
            let rv = deliver(dest.as_ref(), &result.data, result.error);
            (dest, callback, rv)
        };
        drop(dest);
        // The callback runs without the borrow, since it may read again.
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

/// `MockSourceStream`: returns the queued results in order. A `Sync` result is
/// returned at once, and an `Async` one waits for
/// [`MockHandle::complete_next_read`]. When dropped, it checks that all results
/// were used, as the C++ destructor does.
pub struct MockSourceStream {
    state: Rc<RefCell<MockState>>,
}

impl MockSourceStream {
    /// Creates the stream and the handle that the test keeps.
    pub fn new() -> (Self, MockHandle) {
        let state = Rc::new(RefCell::new(MockState::default()));
        (
            Self {
                state: Rc::clone(&state),
            },
            MockHandle { state },
        )
    }
}

impl Drop for MockSourceStream {
    fn drop(&mut self) {
        if std::thread::panicking() {
            return;
        }
        let state = self.state.borrow();
        assert!(!state.awaiting_completion, "a read is still waiting");
        assert!(state.results.is_empty(), "not all reads were used");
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
        assert!(!state.awaiting_completion, "a read is already waiting");
        let Some(front) = state.results.front() else {
            return ERR_UNEXPECTED;
        };
        assert!(
            usize::try_from(buffer_size).is_ok_and(|size| size >= front.data.len()),
            "the read buffer is smaller than the result"
        );
        if front.mode == Mode::Async {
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
        !self.state.borrow().results.is_empty()
    }
}

/// A buffer for one read, which the filter fills once.
pub fn read_buffer(size: usize) -> Rc<FillOnceIOBuffer> {
    Rc::new(FillOnceIOBuffer::new(size))
}
