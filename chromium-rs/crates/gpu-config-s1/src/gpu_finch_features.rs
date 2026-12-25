// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! `gpu/config/gpu_finch_features.h` and `.cc`, in part.
//!
//! Only the features that the ported `gpu_preferences` and shader cache code
//! read are here. The rest of the header and of the `.cc` is not ported yet.
//! The C++ functions read the global `base::FeatureList`. The Rust functions
//! take the `FeatureList` as an argument.

use chromium_base::command_line::CommandLine;
use chromium_base::feature::{Feature, FeatureList};

use crate::gpu_switches::DISABLE_GPU_SHADER_DISK_CACHE;

/// `features::kAggressiveShaderCacheLimits`. Disabled by default.
pub const AGGRESSIVE_SHADER_CACHE_LIMITS: Feature = Feature {
    name: "AggressiveShaderCacheLimits",
    enabled_by_default: false,
};

/// `features::kGpuShaderDiskCache`. Enabled by default.
pub const GPU_SHADER_DISK_CACHE: Feature = Feature {
    name: "GpuShaderDiskCache",
    enabled_by_default: true,
};

/// `features::kSkiaGraphiteUsePersistentCache`. Enabled by default on Android
/// and Windows only, so disabled on Linux.
pub const SKIA_GRAPHITE_USE_PERSISTENT_CACHE: Feature = Feature {
    name: "SkiaGraphiteUsePersistentCache",
    enabled_by_default: false,
};

/// `features::IsShaderDiskCacheEnabled`.
pub fn is_shader_disk_cache_enabled(command_line: &CommandLine, features: &FeatureList) -> bool {
    if command_line.has_switch(DISABLE_GPU_SHADER_DISK_CACHE) {
        return false;
    }
    features.is_enabled(&GPU_SHADER_DISK_CACHE)
}

/// `features::SkiaGraphiteUsesPersistentCache`.
pub fn skia_graphite_uses_persistent_cache(features: &FeatureList) -> bool {
    features.is_enabled(&SKIA_GRAPHITE_USE_PERSISTENT_CACHE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shader_disk_cache_follows_switch_and_feature() {
        let features = FeatureList::default();
        let plain = CommandLine::from_argv(["chrome"]);
        assert!(is_shader_disk_cache_enabled(&plain, &features));
        let disabled = CommandLine::from_argv(["chrome", "--disable-gpu-shader-disk-cache"]);
        assert!(!is_shader_disk_cache_enabled(&disabled, &features));
    }

    #[test]
    fn persistent_cache_is_off_on_linux_by_default() {
        let mut features = FeatureList::default();
        assert!(!skia_graphite_uses_persistent_cache(&features));
        features.set_enabled(&SKIA_GRAPHITE_USE_PERSISTENT_CACHE, true);
        assert!(skia_graphite_uses_persistent_cache(&features));
    }
}
