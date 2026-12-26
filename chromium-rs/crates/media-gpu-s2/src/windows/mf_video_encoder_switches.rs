// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `media/gpu/windows/mf_video_encoder_switches.{h,cc}`: the feature
//! flags of the Media Foundation video encoder.

use chromium_base::feature::{Feature, FeatureParam};

/// `kExpandMediaFoundationEncodingResolutions`.
pub static EXPAND_MEDIA_FOUNDATION_ENCODING_RESOLUTIONS: Feature = Feature {
    name: "ExpandMediaFoundationEncodingResolutions",
    enabled_by_default: true,
};

/// `kMediaFoundationEncodeColorSpace`.
pub static MEDIA_FOUNDATION_ENCODE_COLOR_SPACE: Feature = Feature {
    name: "MediaFoundationEncodeColorSpace",
    enabled_by_default: true,
};

// The C++ declares these features only when ARCH_CPU_X86 is not defined, which
// is the case for every target except 32-bit x86.
#[cfg(not(target_arch = "x86"))]
pub static MEDIA_FOUNDATION_VP9_L1T2_SUPPORT: Feature = Feature {
    name: "MediaFoundationVP9L1T2Support",
    enabled_by_default: false,
};

/// `kMediaFoundationVP9L1T3Support`.
#[cfg(not(target_arch = "x86"))]
pub static MEDIA_FOUNDATION_VP9_L1T3_SUPPORT: Feature = Feature {
    name: "MediaFoundationVP9L1T3Support",
    enabled_by_default: false,
};

/// `kMediaFoundationAV1L1T2Support`.
#[cfg(not(target_arch = "x86"))]
pub static MEDIA_FOUNDATION_AV1_L1T2_SUPPORT: Feature = Feature {
    name: "MediaFoundationAV1L1T2Support",
    enabled_by_default: false,
};

/// `kMediaFoundationAV1L1T3Support`.
#[cfg(not(target_arch = "x86"))]
pub static MEDIA_FOUNDATION_AV1_L1T3_SUPPORT: Feature = Feature {
    name: "MediaFoundationAV1L1T3Support",
    enabled_by_default: false,
};

/// `kMediaFoundationUseSWBRCForH264Camera`.
pub static MEDIA_FOUNDATION_USE_SWBRC_FOR_H264_CAMERA: Feature = Feature {
    name: "MediaFoundationUseSWBRCForH264Camera",
    enabled_by_default: true,
};

/// `kMediaFoundationUseSWBRCForH264Desktop`.
pub static MEDIA_FOUNDATION_USE_SWBRC_FOR_H264_DESKTOP: Feature = Feature {
    name: "MediaFoundationUseSWBRCForH264Desktop",
    enabled_by_default: true,
};

/// `kMediaFoundationSWBRCForH264ForceARMGPU`.
pub static MEDIA_FOUNDATION_SWBRC_FOR_H264_FORCE_ARM_GPU: Feature = Feature {
    name: "MediaFoundationSWBRCForH264ForceARMGPU",
    enabled_by_default: false,
};

/// `kMediaFoundationSWBRCForH264ForceAMDGPU`.
pub static MEDIA_FOUNDATION_SWBRC_FOR_H264_FORCE_AMD_GPU: Feature = Feature {
    name: "MediaFoundationSWBRCForH264ForceAMDGPU",
    enabled_by_default: false,
};

/// `kMediaFoundationSWBRCUseFixedDeltaQP`.
pub static MEDIA_FOUNDATION_SWBRC_USE_FIXED_DELTA_QP: Feature = Feature {
    name: "MediaFoundationSWBRCUseFixedDeltaQP",
    enabled_by_default: true,
};

/// `kMediaFoundationSWBRCFixedDeltaQPValue`: the fixed delta QP, a parameter of
/// `MEDIA_FOUNDATION_SWBRC_USE_FIXED_DELTA_QP`.
pub static MEDIA_FOUNDATION_SWBRC_FIXED_DELTA_QP_VALUE: FeatureParam<i32> = FeatureParam {
    feature: &MEDIA_FOUNDATION_SWBRC_USE_FIXED_DELTA_QP,
    name: "MediaFoundationSWBRCFixedDeltaQPValue",
    default: 0,
};

/// `kMediaFoundationUseSWBRCForH265`. The C++ declares it only when
/// `BUILDFLAG(ENABLE_PLATFORM_HEVC)` is set. `media_base_s3::eme_constants`
/// has that flag as false, so the port declares the feature without any
/// condition, and nothing in this slice reads it.
pub static MEDIA_FOUNDATION_USE_SWBRC_FOR_H265: Feature = Feature {
    name: "MediaFoundationUseSWBRCForH265",
    enabled_by_default: true,
};
