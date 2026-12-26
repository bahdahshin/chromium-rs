// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `services/network/shared_dictionary/shared_dictionary_storage_result.h`.

/// `network::SharedDictionaryStorageResult`. The values are recorded in a
/// histogram, so they must not change.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(i32)]
pub enum SharedDictionaryStorageResult {
    kSuccess = 0,
    kErrorCreateEntryFailed = 1,
    kErrorWriteDataFailed = 2,
    kErrorSizeExceedsLimit = 3,
    kErrorSizeZero = 4,
    kErrorAborted = 5,
    kErrorDatabaseWriteFailed = 6,
}

impl SharedDictionaryStorageResult {
    /// `kMaxValue`.
    pub const kMaxValue: Self = Self::kErrorDatabaseWriteFailed;
}
