// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `components/enterprise/data_protection/features.{h,cc}`.
//!
//! The iOS branch of `kEnableWatermarkTimestampTimezone` is left out: the
//! default is the one of the other systems, enabled.

use chromium_base::feature::{Feature, FeatureParam};

/// `kEnableDeepScanVerdictCacheSize`.
pub static ENABLE_DEEP_SCAN_VERDICT_CACHE_SIZE: Feature = Feature {
    name: "EnableDeepScanVerdictCacheSize",
    enabled_by_default: true,
};

/// `kEnableWatermarkTimestampTimezone`.
pub static ENABLE_WATERMARK_TIMESTAMP_TIMEZONE: Feature = Feature {
    name: "EnableWatermarkTimestampTimezone",
    enabled_by_default: true,
};

/// `kVerdictCacheMaxSize`: the maximum size of the verdict cache.
pub static VERDICT_CACHE_MAX_SIZE: FeatureParam<usize> = FeatureParam {
    feature: &ENABLE_DEEP_SCAN_VERDICT_CACHE_SIZE,
    name: "verdict_cache_max_size",
    default: 200,
};

/// `kVerdictCacheRemoveQueryParams`.
pub static VERDICT_CACHE_REMOVE_QUERY_PARAMS: FeatureParam<bool> = FeatureParam {
    feature: &ENABLE_DEEP_SCAN_VERDICT_CACHE_SIZE,
    name: "remove_query_params",
    default: true,
};
