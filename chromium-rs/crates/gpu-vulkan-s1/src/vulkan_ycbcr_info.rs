// Copyright 2026 The Chromium Authors
// Use of this source code is governed by a BSD-style license that can be
// found in the LICENSE file.

//! Port of `gpu/vulkan/vulkan_ycbcr_info.h` and `.cc`. The struct is the
//! mojom type `VulkanYCbCrInfo`. Its C++ constructor is a function here.

use chromium_mojom::gpu::ipc::common::vulkan_ycbcr_info::VulkanYCbCrInfo;

/// The C++ constructor `VulkanYCbCrInfo(...)`. The image format and the
/// external format are set one at a time, and so are the format features.
pub fn new_vulkan_ycbcr_info(
    image_format: u32,
    external_format: u64,
    suggested_ycbcr_model: u32,
    suggested_ycbcr_range: u32,
    suggested_xchroma_offset: u32,
    suggested_ychroma_offset: u32,
    format_features: u32,
) -> VulkanYCbCrInfo {
    debug_assert!((image_format == 0) ^ (external_format == 0));
    debug_assert!(external_format == 0 || format_features != 0);
    VulkanYCbCrInfo {
        image_format,
        external_format,
        suggested_ycbcr_model,
        suggested_ycbcr_range,
        suggested_xchroma_offset,
        suggested_ychroma_offset,
        format_features,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stores_each_field() {
        let info = new_vulkan_ycbcr_info(0, 0x1234, 1, 2, 3, 4, 5);
        assert_eq!(0, info.image_format);
        assert_eq!(0x1234, info.external_format);
        assert_eq!(1, info.suggested_ycbcr_model);
        assert_eq!(2, info.suggested_ycbcr_range);
        assert_eq!(3, info.suggested_xchroma_offset);
        assert_eq!(4, info.suggested_ychroma_offset);
        assert_eq!(5, info.format_features);
    }
}
