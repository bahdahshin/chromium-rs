// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/compression/decompression.h` and
//! `decompression.cc`.
//!
//! The Snappy decoder is a third-party library, so it is taken as the
//! [`SnappyUncompress`] trait that the caller supplies.

use std::sync::Arc;

use chromium_proto::components::reporting::proto::synced::record::{
    CompressionInformation, CompressionInformation_CompressionAlgorithm,
};

/// Decoder for the Snappy raw format, as `snappy::Uncompress` of the C++
/// library.
pub trait SnappyUncompress {
    /// Decodes `input` and appends the result to `output`. Returns false if
    /// `input` is not valid Snappy data. As in the C++ code, the caller uses
    /// whatever `output` holds after a failure.
    fn uncompress(&self, input: &[u8], output: &mut Vec<u8>) -> bool;
}

/// `reporting::Decompression`. The object holds no state.
#[derive(Debug)]
pub struct Decompression {
    _private: (),
}

impl Decompression {
    /// Factory method that creates a `Decompression` object.
    pub fn create() -> Arc<Self> {
        Arc::new(Self { _private: () })
    }

    /// Decompresses `record` with the algorithm of `compression_information`.
    /// With `COMPRESSION_NONE` the record is returned unchanged. With
    /// `COMPRESSION_SNAPPY` the result of `snappy` is returned, also when the
    /// decoder reports an error, as in the C++ code.
    ///
    /// # Panics
    ///
    /// Panics if the compression algorithm is neither `COMPRESSION_NONE` nor
    /// `COMPRESSION_SNAPPY`.
    pub fn decompress_record(
        record: Vec<u8>,
        compression_information: &CompressionInformation,
        snappy: &dyn SnappyUncompress,
    ) -> Vec<u8> {
        let algorithm = compression_information.compression_algorithm();
        if algorithm == CompressionInformation_CompressionAlgorithm::COMPRESSION_NONE {
            // Don't decompress, simply return serialized record.
            record
        } else if algorithm == CompressionInformation_CompressionAlgorithm::COMPRESSION_SNAPPY {
            decompress_record_snappy(&record, snappy)
        } else {
            panic!("unknown compression algorithm");
        }
    }
}

fn decompress_record_snappy(record: &[u8], snappy: &dyn SnappyUncompress) -> Vec<u8> {
    // Compression is enabled and crosses the threshold.
    let mut output = Vec::new();
    // The result of the decoder is not checked, as in the C++ code.
    let _ok = snappy.uncompress(record, &mut output);
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A decoder that accepts exactly the input `b"snappy"` and writes
    /// `b"decoded"`. For any other input it writes a partial result and
    /// reports an error.
    struct FakeSnappy;

    impl SnappyUncompress for FakeSnappy {
        fn uncompress(&self, input: &[u8], output: &mut Vec<u8>) -> bool {
            if input == b"snappy" {
                output.extend_from_slice(b"decoded");
                true
            } else {
                output.extend_from_slice(b"part");
                false
            }
        }
    }

    fn info(algorithm: CompressionInformation_CompressionAlgorithm) -> CompressionInformation {
        CompressionInformation {
            compression_algorithm: Some(algorithm),
            unknown_fields: Vec::new(),
        }
    }

    #[test]
    fn create_returns_object() {
        let decompression = Decompression::create();
        assert!(Arc::strong_count(&decompression) == 1);
    }

    #[test]
    fn none_returns_record_unchanged() {
        let record = b"unchanged record".to_vec();
        let result = Decompression::decompress_record(
            record.clone(),
            &info(CompressionInformation_CompressionAlgorithm::COMPRESSION_NONE),
            &FakeSnappy,
        );
        assert_eq!(result, record);
    }

    #[test]
    fn snappy_returns_decoded_record() {
        let result = Decompression::decompress_record(
            b"snappy".to_vec(),
            &info(CompressionInformation_CompressionAlgorithm::COMPRESSION_SNAPPY),
            &FakeSnappy,
        );
        assert_eq!(result, b"decoded".to_vec());
    }

    #[test]
    fn snappy_error_returns_partial_output() {
        let result = Decompression::decompress_record(
            b"corrupt".to_vec(),
            &info(CompressionInformation_CompressionAlgorithm::COMPRESSION_SNAPPY),
            &FakeSnappy,
        );
        assert_eq!(result, b"part".to_vec());
    }

    #[test]
    #[should_panic(expected = "unknown compression algorithm")]
    fn unknown_algorithm_panics() {
        let _ = Decompression::decompress_record(
            Vec::new(),
            &info(CompressionInformation_CompressionAlgorithm(7)),
            &FakeSnappy,
        );
    }
}
