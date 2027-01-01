// Copyright 2024 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/ipc/common/vulkan_ycbcr_info_mojom_traits.h`.
//!
//! The `gpu::VulkanYCbCrInfo` is the mojom type in this tree, as the
//! `gpu-vulkan-s1` port notes. So the traits are the getters of its fields, and
//! `read`, which checks the values that the C++ `Read` checks.

use chromium_mojom::gpu::ipc::common::vulkan_ycbcr_info::VulkanYCbCrInfo;

/// `VK_SAMPLER_YCBCR_MODEL_CONVERSION_YCBCR_2020`. The values are from the
/// Vulkan headers, because the C++ does not depend on Vulkan here.
const VK_SAMPLER_YCBCR_MODEL_CONVERSION_YCBCR_2020: u32 = 4;

/// `VK_CHROMA_LOCATION_MIDPOINT`.
const VK_CHROMA_LOCATION_MIDPOINT: u32 = 1;

/// `VK_SAMPLER_YCBCR_RANGE_ITU_NARROW`.
const VK_SAMPLER_YCBCR_RANGE_ITU_NARROW: u32 = 1;

/// `image_format(info)`.
pub fn image_format(info: &VulkanYCbCrInfo) -> u32 {
    info.image_format
}

/// `external_format(info)`.
pub fn external_format(info: &VulkanYCbCrInfo) -> u64 {
    info.external_format
}

/// `suggested_ycbcr_model(info)`.
pub fn suggested_ycbcr_model(info: &VulkanYCbCrInfo) -> u32 {
    info.suggested_ycbcr_model
}

/// `suggested_ycbcr_range(info)`.
pub fn suggested_ycbcr_range(info: &VulkanYCbCrInfo) -> u32 {
    info.suggested_ycbcr_range
}

/// `suggested_xchroma_offset(info)`.
pub fn suggested_xchroma_offset(info: &VulkanYCbCrInfo) -> u32 {
    info.suggested_xchroma_offset
}

/// `suggested_ychroma_offset(info)`.
pub fn suggested_ychroma_offset(info: &VulkanYCbCrInfo) -> u32 {
    info.suggested_ychroma_offset
}

/// `format_features(info)`.
pub fn format_features(info: &VulkanYCbCrInfo) -> u32 {
    info.format_features
}

/// `StructTraits<VulkanYCbCrInfoDataView, VulkanYCbCrInfo>::Read`. The copy is
/// returned only when the model, the range and the offsets have values that
/// Vulkan has. Otherwise the message is rejected, which is `None`.
pub fn read(info: &VulkanYCbCrInfo) -> Option<VulkanYCbCrInfo> {
    if info.suggested_ycbcr_model > VK_SAMPLER_YCBCR_MODEL_CONVERSION_YCBCR_2020
        || info.suggested_ycbcr_range > VK_SAMPLER_YCBCR_RANGE_ITU_NARROW
        || info.suggested_xchroma_offset > VK_CHROMA_LOCATION_MIDPOINT
        || info.suggested_ychroma_offset > VK_CHROMA_LOCATION_MIDPOINT
    {
        return None;
    }
    Some(info.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid() -> VulkanYCbCrInfo {
        VulkanYCbCrInfo {
            image_format: 1,
            external_format: 2,
            suggested_ycbcr_model: VK_SAMPLER_YCBCR_MODEL_CONVERSION_YCBCR_2020,
            suggested_ycbcr_range: VK_SAMPLER_YCBCR_RANGE_ITU_NARROW,
            suggested_xchroma_offset: VK_CHROMA_LOCATION_MIDPOINT,
            suggested_ychroma_offset: VK_CHROMA_LOCATION_MIDPOINT,
            format_features: 3,
        }
    }

    #[test]
    fn valid_info_is_read() {
        let info = valid();
        assert_eq!(read(&info), Some(info));
    }

    #[test]
    fn out_of_range_values_are_rejected() {
        let mut info = valid();
        info.suggested_ycbcr_model += 1;
        assert_eq!(read(&info), None);

        let mut info = valid();
        info.suggested_ycbcr_range += 1;
        assert_eq!(read(&info), None);

        let mut info = valid();
        info.suggested_xchroma_offset += 1;
        assert_eq!(read(&info), None);

        let mut info = valid();
        info.suggested_ychroma_offset += 1;
        assert_eq!(read(&info), None);
    }

    #[test]
    fn getters_return_the_fields() {
        let info = valid();
        assert_eq!(image_format(&info), 1);
        assert_eq!(external_format(&info), 2);
        assert_eq!(
            suggested_ycbcr_model(&info),
            VK_SAMPLER_YCBCR_MODEL_CONVERSION_YCBCR_2020
        );
        assert_eq!(
            suggested_ycbcr_range(&info),
            VK_SAMPLER_YCBCR_RANGE_ITU_NARROW
        );
        assert_eq!(suggested_xchroma_offset(&info), VK_CHROMA_LOCATION_MIDPOINT);
        assert_eq!(suggested_ychroma_offset(&info), VK_CHROMA_LOCATION_MIDPOINT);
        assert_eq!(format_features(&info), 3);
    }
}
