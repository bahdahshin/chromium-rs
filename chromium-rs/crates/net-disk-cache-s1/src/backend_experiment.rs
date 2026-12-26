// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `net/disk_cache/backend_experiment.{h,cc}`.
//!
//! The C++ functions read the global feature list. Here the caller passes the
//! [`FeatureList`] to use.

use chromium_base::feature::FeatureList;
use net_base_s3::features::{
    DiskCacheBackend, DISK_CACHE_BACKEND_EXPERIMENT, DISK_CACHE_BACKEND_PARAM,
};

/// `IsSimpleBackendEnabledByDefaultPlatform`. Linux is one of the platforms
/// where the simple backend is the default, so this is true for the Linux and
/// ChromeOS build that is ported.
pub const fn is_simple_backend_enabled_by_default_platform() -> bool {
    // BUILDFLAG(IS_ANDROID) || BUILDFLAG(IS_LINUX) || BUILDFLAG(IS_CHROMEOS)
    // || BUILDFLAG(IS_MAC): Linux is on.
    true
}

/// `InBackendExperiment`: true if assigned to any of the disk cache backend
/// experiment groups.
pub fn in_backend_experiment(features: &FeatureList) -> bool {
    features.is_enabled(&DISK_CACHE_BACKEND_EXPERIMENT)
}

/// `InSimpleBackendExperimentGroup`: true if assigned to the "simple" group.
pub fn in_simple_backend_experiment_group(features: &FeatureList) -> bool {
    in_backend_experiment(features)
        && DISK_CACHE_BACKEND_PARAM.get(features) == DiskCacheBackend::Simple
}

/// `InBlockfileBackendExperimentGroup`: true if assigned to the "blockfile"
/// group.
pub fn in_blockfile_backend_experiment_group(features: &FeatureList) -> bool {
    in_backend_experiment(features)
        && DISK_CACHE_BACKEND_PARAM.get(features) == DiskCacheBackend::Blockfile
}

/// `InSqlBackendExperimentGroup`. `ENABLE_DISK_CACHE_SQL_BACKEND` is on, as in
/// `net-base-s3`.
pub fn in_sql_backend_experiment_group(features: &FeatureList) -> bool {
    in_backend_experiment(features)
        && DISK_CACHE_BACKEND_PARAM.get(features) == DiskCacheBackend::Sql
}
