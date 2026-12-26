// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `storage/browser/quota/quota_features.h` and `.cc`.

use chromium_base::feature::{Feature, FeatureParam};

const K_MBYTES: f64 = (1024 * 1024) as f64;

/// `storage::features::kStorageQuotaSettings`.
pub const K_STORAGE_QUOTA_SETTINGS: Feature = Feature {
    name: "StorageQuotaSettings",
    enabled_by_default: false,
};

/// `kMustRemainAvailableBytes`: 1GB.
pub const K_MUST_REMAIN_AVAILABLE_BYTES: FeatureParam<f64> = FeatureParam {
    feature: &K_STORAGE_QUOTA_SETTINGS,
    name: "MustRemainAvailableBytes",
    default: 1024.0 * K_MBYTES,
};

/// `kMustRemainAvailableRatio`: 1%.
pub const K_MUST_REMAIN_AVAILABLE_RATIO: FeatureParam<f64> = FeatureParam {
    feature: &K_STORAGE_QUOTA_SETTINGS,
    name: "MustRemainAvailableRatio",
    default: 0.01,
};

/// `kPoolSizeBytes`.
pub const K_POOL_SIZE_BYTES: FeatureParam<f64> = FeatureParam {
    feature: &K_STORAGE_QUOTA_SETTINGS,
    name: "PoolSizeBytes",
    default: 0.0,
};

/// `kPoolSizeRatio`: 80%.
pub const K_POOL_SIZE_RATIO: FeatureParam<f64> = FeatureParam {
    feature: &K_STORAGE_QUOTA_SETTINGS,
    name: "PoolSizeRatio",
    default: 0.8,
};

/// `kShouldRemainAvailableBytes`: 2GB.
pub const K_SHOULD_REMAIN_AVAILABLE_BYTES: FeatureParam<f64> = FeatureParam {
    feature: &K_STORAGE_QUOTA_SETTINGS,
    name: "ShouldRemainAvailableBytes",
    default: 2048.0 * K_MBYTES,
};

/// `kShouldRemainAvailableRatio`: 10%.
pub const K_SHOULD_REMAIN_AVAILABLE_RATIO: FeatureParam<f64> = FeatureParam {
    feature: &K_STORAGE_QUOTA_SETTINGS,
    name: "ShouldRemainAvailableRatio",
    default: 0.1,
};

/// `kStaticStorageQuota`.
pub const K_STATIC_STORAGE_QUOTA: Feature = Feature {
    name: "StaticStorageQuota",
    enabled_by_default: true,
};
