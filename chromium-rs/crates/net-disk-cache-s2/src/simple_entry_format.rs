// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/simple/simple_entry_format.h` and `.cc`.
//!
//! The structs are written to disk as they are, so they are `repr(C)` and have
//! no implicit padding. The C++ constructors only set the fields to zero, which
//! is `Default` here.

/// `kSimpleInitialMagicNumber`.
pub const SIMPLE_INITIAL_MAGIC_NUMBER: u64 = 0xfcfb_6d1b_a772_5c30;
/// `kSimpleFinalMagicNumber`.
pub const SIMPLE_FINAL_MAGIC_NUMBER: u64 = 0xf4fa_6f45_970d_41d8;
/// `kSimpleSparseRangeMagicNumber`.
pub const SIMPLE_SPARSE_RANGE_MAGIC_NUMBER: u64 = 0xeb97_bf01_6553_676b;

/// `kSimpleEntryNormalFileCount`.
pub const SIMPLE_ENTRY_NORMAL_FILE_COUNT: i32 = 2;
/// `kSimpleEntryStreamCount`.
pub const SIMPLE_ENTRY_STREAM_COUNT: i32 = 3;
/// `kSimpleEntryTotalFileCount`.
pub const SIMPLE_ENTRY_TOTAL_FILE_COUNT: i32 = SIMPLE_ENTRY_NORMAL_FILE_COUNT + 1;

/// `SimpleFileHeader`: the header at the start of a simple entry file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct SimpleFileHeader {
    pub initial_magic_number: u64,
    pub version: u32,
    pub key_length: u32,
    pub key_hash: u32,
    /// Avoids implicit padding, as in C++.
    pub unused_padding: u32,
}

const _: () = assert!(std::mem::size_of::<SimpleFileHeader>() == 24);

/// `SimpleFileEOF`: the record at the end of a simple entry file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct SimpleFileEOF {
    pub final_magic_number: u64,
    pub flags: u32,
    pub data_crc32: u32,
    /// Only used in the EOF record of stream 0. The value is below the int32
    /// maximum.
    pub stream_size: u32,
    /// Avoids implicit padding, as in C++.
    pub unused_padding: u32,
}

impl SimpleFileEOF {
    /// `SimpleFileEOF::FLAG_HAS_CRC32`.
    pub const FLAG_HAS_CRC32: u32 = 1 << 0;
    /// `SimpleFileEOF::FLAG_HAS_KEY_SHA256`. The key SHA-256 precedes the
    /// record if present.
    pub const FLAG_HAS_KEY_SHA256: u32 = 1 << 1;
}

const _: () = assert!(std::mem::size_of::<SimpleFileEOF>() == 24);

/// `SimpleFileSparseRangeHeader`: the header of a sparse range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(C)]
pub struct SimpleFileSparseRangeHeader {
    pub sparse_range_magic_number: u64,
    pub offset: u64,
    /// `uint64_t` rather than `size_t`, so that the size is fixed.
    pub length: u64,
    pub data_crc32: u32,
    /// Avoids implicit padding, as in C++.
    pub unused_padding: u32,
}

const _: () = assert!(std::mem::size_of::<SimpleFileSparseRangeHeader>() == 32);
