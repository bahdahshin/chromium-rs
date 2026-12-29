// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/filter/gzip_source_stream.h` and `net/filter/gzip_source_stream.cc`.
//!
//! The decoder is zlib's inflate. This crate has no zlib, so inflate is the
//! [`Inflate`] trait. The caller passes an [`InflateFactory`] that creates the
//! decoder for each stream. The C++ choice between `//third_party/zlib` and
//! the Rust zlib is made by that factory.
//!
//! The histograms are recorded into a [`Histograms`] given in the environment.
//! The destructor of the C++ class records them, and so does the `Drop` of the
//! decoder here.

use std::rc::Rc;

use chrome_updater_s3::net::filter::gzip_header::{GZipHeader, Status as GZipHeaderStatus};
use chromium_base::metrics::Histograms;
use chromium_base::time::{Clock, TimeDelta};
use net_base_s2::net_error_list::{Error, ERR_CONTENT_DECODING_FAILED, ERR_UNEXPECTED};
use net_base_s4::io_buffer::IOBuffer;
use net_dns_s2::filter::filter_source_stream::{FilterSourceStream, FilterSourceStreamImpl};
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;

/// `Z_OK`.
pub const Z_OK: i32 = 0;
/// `Z_STREAM_END`.
pub const Z_STREAM_END: i32 = 1;
/// `Z_VERSION_ERROR`.
pub const Z_VERSION_ERROR: i32 = -6;
/// `Z_DATA_ERROR`.
pub const Z_DATA_ERROR: i32 = -3;

/// `kMaxZlibHeaderSniffBytes`: for deflate streams, if more than this many
/// bytes have been received without an error and without adding a zlib
/// header, the original stream is taken to have a zlib header.
pub const MAX_ZLIB_HEADER_SNIFF_BYTES: usize = 1000;

/// `kMinBytesForDecodingThroughput`: the minimum decompressed size of a body
/// for `Net.GzipFilter.DecodingThroughput`.
pub const MIN_BYTES_FOR_DECODING_THROUGHPUT: u64 = 32 * 1024;

/// The gzip footer, in bytes.
const GZIP_FOOTER_BYTES: usize = 8;

/// `Net.GzipFilter.Status` and its variants.
pub const STATUS_HISTOGRAMS: HistogramNames = HistogramNames {
    all: "Net.GzipFilter.Status",
    gzip: "Net.GzipFilter.Status.Gzip",
    deflate: "Net.GzipFilter.Status.Deflate",
};
/// `Net.GzipFilter.ErrorCode` and its variants.
pub const ERROR_CODE_HISTOGRAMS: HistogramNames = HistogramNames {
    all: "Net.GzipFilter.ErrorCode",
    gzip: "Net.GzipFilter.ErrorCode.Gzip",
    deflate: "Net.GzipFilter.ErrorCode.Deflate",
};
/// `Net.GzipFilter.DecodingTime` and its variants.
pub const DECODING_TIME_HISTOGRAMS: HistogramNames = HistogramNames {
    all: "Net.GzipFilter.DecodingTime",
    gzip: "Net.GzipFilter.DecodingTime.Gzip",
    deflate: "Net.GzipFilter.DecodingTime.Deflate",
};
/// `Net.GzipFilter.DecodingThroughput` and its variants.
pub const DECODING_THROUGHPUT_HISTOGRAMS: HistogramNames = HistogramNames {
    all: "Net.GzipFilter.DecodingThroughput",
    gzip: "Net.GzipFilter.DecodingThroughput.Gzip",
    deflate: "Net.GzipFilter.DecodingThroughput.Deflate",
};

/// `HistogramNames`: the name of a histogram for all bodies and of its variants
/// for gzip and deflate bodies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HistogramNames {
    pub all: &'static str,
    pub gzip: &'static str,
    pub deflate: &'static str,
}

/// The result of one `inflate()` call, as zlib's `z_stream` reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InflateStep {
    /// The return code of `inflate()`, such as [`Z_OK`] or [`Z_STREAM_END`].
    pub ret: i32,
    /// The number of input bytes that were read (`avail_in` before minus after).
    pub consumed: usize,
    /// The number of output bytes that were written.
    pub produced: usize,
}

/// The decoder of one stream: zlib's `z_stream` with `inflate()` and
/// `inflateReset()`. Dropping it is `inflateEnd()`.
pub trait Inflate {
    /// `inflate(stream, Z_NO_FLUSH)` on `input` and `output`.
    fn inflate(&mut self, input: &[u8], output: &mut [u8]) -> InflateStep;

    /// `inflateReset()`. Returns the zlib return code.
    fn reset(&mut self) -> i32;
}

/// Creates the decoders. `raw_deflate` is true for gzip (`inflateInit2` with
/// `-MAX_WBITS`, the gzip header is parsed by [`GZipHeader`]) and false for
/// deflate (`inflateInit`, which expects a zlib header).
///
/// Returns the zlib return code on failure.
pub trait InflateFactory {
    fn create(&self, raw_deflate: bool) -> Result<Box<dyn Inflate>, i32>;
}

/// What the stream needs from its environment.
#[derive(Clone)]
pub struct GzipSourceStreamEnv {
    /// The factory of the decoder.
    pub inflate_factory: Rc<dyn InflateFactory>,
    /// The clock that times the decoder (`TimeTicks::Now()`).
    pub clock: Rc<dyn Clock>,
    /// Whether the clock is high resolution (`TimeTicks::IsHighResolution()`).
    /// The throughput histogram is recorded only then.
    pub clock_is_high_resolution: bool,
    /// Where the histograms are recorded.
    pub histograms: Histograms,
}

/// `GzipSourceStream::InputState`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InputState {
    /// Starts processing the input stream.
    Start,
    /// Gzip header of the input stream is being processed.
    GzipHeader,
    /// Deflate responses may or may not have a zlib header.
    SniffingDeflateHeader,
    /// A zlib header has been added, and data sniffed before is replayed.
    ReplayData,
    /// The input stream is being decoded.
    CompressedBody,
    /// Gzip footer of the input stream is being processed.
    GzipFooter,
    /// The end of the gzipped body has been reached: extra bytes are ignored.
    IgnoringExtraBytes,
}

/// `GzipSourceStream::DecodingStatus`. The values are persisted to logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DecodingStatus {
    InProgress = 0,
    Done = 1,
    Error = 2,
}

/// `GzipSourceStream::zlib_stream_` and the state of the decoder that
/// `FilterData` drives. The C++ class `GzipSourceStream` is this filter inside
/// a [`FilterSourceStream`].
struct GzipFilter {
    stream_type: SourceStreamType,
    env: GzipSourceStreamEnv,
    zlib_stream: Box<dyn Inflate>,
    replay_data: Vec<u8>,
    gzip_header: GZipHeader,
    gzip_footer_bytes_left: usize,
    input_state: InputState,
    replay_state: InputState,
    decoding_status: DecodingStatus,
    zlib_error: Option<i32>,
    produced_bytes: u64,
    decoding_time: TimeDelta,
}

/// `GzipSourceStream`: applies gzip and deflate decoding to a data stream.
pub struct GzipSourceStream;

impl GzipSourceStream {
    /// `GzipSourceStream::Create`. Returns `None` if initialization fails.
    ///
    /// # Panics
    ///
    /// Panics if `stream_type` is neither gzip nor deflate, or if the decoder
    /// factory reports `Z_VERSION_ERROR`.
    pub fn create(
        upstream: Box<dyn SourceStream>,
        stream_type: SourceStreamType,
        env: GzipSourceStreamEnv,
    ) -> Option<FilterSourceStream> {
        assert!(
            stream_type == SourceStreamType::Gzip || stream_type == SourceStreamType::Deflate,
            "DCHECK(type == kGzip || type == kDeflate)"
        );
        // Init(): gzip uses a raw deflate stream and deflate a zlib stream.
        let raw_deflate = stream_type == SourceStreamType::Gzip;
        let zlib_stream = match env.inflate_factory.create(raw_deflate) {
            Ok(stream) => stream,
            Err(ret) => {
                assert_ne!(Z_VERSION_ERROR, ret, "CHECK_NE(Z_VERSION_ERROR, ret)");
                return None;
            }
        };
        let filter = GzipFilter {
            stream_type,
            env,
            zlib_stream,
            replay_data: Vec::new(),
            gzip_header: GZipHeader::new(),
            gzip_footer_bytes_left: 0,
            input_state: InputState::Start,
            replay_state: InputState::CompressedBody,
            decoding_status: DecodingStatus::InProgress,
            zlib_error: None,
            produced_bytes: 0,
            decoding_time: TimeDelta::from_micros(0),
        };
        Some(FilterSourceStream::new(
            stream_type,
            upstream,
            Box::new(filter),
        ))
    }
}

/// `RecordWithEncodingVariant`: records a sample in the histogram for all
/// bodies and in its variant for `stream_type`.
fn record_with_encoding_variant(
    histograms: &Histograms,
    stream_type: SourceStreamType,
    names: HistogramNames,
    sample: i64,
) {
    histograms.record(names.all, sample);
    let variant = if stream_type == SourceStreamType::Gzip {
        names.gzip
    } else {
        names.deflate
    };
    histograms.record(variant, sample);
}

impl GzipFilter {
    /// `GzipSourceStream::Decompress`: inflates as much of `input` into
    /// `output` as possible. Returns the zlib return code, the number of input
    /// bytes read and the number of output bytes written.
    ///
    /// # Panics
    ///
    /// Panics if `input` or `output` is longer than `u32::MAX` bytes, the
    /// `uInt` limit of zlib (`base::checked_cast<uInt>`).
    fn decompress(&mut self, input: &[u8], output: &mut [u8]) -> (i32, usize, usize) {
        assert!(
            u32::try_from(input.len()).is_ok() && u32::try_from(output.len()).is_ok(),
            "checked_cast<uInt> failed"
        );
        let start = self.env.clock.now_ticks();
        let step = self.zlib_stream.inflate(input, output);
        let end = self.env.clock.now_ticks();
        self.decoding_time += end - start;
        (step.ret, step.consumed, step.produced)
    }

    /// `GzipSourceStream::InsertZlibHeader`: resets the decoder and feeds it a
    /// zlib header. Returns the zlib return code (`Z_OK` on success).
    fn insert_zlib_header(&mut self) -> i32 {
        let reset_ret = self.zlib_stream.reset();
        if reset_ret != Z_OK {
            return reset_ret;
        }
        let dummy_header = [0x78u8, 0x01];
        let mut dummy_output = [0u8; 4];
        self.decompress(&dummy_header, &mut dummy_output).0
    }

    /// `GzipSourceStream::DecodingFailed`.
    fn decoding_failed(&mut self, zlib_error: Option<i32>) -> Error {
        self.decoding_status = DecodingStatus::Error;
        self.zlib_error = zlib_error;
        ERR_CONTENT_DECODING_FAILED
    }

    /// `GzipSourceStream::FilterData`, on byte slices. `output` is the output
    /// buffer, of `output.len()` bytes. `input` is the input, and
    /// `consumed_bytes` is set to the number of input bytes that were used.
    /// Returns the number of output bytes written, or an error.
    fn filter_data_slices(
        &mut self,
        output: &mut [u8],
        input: &[u8],
        consumed_bytes: &mut usize,
    ) -> Result<usize, Error> {
        let output_buffer_size = output.len();
        *consumed_bytes = 0;
        let mut input_data = input;
        let mut bytes_out = 0usize;
        let mut state_compressed_entered = false;

        while !input_data.is_empty() && bytes_out < output_buffer_size {
            let state = self.input_state;
            match state {
                InputState::Start => {
                    if self.stream_type == SourceStreamType::Deflate {
                        self.input_state = InputState::SniffingDeflateHeader;
                        continue;
                    }
                    debug_assert!(!input_data.is_empty());
                    self.input_state = InputState::GzipHeader;
                }
                InputState::GzipHeader => {
                    debug_assert_ne!(SourceStreamType::Deflate, self.stream_type);
                    let mut header_end = 0usize;
                    let status = self.gzip_header.read_more(input_data, &mut header_end);
                    match status {
                        GZipHeaderStatus::IncompleteHeader => {
                            input_data = &input_data[input_data.len()..];
                        }
                        GZipHeaderStatus::CompleteHeader => {
                            // If there is a valid header, there should also be
                            // a valid footer.
                            self.gzip_footer_bytes_left = GZIP_FOOTER_BYTES;
                            input_data = &input_data[header_end.min(input_data.len())..];
                            self.input_state = InputState::CompressedBody;
                        }
                        GZipHeaderStatus::InvalidHeader => {
                            return Err(self.decoding_failed(None));
                        }
                    }
                }
                InputState::SniffingDeflateHeader => {
                    debug_assert_eq!(SourceStreamType::Deflate, self.stream_type);
                    let (mut ret, input_used, output_written) = self.decompress(input_data, output);
                    // On error, try adding a zlib header and replaying the
                    // response. Data just received has not been removed from
                    // input_data yet, so it does not need replaying.
                    if ret != Z_STREAM_END && ret != Z_OK {
                        ret = self.insert_zlib_header();
                        if ret != Z_OK {
                            return Err(self.decoding_failed(Some(ret)));
                        }
                        self.input_state = InputState::ReplayData;
                        // replay_state_ keeps its initial value.
                        debug_assert_eq!(InputState::CompressedBody, self.replay_state);
                        continue;
                    }
                    let bytes_used = input_used;
                    bytes_out = output_written;
                    // If any bytes are output, enough total bytes have been
                    // received, or at the end of the stream, assume the
                    // response had a valid zlib header.
                    if bytes_out > 0
                        || bytes_used + self.replay_data.len() >= MAX_ZLIB_HEADER_SNIFF_BYTES
                        || ret == Z_STREAM_END
                    {
                        self.replay_data.clear();
                        if ret == Z_STREAM_END {
                            self.decoding_status = DecodingStatus::Done;
                            self.input_state = InputState::GzipFooter;
                        } else {
                            self.input_state = InputState::CompressedBody;
                        }
                    } else {
                        self.replay_data
                            .extend_from_slice(&input_data[..bytes_used]);
                    }
                    input_data = &input_data[bytes_used..];
                }
                InputState::ReplayData => {
                    debug_assert_eq!(SourceStreamType::Deflate, self.stream_type);
                    if self.replay_data.is_empty() {
                        self.input_state = self.replay_state;
                        continue;
                    }
                    // Filter the replayed data first, with the state after the
                    // replay, then return to replaying.
                    self.input_state = self.replay_state;
                    let replay = self.replay_data.clone();
                    let mut bytes_used = 0usize;
                    let result = self.filter_data_slices(output, &replay, &mut bytes_used);
                    self.replay_data
                        .drain(..bytes_used.min(self.replay_data.len()));
                    // Back up the resulting state, and return to ReplayData.
                    self.replay_state = self.input_state;
                    self.input_state = InputState::ReplayData;
                    // Could continue consuming data in the success case, but
                    // the simplest is not to.
                    match result {
                        Err(error) => return Err(error),
                        Ok(written) if written != 0 => return Ok(written),
                        Ok(_) => {}
                    }
                }
                InputState::CompressedBody => {
                    debug_assert!(!state_compressed_entered);
                    state_compressed_entered = true;
                    let (ret, input_used, output_written) = self.decompress(input_data, output);
                    if ret != Z_STREAM_END && ret != Z_OK {
                        return Err(self.decoding_failed(Some(ret)));
                    }
                    bytes_out = output_written;
                    input_data = &input_data[input_used..];
                    if ret == Z_STREAM_END {
                        self.decoding_status = DecodingStatus::Done;
                        self.input_state = InputState::GzipFooter;
                    }
                    // zlib has written as much data to the output as it could.
                    // Unconsumed input remains if there is no space in the
                    // output.
                }
                InputState::GzipFooter => {
                    let to_read = self.gzip_footer_bytes_left.min(input_data.len());
                    self.gzip_footer_bytes_left -= to_read;
                    input_data = &input_data[to_read..];
                    if self.gzip_footer_bytes_left == 0 {
                        self.input_state = InputState::IgnoringExtraBytes;
                    }
                }
                InputState::IgnoringExtraBytes => {
                    input_data = &input_data[input_data.len()..];
                }
            }
        }
        *consumed_bytes = input.len() - input_data.len();
        self.produced_bytes += bytes_out as u64;
        Ok(bytes_out)
    }

    /// `GzipSourceStream::RecordHistograms`. Called when the stream is
    /// destroyed.
    fn record_histograms(&self) {
        // Streams that got no input, for example because the request was
        // canceled, would skew the histograms.
        if self.input_state == InputState::Start {
            return;
        }
        let histograms = &self.env.histograms;
        record_with_encoding_variant(
            histograms,
            self.stream_type,
            STATUS_HISTOGRAMS,
            self.decoding_status as i64,
        );
        if let Some(zlib_error) = self.zlib_error {
            record_with_encoding_variant(
                histograms,
                self.stream_type,
                ERROR_CODE_HISTOGRAMS,
                i64::from(zlib_error),
            );
        }
        if self.decoding_status != DecodingStatus::Done {
            return;
        }
        record_with_encoding_variant(
            histograms,
            self.stream_type,
            DECODING_TIME_HISTOGRAMS,
            self.decoding_time.in_micros(),
        );
        // Like the microsecond histogram above, the throughput needs a
        // high-resolution clock.
        let decoding_micros = self.decoding_time.in_micros();
        if self.env.clock_is_high_resolution
            && self.produced_bytes >= MIN_BYTES_FOR_DECODING_THROUGHPUT
            && decoding_micros > 0
        {
            // Bytes per microsecond are KB (1000 bytes) per millisecond.
            let kb_per_ms = (self.produced_bytes as f64 / decoding_micros as f64)
                .round()
                .clamp(i32::MIN as f64, i32::MAX as f64) as i32;
            record_with_encoding_variant(
                histograms,
                self.stream_type,
                DECODING_THROUGHPUT_HISTOGRAMS,
                i64::from(kb_per_ms),
            );
        }
    }
}

impl Drop for GzipFilter {
    /// The C++ destructor records the histograms before the decoder ends.
    fn drop(&mut self) {
        self.record_histograms();
    }
}

impl FilterSourceStreamImpl for GzipFilter {
    /// `GzipSourceStream::FilterData`. The output is written with
    /// `IOBuffer::fill` only when the count is above 0.
    fn filter_data(
        &mut self,
        output_buffer: &dyn IOBuffer,
        output_buffer_size: usize,
        input_buffer: &dyn IOBuffer,
        input_buffer_size: usize,
        consumed_bytes: &mut usize,
        _upstream_eof_reached: bool,
    ) -> Result<usize, Error> {
        let input = input_buffer.first(input_buffer_size);
        let mut output = vec![0u8; output_buffer_size];
        let bytes_out = self.filter_data_slices(&mut output, input, consumed_bytes)?;
        if bytes_out > 0 && !output_buffer.fill(&output[..bytes_out]) {
            return Err(ERR_UNEXPECTED);
        }
        Ok(bytes_out)
    }

    /// `GzipSourceStream::GetTypeAsString`.
    ///
    /// # Panics
    ///
    /// Panics for a stream type other than gzip and deflate (`NOTREACHED`).
    fn get_type_as_string(&self) -> String {
        match self.stream_type {
            SourceStreamType::Gzip => "GZIP".to_owned(),
            SourceStreamType::Deflate => "DEFLATE".to_owned(),
            _ => panic!(
                "NOTREACHED: gzip filter with stream type {:?}",
                self.stream_type
            ),
        }
    }
}

#[cfg(test)]
mod test_support;

#[cfg(test)]
mod tests;
