// Copyright 2020 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `device/fido/large_blob_unittest.cc`.

use crypto_s1::reference::ReferencePrimitives;

use crate::large_blob::{
    verify_large_blob_array_integrity, LargeBlobArrayFragment, LargeBlobArrayReader,
    LargeBlobArrayWriter,
};

const VALID_EMPTY_LARGE_BLOB_ARRAY: [u8; 17] = [
    0x80, 0x76, 0xbe, 0x8b, 0x52, 0x8d, 0x00, 0x75, 0xf7, 0xaa, 0xe9, 0x8d, 0x6f, 0xa5, 0x7a, 0x6d,
    0x3c,
];

const INVALID_LARGE_BLOB_ARRAY: [u8; 17] = [
    0x10, 0xc5, 0x55, 0xea, 0xb4, 0x5d, 0x08, 0x84, 0x5a, 0xe9, 0xf1, 0x0d, 0x45, 0x2a, 0x99, 0xbf,
    0xcb,
];

const VALID_LARGE_BLOB_ARRAY: [u8; 45] = [
    0x82, 0xA2, 0x02, 0x42, 0x11, 0x11, 0x03, 0x02, 0xA3, 0x01, 0x42, 0x22, 0x22, 0x02, 0x4C, 0x31,
    0x32, 0x33, 0x34, 0x35, 0x36, 0x37, 0x38, 0x39, 0x30, 0x31, 0x32, 0x03, 0x02, 0x9b, 0x33, 0x75,
    0x6c, 0x0a, 0x84, 0xdf, 0x32, 0xcc, 0xd0, 0xc8, 0x96, 0xea, 0xa7, 0x99, 0x13,
];

/// `FidoLargeBlobTest.VerifyLargeBlobArrayIntegrityValid`.
#[test]
fn verify_large_blob_array_integrity_valid() {
    let primitives = ReferencePrimitives;
    assert!(verify_large_blob_array_integrity(
        &primitives,
        &VALID_EMPTY_LARGE_BLOB_ARRAY
    ));
}

/// `FidoLargeBlobTest.VerifyLargeBlobArrayIntegrityInvalid`.
#[test]
fn verify_large_blob_array_integrity_invalid() {
    let primitives = ReferencePrimitives;
    let mut large_blob_array = VALID_EMPTY_LARGE_BLOB_ARRAY.to_vec();
    large_blob_array[0] = large_blob_array[0].wrapping_add(1);
    assert!(!verify_large_blob_array_integrity(
        &primitives,
        &large_blob_array
    ));

    let mut large_blob_array = VALID_EMPTY_LARGE_BLOB_ARRAY.to_vec();
    large_blob_array.remove(0);
    assert!(!verify_large_blob_array_integrity(
        &primitives,
        &large_blob_array
    ));
}

/// `FidoLargeBlobTest.LargeBlobArrayReader_MaterializeEmpty`.
#[test]
fn large_blob_array_reader_materialize_empty() {
    let primitives = ReferencePrimitives;
    let mut reader = LargeBlobArrayReader::new();
    reader.append(&VALID_EMPTY_LARGE_BLOB_ARRAY);
    assert_eq!(reader.materialize(&primitives).map(|a| a.len()), Some(0));
}

/// `FidoLargeBlobTest.LargeBlobArrayReader_MaterializeInvalidCbor`.
#[test]
fn large_blob_array_reader_materialize_invalid_cbor() {
    let primitives = ReferencePrimitives;
    let mut reader = LargeBlobArrayReader::new();
    reader.append(&INVALID_LARGE_BLOB_ARRAY);
    assert!(reader.materialize(&primitives).is_none());
}

/// `FidoLargeBlobTest.LargeBlobArrayReader_MaterializeInvalidHash`.
#[test]
fn large_blob_array_reader_materialize_invalid_hash() {
    let primitives = ReferencePrimitives;
    let mut large_blob_array = VALID_EMPTY_LARGE_BLOB_ARRAY.to_vec();
    large_blob_array[0] = large_blob_array[0].wrapping_add(1);
    let mut reader = LargeBlobArrayReader::new();
    reader.append(&large_blob_array);
    assert!(reader.materialize(&primitives).is_none());
}

/// `FidoLargeBlobTest.LargeBlobArrayReader_MaterializeValid`.
#[test]
fn large_blob_array_reader_materialize_valid() {
    let primitives = ReferencePrimitives;
    let mut reader = LargeBlobArrayReader::new();
    reader.append(&VALID_LARGE_BLOB_ARRAY);
    let vector = reader.materialize(&primitives);
    assert_eq!(vector.map(|a| a.len()), Some(2));
}

/// Pops fragments of `fragment_size` bytes from a writer over
/// `VALID_LARGE_BLOB_ARRAY`, and checks the count, the remaining-fragments
/// flag after each pop, and the bytes reassembled.
fn pop_fragments(fragment_size: usize, expected_fragments: usize) {
    let primitives = ReferencePrimitives;
    let mut fragments = 0;
    let mut writer = LargeBlobArrayWriter::new(&primitives, &Vec::new());
    let large_blob_array = VALID_LARGE_BLOB_ARRAY.to_vec();
    writer.set_bytes_for_testing(large_blob_array.clone());
    let mut reconstructed: Vec<u8> = Vec::new();
    assert!(writer.has_remaining_fragments());
    while writer.has_remaining_fragments() {
        let fragment: LargeBlobArrayFragment = writer.pop(fragment_size);
        fragments += 1;
        reconstructed.extend_from_slice(&fragment.bytes);
        assert_eq!(
            fragments != expected_fragments,
            writer.has_remaining_fragments()
        );
    }
    assert_eq!(expected_fragments, fragments);
    assert_eq!(large_blob_array, reconstructed);
}

/// `FidoLargeBlobTest.LargeBlobArrayWriter_PopUnevenly`.
#[test]
fn large_blob_array_writer_pop_unevenly() {
    let fragment_size = 8;
    let expected_fragments = VALID_LARGE_BLOB_ARRAY.len() / fragment_size + 1;
    assert_ne!(0, VALID_LARGE_BLOB_ARRAY.len() % fragment_size);
    pop_fragments(fragment_size, expected_fragments);
}

/// `FidoLargeBlobTest.LargeBlobArrayFragments_PopEvenly`.
#[test]
fn large_blob_array_fragments_pop_evenly() {
    let fragment_size = 9;
    let expected_fragments = VALID_LARGE_BLOB_ARRAY.len() / fragment_size;
    assert_eq!(0, VALID_LARGE_BLOB_ARRAY.len() % fragment_size);
    pop_fragments(fragment_size, expected_fragments);
}
