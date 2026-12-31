// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/filter/zstd_source_stream.h` and `net/filter/zstd_source_stream.cc`.
//!
//! The decoder is libzstd's streaming decoder (`ZSTD_DCtx`,
//! `ZSTD_decompressStream`). This workspace has no zstd library, so the decoder
//! is the [`ZstdDecoder`] trait, and the caller passes a [`ZstdDecoderFactory`].
//! The factory gets the [`AllocationTracker`] of the stream: the decoder reports
//! each allocation and free through it, as the C++ `customMalloc` and
//! `customFree` hooks do. The stream keeps the accounting and the histograms.
//!
//! Differences from the C++:
//! - The C++ calls `base::debug::DumpWithoutCrashing` from inside `customMalloc`.
//!   Here the tracker calls the `dump_without_crashing` closure of the
//!   environment from inside [`AllocationTracker::allocate`].
//! - The C++ `FilterData` writes into the output buffer while it decodes. Here
//!   the output is decoded into a local buffer, and it is written with
//!   `IOBuffer::fill` only when the count is above 0, as the gzip filter does.
//! - The error code of a zstd error is the number that the decoder gives for it.
//!   The histogram `Net.ZstdFilter.ErrorCode` records that number.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use chromium_base::metrics::Histograms;
use net_base_s2::net_error_list::{
    Error, ERR_CONTENT_DECODING_FAILED, ERR_UNEXPECTED, ERR_ZSTD_WINDOW_SIZE_TOO_BIG,
};
use net_base_s4::io_buffer::IOBuffer;
use net_dns_s2::filter::filter_source_stream::{FilterSourceStream, FilterSourceStreamImpl};
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;

/// `kZstd`: the name of the stream for UMA logging.
pub const ZSTD_NAME: &str = "ZSTD";

/// `Net.ZstdFilter.Status`, recorded when the stream is destroyed.
pub const STATUS_HISTOGRAM: &str = "Net.ZstdFilter.Status";
/// `Net.ZstdFilter.ErrorCode`, recorded when the last decoding call failed.
pub const ERROR_CODE_HISTOGRAM: &str = "Net.ZstdFilter.ErrorCode";
/// `Net.ZstdFilter.CompressionRatio`, recorded after a frame has ended.
pub const COMPRESSION_RATIO_HISTOGRAM: &str = "Net.ZstdFilter.CompressionRatio";
/// `Net.ZstdFilter.MaxMemoryUsage`, in kilobytes.
pub const MAX_MEMORY_USAGE_HISTOGRAM: &str = "Net.ZstdFilter.MaxMemoryUsage";

/// The window log of the default maximum window (`window_log_max = 23`).
const DEFAULT_WINDOW_LOG_MAX: u32 = 23;
/// `8MB` of RFC 9659 and of the dictionary clamp: `1 << 23`.
const MIN_DICTIONARY_WINDOW_SIZE: usize = 1 << 23;
/// `128MB` of the dictionary clamp: `1 << 27`.
const MAX_DICTIONARY_WINDOW_SIZE: usize = 1 << 27;

/// `ZstdDecodingStatus`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZstdDecodingStatus {
    DecodingInProgress = 0,
    EndOfFrame = 1,
    DecodingError = 2,
}

impl ZstdDecodingStatus {
    /// `kMaxValue`.
    pub const MAX_VALUE: ZstdDecodingStatus = ZstdDecodingStatus::DecodingError;

    /// The value that is recorded in the histogram.
    pub fn as_i32(self) -> i32 {
        self as i32
    }
}

/// An error of the decoder. Each variant carries the error code that the
/// decoder gives for it, which is what the error histogram records.
/// `WindowTooLarge` is `ZSTD_error_frameParameter_windowTooLarge`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ZstdError {
    WindowTooLarge { code: i32 },
    Other { code: i32 },
}

impl ZstdError {
    /// `ZSTD_getErrorCode`: the code of the error.
    pub fn code(self) -> i32 {
        match self {
            ZstdError::WindowTooLarge { code } | ZstdError::Other { code } => code,
        }
    }
}

/// The result of one `ZSTD_decompressStream` call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamStep {
    /// `Ok(0)` when a frame is complete, `Ok(hint)` with a non-zero hint for the
    /// next call otherwise, and `Err` for an error.
    pub result: Result<usize, ZstdError>,
    /// `input.pos` after the call minus before it.
    pub input_consumed: usize,
    /// `output.pos` after the call minus before it.
    pub output_produced: usize,
}

/// `ZSTD_DCtx`: the streaming decoder. Dropping it is `ZSTD_freeDCtx`.
pub trait ZstdDecoder {
    /// `ZSTD_DCtx_setParameter(ZSTD_d_windowLogMax, window_log_max)`. The result
    /// is ignored, as the C++ ignores it.
    fn set_window_log_max(&mut self, window_log_max: u32);

    /// `ZSTD_DCtx_loadDictionary_advanced` with `ZSTD_dlm_byRef` and
    /// `ZSTD_dct_rawContent`.
    fn load_dictionary_by_ref(&mut self, dictionary: &[u8]) -> Result<(), ZstdError>;

    /// `ZSTD_decompressStream` on `input` and `output`.
    fn decompress_stream(&mut self, output: &mut [u8], input: &[u8]) -> StreamStep;
}

/// Creates decoders. The decoder must report each allocation with
/// [`AllocationTracker::allocate`] and each free with
/// [`AllocationTracker::free`].
pub trait ZstdDecoderFactory {
    /// `ZSTD_createDCtx_advanced`. Returns `None` if the decoder cannot be made.
    fn create(&self, allocations: Rc<RefCell<AllocationTracker>>) -> Option<Box<dyn ZstdDecoder>>;
}

/// The custom allocator accounting of `ZstdSourceStream`: `total_allocated_`,
/// `max_allocated_`, `malloc_sizes_` and the one-time dump.
pub struct AllocationTracker {
    total_allocated: usize,
    max_allocated: usize,
    malloc_sizes: HashMap<usize, usize>,
    max_expected_allocation: usize,
    exceeded_max_allocation: bool,
    with_dictionary: bool,
    dump_without_crashing: Rc<dyn Fn(bool)>,
}

impl AllocationTracker {
    fn new(
        max_expected_allocation: usize,
        with_dictionary: bool,
        dump_without_crashing: Rc<dyn Fn(bool)>,
    ) -> Self {
        Self {
            total_allocated: 0,
            max_allocated: 0,
            malloc_sizes: HashMap::new(),
            max_expected_allocation,
            exceeded_max_allocation: false,
            with_dictionary,
            dump_without_crashing,
        }
    }

    /// `customMalloc`: records an allocation of `size` bytes at `address`. The
    /// first time the largest total passes the expected maximum, the dump is
    /// made, with or without a dictionary.
    pub fn allocate(&mut self, address: usize, size: usize) {
        self.malloc_sizes.insert(address, size);
        self.total_allocated = self.total_allocated.wrapping_add(size);
        if self.total_allocated > self.max_allocated {
            self.max_allocated = self.total_allocated;
            if !self.exceeded_max_allocation && self.max_allocated > self.max_expected_allocation {
                self.exceeded_max_allocation = true;
                let dump = Rc::clone(&self.dump_without_crashing);
                dump(self.with_dictionary);
            }
        }
    }

    /// `customFree`: records that the allocation at `address` was freed.
    ///
    /// # Panics
    ///
    /// Panics if `address` is not an allocation that is recorded (`CHECK`).
    pub fn free(&mut self, address: usize) {
        let Some(size) = self.malloc_sizes.remove(&address) else {
            panic!("CHECK(it != malloc_sizes_.end()) failed");
        };
        self.total_allocated = self.total_allocated.saturating_sub(size);
    }

    /// `max_allocated_`: the largest total that was allocated at one time.
    pub fn max_allocated(&self) -> usize {
        self.max_allocated
    }

    /// `total_allocated_`: the bytes that are allocated now.
    pub fn total_allocated(&self) -> usize {
        self.total_allocated
    }
}

/// What the stream needs from its environment.
#[derive(Clone)]
pub struct ZstdSourceStreamEnv {
    /// The factory of the decoder.
    pub decoder_factory: Rc<dyn ZstdDecoderFactory>,
    /// Where the histograms are recorded.
    pub histograms: Histograms,
    /// `base::debug::DumpWithoutCrashing`. The argument is true when the stream
    /// has a dictionary.
    pub dump_without_crashing: Rc<dyn Fn(bool)>,
}

/// `ZstdSourceStream`: the filter of a zstd stream. The C++ class is this
/// filter inside a [`FilterSourceStream`].
struct ZstdFilter {
    env: ZstdSourceStreamEnv,
    tracker: Rc<RefCell<AllocationTracker>>,
    _dictionary: Option<Rc<dyn IOBuffer>>,
    decoder: Box<dyn ZstdDecoder>,
    decoding_status: ZstdDecodingStatus,
    /// `decoding_result_` when it is an error. `None` otherwise.
    decoding_error: Option<ZstdError>,
    consumed_bytes: usize,
    produced_bytes: usize,
}

/// `CreateZstdSourceStream`: a zstd decoding stream over `upstream`.
///
/// # Panics
///
/// Panics if the decoder cannot be made (`CHECK(dctx_)`).
pub fn create_zstd_source_stream(
    upstream: Box<dyn SourceStream>,
    env: ZstdSourceStreamEnv,
) -> FilterSourceStream {
    create_zstd_source_stream_with_dictionary(upstream, env, None, 0)
}

/// `CreateZstdSourceStreamWithDictionary`. The first `dictionary_size` bytes of
/// `dictionary` are loaded as a raw-content dictionary. The window size of the
/// decoder grows with the dictionary.
///
/// # Panics
///
/// Panics if the decoder cannot be made (`CHECK(dctx_)`).
pub fn create_zstd_source_stream_with_dictionary(
    upstream: Box<dyn SourceStream>,
    env: ZstdSourceStreamEnv,
    dictionary: Option<Rc<dyn IOBuffer>>,
    dictionary_size: usize,
) -> FilterSourceStream {
    let filter = ZstdFilter::new(env, dictionary, dictionary_size);
    FilterSourceStream::new(SourceStreamType::Zstd, upstream, Box::new(filter))
}

impl ZstdFilter {
    /// The `ZstdSourceStream` constructor.
    fn new(
        env: ZstdSourceStreamEnv,
        dictionary: Option<Rc<dyn IOBuffer>>,
        dictionary_size: usize,
    ) -> Self {
        // Following RFC 9659, a maximum 8MB memory buffer decompresses frames.
        // With a dictionary, the window is clamp(dictionary size * 1.25, 8MB,
        // 128MB). The C++ `* 5 / 4` is size_t arithmetic, so it wraps.
        let mut window_log_max = DEFAULT_WINDOW_LOG_MAX;
        if dictionary.is_some() {
            let window_size = dictionary_size.wrapping_mul(5) / 4;
            let window_size =
                window_size.clamp(MIN_DICTIONARY_WINDOW_SIZE, MAX_DICTIONARY_WINDOW_SIZE);
            window_log_max = usize::BITS - (window_size - 1).leading_zeros();
        }
        // Max window size, 10% allowance for overhead. Set before any memory is
        // allocated.
        let max_expected_allocation = ((1usize << window_log_max) * 11) / 10;
        let tracker = Rc::new(RefCell::new(AllocationTracker::new(
            max_expected_allocation,
            dictionary.is_some(),
            Rc::clone(&env.dump_without_crashing),
        )));
        let Some(mut decoder) = env.decoder_factory.create(Rc::clone(&tracker)) else {
            panic!("CHECK(dctx_) failed");
        };
        decoder.set_window_log_max(window_log_max);
        if let Some(dictionary) = &dictionary {
            let loaded = decoder.load_dictionary_by_ref(dictionary.first(dictionary_size));
            debug_assert!(loaded.is_ok(), "DCHECK(!ZSTD_isError(result))");
        }
        Self {
            env,
            tracker,
            _dictionary: dictionary,
            decoder,
            decoding_status: ZstdDecodingStatus::DecodingInProgress,
            decoding_error: None,
            consumed_bytes: 0,
            produced_bytes: 0,
        }
    }
}

impl Drop for ZstdFilter {
    /// The `ZstdSourceStream` destructor records the histograms. The decoder is
    /// freed after it, as the C++ `dctx_` member is.
    fn drop(&mut self) {
        if let Some(error) = self.decoding_error {
            self.env
                .histograms
                .record(ERROR_CODE_HISTOGRAM, i64::from(error.code()));
        }
        self.env
            .histograms
            .record(STATUS_HISTOGRAM, i64::from(self.decoding_status.as_i32()));
        if self.decoding_status == ZstdDecodingStatus::EndOfFrame && self.produced_bytes != 0 {
            // The C++ casts the percentage to int.
            let ratio = (self.consumed_bytes.wrapping_mul(100) / self.produced_bytes) as i32;
            self.env
                .histograms
                .record(COMPRESSION_RATIO_HISTOGRAM, i64::from(ratio));
        }
        let max_allocated = self.tracker.borrow().max_allocated();
        self.env
            .histograms
            .record(MAX_MEMORY_USAGE_HISTOGRAM, (max_allocated / 1024) as i64);
    }
}

/// `input.src + input.pos` of the C++ buffers: the rest of `buf` from `pos`.
fn tail(buf: &[u8], pos: usize) -> &[u8] {
    &buf[pos.min(buf.len())..]
}

/// The rest of `buf` from `pos`, for writing.
fn tail_mut(buf: &mut [u8], pos: usize) -> &mut [u8] {
    let len = buf.len();
    &mut buf[pos.min(len)..]
}

impl FilterSourceStreamImpl for ZstdFilter {
    /// `ZstdSourceStream::FilterData`.
    fn filter_data(
        &mut self,
        output_buffer: &dyn IOBuffer,
        output_buffer_size: usize,
        input_buffer: &dyn IOBuffer,
        input_buffer_size: usize,
        consumed_bytes: &mut usize,
        upstream_eof_reached: bool,
    ) -> Result<usize, Error> {
        let input = input_buffer.first(input_buffer_size);
        let mut output = vec![0u8; output_buffer_size];
        let mut input_pos = 0usize;
        let mut output_pos = 0usize;

        // Loop to satisfy the FilterSourceStream contract: returning 0 output
        // bytes requires all input bytes to be consumed. The decoder may consume
        // input without producing output, for example while it buffers a frame
        // header, so it is called again until output is produced, all input is
        // consumed, or an error occurs.
        let result = loop {
            let prev_input_pos = input_pos;
            let step = self
                .decoder
                .decompress_stream(tail_mut(&mut output, output_pos), tail(input, input_pos));
            input_pos += step.input_consumed;
            output_pos += step.output_produced;
            if step.result.is_err() {
                break step.result;
            }
            if input_pos == prev_input_pos && output_pos == 0 {
                break step.result;
            }
            if !(output_pos == 0 && input_pos < input_buffer_size) {
                break step.result;
            }
        };

        self.decoding_error = result.err();
        self.produced_bytes += output_pos;
        self.consumed_bytes += input_pos;
        *consumed_bytes = input_pos;

        let hint = match result {
            Err(error) => {
                self.decoding_status = ZstdDecodingStatus::DecodingError;
                return Err(match error {
                    ZstdError::WindowTooLarge { .. } => ERR_ZSTD_WINDOW_SIZE_TOO_BIG,
                    ZstdError::Other { .. } => ERR_CONTENT_DECODING_FAILED,
                });
            }
            Ok(hint) => hint,
        };

        // If no output was produced and input remains, the decoder made no
        // progress. That is a decoding error, so that the FilterSourceStream
        // contract holds.
        if output_pos == 0 && input_pos < input_buffer_size {
            self.decoding_status = ZstdDecodingStatus::DecodingError;
            return Err(ERR_CONTENT_DECODING_FAILED);
        }

        if input_pos >= input_buffer_size {
            // A valid frame is not finished until all of its decompressed data
            // is flushed, so an input that is all read with a non-zero hint is
            // either a truncated input or a frame that continues.
            if hint != 0 {
                if upstream_eof_reached {
                    self.decoding_status = ZstdDecodingStatus::DecodingError;
                }
            } else {
                self.decoding_status = ZstdDecodingStatus::EndOfFrame;
            }
        }

        if output_pos > 0 && !output_buffer.fill(&output[..output_pos]) {
            return Err(ERR_UNEXPECTED);
        }
        Ok(output_pos)
    }

    /// `ZstdSourceStream::GetTypeAsString`.
    fn get_type_as_string(&self) -> String {
        ZSTD_NAME.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use net_base_s4::io_buffer::{FillOnceIOBuffer, VectorIOBuffer};

    use super::*;

    /// One scripted call of the fake decoder: what it returns, and the bytes it
    /// writes to the output.
    struct Step {
        result: Result<usize, ZstdError>,
        input_consumed: usize,
        output: Vec<u8>,
    }

    /// What the fake decoder records and replays. Shared by the factory and
    /// the decoder, so tests can read it after the stream is built.
    #[derive(Default)]
    struct FakeState {
        steps: VecDeque<Step>,
        window_log_max: Option<u32>,
        dictionary: Option<Vec<u8>>,
        dictionary_error: Option<ZstdError>,
        calls: usize,
    }

    struct FakeDecoder {
        state: Rc<RefCell<FakeState>>,
    }

    impl ZstdDecoder for FakeDecoder {
        fn set_window_log_max(&mut self, window_log_max: u32) {
            self.state.borrow_mut().window_log_max = Some(window_log_max);
        }

        fn load_dictionary_by_ref(&mut self, dictionary: &[u8]) -> Result<(), ZstdError> {
            let mut state = self.state.borrow_mut();
            state.dictionary = Some(dictionary.to_vec());
            match state.dictionary_error {
                Some(error) => Err(error),
                None => Ok(()),
            }
        }

        fn decompress_stream(&mut self, output: &mut [u8], _input: &[u8]) -> StreamStep {
            let mut state = self.state.borrow_mut();
            state.calls += 1;
            let Some(step) = state.steps.pop_front() else {
                panic!("the fake decoder has no scripted step left");
            };
            let produced = step.output.len().min(output.len());
            output[..produced].copy_from_slice(&step.output[..produced]);
            StreamStep {
                result: step.result,
                input_consumed: step.input_consumed,
                output_produced: produced,
            }
        }
    }

    /// Creates the decoder, and reports the scripted allocations on creation.
    struct FakeFactory {
        state: Rc<RefCell<FakeState>>,
        allocations: Vec<(usize, usize)>,
        fail: bool,
    }

    impl ZstdDecoderFactory for FakeFactory {
        fn create(
            &self,
            allocations: Rc<RefCell<AllocationTracker>>,
        ) -> Option<Box<dyn ZstdDecoder>> {
            if self.fail {
                return None;
            }
            for &(address, size) in &self.allocations {
                allocations.borrow_mut().allocate(address, size);
            }
            Some(Box::new(FakeDecoder {
                state: Rc::clone(&self.state),
            }))
        }
    }

    struct Fixture {
        state: Rc<RefCell<FakeState>>,
        histograms: Histograms,
        dumps: Rc<RefCell<Vec<bool>>>,
    }

    impl Fixture {
        fn new() -> Self {
            Self {
                state: Rc::new(RefCell::new(FakeState::default())),
                histograms: Histograms::default(),
                dumps: Rc::new(RefCell::new(Vec::new())),
            }
        }

        fn env(&self, allocations: Vec<(usize, usize)>, fail: bool) -> ZstdSourceStreamEnv {
            let dumps = Rc::clone(&self.dumps);
            ZstdSourceStreamEnv {
                decoder_factory: Rc::new(FakeFactory {
                    state: Rc::clone(&self.state),
                    allocations,
                    fail,
                }),
                histograms: self.histograms.clone(),
                dump_without_crashing: Rc::new(move |with_dictionary| {
                    dumps.borrow_mut().push(with_dictionary)
                }),
            }
        }

        fn push(&self, result: Result<usize, ZstdError>, input_consumed: usize, output: &[u8]) {
            self.state.borrow_mut().steps.push_back(Step {
                result,
                input_consumed,
                output: output.to_vec(),
            });
        }
    }

    /// Runs `FilterData` once and returns the result with the consumed count.
    fn filter(
        filter: &mut ZstdFilter,
        input: &[u8],
        output_size: usize,
        upstream_eof_reached: bool,
    ) -> (Result<usize, Error>, usize, Rc<FillOnceIOBuffer>) {
        let output = Rc::new(FillOnceIOBuffer::new(output_size));
        let input_buffer = VectorIOBuffer::from_span(input);
        let mut consumed = 0usize;
        let result = filter.filter_data(
            output.as_ref(),
            output_size,
            &input_buffer,
            input.len(),
            &mut consumed,
            upstream_eof_reached,
        );
        (result, consumed, output)
    }

    #[test]
    fn window_log_without_dictionary_is_23() {
        let fixture = Fixture::new();
        let _filter = ZstdFilter::new(fixture.env(vec![], false), None, 0);
        assert_eq!(fixture.state.borrow().window_log_max, Some(23));
        assert_eq!(fixture.state.borrow().dictionary, None);
    }

    #[test]
    fn window_log_grows_with_dictionary_and_is_clamped() {
        // Small dictionary: clamp(size * 1.25, 8MB, 128MB) is 8MB, window log 23.
        let fixture = Fixture::new();
        let dictionary: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(vec![7u8; 100]));
        let _filter = ZstdFilter::new(fixture.env(vec![], false), Some(dictionary), 100);
        assert_eq!(fixture.state.borrow().window_log_max, Some(23));

        // 100MB dictionary: clamped to 128MB, window log 27.
        let fixture = Fixture::new();
        let dictionary: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(vec![7u8; 4]));
        let _filter = ZstdFilter::new(fixture.env(vec![], false), Some(dictionary), 100 << 20);
        assert_eq!(fixture.state.borrow().window_log_max, Some(27));
    }

    #[test]
    fn dictionary_loads_only_its_first_bytes() {
        let fixture = Fixture::new();
        let dictionary: Rc<dyn IOBuffer> = Rc::new(VectorIOBuffer::new(b"abcdef".to_vec()));
        let _filter = ZstdFilter::new(fixture.env(vec![], false), Some(dictionary), 3);
        assert_eq!(
            fixture.state.borrow().dictionary.as_deref(),
            Some(&b"abc"[..])
        );
    }

    #[test]
    fn allocation_over_expected_maximum_dumps_once() {
        // The expected maximum is 1.1 * 8MB. Two allocations pass it.
        let fixture = Fixture::new();
        let big = 5 << 20;
        let _filter = ZstdFilter::new(fixture.env(vec![(1, big), (2, big)], false), None, 0);
        assert_eq!(*fixture.dumps.borrow(), vec![false]);
    }

    #[test]
    fn allocation_under_expected_maximum_does_not_dump() {
        let fixture = Fixture::new();
        let _filter = ZstdFilter::new(fixture.env(vec![(1, 1 << 20)], false), None, 0);
        assert!(fixture.dumps.borrow().is_empty());
    }

    #[test]
    fn tracker_reports_allocations_and_frees() {
        let mut tracker = AllocationTracker::new(1 << 30, false, Rc::new(|_| {}));
        tracker.allocate(10, 100);
        tracker.allocate(20, 50);
        assert_eq!(tracker.total_allocated(), 150);
        tracker.free(10);
        assert_eq!(tracker.total_allocated(), 50);
        assert_eq!(tracker.max_allocated(), 150);
    }

    #[test]
    #[should_panic(expected = "CHECK(it != malloc_sizes_.end())")]
    fn freeing_an_unknown_address_is_a_check_failure() {
        let mut tracker = AllocationTracker::new(1 << 30, false, Rc::new(|_| {}));
        tracker.free(99);
    }

    #[test]
    #[should_panic(expected = "CHECK(dctx_)")]
    fn decoder_that_cannot_be_made_is_a_check_failure() {
        let fixture = Fixture::new();
        let _filter = ZstdFilter::new(fixture.env(vec![], true), None, 0);
    }

    #[test]
    fn decoded_output_is_written_and_counted() {
        let fixture = Fixture::new();
        fixture.push(Ok(0), 4, b"hello");
        let mut filter = ZstdFilter::new(fixture.env(vec![], false), None, 0);
        let (result, consumed, output) = filter.filter_data_for_test(b"\x01\x02\x03\x04", 16);
        assert_eq!(result, Ok(5));
        assert_eq!(consumed, 4);
        assert_eq!(output.span()[..5], *b"hello");
    }

    #[test]
    fn window_too_large_maps_to_its_own_error() {
        let fixture = Fixture::new();
        fixture.push(Err(ZstdError::WindowTooLarge { code: 16 }), 0, b"");
        let mut filter = ZstdFilter::new(fixture.env(vec![], false), None, 0);
        let (result, _, _) = filter.filter_data_for_test(b"\x01", 16);
        assert_eq!(result, Err(ERR_ZSTD_WINDOW_SIZE_TOO_BIG));
    }

    #[test]
    fn other_errors_map_to_content_decoding_failed() {
        let fixture = Fixture::new();
        fixture.push(Err(ZstdError::Other { code: 4 }), 0, b"");
        let mut filter = ZstdFilter::new(fixture.env(vec![], false), None, 0);
        let (result, _, _) = filter.filter_data_for_test(b"\x01", 16);
        assert_eq!(result, Err(ERR_CONTENT_DECODING_FAILED));
    }

    #[test]
    fn no_progress_is_a_decoding_error() {
        // The decoder consumes nothing and writes nothing, with input left.
        let fixture = Fixture::new();
        fixture.push(Ok(3), 0, b"");
        let mut filter = ZstdFilter::new(fixture.env(vec![], false), None, 0);
        let (result, _, _) = filter.filter_data_for_test(b"\x01\x02", 16);
        assert_eq!(result, Err(ERR_CONTENT_DECODING_FAILED));
        assert_eq!(filter.decoding_status, ZstdDecodingStatus::DecodingError);
    }

    #[test]
    fn truncated_input_at_upstream_eof_is_a_decoding_error() {
        let fixture = Fixture::new();
        fixture.push(Ok(3), 2, b"ab");
        let mut filter = ZstdFilter::new(fixture.env(vec![], false), None, 0);
        let (result, consumed, _) = {
            let output = Rc::new(FillOnceIOBuffer::new(16));
            let input_buffer = VectorIOBuffer::from_span(b"\x01\x02");
            let mut consumed = 0usize;
            let result =
                filter.filter_data(output.as_ref(), 16, &input_buffer, 2, &mut consumed, true);
            (result, consumed, output)
        };
        assert_eq!(result, Ok(2));
        assert_eq!(consumed, 2);
        assert_eq!(filter.decoding_status, ZstdDecodingStatus::DecodingError);
    }

    #[test]
    fn complete_frame_at_end_of_input_is_end_of_frame() {
        let fixture = Fixture::new();
        fixture.push(Ok(0), 2, b"ab");
        let mut filter = ZstdFilter::new(fixture.env(vec![], false), None, 0);
        let (result, _, _) = filter.filter_data_for_test(b"\x01\x02", 16);
        assert_eq!(result, Ok(2));
        assert_eq!(filter.decoding_status, ZstdDecodingStatus::EndOfFrame);
    }

    #[test]
    fn histograms_are_recorded_when_the_stream_is_dropped() {
        let fixture = Fixture::new();
        fixture.push(Ok(0), 4, b"0123456789");
        {
            let mut filter = ZstdFilter::new(fixture.env(vec![], false), None, 0);
            let (result, _, _) = filter.filter_data_for_test(b"abcd", 16);
            assert_eq!(result, Ok(10));
        }
        assert_eq!(
            fixture.histograms.samples(STATUS_HISTOGRAM),
            vec![ZstdDecodingStatus::EndOfFrame.as_i32() as i64]
        );
        // consumed * 100 / produced = 4 * 100 / 10.
        assert_eq!(
            fixture.histograms.samples(COMPRESSION_RATIO_HISTOGRAM),
            vec![40]
        );
        assert_eq!(
            fixture.histograms.samples(MAX_MEMORY_USAGE_HISTOGRAM),
            vec![0]
        );
        assert!(fixture.histograms.samples(ERROR_CODE_HISTOGRAM).is_empty());
    }

    #[test]
    fn error_code_histogram_records_the_last_error() {
        let fixture = Fixture::new();
        fixture.push(Err(ZstdError::Other { code: 4 }), 0, b"");
        {
            let mut filter = ZstdFilter::new(fixture.env(vec![], false), None, 0);
            let (result, _, _) = filter.filter_data_for_test(b"\x01", 16);
            assert_eq!(result, Err(ERR_CONTENT_DECODING_FAILED));
        }
        assert_eq!(fixture.histograms.samples(ERROR_CODE_HISTOGRAM), vec![4]);
        assert_eq!(
            fixture.histograms.samples(STATUS_HISTOGRAM),
            vec![ZstdDecodingStatus::DecodingError.as_i32() as i64]
        );
    }

    #[test]
    fn type_name_is_zstd() {
        let fixture = Fixture::new();
        let filter = ZstdFilter::new(fixture.env(vec![], false), None, 0);
        assert_eq!(filter.get_type_as_string(), "ZSTD");
    }

    impl ZstdFilter {
        fn filter_data_for_test(
            &mut self,
            input: &[u8],
            output_size: usize,
        ) -> (Result<usize, Error>, usize, Rc<FillOnceIOBuffer>) {
            filter(self, input, output_size, false)
        }
    }
}
