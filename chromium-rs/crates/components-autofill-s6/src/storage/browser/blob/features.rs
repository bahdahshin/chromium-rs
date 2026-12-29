// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/blob/features.h` and `.cc`.

use chromium_base::feature::Feature;

/// `kBlobStatefulMemoryPressure`.
pub const K_BLOB_STATEFUL_MEMORY_PRESSURE: Feature = Feature {
    name: "BlobStatefulMemoryPressure",
    enabled_by_default: false,
};

/// `kBlobURLFetchRangeHeaderValidation`.
pub const K_BLOB_URL_FETCH_RANGE_HEADER_VALIDATION: Feature = Feature {
    name: "BlobURLFetchRangeHeaderValidation",
    enabled_by_default: true,
};

/// `kBlockCrossPartitionBlobUrlFetching`.
pub const K_BLOCK_CROSS_PARTITION_BLOB_URL_FETCHING: Feature = Feature {
    name: "BlockCrossPartitionBlobUrlFetching",
    enabled_by_default: true,
};
