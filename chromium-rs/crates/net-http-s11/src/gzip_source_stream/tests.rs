// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/filter/gzip_source_stream_unittest.cc`.
//!
//! Each C++ `TEST_P` runs over the buffer sizes, the read modes and the
//! one-byte reads of its parameters. The `rust_zlib` parameter of the C++ is
//! not run: it chooses the decoder, and this crate takes the decoder from the
//! caller's factory. The tests use [`TestInflateFactory`] for every case.

use std::rc::Rc;

use chrome_updater_s3::net::filter::gzip_header::GZipHeader;
use chromium_base::metrics::Histograms;
use net_base_s2::net_error_list::{ERR_CONTENT_DECODING_FAILED, ERR_IO_PENDING, OK};
use net_base_s4::io_buffer::IOBuffer;
use net_http_s1::source_stream_type::SourceStreamType;
use net_url_request_s3::source_stream::SourceStream;

use super::test_support::{
    compress_gzip, read_buffer, MockHandle, MockSourceStream, Mode, TestCallback,
    TestInflateFactory, TickingClock,
};
use super::{FilterSourceStream, GzipSourceStream, GzipSourceStreamEnv, Z_DATA_ERROR};

const BIG_BUFFER_SIZE: usize = 4096;
const SMALL_BUFFER_SIZE: usize = 1;
/// `kBigBufferSize - kEOFMargin`: the length of the source data.
const SOURCE_DATA_LEN: usize = BIG_BUFFER_SIZE - 64;

const BODY: &str = "Hello, World!";

const STATUS: &str = "Net.GzipFilter.Status";
const ERROR_CODE: &str = "Net.GzipFilter.ErrorCode";
const DECODING_TIME: &str = "Net.GzipFilter.DecodingTime";
const DECODING_THROUGHPUT: &str = "Net.GzipFilter.DecodingThroughput";

/// The values of `GzipFilterDecodingStatus` in enums.xml.
const STATUS_IN_PROGRESS: i64 = 0;
const STATUS_DONE: i64 = 1;
const STATUS_ERROR: i64 = 2;

/// One combination of the parameters of `GzipSourceStreamTest`.
#[derive(Clone, Copy, Debug)]
struct Params {
    buffer_size: usize,
    mode: Mode,
    one_byte_at_a_time: bool,
}

/// Runs `test` for every combination of the buffer size, the read mode and the
/// read result type.
fn for_each_params(mut test: impl FnMut(Params)) {
    for one_byte_at_a_time in [false, true] {
        for mode in [Mode::Sync, Mode::Async] {
            for buffer_size in [BIG_BUFFER_SIZE, SMALL_BUFFER_SIZE] {
                test(Params {
                    buffer_size,
                    mode,
                    one_byte_at_a_time,
                });
            }
        }
    }
}

fn env(histograms: Histograms) -> GzipSourceStreamEnv {
    GzipSourceStreamEnv {
        inflate_factory: Rc::new(TestInflateFactory),
        clock: Rc::new(TickingClock::default()),
        clock_is_high_resolution: true,
        histograms,
    }
}

/// The fixture of `GzipSourceStreamTest`.
struct Fixture {
    params: Params,
    source: Vec<u8>,
    encoded: Vec<u8>,
    mock: MockHandle,
    stream: FilterSourceStream,
}

impl Fixture {
    /// `Init`: the stream of `stream_type`, and the source data encoded for it.
    fn new(params: Params, stream_type: SourceStreamType) -> Self {
        let source: Vec<u8> = (0..SOURCE_DATA_LEN).map(|i| (i % 256) as u8).collect();
        let encoded = compress_gzip(&source, stream_type != SourceStreamType::Deflate);
        let (mock_stream, mock) = MockSourceStream::new();
        mock.set_read_one_byte_at_a_time(params.one_byte_at_a_time);
        let stream = GzipSourceStream::create(
            Box::new(mock_stream),
            stream_type,
            env(Histograms::default()),
        )
        .expect("the gzip stream is created");
        Self {
            params,
            source,
            encoded,
            mock,
            stream,
        }
    }

    /// `ReadStream`: reads until an error or the end of the stream. Returns the
    /// error code, or the number of bytes read, and appends the data to `output`.
    fn read_stream(&mut self, output: &mut Vec<u8>) -> i32 {
        let size = self.params.buffer_size;
        let size_i32 = i32::try_from(size).expect("the buffer size fits in an i32");
        let mut bytes_read = 0;
        loop {
            let buffer = read_buffer(size);
            let callback = TestCallback::default();
            let mut rv = self
                .stream
                .read(buffer.clone(), size_i32, callback.callback());
            if rv == ERR_IO_PENDING {
                rv = self.complete_reads_if_async(&callback);
            }
            if rv == OK {
                break;
            }
            if rv < OK {
                return rv;
            }
            assert!(rv > OK, "the read returned {rv}");
            let count = usize::try_from(rv).expect("a positive count");
            bytes_read += rv;
            output.extend_from_slice(&buffer.span()[..count]);
        }
        bytes_read
    }

    /// `CompleteReadsIfAsync`: in asynchronous mode, completes the upstream
    /// reads until none waits, and returns the result of the callback.
    fn complete_reads_if_async(&self, callback: &TestCallback) -> i32 {
        assert_eq!(Mode::Async, self.params.mode, "a read of a sync mock pends");
        while self.mock.awaiting_completion() {
            self.mock.complete_next_read();
        }
        callback.take().expect("the read has completed")
    }

    /// Queues `data` as one upstream read, in the mode of the parameters.
    fn add_read(&self, data: &[u8]) {
        self.mock.add_read_result(data, OK, self.params.mode);
    }

    /// Queues the end of the upstream stream.
    fn add_eof(&self) {
        self.add_read(&[]);
    }
}

/// `Decode`: decodes `encoded` with a stream of `stream_type`, which gets it in
/// one synchronous read, followed by the end of the input if `eof`. Then it
/// destroys the stream, which records the histograms. Appends the decoded data
/// to `decoded` and returns the result of the last read.
fn decode(
    histograms: &Histograms,
    stream_type: SourceStreamType,
    encoded: &[u8],
    eof: bool,
    decoded: &mut Vec<u8>,
) -> i32 {
    let (mock_stream, mock) = MockSourceStream::new();
    // A mock result is at most 32 KiB, the size of the upstream read buffer.
    for chunk in encoded.chunks(32 * 1024) {
        mock.add_read_result(chunk, OK, Mode::Sync);
    }
    if eof {
        mock.add_read_result(&[], OK, Mode::Sync);
    }
    let mut stream =
        GzipSourceStream::create(Box::new(mock_stream), stream_type, env(histograms.clone()))
            .expect("the gzip stream is created");
    let size_i32 = i32::try_from(BIG_BUFFER_SIZE).expect("the buffer size fits in an i32");
    let mut result;
    loop {
        let buffer = read_buffer(BIG_BUFFER_SIZE);
        let callback = TestCallback::default();
        result = stream.read(buffer.clone(), size_i32, callback.callback());
        assert_ne!(ERR_IO_PENDING, result, "a sync mock does not pend");
        if result > 0 {
            let count = usize::try_from(result).expect("a positive count");
            decoded.extend_from_slice(&buffer.span()[..count]);
        }
        if result <= 0 {
            break;
        }
    }
    drop(stream);
    result
}

/// Asserts that `name` holds exactly one sample, `sample`.
fn expect_unique_sample(histograms: &Histograms, name: &str, sample: i64) {
    assert_eq!(vec![sample], histograms.samples(name), "{name}");
}

/// Asserts that `name` holds `count` samples.
fn expect_total_count(histograms: &Histograms, name: &str, count: usize) {
    assert_eq!(count, histograms.total(name), "{name}");
}

/// The variant of `histogram` for gzip (`.Gzip`) or deflate (`.Deflate`).
fn variant(histogram: &str, encoding: &str) -> String {
    format!("{histogram}.{encoding}")
}

#[test]
fn empty_stream() {
    for_each_params(|params| {
        let mut f = Fixture::new(params, SourceStreamType::Deflate);
        f.add_read(&[]);
        let mut actual_output = Vec::new();
        let result = f.read_stream(&mut actual_output);
        assert_eq!(OK, result, "{params:?}");
        assert!(actual_output.is_empty(), "{params:?}");
        assert_eq!("DEFLATE", f.stream.description(), "{params:?}");
        assert!(!GZipHeader::has_gzip_header(&[]), "{params:?}");
    });
}

#[test]
fn deflate_one_block() {
    for_each_params(|params| {
        let mut f = Fixture::new(params, SourceStreamType::Deflate);
        f.add_read(&f.encoded.clone());
        f.add_eof();
        let mut actual_output = Vec::new();
        let rv = f.read_stream(&mut actual_output);
        assert_eq!(i32::try_from(SOURCE_DATA_LEN).ok(), Some(rv), "{params:?}");
        assert_eq!(f.source, actual_output, "{params:?}");
        assert_eq!("DEFLATE", f.stream.description(), "{params:?}");
        assert!(!GZipHeader::has_gzip_header(&f.encoded), "{params:?}");
    });
}

#[test]
fn gzip_one_bloc() {
    for_each_params(|params| {
        let mut f = Fixture::new(params, SourceStreamType::Gzip);
        f.add_read(&f.encoded.clone());
        f.add_eof();
        let mut actual_output = Vec::new();
        let rv = f.read_stream(&mut actual_output);
        assert_eq!(i32::try_from(SOURCE_DATA_LEN).ok(), Some(rv), "{params:?}");
        assert_eq!(f.source, actual_output, "{params:?}");
        assert_eq!("GZIP", f.stream.description(), "{params:?}");
        assert!(GZipHeader::has_gzip_header(&f.encoded), "{params:?}");
    });
}

#[test]
fn deflate_two_reads() {
    for_each_params(|params| {
        let mut f = Fixture::new(params, SourceStreamType::Deflate);
        let encoded = f.encoded.clone();
        f.add_read(&encoded[..10]);
        f.add_read(&encoded[10..]);
        f.add_eof();
        let mut actual_output = Vec::new();
        let rv = f.read_stream(&mut actual_output);
        assert_eq!(i32::try_from(SOURCE_DATA_LEN).ok(), Some(rv), "{params:?}");
        assert_eq!(f.source, actual_output, "{params:?}");
        assert_eq!("DEFLATE", f.stream.description(), "{params:?}");
    });
}

/// Any extra bytes after the end of the gzipped data are silently ignored.
#[test]
fn ignore_data_after_eof() {
    for_each_params(|params| {
        let mut f = Fixture::new(params, SourceStreamType::Deflate);
        // The C++ literal includes its terminating NUL.
        let mut with_trailing_data = f.encoded.clone();
        with_trailing_data.extend_from_slice(b"Hello, World!\0");
        f.add_read(&with_trailing_data);
        f.add_eof();
        let mut actual_output = Vec::new();
        let rv = f.read_stream(&mut actual_output);
        assert_eq!(i32::try_from(SOURCE_DATA_LEN).ok(), Some(rv), "{params:?}");
        assert_eq!(f.source, actual_output, "{params:?}");
        assert_eq!("DEFLATE", f.stream.description(), "{params:?}");
    });
}

#[test]
fn missing_zlib_header() {
    for_each_params(|params| {
        let mut f = Fixture::new(params, SourceStreamType::Deflate);
        const ZLIB_HEADER_LEN: usize = 2;
        let encoded = f.encoded.clone();
        f.add_read(&encoded[ZLIB_HEADER_LEN..]);
        f.add_eof();
        let mut actual_output = Vec::new();
        let rv = f.read_stream(&mut actual_output);
        assert_eq!(i32::try_from(SOURCE_DATA_LEN).ok(), Some(rv), "{params:?}");
        assert_eq!(f.source, actual_output, "{params:?}");
        assert_eq!("DEFLATE", f.stream.description(), "{params:?}");
        assert!(
            !GZipHeader::has_gzip_header(&encoded[..ZLIB_HEADER_LEN]),
            "{params:?}"
        );
    });
}

#[test]
fn corrupt_gzip_header() {
    for_each_params(|params| {
        let mut f = Fixture::new(params, SourceStreamType::Gzip);
        f.encoded[1] = 0;
        let encoded = f.encoded.clone();
        // With one-byte reads, a single read of the whole input would leave the
        // other reads unused.
        if params.one_byte_at_a_time {
            f.add_read(&encoded[..2]);
        } else {
            f.add_read(&encoded);
        }
        let mut actual_output = Vec::new();
        let rv = f.read_stream(&mut actual_output);
        assert_eq!(ERR_CONTENT_DECODING_FAILED, rv, "{params:?}");
        assert_eq!("GZIP", f.stream.description(), "{params:?}");
        assert!(!GZipHeader::has_gzip_header(&encoded), "{params:?}");
    });
}

/// `GzipCorrectness`: data as gzip(1) writes it.
#[test]
fn gzip_correctness() {
    const GZIP_DATA: [u8; 33] = [
        0x1f, 0x8b, 0x08, 0x00, 0x2b, 0x02, 0x84, 0x55, 0x00, 0x03, 0xf3, 0x48, 0xcd, 0xc9, 0xc9,
        0xd7, 0x51, 0x08, 0xcf, 0x2f, 0xca, 0x49, 0x51, 0x04, 0x00, 0xd0, 0xc3, 0x4a, 0xec, 0x0d,
        0x00, 0x00, 0x00,
    ];
    for_each_params(|params| {
        let mut f = Fixture::new(params, SourceStreamType::Gzip);
        f.add_read(&GZIP_DATA);
        f.add_eof();
        let mut actual_output = Vec::new();
        let rv = f.read_stream(&mut actual_output);
        assert_eq!(i32::try_from(BODY.len()).ok(), Some(rv), "{params:?}");
        assert_eq!(BODY.as_bytes(), actual_output, "{params:?}");
        assert_eq!("GZIP", f.stream.description(), "{params:?}");
        assert!(GZipHeader::has_gzip_header(&GZIP_DATA), "{params:?}");
    });
}

/// The same as `GzipCorrectness`, with the 8 footer bytes removed.
#[test]
fn gzip_correctness_without_footer() {
    const GZIP_DATA: [u8; 25] = [
        0x1f, 0x8b, 0x08, 0x00, 0x2b, 0x02, 0x84, 0x55, 0x00, 0x03, 0xf3, 0x48, 0xcd, 0xc9, 0xc9,
        0xd7, 0x51, 0x08, 0xcf, 0x2f, 0xca, 0x49, 0x51, 0x04, 0x00,
    ];
    for_each_params(|params| {
        let mut f = Fixture::new(params, SourceStreamType::Gzip);
        f.add_read(&GZIP_DATA);
        f.add_eof();
        let mut actual_output = Vec::new();
        let rv = f.read_stream(&mut actual_output);
        assert_eq!(i32::try_from(BODY.len()).ok(), Some(rv), "{params:?}");
        assert_eq!(BODY.as_bytes(), actual_output, "{params:?}");
        assert_eq!("GZIP", f.stream.description(), "{params:?}");
        assert!(GZipHeader::has_gzip_header(&GZIP_DATA), "{params:?}");
    });
}

/// Deflate with a zlib header and checksum. Covers the end of the stream in
/// the sniffing state.
#[test]
fn deflate_with_adler32() {
    const DATA: [u8; 21] = [
        0x78, 0x01, 0xf3, 0x48, 0xcd, 0xc9, 0xc9, 0xd7, 0x51, 0x08, 0xcf, 0x2f, 0xca, 0x49, 0x51,
        0x04, 0x00, 0x1f, 0x9e, 0x04, 0x6a,
    ];
    for_each_params(|params| {
        let mut f = Fixture::new(params, SourceStreamType::Deflate);
        f.add_read(&DATA);
        f.add_eof();
        let mut actual_output = Vec::new();
        let rv = f.read_stream(&mut actual_output);
        assert_eq!(i32::try_from(BODY.len()).ok(), Some(rv), "{params:?}");
        assert_eq!(BODY.as_bytes(), actual_output, "{params:?}");
        assert_eq!("DEFLATE", f.stream.description(), "{params:?}");
        assert!(!GZipHeader::has_gzip_header(&DATA), "{params:?}");
    });
}

#[test]
fn deflate_with_bad_adler32() {
    const DATA: [u8; 21] = [
        0x78, 0x01, 0xf3, 0x48, 0xcd, 0xc9, 0xc9, 0xd7, 0x51, 0x08, 0xcf, 0x2f, 0xca, 0x49, 0x51,
        0x04, 0x00, 0xFF, 0xFF, 0xFF, 0xFF,
    ];
    for_each_params(|params| {
        let mut f = Fixture::new(params, SourceStreamType::Deflate);
        f.add_read(&DATA);
        let mut actual_output = Vec::new();
        let rv = f.read_stream(&mut actual_output);
        assert_eq!(ERR_CONTENT_DECODING_FAILED, rv, "{params:?}");
        assert_eq!("DEFLATE", f.stream.description(), "{params:?}");
        assert!(!GZipHeader::has_gzip_header(&DATA), "{params:?}");
    });
}

#[test]
fn deflate_without_header_with_adler32() {
    const DATA: [u8; 19] = [
        0xf3, 0x48, 0xcd, 0xc9, 0xc9, 0xd7, 0x51, 0x08, 0xcf, 0x2f, 0xca, 0x49, 0x51, 0x04, 0x00,
        0x1f, 0x9e, 0x04, 0x6a,
    ];
    for_each_params(|params| {
        let mut f = Fixture::new(params, SourceStreamType::Deflate);
        f.add_read(&DATA);
        f.add_eof();
        let mut actual_output = Vec::new();
        let rv = f.read_stream(&mut actual_output);
        assert_eq!(i32::try_from(BODY.len()).ok(), Some(rv), "{params:?}");
        assert_eq!(BODY.as_bytes(), actual_output, "{params:?}");
        assert_eq!("DEFLATE", f.stream.description(), "{params:?}");
        assert!(!GZipHeader::has_gzip_header(&DATA), "{params:?}");
    });
}

#[test]
fn deflate_without_header_with_bad_adler32() {
    const DATA: [u8; 19] = [
        0xf3, 0x48, 0xcd, 0xc9, 0xc9, 0xd7, 0x51, 0x08, 0xcf, 0x2f, 0xca, 0x49, 0x51, 0x04, 0x00,
        0xFF, 0xFF, 0xFF, 0xFF,
    ];
    for_each_params(|params| {
        let mut f = Fixture::new(params, SourceStreamType::Deflate);
        f.add_read(&DATA);
        let mut actual_output = Vec::new();
        let rv = f.read_stream(&mut actual_output);
        assert_eq!(ERR_CONTENT_DECODING_FAILED, rv, "{params:?}");
        assert_eq!("DEFLATE", f.stream.description(), "{params:?}");
        assert!(!GZipHeader::has_gzip_header(&DATA), "{params:?}");
    });
}

#[test]
fn records_done_status_for_gzip() {
    let histograms = Histograms::default();
    let mut decoded = Vec::new();
    let encoded = compress_gzip(BODY.as_bytes(), true);
    assert_eq!(
        OK,
        decode(
            &histograms,
            SourceStreamType::Gzip,
            &encoded,
            true,
            &mut decoded
        )
    );
    assert_eq!(BODY.as_bytes(), decoded);

    expect_unique_sample(&histograms, STATUS, STATUS_DONE);
    expect_unique_sample(&histograms, &variant(STATUS, "Gzip"), STATUS_DONE);
    expect_total_count(&histograms, &variant(STATUS, "Deflate"), 0);
    expect_total_count(&histograms, ERROR_CODE, 0);
    // The test clock is high resolution, so the microsecond histograms are
    // recorded.
    expect_total_count(&histograms, DECODING_TIME, 1);
    expect_total_count(&histograms, &variant(DECODING_TIME, "Gzip"), 1);
    expect_total_count(&histograms, &variant(DECODING_TIME, "Deflate"), 0);
    // The body is too small for the throughput.
    expect_total_count(&histograms, DECODING_THROUGHPUT, 0);
}

#[test]
fn records_done_status_for_deflate() {
    let histograms = Histograms::default();
    let mut decoded = Vec::new();
    let encoded = compress_gzip(BODY.as_bytes(), false);
    assert_eq!(
        OK,
        decode(
            &histograms,
            SourceStreamType::Deflate,
            &encoded,
            true,
            &mut decoded
        )
    );
    assert_eq!(BODY.as_bytes(), decoded);

    expect_unique_sample(&histograms, STATUS, STATUS_DONE);
    expect_unique_sample(&histograms, &variant(STATUS, "Deflate"), STATUS_DONE);
    expect_total_count(&histograms, &variant(STATUS, "Gzip"), 0);
    expect_total_count(&histograms, ERROR_CODE, 0);
    expect_total_count(&histograms, &variant(DECODING_TIME, "Deflate"), 1);
    expect_total_count(&histograms, &variant(DECODING_TIME, "Gzip"), 0);
}

/// A gzip header, followed by a final deflate block with BTYPE 11, which is
/// reserved. zlib reports this as `Z_DATA_ERROR`.
#[test]
fn records_error_code() {
    let histograms = Histograms::default();
    const INVALID_BLOCK_TYPE: [u8; 11] = [
        0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0xff,
    ];
    let mut decoded = Vec::new();
    assert_eq!(
        ERR_CONTENT_DECODING_FAILED,
        decode(
            &histograms,
            SourceStreamType::Gzip,
            &INVALID_BLOCK_TYPE,
            false,
            &mut decoded
        )
    );

    expect_unique_sample(&histograms, STATUS, STATUS_ERROR);
    expect_unique_sample(&histograms, &variant(STATUS, "Gzip"), STATUS_ERROR);
    expect_unique_sample(&histograms, ERROR_CODE, i64::from(Z_DATA_ERROR));
    expect_unique_sample(
        &histograms,
        &variant(ERROR_CODE, "Gzip"),
        i64::from(Z_DATA_ERROR),
    );
    expect_total_count(&histograms, &variant(ERROR_CODE, "Deflate"), 0);
    expect_total_count(&histograms, DECODING_TIME, 0);
}

/// `//net` rejects an invalid gzip header before the decoder gets the body, so
/// there is no error code.
#[test]
fn records_error_status_for_invalid_gzip_header() {
    let histograms = Histograms::default();
    let mut encoded = compress_gzip(BODY.as_bytes(), true);
    encoded[1] = 0;
    let mut decoded = Vec::new();
    assert_eq!(
        ERR_CONTENT_DECODING_FAILED,
        decode(
            &histograms,
            SourceStreamType::Gzip,
            &encoded,
            false,
            &mut decoded
        )
    );

    expect_unique_sample(&histograms, STATUS, STATUS_ERROR);
    expect_unique_sample(&histograms, &variant(STATUS, "Gzip"), STATUS_ERROR);
    expect_total_count(&histograms, ERROR_CODE, 0);
}

/// The body ends before the deflate stream does.
#[test]
fn records_in_progress_status() {
    let histograms = Histograms::default();
    let encoded = compress_gzip(BODY.as_bytes(), true);
    let mut decoded = Vec::new();
    assert_eq!(
        OK,
        decode(
            &histograms,
            SourceStreamType::Gzip,
            &encoded[..encoded.len() / 2],
            true,
            &mut decoded
        )
    );

    expect_unique_sample(&histograms, STATUS, STATUS_IN_PROGRESS);
    expect_unique_sample(&histograms, &variant(STATUS, "Gzip"), STATUS_IN_PROGRESS);
    expect_total_count(&histograms, ERROR_CODE, 0);
    expect_total_count(&histograms, DECODING_TIME, 0);
}

/// After a zlib header is added to raw deflate data, the decoder waits for the
/// checksum, so the stream never ends. The stream still returns the whole
/// body.
#[test]
fn records_in_progress_status_for_raw_deflate() {
    let histograms = Histograms::default();
    // `BODY` as raw deflate data, without the zlib header and checksum.
    const RAW_DEFLATE: [u8; 15] = [
        0xf3, 0x48, 0xcd, 0xc9, 0xc9, 0xd7, 0x51, 0x08, 0xcf, 0x2f, 0xca, 0x49, 0x51, 0x04, 0x00,
    ];
    let mut decoded = Vec::new();
    assert_eq!(
        OK,
        decode(
            &histograms,
            SourceStreamType::Deflate,
            &RAW_DEFLATE,
            true,
            &mut decoded
        )
    );
    assert_eq!(BODY.as_bytes(), decoded);

    expect_unique_sample(&histograms, &variant(STATUS, "Deflate"), STATUS_IN_PROGRESS);
    expect_total_count(&histograms, DECODING_TIME, 0);
}

/// The throughput is recorded only for bodies of at least 32 KiB.
#[test]
fn records_decoding_throughput() {
    let histograms = Histograms::default();
    let mut body = String::new();
    while body.len() < 64 * 1024 {
        body.push_str(BODY);
    }
    // Deflate data ends with a checksum. The stream calls the decoder only
    // while it has input, so the data needs something after it.
    let encoded = compress_gzip(body.as_bytes(), false);

    let mut decoded = Vec::new();
    assert_eq!(
        OK,
        decode(
            &histograms,
            SourceStreamType::Deflate,
            &encoded,
            true,
            &mut decoded
        )
    );
    assert_eq!(body.as_bytes(), decoded);

    // Like the decoding time, the throughput needs a high-resolution clock.
    expect_total_count(&histograms, DECODING_THROUGHPUT, 1);
    expect_total_count(&histograms, &variant(DECODING_THROUGHPUT, "Deflate"), 1);
    expect_total_count(&histograms, &variant(DECODING_THROUGHPUT, "Gzip"), 0);
}

/// Nothing is recorded for a stream that is destroyed before it gets any input,
/// for example because the request was canceled.
#[test]
fn records_nothing_without_input() {
    let histograms = Histograms::default();
    let (mock_stream, _mock) = MockSourceStream::new();
    let stream = GzipSourceStream::create(
        Box::new(mock_stream),
        SourceStreamType::Gzip,
        env(histograms.clone()),
    );
    drop(stream);

    for name in [STATUS, ERROR_CODE, DECODING_TIME, DECODING_THROUGHPUT] {
        expect_total_count(&histograms, name, 0);
        expect_total_count(&histograms, &variant(name, "Gzip"), 0);
        expect_total_count(&histograms, &variant(name, "Deflate"), 0);
    }
}
