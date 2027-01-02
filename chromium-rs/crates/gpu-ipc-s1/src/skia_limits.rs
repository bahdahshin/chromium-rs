// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/config/skia_limits.h` and `gpu/config/skia_limits.cc`.
//!
//! The C++ functions write their results through out-parameters. Here each one
//! returns the values as a tuple, in the order of the C++ parameters.
//!
//! The C++ reads the global `base::FeatureList` and `base::SysInfo`. Here the
//! feature list is a parameter, and the system information is the
//! `SystemInfo` trait, which the caller implements with the values of
//! `base::SysInfo`.

use chromium_base::feature::{Feature, FeatureList, FeatureParam};

/// `base::SysInfo`, for the functions that depend on the memory of the device.
pub trait SystemInfo {
    /// `base::SysInfo::IsLowEndDevice()`.
    fn is_low_end_device(&self) -> bool;
    /// `base::SysInfo::AmountOfTotalPhysicalMemory()`, in bytes.
    fn amount_of_total_physical_memory_bytes(&self) -> u64;
}

const MIB: usize = 1024 * 1024;

/// `kGrCacheLimitsFeature`.
static GR_CACHE_LIMITS_FEATURE: Feature = Feature {
    name: "GrCacheLimitsFeature",
    enabled_by_default: true,
};

/// `kMaxGpuMainGraphiteImageProviderBytes`.
static MAX_GPU_MAIN_GRAPHITE_IMAGE_PROVIDER_BYTES: FeatureParam<usize> = FeatureParam {
    feature: &GR_CACHE_LIMITS_FEATURE,
    name: "MaxGpuMainGraphiteImageProviderBytes",
    default: 16 * MIB,
};

/// `kMaxVizCompositorGraphiteImageProviderBytes`.
static MAX_VIZ_COMPOSITOR_GRAPHITE_IMAGE_PROVIDER_BYTES: FeatureParam<usize> = FeatureParam {
    feature: &GR_CACHE_LIMITS_FEATURE,
    name: "MaxVizCompositorGraphiteImageProviderBytes",
    default: 4 * MIB,
};

/// `DetermineGraphiteContextCacheLimits`. Returns
/// `(max_context_resource_cache_bytes, max_glyph_cache_texture_bytes)`.
pub fn determine_graphite_context_cache_limits(sys: &dyn SystemInfo) -> (usize, usize) {
    // The Graphite Context's GPU resources are primarily MSAA and depth-stencil
    // attachments, so cap it at 96 MB rather than high-end Ganesh's 256 MB.
    const MAX_GRAPHITE_CONTEXT_RESOURCE_CACHE_BYTES: usize = 96 * MIB;
    let (max_resource_cache_bytes, max_glyph_cache_texture_bytes) =
        determine_gr_cache_limits_from_available_memory(sys);
    (
        max_resource_cache_bytes.min(MAX_GRAPHITE_CONTEXT_RESOURCE_CACHE_BYTES),
        max_glyph_cache_texture_bytes,
    )
}

/// `DetermineGraphiteRecorderCacheLimits`. Returns
/// `(max_gpu_main_recorder_cache_bytes, max_viz_compositor_recorder_cache_bytes)`.
pub fn determine_graphite_recorder_cache_limits(sys: &dyn SystemInfo) -> (usize, usize) {
    // The GPU main recorder is the primary owner of GPU resources and gets the
    // full memory-tier budget (up to 256 MB), while the Viz compositor recorder
    // primarily allocates textures for composited image filters and is capped at
    // 64 MB.
    const MAX_VIZ_COMPOSITOR_GRAPHITE_RECORDER_BYTES: usize = 64 * MIB;
    // The glyph cache size is not used here.
    let (max_resource_cache_bytes, _unused_glyph_cache_bytes) =
        determine_gr_cache_limits_from_available_memory(sys);
    (
        max_resource_cache_bytes,
        max_resource_cache_bytes.min(MAX_VIZ_COMPOSITOR_GRAPHITE_RECORDER_BYTES),
    )
}

/// `DetermineGraphiteImageProviderCacheLimits`. Returns
/// `(max_gpu_main_image_provider_cache_bytes, max_viz_compositor_image_provider_cache_bytes)`.
pub fn determine_graphite_image_provider_cache_limits(features: &FeatureList) -> (usize, usize) {
    (
        MAX_GPU_MAIN_GRAPHITE_IMAGE_PROVIDER_BYTES.get(features),
        MAX_VIZ_COMPOSITOR_GRAPHITE_IMAGE_PROVIDER_BYTES.get(features),
    )
}

/// `DetermineGrCacheLimitsFromAvailableMemory`. Returns
/// `(max_resource_cache_bytes, max_glyph_cache_texture_bytes)`.
pub fn determine_gr_cache_limits_from_available_memory(sys: &dyn SystemInfo) -> (usize, usize) {
    const MAX_GANESH_RESOURCE_CACHE_BYTES: usize = 96 * MIB;
    const MAX_DEFAULT_GLYPH_CACHE_TEXTURE_BYTES: usize = 2048 * 1024 * 4;
    // The limit of the bytes allocated toward GPU resources in the GrContext's
    // GPU cache.
    const MAX_LOW_END_GANESH_RESOURCE_CACHE_BYTES: usize = 48 * MIB;
    const MAX_HIGH_END_GANESH_RESOURCE_CACHE_BYTES: usize = 256 * MIB;
    // Limits for glyph cache textures.
    const MAX_LOW_END_GLYPH_CACHE_TEXTURE_BYTES: usize = 1024 * 512 * 4;
    // High-end / low-end memory cutoffs.
    const HIGH_END_MEMORY_THRESHOLD_IN_MB: u64 = 4096;

    // Default limits.
    let mut max_resource_cache_bytes = MAX_GANESH_RESOURCE_CACHE_BYTES;
    let mut max_glyph_cache_texture_bytes = MAX_DEFAULT_GLYPH_CACHE_TEXTURE_BYTES;

    if sys.is_low_end_device() {
        max_resource_cache_bytes = MAX_LOW_END_GANESH_RESOURCE_CACHE_BYTES;
        max_glyph_cache_texture_bytes = MAX_LOW_END_GLYPH_CACHE_TEXTURE_BYTES;
    } else if in_mib(sys.amount_of_total_physical_memory_bytes()) >= HIGH_END_MEMORY_THRESHOLD_IN_MB
    {
        max_resource_cache_bytes = MAX_HIGH_END_GANESH_RESOURCE_CACHE_BYTES;
    }
    (max_resource_cache_bytes, max_glyph_cache_texture_bytes)
}

/// `ByteSize::InMiB()`: the whole number of mebibytes.
fn in_mib(bytes: u64) -> u64 {
    bytes / (1024 * 1024)
}

/// `DefaultGrCacheLimitsForTests`. Returns
/// `(max_resource_cache_bytes, max_glyph_cache_texture_bytes)`.
pub fn default_gr_cache_limits_for_tests() -> (usize, usize) {
    const DEFAULT_GLYPH_CACHE_TEXTURE_BYTES: usize = 2048 * 1024 * 4;
    const DEFAULT_GANESH_RESOURCE_CACHE_BYTES: usize = 96 * MIB;
    (
        DEFAULT_GANESH_RESOURCE_CACHE_BYTES,
        DEFAULT_GLYPH_CACHE_TEXTURE_BYTES,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device with the given memory and low-end flag.
    struct FakeSysInfo {
        low_end: bool,
        memory_bytes: u64,
    }

    impl SystemInfo for FakeSysInfo {
        fn is_low_end_device(&self) -> bool {
            self.low_end
        }
        fn amount_of_total_physical_memory_bytes(&self) -> u64 {
            self.memory_bytes
        }
    }

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn low_end_device_limits() {
        let sys = FakeSysInfo {
            low_end: true,
            memory_bytes: 8 * GIB,
        };
        assert_eq!(
            determine_gr_cache_limits_from_available_memory(&sys),
            (48 * MIB, 1024 * 512 * 4)
        );
    }

    #[test]
    fn high_end_device_limits() {
        // 4096 MiB is the cutoff and counts as high end.
        let sys = FakeSysInfo {
            low_end: false,
            memory_bytes: 4 * GIB,
        };
        assert_eq!(
            determine_gr_cache_limits_from_available_memory(&sys),
            (256 * MIB, 2048 * 1024 * 4)
        );
    }

    #[test]
    fn device_below_the_cutoff_keeps_the_default() {
        let sys = FakeSysInfo {
            low_end: false,
            memory_bytes: 4 * GIB - 1,
        };
        assert_eq!(
            determine_gr_cache_limits_from_available_memory(&sys),
            (96 * MIB, 2048 * 1024 * 4)
        );
    }

    #[test]
    fn graphite_context_is_capped_at_96_mib() {
        let sys = FakeSysInfo {
            low_end: false,
            memory_bytes: 8 * GIB,
        };
        assert_eq!(
            determine_graphite_context_cache_limits(&sys),
            (96 * MIB, 2048 * 1024 * 4)
        );
    }

    #[test]
    fn graphite_recorder_limits() {
        let high = FakeSysInfo {
            low_end: false,
            memory_bytes: 8 * GIB,
        };
        // The GPU main recorder takes the full budget, the Viz one is capped at 64 MiB.
        assert_eq!(
            determine_graphite_recorder_cache_limits(&high),
            (256 * MIB, 64 * MIB)
        );
        let low = FakeSysInfo {
            low_end: true,
            memory_bytes: GIB,
        };
        assert_eq!(
            determine_graphite_recorder_cache_limits(&low),
            (48 * MIB, 48 * MIB)
        );
    }

    #[test]
    fn image_provider_limits_use_the_feature_parameters() {
        let mut features = FeatureList::default();
        assert_eq!(
            determine_graphite_image_provider_cache_limits(&features),
            (16 * MIB, 4 * MIB)
        );
        features.set_param(
            &GR_CACHE_LIMITS_FEATURE,
            "MaxGpuMainGraphiteImageProviderBytes",
            "1000",
        );
        features.set_param(
            &GR_CACHE_LIMITS_FEATURE,
            "MaxVizCompositorGraphiteImageProviderBytes",
            "garbage",
        );
        assert_eq!(
            determine_graphite_image_provider_cache_limits(&features),
            (1000, 4 * MIB)
        );
    }

    #[test]
    fn defaults_for_tests() {
        assert_eq!(
            default_gr_cache_limits_for_tests(),
            (96 * MIB, 2048 * 1024 * 4)
        );
    }
}
