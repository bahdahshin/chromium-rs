// Copyright 2021 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/reporting/compression/compression_module_unittest.cc`.
//!
//! The C++ tests compare the output with `snappy::Compress`. This crate takes
//! the encoder as a trait, and the tree has no Snappy library. The test encoder
//! below writes the Snappy raw format, with literals and copies. It stores short
//! inputs as literals, as the Snappy library does, so the size rule of the tests
//! holds. The tests compare the module with that encoder, which is what the C++
//! benchmark does with the library.

use std::sync::Arc;

use chromium_proto::components::reporting::proto::synced::record::{
    CompressionInformation, CompressionInformation_CompressionAlgorithm,
};
use components_reporting_s1::resource_manager::ResourceManager;

use crate::compression_module::{CompressionModule, SnappyCompress};
use crate::test_support_callbacks::TestMultiEvent;

const K_TEST_STRING: &[u8] = b"AAAAAAAAAAAAAA1111111111111";
const K_POORLY_COMPRESSIBLE_TEST_STRING: &[u8] = b"AAAAA11111";

/// The encoder of the tests. See the module documentation.
struct TestSnappy;

fn put_varint(out: &mut Vec<u8>, mut value: usize) {
    while value >= 0x80 {
        out.push((value as u8 & 0x7F) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn emit_literal(out: &mut Vec<u8>, literal: &[u8]) {
    // A literal tag holds up to 60 bytes of length in one byte.
    for chunk in literal.chunks(60) {
        out.push(((chunk.len() - 1) << 2) as u8);
        out.extend_from_slice(chunk);
    }
}

impl SnappyCompress for TestSnappy {
    fn compress(&self, input: &[u8], output: &mut Vec<u8>) {
        output.clear();
        put_varint(output, input.len());
        if input.len() < 15 {
            emit_literal(output, input);
            return;
        }
        let mut literal_start = 0;
        let mut position = 0;
        while position < input.len() {
            // The longest earlier match of at least 4 bytes, within 64 KiB.
            let mut best_length = 0;
            let mut best_offset = 0;
            for earlier in position.saturating_sub(65535)..position {
                let mut length = 0;
                while position + length < input.len()
                    && length < 64
                    && input[earlier + length] == input[position + length]
                {
                    length += 1;
                }
                if length > best_length {
                    best_length = length;
                    best_offset = position - earlier;
                }
            }
            if best_length >= 4 {
                emit_literal(output, &input[literal_start..position]);
                // A copy with a 2-byte offset: tag 2, the length minus one in
                // the high six bits.
                output.push((((best_length - 1) << 2) | 2) as u8);
                output.extend_from_slice(&(best_offset as u16).to_le_bytes());
                position += best_length;
                literal_start = position;
            } else {
                position += 1;
            }
        }
        emit_literal(output, &input[literal_start..]);
    }
}

fn compress_benchmark(record: &[u8]) -> Vec<u8> {
    let mut output = Vec::new();
    TestSnappy.compress(record, &mut output);
    output
}

struct Fixture {
    memory_resource: Arc<ResourceManager>,
}

impl Fixture {
    fn new() -> Self {
        // 4 MiB
        Self {
            memory_resource: ResourceManager::new(4u64 * 1024u64 * 1024u64),
        }
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        assert_eq!(self.memory_resource.get_used(), 0);
    }
}

fn compress(
    module: &CompressionModule,
    record: &[u8],
    memory_resource: &Arc<ResourceManager>,
) -> (Vec<u8>, Option<CompressionInformation>) {
    let event: TestMultiEvent<(Vec<u8>, Option<CompressionInformation>)> = TestMultiEvent::new();
    let cb = event.cb();
    module.compress_record(
        record.to_vec(),
        Arc::clone(memory_resource),
        Box::new(move |compressed, info| cb((compressed, info))),
    );
    event.result()
}

fn algorithm_of(
    info: &Option<CompressionInformation>,
) -> CompressionInformation_CompressionAlgorithm {
    match info {
        Some(info) => info.compression_algorithm(),
        None => panic!("compression information is not set"),
    }
}

#[test]
fn compress_record_snappy() {
    let fixture = Fixture::new();
    let module = CompressionModule::create(
        0,
        CompressionInformation_CompressionAlgorithm::COMPRESSION_SNAPPY,
        Arc::new(TestSnappy),
    );

    // Compress string directly with snappy as benchmark.
    let expected_output = compress_benchmark(K_TEST_STRING);

    // Compress string with CompressionModule.
    let (compressed, info) = compress(&module, K_TEST_STRING, &fixture.memory_resource);

    // Expect that benchmark compression is the same as compression module.
    assert_eq!(compressed, expected_output);

    // Expect that compression information contains COMPRESSION_SNAPPY.
    assert!(info.is_some());
    assert_eq!(
        algorithm_of(&info),
        CompressionInformation_CompressionAlgorithm::COMPRESSION_SNAPPY
    );
}

#[test]
fn compress_poorly_compressible_record_snappy() {
    let fixture = Fixture::new();
    let module = CompressionModule::create(
        0,
        CompressionInformation_CompressionAlgorithm::COMPRESSION_SNAPPY,
        Arc::new(TestSnappy),
    );

    // Compress string with CompressionModule.
    let (compressed, info) = compress(
        &module,
        K_POORLY_COMPRESSIBLE_TEST_STRING,
        &fixture.memory_resource,
    );

    // Expect that the record is kept as it is.
    assert_eq!(compressed, K_POORLY_COMPRESSIBLE_TEST_STRING);

    // Expect that compression information contains COMPRESSION_NONE.
    assert!(info.is_some());
    assert_eq!(
        algorithm_of(&info),
        CompressionInformation_CompressionAlgorithm::COMPRESSION_NONE
    );
}

#[test]
fn compress_record_below_threshold() {
    let fixture = Fixture::new();
    let module = CompressionModule::create(
        512,
        CompressionInformation_CompressionAlgorithm::COMPRESSION_SNAPPY,
        Arc::new(TestSnappy),
    );

    // Compress string with CompressionModule.
    let (compressed, info) = compress(&module, K_TEST_STRING, &fixture.memory_resource);

    // Expect that record is not compressed since size is smaller than 512 bytes.
    assert_eq!(compressed, K_TEST_STRING);

    // Expect that compression information contains COMPRESSION_NONE since the
    // record was below the compression threshold.
    assert!(info.is_some());
    assert_eq!(
        algorithm_of(&info),
        CompressionInformation_CompressionAlgorithm::COMPRESSION_NONE
    );
}

#[test]
fn compress_record_compression_none() {
    let fixture = Fixture::new();
    let module = CompressionModule::create(
        0,
        CompressionInformation_CompressionAlgorithm::COMPRESSION_NONE,
        Arc::new(TestSnappy),
    );

    // Compress string with CompressionModule.
    let (compressed, info) = compress(&module, K_TEST_STRING, &fixture.memory_resource);

    // Expect that record is not compressed since COMPRESSION_NONE was chosen as
    // the compression_algorithm.
    assert_eq!(compressed, K_TEST_STRING);

    // Expect that compression information contains COMPRESSION_NONE.
    assert!(info.is_some());
    assert_eq!(
        algorithm_of(&info),
        CompressionInformation_CompressionAlgorithm::COMPRESSION_NONE
    );
}
