// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/compression/compression_module.{h,cc}`.
//!
//! The Snappy encoder is a third-party library, so it is taken as the
//! [`SnappyCompress`] trait that the caller supplies, as the decoder is in
//! [`crate::decompression`].
//!
//! The C++ `CompressionModule` is a ref-counted object with a protected
//! constructor, and its tests subclass it with a mock. Here the module is a
//! plain struct that is shared with `Arc`. The mock of `test_compression_module.h`
//! is not ported: no test of this slice uses it.

use std::sync::Arc;

use chromium_proto::components::reporting::proto::synced::record::{
    CompressionInformation, CompressionInformation_CompressionAlgorithm,
};

use components_reporting_s1::resource_manager::{ResourceManager, ScopedReservation};

/// Encoder for the Snappy raw format, as `snappy::Compress` of the C++ library.
pub trait SnappyCompress {
    /// Encodes `input` and writes the result to `output`, replacing its content.
    fn compress(&self, input: &[u8], output: &mut Vec<u8>);
}

/// The callback that receives the record and its compression information.
pub type CompressCallback = Box<dyn FnOnce(Vec<u8>, Option<CompressionInformation>) + Send>;

/// `reporting::CompressionModule`.
pub struct CompressionModule {
    /// The algorithm, as given to [`CompressionModule::create`].
    pub compression_type: CompressionInformation_CompressionAlgorithm,
    compression_threshold: u64,
    snappy: Arc<dyn SnappyCompress + Send + Sync>,
}

fn information(
    algorithm: CompressionInformation_CompressionAlgorithm,
) -> Option<CompressionInformation> {
    Some(CompressionInformation {
        compression_algorithm: Some(algorithm),
        ..Default::default()
    })
}

impl CompressionModule {
    /// `CompressionModule::Create`: a module that compresses records of at
    /// least `compression_threshold` bytes with `compression_type`, and encodes
    /// them with `snappy`.
    pub fn create(
        compression_threshold: u64,
        compression_type: CompressionInformation_CompressionAlgorithm,
        snappy: Arc<dyn SnappyCompress + Send + Sync>,
    ) -> Arc<Self> {
        Arc::new(Self {
            compression_type,
            compression_threshold,
            snappy,
        })
    }

    /// Compresses `record` if the algorithm and the size call for it, and
    /// passes the result to `cb`. The compression is reserved in `memory_resource`
    /// while it runs.
    ///
    /// An algorithm other than `COMPRESSION_NONE` and `COMPRESSION_SNAPPY` does
    /// nothing, and `cb` is not called, as in the C++ switch.
    pub fn compress_record(
        &self,
        record: Vec<u8>,
        memory_resource: Arc<ResourceManager>,
        cb: CompressCallback,
    ) {
        // Compress if record is larger than the compression threshold and compression enabled.
        if self.compression_type == CompressionInformation_CompressionAlgorithm::COMPRESSION_NONE {
            // Don't compress, simply return serialized record.
            cb(
                record,
                information(CompressionInformation_CompressionAlgorithm::COMPRESSION_NONE),
            );
        } else if self.compression_type
            == CompressionInformation_CompressionAlgorithm::COMPRESSION_SNAPPY
        {
            if (record.len() as u64) < self.compression_threshold {
                // Record size is smaller than threshold, don't compress.
                cb(
                    record,
                    information(CompressionInformation_CompressionAlgorithm::COMPRESSION_NONE),
                );
                return;
            }
            // Before doing compression, we must make sure there is enough memory - we
            // are going to temporarily double the record.
            let scoped_reservation = ScopedReservation::new(record.len() as u64, memory_resource);
            if !scoped_reservation.reserved() {
                cb(
                    record,
                    information(CompressionInformation_CompressionAlgorithm::COMPRESSION_NONE),
                );
                return;
            }
            // Perform compression.
            self.compress_record_snappy(record, cb);
        }
    }

    fn compress_record_snappy(&self, record: Vec<u8>, cb: CompressCallback) {
        // Compression is enabled and crosses the threshold.
        let mut output = Vec::new();
        self.snappy.compress(&record, &mut output);
        if output.len() >= record.len() {
            // Compression increases size, discard it.
            cb(
                record,
                information(CompressionInformation_CompressionAlgorithm::COMPRESSION_NONE),
            );
            return;
        }
        // Compression is shorter, accept it. Return compressed string.
        cb(
            output,
            information(CompressionInformation_CompressionAlgorithm::COMPRESSION_SNAPPY),
        );
    }
}
