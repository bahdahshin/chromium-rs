// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `device/fido/large_blob_compression.h` and `.cc`: DEFLATE compression of
//! large blobs, synchronously through a [`Compression`] implementation and
//! asynchronously through the data decoder service.
//!
//! The UMA samples are recorded in a per-thread sink, returned by
//! [`uma_histograms`], in place of the global histogram recorder.

use std::cell::RefCell;
use std::time::Instant;

use chromium_base::metrics::Histograms;
use device_fido_s1::fido_constants::MAX_LARGE_BLOB_READ_SIZE;
use services_device_s3::data_decoder::DataDecoder;

use crate::large_blob::LargeBlob;

thread_local! {
    static UMA_HISTOGRAMS: RefCell<Histograms> = RefCell::new(Histograms::default());
}

/// The histograms that this thread's large blob compression has recorded.
pub fn uma_histograms() -> Histograms {
    UMA_HISTOGRAMS.with(|histograms| histograms.borrow().clone())
}

/// Forgets the histograms that this thread has recorded, as a fresh
/// `base::HistogramTester` would see them.
pub fn clear_uma_histograms() {
    UMA_HISTOGRAMS.with(|histograms| *histograms.borrow_mut() = Histograms::default());
}

/// The DEFLATE implementation that `compression::Deflate` and
/// `compression::Inflate` (components/compression) provide. The implementation
/// is supplied by the caller.
pub trait Compression {
    /// `compression::Deflate(data)`: returns `None` on failure.
    fn deflate(&self, data: &[u8]) -> Option<Vec<u8>>;
    /// `compression::Inflate(data, max_uncompressed_size)`: returns `None` on
    /// failure, including when the output would be larger than
    /// `max_uncompressed_size`.
    fn inflate(&self, data: &[u8], max_uncompressed_size: usize) -> Option<Vec<u8>>;
}

/// `saturated_cast<int>`: a size clamped to the range of `i32`.
fn saturated_i32(value: usize) -> i64 {
    i64::from(i32::try_from(value).unwrap_or(i32::MAX))
}

/// The elapsed time in microseconds, as the UMA timing histograms record it.
fn elapsed_micros(start_time: Instant) -> i64 {
    i64::try_from(start_time.elapsed().as_micros()).unwrap_or(i64::MAX)
}

/// `RecordDeflateMetrics`.
fn record_deflate_metrics(start_time: Instant, input_size: usize, success: bool) {
    let histograms = uma_histograms();
    histograms.record(
        "WebAuthentication.LargeBlob.Deflate.InputSize",
        saturated_i32(input_size),
    );
    histograms.record(
        "WebAuthentication.LargeBlob.Deflate.Success",
        i64::from(success),
    );
    histograms.record(
        "WebAuthentication.LargeBlob.Deflate.Time",
        elapsed_micros(start_time),
    );
}

/// `RecordInflateMetrics`. The output size is recorded only when inflation
/// succeeded.
fn record_inflate_metrics(start_time: Instant, output_size: Option<usize>) {
    let histograms = uma_histograms();
    histograms.record(
        "WebAuthentication.LargeBlob.Inflate.Success",
        i64::from(output_size.is_some()),
    );
    histograms.record(
        "WebAuthentication.LargeBlob.Inflate.Time",
        elapsed_micros(start_time),
    );
    if let Some(output_size) = output_size {
        histograms.record(
            "WebAuthentication.LargeBlob.Inflate.OutputSize",
            saturated_i32(output_size),
        );
    }
}

/// `DeflateLargeBlobSync`: compresses `data`, and records the metrics.
pub fn deflate_large_blob_sync(compression: &dyn Compression, data: &[u8]) -> Option<Vec<u8>> {
    let start_time = Instant::now();
    let result = compression.deflate(data);
    record_deflate_metrics(start_time, data.len(), result.is_some());
    result
}

/// `InflateLargeBlobSync`: decompresses a large blob to its original size.
///
/// # Panics
///
/// Panics if the original size is larger than [`MAX_LARGE_BLOB_READ_SIZE`]
/// (`CHECK_LE` in C++).
pub fn inflate_large_blob_sync(
    compression: &dyn Compression,
    large_blob: &LargeBlob,
) -> Option<Vec<u8>> {
    assert!(large_blob.original_size <= MAX_LARGE_BLOB_READ_SIZE as u64);
    let start_time = Instant::now();
    let result = compression.inflate(
        &large_blob.compressed_data,
        large_blob.original_size as usize,
    );
    record_inflate_metrics(start_time, result.as_ref().map(Vec::len));
    result
}

/// `OnDataDecoderDeflate`: the callback of the data decoder deflate, which
/// records the metrics and passes the result on.
fn on_data_decoder_deflate(
    start_time: Instant,
    input_size: usize,
    callback: Box<dyn FnOnce(Option<Vec<u8>>)>,
    result: Result<Vec<u8>, String>,
) {
    record_deflate_metrics(start_time, input_size, result.is_ok());
    match result {
        Ok(data) => callback(Some(data)),
        Err(_) => callback(None),
    }
}

/// `OnDataDecoderInflate`: the callback of the data decoder inflate.
fn on_data_decoder_inflate(
    start_time: Instant,
    callback: Box<dyn FnOnce(Option<Vec<u8>>)>,
    result: Result<Vec<u8>, String>,
) {
    match result {
        Ok(data) => {
            record_inflate_metrics(start_time, Some(data.len()));
            callback(Some(data));
        }
        Err(_) => {
            record_inflate_metrics(start_time, None);
            callback(None);
        }
    }
}

/// `DeflateLargeBlobWithDataDecoder`: compresses `data` in the data decoder
/// service. `callback` gets the compressed bytes, or `None` on failure.
pub fn deflate_large_blob_with_data_decoder(
    data: &[u8],
    data_decoder: &DataDecoder,
    callback: Box<dyn FnOnce(Option<Vec<u8>>)>,
) {
    let start_time = Instant::now();
    let input_size = data.len();
    data_decoder.deflate(
        data,
        Box::new(move |result| on_data_decoder_deflate(start_time, input_size, callback, result)),
    );
}

/// `InflateLargeBlobWithDataDecoder`: decompresses a large blob in the data
/// decoder service. `callback` gets the uncompressed bytes, or `None` on
/// failure.
///
/// # Panics
///
/// Panics if the original size is larger than [`MAX_LARGE_BLOB_READ_SIZE`]
/// (`CHECK_LE` in C++).
pub fn inflate_large_blob_with_data_decoder(
    large_blob: &LargeBlob,
    data_decoder: &DataDecoder,
    callback: Box<dyn FnOnce(Option<Vec<u8>>)>,
) {
    assert!(large_blob.original_size <= MAX_LARGE_BLOB_READ_SIZE as u64);
    let start_time = Instant::now();
    data_decoder.inflate(
        &large_blob.compressed_data,
        large_blob.original_size,
        Box::new(move |result| on_data_decoder_inflate(start_time, callback, result)),
    );
}
