// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/simple/simple_histogram_enums.h`.
//!
//! The values are the bucket numbers of the histograms, so they must not
//! change. The `Max` variants are the bucket counts of the C++ enums.

/// `OpenEntryResult`, the result of opening a simple entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum OpenEntryResult {
    Success = 0,
    PlatformFileError = 1,
    CantReadHeader = 2,
    BadMagicNumber = 3,
    BadVersion = 4,
    CantReadKey = 5,
    KeyMismatch = 6,
    KeyHashMismatch = 7,
    SparseOpenFailed = 8,
    InvalidFileLength = 9,
    Max = 10,
}

/// `OpenPrefetchMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum OpenPrefetchMode {
    None = 0,
    Full = 1,
    Trailer = 2,
    Max = 3,
}

/// `SyncWriteResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SyncWriteResult {
    Success = 0,
    PretruncateFailure = 1,
    WriteFailure = 2,
    TruncateFailure = 3,
    LazyStreamEntryDoomed = 4,
    LazyCreateFailure = 5,
    LazyInitializeFailure = 6,
    Max = 7,
}

/// `CheckEOFResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CheckEOFResult {
    Success = 0,
    ReadFailure = 1,
    MagicNumberMismatch = 2,
    CrcMismatch = 3,
    KeySha256Mismatch = 4,
    Max = 5,
}

/// `CloseResult`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CloseResult {
    Success = 0,
    WriteFailure = 1,
    Max = 2,
}

/// `FileDescriptorLimiterOp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum FileDescriptorLimiterOp {
    CloseFile = 0,
    ReopenFile = 1,
    FailReopenFile = 2,
    OpMax = 3,
}

/// `OpenEntryIndexEnum`: whether the index had the entry when it was opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum OpenEntryIndexEnum {
    Noexist = 0,
    Miss = 1,
    Hit = 2,
    Max = 3,
}
